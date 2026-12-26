//! Ponerse al día: qué necesita cada cliente que Órbita no pudo darle, dicho en una frase («Quiere la copia de la matrícula»). El dueño abre la lista el día
//! que trabaja, y se quita sola cuando lo atiende (dueño, 25-dic).

use std::sync::LazyLock;

use axum::Json;
use axum::extract::{Path, State};
use orbita_datos::pendientes::{self, Pendiente};
use orbita_datos::sqlx::{self, PgPool};
use orbita_intenciones::{Regex, normalizar, patron, vendedor as pregunta};
use serde_json::{Value, json};

use crate::{Estado, Fallo, Yo, flujos as motor};

/// Qué papel, foto o video pide que le manden, o si quiere que lo llamen. `true`: hay que mandárselo, no basta con escribirle.
pub(crate) fn que_necesita(texto: &str) -> Option<(String, bool)> {
    // Pide, no ofrece: «yo le envío las fotos» son las suyas.
    static OFRECE: LazyLock<Regex> = LazyLock::new(|| {
        patron(
            r"\b(te|le|les|ya|yo|ahi) (te |le |les |la |las |lo |los )?(envio|envie|mando|mande|paso|pase|estoy enviando|estoy mandando|voy a (enviar|mandar))\b|\b(mi|mis) (matricula|papeles|documentos|fotos?|videos?)\b",
        )
    });
    static PAPEL: LazyLock<Regex> = LazyLock::new(|| {
        patron(
            r"\b(copia|foto\w*|imagen|captura|pdf)( \w+){0,3} (matricula|contrato|papeles|documentos|factura)\b|\b(mand\w*|envi\w*|pas[ae]|pas[ae][rnms]\w*|muestr\w*|compart\w*|facilit\w*|regal\w*)( \w+){0,4} (la|el|los|una?) (matricula|contrato|papeles|documentos|factura)\b",
        )
    });
    static VIDEO: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(mand|envi|pas[ae]|tien|quier|quisier|gustaria|grab|hag|hac|podria|pued|hay|regal|necesit|compart)\w*( \w+){0,4} (video|videos|videito|videitos)\b")
    });
    static FOTO: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\bfot\w+( \w+){0,6} (motor|dentro|interior|interiores|interno|interna|internas|tablero|asientos|llantas|cajuela|balde|chasis|tapiceria|techo|placa)\b")
    });
    let t = normalizar(texto).replace([',', '.', ';', ':'], " ").split_whitespace().collect::<Vec<_>>().join(" ");
    let tiene = |x: &[&str]| x.iter().any(|x| t.contains(x));
    if orbita_intenciones::foto_de_la_persona(&t) {
        return Some(("Quiere una foto tuya en el patio".into(), true));
    }
    let mut v: Vec<&str> = vec![];
    if !OFRECE.is_match(&t) {
        if let Some(m) = PAPEL.find(&t).map(|m| m.as_str()) {
            v.push(if m.contains("matricula") {
                "la copia de la matrícula"
            } else if m.contains("contrato") {
                "la copia del contrato"
            } else if m.contains("factura") {
                "la factura"
            } else {
                "la foto de los papeles"
            });
        }
        if VIDEO.is_match(&t) && !tiene(&["video electric", "videos electric", "vi el video", "vi un video", "vi su video"]) {
            v.push("un video del vehículo");
        }
        if FOTO.is_match(&t) {
            const PARTES: [(&[&str], &str); 6] = [
                (&["dentro", "interior", "intern", "asientos", "tapiceria"], "fotos de cómo está por dentro"),
                (&["motor"], "la foto del motor"),
                (&["tablero"], "la foto del tablero"),
                (&["llantas"], "la foto de las llantas"),
                (&["cajuela", "balde"], "la foto de la parte de atrás"),
                (&["chasis", "techo", "placa"], "la foto de esa parte"),
            ];
            v.extend(PARTES.iter().filter(|x| tiene(x.0)).map(|x| x.1));
        }
    }
    let llamar = pregunta::pide_llamada(texto);
    let pide = match v[..] {
        [] => return llamar.then(|| ("Quiere que lo llames".into(), false)),
        [una] => una.to_owned(),
        [.., ultima] => format!("{} y {ultima}", v[..v.len() - 1].join(", ")),
    };
    Some((format!("Quiere {pide}{}", if llamar { ", y que lo llames" } else { "" }), true))
}

