//! Lo que el dueño le dice a Órbita con sus palabras sobre los días de atención: «hoy no se atiende, hay un programa», «el 24 y el 25 sí»,
//! «mañana cerramos a las 2». Aquí solo se entiende; aplicarlo es del servidor.

use std::sync::LazyLock;

use crate::cuando::{del_mes, dias_que_nombra};
use crate::{Regex, normalizar, patron};

/// Ese día se atiende así.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Orden {
    pub dia: i64,
    pub atiende: bool,
    /// Minutos del día, si dijo otra hora.
    pub desde: Option<i32>,
    pub hasta: Option<i32>,
}

const MEDIODIA: i32 = 12 * 60;
/// «Trabajo», en singular, no: también lo dice quien escribe haciéndose pasar por un cliente («mañana trabajo hasta las 6»).
const ATENDER: &str = r"(?:atender\w*|atiend[oea]|atendemos|abrir\w*|abro|abre|abrimos|trabajamos|trabaja|trabajar|trabajaremos|atencion)";
const ANTES: &str = r"(?:(?:se|nos|les|le|vamos|voy|va|van|podemos|puedo|podre|puede|podra|poder|a|hay|habra|tenemos|estar|estaremos|ya) ){0,5}";
const DIA: &str = "lunes|martes|miercoles|jueves|viernes|sabado|domingo";
const HORA: &str = r"las? (\d{1,2})(?:[:h.](\d{2}))?( y media)?(?: ?(am|pm)| de la (manana|tarde|noche))?";

/// «No se va a atender», «no atiendo», «está cerrado», «no me agendes a nadie».
static NO: LazyLock<Regex> = LazyLock::new(|| {
    patron(&format!(
        r"\bno {ANTES}{ATENDER}\b|\b(?:esta|estara|estamos|estaremos|va a estar|queda) cerrado\b|\bno (?:hay|habra) (?:nadie|patio)\b|\bno (?:me )?(?:agend|recib|cit|program)(?:es|as|en|an|e|imos|emos)\b"
    ))
});
/// «Sí se va a atender», «sí atendemos», «hoy atiendo», «agéndalos para el 24».
static SI: LazyLock<Regex> = LazyLock::new(|| patron(&format!(r"\bsi {ANTES}{ATENDER}\b|\b(?:atiendo|atendemos|atendere|atenderemos|abrimos|abro|trabajamos)\b|\bagend[ae](?:l[oea]s?|me|melos?)? (?:para|a|el)\b")));
/// «Atendemos hasta las 2», «cerramos a las 3 de la tarde».
static HASTA: LazyLock<Regex> = LazyLock::new(|| {
    patron(&format!(r"\b(?:(?:atiend\w+|atendemos|atender\w*|abiert[oa]|abro|abrimos|trabajamos|solo|esta(?:mos)?)\b.{{0,30}}?\bhasta|(?:cierro|cerramos|cerrar\w*|se cierra)\b.{{0,30}}?\ba) {HORA}"))
});
static HASTA_MEDIODIA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:hasta|al?|cerramos a[l]?) (?:el )?medio ?dia\b"));
/// «Abrimos a las 10», «desde las 10».
static DESDE: LazyLock<Regex> = LazyLock::new(|| patron(&format!(r"\b(?:(?:abro|abrimos|abrir\w*|abre)\b(?: (?:recien|ya|solo|manana|hoy))* ?a|desde|a partir de) {HORA}")));
/// «Solo en la tarde», «en la mañana no».
static SOLO_TARDE: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:solo|solamente|nomas) (?:en|por|a) la tarde\b|\ben la tarde (?:si|nomas)\b"));
static SOLO_MANANA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:solo|solamente|nomas) (?:en|por|a) la manana\b|\ben la manana (?:si|nomas)\b"));
static MEDIO_DIA: LazyLock<Regex> = LazyLock::new(|| patron(r"^ ?(?:en|por|a) la (manana|tarde)\b"));
/// «El 24», «24 o 25», «del 24 al 27», «del lunes al miércoles».
static NUMERO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:el|dia|dias|al|y|o|este|para) (\d{1,2})\b"));
static RANGO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:del|desde el) (\d{1,2}) (?:al|hasta el) (\d{1,2})\b"));
static SEMANA: LazyLock<Regex> = LazyLock::new(|| patron(&format!(r"\b(?:del|desde el) ({DIA}) (?:al|hasta el) ({DIA})\b")));

