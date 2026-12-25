//! De `semillas.txt` a miles de ejemplos: cada frase con otros modelos, precios y días, con y sin saludo, bien y mal escrita.

use orbita_intenciones::normalizar;

use crate::red::Ejemplo;
use crate::ruido::{Azar, descuidada};
use crate::variaciones::{FORMAS, dicha};

pub const DE_FABRICA: &str = include_str!("../semillas.txt");
/// Lo mismo dicho con rodeos, como habla la gente: las escribió quien le enseña (dueño, 24-dic).
pub const LECCIONES: &str = include_str!("../lecciones.txt");

const MODELOS: [&str; 46] = [
    "corsa", "aveo", "sail", "spark", "optra", "cruze", "vitara", "grand vitara", "kia rio", "cerato", "sportage", "picanto", "accent", "tucson", "getz", "corolla", "yaris", "hilux", "sentra", "tiida", "x-trail", "ranger",
    "ecosport", "civic", "gol", "golf", "jetta", "logan", "sandero", "duster", "megane", "clio", "palio", "uno", "fiorino", "mille", "206", "207", "c3", "montero", "lancer", "forsa", "swift", "niva", "luv", "d-max",
];
const MARCAS: [&str; 14] = ["chevrolet", "kia", "hyundai", "toyota", "nissan", "mazda", "ford", "honda", "volkswagen", "renault", "fiat", "peugeot", "suzuki", "lada"];
const DIAS: [&str; 7] = ["lunes", "martes", "miercoles", "jueves", "viernes", "sabado", "domingo"];
const COLORES: [&str; 10] = ["rojo", "azul", "gris", "plomo", "blanco", "negro", "verde", "plateado", "dorado", "vino"];
const CIUDADES: [&str; 12] = ["guayaquil", "ambato", "ibarra", "latacunga", "riobamba", "loja", "cuenca", "manta", "santo domingo", "tulcan", "lago agrio", "machala"];
const ABRE: [&str; 18] = ["", "", "", "", "", "amigo ", "buenas ", "hola ", "disculpe ", "mi estimado ", "buenas tardes ", "amigo una consulta ", "oiga ", "por favor ", "bro ", "ñaño ", "señor ", "y "];
const CIERRA: [&str; 13] = ["", "", "", "", "", " por favor", " amigo", " porfa", " gracias", " mi pana", " estimado", "?", " jefe"];
/// A una respuesta corta no se le agrega nada: «sí amigo una consulta» ya es otra cosa.
const SUELTAS: [&str; 5] = ["si", "no", "nada", "saludo", "cortesia"];

fn llenar(t: &str, a: &mut Azar) -> String {
    let mut s = t.to_owned();
    while let Some(i) = s.find('{') {
        let Some(j) = s[i..].find('}').map(|x| x + i) else { break };
        let v = match &s[i + 1..j] {
            "m" => a.de(&MODELOS).to_owned(),
            "marca" => a.de(&MARCAS).to_owned(),
            "d" => a.de(&DIAS).to_owned(),
            "c" => a.de(&COLORES).to_owned(),
            "ciudad" => a.de(&CIUDADES).to_owned(),
            "a" => (1995 + a.hasta(29)).to_string(),
            _ => {
                let (m, c) = (2 + a.hasta(8), a.hasta(10));
                match a.hasta(4) {
                    0 => format!("{m}{c}00"),
                    1 => format!("{m}.{c}00"),
                    2 => format!("{m} mil"),
                    _ => format!("${m}{c}00"),
                }
            }
        };
        s.replace_range(i..=j, &v);
    }
    s
}

/// (tema, frase) de un archivo de semillas: `[tema]` y debajo una frase por renglón.
pub fn frases(archivo: &str) -> Vec<(&str, &str)> {
    let mut tema = "";
    let mut v = vec![];
    for l in archivo.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if let Some(t) = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            tema = t;
        } else if !tema.is_empty() {
            v.push((tema, l));
        }
    }
    v
}

/// Cada frase, `veces` veces y siempre distinta. La primera va tal cual.
pub fn ejemplos(archivo: &str, veces: usize, a: &mut Azar) -> Vec<Ejemplo> {
    let mut v = vec![];
    for (tema, f) in frases(archivo) {
        for i in 0..veces {
            let t = normalizar(&llenar(f, a));
            let t = if i == 0 || SUELTAS.contains(&tema) { t } else { format!("{}{t}{}", normalizar(a.de(&ABRE)), a.de(&CIERRA)) };
            v.push(Ejemplo { texto: if i == 0 { t } else { descuidada(&t, a) }, tema: tema.to_owned(), peso: 1.0 });
        }
    }
    v
}

/// Cuánto más pesan las semillas que las lecciones.
const PESO_DE_ANTES: f32 = 2.0;

/// Todo lo que se estudia: las semillas y las lecciones, cada una `veces` veces, y las lecciones además dichas de otras formas (`variaciones.rs`).
pub fn todo(veces: usize, a: &mut Azar) -> Vec<Ejemplo> {
    let mut v = ejemplos(DE_FABRICA, veces, a);
    // Lo que ya entendía bien pesa más: aprender algo nuevo no puede costar lo de antes (dueño, 24-dic).
    v.iter_mut().for_each(|e| e.peso = PESO_DE_ANTES);
    v.extend(ejemplos(LECCIONES, veces, a));
    for (tema, f) in frases(LECCIONES).into_iter().chain(frases(DE_FABRICA)).filter(|x| !SUELTAS.contains(&x.0)) {
        for forma in FORMAS {
            if let Some(texto) = dicha(&normalizar(&llenar(f, a)), forma, a) {
                v.push(Ejemplo { texto: normalizar(&texto), tema: tema.to_owned(), peso: 0.7 });
            }
        }
    }
    v
}

/// Un mensaje real enseña también sus versiones mal escritas, sin cambiarle el sentido.
pub fn variar(e: &Ejemplo, veces: usize, a: &mut Azar) -> Vec<Ejemplo> {
    let t = normalizar(&e.texto);
    std::iter::once(e.clone()).chain((1..veces).map(|_| Ejemplo { texto: descuidada(&t, a), ..e.clone() })).collect()
}
