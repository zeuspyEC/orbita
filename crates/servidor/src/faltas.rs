//! Que el catálogo en PDF esté a mano antes de que lo pidan, y anotar cada vez que un cliente lo pidió y no se podía mandar
//! (pedido del dueño, 22-dic). Se anota lo atienda quien lo atienda: Órbita, una persona o nadie todavía.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use orbita_datos::sqlx::{self, PgPool};
use orbita_datos::{catalogo, faltas};
use orbita_intenciones::{Intencion, detectar};

use crate::{Carpetas, pdf};

const RONDA: Duration = Duration::from_secs(10);

/// Mira lo recién llegado. `vistos` son los mensajes ya mirados.
pub async fn ronda(base: &PgPool, c: &Carpetas, vistos: &mut HashSet<i64>) -> sqlx::Result<()> {
    let llegados = faltas::llegados(base).await?;
    let mut falta: HashMap<i64, Option<String>> = HashMap::new();
    for l in llegados.iter().filter(|l| !vistos.contains(&l.mensaje) && detectar(&l.texto).contains(&Intencion::Catalogo)) {
        // Una vez por ronda: varios que lo piden a la vez reciben la misma respuesta.
        let motivo = match falta.entry(l.empresa) {
            Entry::Occupied(x) => x.into_mut(),
            Entry::Vacant(x) => x.insert(pdf::general(base, c, l.empresa).await.err()),
        };
        if let Some(m) = motivo
            && faltas::anotar(base, l, m).await?
        {
            println!("pidieron el catálogo y no había: {m}");
        }
    }
    *vistos = llegados.iter().map(|l| l.mensaje).collect();
    Ok(())
}

/// Mientras el servidor esté encendido. Aparte de las respuestas: una descarga lenta no hace esperar a nadie.
pub async fn mantener(base: PgPool, c: Carpetas) {
    let mut vistos = HashSet::new();
    let mut vuelta = 0u32;
    loop {
        tokio::time::sleep(RONDA).await;
        // Cada cinco minutos se trae el PDF si es otro: así sale al instante cuando lo piden.
        if vuelta.is_multiple_of(30) {
            for f in catalogo::fuentes(&base).await.unwrap_or_default() {
                let _ = pdf::general(&base, &c, f.empresa_id).await;
            }
        }
        if vuelta % 12 == 1
            && let Err(e) = crate::marcas::aprender_nombres(&base).await
        {
            eprintln!("nombres: {e}");
        }
        // Cada medio minuto, la marca de cada cliente.
        if vuelta % 3 == 1
            && let Err(e) = crate::marcas::ronda(&base).await
        {
            eprintln!("marcas: {e}");
        }
        if let Err(e) = ronda(&base, &c, &mut vistos).await {
            eprintln!("catálogo que faltó: {e}");
        }
        vuelta = vuelta.wrapping_add(1);
    }
}
