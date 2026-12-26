//! El hilo de la conversación: qué escribió el cliente que falta contestar y de qué vehículo se está hablando.
//!
//! Prueba real del dueño (21-dic): preguntó por un Crown a las 22:09; a las 23:11 Órbita le ofreció otros tres, y a las
//! 23:12 «¿y si tienes fotos?» recibió once fotos del Crown. Un vendedor habría preguntado «¿de cuál?».

use std::sync::LazyLock;

use orbita_datos::catalogo::Vehiculo;
use orbita_datos::flujos::{Ajustes, Linea};
use orbita_intenciones::cuando::al_dia_de_hoy;
use orbita_intenciones::{Regex, normalizar, patron, presupuesto};

use crate::{catalogo, natural};

/// Entre dos mensajes seguidos del cliente, más de esto ya es otro momento de la conversación.
const PAUSA: i64 = 30 * 60;
/// Lo que el cliente nombró hace más de esto ya no se da por sabido.
const VIGENTE: i64 = 6 * 3600;

/// Lo que el cliente escribió y falta contestar, del más nuevo al más viejo. Si se calló un rato largo y volvió, lo de
/// antes ya no es parte del pedido: queda en la historia como contexto.
pub fn de_ahora(historia: &[Linea]) -> Vec<&Linea> {
    let mut v: Vec<&Linea> = vec![];
    for l in historia.iter().take_while(|l| !l.propio) {
        if let Some(antes) = v.last()
            && antes.fecha > 0
            && l.fecha > 0
            && antes.fecha - l.fecha > PAUSA
        {
            break;
        }
        v.push(l);
    }
    v
}

/// Dejó la frase a medias: «Ya voy a», «quiero el».
pub fn queda_colgando(t: &str) -> bool {
    const SIGUEN: [&str; 37] = [
        "a", "al", "de", "del", "el", "la", "los", "las", "un", "una", "unos", "unas", "que", "para", "por", "con", "en", "y", "o", "su", "sus", "mi", "mis", "tu", "tus", "me", "te", "se", "muy", "sin", "entre", "hasta", "desde",
        "sobre", "pero", "porque", "como",
    ];
    let t = normalizar(t);
    !t.contains('?') && t.split_whitespace().count() > 1 && t.split_whitespace().next_back().is_some_and(|p| SIGUEN.contains(&p.trim_matches(|c: char| !c.is_alphanumeric())))
}

/// Una frase que llegó partida: «Ya voy a» + «ver» es «ya voy a ver», no «ya voy» (un cliente real, 24-dic). Se lee de corrido si la primera parte queda
/// colgando y la otra llega enseguida. Devuelve cómo quedó cada una y su último trozo, que es el que se cita. `historia` va del más nuevo al más viejo.
pub fn de_corrido(historia: &mut Vec<Linea>) -> Vec<(String, String)> {
    const ENSEGUIDA: i64 = 60;
    let escrito = |l: &Linea| !l.propio && l.tipo == "texto";
    let mut v = vec![];
    for i in (1..historia.len()).rev() {
        let (nueva, vieja) = (&historia[i - 1], &historia[i]);
        let seguidas = nueva.fecha == 0 || vieja.fecha == 0 || nueva.fecha - vieja.fecha <= ENSEGUIDA;
        let (Some(a), Some(b)) = (vieja.texto.as_deref(), nueva.texto.as_deref()) else { continue };
        if !(seguidas && escrito(nueva) && escrito(vieja) && queda_colgando(a)) {
            continue;
        }
        let junto = format!("{} {}", a.trim_end(), b.trim_start());
        v.push((junto.clone(), b.to_owned()));
        historia[i - 1].texto = Some(junto);
        historia.remove(i);
    }
    v
}

/// Reenvía lo mismo que se le escribió: no dice nada nuevo. A quien vendía el suyo se le leyó como dicho por él un «las fotos de su Peugeot» nuestro y
/// se le ofreció el del patio (un cliente real, 23-dic). `historia` va del más nuevo al más viejo.
pub fn sin_lo_reenviado(historia: &mut Vec<Linea>) {
    let clave = |t: &str| normalizar(t).split_whitespace().collect::<Vec<_>>().join(" ");
    let mios: std::collections::HashSet<String> = historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).map(clave).filter(|t| t.len() >= 25).collect();
    historia.retain(|l| l.propio || !l.texto.as_deref().is_some_and(|t| mios.contains(&clave(t))));
}

/// «Mañana» dicho ayer es hoy. Se pone al día lo de días anteriores antes de leerlo: a quien escribió anoche «mañana voy» y se le contesta
/// en la mañana se le estaría esperando un día tarde. Devuelve lo que cambió: cómo quedó y cómo estaba.
pub fn al_dia(historia: &mut [Linea], ajustes: &Ajustes, ahora: i64) -> Vec<(String, String)> {
    let (hoy, _) = ajustes.local(ahora);
    let mut v = vec![];
    for l in historia.iter_mut().filter(|l| l.fecha > 0) {
        let dicho = ajustes.local(l.fecha).0;
        if dicho >= hoy {
            continue;
        }
        if let Some(t) = l.texto.as_deref() {
            let nuevo = al_dia_de_hoy(t, dicho, hoy);
            if nuevo != t {
                v.push((nuevo.clone(), t.to_owned()));
                l.texto = Some(nuevo);
            }
        }
    }
    v
}

