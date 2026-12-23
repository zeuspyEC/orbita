//! Lo que la red neuronal (`orbita-red`) entiende de un mensaje que las reglas no reconocieron. Segura, se contesta; si solo le parece,
//! se le pregunta al cliente con naturalidad; si no, nadie adivina.

use orbita_intenciones::cuando::cuando;
use orbita_intenciones::{Intencion, detectar, normalizar};
use orbita_red::en_uso;

use crate::flujos::{Contestacion, Situacion, dudar, frase, omitir, ya_escrita};
use crate::promesas;

/// Medido con mensajes reales que nunca vio: con esta certeza acertó 38 de 38 (`docs/RED.md`).
const SEGURA: f32 = 0.8;
/// Con esta acierta nueve de cada diez: alcanza para preguntar, no para afirmar.
const QUIZA: f32 = 0.5;

/// Lo más probable de un mensaje. Si nombra un día, «viene», «ese día» y «sí» contestan lo mismo, y su certeza se suma: repartida entre las
/// tres, un «ya mi bro mañana estare por ahi» se quedó sin entender (un cliente real, 22-dic).
fn lo_que_mas(red: &orbita_red::Red, t: &str) -> Option<(String, f32)> {
    let v = red.leer(t);
    let mas = v.first().map(|x| (x.0.to_owned(), x.1))?;
    if cuando(&normalizar(t), 0).is_some_and(|c| c.dia.is_some()) {
        let viene: f32 = v.iter().filter(|x| matches!(x.0, "visita" | "dia" | "si")).map(|x| x.1).sum();
        if viene > mas.1 {
            return Some(("visita".into(), viene));
        }
    }
    Some(mas)
}

/// Puede que diga que viene. Solo alcanza si se le acaba de invitar.
pub(crate) fn quiza_viene(textos: &[&str]) -> bool {
    tema(textos).is_some_and(|x| matches!(x.0.as_str(), "visita" | "dia") && x.1 >= QUIZA)
}

/// El tema y qué tan segura está. Varios mensajes seguidos se leen juntos y por separado: manda el más claro.
pub(crate) fn tema(textos: &[&str]) -> Option<(String, f32)> {
    let red = en_uso();
    // El saludo que lo acompaña no dice qué pide.
    let textos: Vec<&str> = textos.iter().copied().filter(|t| detectar(t).is_empty() || detectar(t).iter().any(|i| !i.es_social())).collect();
    let junto = textos.join(" ");
    let mut lee: Vec<&str> = if textos.len() > 1 { textos.clone() } else { vec![] };
    lee.push(&junto);
    let leidos = lee.iter().filter(|t| t.chars().filter(|c| c.is_alphanumeric()).count() >= 3).filter_map(|t| lo_que_mas(&red, t));
    // «Nada» en uno de ellos no tapa lo que pide el otro.
    let v: Vec<(String, f32)> = leidos.collect();
    let pide = v.iter().filter(|x| x.0 != "nada").max_by(|a, b| a.1.total_cmp(&b.1)).filter(|x| x.1 >= QUIZA);
    pide.or_else(|| v.iter().max_by(|a, b| a.1.total_cmp(&b.1))).cloned()
}

fn segura(textos: &[&str]) -> Option<String> {
    tema(textos).filter(|x| x.1 >= SEGURA).map(|x| x.0)
}

/// La intención de las reglas que corresponde, si está segura.
pub(crate) fn intencion(textos: &[&str]) -> Option<Intencion> {
    Intencion::leer(&segura(textos)?)
}

/// Está segura de que dice eso, que no es una intención de las reglas: «aplaza», «avisa», «reserva».
pub(crate) fn dice(textos: &[&str], que: &str) -> bool {
    segura(textos).as_deref() == Some(que)
}

/// Lo que se le contesta cuando ni las reglas ni la base de casos lo entendieron. `None`: la red tampoco.
pub(crate) fn sin_reglas(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    let (tema, certeza) = tema(textos)?;
    let (trato, _) = promesas::trato(s.historia);
    let di = |clave: &str| {
        frase(clave, s, &[("{trato}", trato)]).filter(|x| !ya_escrita(&x.0, s)).map(|(texto, gancho)| Contestacion { texto, gancho, etapa: Some("interesado"), ..Default::default() })
    };
    if certeza >= SEGURA {
        return match tema.as_str() {
            "nada" => Some(omitir("Conversa sin pedir nada")),
            "persona" => Some(dudar("Habla de un trámite o un pago: lo tienes que ver tú")),
            // «No entiendo», después de un precio: no entiende eso, no quién le escribe.
            "aclara" if s.historia.iter().find(|l| l.propio).and_then(|l| l.texto.as_deref()).is_some_and(|t| t.chars().any(|c| c.is_ascii_digit())) => Some(dudar("No entendió lo que le dijiste: explícaselo tú")),
            "aclara" => di("aclara"),
            "otro" => di("otro_tema"),
            _ => None,
        };
    }
    if certeza < QUIZA {
        return None;
    }
    let clave = match tema.as_str() {
        "ubicacion" => "quiza_direccion",
        "fotos" => "quiza_fotos",
        "precio" | "disponible" | "tecnico" | "deuda" | "dato" | "estado" => "quiza_cual",
        "catalogo" | "tipo" | "interes" | "presupuesto" => "quiza_todo",
        "visita" | "dia" | "prueba" | "horario" => "quiza_venir",
        "negociable" | "oferta" => "ultimo_precio",
        _ => return None,
    };
    let (hoy, _) = crate::flujos::proximos_dias(s);
    frase(clave, s, &[("{trato}", trato), ("{dia}", &hoy)]).filter(|x| !ya_escrita(&x.0, s)).map(|(texto, gancho)| Contestacion { texto, gancho, etapa: Some("interesado"), ..Default::default() })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn entiende_lo_que_las_reglas_no() {
        for (t, es) in [("en q sector esq qdan", "ubicacion"), ("mandm fotitoss porfis", "fotos"), ("me anoto con ese carrito, esta bonito", "interes"), ("yo mñana travajo no me da tienpo", "aplaza")] {
            let v = tema(&[t]).unwrap();
            assert!(v.0 == es && v.1 >= QUIZA, "{t}: {v:?}");
        }
        assert_eq!(tema(&["?"]), None);
    }
}