/// De lo que Órbita le cuenta al dueño, qué es una tarea suya y qué es solo para saberlo.
fn le_toca(texto: &str) -> bool {
    const EMPIEZA: [&str; 17] = [
        "No queda claro qué pide",
        "Mandó un audio que no se entiende",
        "Quiere un video",
        "Quiere fotos",
        "Quiere más fotos",
        "Quiere reservar",
        "Pide ",
        "Pidió ",
        "Falta un dato",
        "Te llamó",
        "Pregunta algo de",
        "Pregunta por la placa",
        "Pregunta por números",
        "Mandó fotos del vehículo",
        "Mandó la matrícula",
        "Confírmale",
        "Espera que le digas",
    ];
    const DICE: [&str; 6] = ["contéstale tú", "díselo tú", "mándaselas tú", "falta que lo verifiques", "que lo veas tú", "revisa si"];
    const HECHO: [&str; 3] = ["ya se lo dije", "ya se lo confirmé", "ya se lo pregunté"];
    !HECHO.iter().any(|x| texto.contains(x)) && (EMPIEZA.iter().any(|x| texto.starts_with(x)) || DICE.iter().any(|x| texto.contains(x)))
}

fn revisar(texto: &str, para_ti: bool, dijo: Option<&str>) -> (String, bool) {
    if !para_ti && !le_toca(texto) {
        return (String::new(), false);
    }
    let mandar = ["Quiere un video", "Quiere fotos", "Quiere más fotos", "Pide fotos"].iter().any(|x| texto.starts_with(x));
    // «No queda claro qué pide» no dice qué necesita: si se sabe por lo que escribió, eso.
    dijo.and_then(que_necesita).filter(|x| !mandar && x.1).unwrap_or_else(|| (texto.replace(" de el ", " del "), mandar))
}

/// Mira lo nuevo, aunque a ese chat no le conteste Órbita, y quita lo que ya se atendió.
pub async fn ronda(base: &PgPool) -> sqlx::Result<()> {
    for a in pendientes::sin_revisar(base).await? {
        let (necesita, mandar) = revisar(&a.texto, a.para_ti, a.dijo.as_deref());
        pendientes::revisado(base, a.id, &necesita, mandar).await?;
    }
    for e in pendientes::sin_mirar(base).await? {
        let que = que_necesita(&e.texto);
        pendientes::mirado(base, &e, que.as_ref().map(|x| (x.0.as_str(), x.1))).await?;
    }
    pendientes::quitar_atendidos(base, None).await.map(|_| ())
}

/// Uno por cliente: todo lo que necesita, sin repetir, con lo último que dijo de eso y desde cuándo espera.
fn por_cliente(v: &[Pendiente]) -> Vec<Value> {
    let mut chats: Vec<(i64, Vec<&Pendiente>)> = vec![];
    for p in v {
        match chats.iter_mut().find(|x| x.0 == p.conversacion) {
            Some(x) => x.1.push(p),
            None => chats.push((p.conversacion, vec![p])),
        }
    }
    let uno = |(chat, suyos): (i64, Vec<&Pendiente>)| {
        let mut necesita: Vec<&str> = vec![];
        for p in &suyos {
            // «La copia de la matrícula» y «la copia de la matrícula, y que lo llames»: queda la que lo dice todo.
            if !necesita.iter().any(|x| x.starts_with(p.necesita.as_str())) {
                necesita.retain(|x| !p.necesita.starts_with(x));
                necesita.push(&p.necesita);
            }
        }
        json!({
            "conversacion": chat, "cliente": suyos[0].cliente, "telefono": suyos[0].telefono, "necesita": necesita,
            "dijo": suyos.iter().max_by_key(|p| p.desde).and_then(|p| p.dijo.as_deref()),
            "desde": suyos.iter().map(|p| p.desde).min().unwrap_or_default() * 1000,
            "mandar": suyos.iter().any(|p| p.mandar), "urgente": suyos.iter().any(|p| p.nivel == 3),
        })
    };
    chats.into_iter().map(uno).collect()
}

