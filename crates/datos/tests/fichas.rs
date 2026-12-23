//! La ficha del cliente contra un PostgreSQL temporal: `bash pruebas.sh`. Solo datos inventados.

mod comun;

use orbita_datos::bandeja::{self, Filtro, Vista};
use orbita_datos::contactos::{Alias, conversacion_individual};
use orbita_datos::fichas::{Ficha, Guardado, guardar, leer};
use orbita_datos::sesiones::{Persona, Rol};
use orbita_datos::sqlx::{self, PgPool};

fn quien(empresa: i64, usuario: i64, rol: Rol) -> Persona {
    Persona { empresa, usuario, rol, nombre: "Prueba".into() }
}

fn alias(n: &str) -> Vec<Alias> {
    vec![Alias { tipo: "telefono".into(), valor: n.into() }]
}

/// Conversaciones 1 (libre) y 2 (del usuario 1), y un grupo (3).
async fn preparar(nombre: &str) -> (PgPool, Persona) {
    let b = comun::base(nombre).await;
    comun::sql(
        &b,
        "INSERT INTO empresas (nombre) VALUES ('A'), ('B');
         INSERT INTO usuarios (empresa_id, nombre, correo, clave_hash, rol) VALUES
           (1, 'Dueño', 'a@prueba', 'x', 'dueno'), (1, 'Vende', 'v@prueba', 'x', 'vendedor'), (2, 'Otra', 'b@prueba', 'x', 'dueno');
         INSERT INTO conexiones (empresa_id, canal, nombre) VALUES (1, 'whatsapp', 'a')",
    )
    .await
    .unwrap();
    conversacion_individual(&b, 1, 1, "c1", &alias("999000001"), Some("De la agenda")).await.unwrap();
    conversacion_individual(&b, 1, 1, "c2", &alias("999000002"), None).await.unwrap();
    comun::sql(
        &b,
        "UPDATE conversaciones SET responsable_id = 1, estado = 'atendiendo' WHERE id = 2;
         INSERT INTO conversaciones (empresa_id, conexion_id, id_externo, tipo) VALUES (1, 1, 'g', 'grupo')",
    )
    .await
    .unwrap();
    (b, quien(1, 1, Rol::Dueno))
}

fn hecha(g: Guardado) -> Ficha {
    match g {
        Guardado::Hecho(f) => f,
        o => panic!("{o:?}"),
    }
}

#[tokio::test]
async fn guarda_limpia_y_no_pisa_lo_de_otro() {
    let (b, p) = preparar("fic_guarda").await;
    let vacia = leer(&b, &p, 1).await.unwrap().unwrap();
    assert_eq!((vacia.nombre.as_deref(), vacia.version), (Some("De la agenda"), 0));
    let f = Ficha {
        nombre: Some("  Nombre a mano ".into()),
        etapa: Some("negociando".into()),
        busca: Some("Camioneta doble cabina".into()),
        presupuesto: Some(12_500),
        notas: Some("Línea 1\nLínea 2 ñ 👋".into()),
        etiquetas: vec![" Urgente".into(), "urgente".into(), "".into(), "Feria".into()],
        seguir_el: Some("2026-12-24".into()),
        seguir_motivo: Some("Confirmar visita".into()),
        version: 0,
    };
    let g = hecha(guardar(&b, &p, 1, f.clone()).await.unwrap());
    assert_eq!((g.nombre.as_deref(), g.version), (Some("Nombre a mano"), 1));
    assert_eq!(g.etiquetas, ["Urgente", "Feria"]);
    assert_eq!(leer(&b, &p, 1).await.unwrap().unwrap(), g, "lo guardado es lo que se lee");

    assert_eq!(guardar(&b, &p, 1, f).await.unwrap(), Guardado::Cambio, "se abrió antes del último cambio");
    assert_eq!(hecha(guardar(&b, &p, 1, g.clone()).await.unwrap()).version, 1, "sin cambios no se escribe nada");

    // La agenda del teléfono ya no pisa el nombre puesto a mano.
    conversacion_individual(&b, 1, 1, "c1", &alias("999000001"), Some("Otro de la agenda")).await.unwrap();
    assert_eq!(leer(&b, &p, 1).await.unwrap().unwrap().nombre.as_deref(), Some("Nombre a mano"));

    // Sin fecha no queda un motivo suelto, y borrar el nombre conserva el anterior.
    let h = hecha(guardar(&b, &p, 1, Ficha { nombre: None, seguir_el: None, ..g }).await.unwrap());
    assert_eq!((h.nombre.as_deref(), h.seguir_motivo), (Some("Nombre a mano"), None));

    let detalle: Vec<String> =
        sqlx::query_scalar("SELECT detalle::text FROM auditoria WHERE accion = 'ficha' ORDER BY id").fetch_all(&b).await.unwrap();
    assert_eq!(detalle.len(), 2);
    assert!(detalle.iter().all(|d| !d.contains("Camioneta") && !d.contains("Línea")), "la auditoría no copia las notas");
}

