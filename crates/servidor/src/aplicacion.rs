//! La aplicación del teléfono la entrega la propia PC, sin tiendas ni nubes: `movil/construir.sh` la deja como `Orbita-3.apk` en la
//! carpeta `movil`, y vale la de número más alto.

use std::path::{Path, PathBuf};

use axum::Json;
use axum::extract::State;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use crate::{Estado, Fallo, Yo};

fn ultima(carpeta: &Path) -> Option<(u32, PathBuf)> {
    std::fs::read_dir(carpeta)
        .ok()?
        .filter_map(|x| {
            let x = x.ok()?;
            let n = x.file_name().to_str()?.strip_prefix("Orbita-")?.strip_suffix(".apk")?.parse().ok()?;
            Some((n, x.path()))
        })
        .max_by_key(|x| x.0)
}

fn buscar(e: &Estado) -> Option<(u32, PathBuf)> {
    ultima(&e.0.carpetas.archivos.as_ref()?.parent()?.join("movil"))
}

/// Qué versión hay para instalar. Nula: todavía ninguna.
pub(crate) async fn ver(State(e): State<Estado>, _yo: Yo) -> Json<Value> {
    Json(json!({ "version": buscar(&e).map(|x| x.0) }))
}

pub(crate) async fn bajar(State(e): State<Estado>, _yo: Yo) -> Result<Response, Fallo> {
    let (_, ruta) = buscar(&e).ok_or(Fallo::NoExiste)?;
    let datos = tokio::fs::read(ruta).await.map_err(|x| Fallo::Interno(x.to_string()))?;
    Ok(([(header::CONTENT_TYPE, "application/vnd.android.package-archive"), (header::CONTENT_DISPOSITION, "attachment; filename=\"Orbita.apk\"")], datos).into_response())
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn vale_la_de_numero_mas_alto() {
        let c = std::env::temp_dir().join(format!("orbita-movil-{}", std::process::id()));
        assert!(super::ultima(&c).is_none(), "sin carpeta no hay aplicación");
        std::fs::create_dir_all(&c).unwrap();
        for n in ["Orbita-2.apk", "Orbita-10.apk", "Orbita-x.apk", "otra-99.apk", "Orbita-11.apk.tmp"] {
            std::fs::write(c.join(n), b"x").unwrap();
        }
        let r = super::ultima(&c);
        std::fs::remove_dir_all(&c).unwrap();
        assert_eq!(r.unwrap().0, 10);
    }
}
