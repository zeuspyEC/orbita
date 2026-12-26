//! El día y la hora que propone un cliente para venir: «mañana a las 10», «el sábado en la tarde», «hoy tipo 4».
//! Lo que no dice queda vacío: se le pregunta, no se adivina.

use std::sync::LazyLock;

use regex::Regex;

use crate::patron;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parte {
    Manana,
    Tarde,
    Noche,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cuando {
    /// Días desde el 1 de enero de 1970.
    pub dia: Option<i64>,
    /// Minutos desde la medianoche.
    pub minuto: Option<i32>,
    pub parte: Option<Parte>,
}

const SEMANA: [&str; 7] = ["lunes", "martes", "miercoles", "jueves", "viernes", "sabado", "domingo"];
const ESCRITOS: [&str; 7] = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"];
pub(crate) const MESES: [&str; 12] =
    ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];

static PARTE: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:en|por|a|de) la (manana|tarde|tardecita|noche)\b|\b(temprano|tempranito|a primeras? horas?)\b"));
static RELATIVO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(pasado manana|manana|hoy|ahorita|ahora mismo|esta tarde|esta noche)\b"));
static SEMANAL: LazyLock<Regex> =
    LazyLock::new(|| patron(r"\b(lunes|martes|miercoles|jueves|viernes|sabados?|domingos?)\b"));
static FINDE: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(fin de semana|finde)\b"));
static FECHA: LazyLock<Regex> = LazyLock::new(|| {
    patron(r"\b(?:el |dia |el dia )?(\d{1,2}) de (enero|febrero|marzo|abril|mayo|junio|julio|agosto|septiembre|setiembre|octubre|noviembre|diciembre)\b|\bel dia (\d{1,2})\b")
});
/// «Voy el 26», «¿atienden el 25?»: un número a secas es un día solo si se habla de venir o de atender. «El 2» puede ser el segundo carro.
static EL_NUMERO: LazyLock<Regex> = LazyLock::new(|| {
    patron(r"\b(?:voy|vamos|paso|pasamos|caigo|llego|llegamos|iria|ir|pasar|visito|visitar|visitarle|visitarlos|acerco|acercamos|acercarme|espero|espera|atienden?|atiende|atenderan?|abren?|abriran?|trabajan?|abierto|puedo|podemos|podria|quedamos|viajo|subo|bajo|estoy|estare)(?: (?:a|para|verlo|verla|verle|verlos|visitarle|alla|alli|ahi|por|mejor|creo|que|ya|yo|ir|pasar|mismo|tambien|recien))*? el (\d{1,2})\b|\bel (\d{1,2}) (?:voy|vamos|paso|pasamos|caigo|llego|puedo|podemos|le caigo|le visito|me acerco|nos acercamos|estoy|estare|atienden|atiende|abren|en la (?:manana|tarde)|por la (?:manana|tarde))\b")
});
/// «…o el 27», cuando ya se nombró un día.
static O_EL_NUMERO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b[oy] (?:si no )?el (\d{1,2})\b"));
static HORA: LazyLock<Regex> = LazyLock::new(|| {
    patron(
        r"\b(?:a las?|tipo|como a las?|a eso de las?|desde las?|sobre las?) (\d{1,2})(?:[:h.](\d{2}))?( y media| y cuarto)?(?: ?(am|pm|a\.m|p\.m)| de la (manana|tarde|noche))?\b|\b(\d{1,2})(?:[:h](\d{2}))?( y media)?(?: ?(am|pm|a\.m|p\.m)| de la (manana|tarde|noche))\b|\b(\d{1,2})[:h](\d{2})\b",
    )
});
static MEDIODIA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:al? )?medio ?dia\b"));

/// 0 es lunes. El 1 de enero de 1970 fue jueves.
pub fn dia_de_semana(dia: i64) -> usize {
    (dia + 3).rem_euclid(7) as usize
}

/// Año, mes (1 a 12) y día del mes.
pub fn fecha(dia: i64) -> (i64, u32, u32) {
    let z = dia + 719_468;
    let era = z.div_euclid(146_097);
    let d = z.rem_euclid(146_097);
    let y = (d - d / 1460 + d / 36_524 - d / 146_096) / 365;
    let en_anio = d - (365 * y + y / 4 - y / 100);
    let m = (5 * en_anio + 2) / 153;
    let mes = if m < 10 { m + 3 } else { m - 9 } as u32;
    (y + era * 400 + i64::from(mes <= 2), mes, (en_anio - (153 * m + 2) / 5 + 1) as u32)
}

