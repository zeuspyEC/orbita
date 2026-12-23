//! Tiempo real. Un aviso dice qué conversación cambió, nunca su contenido.
//!
//! Una sesión vencida no puede seguir recibiendo avisos por tener la conexión abierta: la sesión
//! y el permiso se comprueban de nuevo en cada aviso, y cada pocos segundos aunque no haya ninguno.

use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, header};
use axum::response::Response;
use orbita_datos::mensajes::CANAL_AVISOS;
use orbita_datos::sqlx::{self, PgPool, postgres::PgListener};
use orbita_datos::{bandeja, sesiones};
use serde_json::json;
use tokio::sync::broadcast::{self, error::RecvError};

use crate::{Estado, Fallo, Yo};

const REVISION: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy)]
pub(crate) enum Aviso {
    Cambio { empresa: i64, conversacion: i64, estado: bool },
    /// Cambió el estado de un número o cuenta.
    Conexion { empresa: i64 },
    /// Pudo perderse algo: hay que volver a pedir la bandeja.
    Recargar,
}

fn leer(texto: &str) -> Option<Aviso> {
    if let Some(e) = texto.strip_suffix(":conexion") {
        return Some(Aviso::Conexion { empresa: e.parse().ok()? });
    }
    let mut partes = texto.split(':');
    let mut numero = || partes.next()?.parse().ok();
    let (empresa, conversacion) = (numero()?, numero()?);
    Some(Aviso::Cambio { empresa, conversacion, estado: partes.next() == Some("estado") })
}

pub(crate) async fn escuchar(base: &PgPool, avisos: broadcast::Sender<Aviso>) -> sqlx::Result<()> {
    let mut oyente = PgListener::connect_with(base).await?;
    oyente.listen(CANAL_AVISOS).await?;
    tokio::spawn(async move {
        loop {
            let aviso = match oyente.try_recv().await {
                Ok(Some(n)) => match leer(n.payload()) {
                    Some(a) => a,
                    None => continue,
                },
                // Se cortó y volverá a conectarse solo. Lo ocurrido entre medias no se recibe.
                Ok(None) => Aviso::Recargar,
                Err(sqlx::Error::PoolClosed) => return,
                Err(e) => {
                    eprintln!("avisos de la base: {e}");
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    Aviso::Recargar
                }
            };
            // Sin nadie conectado no hay a quién avisar: no es un error.
            let _ = avisos.send(aviso);
        }
    });
    Ok(())
}

pub(crate) async fn conectar(
    State(e): State<Estado>,
    yo: Yo,
    h: HeaderMap,
    subida: WebSocketUpgrade,
) -> Result<Response, Fallo> {
    // Otra página no puede abrir el tiempo real con la sesión de esta.
    let texto = |n| h.get(n).and_then(|v| v.to_str().ok());
    let mismo = match texto(header::ORIGIN) {
        Some(o) => o.split_once("://").map(|(_, sitio)| sitio) == texto(header::HOST),
        None => true,
    };
    if !mismo {
        return Err(Fallo::Invalido("Origen no permitido"));
    }
    let avisos = e.0.avisos.subscribe();
    Ok(subida.max_message_size(1024).on_upgrade(move |s| atender(s, e, yo.huella, avisos)))
}

async fn atender(mut s: WebSocket, e: Estado, huella: Vec<u8>, mut avisos: broadcast::Receiver<Aviso>) {
    let mut reloj = tokio::time::interval(REVISION);
    loop {
        let aviso = tokio::select! {
            a = avisos.recv() => match a {
                Ok(a) => Some(a),
                Err(RecvError::Lagged(_)) => Some(Aviso::Recargar),
                Err(RecvError::Closed) => break,
            },
            _ = reloj.tick() => None,
            m = s.recv() => match m {
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                _ => continue,
            },
        };
        // Si la base no contesta, se corta: ante la duda no se entrega nada.
        let Ok(Some(p)) = sesiones::persona(&e.0.base, &huella).await else { break };
        let texto = match aviso {
            None => {
                if s.send(Message::Ping(Default::default())).await.is_err() {
                    return;
                }
                continue;
            }
            Some(Aviso::Recargar) => json!({ "tipo": "recargar" }),
            Some(Aviso::Conexion { empresa }) if empresa != p.empresa => continue,
            Some(Aviso::Conexion { .. }) => json!({ "tipo": "conexion" }),
            Some(Aviso::Cambio { empresa, .. }) if empresa != p.empresa => continue,
            Some(Aviso::Cambio { conversacion, estado, .. }) => {
                match bandeja::puede_ver(&e.0.base, &p, conversacion).await {
                    Ok(true) => json!({ "tipo": "cambio", "conversacion": conversacion }),
                    // Quizá la tenía en su lista y otra persona la tomó: que la vuelva a pedir, sin decirle cuál.
                    Ok(false) if estado => json!({ "tipo": "recargar" }),
                    Ok(false) => continue,
                    Err(_) => break,
                }
            }
        };
        if s.send(Message::Text(texto.to_string().into())).await.is_err() {
            return;
        }
    }
    let _ = s.send(Message::Close(None)).await;
}
