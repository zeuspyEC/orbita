//! En qué se fija la red: pedazos de cada palabra, las palabras como suenan, las parejas, y qué clase de cosa nombra (un modelo, un
//! precio, un día). Cada rasgo cae en una de `CASILLAS`.

use orbita_intenciones::{modelos, normalizar, sonido};

pub const CASILLAS: usize = 1 << 15;

fn casilla(clase: u8, t: &str) -> u32 {
    // FNV-1a: corta y siempre igual, en cualquier equipo.
    let mut h: u32 = 0x811c_9dc5;
    for b in std::iter::once(clase).chain(t.bytes()) {
        h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
    }
    (h ^ (h >> 15)) % CASILLAS as u32
}

const DIAS: [&str; 13] = ["lunes", "martes", "miercoles", "jueves", "viernes", "sabado", "domingo", "hoy", "manana", "finde", "semana", "feriado", "navidad"];
const COLORES: [&str; 26] = [
    "rojo", "roja", "azul", "gris", "plomo", "ploma", "blanco", "blanca", "negro", "negra", "verde", "plateado", "plateada", "dorado", "dorada", "vino", "amarillo", "amarilla", "celeste", "beige", "cafe", "naranja",
    "rojito", "azulito", "blanquito", "negrito",
];
const LUGARES: [&str; 22] = [
    "guayaquil", "cuenca", "ambato", "latacunga", "ibarra", "riobamba", "loja", "manta", "portoviejo", "machala", "esmeraldas", "quevedo", "otavalo", "cayambe", "tulcan", "babahoyo", "milagro", "puyo", "tena", "macas", "costa",
    "oriente",
];

/// Qué clase de cosa es esa palabra, si se sabe.
fn clase(p: &str) -> Option<&'static str> {
    if let Some(c) = p.chars().next().filter(char::is_ascii_digit) {
        let _ = c;
        let n: i64 = p.replace(['.', ','], "").parse().unwrap_or(-1);
        return Some(match n {
            1950..=2035 if n != 2000 => "#anio",
            300..=99_999 => "#precio",
            100_000.. => "#muchos",
            0..=31 => "#pocos",
            _ => "#cifra",
        });
    }
    if DIAS.contains(&p) {
        return Some("#dia");
    }
    if COLORES.contains(&p) {
        return Some("#color");
    }
    if LUGARES.contains(&p) {
        return Some("#lugar");
    }
    None
}

/// Las casillas que enciende un mensaje, sin repetir.
pub fn de(texto: &str) -> Vec<u32> {
    let t = normalizar(texto);
    let mut p: Vec<String> = t.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | ',' | '$'))).map(|x| x.trim_matches(['.', ',', '$']).to_owned()).filter(|x| !x.is_empty()).collect();
    p.truncate(60);
    let mut v: Vec<u32> = Vec::with_capacity(p.len() * 20 + 8);
    if texto.contains('?') {
        v.push(casilla(0, "?"));
    }
    v.push(casilla(0, match p.len() { 0 => "vacio", 1 => "una", 2..=3 => "corta", 4..=8 => "media", 9..=20 => "larga", _ => "muy larga" }));
    if modelos::modelo(&t).is_some() {
        v.push(casilla(0, "#modelo"));
    }
    let clases: Vec<Option<&str>> = p.iter().map(|x| clase(x)).collect();
    // Con lo que nombra en lugar de su nombre: «el #color», «le doy #precio».
    let vista = |i: usize| clases[i].unwrap_or(p[i].as_str());
    for i in 0..p.len() {
        let w = &p[i];
        if let Some(c) = clases[i] {
            v.push(casilla(0, c));
        }
        v.push(casilla(1, w));
        v.push(casilla(2, &sonido(w)));
        if i + 1 < p.len() {
            v.push(casilla(3, &format!("{} {}", vista(i), vista(i + 1))));
            v.push(casilla(3, &format!("{} {}", sonido(vista(i)), sonido(vista(i + 1)))));
        }
        if i + 2 < p.len() {
            v.push(casilla(4, &format!("{} {} {}", vista(i), vista(i + 1), vista(i + 2))));
        }
        if clases[i].is_none() {
            // Pedazos de dos a cinco letras, con el borde marcado.
            let c: Vec<char> = std::iter::once('<').chain(sonido(w).chars()).chain(std::iter::once('>')).collect();
            for n in 2..=5 {
                for g in c.windows(n) {
                    v.push(casilla(5, &g.iter().collect::<String>()));
                }
            }
        }
    }
    if p.len() == 1 {
        v.push(casilla(6, vista(0)));
    }
    v.sort_unstable();
    v.dedup();
    v
}
