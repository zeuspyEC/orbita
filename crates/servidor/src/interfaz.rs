//! Archivos de la interfaz, incrustados al compilar (`build.rs`).

use axum::http::{Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};

static ARCHIVOS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/interfaz.rs"));

fn tipo(ruta: &str) -> &'static str {
    match ruta.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("webmanifest") => "application/manifest+json",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

pub(crate) async fn archivo(metodo: Method, uri: Uri) -> Response {
    let ruta = if uri.path() == "/" { "/index.html" } else { uri.path() };
    if metodo != Method::GET && metodo != Method::HEAD {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    match ARCHIVOS.iter().find(|a| a.0 == ruta) {
        // El nombre de lo que hay en «assets» cambia con su contenido: se puede guardar para siempre.
        Some((_, datos)) if ruta.starts_with("/assets/") => {
            let cache = "public, max-age=31536000, immutable";
            ([(header::CONTENT_TYPE, tipo(ruta)), (header::CACHE_CONTROL, cache)], *datos).into_response()
        }
        Some((_, datos)) => ([(header::CONTENT_TYPE, tipo(ruta))], *datos).into_response(),
        None if ARCHIVOS.is_empty() => {
            (StatusCode::NOT_FOUND, "Este ejecutable se compiló sin la interfaz").into_response()
        }
        None => (StatusCode::NOT_FOUND, "No existe").into_response(),
    }
}
