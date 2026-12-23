//! Copia en disco de cada lote de historial, tal como lo mandó el teléfono.
//!
//! WhatsApp entrega una sola vez el historial de la vinculación. Guardar el original antes de
//! confirmarlo permite volver a importarlo sin pedir otro QR. Contiene conversaciones reales.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};
use whatsapp_rust::waproto::{codec, whatsapp as wa};
use whatsapp_rust::{Client, HistorySyncCaptureHook, async_trait, wacore_binary::zlib_pool};

/// Tope al descomprimir: un archivo dañado no puede agotar la memoria.
const MAXIMO: u64 = 512 * 1024 * 1024;

pub struct Lotes {
    carpeta: PathBuf,
    escrituras: AtomicU64,
}

impl Lotes {
    pub fn abrir(carpeta: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&carpeta)?;
        Ok(Self { carpeta, escrituras: AtomicU64::new(0) })
    }

    /// Guarda el lote y solo vuelve cuando está en disco. El mismo lote da siempre el mismo archivo.
    pub fn guardar(&self, tipo: i32, bytes: &[u8]) -> io::Result<PathBuf> {
        let huella: String = Sha256::digest(bytes).iter().take(12).map(|b| format!("{b:02x}")).collect();
        let nombre = format!("{tipo:02}-{huella}");
        let destino = self.carpeta.join(format!("{nombre}.zlib"));
        if destino.exists() {
            return Ok(destino);
        }
        // Otra extensión hasta que esté completo: un corte no deja un lote a medias que parezca bueno.
        // Con número propio: la librería puede entregar el mismo lote en dos tareas a la vez.
        let n = self.escrituras.fetch_add(1, Ordering::Relaxed);
        let temporal = self.carpeta.join(format!("{nombre}-{n}.parcial"));
        let mut f = File::create(&temporal)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(temporal, &destino)?;
        Ok(destino)
    }

    /// Lotes completos, siempre en el mismo orden.
    pub fn listar(&self) -> io::Result<Vec<PathBuf>> {
        let mut v = vec![];
        for e in fs::read_dir(&self.carpeta)? {
            let ruta = e?.path();
            if ruta.extension().is_some_and(|x| x == "zlib") {
                v.push(ruta);
            }
        }
        v.sort();
        Ok(v)
    }
}

pub fn leer(ruta: &Path) -> io::Result<wa::HistorySync> {
    let crudo = zlib_pool::decompress_zlib_pooled(&fs::read(ruta)?, MAXIMO)?;
    codec::history_sync_decode(&crudo).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))
}

#[async_trait]
impl HistorySyncCaptureHook for Lotes {
    async fn on_history_sync(
        &self,
        _client: Arc<Client>,
        _message_id: &str,
        sync_type: Option<wa::message::HistorySyncType>,
        compressed: &[u8],
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.guardar(sync_type.map_or(99, |t| t as i32), compressed)?;
        Ok(())
    }
}
