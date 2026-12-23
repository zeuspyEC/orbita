//! Reconoce qué pide el cliente por parecido con las frases de la base de casos, cuando las reglas fijas no lo
//! entienden: faltas de ortografía, palabras pegadas, frases a medias. Nunca adivina: si el parecido no es claro, o dos
//! temas distintos se parecen casi igual, no reconoce nada y la conversación pasa a una persona.

use std::collections::HashSet;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::IntoResponse;
use orbita_datos::casos::{self, Caso};
use orbita_datos::sesiones::Rol;
use orbita_intenciones::{Intencion, normalizar};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Estado, Fallo, Yo};

/// Desde cuánto parecido (0 a 1) se da por reconocida una frase.
pub const UMBRAL: f32 = 0.7;
/// Cuánto debe ganarle el mejor tema al siguiente de otro tema para no dudar entre los dos.
pub const MARGEN: f32 = 0.15;
/// Desde cuánto dos palabras se dan por la misma escrita distinto («traspazo», «traspaso»).
const MISMA: f32 = 0.6;

fn palabras(t: &str) -> Vec<String> {
    normalizar(t).split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).map(sonido).collect()
}

/// La palabra como suena: así se escribe en el chat. Abreviaturas comunes, la hache muda, y las letras que en el
/// español de aquí suenan igual (z, s y c suave; b y v; ll e y).
fn sonido(p: &str) -> String {
    let p = match p {
        "q" | "k" | "ke" | "qe" => "que",
        "x" => "por",
        "d" => "de",
        "tb" | "tmb" => "tambien",
        "xq" | "pq" | "porq" => "porque",
        "ud" | "usd" => "usted",
        "bn" => "bien",
        "dnd" => "donde",
        "pls" | "plis" | "xfa" | "porfa" | "porfis" => "porfavor",
        p => p,
    };
    let c: Vec<char> = p.chars().collect();
    let mut s = String::with_capacity(p.len());
    for (i, &x) in c.iter().enumerate() {
        let sig = c.get(i + 1).copied();
        match x {
            'h' if i == 0 || c[i - 1] != 'c' => {}
            'z' => s.push('s'),
            'c' if matches!(sig, Some('e' | 'i')) => s.push('s'),
            'v' => s.push('b'),
            'l' if sig == Some('l') => {}
            'l' if i > 0 && c[i - 1] == 'l' => s.push('y'),
            x => s.push(x),
        }
    }
    s
}

/// Trigramas de letras de una palabra, con el borde marcado: «hola» da « ho», «hol», «ola», «la ».
fn trigramas(p: &str) -> HashSet<[char; 3]> {
    let c: Vec<char> = std::iter::once(' ').chain(p.chars()).chain(std::iter::once(' ')).collect();
    c.windows(3).map(|w| [w[0], w[1], w[2]]).collect()
}

/// Cuánto se parecen dos palabras: 1 si son la misma, el coeficiente de Dice de sus trigramas si se parecen bastante,
/// y 0 si no. Las cifras solo valen iguales: «3 puertas» no es «2 puertas».
fn misma(a: &str, b: &str) -> f32 {
    if a == b {
        return 1.0;
    }
    if a.chars().any(|c| c.is_ascii_digit()) || b.chars().any(|c| c.is_ascii_digit()) || a.len() < 3 || b.len() < 3 {
        return 0.0;
    }
    let (x, y) = (trigramas(a), trigramas(b));
    let d = 2.0 * x.intersection(&y).count() as f32 / (x.len() + y.len()) as f32;
    if d >= MISMA { d } else { 0.0 }
}

/// Niega lo que dice: «ya no me interesa» no es «sí me interesa».
fn niega(p: &[String]) -> bool {
    p.iter().any(|w| matches!(w.as_str(), "no" | "ni" | "nunca" | "tampoco" | "ningun" | "ninguno" | "ninguna"))
}

/// Cuánto informa cada palabra: las que salen en muchas frases («que», «el», «tiene») casi nada; las raras, mucho.
struct Pesos {
    frases: f32,
    cuantas: std::collections::HashMap<String, f32>,
}

impl Pesos {
    fn de(casos: &[Vec<String>]) -> Self {
        let mut cuantas = std::collections::HashMap::new();
        for c in casos {
            for w in c.iter().collect::<HashSet<_>>() {
                *cuantas.entry(w.clone()).or_insert(0.0) += 1.0;
            }
        }
        Pesos { frases: casos.len() as f32, cuantas }
    }

    fn de_palabra(&self, w: &str) -> f32 {
        // «q», «d», «x», «y»: abreviaturas y enlaces, casi no dicen qué pide.
        if w.len() <= 2 {
            return 0.3;
        }
        ((self.frases + 1.0) / (self.cuantas.get(w).copied().unwrap_or(0.0) + 1.0)).ln() + 1.0
    }

