//! Entiende qué pide un mensaje aunque venga mal escrito («Ola ya listo enbiemelas»). Es una red neuronal pequeña, hecha y
//! entrenada aquí: mira pedazos de palabras, no palabras enteras, y por eso las faltas de ortografía no la pierden.
//!
//! Solo se la consulta cuando las reglas no entendieron. Contra 589 mensajes reales que nunca vio, le ganó a dos modelos ya hechos cien
//! veces más pesados (`docs/RED.md`).

mod rasgos;
mod red;
pub mod ruido;
pub mod semillas;

pub use red::{Ejemplo, Opciones, Red, entrenar};

use std::sync::{Arc, LazyLock, RwLock};

/// La que viene con Órbita: aprendió solo de `semillas.txt`, sin un mensaje de ningún cliente.
static BASE: LazyLock<Arc<Red>> = LazyLock::new(|| Arc::new(Red::abrir(include_bytes!("../base.red")).unwrap_or_default()));
/// La que se usa: la de fábrica o la que se entrenó con los chats de este negocio.
static EN_USO: RwLock<Option<Arc<Red>>> = RwLock::new(None);

pub fn base() -> Arc<Red> {
    BASE.clone()
}

pub fn en_uso() -> Arc<Red> {
    EN_USO.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone().unwrap_or_else(base)
}

/// `None`: vuelve a la de fábrica.
pub fn usar(r: Option<Arc<Red>>) {
    *EN_USO.write().unwrap_or_else(std::sync::PoisonError::into_inner) = r;
}