/// El vehículo del que se está hablando, solo si no hay duda: el último que nombró el cliente, si después no se le
/// ofrecieron otros y no pasó demasiado tiempo. Si el cliente no nombró ninguno pero lo último que se le dijo habla de
/// uno solo («ese es el ASX, vale 13.900» → «¿me envía fotos?»), es ese. `historia` va del más nuevo al más viejo.
pub fn el_de_ahora<'a>(historia: &[Linea], vehiculos: &'a [Vehiculo]) -> Option<&'a Vehiculo> {
    let ahora = historia.first().map_or(0, |l| l.fecha);
    // Los que se le mostraron después de que nombró el suyo: si fueron varios, ya no se sabe de cuál habla.
    let mut mostrados: Vec<i64> = vec![];
    // Lo último que se le dijo es a lo que contesta, aunque haya tardado días: «¿sigues buscando el Rio?» … «sí, precio».
    let sin_contestar = historia.iter().take_while(|l| !l.propio).count();
    let ultimo_bloque = sin_contestar..sin_contestar + historia.iter().skip(sin_contestar).take_while(|l| l.propio).count();
    for (n, l) in historia.iter().enumerate() {
        let Some(t) = l.texto.as_deref() else { continue };
        if ahora > 0 && l.fecha > 0 && ahora - l.fecha > VIGENTE && !ultimo_bloque.contains(&n) {
            break;
        }
        let claro = (!l.propio).then(|| crate::razonar::sin_lo_negado(t, vehiculos)).flatten();
        let nombrados = catalogo::que_le_interesa(&[claro.as_deref().unwrap_or(t)], None, vehiculos);
        if l.propio {
            for (v, _) in nombrados {
                if !mostrados.contains(&v.id) {
                    mostrados.push(v.id);
                }
            }
            continue;
        }
        match nombrados[..] {
            [] => {}
            [(v, _)] if mostrados.iter().all(|m| *m == v.id) => return Some(v),
            _ => return None,
        }
    }
    // Nadie lo nombró del lado del cliente: vale el único del que se le habló.
    match mostrados[..] {
        [id] => vehiculos.iter().find(|v| v.id == id),
        _ => None,
    }
}

/// Lo último que nombró el cliente encaja en dos o tres («el corsa», con dos Corsa) y después no se le habló de otros: son
/// esos, para preguntarle cuál en vez de «¿de cuál?».
pub fn dudosos<'a>(historia: &[Linea], vehiculos: &'a [Vehiculo]) -> Vec<&'a Vehiculo> {
    let ahora = historia.first().map_or(0, |l| l.fecha);
    let mut mostrados: Vec<i64> = vec![];
    for l in historia.iter().take_while(|l| ahora == 0 || l.fecha == 0 || ahora - l.fecha <= VIGENTE) {
        let Some(t) = l.texto.as_deref() else { continue };
        let v: Vec<&Vehiculo> = catalogo::que_le_interesa(&[t], None, vehiculos).into_iter().map(|x| x.0).filter(|v| v.estado == "disponible").collect();
        if l.propio {
            mostrados.extend(v.iter().map(|x| x.id));
        } else if !v.is_empty() {
            let suyos = mostrados.iter().all(|m| v.iter().any(|x| x.id == *m));
            return if suyos && (2..=3).contains(&v.len()) { v } else { vec![] };
        }
    }
    vec![]
}

/// A qué está contestando el cliente cuando dice «sí», «no» u «ok».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pregunta {
    /// «¿Te gustaría venir a verlo?»
    Venir,
    /// «¿Qué día te queda bien?»: un «sí» no la contesta.
    Dia,
    /// «¿Te paso las fotos?»
    Ofrece,
    /// «¿Sigues interesado?», «¿qué te parece?»
    Interes,
    Otra,
}

/// Las palabras que se aprendió que escriben de otra forma («corza» es «corsa»), en lo que dijo el cliente.
pub fn con_palabras(historia: &mut [Linea], palabras: &[(String, String)]) {
    if palabras.is_empty() {
        return;
    }
    for l in historia.iter_mut().filter(|l| !l.propio) {
        let Some(t) = l.texto.as_deref() else { continue };
        let mut cambio = false;
        let nuevo: String = t
            .split_inclusive(|c: char| !c.is_alphanumeric())
            .map(|p| {
                let solo = p.trim_end_matches(|c: char| !c.is_alphanumeric());
                match palabras.iter().find(|x| !solo.is_empty() && x.0 == normalizar(solo)) {
                    Some((_, es)) => {
                        cambio = true;
                        format!("{es}{}", &p[solo.len()..])
                    }
                    None => p.to_owned(),
                }
            })
            .collect();
        if cambio {
            l.texto = Some(nuevo);
        }
    }
}

