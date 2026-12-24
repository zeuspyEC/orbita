//! Copiar, dañar y restaurar contra un PostgreSQL temporal: `bash pruebas.sh`. Solo datos inventados.

mod comun;

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use orbita_datos::respaldo::{self, respaldar, restaurar, verificar};
use orbita_datos::sqlx::{self, PgPool, Row};
use orbita_datos::{al_dia, deshacer_hasta, tratos};

const RARO: &str = "tab\there\nsalto \\. barra \\ ñ 👋 'comilla' \\N";

async fn llena(nombre: &str) -> (PgPool, PathBuf) {
    let b = comun::base(nombre).await;
    comun::sql(
        &b,
        "INSERT INTO empresas (nombre) VALUES ('A');
         INSERT INTO usuarios (empresa_id, nombre, correo, clave_hash, rol) VALUES (1, 'Dueño', 'a@prueba', 'x', 'dueno');
         INSERT INTO conexiones (empresa_id, canal, nombre) VALUES (1, 'whatsapp', 'a');
         INSERT INTO conversaciones (empresa_id, conexion_id, id_externo, tipo) VALUES (1, 1, 'c1', 'individual');
         INSERT INTO mensajes (empresa_id, conversacion_id, id_externo, propio, origen, tipo, texto, enviado_en)
           SELECT 1, 1, 'M' || n, n % 2 = 0, 'historial', 'texto', 'texto ' || n, now() - n * interval '1 minute'
           FROM generate_series(1, 3000) n;
         INSERT INTO auditoria (empresa_id, usuario_id, accion, entidad, entidad_id) VALUES (1, 1, 'tomar', 'conversacion', 1);
         INSERT INTO vehiculos (empresa_id, nombre, estado) VALUES (1, 'Marca Cometa', 'disponible');
         INSERT INTO archivos (empresa_id, mensaje_id, mime, bytes, ruta, estado) VALUES (1, 7, 'image/jpeg', 9, 'ab/pago', 'disponible')",
    )
    .await
    .unwrap();
    sqlx::query("UPDATE mensajes SET texto = $1, huella = '\\x00ff0a' WHERE id = 7").bind(RARO).execute(&b).await.unwrap();
    let carpeta = std::env::temp_dir().join(format!("orbita-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&carpeta);
    (b, carpeta)
}

/// Una reserva con su comprobante, que el dueño confirmó.
async fn reserva(b: &PgPool) {
    let nuevo = tratos::Nuevo { vehiculo: Some(1), nombre: "Marca Cometa".into(), precio: Some(1100), papeles_incluidos: true, dijo: "quiero reservarlo".into() };
    let id = tratos::abrir_del_dueno(b, 1, 1, &nuevo).await.unwrap().unwrap();
    tratos::recoger(b, id, &tratos::Comprobante { mensaje: 7, centavos: Some(30_000), numero: Some("55667788".into()), ojo: None }).await.unwrap();
    let hecho = tratos::confirmar(b, id, &[tratos::Llego { centavos: Some(30_000), ..Default::default() }]).await.unwrap();
    assert!(matches!(hecho, tratos::Hecho::Listo(t, fotos) if t.saldo() == Some(80_000) && fotos == [7]));
}

async fn vacia(nombre: &str) -> PgPool {
    let b = comun::base(nombre).await;
    deshacer_hasta(&b, 0).await.unwrap();
    b
}

async fn todo(b: &PgPool, tabla: &str) -> Vec<String> {
    let consulta = format!("SELECT x::text FROM {tabla} x ORDER BY id");
    sqlx::query(sqlx::AssertSqlSafe(consulta)).fetch_all(b).await.unwrap().iter().map(|f| f.get(0)).collect()
}

#[tokio::test]
async fn lo_restaurado_es_identico_y_se_puede_seguir_usando() {
    let (b, carpeta) = llena("res_ida_y_vuelta").await;
    reserva(&b).await;
    let copia = respaldar(&b, &carpeta).await.unwrap();
    let n = vacia("res_nueva").await;
    let r = restaurar(&n, &copia).await.unwrap();
    assert_eq!(r.tablas.iter().find(|t| t.nombre == "mensajes").unwrap().filas, 3000);
    // Con cada reserva van sus pagos y todo lo que le pasó.
    assert_eq!((todo(&n, "tratos").await.len(), todo(&n, "trato_pagos").await.len(), todo(&n, "trato_movimientos").await.len()), (1, 1, 4));
    for t in ["empresas", "usuarios", "conexiones", "conversaciones", "mensajes", "auditoria", "tratos", "trato_pagos", "trato_movimientos"] {
        assert!(todo(&b, t).await == todo(&n, t).await, "{t}");
    }
    assert!(al_dia(&n).await.unwrap());
    comun::sql(&n, "INSERT INTO conversaciones (empresa_id, conexion_id, id_externo, tipo) VALUES (1, 1, 'c2', 'individual')")
        .await
        .expect("la numeración continúa");
    assert!(restaurar(&n, &copia).await.is_err(), "nunca pisa una base con datos");
    fs::remove_dir_all(carpeta).unwrap();
}

/// La base guarda qué se pagó; la foto del comprobante va aparte, y no rota con las copias viejas.
#[tokio::test]
async fn las_fotos_de_los_comprobantes_se_copian_una_vez() {
    let (b, carpeta) = llena("res_comprobantes").await;
    let archivos = carpeta.join("archivos");
    fs::create_dir_all(archivos.join("ab")).unwrap();
    fs::write(archivos.join("ab/pago"), "foto").unwrap();
    assert_eq!(respaldo::comprobantes(&b, &archivos, &carpeta).await.unwrap(), 0, "todavía no es de ningún pago");
    reserva(&b).await;
    assert_eq!(respaldo::comprobantes(&b, &archivos, &carpeta).await.unwrap(), 1);
    assert_eq!(fs::read(carpeta.join("comprobantes/pago")).unwrap(), b"foto");
    assert_eq!(respaldo::comprobantes(&b, &archivos, &carpeta).await.unwrap(), 0);
    assert!(respaldo::listar(&carpeta).unwrap().is_empty(), "esa carpeta no se confunde con una copia");
    fs::remove_dir_all(carpeta).unwrap();
}

#[tokio::test]
async fn una_copia_danada_o_a_medias_se_nota_y_no_se_carga() {
    let (b, carpeta) = llena("res_danada").await;
    let copia = respaldar(&b, &carpeta).await.unwrap();
    let archivo = copia.join("mensajes");
    let bueno = fs::read(&archivo).unwrap();
    let mut malo = bueno.clone();
    malo[500] ^= 1;
    let n = vacia("res_danada_destino").await;
    for x in [malo, bueno[..bueno.len() - 9].to_vec()] {
        fs::write(&archivo, x).unwrap();
        assert!(verificar(&copia).is_err());
        assert!(restaurar(&n, &copia).await.is_err());
    }
    fs::write(&archivo, bueno).unwrap();
    assert!(verificar(&copia).is_ok());
    let m = copia.join("manifiesto.txt");
    let texto = fs::read_to_string(&m).unwrap();
    fs::write(&m, texto.replace("empresas", "empresas;drop")).unwrap();
    assert!(restaurar(&n, &copia).await.is_err(), "el manifiesto no puede traer órdenes");
    fs::remove_file(&m).unwrap();
    assert!(verificar(&copia).is_err());
    assert!(respaldo::listar(&carpeta).unwrap().is_empty(), "sin manifiesto no cuenta como copia");
    fs::remove_dir_all(carpeta).unwrap();
}

#[tokio::test]
async fn la_diaria_no_se_repite_y_conserva_las_ultimas() {
    let (b, carpeta) = llena("res_diaria").await;
    let dia = Duration::from_secs(24 * 3600);
    // Una hecha a mano antes: nunca se rota, aunque sea la más vieja.
    let a_mano = respaldar(&b, &carpeta).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let primera = respaldo::al_dia(&b, &carpeta, Duration::ZERO, 2).await.unwrap().unwrap();
    assert_eq!(respaldo::al_dia(&b, &carpeta, dia, 2).await.unwrap(), None);
    for _ in 0..2 {
        tokio::time::sleep(Duration::from_millis(1100)).await;
        respaldo::al_dia(&b, &carpeta, Duration::ZERO, 2).await.unwrap().unwrap();
    }
    let v = respaldo::listar(&carpeta).unwrap();
    assert!(v.len() == 3 && !v.contains(&primera) && v.contains(&a_mano), "{v:?}");
    verificar(&v[2]).expect("la marca de diaria no estorba al comprobarla");
    fs::remove_dir_all(carpeta).unwrap();
}

#[tokio::test]
async fn una_copia_de_una_version_anterior_se_carga_y_se_pone_al_dia() {
    let (b, carpeta) = llena("res_version").await;
    deshacer_hasta(&b, 3).await.unwrap();
    assert!(!al_dia(&b).await.unwrap());
    let copia = respaldar(&b, &carpeta).await.unwrap();
    let n = vacia("res_version_destino").await;
    assert_eq!(restaurar(&n, &copia).await.unwrap().version, 3);
    assert!(al_dia(&n).await.unwrap());
    assert_eq!(todo(&n, "mensajes").await.len(), 3000);
    fs::remove_dir_all(carpeta).unwrap();
}