    /// La palabra que más informa de una frase: la que la distingue de las demás.
    fn clave<'a>(&self, f: &'a [String]) -> Option<&'a String> {
        f.iter().max_by(|a, b| self.de_palabra(a).total_cmp(&self.de_palabra(b)))
    }
}

/// Qué parte de lo que pesa `a` encuentra su palabra en `b`.
fn cubre(a: &[String], b: &[String], p: &Pesos) -> f32 {
    let total: f32 = a.iter().map(|w| p.de_palabra(w)).sum();
    if total == 0.0 {
        return 0.0;
    }
    a.iter().map(|w| p.de_palabra(w) * b.iter().map(|x| misma(w, x)).fold(0.0, f32::max)).sum::<f32>() / total
}

/// Parecido entre lo que dijo el cliente y una frase de la base: la media armónica de cuánto cubre cada una a la otra,
/// y nada si una niega y la otra no.
fn puntos(a: &[String], b: &[String], p: &Pesos) -> f32 {
    if niega(a) != niega(b) {
        return 0.0;
    }
    // Sin la palabra que distingue a la frase de la base, no es ese caso: «cuánto es lo del carro» no es «lo último».
    if p.clave(b).is_some_and(|k| !a.iter().any(|w| misma(w, k) > 0.0)) {
        return 0.0;
    }
    let (x, y) = (cubre(a, b, p), cubre(b, a, p));
    if x + y == 0.0 { 0.0 } else { 2.0 * x * y / (x + y) }
}

/// El caso que corresponde a `texto`, si hay uno claro.
pub fn reconocer<'a>(texto: &str, casos: &'a [Caso]) -> Option<&'a Caso> {
    elegir(texto, casos, UMBRAL, MARGEN)
}

fn elegir<'a>(texto: &str, casos: &'a [Caso], umbral: f32, margen: f32) -> Option<&'a Caso> {
    let dice = palabras(texto);
    // Muy corto para parecerse con certeza a algo («ok», «si», «?»).
    if dice.iter().map(String::len).sum::<usize>() < 4 {
        return None;
    }
    let frases: Vec<Vec<String>> = casos.iter().map(|c| palabras(&c.frase)).collect();
    let pesos = Pesos::de(&frases);
    let mut lista: Vec<(f32, &Caso)> = frases.iter().zip(casos).map(|(f, c)| (puntos(&dice, f, &pesos), c)).collect();
    lista.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (mejor, caso) = *lista.first()?;
    let otro = lista.iter().find(|(_, c)| c.tema != caso.tema).map_or(0.0, |x| x.0);
    (mejor >= umbral && mejor - otro >= margen).then_some(caso)
}

/// Un tema vale si es una intención que el motor conoce, o «persona»: ese caso lo atiende alguien del negocio.
pub fn tema_valido(t: &str) -> bool {
    t == "persona" || Intencion::leer(t).is_some()
}

fn json_de(c: &Caso) -> Value {
    json!({ "id": c.id, "frase": c.frase, "tema": c.tema, "origen": c.origen, "usos": c.usos })
}

/// La base de casos, los temas que admite y lo último que el motor no supo contestar.
pub(crate) async fn ver(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    let b = &e.0.base;
    let lista = casos::listar(b, yo.persona.empresa).await?;
    let pendientes = casos::por_resolver(b, yo.persona.empresa, 100).await?;
    let mut temas: Vec<&str> = Intencion::TODAS.iter().map(|i| i.texto()).collect();
    temas.push("persona");
    Ok(Json(json!({
        "casos": lista.iter().map(json_de).collect::<Vec<_>>(),
        "temas": temas,
        "por_resolver": pendientes.iter().map(|p| json!({ "conversacion": p.conversacion_id, "texto": p.texto, "motivo": p.motivo })).collect::<Vec<_>>(),
    })))
}

#[derive(Deserialize)]
pub(crate) struct Nuevo {
    frase: String,
    tema: String,
    #[serde(default)]
    origen: Option<String>,
}

fn validar(n: impl IntoIterator<Item = Nuevo>) -> Result<Vec<Caso>, Fallo> {
    let mut v = vec![];
    for x in n {
        let tema = x.tema.trim().to_lowercase();
        if !tema_valido(&tema) {
            return Err(Fallo::Invalido("Hay un tema que no existe"));
        }
        let origen = x.origen.unwrap_or_else(|| "dueno".into());
        if !casos::ORIGENES.contains(&origen.as_str()) {
            return Err(Fallo::Invalido("El origen es chat, dueno o prueba"));
        }
        let Some(frase) = casos::limpia(&x.frase) else { return Err(Fallo::Invalido("Cada frase tiene de 1 a 300 letras")) };
        v.push(Caso { id: 0, frase, tema, origen, usos: 0 });
    }
    Ok(v)
}