/// El que tiene el cliente, dicho sin su nombre: «tengo un Aveo 2009» se lee «tengo un carro 2009». Así ningún camino lo toma por uno de los nuestros
/// ([`orbita_intenciones::el_suyo_sin_nombre`]). Devuelve cómo quedó cada una y cómo la escribió.
pub fn sin_el_suyo(historia: &mut [Linea]) -> Vec<(String, String)> {
    let mut v = vec![];
    for i in 0..historia.len() {
        if historia[i].propio || historia[i].tipo != "texto" {
            continue;
        }
        let Some(t) = historia[i].texto.clone() else { continue };
        let se_los_pedimos = historia[i + 1..].iter().skip_while(|l| !l.propio).take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).any(|x| normalizar(x).contains("fotos, el ano"));
        let Some(nuevo) = orbita_intenciones::el_suyo_sin_nombre(&t, se_los_pedimos) else { continue };
        // Queda la seña de que ya dijo cuál es: a quien escribió «mi Spark 2012» se le volvía a pedir la marca y el modelo (25-dic).
        let nuevo = format!("{nuevo}{}", orbita_intenciones::EL_SUYO);
        historia[i].texto = Some(nuevo.clone());
        v.push((nuevo, t));
    }
    v
}

/// «El corsa azul» … «¿y el corsa tiene aire?»: ya escogió cuál de los que se llaman igual, y lo que pregunta después es de ese. Se deja escrito con su color, o con
/// su precio si son del mismo, para que todo lo demás lo entienda: se le contestaba de los dos (simulacro del 24-dic). «El otro corsa» es el que no había
/// escogido. `historia` va del más nuevo al más viejo. Devuelve cómo quedó cada una y cómo estaba.
pub fn con_el_elegido(historia: &mut [Linea], vehiculos: &[Vehiculo]) -> Vec<(String, String)> {
    let mut v = vec![];
    for i in (0..historia.len()).rev() {
        if historia[i].propio {
            continue;
        }
        let Some(t) = historia[i].texto.clone() else { continue };
        // Primero lo que quiso decir; después, de cuál habla.
        let claro = (historia[i].tipo == "texto").then(|| crate::razonar::en_claro(&t, &historia[i + 1..], vehiculos)).flatten();
        let con = con_su_sena(claro.as_deref().unwrap_or(&t), &historia[i + 1..], vehiculos);
        let Some(nuevo) = con.or(claro) else { continue };
        historia[i].texto = Some(nuevo.clone());
        v.push((nuevo, t));
    }
    v
}

/// «El más barato», justo después de enseñarle dos Peugeot: el más barato de esos. Se le mandaban los tres más baratos del patio (tanda difícil, 25-dic).
fn el_mas_de_esos(t: &str, antes: &[Linea], vehiculos: &[Vehiculo]) -> Option<String> {
    static EL_MAS: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"^ ?((y|pero|mejor|ya|ok|bueno|entonces|quiero|me interesa|me gusta|deme|muestreme|cuanto|cual es|cual de (ellos|esos|los dos|las dos|los tres) es|cual sale|cual seria|cual) )*((el|la) (que es |que esta )?|(?:cual (de (ellos|esos|los dos|las dos|los tres) )?(es|sale|seria|esta) ))mas (barat|economic|car|nuev|viej|antigu)\w*( de (esos|esas|estos|estas|los|las|todos)( \w+)?)?( cual es| cuanto debe| cuanto es| es| seria| me interesa| por favor)?[ .!?]*$")
    });
    let n = normalizar(t);
    if !EL_MAS.is_match(&n) {
        return None;
    }
    let vistos: Vec<&Vehiculo> = mostrados(antes, vehiculos).into_iter().filter(|v| v.estado == "disponible").collect();
    if vistos.len() < 2 {
        return None;
    }
    let con_precio = || vistos.iter().copied().filter(|v| v.precio.is_some_and(|p| p > 0));
    let con_anio = || vistos.iter().copied().filter(|v| v.anio.is_some());
    let uno = if n.contains("mas barat") || n.contains("mas econ") {
        con_precio().min_by_key(|v| v.precio)
    } else if n.contains("mas car") {
        con_precio().max_by_key(|v| v.precio)
    } else if n.contains("mas nuev") {
        con_anio().max_by_key(|v| v.anio)
    } else {
        con_anio().min_by_key(|v| v.anio)
    }?;
    // Con su nombre en lugar de «el más barato»: así no se lee que busca uno económico.
    let debe = if n.contains("cuanto debe") { " cuánto debe" } else { "" };
    Some(format!("me interesa el {}{debe}", catalogo::para_leer(uno, vehiculos)))
}

/// «La camioneta esa que tiene a 15 mil, ¿es diésel?»: la señala por lo que vale. Solo si hay una por ahí.
fn el_que_vale(t: &str, n: &str, vehiculos: &[Vehiculo]) -> Option<String> {
    static A_TANTO: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(el|la|ese|esa|este|esta|del|al) (carr\w+|auto|camioneta|moto|furgoneta|jeep|vehiculo|que)\b.{0,30}\b(tiene\w*|esta\w*|vende\w*|publico|ofrece\w*|vale|cuesta) (a|en|por|como a|como en)? ?(unos |los )?\$? ?(\d{1,3}(?:[.,]\d{3})|\d{3,6}|\d{1,3} ?mil)\b")
    });
    let c = A_TANTO.captures(n)?;
    let dicho = &c[6];
    let cifra: i64 = dicho.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok()?;
    let vale = if dicho.contains("mil") { cifra * 1000 } else { cifra };
    let camioneta = n.contains(" camioneta ");
    let cerca: Vec<&Vehiculo> = vehiculos
        .iter()
        .filter(|v| v.estado == "disponible" && v.precio.is_some_and(|p| (p - vale).abs() * 100 <= vale * 7))
        .filter(|v| !camioneta || crate::recomendar::clase(v) == Some("camioneta"))
        .collect();
    // Si uno vale justo eso, es ese.
    let justo: Vec<&Vehiculo> = cerca.iter().copied().filter(|v| v.precio == Some(vale)).collect();
    let uno = match (&justo[..], &cerca[..]) {
        ([uno], _) | ([], [uno]) => *uno,
        _ => return None,
    };
    Some(format!("{t} ({})", catalogo::para_leer(uno, vehiculos)))
}

