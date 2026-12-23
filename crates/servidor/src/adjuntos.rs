//! Entrega las fotos, audios y documentos que ya están en esta PC.

use std::io::{Read, Seek, SeekFrom};

use axum::Json;
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use orbita_datos::{archivos, punto};
use serde_json::{Value, json};

use crate::{Estado, Fallo, Yo};

/// Lo que el navegador puede mostrar sin riesgo. Lo demás se descarga: un HTML o un SVG podría traer un programa.
fn visible(mime: &str) -> Option<&'static str> {
    const SI: [&str; 13] = [
        "image/jpeg", "image/png", "image/webp", "image/gif", "audio/ogg", "audio/mpeg", "audio/mp4", "audio/aac",
        "audio/amr", "audio/wav", "video/mp4", "video/3gpp", "video/webm",
    ];
    let m = mime.split(';').next().unwrap_or("").trim();
    SI.into_iter().find(|s| s.eq_ignore_ascii_case(m))
}

/// Lo que se entrega de una vez si el reproductor pide un tramo: pedirá el siguiente.
const TRAMO: u64 = 2 << 20;

/// `bytes=desde-hasta`, con los extremos incluidos. `None`: entero. `Err`: pide algo que no hay.
fn tramo(pedido: Option<&str>, total: u64) -> Result<Option<(u64, u64)>, ()> {
    let partes = pedido.and_then(|p| p.strip_prefix("bytes=")).filter(|p| !p.contains(',')).and_then(|p| p.split_once('-'));
    let Some((a, b)) = partes else { return Ok(None) };
    let (desde, hasta) = match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(a), Ok(b)) => (a, b),
        (Ok(a), Err(_)) if b.is_empty() => (a, u64::MAX),
        (Err(_), Ok(b)) if a.is_empty() && b > 0 => (total.saturating_sub(b), u64::MAX),
        _ => return Ok(None),
    };
    if desde >= total || hasta < desde {
        return Err(());
    }
    Ok(Some((desde, hasta.min(total - 1).min(desde + TRAMO - 1))))
}

pub async fn ver(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>, h: HeaderMap) -> Result<Response, Fallo> {
    let g = archivos::ver(&e.0.base, &yo.persona, id).await?.ok_or(Fallo::NoExiste)?;
    let (Some(carpeta), Some(ruta)) = (&e.0.carpetas.archivos, g.ruta) else { return Err(Fallo::NoExiste) };
    let Ok(mut f) = std::fs::File::open(carpeta.join(ruta)) else {
        archivos::falta(&e.0.base, id).await?;
        return Err(Fallo::NoExiste);
    };
    // Un punto en el mapa no se descarga: se abre en el mapa.
    if g.mime.as_deref() == Some(punto::MIME) {
        let mut t = String::new();
        f.take(4096).read_to_string(&mut t).map_err(|x| Fallo::Interno(x.to_string()))?;
        let p = punto::Punto::abrir(&t).ok_or(Fallo::NoExiste)?;
        return Ok((StatusCode::FOUND, [(header::LOCATION, p.enlace())]).into_response());
    }
    let interno = |x: std::io::Error| Fallo::Interno(x.to_string());
    let total = f.metadata().map_err(interno)?.len();
    let t = match tramo(h.get(header::RANGE).and_then(|v| v.to_str().ok()), total) {
        Ok(t) => t,
        Err(()) => {
            return Ok((StatusCode::RANGE_NOT_SATISFIABLE, [(header::CONTENT_RANGE, format!("bytes */{total}"))]).into_response());
        }
    };
    let (desde, cuantos) = t.map_or((0, total), |(a, b)| (a, b - a + 1));
    let datos = tokio::task::spawn_blocking(move || {
        let mut datos = Vec::with_capacity(cuantos as usize);
        f.seek(SeekFrom::Start(desde))?;
        f.take(cuantos).read_to_end(&mut datos)?;
        Ok(datos)
    })
    .await
    .map_err(|x| Fallo::Interno(x.to_string()))?
    .map_err(interno)?;

    let mime = g.mime.as_deref().and_then(visible);
    let letra = |b: u8| if b.is_ascii_alphanumeric() || b"-._".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") };
    let nombre: String = g.nombre.as_deref().unwrap_or("archivo").bytes().map(letra).collect();
    let modo = if mime.is_some() { "inline" } else { "attachment" };
    let mut r = Response::builder()
        .header(header::CONTENT_TYPE, mime.unwrap_or("application/octet-stream"))
        .header(header::CONTENT_DISPOSITION, format!("{modo}; filename*=UTF-8''{nombre}"))
        .header(header::ACCEPT_RANGES, "bytes")
        // Tras salir no debe quedar en el disco del navegador.
        .header(header::CACHE_CONTROL, "private, no-store");
    if let Some((a, b)) = t {
        r = r.status(StatusCode::PARTIAL_CONTENT).header(header::CONTENT_RANGE, format!("bytes {a}-{b}/{total}"));
    }
    r.body(Body::from(datos)).map_err(|x| Fallo::Interno(x.to_string()))
}

pub async fn pedir(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    if !archivos::pedir(&e.0.base, &yo.persona, id).await? {
        return Err(Fallo::NoExiste);
    }
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn solo_se_muestra_lo_inofensivo() {
        assert_eq!(visible("audio/ogg; codecs=opus"), Some("audio/ogg"));
        assert_eq!(visible("IMAGE/JPEG"), Some("image/jpeg"));
        for m in ["text/html", "image/svg+xml", "application/pdf", "", "image/jpeg/x"] {
            assert_eq!(visible(m), None, "{m}");
        }
    }

    #[test]
    fn tramos() {
        assert_eq!(tramo(None, 10), Ok(None));
        assert_eq!(tramo(Some("bytes=0-"), 10), Ok(Some((0, 9))));
        assert_eq!(tramo(Some("bytes=2-4"), 10), Ok(Some((2, 4))));
        assert_eq!(tramo(Some("bytes=-3"), 10), Ok(Some((7, 9))));
        assert_eq!(tramo(Some("bytes=0-"), TRAMO * 3), Ok(Some((0, TRAMO - 1))));
        assert_eq!(tramo(Some("bytes=10-"), 10), Err(()));
        assert_eq!(tramo(Some("bytes=0-"), 0), Err(()));
        assert_eq!(tramo(Some("bytes=1-2,4-5"), 10), Ok(None));
        assert_eq!(tramo(Some("bytes=x-"), 10), Ok(None));
    }
}
