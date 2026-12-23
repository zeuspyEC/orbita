//! Lee una captura de pantalla de Messenger o de otra conversación: quién escribió, su teléfono, por cuál carro y qué pidió.
//!
//! Las letras las lee el lector que ya trae Windows, en español: con cinco capturas reales acertó todos los teléfonos, en 0,15 segundos
//! y sin cargar ningún modelo. Lo que significa cada renglón —quién habla, cuál número es del cliente y cuál nuestro— se decide aquí
//! (`captura.rs`), por el lugar que ocupa en la pantalla.

mod captura;
#[cfg(windows)]
mod ojos;

pub use captura::{Captura, interpretar, telefonos};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Renglon {
    pub texto: String,
    /// En proporción al ancho y al alto de la imagen, de 0 a 1.
    pub izquierda: f32,
    pub derecha: f32,
    pub arriba: f32,
    pub abajo: f32,
}

/// Los renglones de una imagen (JPG, PNG…), de arriba abajo.
#[cfg(windows)]
pub fn leer(imagen: &[u8]) -> Result<Vec<Renglon>, String> {
    ojos::leer(imagen).map_err(|e| format!("No se pudo leer la imagen: {}", e.message()))
}

#[cfg(not(windows))]
pub fn leer(_: &[u8]) -> Result<Vec<Renglon>, String> {
    Err("Leer capturas funciona en Windows".into())
}
