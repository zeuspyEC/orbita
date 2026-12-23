//! Apaga los mensajes temporales: lo que se habla con un cliente no se puede perder a los siete días. En los chats que los tienen, de a
//! uno; y en los que abre el negocio, antes del primer mensaje.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use orbita_datos::conexiones::Estado;
use orbita_datos::sqlx::PgPool;
use orbita_datos::temporales;
use orbita_whatsapp::lotes::{self, Lotes};
use tokio::sync::watch;
use tokio::time::sleep;
use whatsapp_rust::Client;
use whatsapp_rust::wacore_binary::Jid;

/// Entre un chat y otro.
const RONDA: Duration = Duration::from_secs(40);

pub async fn atender(base: PgPool, conexion: i64, cliente: Arc<Client>, mut estado: watch::Receiver<(Estado, Option<&'static str>)>, carpeta: std::path::PathBuf) {
    if temporales::sin_mirar(&base, conexion).await.unwrap_or(false) {
        match del_historial(&carpeta) {
            Ok(v) if !v.is_empty() => match temporales::del_historial(&base, conexion, &v).await {
                Ok(n) => println!("mensajes temporales: {n} chats según el historial"),
                Err(e) => eprintln!("mensajes temporales: {e}"),
            },
            Ok(_) => {}
            Err(e) => eprintln!("mensajes temporales: no se pudo leer el historial: {e}"),
        }
    }
    loop {
        if estado.wait_for(|e| e.0 == Estado::Conectada).await.is_err() {
            return;
        }
        match temporales::por_apagar(&base, conexion).await {
            Ok(Some((conversacion, chat))) => apagar(&base, &cliente, conversacion, &chat).await,
            Ok(None) => {}
            Err(e) => eprintln!("mensajes temporales: {e}"),
        }
        sleep(RONDA).await;
    }
}

/// Los que ya se sabe si los tenían o no al vincular.
fn del_historial(carpeta: &Path) -> std::io::Result<Vec<(String, i32)>> {
    let mut v = vec![];
    for ruta in Lotes::abrir(carpeta.join("lotes"))?.listar()? {
        for c in lotes::leer(&ruta)?.conversations {
            let s = c.ephemeral_expiration.unwrap_or(0);
            if s > 0 && (c.id.ends_with("@lid") || c.id.ends_with("@s.whatsapp.net")) {
                v.push((c.id, i32::try_from(s).unwrap_or(i32::MAX)));
            }
        }
    }
    Ok(v)
}

async fn apagar(base: &PgPool, cliente: &Client, conversacion: i64, chat: &str) {
    let bien = match chat.parse::<Jid>() {
        Ok(j) => match cliente.set_chat_disappearing_timer(j, 0).await {
            Ok(_) => true,
            Err(e) => {
                eprintln!("mensajes temporales: no se pudieron apagar en la conversación {conversacion}: {e}");
                false
            }
        },
        Err(_) => false,
    };
    if bien {
        println!("mensajes temporales apagados en la conversación {conversacion}");
    }
    if let Err(e) = temporales::hecho(base, conversacion, bien).await {
        eprintln!("mensajes temporales: {e}");
    }
}

/// Antes del primer mensaje a quien nunca nos ha escrito. Si falla, el mensaje sale igual.
pub async fn antes_de_abrir(base: &PgPool, cliente: &Client, mensaje: i64, chat: &str) {
    match temporales::antes_de_abrir(base, mensaje).await {
        Ok(Some(c)) => apagar(base, cliente, c, chat).await,
        Ok(None) => {}
        Err(e) => eprintln!("mensajes temporales: {e}"),
    }
}
