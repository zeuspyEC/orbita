//! Antes de escribirle a alguien: si contesta lo que suelen contestar, ¿Órbita sabría seguir? Empezar una charla que después se
//! queda muda es peor que no empezarla (dueño, 22-dic). Es un ensayo: no guarda ni envía nada.

use orbita_datos::flujos::Linea;

use crate::flujos::{Situacion, contestar};
use crate::hilo::{self, Pregunta};

/// De cada diez continuaciones probables, cuántas tiene que saber para que valga la pena empezar.
pub const MINIMO: usize = 8;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Continuidad {
    pub sabe: usize,
    pub de: usize,
    /// Lo que no sabría contestar.
    pub falla: Vec<String>,
}

impl Continuidad {
    pub fn lista(&self) -> bool {
        self.sabe * 10 >= self.de * MINIMO
    }
}

/// Lo que preguntan casi siempre, venga lo que venga (chats reales).
const SIEMPRE: [&str; 7] =
    ["¿cuánto sería lo último?", "¿dónde están ubicados?", "¿acepta mi carro en parte de pago?", "¿a qué hora atienden?", "¿se puede a crédito?", "ok, muchas gracias", "ahorita no, yo le aviso"];
const DEL_DIA: [&str; 5] = ["mañana en la tarde", "el sábado a las 10", "sí, claro", "esta semana no puedo", "no me interesa"];
const DEL_INTERES: [&str; 5] = ["sí", "no, gracias", "¿qué precio tiene?", "me pasa más fotos", "¿cuándo puedo ir a verlo?"];
const DE_LO_QUE_BUSCA: [&str; 5] = ["algo de 5000", "una camioneta", "¿cuál me recomienda?", "me pasa el catálogo", "un automático"];

/// Qué puede contestar a lo que se le acaba de decir.
fn probables(s: &Situacion) -> Vec<String> {
    let suyas: &[&str] = match hilo::pregunta_pendiente(s.historia) {
        Some(Pregunta::Dia | Pregunta::Venir) => &DEL_DIA,
        Some(Pregunta::Interes | Pregunta::Ofrece) => &DEL_INTERES,
        _ => &DE_LO_QUE_BUSCA,
    };
    let mut v: Vec<String> = suyas.iter().chain(&SIEMPRE).map(|t| (*t).to_owned()).collect();
    // Y que pregunte por otro de los que hay.
    if let Some(x) = s.vehiculos.iter().find(|x| x.estado == "disponible") {
        v.push(format!("¿todavía tiene el {}?", x.nombre));
    }
    v
}

/// `dice`: los mensajes que se le mandarían, en orden.
pub fn ensayar(s: &Situacion, dice: &[String]) -> Continuidad {
    let linea = |t: &str, propio, fecha| Linea { texto: Some(t.to_owned()), propio, tipo: "texto".into(), fecha };
    let mut historia: Vec<Linea> = dice.iter().rev().map(|t| linea(t, true, s.ahora)).collect();
    historia.extend(s.historia.iter().cloned());
    let con = |historia: &[Linea]| contestar(&Situacion { historia, primero: false, abierto: true, ahora: s.ahora + 60, ..*s });
    let mut c = Continuidad::default();
    for t in probables(&Situacion { historia: &historia, ..*s }) {
        historia.insert(0, linea(&t, false, s.ahora + 60));
        let d = con(&historia);
        historia.remove(0);
        c.de += 1;
        // Contestar, despedirse o pasar a una persona lo delicado es saber qué hacer. No entender, o no tener qué decir, no.
        let perdida = d.omitida.as_deref().is_some_and(|m| ["No queda claro", "sin regla", "No hay una respuesta", "no tiene mensaje", "está vacío"].iter().any(|x| m.contains(x)));
        if perdida {
            c.falla.push(t);
        } else {
            c.sabe += 1;
        }
    }
    c
}