/// Agrega o corrige casos. Solo el dueño enseña al motor.
pub(crate) async fn guardar(State(e): State<Estado>, yo: Yo, Json(n): Json<Vec<Nuevo>>) -> Result<Json<Value>, Fallo> {
    if yo.persona.rol != Rol::Dueno {
        return Err(Fallo::NoExiste);
    }
    if n.len() > 1000 {
        return Err(Fallo::Invalido("De a 1000 casos como mucho"));
    }
    let v = validar(n)?;
    let guardados = casos::guardar(&e.0.base, yo.persona.empresa, &v).await?;
    Ok(Json(json!({ "guardados": guardados })))
}

pub(crate) async fn quitar(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    if yo.persona.rol != Rol::Dueno || !casos::borrar(&e.0.base, yo.persona.empresa, id).await? {
        return Err(Fallo::NoExiste);
    }
    Ok(Json(json!({ "quitado": id })))
}

/// Un campo para CSV con punto y coma (lo que abre Excel en español), entre comillas si hace falta.
fn campo(t: &str) -> String {
    if t.contains([';', '"', '\n', '\r']) { format!("\"{}\"", t.replace('"', "\"\"")) } else { t.to_owned() }
}

/// Lee un CSV con punto y coma o coma, con comillas. Devuelve las filas.
fn filas(texto: &str) -> Vec<Vec<String>> {
    let sep = if texto.lines().next().is_some_and(|l| l.contains(';')) { ';' } else { ',' };
    let (mut filas, mut fila, mut campo, mut comillas) = (vec![], vec![], String::new(), false);
    let mut c = texto.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(x) = c.next() {
        match (x, comillas) {
            ('"', true) if c.peek() == Some(&'"') => {
                campo.push('"');
                c.next();
            }
            ('"', _) => comillas = !comillas,
            (x, false) if x == sep => fila.push(std::mem::take(&mut campo)),
            ('\n', false) => {
                fila.push(std::mem::take(&mut campo));
                filas.push(std::mem::take(&mut fila));
            }
            ('\r', false) => {}
            (x, _) => campo.push(x),
        }
    }
    if !campo.is_empty() || !fila.is_empty() {
        fila.push(campo);
        filas.push(fila);
    }
    filas
}

/// La base de casos en CSV, para abrirla y corregirla en Excel.
pub(crate) async fn exportar(State(e): State<Estado>, yo: Yo) -> Result<impl IntoResponse, Fallo> {
    let lista = casos::listar(&e.0.base, yo.persona.empresa).await?;
    let mut s = String::from("\u{feff}frase;tema;origen;usos\r\n");
    for c in &lista {
        s.push_str(&format!("{};{};{};{}\r\n", campo(&c.frase), c.tema, c.origen, c.usos));
    }
    Ok(([(header::CONTENT_TYPE, "text/csv; charset=utf-8"), (header::CONTENT_DISPOSITION, "attachment; filename=\"casos.csv\"")], s))
}

