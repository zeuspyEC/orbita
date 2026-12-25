//! La misma pregunta dicha de otras formas: llamando de otra manera a quien atiende, con las palabras de aquí, de tú o de usted, con los rodeos de
//! una nota de voz. Si una frase se entiende, sus parientes también se tienen que entender (dueño, 24-dic). Sirve para estudiar y para probar.

use crate::ruido::{Azar, descuidada};

/// En qué cambia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Forma {
    /// «kiero saver el presio».
    MalEscrita,
    /// «mijo», «ñaño», «mi jefe», «veci».
    Llamando,
    /// «buenas tardes», «por favor», «muy amable».
    Cortes,
    /// «es que quería saber si…», «vea, este…».
    Rodeos,
    /// La misma pregunta con otras palabras: «en cuánto está», «a cómo está».
    OtrasPalabras,
    /// De usted a tú, o al revés.
    OtroTrato,
    /// Sin signos, con «???», en mayúsculas, con letras de más.
    Signos,
    /// Como sale de un audio: los números en palabras y sin puntuación.
    EnAudio,
}

pub const FORMAS: [Forma; 8] = [Forma::MalEscrita, Forma::Llamando, Forma::Cortes, Forma::Rodeos, Forma::OtrasPalabras, Forma::OtroTrato, Forma::Signos, Forma::EnAudio];

impl Forma {
    pub fn nombre(self) -> &'static str {
        match self {
            Forma::MalEscrita => "mal escrita",
            Forma::Llamando => "con «mijo», «ñaño»…",
            Forma::Cortes => "con saludo o por favor",
            Forma::Rodeos => "con rodeos",
            Forma::OtrasPalabras => "con otras palabras",
            Forma::OtroTrato => "de tú o de usted",
            Forma::Signos => "sin signos o en mayúsculas",
            Forma::EnAudio => "como sale de un audio",
        }
    }
}

/// Cómo llama la gente de aquí a quien le vende.
const LLAMA: [&str; 38] = [
    "amigo", "mi amigo", "amiguito", "mijo", "mijin", "mijito", "ñaño", "ñañito", "ñañon", "pana", "mi pana", "panita", "jefe", "mi jefe", "jefecito", "veci", "vecino", "maestro", "patron", "compadre", "compa", "don", "brother", "bro", "broder",
    "mi estimado", "estimado", "caballero", "señor", "mi llave", "loco", "varon", "mi rey", "socio", "campeon", "papi", "hermano", "inge",
];
const ANTES: [&str; 16] = [
    "buenas", "hola", "buenos dias", "buenas tardes", "buenas noches", "hola que tal", "hola buenas", "disculpe", "disculpa", "una consulta", "una pregunta", "amigo una consulta", "que tal", "muy buenas tardes", "saludos", "oiga",
];
const DESPUES: [&str; 12] = ["por favor", "porfa", "porfavor", "xfa", "gracias", "muchas gracias", "si es tan amable", "si me hace el favor", "le agradezco", "de favor", "muy amable", "porfis"];
const RODEA: [&str; 18] = [
    "es que queria saber", "le escribo para saber", "le escribia para preguntarle", "vea", "vera", "o sea", "este", "mire", "cuenteme", "digame una cosa", "lo que pasa es que queria preguntarle", "queria hacerle una consulta", "y bueno", "ya pues", "a ver",
    "le cuento que queria saber", "yo queria preguntar", "ah y otra cosa",
];
const REMATA: [&str; 10] = ["no", "verdad", "pues", "nomas", "mas o menos", "o como seria", "ahi me dice", "ahi me avisa", "me entiende", "si o que"];

