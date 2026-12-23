//! Pregunta a WhatsApp cómo se llaman los grupos: al conectar, si aparece uno sin nombre y unas veces al día.

use std::sync::Arc;
use std::time::Duration;

use orbita_datos::conexiones::Estado;
use orbita_datos::grupos;
use orbita_datos::sqlx::PgPool;
use tokio::sync::watch;
use tokio::time::{Instant, sleep};
use whatsapp_rust::Client;

const RONDA: Duration = Duration::from_secs(60);
/// Aunque falte alguno (un grupo del que ya se salió), no se insiste más que esto.
const ENTRE: Duration = Duration::from_secs(15 * 60);
const CADA: Duration = Duration::from_secs(6 * 3600);

pub async fn atender(
    base: PgPool,
    empresa: i64,
    conexion: i64,
    cliente: Arc<Client>,
    mut estado: watch::Receiver<(Estado, Option<&'static str>)>,
) {
    let mut ultima: Option<Instant> = None;
    loop {
        if estado.wait_for(|e| e.0 == Estado::Conectada).await.is_err() {
            return;
        }
        let toca = match ultima.map(|u| u.elapsed()) {
            None => true,
            Some(t) => t >= CADA || (t >= ENTRE && grupos::falta_alguno(&base, conexion).await.unwrap_or(false)),
        };
        if toca {
            ultima = Some(Instant::now());
            match cliente.groups().list_participating().await {
                Ok(v) => {
                    let nombres: Vec<_> = v.into_iter().filter_map(|g| Some((g.id.to_string(), g.subject?))).collect();
                    match grupos::nombrar(&base, empresa, conexion, &nombres).await {
                        Ok(0) => {}
                        Ok(n) => println!("nombres de grupos: {n}"),
                        Err(e) => eprintln!("no se pudieron guardar los nombres de los grupos: {e}"),
                    }
                }
                Err(e) => eprintln!("WhatsApp no dio los nombres de los grupos: {e}"),
            }
        }
        sleep(RONDA).await;
    }
}
