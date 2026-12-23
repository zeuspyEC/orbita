//! Lo común a las pruebas del servidor: dos empresas, sus cuentas y cómo se le pide algo.
#![allow(dead_code)]

use std::net::SocketAddr;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{Request, StatusCode, header};
use orbita_datos::mensajes::{Identidad, Nuevo};
use orbita_datos::sqlx::PgPool;
use orbita_servidor::{Carpetas, acceso, rutas};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::comun;

pub const CLAVE: &str = "clave inventada";

/// Dos empresas. En la A: dueño, vendedor 1 y vendedor 2. Conversaciones 1 (libre), 2 (del vendedor 1),
/// 3 (del vendedor 2) y 4 (grupo). En la B: un dueño y la conversación 5.
pub async fn preparar(nombre: &str) -> PgPool {
    let b = comun::base(nombre).await;
    let h = acceso::cifrar(CLAVE).unwrap();
    comun::sql(
        &b,
        format!(
            "INSERT INTO empresas (nombre) VALUES ('A'), ('B');
             INSERT INTO usuarios (empresa_id, nombre, correo, clave_hash, rol) VALUES
               (1, 'Dueño A', 'a@prueba', '{h}', 'dueno'), (1, 'Vende 1', 'v1@prueba', '{h}', 'vendedor'),
               (1, 'Vende 2', 'v2@prueba', '{h}', 'vendedor'), (2, 'Dueño B', 'b@prueba', '{h}', 'dueno');
             INSERT INTO conexiones (empresa_id, canal, nombre) VALUES (1, 'whatsapp', 'a'), (2, 'whatsapp', 'b');
             INSERT INTO conversaciones (empresa_id, conexion_id, id_externo, tipo, estado, responsable_id) VALUES
               (1, 1, 'c1', 'individual', 'esperando', NULL), (1, 1, 'c2', 'individual', 'atendiendo', 2),
               (1, 1, 'c3', 'individual', 'atendiendo', 3), (1, 1, 'c4', 'grupo', 'esperando', NULL),
               (2, 2, 'c5', 'individual', 'esperando', NULL);"
        ),
    )
    .await
    .unwrap();
    b
}

pub async fn app(b: &PgPool) -> Router {
    rutas(b.clone(), Carpetas { archivos: Some(carpeta_archivos()), secretos: Some(carpeta_archivos().join("secretos")), voz: None }, false).await.unwrap().layer(MockConnectInfo(SocketAddr::from(([127, 0, 0, 1], 1))))
}

pub async fn pedir(a: &Router, ruta: &str, galleta: &str) -> (StatusCode, Value) {
    let r = Request::get(ruta).header(header::COOKIE, galleta).body(Body::empty()).unwrap();
    let r = a.clone().oneshot(r).await.unwrap();
    let codigo = r.status();
    let cuerpo = to_bytes(r.into_body(), 1 << 20).await.unwrap();
    (codigo, serde_json::from_slice(&cuerpo).unwrap_or(Value::Null))
}

pub async fn intentar(a: &Router, correo: &str, clave: &str) -> (StatusCode, Option<String>, Value) {
    let r = Request::post("/api/entrar")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "correo": correo, "clave": clave }).to_string()))
        .unwrap();
    let r = a.clone().oneshot(r).await.unwrap();
    let galleta = r.headers().get(header::SET_COOKIE).map(|v| v.to_str().unwrap().to_owned());
    let codigo = r.status();
    let cuerpo = to_bytes(r.into_body(), 1 << 20).await.unwrap();
    (codigo, galleta, serde_json::from_slice(&cuerpo).unwrap_or(Value::Null))
}

pub async fn entrar(a: &Router, correo: &str) -> String {
    let (codigo, galleta, _) = intentar(a, correo, CLAVE).await;
    assert_eq!(codigo, StatusCode::OK);
    galleta.unwrap().split(';').next().unwrap().to_owned()
}

pub fn m(id: &str, fecha: Option<i64>) -> Nuevo {
    Nuevo {
        identidad: Identidad::Externa(id.into()),
        autor: String::new(),
        propio: false,
        tipo: "texto".into(),
        texto: Some(format!("texto {id}")),
        enviado_en: fecha,
    }
}

pub async fn enviar(a: &Router, ruta: &str, g: &str, cuerpo: Value) -> (StatusCode, Value) {
    let r = Request::post(ruta)
        .header(header::COOKIE, g)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(cuerpo.to_string()))
        .unwrap();
    let r = a.clone().oneshot(r).await.unwrap();
    let codigo = r.status();
    let cuerpo = to_bytes(r.into_body(), 1 << 20).await.unwrap();
    (codigo, serde_json::from_slice(&cuerpo).unwrap_or(Value::Null))
}

pub fn carpeta_archivos() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("orbita-servidor-archivos-{}", std::process::id()))
}