pub(crate) fn dia_de(anio: i64, mes: u32, d: u32) -> i64 {
    let y = if mes <= 2 { anio - 1 } else { anio };
    let era = y.div_euclid(400);
    let en_era = y.rem_euclid(400);
    let m = i64::from(if mes > 2 { mes - 3 } else { mes + 9 });
    let en_anio = (153 * m + 2) / 5 + i64::from(d) - 1;
    era * 146_097 + en_era * 365 + en_era / 4 - en_era / 100 + en_anio - 719_468
}

/// «hoy», «mañana» o «el sábado 26», contado desde `hoy`.
pub fn decir_dia(dia: i64, hoy: i64) -> String {
    match dia - hoy {
        0 => "hoy".into(),
        1 => "mañana".into(),
        _ => format!("el {} {}", ESCRITOS[dia_de_semana(dia)], fecha(dia).2),
    }
}

/// «10:00», «15:30».
pub fn decir_hora(minuto: i32) -> String {
    format!("{}:{:02}", minuto / 60, minuto % 60)
}

/// Ese día de este mes o, si ya pasó, del que viene. `None`: no existe.
pub(crate) fn del_mes(d: u32, hoy: i64) -> Option<i64> {
    let (anio, mes, este) = fecha(hoy);
    let (a, m) = if d >= este { (anio, mes) } else if mes == 12 { (anio + 1, 1) } else { (anio, mes + 1) };
    let x = dia_de(a, m, d);
    (d > 0 && fecha(x) == (a, m, d)).then_some(x)
}

/// «Voy el 26»: los días que dice solo con su número. Dónde está en el texto y qué día es.
fn con_numero(t: &str, hoy: i64) -> Vec<(usize, i64)> {
    // «El 26 de diciembre» y «el día 26» los lee `FECHA`.
    if FECHA.is_match(t) {
        return vec![];
    }
    EL_NUMERO
        .captures_iter(t)
        .filter_map(|m| {
            let n = m.get(1).or(m.get(2))?;
            Some((n.start(), del_mes(n.as_str().parse().ok()?, hoy)?))
        })
        .collect()
}

/// «Mejor el martes, mañana trabajo»: mañana es el día que no puede, no uno de los que propone (tanda T, 26-dic). Solo se quita si queda otro. Texto ya normalizado.
fn sin_el_que_no_puede(t: &str) -> String {
    static R: LazyLock<Regex> = LazyLock::new(|| {
        patron(
            r"\b(porque |que |es que |ya que )?(el |este )?(pasado manana|manana|hoy|lunes|martes|miercoles|jueves|viernes|sabado|domingo) (ya |si |me |yo )*(no (puedo|voy|alcanzo|podre|podria|me da tiempo|tengo tiempo|estoy|trabajan?|me dan)|trabajo|toca trabajar|estoy (ocupad[oa]|trabajando|de turno|fuera)|tengo (turno|clases|trabajo|reunion|que trabajar|que salir|un compromiso|un viaje)|viajo|se me complica|imposible)\b|\bno (puedo|voy a poder|alcanzo|podre)( ir| pasar| llegar)? (el |este )?(pasado manana|manana|hoy|lunes|martes|miercoles|jueves|viernes|sabado|domingo)\b",
        )
    });
    let resto = R.replace_all(t, " ").into_owned();
    let sin_parte = PARTE.replace_all(&resto, " ");
    if resto != t && (RELATIVO.is_match(&sin_parte) || SEMANAL.is_match(&sin_parte)) { resto } else { t.to_owned() }
}