pub(crate) async fn ver(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    motor::dueno(&yo)?;
    pendientes::quitar_atendidos(&e.0.base, Some(yo.persona.empresa)).await?;
    Ok(Json(json!(por_cliente(&pendientes::listar(&e.0.base, yo.persona.empresa).await?))))
}

pub(crate) async fn atendido(State(e): State<Estado>, yo: Yo, Path(conversacion): Path<i64>) -> Result<Json<Value>, Fallo> {
    motor::dueno(&yo)?;
    if pendientes::atendido(&e.0.base, yo.persona.empresa, conversacion).await? == 0 {
        return Err(Fallo::NoExiste);
    }
    ver(State(e), yo).await
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn dice_exactamente_que_necesita() {
        for (t, que) in [
            ("necesito que me pasen la copia de la matrícula", "Quiere la copia de la matrícula"),
            ("envíeme la foto de la matrícula y después me llama", "Quiere la copia de la matrícula, y que lo llames"),
            ("me puede enviar una foto de los papeles", "Quiere la foto de los papeles"),
            ("quisiera un videito del gris si se puede", "Quiere un video del vehículo"),
            ("más fotos del gris por dentro y del motor", "Quiere fotos de cómo está por dentro y la foto del motor"),
            ("tiene foto del tablero?", "Quiere la foto del tablero"),
            ("mándeme una foto suya ahí en el patio", "Quiere una foto tuya en el patio"),
            ("hay fotitos del gris por dentro?", "Quiere fotos de cómo está por dentro"),
            ("me puede llamar?", "Quiere que lo llames"),
        ] {
            assert_eq!(que_necesita(t).map(|x| x.0).as_deref(), Some(que), "{t}");
        }
        for t in [
            "cuánto debe de matrícula?",
            "ya le envío las fotos del motor más tardecito",
            "le mando la foto de mi matrícula",
            "sirven los videos eléctricos y el techo?",
            "vi el video en TikTok",
            "me llamó la atención la camioneta",
            "todos los papeles al día para que no tenga problema",
            "me manda fotos?",
            "antes pasaba la revisión con los papeles viejos",
            "buenas tardes",
        ] {
            assert_eq!(que_necesita(t), None, "{t}");
        }
    }

    #[test]
    fn junta_lo_de_un_cliente_sin_repetir() {
        let p = |necesita: &str, desde| Pendiente { id: desde, conversacion: 1, cliente: None, telefono: None, necesita: necesita.into(), mandar: true, nivel: 2, dijo: Some(format!("dijo {desde}")), desde };
        let v = por_cliente(&[p("Quiere la copia de la matrícula", 1), p("Quiere la copia de la matrícula, y que lo llames", 2), p("Quiere la copia de la matrícula", 3)]);
        assert_eq!(v.len(), 1);
        assert_eq!((v[0]["necesita"].clone(), v[0]["desde"].clone(), v[0]["dijo"].clone()), (json!(["Quiere la copia de la matrícula, y que lo llames"]), json!(1000), json!("dijo 3")));
    }

    #[test]
    fn separa_la_tarea_de_la_noticia() {
        for t in [
            "Quiere venir el viernes 3, ya se lo confirmé",
            "Quiere rebaja por el Cometa. Se lo dejé en $5.000",
            "Pregunta por llevarse el Cometa: ya se lo dije",
            "Dice que viene ahora mismo",
        ] {
            assert_eq!(revisar(t, false, None).0, "", "{t}");
        }
        let v = |t: &str, para_ti, dijo| revisar(t, para_ti, Some(dijo));
        assert_eq!(v("Quiere un video de el Marca Cometa: grábalo y mándaselo", false, "un video"), ("Quiere un video del Marca Cometa: grábalo y mándaselo".into(), true));
        assert_eq!(v("No queda claro qué pide", true, "mándeme la foto de la matrícula"), ("Quiere la copia de la matrícula".into(), true));
        assert_eq!(v("No queda claro qué pide", true, "ajá y entonces"), ("No queda claro qué pide".into(), false));
    }
}
