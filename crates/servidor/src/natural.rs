//! Que suene a persona. Se escribe bien, con sus tildes y sus signos, pero como en un chat: una idea por mensaje y corto.
//! Cada respuesta lleva un puntaje de 0 a 100 con sus motivos; la que no llega al mínimo no sale y la ve una persona.
//!
//! Los límites salen de medir 674 mensajes reales de un vendedor (21-dic-2026): la mitad tiene 4 palabras o menos, nueve
//! de cada diez no pasan de 11 y solo uno de cada cien pasa de 22. No es la opinión de un modelo: es una cuenta que se
//! puede leer.

use std::collections::HashSet;

use orbita_intenciones::{Intencion, detectar, normalizar};

/// Con menos de esto no se envía.
pub const MINIMO: i32 = 70;
/// Palabras que caben cómodas en un mensaje.
const COMODO: usize = 14;
/// Más mensajes de texto seguidos ya parecen una descarga.
const SEGUIDOS: usize = 4;

const DE_MAQUINA: [&str; 24] = [
    "estimado cliente", "estimada cliente", "cordial", "le informamos", "te informamos", "a la brevedad", "no dudes en", "no dude en", "nos complace",
    "quedamos atentos", "a su disposicion", "a tu disposicion", "agradecemos su", "agradecemos tu", "gracias por comunicarse", "gracias por comunicarte",
    "gracias por contactar", "en que puedo ayudar", "asistente virtual", "su solicitud", "tu solicitud", "a continuacion", "le comentamos", "sera un placer",
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Juicio {
    pub puntos: i32,
    pub peros: Vec<String>,
}

/// Las oraciones de un texto, con su signo final.
pub fn oraciones(t: &str) -> Vec<String> {
    let mut v = vec![];
    let mut actual = String::new();
    let mut letras = t.chars().peekable();
    while let Some(c) = letras.next() {
        actual.push(c);
        // «$12.900» y «3.2» no terminan nada: después del signo tiene que venir un espacio o el final.
        if matches!(c, '.' | '!' | '?' | '…') && letras.peek().is_none_or(|x| x.is_whitespace()) {
            v.push(std::mem::take(&mut actual).trim().to_owned());
        }
    }
    v.push(actual.trim().to_owned());
    v.retain(|x| !x.is_empty());
    v
}

fn cuantas(t: &str) -> usize {
    t.split_whitespace().filter(|p| p.chars().any(char::is_alphanumeric)).count()
}

/// En un chat el globo ya cierra la idea: el punto final sobra. Los demás signos se quedan.
pub fn sin_punto(t: &str) -> String {
    let t = t.trim();
    if t.ends_with('.') && !t.ends_with("..") { t[..t.len() - 1].to_owned() } else { t.to_owned() }
}

/// Como se escribe a mano en un chat (dueño, 22-dic): la pregunta y la exclamación, solo con el signo del final, y la primera
/// letra en mayúscula. Las tildes se quedan: descuidado no es lo mismo que natural.
pub fn a_mano(t: &str) -> String {
    let t: String = t.chars().filter(|c| !matches!(c, '¿' | '¡')).collect();
    let t = t.trim();
    let mut letras = t.chars();
    match letras.next() {
        Some(c) if c.is_lowercase() => c.to_uppercase().chain(letras).collect(),
        _ => t.to_owned(),
    }
}

/// Reparte un párrafo en mensajes de chat: juntas las oraciones que caben en uno corto; aparte, las que no, y la pregunta
/// siempre en el suyo (dueño, 21-dic). Lo que ya viene en renglones (una ficha, una lista) queda entero, sin su entrada.
pub fn en_mensajes(parrafo: &str) -> Vec<String> {
    if let Some((entrada, resto)) = parrafo.trim().split_once('\n') {
        return if entrada.trim_end().ends_with(':') {
            en_mensajes(entrada).into_iter().chain(en_mensajes(resto)).collect()
        } else {
            vec![parrafo.trim().to_owned()]
        };
    }
    let mut v: Vec<String> = vec![];
    // «¡Claro!», «Perfecto.»: abre la oración que sigue, no cierra la de antes.
    let abre = |t: &str| (t.ends_with('!') && cuantas(t) <= 3) || (t.ends_with('.') && cuantas(t) == 1);
    for o in oraciones(parrafo) {
        match v.last_mut() {
            // «¡Hola! ¿Qué tal?» es un solo saludo.
            Some(u) if saluda(u) && cuantas(u) <= 3 && cortes(&o) => {
                u.push(' ');
                u.push_str(&o);
            }
            // «Muy buenas tardes, te saluda Ana de Autos» va solo: es otra idea.
            Some(u) if saluda(u) && cuantas(u) > 3 => v.push(o),
            Some(u) if !o.ends_with('?') && (abre(u) || (!abre(&o) && cuantas(u) + cuantas(&o) <= COMODO)) => {
                u.push(' ');
                u.push_str(&o);
            }
            _ => v.push(o),
        }
    }
    v.iter().map(|x| sin_punto(x)).collect()
}

/// Las palabras que dicen algo, para comparar dos frases.
fn contenido(t: &str) -> HashSet<String> {
    normalizar(t).split(|c: char| !c.is_alphanumeric()).filter(|p| p.len() > 3).map(str::to_owned).collect()
}

/// Dos frases dicen lo mismo aunque cambie alguna palabra.
pub fn parecidas(a: &str, b: &str) -> bool {
    let (x, y) = (contenido(a), contenido(b));
    if x.len() < 3 || y.len() < 3 {
        return false;
    }
    let comunes = x.intersection(&y).count();
    comunes * 10 >= (x.len() + y.len() - comunes) * 7
}

/// «¿Qué tal, cómo has estado?»: pregunta por cortesía, no por el negocio.
fn cortes(o: &str) -> bool {
    let t = normalizar(o);
    let t = t.trim_start_matches('¿');
    ["que tal", "como estas", "como te va", "como vas", "como has estado"].iter().any(|x| t.starts_with(x)) && cuantas(o) <= 6
}

const SALUDOS: [&str; 5] = ["muy buenos dias", "muy buenas tardes", "muy buenas noches", "hola", "buenas"];

pub fn saluda(t: &str) -> bool {
    let t = normalizar(t);
    SALUDOS.iter().any(|s| t.trim_start_matches(|c: char| !c.is_alphanumeric()).starts_with(s))
}

/// Los datos para depositar: llevan un número largo.
pub fn es_cuenta(t: &str) -> bool {
    t.split(|c: char| !c.is_ascii_digit()).any(|x| x.len() >= 8)
}

/// Un renglón con datos de un vehículo o de una lista: no es algo que se diga, es información.
fn es_dato(l: &str) -> bool {
    // «El Fiat Mille es 1994», «es a gasolina»: contesta lo que le preguntaron. Que ya constara en su foto no lo vuelve una repetición: por eso se callaba (24-dic).
    let suelto = cuantas(l) <= 10 && !l.contains('?') && !saluda(l) && (l.chars().any(|c| c.is_ascii_digit()) || normalizar(l).starts_with("es "));
    suelto || es_cuenta(l) || l.contains('·') || l.contains('$') || l.trim_start().starts_with('•') || l.trim_start().starts_with('-')
}

/// «¿Qué tal, cómo estás?» acompaña al saludo: no es una pregunta que haya que contestar.
fn de_cortesia(o: &str) -> bool {
    const SON: [&str; 19] = [
        "que", "tal", "como", "estas", "esta", "vas", "va", "te", "le", "has", "ha", "estado", "todo", "bien", "hola", "amigo", "amiga", "y", "tu",
    ];
    normalizar(o).split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).all(|p| SON.contains(&p))
}