#[tokio::test]
async fn cambiar_otra_cosa_no_convierte_el_nombre_en_manual() {
    let (b, p) = preparar("fic_origen").await;
    let f = leer(&b, &p, 1).await.unwrap().unwrap();
    hecha(guardar(&b, &p, 1, Ficha { notas: Some("x".into()), ..f }).await.unwrap());
    conversacion_individual(&b, 1, 1, "c1", &alias("999000001"), Some("Agenda nueva")).await.unwrap();
    assert_eq!(leer(&b, &p, 1).await.unwrap().unwrap().nombre.as_deref(), Some("Agenda nueva"));
}

#[tokio::test]
async fn rechaza_lo_que_no_vale_y_lo_ajeno() {
    let (b, p) = preparar("fic_rechaza").await;
    let f = Ficha::default;
    for malo in [
        Ficha { etapa: Some("otra".into()), ..f() },
        Ficha { presupuesto: Some(0), ..f() },
        Ficha { presupuesto: Some(i64::MAX), ..f() },
        Ficha { seguir_el: Some("2026-02-30".into()), ..f() },
        Ficha { seguir_el: Some("mañana".into()), ..f() },
        Ficha { notas: Some("x".repeat(5001)), ..f() },
        Ficha { etiquetas: vec!["x".repeat(31)], ..f() },
        Ficha { etiquetas: (0..13).map(|n| n.to_string()).collect(), ..f() },
    ] {
        assert!(matches!(guardar(&b, &p, 1, malo.clone()).await.unwrap(), Guardado::NoValido(_)), "{malo:?}");
    }
    // Un grupo no tiene ficha; ni otra empresa ni otro vendedor la ven.
    for (q, c) in [(p.clone(), 3), (p, 99), (quien(2, 3, Rol::Dueno), 1), (quien(1, 2, Rol::Vendedor), 2)] {
        assert_eq!(leer(&b, &q, c).await.unwrap(), None, "{c}");
        assert_eq!(guardar(&b, &q, c, f()).await.unwrap(), Guardado::NoExiste, "{c}");
    }
}