fn con_su_sena(t: &str, antes: &[Linea], vehiculos: &[Vehiculo]) -> Option<String> {
    let n = format!(" {} ", orbita_intenciones::limpiar(t));
    let cuantas = n.split_whitespace().count();
    let nombra = |t: &str| -> Vec<&Vehiculo> { catalogo::que_le_interesa(&[t], None, vehiculos).into_iter().map(|x| x.0).collect() };
    let van = nombra(t);
    // «Precio del 306 y del 206»: se nombran dos. Se contestaba solo del primero (tanda difícil, 25-dic).
    if cuantas <= 25 {
        let p: Vec<&str> = n.split_whitespace().collect();
        let numeros = (1..p.len()).filter(|i| matches!(p[i - 1], "el" | "un" | "del" | "al" | "ese" | "y" | "o") && p[*i].len() == 3 && p[*i].bytes().all(|b| b.is_ascii_digit()) && !p.get(i + 1).is_some_and(|x| matches!(*x, "mil" | "km" | "dolares" | "kilometros" | "cc")));
        let mut son: Vec<&Vehiculo> = vec![];
        for i in numeros {
            let de: Vec<&Vehiculo> = vehiculos.iter().filter(|v| v.estado == "disponible" && normalizar(&v.nombre).split_whitespace().any(|x| x == p[i])).collect();
            if let [uno] = de[..] && !son.iter().any(|x| x.id == uno.id) {
                son.push(uno);
            }
        }
        // «El 206 y el C3»: uno se dice con su número y el otro con su nombre.
        if let ([_], [otro]) = (&son[..], &van[..]) && otro.estado == "disponible" && !son.iter().any(|x| x.id == otro.id) && (n.contains(" y ") || n.contains(" o ") || n.contains(" con ")) {
            // El número, con su nombre ahí mismo: entre paréntesis al final se confundía con el otro.
            let uno = catalogo::para_leer(son[0], vehiculos);
            let num = normalizar(&son[0].nombre).split_whitespace().find(|x| x.len() == 3 && x.bytes().all(|b| b.is_ascii_digit()) && p.contains(x)).map(str::to_owned);
            if let Some(num) = num {
                return Some(t.split_whitespace().map(|x| if orbita_intenciones::limpiar(x) == num { x.replace(&num, &uno) } else { x.to_owned() }).collect::<Vec<_>>().join(" "));
            }
        }
        if son.len() > 1 && son.iter().any(|x| !van.iter().any(|y| y.id == x.id)) {
            return Some(format!("{t} ({})", son.iter().map(|v| catalogo::para_leer(v, vehiculos)).collect::<Vec<_>>().join(" y ")));
        }
    }
    // La marca, el color, el año o el precio, y lo que ya se habló, dicen cuál es.
    if van.len() > 1 && let Some(x) = crate::pistas::el_mas_de_ese_nombre(t, &van, vehiculos) {
        return Some(x);
    }
    if van.len() != 1 && let Some(x) = crate::pistas::cual_es(t, antes, vehiculos) {
        return Some(x);
    }
    // «El toyota del 86», con un solo Toyota, ya dice cuál. «El otro», también después de haber nombrado uno.
    if van.len() == 1 || cuantas > 40 {
        return None;
    }
    if van.is_empty() {
        // «Me interesa la moto», y hay una sola: esa. Se le mandaban los veintiocho carros (séptima tanda del simulacro, 24-dic). «Mi moto» es la suya.
        let motos: Vec<&Vehiculo> = vehiculos.iter().filter(|v| v.moto && v.estado == "disponible").collect();
        let la_suya = [" mi moto ", " una moto ", " por moto ", " mis motos ", " con moto "].iter().any(|x| n.contains(x)) || antes.iter().filter(|l| !l.propio).take(12).filter_map(|l| l.texto.as_deref()).any(|t| {
            let t = format!(" {} ", orbita_intenciones::limpiar(t));
            [" mi moto ", " una moto ", " tengo moto "].iter().any(|x| t.contains(x))
        });
        if let [una] = motos[..] && !la_suya && [" la moto ", " esa moto ", " la motito ", " la motocicleta "].iter().any(|x| n.contains(x)) {
            return Some(format!("{t} ({})", catalogo::para_leer(una, vehiculos)));
        }
        // «Fotos del Peugeot 306» … «y el 206»: la marca la dijo antes. Se le contestaba que no había, teniéndolo (octava tanda del simulacro, 25-dic).
        if cuantas <= 14
            && let Some(m) = crate::pedidos::modelo_que_nombra(antes, &[t])
            && orbita_intenciones::modelos::marca(&m) != Some(m.as_str())
            && let [(uno, "nombrado")] = catalogo::que_le_interesa(&[m.as_str()], None, vehiculos)[..]
            && uno.estado == "disponible"
            && { let suyo = normalizar(&uno.nombre); normalizar(&m).split_whitespace().all(|p| suyo.split_whitespace().any(|x| x == p)) }
        {
            return Some(format!("{t} ({})", catalogo::para_leer(uno, vehiculos)));
        }
        // «¿Tiene el 206?»: hay modelos que son un número, y nadie dice la marca.
        let p: Vec<&str> = n.split_whitespace().collect();
        let modelo = |i: usize| matches!(p[i], "el" | "un" | "del" | "al" | "ese") && p[i + 1].len() == 3 && p[i + 1].bytes().all(|b| b.is_ascii_digit()) && !p.get(i + 2).is_some_and(|x| matches!(*x, "mil" | "km" | "dolares" | "dolar" | "kilometros" | "cc"));
        if let Some(num) = (0..p.len().saturating_sub(1)).find(|i| modelo(*i)).map(|i| p[i + 1]) {
            let de: Vec<&Vehiculo> = vehiculos.iter().filter(|v| v.estado == "disponible" && normalizar(&v.nombre).split_whitespace().any(|x| x == num)).collect();
            if let [uno] = de[..] {
                return Some(format!("{t} ({})", catalogo::para_leer(uno, vehiculos)));
            }
        }
        // «De esos, el más nuevo es el 206» … «ese me gusta»: el que se le acaba de decir, aunque antes se le mostraran varios.
        if cuantas <= 14
            && [" ese ", " esa ", " este ", " esta "].iter().any(|x| n.contains(x))
            && el_de_ahora(antes, vehiculos).is_none()
            && let [uno] = mostrados(antes, vehiculos)[..]
            && uno.estado == "disponible"
            && ["gusta", "interesa", "quiero", "me quedo", "me llevo"].iter().any(|x| n.contains(x))
        {
            return Some(format!("{t} ({})", catalogo::para_leer(uno, vehiculos)));
        }
        // «Jeep», y nada más, con uno solo en el patio: ese.
        if matches!(n.trim(), "jeep" | "un jeep" | "y jeep" | "y un jeep") && vehiculos.iter().filter(|v| v.estado == "disponible" && normalizar(&v.nombre).starts_with("jeep ")).count() == 1 {
            return Some("el jeep".into());
        }
        if let Some(x) = el_mas_de_esos(t, antes, vehiculos).or_else(|| el_que_vale(t, &n, vehiculos)) {
            return Some(x);
        }
        // «El azul», «el de 3.690»: señala uno de los que se le acaban de mostrar.
        const SENALA: [&str; 9] = [" el ", " la ", " ese ", " esa ", " este ", " esta ", " del ", " al ", " mejor "];
        let vistos = mostrados(antes, vehiculos);
        if vistos.len() < 2 || cuantas > 14 || !(cuantas <= 2 || SENALA.iter().any(|x| n.contains(x))) {
            return None;
        }
        let v = catalogo::por_senas(&[t], vistos);
        let [uno] = v[..] else { return None };
        return Some(format!("{t} ({})", catalogo::para_leer(uno, vehiculos)));
    }
    // «El fiat qué año es», con dos Fiat, y solo uno entre los que se le acaban de pasar: ese.
    let recien: Vec<&Vehiculo> = mostrados(antes, vehiculos);
    let de_esos: Vec<&Vehiculo> = van.iter().copied().filter(|v| recien.iter().any(|x| x.id == v.id)).collect();
    if let [uno] = de_esos[..] && recien.len() > 1 && [" el ", " la ", " ese ", " esa ", " del "].iter().any(|x| n.contains(x)) && ![" los ", " las ", " otro ", " otra ", " otros "].iter().any(|x| n.contains(x)) {
        return Some(format!("{t} ({})", catalogo::para_leer(uno, vehiculos)));
    }
    let palabras: Vec<&str> = t.split_whitespace().collect();
    let son = |p: &str| { let x = nombra(p); !x.is_empty() && x.iter().all(|y| van.iter().any(|z| z.id == y.id)) };
    let i = palabras.iter().rposition(|p| son(p))?;
    // «Un corsa», «los corsa», «¿qué corsa tiene?»: no habla de uno que ya escogió.
    let suelta = |p: &str| orbita_intenciones::limpiar(p);
    let plural = suelta(palabras[i]).strip_suffix('s').is_some_and(|x| x.len() > 3 && son(x));
    if plural || i.checked_sub(1).is_some_and(|j| matches!(suelta(palabras[j]).as_str(), "un" | "una" | "algun" | "alguna" | "unos" | "otros" | "los" | "las" | "2" | "3" | "dos" | "tres" | "mas" | "que" | "cuales" | "cuantos" | "ambos")) {
        return None;
    }
    // Solo entre los que se llaman así: en «¿es bueno el megane o mejor el corsa?», «corsa» no puede ser el Megane del que se venía hablando.
    let van = nombra(palabras[i]);
    let el_que_nombro = || antes.iter().filter(|l| !l.propio).take(20).filter_map(|l| l.texto.as_deref()).find_map(|t| { let x: Vec<&Vehiculo> = nombra(t).into_iter().filter(|x| van.iter().any(|y| y.id == x.id)).collect(); if let [u] = x[..] { Some(u) } else { None } });
    let actual = el_de_ahora(antes, vehiculos).filter(|x| van.iter().any(|y| y.id == x.id)).or_else(el_que_nombro)?;
    let uno = if n.contains(" otro ") || n.contains(" otra ") {
        let otros: Vec<&Vehiculo> = van.iter().copied().filter(|x| x.id != actual.id).collect();
        if let [x] = otros[..] { x } else { return None }
    } else {
        actual
    };
    let sena = catalogo::sena(uno, &van)?;
    let solo = palabras[i].trim_end_matches(|c: char| !c.is_alphanumeric());
    let con = format!("{solo} {sena}{}", &palabras[i][solo.len()..]);
    let quedo = palabras[..i].iter().copied().chain([con.as_str()]).chain(palabras[i + 1..].iter().copied()).collect::<Vec<_>>().join(" ");
    // Solo si así se entiende cuál es, con lo demás que nombra.
    nombra(&quedo).iter().any(|x| x.id == uno.id).then_some(quedo)
}

