//! Arma, con las charlas de este negocio, lo que se estudia y lo que se examina. Lee y escribe solo en esta PC: el resultado lleva
//! conversaciones reales y nunca entra al repositorio.
//!
//! - Una charla entera es de estudio o de examen, nunca de las dos. El reparto es el del examen de siempre (`chat % 3 == 0`).
//! - Lo que escribió el dueño desde su teléfono es el ejemplo. Lo escrito a mano desde Órbita va aparte: muchas veces no fue él.
//! - Los números largos y las placas se tapan: un modelo que los aprenda podría decírselos a otro cliente.

use std::collections::{HashMap, HashSet};

/// Quién escribió algo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Autor {
    Cliente,
    Dueno,
    AMano,
    Orbita,
}

impl Autor {
    pub fn nombre(self) -> &'static str {
        match self {
            Autor::Cliente => "cliente",
            Autor::Dueno => "dueno",
            Autor::AMano => "a_mano",
            Autor::Orbita => "orbita",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dicho {
    pub chat: i64,
    pub autor: Autor,
    pub texto: String,
    /// En segundos desde 1970.
    pub fecha: i64,
}

/// Un cliente dijo algo y alguien le contestó. Los mensajes seguidos de un mismo lado van juntos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turno {
    pub chat: i64,
    pub examen: bool,
    pub antes: Vec<(Autor, String)>,
    pub cliente: Vec<String>,
    pub autor: Autor,
    pub respuesta: Vec<String>,
    /// Lo que tardó en contestar, en segundos.
    pub tardo: i64,
}

/// De esta charla no se estudia nada.
pub fn es_examen(chat: i64) -> bool {
    chat % 3 == 0
}

/// Cuántas líneas de contexto lleva cada turno.
const ANTES: usize = 8;
/// Una respuesta de otro día ya no contesta a lo mismo.
const MUY_TARDE: i64 = 12 * 3600;
/// Lo mismo, palabra por palabra, en tantas charlas: es una plantilla del teléfono, no una respuesta.
const PLANTILLA: usize = 4;

/// Tapa teléfonos, cédulas, cuentas, placas y enlaces. Precios, años y kilómetros se quedan.
pub fn tapar(texto: &str) -> String {
    texto.split('\n').map(|l| por_trozos(l).split(' ').map(tapada).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n")
}

/// Un celular escrito por trozos: «099 111 2223», «+593 99 111 2223». «E 320 1998» no lo es.
fn por_trozos(linea: &str) -> String {
    let v: Vec<&str> = linea.split(' ').collect();
    let cifras = |p: &str| p.chars().filter(char::is_ascii_digit).count();
    let solo = |p: &str| cifras(p) > 0 && p.chars().all(|c| c.is_ascii_digit() || "+-().,".contains(c));
    let (mut sale, mut i) = (vec![], 0);
    while i < v.len() {
        let n = v[i..].iter().take_while(|p| solo(p)).count();
        let empieza = v[i].trim_start_matches(['+', '(']);
        if n > 1 && (empieza.starts_with("09") || empieza.starts_with("593")) && v[i..i + n].iter().map(|p| cifras(p)).sum::<usize>() >= 9 {
            sale.push("[numero]");
            i += n;
        } else {
            sale.push(v[i]);
            i += 1;
        }
    }
    sale.join(" ")
}

fn tapada(p: &str) -> String {
    if p.contains("://") || p.starts_with("www.") {
        return "[enlace]".into();
    }
    if p.contains('@') && p.contains('.') {
        return "[correo]".into();
    }
    let nucleo = p.trim_matches(|c: char| !c.is_alphanumeric());
    let limpio: String = nucleo.chars().filter(|c| c.is_alphanumeric()).collect();
    let cifras = limpio.chars().filter(char::is_ascii_digit).count();
    let letras = limpio.chars().count() - cifras;
    // «120.000» son kilómetros; siete cifras o más ya son el número de algo o de alguien.
    if cifras >= 7 && letras == 0 {
        return p.replace(nucleo, "[numero]");
    }
    let (a, b) = limpio.split_at(limpio.char_indices().nth(3).map_or(limpio.len(), |x| x.0));
    let carro = a.chars().all(|c| c.is_ascii_uppercase()) && a.len() == 3 && matches!(b.len(), 3 | 4) && b.chars().all(|c| c.is_ascii_digit());
    if carro { p.replace(nucleo, "[placa]") } else { p.to_owned() }
}

fn igualado(t: &str) -> String {
    t.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Las charlas, cada una en orden, vueltas turnos.
pub fn turnos(dichos: &[Dicho]) -> Vec<Turno> {
    let mut donde: HashMap<String, HashSet<i64>> = HashMap::new();
    for d in dichos.iter().filter(|d| d.autor == Autor::Dueno && d.texto.split_whitespace().count() >= 5) {
        donde.entry(igualado(&d.texto)).or_default().insert(d.chat);
    }
    let vale = |d: &&Dicho| !d.texto.trim().is_empty() && !(d.autor == Autor::Dueno && donde.get(&igualado(&d.texto)).is_some_and(|c| c.len() >= PLANTILLA));
    // Primero, juntos los que van seguidos del mismo lado.
    let mut grupos: Vec<(i64, Autor, Vec<String>, i64, i64)> = vec![];
    for d in dichos.iter().filter(vale) {
        let t = tapar(d.texto.trim());
        match grupos.last_mut() {
            Some(g) if g.0 == d.chat && g.1 == d.autor && d.fecha - g.4 < MUY_TARDE => {
                g.2.push(t);
                g.4 = d.fecha;
            }
            _ => grupos.push((d.chat, d.autor, vec![t], d.fecha, d.fecha)),
        }
    }
    let mut v = vec![];
    for i in 1..grupos.len() {
        let (c, r) = (&grupos[i - 1], &grupos[i]);
        if c.0 != r.0 || c.1 != Autor::Cliente || r.1 == Autor::Cliente || r.3 - c.4 > MUY_TARDE {
            continue;
        }
        let mut antes: Vec<(Autor, String)> = grupos[..i - 1].iter().rev().take_while(|g| g.0 == c.0).flat_map(|g| g.2.iter().rev().map(|t| (g.1, t.clone()))).take(ANTES).collect();
        antes.reverse();
        v.push(Turno { chat: c.0, examen: es_examen(c.0), antes, cliente: c.2.clone(), autor: r.1, respuesta: r.2.clone(), tardo: r.3 - c.4 });
    }
    v
}

/// Lo que sale de la base: charla, si es nuestro, si lo escribió Órbita sola, si se escribió desde su pantalla, qué dice y cuándo.
pub fn de_la_base(v: Vec<(i64, bool, bool, bool, String, i64)>) -> Vec<Dicho> {
    v.into_iter()
        .map(|(chat, propio, sola, aqui, texto, fecha)| {
            let autor = match (propio, sola, aqui) {
                (false, ..) => Autor::Cliente,
                (_, true, _) => Autor::Orbita,
                (.., true) => Autor::AMano,
                _ => Autor::Dueno,
            };
            Dicho { chat, autor, texto, fecha }
        })
        .collect()
}

/// Las frases de clientes de un examen: una lista JSON o una por línea, con el mensaje en `t` o en `cliente`.
pub fn frases_de(archivo: &str) -> serde_json::Result<Vec<String>> {
    use serde_json::Value;
    let v: Vec<Value> = if archivo.trim_start().starts_with('[') { serde_json::from_str(archivo)? } else { archivo.lines().filter(|l| !l.trim().is_empty()).map(serde_json::from_str).collect::<Result<_, _>>()? };
    Ok(v.iter().flat_map(|x| x["t"].as_str().into_iter().chain(x["cliente"].as_array().into_iter().flatten().filter_map(Value::as_str))).map(str::to_owned).collect())
}

/// Pasa al examen los turnos cuya pregunta ya está en uno. «Hola» y «ok» los dice todo el mundo: cuentan desde tres palabras.
/// En lo dicho antes sí puede aparecer: ahí es contexto, no lo que se aprende a contestar.
pub fn nunca_estudiar(v: &mut [Turno], frases: &[String]) -> usize {
    let clave = |t: &str| Some(igualado(&tapar(t.trim()))).filter(|t| t.split_whitespace().count() >= 3);
    let fuera: HashSet<String> = frases.iter().filter_map(|f| clave(f)).collect();
    let mut n = 0;
    for t in v.iter_mut().filter(|t| !t.examen) {
        if t.cliente.iter().filter_map(|c| clave(c)).any(|c| fuera.contains(&c)) {
            t.examen = true;
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn d(chat: i64, autor: Autor, texto: &str, fecha: i64) -> Dicho {
        Dicho { chat, autor, texto: texto.into(), fecha }
    }

    #[test]
    fn tapa_lo_que_no_se_puede_repetir_y_deja_lo_que_ensena() {
        for (t, queda) in [
            ("llámeme al 0991112223, gracias", "llámeme al [numero], gracias"),
            ("es el 099 111 2223 llame", "es el [numero] llame"),
            ("+593 99 111 2223", "[numero]"),
            ("Mercedes Benz E 320 1998 en 3 500", "Mercedes Benz E 320 1998 en 3 500"),
            ("mi placa es XYZ-1234.", "mi placa es [placa]."),
            ("vale $3.500, es 2004 y tiene 120.000 km", "vale $3.500, es 2004 y tiene 120.000 km"),
            ("mire https://ejemplo.test/a", "mire [enlace]"),
            ("ñandú año", "ñandú año"),
            ("", ""),
        ] {
            assert_eq!(tapar(t), queda);
        }
    }

    #[test]
    fn junta_lo_seguido_y_no_mezcla_charlas() {
        let v = turnos(&[
            d(1, Autor::Cliente, "hola", 0), d(1, Autor::Cliente, "precio?", 10), d(1, Autor::Dueno, "tres mil", 60), d(1, Autor::Dueno, "negociable", 70),
            d(2, Autor::Dueno, "buenas", 80), d(2, Autor::Cliente, "sigue en venta?", 90), d(2, Autor::Orbita, "Sí", 95),
        ]);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].cliente.len(), v[0].respuesta.len(), v[0].tardo, v[0].autor), (2, 2, 50, Autor::Dueno));
        assert_eq!(v[1].antes, [(Autor::Dueno, "buenas".to_owned())], "nada de la otra charla");
    }

    #[test]
    fn una_charla_es_de_estudio_o_de_examen() {
        let todo: Vec<Dicho> = (1..=9).flat_map(|c| [d(c, Autor::Cliente, "hola", 0), d(c, Autor::Dueno, "qué tal", 5), d(c, Autor::Cliente, "ya", 9), d(c, Autor::Dueno, "listo", 12)]).collect();
        let v = turnos(&todo);
        let de = |e: bool| v.iter().filter(|t| t.examen == e).map(|t| t.chat).collect::<HashSet<_>>();
        assert!(de(true).is_disjoint(&de(false)) && de(true).len() == 3 && v.len() == 18);
    }

    #[test]
    fn ni_plantillas_ni_respuestas_de_otro_dia() {
        let plantilla = "gracias por escribir, en un momento le atiendo";
        let mut todo: Vec<Dicho> = (1..=4).flat_map(|c| [d(c, Autor::Cliente, "hola", 0), d(c, Autor::Dueno, plantilla, 1)]).collect();
        todo.extend([d(5, Autor::Cliente, "hola", 0), d(5, Autor::Dueno, "disculpe la demora", 2 * 86_400)]);
        assert!(turnos(&todo).is_empty());
    }

    #[test]
    fn lo_que_ya_es_examen_no_se_estudia() {
        let mut v = turnos(&[d(1, Autor::Cliente, "¿Me  lo deja en 900?", 0), d(1, Autor::Dueno, "no me alcanza", 5), d(2, Autor::Cliente, "hola", 0), d(2, Autor::Dueno, "qué tal", 5)]);
        let mut f = frases_de(r#"[{"t":"¿me lo deja en 900?","e":["oferta"]}]"#).unwrap();
        f.extend(frases_de("{\"cliente\":[\"hola\",\"otra cosa más\"]}\n\n").unwrap());
        assert_eq!((f.len(), nunca_estudiar(&mut v, &f)), (3, 1));
        assert!(v[0].examen && !v[1].examen, "un saludo no aparta la charla");
        assert!(frases_de("esto no es JSON").is_err(), "un examen ilegible no pasa callado");
    }

    #[test]
    fn se_sabe_quien_escribio() {
        let f = |propio, sola, aqui| de_la_base(vec![(1, propio, sola, aqui, "x".into(), 0)])[0].autor;
        assert_eq!([f(false, false, false), f(true, true, false), f(true, false, true), f(true, false, false)], [Autor::Cliente, Autor::Orbita, Autor::AMano, Autor::Dueno]);
    }
}
