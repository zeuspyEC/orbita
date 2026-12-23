//! El pedido de entrar a WhatsApp, entre la pantalla y el conector: `bash pruebas.sh`. Solo datos inventados.

mod comun;

use orbita_datos::conexiones::{self, Estado};
use orbita_datos::respaldo::{respaldar, verificar};
use orbita_datos::sesiones::{Persona, Rol};
use orbita_datos::sqlx::PgPool;
use orbita_datos::vinculacion::*;

fn quien(empresa: i64, usuario: i64, rol: Rol) -> Persona {
    Persona { empresa, usuario, rol, nombre: "Prueba".into() }
}

async fn preparar(nombre: &str) -> (PgPool, Persona) {
    let b = comun::base(nombre).await;
    comun::sql(
        &b,
        "INSERT INTO empresas (nombre) VALUES ('A'), ('B');
         INSERT INTO usuarios (empresa_id, nombre, correo, clave_hash, rol) VALUES
           (1, 'Dueño', 'a@prueba', 'x', 'dueno'), (1, 'Vende', 'v@prueba', 'x', 'vendedor'), (2, 'Otra', 'b@prueba', 'x', 'dueno');
         INSERT INTO conexiones (empresa_id, canal, nombre) VALUES (1, 'whatsapp', 'a'), (1, 'whatsapp', 'b'), (2, 'whatsapp', 'c')",
    )
    .await
    .unwrap();
    (b, quien(1, 1, Rol::Dueno))
}

#[tokio::test]
async fn un_intento_viejo_no_escribe_sobre_el_nuevo() {
    let (b, p) = preparar("vin_intentos").await;
    assert_eq!(pedir(&b, &p, 1, None).await.unwrap(), Pedida::Hecha);
    let viejo = tomar(&b, 1).await.unwrap().unwrap();
    assert_eq!(tomar(&b, 1).await.unwrap(), None, "se toma una sola vez");
    publicar(&b, viejo.intento, Clave::Qr("qr-viejo"), 20).await.unwrap();
    assert_eq!(ver(&b, &p, 1).await.unwrap().unwrap().qr.as_deref(), Some("qr-viejo"));

    assert_eq!(pedir(&b, &p, 1, Some("+1 555-000-0001")).await.unwrap(), Pedida::Hecha);
    assert!(!sigue(&b, viejo.intento).await.unwrap(), "el anterior debe parar");
    publicar(&b, viejo.intento, Clave::Qr("tarde"), 20).await.unwrap();
    terminar(&b, viejo.intento, Err("tarde")).await.unwrap();
    let v = ver(&b, &p, 1).await.unwrap().unwrap();
    assert_eq!((v.etapa.as_str(), v.qr, v.motivo), ("pedida", None, None));

    let nuevo = tomar(&b, 1).await.unwrap().unwrap();
    assert_eq!(nuevo.telefono.as_deref(), Some("15550000001"));
    publicar(&b, nuevo.intento, Clave::Codigo("ABCD1234"), 0).await.unwrap();
    assert_eq!(ver(&b, &p, 1).await.unwrap().unwrap().codigo, None, "vencido no se muestra");
    publicar(&b, nuevo.intento, Clave::Codigo("ABCD1234"), 160).await.unwrap();
    assert_eq!(ver(&b, &p, 1).await.unwrap().unwrap().codigo.as_deref(), Some("ABCD1234"));
    terminar(&b, nuevo.intento, Ok(())).await.unwrap();
    let v = ver(&b, &p, 1).await.unwrap().unwrap();
    assert_eq!((v.etapa.as_str(), v.codigo), ("vinculada", None), "no queda ningún código guardado");

    pedir(&b, &p, 1, None).await.unwrap();
    let t = tomar(&b, 1).await.unwrap().unwrap();
    cancelar(&b, &p, 1).await.unwrap();
    assert!(!sigue(&b, t.intento).await.unwrap() && ver(&b, &p, 1).await.unwrap().is_none());

    pedir(&b, &p, 1, None).await.unwrap();
    tomar(&b, 1).await.unwrap();
    abandonar(&b).await.unwrap();
    assert_eq!(ver(&b, &p, 1).await.unwrap().unwrap().etapa, "fallida", "un reinicio no deja la pantalla esperando");
}

#[tokio::test]
async fn solo_el_dueno_de_esa_empresa_y_si_no_esta_conectada() {
    let (b, p) = preparar("vin_permisos").await;
    pedir(&b, &p, 1, None).await.unwrap();
    for q in [quien(1, 2, Rol::Vendedor), quien(2, 3, Rol::Dueno)] {
        assert_eq!(pedir(&b, &q, 1, None).await.unwrap(), Pedida::NoExiste);
        assert_eq!(ver(&b, &q, 1).await.unwrap(), None);
        cancelar(&b, &q, 1).await.unwrap();
    }
    assert!(ver(&b, &p, 1).await.unwrap().is_some(), "nadie más lo pudo cancelar");
    assert!(matches!(pedir(&b, &p, 1, Some("0991234567")).await.unwrap(), Pedida::NoCorresponde(_)));
    conexiones::latir(&b, 1, Estado::Conectada, None).await.unwrap();
    assert!(matches!(pedir(&b, &p, 1, None).await.unwrap(), Pedida::NoCorresponde(_)), "no corta una que funciona");
}

#[tokio::test]
async fn cada_conexion_es_de_un_solo_numero() {
    let (b, p) = preparar("vin_cuenta").await;
    assert_eq!(comprobar_cuenta(&b, 1, "999001").await.unwrap(), Cuenta::Suya);
    assert_eq!(comprobar_cuenta(&b, 1, "999001").await.unwrap(), Cuenta::Suya);
    assert_eq!(comprobar_cuenta(&b, 1, "999002").await.unwrap(), Cuenta::OtroNumero);
    assert_eq!(comprobar_cuenta(&b, 2, "999001").await.unwrap(), Cuenta::YaEnOtra);
    assert_eq!(comprobar_cuenta(&b, 3, "999001").await.unwrap(), Cuenta::Suya, "otra empresa no se entera");

    let nueva = crear_conexion(&b, &p, " Ventas ").await.unwrap().unwrap();
    assert!(crear_conexion(&b, &p, "  ").await.unwrap().is_err());
    assert!(!quitar_conexion(&b, &p, 1).await.unwrap(), "una usada no se quita");
    assert!(!quitar_conexion(&b, &quien(2, 3, Rol::Dueno), nueva).await.unwrap());
    pedir(&b, &p, nueva, None).await.unwrap();
    assert!(quitar_conexion(&b, &p, nueva).await.unwrap());
}

#[tokio::test]
async fn los_codigos_no_van_a_las_copias() {
    let (b, p) = preparar("vin_copia").await;
    pedir(&b, &p, 1, None).await.unwrap();
    let carpeta = std::env::temp_dir().join(format!("orbita-vin-{}", std::process::id()));
    let copia = respaldar(&b, &carpeta).await.unwrap();
    assert!(verificar(&copia).unwrap().tablas.iter().all(|t| t.nombre != "vinculaciones"));
    std::fs::remove_dir_all(carpeta).unwrap();
}