/// «¿Hasta cuánto quieres invertir?» … «4000», «4 mil», «unos 4»: un número solo, contestando a eso, es su presupuesto. Se deja
/// escrito como tal para que todo lo demás lo entienda. `historia` va del más nuevo al más viejo.
pub fn con_presupuesto(historia: &mut [Linea]) {
    let (mut pregunto, mut sube) = (false, false);
    for l in historia.iter_mut().rev() {
        let Some(t) = l.texto.as_deref() else { continue };
        let n = normalizar(t);
        if l.propio {
            // Lo que se dice en una tanda va en varios mensajes: vale si alguno lo preguntó y después no se preguntó otra cosa.
            // «Súbale un poquito» … «1800?»: pone otro precio.
            sube |= ["subale un poc", "subele un poc", "subase un poc", "subete un poc"].iter().any(|x| n.contains(x));
            if n.contains('?') || n.contains("cuanto") {
                pregunto = n.contains("hasta cuanto") || n.contains("presupuest") || n.contains("pensado") || n.contains("cuanto quieres") || n.contains("cuanto piensas");
            }
            continue;
        }
        // Solo vale para lo primero que conteste.
        let sube = std::mem::take(&mut sube);
        if sube && n.split_whitespace().count() <= 4 && !["ano", "km", "puerta"].iter().any(|x| n.contains(x)) {
            let cifras: Vec<u32> = n.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter_map(|p| p.replace('.', "").parse().ok()).filter(|m| (300..=99_000).contains(m)).collect();
            if let [m] = cifras[..] {
                l.texto = Some(format!("le doy {m}"));
                continue;
            }
        }
        if !pregunto {
            continue;
        }
        // «Tres mil quinientos», dicho en un audio, es la misma cifra. `normalizar` la deja en «3 mil 500».
        static MILES: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(\d{1,2}) mil (\d00)\b"));
        let n = MILES.captures(&n).and_then(|c| Some(n.replacen(&c[0], &(c[1].parse::<u32>().ok()? * 1000 + c[2].parse::<u32>().ok()?).to_string(), 1))).unwrap_or(n);
        let n = crate::razonar::en_cifras(&n, &[], &[]).unwrap_or(n);
        let limpio: String = n.chars().map(|c| if matches!(c, '$' | '?' | '!' | ',') { ' ' } else { c }).collect();
        let palabras: Vec<&str> = limpio
            .split_whitespace()
            .map(|p| p.trim_end_matches('.'))
            .filter(|p| !matches!(*p, "" | "unos" | "como" | "de" | "hasta" | "dolares" | "dolar" | "usd" | "maximo" | "mas" | "o" | "menos" | "con" | "por" | "ahi" | "nomas" | "tengo" | "amigo"))
            .collect();
        let numero = |p: &str| p.replace('.', "").parse::<u32>().ok();
        let monto = match palabras[..] {
            [a] => numero(a).map(|n| if n < 100 { n * 1000 } else { n }),
            [a, "mil"] => numero(a).map(|n| n * 1000),
            // «La verdad unos 3200 mi estimado, qué dice»: entre otras palabras, una sola cifra que solo puede ser dinero.
            _ if !["km", "puerta", "ano", "modelo", "motor", "cc", "cuota", "entrada", "numero", "llam"].iter().any(|x| limpio.contains(x)) => {
                let cifras: Vec<u32> = palabras.iter().enumerate().filter_map(|(i, p)| numero(p).map(|n| if palabras.get(i + 1) == Some(&"mil") && n < 100 { n * 1000 } else { n })).collect();
                // Lo demás que diga («¿me financian el resto?») se queda; si ya se entiende cuánto tiene, no se toca.
                if let [m] = cifras[..]
                    && (500..=99_000).contains(&m)
                    // Sin más señas, 2010 es un año; 2000, la cifra redonda.
                    && (m == 2000 || !(1950..=2035).contains(&m))
                    && presupuesto(&n).is_none()
                {
                    l.texto = Some(format!("{t}. Tengo hasta {m} dolares"));
                }
                None
            }
            _ => None,
        };
        if let Some(m) = monto.filter(|m| (500..=99_000).contains(m)) {
            l.texto = Some(format!("tengo hasta {m} dolares"));
        }
    }
}