/// Carga un CSV con columnas frase y tema (y origen, opcional). Lo que ya estaba se corrige; nada se borra.
pub(crate) async fn importar(State(e): State<Estado>, yo: Yo, texto: String) -> Result<Json<Value>, Fallo> {
    if yo.persona.rol != Rol::Dueno {
        return Err(Fallo::NoExiste);
    }
    let f = filas(&texto);
    let Some((cabeza, resto)) = f.split_first() else { return Err(Fallo::Invalido("El archivo está vacío")) };
    let col = |n: &str| cabeza.iter().position(|c| c.trim().eq_ignore_ascii_case(n));
    let (Some(fr), Some(te)) = (col("frase"), col("tema")) else { return Err(Fallo::Invalido("Faltan las columnas frase y tema")) };
    let or = col("origen");
    if resto.len() > casos::MAXIMO as usize {
        return Err(Fallo::Invalido("Demasiadas filas"));
    }
    let nuevos = resto
        .iter()
        .filter(|r| r.get(fr).is_some_and(|x| !x.trim().is_empty()))
        .map(|r| Nuevo { frase: r[fr].clone(), tema: r.get(te).cloned().unwrap_or_default(), origen: or.and_then(|o| r.get(o).cloned()).filter(|o| !o.is_empty()) });
    let v = validar(nuevos)?;
    let guardados = casos::guardar(&e.0.base, yo.persona.empresa, &v).await?;
    Ok(Json(json!({ "guardados": guardados })))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn caso(frase: &str, tema: &str) -> Caso {
        Caso { id: 0, frase: frase.into(), tema: tema.into(), origen: "prueba".into(), usos: 0 }
    }

    #[test]
    fn reconoce_lo_mal_escrito_y_no_adivina_lo_demas() {
        let casos = [
            caso("de contado o a credito", "credito"),
            caso("dan a credito", "credito"),
            caso("con traspaso incluido", "papeles"),
            caso("como esta de motor caja y corona", "estado"),
            caso("recibe motos por parte de pago", "cambio"),
            caso("hasta que hora atienden hoy", "horario"),
        ];
        let tema = |t: &str| reconocer(t, &casos).map(|c| c.tema.as_str());
        assert_eq!(tema("De contado o a crédito?"), Some("credito"));
        assert_eq!(tema("contado o credito??"), Some("credito"));
        assert_eq!(tema("con traspazo incluido?"), Some("papeles"), "con falta");
        assert_eq!(tema("Como esta d motor caja i corona"), Some("estado"));
        assert_eq!(tema("aceptan motos x parte de pago"), Some("cambio"));
        assert_eq!(tema("asta q hora atienden oy"), Some("horario"));
        // Lo que no se parece a nada, o es muy corto, no se reconoce.
        assert_eq!(tema("mi primo vive en ambato y quiere saber"), None);
        assert_eq!(tema("ok"), None);
        assert_eq!(tema("si"), None);
    }

    /// Mide la base de casos real (privada, fuera de Git) dejando cada frase fuera y viendo si la reconoce por las demás.
    /// `ORBITA_CASOS=<ruta de casos.csv> cargo test -p orbita-servidor --lib casos::pruebas::medir -- --ignored --nocapture`
    #[test]
    #[ignore = "necesita la base de casos privada"]
    fn medir() {
        let Ok(ruta) = std::env::var("ORBITA_CASOS") else { return };
        let todos: Vec<Caso> = filas(&std::fs::read_to_string(ruta).unwrap())
            .into_iter()
            .skip(1)
            .filter(|f| f.len() >= 2)
            .enumerate()
            .map(|(i, f)| Caso { id: i as i64, frase: f[0].clone(), tema: f[1].clone(), origen: "chat".into(), usos: 0 })
            .collect();
        for (umbral, margen) in [(0.5, 0.1), (0.55, 0.1), (0.6, 0.1), (0.6, 0.15), (0.65, 0.12), (0.7, 0.15), (UMBRAL, MARGEN)] {
            let (mut bien, mut mal, mut nada) = (0, 0, 0);
            for c in &todos {
                let otros: Vec<Caso> = todos.iter().filter(|x| x.id != c.id).cloned().collect();
                match elegir(&c.frase, &otros, umbral, margen) {
                    Some(x) if x.tema == c.tema => bien += 1,
                    Some(x) => {
                        mal += 1;
                        if (umbral, margen) == (UMBRAL, MARGEN) {
                            println!("MAL «{}» ({}) -> «{}» ({})", c.frase, c.tema, x.frase, x.tema);
                        }
                    }
                    None => nada += 1,
                }
            }
            println!("umbral {umbral} margen {margen}: bien {bien} · mal {mal} · sin reconocer {nada} · de {}", todos.len());
        }
    }

    #[test]
    fn como_suena() {
        assert_eq!(palabras("asta q hora atienden oy"), palabras("hasta que hora atienden hoy"));
        assert_eq!(palabras("traspazo"), palabras("traspaso"));
        assert_eq!(palabras("presio"), palabras("precio"));
        assert_eq!(palabras("vale"), palabras("bale"));
        assert_eq!(palabras("chevere"), ["cheb ere".replace(' ', "")]);
        assert_eq!(palabras("llego"), palabras("yego"));
    }

    #[test]
    fn el_csv_ida_y_vuelta() {
        let f = filas("\u{feff}frase;tema\r\n\"hola; \"\"amigo\"\"\";saludo\r\nsolo contado?;credito\r\n");
        assert_eq!(f, [vec!["frase", "tema"], vec!["hola; \"amigo\"", "saludo"], vec!["solo contado?", "credito"]]);
        assert_eq!(campo("hola; \"amigo\""), "\"hola; \"\"amigo\"\"\"");
        assert_eq!(filas("frase,tema\nuna,precio"), [vec!["frase", "tema"], vec!["una", "precio"]]);
        assert!(tema_valido("persona") && tema_valido("precio") && !tema_valido("inventado"));
    }

    #[test]
    fn entre_dos_temas_parecidos_no_elige() {
        let casos = [caso("cuanto es lo ultimo del carro", "negociable"), caso("cuanto es el precio del carro", "precio")];
        assert_eq!(reconocer("cuanto es lo del carro", &casos), None, "a medio camino entre los dos");
        assert_eq!(reconocer("cuanto es lo ultimo del carro?", &casos).map(|c| c.tema.as_str()), Some("negociable"));
    }
}
