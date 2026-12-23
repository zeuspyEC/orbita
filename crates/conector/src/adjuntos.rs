//! Baja fotos, audios y documentos, de uno en uno. El contenido ya viene comprobado por su huella.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use orbita_datos::archivos::{self, Falla, MAXIMO, Pendiente};
use orbita_datos::conexiones::Estado;
use orbita_datos::sqlx::{self, PgPool};
use tokio::sync::watch;
use tokio::time::{sleep, timeout};
use whatsapp_rust::download::{ClientDownloadError, DownloadLimits, DownloadParams, MediaType};
use whatsapp_rust::wacore_binary::Jid;
use whatsapp_rust::{Client, MediaRetryResult, MediaReuploadRequest, MessageId, MessageRef};

/// Cada cuánto se mira si alguien pidió uno.
const RONDA: Duration = Duration::from_secs(2);
const ENTRE: Duration = Duration::from_millis(400);
const PLAZO: Duration = Duration::from_secs(180);

pub async fn atender(
    base: PgPool,
    conexion: i64,
    cliente: Arc<Client>,
    mut estado: watch::Receiver<(Estado, Option<&'static str>)>,
    carpeta: PathBuf,
    pedidos: bool,
) {
    loop {
        if estado.wait_for(|e| e.0 == Estado::Conectada).await.is_err() {
            return;
        }
        match ciclo(&base, conexion, &cliente, &carpeta, pedidos).await {
            Ok(true) => sleep(ENTRE).await,
            Ok(false) => sleep(RONDA).await,
            Err(e) => {
                eprintln!("no se pudo anotar una descarga: {e}");
                sleep(RONDA * 5).await;
            }
        }
    }
}

async fn ciclo(base: &PgPool, conexion: i64, cliente: &Client, carpeta: &Path, pedidos: bool) -> sqlx::Result<bool> {
    let Some(p) = archivos::siguiente(base, conexion, pedidos).await? else {
        // Sin nada que alguien espere, el turno de lo que solo tiene el teléfono.
        return if pedidos { archivos::pedir_caducado(base, conexion).await } else { Ok(false) };
    };
    match timeout(PLAZO, bajar(cliente, &p)).await.unwrap_or(Err(Falla::Pasajera)) {
        Ok(datos) => match guardar(carpeta, &p.sha256, &datos) {
            Ok(ruta) => archivos::listo(base, p.id, &ruta, datos.len() as i64).await?,
            Err(e) => {
                eprintln!("no se pudo guardar un archivo: {e}");
                archivos::fallo(base, p.id, Falla::Pasajera).await?;
            }
        },
        Err(f) => {
            println!("archivo sin bajar · {} · {f:?}", p.tipo);
            archivos::fallo(base, p.id, f).await?;
        }
    }
    Ok(true)
}

async fn bajar(cliente: &Client, p: &Pendiente) -> Result<Vec<u8>, Falla> {
    let tipo = || match p.tipo.as_str() {
        "imagen" => MediaType::Image,
        "video" => MediaType::Video,
        "audio" => MediaType::Audio,
        "sticker" => MediaType::Sticker,
        _ => MediaType::Document,
    };
    let tope = || DownloadLimits::new(MAXIMO as u64 + 1024, MAXIMO as u64);
    let bytes = p.bytes.unwrap_or(0) as u64;
    let d = DownloadParams::encrypted(&p.ruta_canal, &p.clave, &p.sha256, &p.huella_canal, bytes, tipo())
        .map_err(|_| Falla::Perdido)?;
    match cliente.download(&d, tope()).await {
        Ok(v) => return Ok(v),
        Err(ClientDownloadError::ReferenceRejected(_)) if p.pedido => {}
        Err(ClientDownloadError::ReferenceRejected(_)) => return Err(Falla::Caducado),
        Err(e) => {
            eprintln!("descarga: {e}");
            return Err(Falla::Pasajera);
        }
    }
    // WhatsApp borra los archivos con el tiempo, pero el teléfono puede tenerlo todavía y volver a subirlo.
    let chat: Jid = p.chat.parse().map_err(|_| Falla::Perdido)?;
    let autor: Option<Jid> = if p.autor.is_empty() { None } else { p.autor.parse().ok() };
    let id = MessageId::new(&*p.mensaje).map_err(|_| Falla::Perdido)?;
    let target = MessageRef::new(&chat, id, autor.as_ref(), p.propio).map_err(|_| Falla::Perdido)?;
    let media_key: &[u8; 32] = p.clave.as_slice().try_into().map_err(|_| Falla::Perdido)?;
    match cliente.media_reupload().request(&MediaReuploadRequest { target, media_key }).await {
        Ok(MediaRetryResult::Success { direct_path, .. }) => {
            let d = DownloadParams::reupload(direct_path, &p.clave, &p.sha256, bytes, tipo()).map_err(|_| Falla::Perdido)?;
            cliente.download(&d, tope()).await.map_err(|_| Falla::Pasajera)
        }
        Ok(MediaRetryResult::NotFound) => Err(Falla::Perdido),
        Ok(_) => Err(Falla::Caducado),
        Err(e) => {
            eprintln!("el teléfono no lo volvió a subir: {e}");
            Err(Falla::SinTelefono)
        }
    }
}

/// Se escribe aparte y se renombra: un corte no deja un archivo a medias con nombre de bueno.
fn guardar(carpeta: &Path, huella: &[u8], datos: &[u8]) -> io::Result<String> {
    let nombre: String = huella.iter().map(|b| format!("{b:02x}")).collect();
    let ruta = format!("{}/{nombre}", &nombre[..2]);
    let destino = carpeta.join(&ruta);
    if destino.metadata().is_ok_and(|m| m.len() == datos.len() as u64) {
        return Ok(ruta);
    }
    std::fs::create_dir_all(carpeta.join(&nombre[..2]))?;
    let parcial = carpeta.join(format!("{ruta}.parcial"));
    std::fs::write(&parcial, datos)?;
    std::fs::rename(parcial, destino)?;
    Ok(ruta)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_guarda_por_huella_y_una_sola_vez() {
        let c = std::env::temp_dir().join(format!("orbita-adjuntos-{}", std::process::id()));
        let ruta = guardar(&c, &[0xab; 32], b"hola").unwrap();
        assert_eq!(ruta, format!("ab/{}", "ab".repeat(32)));
        assert_eq!(guardar(&c, &[0xab; 32], b"hola").unwrap(), ruta);
        assert_eq!(std::fs::read(c.join(&ruta)).unwrap(), b"hola");
        assert_eq!(std::fs::read_dir(c.join("ab")).unwrap().count(), 1, "no quedan restos");
        std::fs::remove_dir_all(c).unwrap();
    }
}