/// `mensajes`: los textos que saldrían, en orden. `dichos`: lo que ya se le escribió, de lo más nuevo a lo más viejo.
/// `pedido`: lo que el cliente acaba de preguntar; eso se le puede repetir. `saludado`: hoy ya se le saludó.
pub fn juzgar(mensajes: &[String], dichos: &[&str], pedido: &[Intencion], saludado: bool) -> Juicio {
    let mut puntos = 100;
    let mut peros: Vec<String> = vec![];
    let mut resta = |n: i32, por: String| {
        puntos -= n;
        peros.push(por);
    };
    let todo = mensajes.join("\n");
    if todo.contains(['{', '}']) {
        return Juicio { puntos: 0, peros: vec!["Quedó una marca sin llenar".into()] };
    }
    let normal = normalizar(&todo);
    let largo = mensajes.iter().flat_map(|m| m.lines()).filter(|l| !es_dato(l)).map(cuantas).max().unwrap_or(0);
    match largo {
        0..=COMODO => {}
        15..=22 => resta(6, format!("Un mensaje de {largo} palabras")),
        23..=30 => resta(15, format!("Un mensaje largo: {largo} palabras")),
        31..=45 => resta(31, format!("Un mensaje muy largo: {largo} palabras")),
        _ => resta(45, format!("Un párrafo de {largo} palabras")),
    }
    if mensajes.len() > SEGUIDOS {
        resta(12, format!("{} mensajes de texto seguidos", mensajes.len()));
    }
    let preguntas = oraciones(&todo).iter().filter(|o| o.ends_with('?') && !de_cortesia(o)).count();
    if preguntas > 1 {
        resta(25 * (preguntas as i32 - 1), format!("{preguntas} preguntas a la vez"));
    }
    if let Some(m) = DE_MAQUINA.iter().find(|m| normal.contains(**m)) {
        resta(31, format!("Suena a máquina: «{m}»"));
    }
    let repetida = mensajes
        .iter()
        .flat_map(|m| m.lines())
        .filter(|l| !es_dato(l))
        .flat_map(oraciones)
        .filter(|o| !detectar(o).iter().any(|i| pedido.contains(i)))
        // Al pasarle la cuenta ya no se repite sola: si sale otra vez es porque preguntó si le devuelven (25-dic).
        .filter(|o| !normalizar(o).contains("se devuelve"))
        // «¿Cuál era la dirección?»: la pregunta otra vez porque no la tiene a mano.
        .filter(|o| !(pedido.contains(&Intencion::Ubicacion) && normalizar(o).starts_with("estamos en")))
        // Otro día se vuelve a saludar igual: no es repetirse.
        .filter(|o| saludado || !saluda(o))
        .find(|o| dichos.iter().take(12).flat_map(|d| oraciones(d)).any(|d| parecidas(o, &d)));
    if let Some(o) = repetida {
        resta(35, format!("Repite algo ya dicho: «{}»", o.chars().take(60).collect::<String>()));
    }
    // Si el cliente saluda otra vez, se le devuelve el saludo.
    if saludado && saluda(&todo) && !pedido.contains(&Intencion::Saludo) {
        resta(15, "Vuelve a saludar".into());
    }
    let tiene = |v: &[&str]| normal.split(|c: char| !c.is_alphanumeric()).any(|p| v.contains(&p));
    if tiene(&["te", "tienes", "quieres", "puedes", "dime", "cuentame"]) && tiene(&["usted", "digame", "cuenteme", "avisenos", "venga", "desea"]) {
        resta(18, "Mezcla «tú» y «usted»".into());
    }
    if todo.matches('!').count() > 2 {
        resta(9, "Demasiadas exclamaciones".into());
    }
    let emojis = todo.chars().filter(|c| matches!(c, '\u{1F000}'..='\u{1FAFF}' | '\u{2600}'..='\u{27BF}')).count();
    if emojis > 2 {
        resta(9, "Demasiados emojis".into());
    }
    let gritos = todo.split_whitespace().filter(|p| p.chars().count() > 4 && p.chars().all(|c| c.is_uppercase())).count();
    if gritos > 2 {
        resta(12, "Está en mayúsculas".into());
    }
    Juicio { puntos: puntos.max(0), peros }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn escribe_como_en_un_chat() {
        for (t, r) in [
            ("¿Qué día te queda bien?", "Qué día te queda bien?"),
            ("Cuéntame, ¿me puedes visitar hoy?", "Cuéntame, me puedes visitar hoy?"),
            ("¡Claro! Te paso el catálogo", "Claro! Te paso el catálogo"),
            ("¿cuál te gusta?", "Cuál te gusta?"),
            ("Está en $2.900", "Está en $2.900"),
        ] {
            assert_eq!(a_mano(t), r);
        }
    }

    fn nota(t: &[&str], dichos: &[&str]) -> Juicio {
        juzgar(&t.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>(), dichos, &[], dichos.iter().any(|d| saluda(d)))
    }

    #[test]
    fn una_idea_por_mensaje_y_bien_escrita() {
        assert_eq!(en_mensajes("¡Claro! Te paso las fotos."), ["¡Claro! Te paso las fotos"]);
        assert_eq!(
            en_mensajes("Puedes venir a revisarlo con calma y traer a tu mecánico de confianza. ¿Qué día te queda bien?"),
            ["Puedes venir a revisarlo con calma y traer a tu mecánico de confianza", "¿Qué día te queda bien?"]
        );
        assert_eq!(en_mensajes("Está en $12.900 y es 3.2. Se negocia viéndolo…"), ["Está en $12.900 y es 3.2. Se negocia viéndolo…"]);
        assert_eq!(
            en_mensajes("Muy buenas tardes, te saluda Ana de Autos. ¡Claro! Te paso el catálogo con todo lo que tengo disponible."),
            ["Muy buenas tardes, te saluda Ana de Autos", "¡Claro! Te paso el catálogo con todo lo que tengo disponible"]
        );
        // Una ficha viene en renglones: queda entera.
        assert_eq!(en_mensajes("Marca Cometa 2016 · $8.900\nManual · Gasolina."), ["Marca Cometa 2016 · $8.900\nManual · Gasolina."]);
        assert!(en_mensajes("  ").is_empty());
        // La pregunta va siempre en su propio mensaje (dueño, 21-dic), y la entrada de una ficha también.
        assert_eq!(en_mensajes("Te escribo por los vehículos. ¿Qué andas buscando?"), ["Te escribo por los vehículos", "¿Qué andas buscando?"]);
        assert_eq!(en_mensajes("¡Hola! ¿Qué tal, cómo has estado? ¿Sigues buscando?"), ["¡Hola! ¿Qué tal, cómo has estado?", "¿Sigues buscando?"]);
        assert_eq!(
            en_mensajes("Muy buenos días, te saluda Ana. Sí, todavía lo tengo:\nMarca Cometa 2016\nManual"),
            ["Muy buenos días, te saluda Ana", "Sí, todavía lo tengo:", "Marca Cometa 2016\nManual"]
        );
        assert_eq!(en_mensajes("¡Listo! ¿A qué hora vienes?"), ["¡Listo!", "¿A qué hora vienes?"]);
        assert_eq!(en_mensajes("Te cuento:\nMarca Cometa 2016\nManual"), ["Te cuento:", "Marca Cometa 2016\nManual"]);
    }

    #[test]
    fn el_puntaje_separa_lo_natural_de_lo_robotico() {
        assert_eq!(nota(&["Sí, todavía lo tengo", "¿Qué día te queda bien para verlo?"], &[]), Juicio { puntos: 100, peros: vec![] });
        let robot = nota(&["Estimado cliente, le informamos que su solicitud fue recibida y a la brevedad posible un asesor se comunicará con usted para brindarle toda la información que necesite sobre nuestros vehículos disponibles."], &[]);
        assert!(robot.puntos < 40, "{robot:?}");
        assert_eq!(nota(&["Hola {nombre}"], &[]).puntos, 0);
        let doble = nota(&["¿Lo quieres manual o automático?", "¿Cuándo podrías venir?", "¿Tienes presupuesto?"], &[]);
        assert!(doble.puntos < MINIMO && doble.peros[0].contains("3 preguntas"), "{doble:?}");
        // «¿Qué tal?» acompaña al saludo: no cuenta como otra pregunta.
        assert_eq!(nota(&["¡Hola! ¿Qué tal, cómo estás?", "¿Sigues buscando el Rio?"], &[]).puntos, 100);
        let mezcla = nota(&["Cuénteme qué vehículo buscas", "Si quieres te paso fotos"], &[]);
        assert!(mezcla.peros.iter().any(|p| p.contains("usted")), "{mezcla:?}");
    }

    #[test]
    fn repetir_lo_dicho_baja_del_minimo_con_cualquier_otra_falta() {
        let dichos = ["Puedes venir a revisarlo con calma y traer a tu mecánico", "Muy buenas tardes"];
        let j = nota(&["Puedes venir a revisarlo con calma y traer tu mecánico"], &dichos);
        assert!(j.puntos < MINIMO && j.peros[0].starts_with("Repite"), "{j:?}");
        assert_eq!(nota(&["Está en Quito, sector norte"], &dichos).puntos, 100);
        // Si vuelve a preguntarlo, se le vuelve a contestar.
        let otra = ["El horario es de lunes a domingo de ocho a cinco".to_owned()];
        assert!(juzgar(&otra, &["El horario es de lunes a domingo de ocho a cinco"], &[], false).puntos < MINIMO);
        assert_eq!(juzgar(&otra, &["El horario es de lunes a domingo de ocho a cinco"], &[Intencion::Horario], false).puntos, 100);
        // «¿Y si después no puedo me devuelve?»: ya se le había dicho al pasarle la cuenta, y se quedaba sin respuesta.
        let abono = "El abono no se devuelve, pero le sirve para otro vehículo o como parte de pago";
        assert!(juzgar(&[abono.to_owned()], &[abono], &[], true).puntos >= MINIMO);
        assert_eq!(nota(&["Buenas tardes, ¿cómo vas?"], &dichos).puntos, 85, "saludar otra vez resta, pero no frena");
    }
}