/// Los días de un trozo, sin repetir y en orden.
fn dias(t: &str, hoy: i64) -> Vec<i64> {
    let un_dia = |t: &str, desde: i64| dias_que_nombra(t, desde).into_iter().next();
    if let Some(m) = SEMANA.captures(t)
        && let Some(a) = un_dia(&m[1], hoy)
        && let Some(b) = un_dia(&m[2], a).filter(|b| (a..a + 7).contains(b))
    {
        return (a..=b).collect();
    }
    let mut v = dias_que_nombra(t, hoy);
    if let Some(m) = RANGO.captures(t)
        && let (Some(a), Some(b)) = (m[1].parse().ok().and_then(|d| del_mes(d, hoy)), m[2].parse().ok().and_then(|d| del_mes(d, hoy)))
        && (a..a + 15).contains(&b)
    {
        v.extend(a..=b);
    }
    // «Hasta las 2» no es el día 2.
    v.extend(NUMERO.captures_iter(t).filter_map(|m| del_mes(m[1].parse().ok()?, hoy)));
    v.sort_unstable();
    v.dedup();
    v
}

fn minuto(hora: Option<&str>, min: Option<&str>, media: bool, parte: Option<&str>) -> Option<i32> {
    let h: i32 = hora?.parse().ok()?;
    let m: i32 = min.and_then(|x| x.parse().ok()).unwrap_or(if media { 30 } else { 0 });
    // «Hasta las 2»: nadie cierra de madrugada.
    let h = match parte {
        Some("am" | "manana") => h,
        Some(_) if h < 12 => h + 12,
        None if h < 7 => h + 12,
        _ => h,
    };
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

#[derive(Clone, Copy)]
enum Que {
    No,
    Si,
    Horas(Option<i32>, Option<i32>),
}

/// Lo que manda ese mensaje, un día por renglón. Vacío: no es una orden. Una pregunta nunca lo es.
pub fn ordenes(texto: &str, hoy: i64) -> Vec<Orden> {
    if texto.contains(['?', '¿']) {
        return vec![];
    }
    let t = normalizar(texto).replace(['\n', ';'], " , ");
    // Cada verbo manda sobre los días que se dijeron desde el verbo anterior: «hoy no se atiende, el 24 y el 25 sí se va a atender».
    let mut dichos: Vec<(usize, usize, Que)> = NO
        .find_iter(&t)
        .map(|m| {
            // «No atiendo en la mañana»: la otra mitad del día, sí.
            let media = MEDIO_DIA.captures(&t[m.end()..]).map(|x| if &x[1] == "manana" { Que::Horas(Some(MEDIODIA), None) } else { Que::Horas(None, Some(MEDIODIA)) });
            (m.start(), m.end(), media.unwrap_or(Que::No))
        })
        .collect();
    dichos.extend(SI.find_iter(&t).map(|m| (m.start(), m.end(), Que::Si)));
    for (r, abre) in [(&*HASTA, false), (&*DESDE, true)] {
        for m in r.captures_iter(&t) {
            let g = |i: usize| m.get(i).map(|x| x.as_str());
            if let Some(x) = minuto(g(1), g(2), g(3).is_some(), g(4).or(g(5))) {
                let todo = m.get_match();
                dichos.push((todo.start(), todo.end(), if abre { Que::Horas(Some(x), None) } else { Que::Horas(None, Some(x)) }));
            }
        }
    }
    for (r, h) in [(&*HASTA_MEDIODIA, Que::Horas(None, Some(MEDIODIA))), (&*SOLO_TARDE, Que::Horas(Some(MEDIODIA), None)), (&*SOLO_MANANA, Que::Horas(None, Some(MEDIODIA)))] {
        dichos.extend(r.find_iter(&t).map(|m| (m.start(), m.end(), h)));
    }
    // Una hora suelta («desde las 10») no manda nada si no se habla de atender.
    if !dichos.iter().any(|x| matches!(x.2, Que::No | Que::Si)) && !dichos.iter().any(|x| HASTA.is_match(&t[x.0..x.1]) || DESDE.is_match(&t[x.0..x.1]) && t[x.0..x.1].starts_with("abr")) && NO.find(&t).is_none() {
        return vec![];
    }
    dichos.sort_by_key(|x| x.0);
    let mut v: Vec<Orden> = vec![];
    let mut desde = 0;
    for (n, (inicio, fin, que)) in dichos.iter().copied().enumerate() {
        if inicio < desde && !matches!(que, Que::Horas(..)) {
            continue;
        }
        let mut suyos = dias(&t[desde.min(inicio)..inicio], hoy);
        // «No atendemos hoy», «no se atiende el 24»: el día va detrás, hasta la coma o lo siguiente que mande.
        if suyos.is_empty() {
            let tope = dichos[n + 1..].iter().find(|x| x.0 >= fin).map_or(t.len(), |x| x.0);
            suyos = dias(t[fin..tope].split([',', '.']).next().unwrap_or_default(), hoy);
        }
        if suyos.is_empty() {
            // «No se atiende», a secas, es hoy; una hora suelta se suma al día que ya se dijo.
            suyos = match que {
                Que::Horas(..) if !v.is_empty() => v.last().map(|x| vec![x.dia]).unwrap_or_default(),
                Que::Si if !v.is_empty() => vec![],
                _ => vec![hoy],
            };
        }
        for d in suyos {
            let ya = v.iter().position(|x| x.dia == d);
            let antes = ya.map(|i| v[i]);
            let orden = match que {
                Que::No => Orden { dia: d, atiende: false, desde: None, hasta: None },
                Que::Si => Orden { dia: d, atiende: true, desde: antes.and_then(|x| x.desde), hasta: antes.and_then(|x| x.hasta) },
                Que::Horas(a, b) => Orden { dia: d, atiende: true, desde: a.or(antes.and_then(|x| x.desde)), hasta: b.or(antes.and_then(|x| x.hasta)) },
            };
            match ya {
                Some(i) => v[i] = orden,
                None => v.push(orden),
            }
        }
        desde = desde.max(fin);
    }
    v.retain(|o| o.desde.zip(o.hasta).is_none_or(|(a, b)| a < b));
    v.sort_by_key(|x| x.dia);
    v
}

/// Por qué no se atiende, si lo dijo, como se le puede repetir a un cliente: «hoy no se atiende porque hay una cena» → «Hay una cena».
/// Solo lo que empieza como un motivo: «hoy no atiendo, avísale a Juan» no lo es, y se le diría a todo el mundo.
pub fn motivo(texto: &str) -> Option<String> {
    const ABRE: [&str; 27] = [
        "hubo ", "hay ", "habra ", "tenemos ", "tengo ", "tuve ", "se organizo ", "se presento ", "se dano ", "se fue la luz", "estan realizando ", "estan haciendo ", "estamos ", "estoy ", "es feriado", "es fiesta", "es navidad", "es ano nuevo", "de ultimo momento ",
        "salgo ", "salimos ", "me voy ", "nos vamos ", "voy a ", "vamos a ", "por motivo ", "por un ",
    ];
    if !NO.is_match(&normalizar(texto)) {
        return None;
    }
    // Se parte por comas y por lo que une dos ideas. Cada pedazo es un motivo o una orden.
    let mut pedazos: Vec<String> = vec![String::new()];
    for p in texto.split_inclusive([' ', '\n']) {
        let limpia = normalizar(p.trim().trim_end_matches([',', '.', ';']));
        let parte = matches!(limpia.as_str(), "porque" | "pero" | "debido") || p.contains('\n');
        if parte {
            pedazos.push(String::new());
            continue;
        }
        if let Some(u) = pedazos.last_mut() {
            u.push_str(p);
        }
        if p.trim_end().ends_with([',', '.', ';']) {
            pedazos.push(String::new());
        }
    }
    let limpio = |p: &str| p.trim().trim_end_matches([',', '.', ';', ' ']).to_owned();
    // «Es que hay una cena», «ya que tenemos…», «hoy hubo un programa».
    let sin_entrada = |p: String| {
        let mut p = p;
        for e in ["es que ", "ya que ", "a que ", "hoy ", "mañana ", "manana "] {
            if normalizar(&p).starts_with(&normalizar(e)) {
                p = p.chars().skip(e.chars().count()).collect();
            }
        }
        p
    };
    let v: Vec<String> = pedazos.iter().map(|p| sin_entrada(limpio(p))).filter(|p| !p.is_empty()).collect();
    let es_orden = |p: &str| {
        let t = normalizar(p);
        NO.is_match(&t) || SI.is_match(&t) || HASTA.is_match(&t)
    };
    let frase = v.iter().find(|p| !es_orden(p) && ABRE.iter().any(|a| normalizar(p).starts_with(a.trim_end()) && (a.ends_with(' ') || normalizar(p).len() >= a.len())))?;
    if !(6..=160).contains(&frase.chars().count()) {
        return None;
    }
    let mut l = frase.chars();
    Some(format!("{}{}.", l.next()?.to_uppercase(), l.as_str()))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Miércoles 23 de diciembre de 2026.
    const HOY: i64 = 20_810;

    #[test]
    fn entiende_que_dias_se_atiende_y_cuales_no() {
        let si = |dia| Orden { dia, atiende: true, desde: None, hasta: None };
        let no = |dia| Orden { dia, atiende: false, desde: None, hasta: None };
        for (t, es) in [
            ("hoy no se atiende", vec![no(HOY)]),
            ("Hoy el 23 no se va atender, agéndalos para el 24 o 25 que sí se va a atender", vec![no(HOY), si(HOY + 1), si(HOY + 2)]),
            ("mañana no voy a atender", vec![no(HOY + 1)]),
            ("hoy no voy a poder atender, tengo que hacer un trámite", vec![no(HOY)]),
            ("no atendemos el sábado", vec![no(HOY + 3)]),
            ("el domingo no hay atención", vec![no(HOY + 4)]),
            ("el 24 y el 25 sí atendemos", vec![si(HOY + 1), si(HOY + 2)]),
            ("no se atiende", vec![no(HOY)]),
            ("hoy sí atiendo", vec![si(HOY)]),
            ("ya no me agendes a nadie para mañana", vec![no(HOY + 1)]),
            ("hoy estoy fuera, no recibas a nadie", vec![no(HOY)]),
            ("mañana atendemos hasta las 2 de la tarde", vec![Orden { hasta: Some(14 * 60), ..si(HOY + 1) }]),
            ("el 24 cerramos a las 3", vec![Orden { hasta: Some(15 * 60), ..si(HOY + 1) }]),
            ("mañana abrimos recién a las 11", vec![Orden { desde: Some(11 * 60), ..si(HOY + 1) }]),
            ("mañana abrimos a las 10 y cerramos a la 1", vec![Orden { desde: Some(10 * 60), hasta: Some(13 * 60), ..si(HOY + 1) }]),
            ("el 31 atendemos solo hasta el mediodía", vec![Orden { hasta: Some(12 * 60), ..si(HOY + 8) }]),
            ("mañana no puedo atender en la mañana, solo en la tarde", vec![Orden { desde: Some(12 * 60), ..si(HOY + 1) }]),
            ("del 28 al 30 no trabajamos", vec![no(HOY + 5), no(HOY + 6), no(HOY + 7)]),
            ("desde el lunes hasta el miércoles no atiendo, salgo de viaje", vec![no(HOY + 5), no(HOY + 6), no(HOY + 7)]),
            ("hoy está cerrado, mañana atendemos normal", vec![no(HOY), si(HOY + 1)]),
        ] {
            assert_eq!(ordenes(t, HOY), es, "{t}");
        }
        for t in ["hoy atienden?", "mañana voy", "no puedo ir hoy", "el 24 le caigo", "no me atendieron", "voy a las 2", "no es de uso particular", "sí, fue taxi", "mañana trabajo hasta las 6", "puedo desde las 10", "estoy desde el lunes buscando"] {
            assert_eq!(ordenes(t, HOY), [], "{t}");
        }
    }

    #[test]
    fn guarda_el_motivo_como_lo_dijo() {
        for (t, es) in [
            ("hoy no se atiende porque hay una cena de fin de año", Some("Hay una cena de fin de año.")),
            ("hoy no atendemos, tenemos un programa en el patio", Some("Tenemos un programa en el patio.")),
            ("mañana no atiendo, de último momento se organizó una cena, el 24 sí se atiende", Some("De último momento se organizó una cena.")),
            ("hoy no se va a atender, agéndalos para mañana que sí se atiende, hoy hubo un programita pero igual pocos venían", Some("Hubo un programita.")),
            ("desde el lunes hasta el miércoles no atiendo, salgo de viaje", Some("Salgo de viaje.")),
            ("mañana es feriado, no se trabaja", Some("Es feriado.")),
            ("el domingo no hay atención", None),
            ("hoy no atiendo, avísale a los que venían", None),
            ("hoy no se atiende", None),
            ("hay un corsa en el patio", None),
        ] {
            assert_eq!(motivo(t).as_deref(), es, "{t}");
        }
    }
}