/// Lo que se dice igual. Cada fila, del mismo sentido: se cambia una por otra.
const IGUALES: [&[&str]; 25] = [
    &["cuanto cuesta", "cuanto vale", "en cuanto esta", "a como esta", "que precio tiene", "cuanto pide por", "en cuanto sale", "cual es el precio de"],
    &["me interesa", "estoy interesado en", "me gusta", "ando interesado en", "me llama la atencion"],
    &["donde estan", "donde quedan", "donde se ubican", "por donde quedan", "donde es el patio", "donde estan ubicados"],
    &["carro", "carrito", "auto", "vehiculo"],
    &["fotos", "fotitos", "imagenes", "mas fotos"],
    &["descuento", "rebaja", "rebajita", "descuentito"],
    &["puedo ir", "puedo pasar", "puedo acercarme", "podria ir"],
    &["busco", "ando buscando", "estoy buscando", "necesito"],
    &["esta disponible", "sigue disponible", "todavia lo tiene", "aun lo tiene", "sigue a la venta"],
    &["dan credito", "tienen credito", "dan financiamiento", "se puede a credito", "hacen credito"],
    &["reciben mi carro", "aceptan mi carro", "cogen mi carro", "me reciben el carro"],
    &["parte de pago", "forma de pago"],
    &["que mas tiene", "que otros tiene", "que otros carros tiene", "que mas hay"],
    &["a que hora atienden", "que horario tienen", "hasta que hora atienden", "en que horario atienden"],
    &["mandeme", "enviame", "envieme", "paseme", "mandame"],
    &["lo ultimo", "el ultimo precio", "lo menos", "el precio final"],
    &["ya compre", "ya consegui", "ya adquiri uno", "ya me compre uno"],
    &["no me interesa", "ya no me interesa", "ya no gracias"],
    &["kilometraje", "recorrido", "cuantos kilometros tiene"],
    &["papeles al dia", "papeles en regla", "todo en regla"],
    &["mañana", "mañana mismo"],
    &["dinero", "plata", "billete"],
    &["de contado", "en efectivo", "al contado"],
    &["prueba de manejo", "darle una vuelta", "probarlo"],
    &["garantia", "garantias"],
];
/// Usted → tú. Se usa en las dos direcciones.
const TRATO: [(&str, &str); 22] = [
    ("tiene", "tienes"), ("puede", "puedes"), ("quiere", "quieres"), ("sabe", "sabes"), ("hace", "haces"), ("vende", "vendes"), ("recibe", "recibes"), ("acepta", "aceptas"), ("ofrece", "ofreces"), ("deja", "dejas"), ("da", "das"), ("dice", "dices"),
    ("manda", "mandas"), ("cree", "crees"), ("mandeme", "mandame"), ("envieme", "enviame"), ("paseme", "pasame"), ("digame", "dime"), ("cuenteme", "cuentame"), ("usted", "tu"), ("avíseme", "avisame"), ("ayudeme", "ayudame"),
];
const UNIDADES: [&str; 10] = ["", "mil", "dos mil", "tres mil", "cuatro mil", "cinco mil", "seis mil", "siete mil", "ocho mil", "nueve mil"];
const CIENTOS: [&str; 10] = ["", "cien", "doscientos", "trescientos", "cuatrocientos", "quinientos", "seiscientos", "setecientos", "ochocientos", "novecientos"];

/// «3500» → «tres mil quinientos». Solo miles y cientos redondos: lo demás se deja como está.
fn en_palabras(p: &str) -> Option<String> {
    let n: usize = p.trim_start_matches('$').replace(['.', ','], "").parse().ok()?;
    if !(1000..10_000).contains(&n) || !n.is_multiple_of(100) || (1980..=2030).contains(&n) && n != 2000 {
        return None;
    }
    let (m, c) = (UNIDADES[n / 1000], CIENTOS[n / 100 % 10]);
    Some(if c.is_empty() { m.to_owned() } else { format!("{m} {}", if c == "cien" { "ciento" } else { c }).replace("ciento", "cien") })
}

/// Cambia `de` por `por`, solo si es la palabra o frase entera.
fn cambiar(t: &str, de: &str, por: &str) -> Option<String> {
    let con = format!(" {t} ");
    let i = con.find(&format!(" {de} ")).or_else(|| ["?", ",", "."].iter().find_map(|s| con.find(&format!(" {de}{s}"))))?;
    Some(format!("{}{por}{}", &con[..=i], &con[i + 1 + de.len()..]).trim().to_owned())
}