/// Los días que nombra, en orden y sin repetir: «el viernes o el sábado». Texto ya normalizado.
pub fn dias_que_nombra(t: &str, hoy: i64) -> Vec<i64> {
    let t = &*sin_el_que_no_puede(t);
    let resto = PARTE.replace_all(t, " ");
    let relativos = RELATIVO.find_iter(&resto).map(|r| {
        let d = match r.as_str() {
            "pasado manana" => hoy + 2,
            "manana" => hoy + 1,
            _ => hoy,
        };
        (r.start(), d)
    });
    let semanales = SEMANAL.find_iter(&resto).filter_map(|r| {
        // «Los domingos»: el que viene.
        let d = SEMANA.iter().position(|x| *x == r.as_str() || r.as_str().strip_suffix('s') == Some(x))? as i64;
        Some((r.start(), hoy + (d - dia_de_semana(hoy) as i64).rem_euclid(7)))
    });
    // «El fin de semana»: sábado o domingo.
    let finde = FINDE.find_iter(&resto).flat_map(|r| [5i64, 6].map(|d| (r.start(), hoy + (d - dia_de_semana(hoy) as i64).rem_euclid(7))));
    let mut v: Vec<(usize, i64)> = relativos.chain(semanales).chain(finde).chain(con_numero(t, hoy)).collect();
    // «El viernes o el 27».
    if !v.is_empty() {
        v.extend(O_EL_NUMERO.captures_iter(t).filter_map(|m| Some((m.get(1)?.start(), del_mes(m[1].parse().ok()?, hoy)?))));
    }
    v.sort_unstable();
    let mut dias: Vec<i64> = vec![];
    for (_, d) in v {
        if !dias.contains(&d) {
            dias.push(d);
        }
    }
    dias
}

/// Habla de un día que no es hoy. Texto ya normalizado.
pub fn nombra_otro_dia(t: &str) -> bool {
    let resto = PARTE.replace_all(t, " ");
    SEMANAL.is_match(&resto) || FINDE.is_match(&resto) || RELATIVO.find_iter(&resto).any(|r| r.as_str().ends_with("manana"))
}

/// Solo dice cuándo, con palabras que no agregan nada: «ya mi pana, mañana», «listo jefe, el sábado sin falta». Texto ya normalizado.
pub fn solo_dice_cuando(t: &str) -> bool {
    const DE_MAS: &[&str] = &[
        "ya", "si", "ok", "oka", "okey", "oki", "listo", "lista", "dale", "de", "una", "bueno", "claro", "perfecto", "entonces", "seguro", "seria", "mi", "pana", "panita", "bro", "nano", "amigo", "amiga", "jefe", "estimado",
        "estimada", "don", "sin", "falta", "mismo", "pues", "nomas", "por", "favor", "el", "este", "proximo", "dia", "va", "vale", "a", "gracias",
    ];
    if cuando(t, 0).is_none_or(|c| c.dia.is_none()) {
        return false;
    }
    let resto = [&FECHA, &HORA, &MEDIODIA, &PARTE, &FINDE, &SEMANAL, &RELATIVO].iter().fold(t.to_owned(), |t, r| r.replace_all(&t, " ").into_owned());
    resto.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).all(|p| DE_MAS.contains(&p))
}

/// «Mañana», dicho ayer, es hoy; «el sábado», dicho el jueves, hoy sábado es hoy. Pone al día un texto escrito el día `dicho`. Lo que ya
/// pasó queda como «ayer» o «ese día». Recibe el texto como lo escribieron.
pub fn al_dia_de_hoy(texto: &str, dicho: i64, hoy: i64) -> String {
    static DIAS: LazyLock<Regex> = LazyLock::new(|| {
        patron(
            r"\b((?:[Ee]n|[Pp]or|[Dd]e|[Aa]) la )?(?:([Pp]asado [Mm]a[ñn]ana|[Mm]a[ñn]ana|[Hh]oy|MA[ÑN]ANA|HOY)|(?:[Ee]l |[Ee]ste )?([Ll]unes|[Mm]artes|[Mm]i[eé]rcoles|[Jj]ueves|[Vv]iernes|[Ss][aá]bado|[Dd]omingo)(?: \d{1,2})?)\b",
        )
    });
    DIAS.replace_all(texto, |x: &regex::Captures| {
        let igual = x[0].to_owned();
        let dia = if let Some(r) = x.get(2) {
            // «En la mañana» es la parte del día.
            if x.get(1).is_some() {
                return igual;
            }
            let r = r.as_str().to_lowercase();
            dicho + if r.starts_with("pasado") { 2 } else { i64::from(r != "hoy") }
        } else {
            let s = crate::normalizar(&x[3]);
            let falta = (SEMANA.iter().position(|d| *d == s).unwrap_or(0) as i64 - dia_de_semana(dicho) as i64).rem_euclid(7);
            // «El lunes», dicho un lunes, es el siguiente.
            let dia = dicho + if falta == 0 { 7 } else { falta };
            if dia > hoy {
                return igual;
            }
            dia
        };
        let t = match dia - hoy {
            2.. => "pasado mañana",
            1 => "mañana",
            0 => "hoy",
            -1 => "ayer",
            _ => "ese día",
        };
        if igual.starts_with(char::is_uppercase) { t[..1].to_uppercase() + &t[1..] } else { t.to_owned() }
    })
    .into_owned()
}

