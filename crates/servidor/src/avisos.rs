//! Lo que le conviene ver al dueño, por prioridad: lo piden la pantalla y la aplicación del teléfono.

use std::time::Duration;

use axum::Json;
use axum::extract::{Path, Query, State};
use orbita_datos::avisos;
use orbita_datos::sesiones::Rol;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Estado, Fallo, Yo};

/// Lo más que se espera por algo nuevo, en segundos.
const ESPERA: u64 = 240;

#[derive(Deserialize)]
pub(crate) struct Desde {
    /// El último que ya tiene.
    #[serde(default)]
    desde: i64,
    /// Si no hay nada nuevo, cuántos segundos esperar por algo antes de contestar: así el teléfono no pregunta a cada rato.
    #[serde(default)]
    espera: u64,
}

pub(crate) async fn ver(State(e): State<Estado>, yo: Yo, Query(d): Query<Desde>) -> Result<Json<Value>, Fallo> {
    // Quien no es el dueño también puede usar la aplicación, pero estos avisos no son para esa persona.
    let suyos = yo.persona.rol == Rol::Dueno;
    let desde = if d.desde > avisos::ultimo(&e.0.base, yo.persona.empresa).await? { 0 } else { d.desde };
    let mut v = vec![];
    for vuelta in 0..=d.espera.min(ESPERA) / 3 {
        if vuelta > 0 {
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
        if suyos {
            v = avisos::desde(&e.0.base, yo.persona.empresa, desde, 100).await?;
        }
        if !v.is_empty() {
            break;
        }
    }
    Ok(Json(json!(v.iter().map(|a| json!({
        "id": a.id, "conversacion": a.conversacion, "cliente": a.cliente, "telefono": a.telefono, "nivel": a.nivel, "texto": a.texto, "dijo": a.dijo, "fecha": a.creado * 1000, "visto": a.visto,
    })).collect::<Vec<_>>())))
}

/// Ya vio lo de ese chat.
pub(crate) async fn vistos(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    avisos::vistos(&e.0.base, yo.persona.empresa, id).await?;
    Ok(Json(json!({ "ok": true })))
}