#[tokio::test]
async fn esperando_separa_a_quien_le_toca_responder() {
    let (b, p) = preparar("fic_turno").await;
    let msj = async |id: &str, propio: bool, tipo: &str, en: i64, entrega: Option<&str>, eliminado: bool| {
        sqlx::query("INSERT INTO mensajes (empresa_id, conversacion_id, id_externo, propio, origen, tipo, enviado_en, estado_entrega, eliminado_en)
                     VALUES (1, 1, $1, $2, 'en_vivo', $3, to_timestamp($4), $5, CASE WHEN $6 THEN now() END)")
            .bind(id).bind(propio).bind(tipo).bind(en).bind(entrega).bind(eliminado).execute(&b).await.unwrap();
    };
    let turno = async || {
        let c = bandeja::contadores(&b, &p, 0).await.unwrap();
        let n = async |v| bandeja::conversaciones(&b, &p, 0, Filtro::Vista(v), None, 50).await.unwrap().len() as i64;
        assert_eq!((n(Vista::Esperando).await, n(Vista::Contestadas).await), (c.esperando, c.contestadas), "lista y contador");
        assert_eq!(c.esperando + c.contestadas, 1, "no se pierde ni se repite");
        if c.esperando == 1 { "nos toca" } else { "contestada" }
    };
    assert_eq!(turno().await, "nos toca", "sin mensajes no se da por contestada");
    msj("1", false, "texto", 10, None, false).await;
    assert_eq!(turno().await, "nos toca");
    msj("2", true, "texto", 20, Some("enviado"), false).await;
    assert_eq!(turno().await, "contestada");
    msj("3", false, "aviso", 30, None, false).await;
    msj("4", false, "texto", 31, None, true).await;
    assert_eq!(turno().await, "contestada", "ni un aviso ni un mensaje eliminado piden respuesta");
    msj("5", true, "texto", 40, Some("fallido"), false).await;
    assert_eq!(turno().await, "nos toca", "lo que no salió no es una respuesta");
    msj("6", true, "texto", 50, None, false).await;
    assert_eq!(turno().await, "contestada", "respondida desde el teléfono");
}

#[tokio::test]
async fn seguir_muestra_lo_de_hoy_y_lo_atrasado_y_se_busca_por_etiqueta() {
    let (b, p) = preparar("fic_seguir").await;
    let dia = async |n: i32| -> String {
        sqlx::query_scalar("SELECT ((now() AT TIME ZONE 'UTC')::date + $1)::text").bind(n).fetch_one(&b).await.unwrap()
    };
    let en = async |c: i64, d: i32| {
        let f = leer(&b, &p, c).await.unwrap().unwrap();
        let f = Ficha { seguir_el: Some(dia(d).await), etiquetas: vec!["Feria Ñandú".into()], busca: Some("Sedán".into()), ..f };
        hecha(guardar(&b, &p, c, f).await.unwrap());
    };
    let seguir = async || {
        let v = bandeja::conversaciones(&b, &p, 0, Filtro::Vista(Vista::Seguir), None, 50).await.unwrap();
        assert_eq!(bandeja::contadores(&b, &p, 0).await.unwrap().seguir, v.len() as i64, "el contador coincide");
        v.iter().map(|c| c.id).collect::<Vec<_>>()
    };
    assert!(seguir().await.is_empty());
    en(1, 1).await;
    assert!(seguir().await.is_empty(), "mañana todavía no");
    en(1, 0).await;
    en(2, -3).await;
    let mut v = seguir().await;
    v.sort();
    assert_eq!(v, [1, 2]);
    // El mismo instante es otro día según dónde se mire: con 14 horas más y 14 menos siempre hay dos fechas.
    let cuantos = async |desfase| bandeja::contadores(&b, &p, desfase).await.unwrap().seguir;
    comun::sql(&b, "UPDATE contactos SET seguir_el = (now() AT TIME ZONE 'UTC' + interval '14 hours')::date WHERE seguir_el IS NOT NULL")
        .await
        .unwrap();
    assert_eq!((cuantos(840).await, cuantos(-840).await), (2, 0));
    let v = bandeja::conversaciones(&b, &p, -840, Filtro::Vista(Vista::Seguir), None, 50).await.unwrap();
    assert!(v.is_empty(), "la lista usa el mismo día que el contador");
    for t in ["nandu", "SEDAN"] {
        assert_eq!(bandeja::conversaciones(&b, &p, 0, Filtro::Buscar(t), None, 50).await.unwrap().len(), 2, "{t}");
    }
}
