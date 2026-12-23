//! Pruebas contra un PostgreSQL real y temporal: `bash pruebas.sh`. Solo datos sintéticos.
//! Sin ORBITA_PG_PRUEBAS fallan a propósito: una prueba que no corrió no es una prueba aprobada.

mod comun;

use std::time::Duration;

use orbita_datos::tareas::{self, Final};
use orbita_datos::{deshacer_hasta, migrar, sqlx};
use comun::{base, sql};
use sqlx::PgPool;

async fn id(b: &PgPool, consulta: &'static str) -> i64 {
    sqlx::query_scalar(consulta).fetch_one(b).await.unwrap_or_else(|e| panic!("{consulta}: {e}"))
}

async fn rechaza(b: &PgPool, codigo: &str, orden: &str) {
    let e = sql(b, orden).await.expect_err(&format!("la base aceptó: {orden}"));
    assert_eq!(e.as_database_error().and_then(|d| d.code()).as_deref(), Some(codigo), "{orden}: {e}");
}

async fn estado(b: &PgPool, t: i64) -> (String, Option<String>) {
    sqlx::query_as("SELECT estado, motivo FROM tareas WHERE id = $1").bind(t).fetch_one(b).await.unwrap()
}

#[tokio::test]
async fn la_migracion_va_y_vuelve() {
    let b = base("ida_y_vuelta").await;
    let tablas = "SELECT count(*) FROM pg_tables WHERE schemaname = 'public' AND tablename <> '_sqlx_migrations'";
    assert_eq!(id(&b, tablas).await, 40);
    deshacer_hasta(&b, 0).await.unwrap();
    assert_eq!(id(&b, tablas).await, 0);
    migrar(&b).await.unwrap();
    assert_eq!(id(&b, tablas).await, 40);
}

#[tokio::test]
async fn las_empresas_no_se_cruzan_y_los_mensajes_no_se_repiten() {
    let b = base("modelo").await;
    sql(
        &b,
        "INSERT INTO empresas (nombre) VALUES ('A'), ('B');
         INSERT INTO conexiones (empresa_id, canal, nombre) VALUES (1, 'whatsapp', 'a');
         INSERT INTO contactos (empresa_id) VALUES (1), (2), (1);
         INSERT INTO conversaciones (empresa_id, conexion_id, id_externo, tipo, contacto_id)
           VALUES (1, 1, 'chat', 'individual', 1);",
    )
    .await
    .unwrap();

    let conv = "INSERT INTO conversaciones (empresa_id, conexion_id, id_externo, tipo, contacto_id) VALUES";
    rechaza(&b, "23503", &format!("{conv} (2, 1, 'otro', 'individual', 2)")).await;
    rechaza(&b, "23503", &format!("{conv} (1, 1, 'otro', 'individual', 2)")).await;

    let msj = "INSERT INTO mensajes (empresa_id, conversacion_id, id_externo, autor_externo, propio, origen, tipo, huella) VALUES";
    sql(&b, format!("{msj} (1, 1, 'm1', '', false, 'en_vivo', 'texto', NULL)")).await.unwrap();
    rechaza(&b, "23505", &format!("{msj} (1, 1, 'm1', '', false, 'historial', 'texto', NULL)")).await;
    sql(&b, format!("{msj} (1, 1, 'm1', 'otra', false, 'historial', 'texto', NULL)")).await.unwrap();
    rechaza(&b, "23503", &format!("{msj} (2, 1, 'm2', '', false, 'en_vivo', 'texto', NULL)")).await;
    rechaza(&b, "23514", &format!("{msj} (1, 1, NULL, '', false, 'importado', 'texto', NULL)")).await;
    sql(&b, format!("{msj} (1, 1, NULL, '', false, 'importado', 'texto', 'h1')")).await.unwrap();
    rechaza(&b, "23505", &format!("{msj} (1, 1, NULL, '', false, 'importado', 'texto', 'h1')")).await;

    let ident = "INSERT INTO identidades (empresa_id, contacto_id, canal, tipo, valor) VALUES";
    sql(&b, format!("{ident} (1, 1, 'whatsapp', 'lid', 'x'), (2, 2, 'whatsapp', 'lid', 'x')")).await.unwrap();
    rechaza(&b, "23505", &format!("{ident} (1, 3, 'whatsapp', 'lid', 'x')")).await;

    sql(&b, "INSERT INTO auditoria (empresa_id, accion, entidad) VALUES (1, 'crear', 'contacto')").await.unwrap();
    rechaza(&b, "P0001", "UPDATE auditoria SET accion = 'x'").await;
    rechaza(&b, "P0001", "DELETE FROM auditoria").await;
}