/// Lo último que se le dijo es que se le avisará («se lo confirmo bien y le aviso»). Un «ok» a eso solo dice que lo leyó: tomarlo por la respuesta a
/// una pregunta de antes le propuso a un cliente un día para venir mientras esperaba el dato (23-dic).
pub fn queda_en_avisar(historia: &[Linea]) -> bool {
    const AVISA: [&str; 14] = [
        " le aviso ", " te aviso ", " le confirmo ", " te confirmo ", " se lo confirmo ", " te lo confirmo ", " le escribo ", " te escribo ", " me comunico ", " le llamo ", " te llamo ", " lo llamo ", " la llamo ", " ya le digo ",
    ];
    let ultimo = historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).find_map(|l| l.texto.as_deref());
    ultimo.is_some_and(|t| !t.contains('?') && AVISA.iter().any(|x| format!(" {} ", orbita_intenciones::limpiar(t)).contains(x)))
}

/// La última pregunta de lo que se le acaba de decir, si le preguntamos algo. Quien escribe a mano no siempre pone los
/// signos: «que dia puede venir» también es una pregunta.
pub fn pregunta_pendiente(historia: &[Linea]) -> Option<Pregunta> {
    const ABRE: [&str; 12] = [
        "que dia", "a que hora", "cuando", "cual", "le gustaria", "te gustaria", "desea", "quiere", "quieres", "le interesa", "te interesa", "puede venir",
    ];
    if queda_en_avisar(historia) {
        return None;
    }
    let frase = historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).find_map(|t| {
        natural::oraciones(t).into_iter().rev().map(|o| normalizar(&o).trim_start_matches('¿').trim().to_owned()).find(|o| {
            o.ends_with('?') || ABRE.iter().any(|a| o.starts_with(a))
        })
    })?;
    let tiene = |v: &[&str]| v.iter().any(|x| frase.contains(x));
    Some(if tiene(&["que dia", "a que hora", "que hora", "cuando pued", "cuando podr", "cuando vien", "queda mejor", "queda bien", "otro dia", "te queda ", "le queda "]) {
        Pregunta::Dia
    } else if tiene(&["venir", "visita", "verlo", "verla", "vienes", "viene a ver", "lo viene", "darse una vuelta", "darte una vuelta", "acercar", "pasar a ver"]) {
        Pregunta::Venir
    } else if tiene(&["te paso", "le paso", "te mando", "le mando", "te envio", "le envio", "ver fotos", "ver las fotos"]) {
        Pregunta::Ofrece
    // «¿Cuál te interesa?» pide que elija: un «sí» no dice cuál.
    } else if frase.starts_with("cual") {
        Pregunta::Otra
    } else if tiene(&["interes", "buscando", "sigues", "sigue", "animad", "te gust", "le gust", "te parece", "le parece", "lo ves"]) {
        Pregunta::Interes
    } else {
        Pregunta::Otra
    })
}