/// Lee el día y la hora en un texto ya normalizado. `hoy` es el día donde está el negocio.
pub fn cuando(t: &str, hoy: i64) -> Option<Cuando> {
    let t = &*sin_el_que_no_puede(t);
    let mut c = Cuando::default();
    // «Mañana en la mañana»: primero se aparta la parte del día, para no confundirla con el día siguiente.
    let mut resto = t.to_owned();
    if let Some(p) = PARTE.captures(t) {
        c.parte = Some(match p.get(1).map(|x| x.as_str()) {
            Some("tarde" | "tardecita") => Parte::Tarde,
            Some("noche") => Parte::Noche,
            _ => Parte::Manana,
        });
        resto = PARTE.replace_all(t, " ").into_owned();
    }
    if let Some(f) = FECHA.captures(t) {
        let d: u32 = f.get(1).or(f.get(3)).and_then(|x| x.as_str().parse().ok()).unwrap_or(0);
        let (anio, mes, este) = fecha(hoy);
        let pedido = f.get(2).map(|m| if m.as_str() == "setiembre" { 9 } else { MESES.iter().position(|x| *x == m.as_str()).unwrap_or(0) as u32 + 1 });
        let (a, m) = match pedido {
            Some(m) => (if m < mes { anio + 1 } else { anio }, m),
            // «El día 5» cuando hoy es 21: el del mes que viene.
            None if d < este => if mes == 12 { (anio + 1, 1) } else { (anio, mes + 1) },
            None => (anio, mes),
        };
        let x = dia_de(a, m, d);
        // «31 de febrero» no existe.
        c.dia = (d > 0 && fecha(x) == (a, m, d)).then_some(x);
    }
    c.dia = c.dia.or_else(|| con_numero(t, hoy).first().map(|x| x.1));
    if c.dia.is_none()
        && let Some(r) = RELATIVO.find(&resto)
    {
        c.dia = Some(match r.as_str() {
            "pasado manana" => hoy + 2,
            "manana" => hoy + 1,
            _ => hoy,
        });
        match r.as_str() {
            "esta tarde" => c.parte = Some(Parte::Tarde),
            "esta noche" => c.parte = Some(Parte::Noche),
            _ => {}
        }
    }
    if let Some(h) = HORA.captures(t) {
        let n = |i: usize| h.get(i).and_then(|x| x.as_str().parse::<i32>().ok());
        let dice = |i: usize| h.get(i).map(|x| x.as_str());
        let hora = n(1).or(n(6)).or(n(11)).unwrap_or(99);
        let mut min = n(2).or(n(7)).or(n(12)).unwrap_or(0);
        if dice(3) == Some(" y media") || dice(8).is_some() {
            min = 30;
        } else if dice(3) == Some(" y cuarto") {
            min = 15;
        }
        let tarde = dice(4).or(dice(9)).map(|x| x.starts_with('p')).or(dice(5).or(dice(10)).map(|x| x != "manana"));
        let hora = match (hora, tarde, c.parte) {
            (12, Some(false), _) => 0,
            (1..=11, Some(true), _) => hora + 12,
            (_, Some(_), _) => hora,
            (1..=11, None, Some(Parte::Tarde | Parte::Noche)) => hora + 12,
            // «A las 3»: nadie visita un negocio de madrugada.
            (1..=6, None, None) => hora + 12,
            _ => hora,
        };
        if (0..24).contains(&hora) && (0..60).contains(&min) {
            c.minuto = Some(hora * 60 + min);
        }
    } else if MEDIODIA.is_match(t) {
        c.minuto = Some(12 * 60);
    }
    if c.dia.is_none()
        && let Some(s) = SEMANAL.captures(&resto)
    {
        let pedido = SEMANA.iter().position(|x| *x == &s[1]).unwrap_or(0) as i64;
        let falta = (pedido - dia_de_semana(hoy) as i64).rem_euclid(7);
        // «El lunes», dicho un lunes, es el siguiente: para el mismo día se dice «hoy».
        c.dia = Some(hoy + if falta == 0 { 7 } else { falta });
    }
    (c != Cuando::default()).then_some(c)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::normalizar;

    /// Lunes 21 de diciembre de 2026.
    const HOY: i64 = 20_808;

    #[test]
    fn lo_dicho_ayer_se_lee_hoy() {
        // Hoy es lunes 21.
        for (t, hace, es) in [
            ("Ya mi bro mañana estare por ahi", 1, "Ya mi bro hoy estare por ahi"),
            ("Mañana en la mañana voy", 1, "Hoy en la mañana voy"),
            ("pasado mañana paso", 1, "mañana paso"),
            ("hoy no pude", 1, "ayer no pude"),
            ("mañana voy", 4, "ese día voy"),
            ("de la mañana", 2, "de la mañana"),
            ("el sábado voy", 1, "el sábado voy"),
            ("Le espero el lunes 21", 3, "Le espero hoy"),
            ("El sábado paso", 3, "Ese día paso"),
            ("el domingo caigo", 2, "ayer caigo"),
        ] {
            assert_eq!(al_dia_de_hoy(t, HOY - hace, HOY), es);
        }
    }

    #[test]
    fn distingue_quien_solo_dice_cuando() {
        for t in ["ya mi pana mañana", "Listo jefe, el sábado sin falta", "mañana a las 10", "de una mañana en la tarde"] {
            assert!(solo_dice_cuando(&normalizar(t)), "{t}");
        }
        for t in ["mañana trabajo", "mañana viajo", "listo", "mañana le aviso", "el lunes me pagan"] {
            assert!(!solo_dice_cuando(&normalizar(t)), "{t}");
        }
        assert!(nombra_otro_dia("manana estoy por ahi") && nombra_otro_dia("el jueves llego") && !nombra_otro_dia("ya estoy por ahi en la manana"));
    }

    #[test]
    fn el_calendario_cuadra() {
        assert_eq!((fecha(HOY), dia_de_semana(HOY)), ((2026, 12, 21), 0));
        assert_eq!((fecha(0), dia_de(1970, 1, 1), dia_de(2026, 12, 21)), ((1970, 1, 1), 0, HOY));
        for d in [0, 59, 60, 11_016, 11_017, HOY, HOY + 400, HOY + 1200] {
            let (a, m, x) = fecha(d);
            assert_eq!(dia_de(a, m, x), d, "{a}-{m}-{x}");
        }
        assert_eq!((decir_dia(HOY, HOY), decir_dia(HOY + 1, HOY), decir_dia(HOY + 5, HOY)), ("hoy".into(), "mañana".into(), "el sábado 26".into()));
        assert_eq!((decir_hora(600), decir_hora(15 * 60 + 5)), ("10:00".into(), "15:05".into()));
    }

    #[test]
    fn entiende_el_dia_y_la_hora_como_los_dice_la_gente() {
        for (t, dia, minuto) in [
            ("mañana a las 10", Some(1), Some(600)),
            ("Mañana en la mañana", Some(1), None),
            ("mañana a las 3 de la tarde", Some(1), Some(900)),
            ("hoy tipo 4", Some(0), Some(960)),
            ("hoy a las 4:30", Some(0), Some(990)),
            ("voy el sábado", Some(5), None),
            ("el sabado a las 11 am", Some(5), Some(660)),
            ("el lunes a las 9", Some(7), Some(540)),
            ("pasado mañana a medio día", Some(2), Some(720)),
            ("puedo el 28 de diciembre a las 15h30", Some(7), Some(930)),
            ("el 5 de enero", Some(15), None),
            ("el día 23 a las 2", Some(2), Some(840)),
            ("a las 10", None, Some(600)),
            ("a las diez y media", None, Some(630)),
            ("a eso de las 5", None, Some(1020)),
            ("esta tarde paso", Some(0), None),
            ("31 de febrero", None, None),
        ] {
            let c = cuando(&normalizar(t), HOY).unwrap_or_default();
            assert_eq!((c.dia.map(|d| d - HOY), c.minuto), (dia, minuto), "{t}: {c:?}");
        }
        assert_eq!(cuando(&normalizar("mañana en la tarde"), HOY).unwrap().parte, Some(Parte::Tarde));
        assert_eq!(cuando(&normalizar("cuánto cuesta el rio 2018"), HOY), None);
    }
}