/// La misma frase dicha de esa forma. `None`: en esta no cambia nada. `t`, en minúsculas y sin tildes.
pub fn dicha(t: &str, f: Forma, a: &mut Azar) -> Option<String> {
    let t = t.trim();
    let sale = match f {
        Forma::MalEscrita => {
            // Con un error por lo menos; si no, no prueba nada.
            (0..6).map(|_| descuidada(t, a)).find(|x| x != t)?
        }
        Forma::Llamando => {
            let v = a.de(&LLAMA);
            match a.hasta(4) {
                0 => format!("{v}, {t}"),
                1 => format!("{v} {t}"),
                2 if t.ends_with('?') => format!("{} {v}?", t.trim_end_matches(['?', ' '])),
                _ => format!("{t} {v}"),
            }
        }
        Forma::Cortes => {
            if a.uno() < 0.5 {
                format!("{}{} {t}", a.de(&ANTES), a.de(&["", ",", "."]))
            } else if t.ends_with('?') {
                format!("{} {}?", t.trim_end_matches(['?', ' ']), a.de(&DESPUES))
            } else {
                format!("{t}{} {}", a.de(&["", ","]), a.de(&DESPUES))
            }
        }
        Forma::Rodeos => {
            if a.uno() < 0.7 {
                format!("{}{} {t}", a.de(&RODEA), a.de(&["", ","]))
            } else {
                format!("{}, {}?", t.trim_end_matches(['?', ' ']), a.de(&REMATA))
            }
        }
        Forma::OtrasPalabras => {
            let mut filas: Vec<&[&str]> = IGUALES.iter().copied().filter(|v| v.iter().any(|x| cambiar(t, x, "·").is_some())).collect();
            if filas.is_empty() {
                return None;
            }
            let fila = filas.swap_remove(a.hasta(filas.len()));
            // La más larga que esté: «mas fotos» antes que «fotos».
            let hay = fila.iter().filter(|x| cambiar(t, x, "·").is_some()).max_by_key(|x| x.len())?;
            let otras: Vec<&str> = fila.iter().copied().filter(|x| x != hay).collect();
            cambiar(t, hay, a.de(&otras))?
        }
        Forma::OtroTrato => {
            let hay: Vec<(&str, &str)> = TRATO.iter().flat_map(|(u, v)| [(*u, *v), (*v, *u)]).filter(|(de, _)| cambiar(t, de, "·").is_some()).collect();
            let al_reves = |de: &str| TRATO.iter().any(|(_, v)| *v == de);
            // Todas en la misma dirección: nadie dice «tienes» y «mándeme» en la misma frase.
            let hacia_tu = !hay.iter().any(|(de, _)| al_reves(de));
            let mut s = t.to_owned();
            for (de, por) in hay.iter().filter(|(de, _)| al_reves(de) != hacia_tu) {
                s = cambiar(&s, de, por).unwrap_or(s);
            }
            s
        }
        Forma::Signos => match a.hasta(5) {
            0 => t.replace(['?', ',', '.', '!'], ""),
            1 => format!("{}???", t.trim_end_matches('?')),
            2 => t.to_uppercase(),
            3 => format!("{t}..."),
            _ => {
                let c = t.trim_end_matches('?').chars().next_back().filter(|c| "aeio".contains(*c))?;
                format!("{}{c}{c}", t.trim_end_matches('?'))
            }
        },
        Forma::EnAudio => {
            let sin: Vec<String> = t.split_whitespace().map(|p| en_palabras(p.trim_matches([',', '?'])).unwrap_or_else(|| p.replace(['?', ',', '.', '!'], "").replace("4x4", "cuatro por cuatro").replace("4x2", "cuatro por dos"))).collect();
            sin.join(" ")
        }
    };
    let sale = sale.split_whitespace().collect::<Vec<_>>().join(" ");
    (sale != t && !sale.is_empty()).then_some(sale)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn cada_forma_cambia_como_se_dice_y_no_lo_que_se_dice() {
        let mut a = Azar::nuevo(7);
        for (t, f, tiene) in [
            ("cuanto cuesta el corsa?", Forma::OtrasPalabras, "corsa"),
            ("tiene fotos del aveo?", Forma::OtroTrato, "tienes fotos"),
            ("mandame la ubicacion", Forma::OtroTrato, "mandeme"),
            ("tengo 3500 para un carro", Forma::EnAudio, "tres mil quinientos"),
            ("le doy 2000", Forma::EnAudio, "dos mil"),
            ("es 4x4?", Forma::EnAudio, "cuatro por cuatro"),
        ] {
            let x = dicha(t, f, &mut a).unwrap();
            assert!(x.contains(tiene) && x != t, "{t}: {x}");
        }
        // Lo que no se puede cambiar no se cuenta como probado.
        assert_eq!(dicha("un corsa del 2005", Forma::EnAudio, &mut a), None, "es un año, no un precio");
        assert_eq!(dicha("la direccion", Forma::OtrasPalabras, &mut a), None);
        // Con la misma semilla, siempre lo mismo.
        let v = |s| FORMAS.iter().filter_map(|f| dicha("cuanto cuesta el corsa?", *f, &mut Azar::nuevo(s))).collect::<Vec<_>>();
        assert_eq!(v(3), v(3));
        assert!(v(3).len() >= 6, "{:?}", v(3));
    }
}