#[tokio::test]
async fn la_cola_no_repite_ni_pierde_tareas() {
    let b = base("cola").await;
    sql(&b, "INSERT INTO empresas (nombre) VALUES ('A'), ('B')").await.unwrap();
    assert!(tareas::encolar(&b, 1, "importar", "lote-1", 0, 1).await.unwrap());
    assert!(!tareas::encolar(&b, 1, "importar", "lote-1", 0, 1).await.unwrap());
    for n in 2..=40 {
        tareas::encolar(&b, 1, "importar", &format!("lote-{n}"), 0, 1).await.unwrap();
    }

    // Ocho trabajadores a la vez: cada tarea la toma uno solo.
    let trabajadores: Vec<_> = (0..8)
        .map(|_| {
            let b = b.clone();
            tokio::spawn(async move {
                let mut mias = vec![];
                while let Some(t) = tareas::tomar(&b, "importar", Duration::from_secs(60)).await.unwrap() {
                    assert!(tareas::terminar(&b, &t, &Final::Completada).await.unwrap());
                    mias.push(t.id);
                }
                mias
            })
        })
        .collect();
    let mut todas = vec![];
    for t in trabajadores {
        todas.extend(t.await.unwrap());
    }
    todas.sort_unstable();
    todas.dedup();
    assert_eq!(todas.len(), 40);
    assert_eq!(id(&b, "SELECT count(*) FROM tareas WHERE estado = 'completada' AND intentos = 1").await, 40);
}

#[tokio::test]
async fn un_proceso_muerto_se_recupera_y_el_rezagado_no_pisa_el_resultado() {
    let b = base("recuperacion").await;
    sql(&b, "INSERT INTO empresas (nombre) VALUES ('A'), ('B')").await.unwrap();
    tareas::encolar(&b, 1, "enviar", "baja", 0, 2).await.unwrap();
    tareas::encolar(&b, 1, "enviar", "alta", 5, 2).await.unwrap();
    let corto = Duration::from_millis(1);
    let vieja = tareas::tomar(&b, "enviar", corto).await.unwrap().unwrap();
    assert_eq!(vieja.clave, "alta", "primero la de más prioridad");

    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(tareas::recuperar_vencidas(&b).await.unwrap(), 1);
    assert_eq!(estado(&b, vieja.id).await.0, "pendiente");

    let nueva = tareas::tomar(&b, "enviar", corto).await.unwrap().unwrap();
    assert_eq!((nueva.id, nueva.intento), (vieja.id, 2));
    assert!(!tareas::terminar(&b, &vieja, &Final::Completada).await.unwrap(), "el rezagado ya no manda");

    // Sin intentos de sobra no se reintenta sola: pide ayuda y dice por qué.
    tokio::time::sleep(Duration::from_millis(50)).await;
    tareas::recuperar_vencidas(&b).await.unwrap();
    let (e, motivo) = estado(&b, nueva.id).await;
    assert_eq!(e, "requiere_intervencion");
    assert!(motivo.unwrap().contains("intento 2"));

    assert!(!tareas::cancelar(&b, 2, nueva.id).await.unwrap(), "otra empresa no la cancela");
    assert!(tareas::cancelar(&b, 1, nueva.id).await.unwrap());
    assert!(!tareas::cancelar(&b, 1, nueva.id).await.unwrap(), "ya estaba cerrada");

    let baja = tareas::tomar(&b, "enviar", Duration::from_secs(60)).await.unwrap().unwrap();
    assert!(tareas::terminar(&b, &baja, &Final::Fallida("sin red".into())).await.unwrap());
    assert_eq!(estado(&b, baja.id).await, ("fallida".into(), Some("sin red".into())));
    rechaza(&b, "23514", "UPDATE tareas SET motivo = NULL WHERE estado = 'fallida'").await;
}
