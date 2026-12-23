//! Qué marca le toca a cada cliente. Una sola, y cambia con lo que pasa: escribe, se interesa, negocia, agenda, se calla.

use orbita_datos::flujos;
use orbita_datos::marcas::{self, Cliente};
use orbita_datos::sqlx::{self, PgPool};
use orbita_intenciones::{Intencion, detectar, tiene_uno};

use crate::{interes, nombres};

/// Cambios por vuelta: la primera vez son todos los clientes, y al teléfono se le llevan de a poco.
const POR_VUELTA: usize = 12;
const DIA: i64 = 24 * 3600;

/// `None`: es de los ignorados, que ya tienen su propia etiqueta.
fn cual(c: &Cliente) -> Option<&'static str> {
    if c.ignorado {
        return None;
    }
    if c.cita {
        return Some("Con cita");
    }
    let etapa = c.etapa.as_deref();
    if etapa == Some("descartado") {
        return Some("No le interesa");
    }
    if c.patio {
        return Some("Atendido en el patio");
    }
    let Some(callado) = c.callado else { return Some("No contesta") };
    let dijo: Vec<Vec<Intencion>> = c.dijo.lines().map(detectar).collect();
    let dice = |v: &[Intencion]| dijo.iter().flatten().any(|i| v.contains(i));
    if c.dijo.lines().any(tiene_uno) || dice(&[Intencion::Vende, Intencion::Cambio]) {
        return Some("Vende o cambia");
    }
    // Con días sin escribir ya no se le nota nada: hay que volver a buscarlo.
    if callado > 5 * DIA {
        return Some("En seguimiento");
    }
    Some(match etapa {
        Some("negociando") => "Negociando",
        _ if dice(&[Intencion::Oferta, Intencion::Negociable, Intencion::Visita, Intencion::Dia]) => "Negociando",
        Some("interesado") => "Interesado",
        _ if c.interes.unwrap_or(0) >= interes::LISTO || dijo.iter().flatten().any(|i| !i.es_social() && !matches!(i, Intencion::Despues | Intencion::Humano | Intencion::Queja)) => "Interesado",
        _ => "En seguimiento",
    })
}

pub async fn ronda(base: &PgPool) -> sqlx::Result<()> {
    for empresa in flujos::empresas(base).await? {
        let cambian = marcas::clientes(base, empresa).await?.into_iter().filter_map(|c| {
            let toca = cual(&c);
            (c.marca.as_deref() != toca).then_some((c, toca))
        });
        for (c, toca) in cambian.take(POR_VUELTA) {
            marcas::poner(base, empresa, c.conversacion, c.marca.as_deref(), toca).await?;
        }
    }
    Ok(())
}

/// Aprende cómo se llama cada quien por lo que se escribió en su chat. El de su perfil de WhatsApp se queda si sirve para saludar.
pub async fn aprender_nombres(base: &PgPool) -> sqlx::Result<()> {
    for empresa in flujos::empresas(base).await? {
        let (_, asesor) = flujos::quienes(base, empresa).await?;
        let mut hecho = 0;
        for (contacto, tiene, propio, texto) in marcas::sin_nombre(base, empresa).await? {
            if hecho == contacto || tiene.as_deref().is_some_and(|n| nombres::de_pila(n, false).is_some()) {
                continue;
            }
            if let Some(n) = nombres::aprendido(&texto, propio, &asesor) {
                marcas::nombrar(base, empresa, contacto, &n).await?;
                hecho = contacto;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn cada_cliente_lleva_la_marca_de_como_va() {
        let c = |dijo: &str, callado: Option<i64>, etapa: Option<&str>| Cliente { dijo: dijo.into(), callado, etapa: etapa.map(str::to_owned), ..Default::default() };
        for (x, m) in [
            (c("", None, None), "No contesta"),
            (c("me ayuda con su catálogo", Some(60), None), "Interesado"),
            (c("me ayuda con su catálogo", Some(9 * DIA), Some("interesado")), "En seguimiento"),
            (c("cuánto sería lo último", Some(60), Some("interesado")), "Negociando"),
            (c("mañana voy", Some(60), None), "Negociando"),
            (c("quiero vender mi moto", Some(9 * DIA), None), "Vende o cambia"),
            (c("reciben moto en parte de pago?", Some(60), Some("negociando")), "Vende o cambia"),
            (c("no me interesa", Some(60), Some("descartado")), "No le interesa"),
            (c("hola", Some(60), None), "En seguimiento"),
        ] {
            assert_eq!(cual(&x), Some(m), "{x:?}");
        }
        assert_eq!(cual(&Cliente { patio: true, ..c("hola", None, None) }), Some("Atendido en el patio"));
        assert_eq!(cual(&Cliente { cita: true, ..c("mañana voy", Some(60), Some("negociando")) }), Some("Con cita"));
        assert_eq!(cual(&Cliente { ignorado: true, ..c("ya compré", Some(60), None) }), None);
        assert!(marcas::MARCAS.iter().all(|m| orbita_datos::etiquetas::motivo_de(m.0).is_none()), "no se confunden con las de ignorar");
    }
}