/// Cuántos vehículos distintos se le han nombrado o mostrado en la conversación.
pub fn presentados(historia: &[Linea], vehiculos: &[Vehiculo]) -> usize {
    let v: std::collections::HashSet<i64> =
        historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).flat_map(|t| catalogo::que_le_interesa(&[t], None, vehiculos)).map(|x| x.0.id).collect();
    v.len()
}

/// Una lista en un solo mensaje («Renault Megane 2002 · $3.450», y debajo el Twingo) se lee renglón por renglón: leída junta solo se reconocía uno, y a «el más nuevo
/// de los dos» se le ofrecían otros (tanda Q, 25-dic).
pub fn renglones(t: &str) -> Vec<&str> {
    let v: Vec<&str> = t.lines().filter(|r| r.contains('·') && r.contains('$')).collect();
    if v.len() > 1 { v } else { vec![t] }
}

/// Los vehículos que se le mostraron en lo último que se le dijo, en orden.
pub fn mostrados<'a>(historia: &[Linea], vehiculos: &'a [Vehiculo]) -> Vec<&'a Vehiculo> {
    // La historia va del más nuevo al más viejo: se recorre al revés para devolverlos en el orden en que se mostraron.
    let bloque: Vec<&Linea> = historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).collect();
    let mut v: Vec<&Vehiculo> = vec![];
    for t in bloque.into_iter().rev().filter_map(|l| l.texto.as_deref()).flat_map(renglones) {
        for (x, _) in catalogo::que_le_interesa(&[t], None, vehiculos) {
            // La ficha de uno que ya no está en el catálogo no es la de los demás de su marca (25-dic).
            if t.contains('·') && catalogo::solo_por_la_marca(&[t], x, vehiculos) {
                continue;
            }
            if !v.iter().any(|y| y.id == x.id) {
                v.push(x);
            }
        }
    }
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn v(id: i64, nombre: &str, precio: i64) -> Vehiculo {
        Vehiculo { id, nombre: nombre.into(), anio: Some(2010), precio: Some(precio), estado: "disponible".into(), ..Default::default() }
    }
    fn l(propio: bool, t: &str, fecha: i64) -> Linea {
        Linea { texto: Some(t.into()), propio, tipo: "texto".into(), fecha }
    }

    #[test]
    fn despues_de_ofrecerle_otros_ya_no_se_sabe_de_cual_habla() {
        let patio = [v(1, "Toyota Crown", 1000), v(2, "Fiat Mille", 2100), v(3, "Volkswagen Amarok", 2400)];
        // Del más nuevo al más viejo, como la prueba real.
        let h = [
            l(false, "Y si tienes fotos", 4000),
            l(false, "Quiero algo de 5000", 3990),
            l(true, "Fiat Mille 2010 · $2.100", 3900),
            l(true, "Toyota Crown 2010 · $1.000", 3900),
            l(false, "¿sigue disponible el Toyota Crown?", 100),
        ];
        assert_eq!(el_de_ahora(&h, &patio), None);
        // Si lo único que se le mostró fue ese mismo, sí.
        let h = [l(false, "tiene fotos?", 500), l(true, "Toyota Crown 2010 · $1.000", 400), l(false, "precio del crown?", 300)];
        assert_eq!(el_de_ahora(&h, &patio).map(|x| x.id), Some(1));
        // Lo nombró ayer: ya no se da por sabido.
        let h = [l(false, "tiene fotos?", 100_000), l(false, "precio del crown?", 300)];
        assert_eq!(el_de_ahora(&h, &patio), None);
    }

    #[test]
    fn contesta_a_lo_ultimo_que_se_le_dijo_aunque_tarde_dias() {
        let patio = [v(1, "Toyota Crown", 1000), v(2, "Fiat Mille", 2100)];
        let h = [l(false, "sí, qué precio tiene?", 300_000), l(true, "¿Sigues buscando el Fiat Mille?", 1000), l(false, "precio del crown", 500)];
        assert_eq!(el_de_ahora(&h, &patio).map(|x| x.id), Some(2));
    }

    #[test]
    fn sabe_a_que_le_dicen_que_si() {
        for (t, p) in [
            ("¿Te gustaría venir a verlo o te cuento algo más?", Some(Pregunta::Venir)),
            ("¡Perfecto! ¿Qué día y a qué hora te queda bien? Te lo confirmo enseguida.", Some(Pregunta::Dia)),
            ("¡Listo! ¿A qué hora te queda bien mañana?", Some(Pregunta::Dia)),
            ("Que dia puede venir", Some(Pregunta::Dia)),
            ("Te escribo por el Rio. ¿Te paso las fotos y la ficha?", Some(Pregunta::Ofrece)),
            ("¿Lo sigues buscando?", Some(Pregunta::Interes)),
            ("¿Lo prefieres manual o automático?", Some(Pregunta::Otra)),
            ("Te paso las fotos", None),
        ] {
            assert_eq!(pregunta_pendiente(&[l(false, "si", 20), l(true, t, 10)]), p, "{t}");
        }
        // La ficha y las fotos van después de la pregunta o antes: vale la del mismo turno.
        assert_eq!(pregunta_pendiente(&[l(false, "si", 20), l(true, "Marca Cometa 2016", 11), l(true, "¿Lo sigues buscando?", 10)]), Some(Pregunta::Interes));
    }

    #[test]
    fn lee_lo_que_aprendio_que_escriben_de_otra_forma() {
        let mut h = [l(false, "Tiene el corza, precio?", 2), l(true, "corza", 1)];
        con_palabras(&mut h, &[("corza".into(), "Corsa".into())]);
        assert_eq!((h[0].texto.as_deref(), h[1].texto.as_deref()), (Some("Tiene el Corsa, precio?"), Some("corza")), "lo nuestro no se toca");
    }

    #[test]
    fn un_numero_solo_contesta_cuanto_quiere_invertir() {
        for (t, r) in [("4000", "tengo hasta 4000 dolares"), ("4 mil", "tengo hasta 4000 dolares"), ("unos 4", "tengo hasta 4000 dolares"), ("$2.000", "tengo hasta 2000 dolares"), ("2000 dólares", "tengo hasta 2000 dolares"), ("el corsa", "el corsa"), ("4 puertas", "4 puertas"), ("La verdad unos 3200 mi estimado qué dice", "La verdad unos 3200 mi estimado qué dice. Tengo hasta 3200 dolares"), ("tengo 2.000 y no sé si el resto me financian", "tengo 2.000 y no sé si el resto me financian"), ("del 2010", "del 2010")] {
            let mut h = vec![l(false, t, 20), l(true, "Así te digo qué tengo parecido", 11), l(true, "Hasta cuánto quieres invertir?", 10)];
            con_presupuesto(&mut h);
            assert_eq!(h[0].texto.as_deref(), Some(r), "{t}");
        }
        // Sin esa pregunta, «2010» puede ser el año.
        let mut h = vec![l(false, "2010", 20), l(true, "De qué año lo buscas?", 10)];
        con_presupuesto(&mut h);
        assert_eq!(h[0].texto.as_deref(), Some("2010"));
    }

    #[test]
    fn lo_de_hace_rato_no_es_parte_del_pedido() {
        let h = [l(false, "hola", 10_000), l(false, "busco camioneta", 9_990), l(false, "precio?", 100), l(true, "hola", 50)];
        assert_eq!(de_ahora(&h).len(), 2);
        // Sin horas (pruebas viejas), todo lo que falta contestar.
        let h = [l(false, "hola", 0), l(false, "precio?", 0), l(true, "hola", 0)];
        assert_eq!(de_ahora(&h).len(), 2);
    }
}
