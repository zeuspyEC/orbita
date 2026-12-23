//! Mirar en vivo cómo trabaja Órbita, desde la consola: un renglón por cada cosa que pasa. Sin nombres, teléfonos ni
//! mensajes: solo el número de la conversación y qué se decidió, para poder dejarlo abierto sin exponer a nadie.

use std::time::Duration;

use orbita_datos::flujos;
use orbita_datos::sqlx::{self, PgPool};

/// Minutos que un cliente puede esperar antes de que se avise.
const DEMORA: i32 = 12;

/// Escribe hasta que lo detengan.
pub async fn vigilar(base: &PgPool, empresa: i64) -> sqlx::Result<()> {
    let (mut decision, mut fallo) = flujos::ultimos(base, empresa).await?;
    let mut avisados: Vec<i64> = vec![];
    println!("VIGILANDO empresa {empresa}");
    loop {
        for n in flujos::novedades(base, empresa, decision).await? {
            decision = n.id;
            let que = match (n.resultado.as_str(), n.rescate) {
                ("enviada", false) => "CONTESTA",
                ("enviada", true) => "RETOMA",
                ("observada", _) => "OBSERVA",
                _ if n.ayuda => "PIDE AYUDA",
                _ => "calla",
            };
            let nota = n.puntos.map(|p| format!(" natural {p}")).unwrap_or_default();
            println!("{que} chat {} · ganas {}{nota}{}", n.conversacion, n.interes.unwrap_or(0), n.motivo.map(|m| format!(" · {}", tapar(&m))).unwrap_or_default());
        }
        for (id, conversacion, motivo) in flujos::fallidos(base, empresa, fallo).await? {
            fallo = id;
            println!("NO SALIO chat {conversacion} · {}", tapar(&motivo));
        }
        let esperan = flujos::esperando(base, empresa, DEMORA).await?;
        for (conversacion, minutos) in &esperan {
            if !avisados.contains(conversacion) {
                println!("ESPERA chat {conversacion} · {minutos} minutos sin respuesta");
            }
        }
        avisados = esperan.into_iter().map(|x| x.0).collect();
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

/// Los motivos no llevan datos del cliente, pero uno podría citar una frase suya: van sin números largos y cortos.
fn tapar(t: &str) -> String {
    let mut s: String = t.split('«').next().unwrap_or_default().chars().take(90).collect();
    s = s.split_whitespace().map(|p| if p.chars().filter(char::is_ascii_digit).count() > 6 { "…" } else { p }).collect::<Vec<_>>().join(" ");
    s
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn no_deja_ver_lo_que_dijo_el_cliente() {
        assert_eq!(super::tapar("Lo atiende una persona: se parece a «soy Ana y vivo en…»"), "Lo atiende una persona: se parece a");
        assert_eq!(super::tapar("llamar al 0990000001 ya"), "llamar al … ya");
    }
}
