//! De cuál carro habla quien no dice el nombre. Se juntan las pistas (marca, color, año, precio) de lo que escribe y de lo que ya había dicho, se descartan los que no encajan
//! y, si queda uno solo, ese es. También «el primero», «el otro» y «de los dos, el más barato», que solo se entienden leyendo lo anterior. Se deja escrito con su nombre antes
//! de que nadie decida qué contestar, así vale para todos los caminos (dueño, 25-dic).

use std::sync::LazyLock;

use orbita_datos::catalogo::Vehiculo;
use orbita_datos::flujos::Linea;
use orbita_intenciones::{Regex, limpiar, normalizar, patron};

use crate::catalogo;

#[derive(Debug, Default, Clone, PartialEq)]
struct Pistas {
    marca: Option<String>,
    color: Option<String>,
    anio: Option<i32>,
    precio: Option<i64>,
}

impl Pistas {
    fn cuantas(&self) -> usize {
        [self.marca.is_some(), self.color.is_some(), self.anio.is_some(), self.precio.is_some()].iter().filter(|x| **x).count()
    }
    fn encaja(&self, v: &Vehiculo) -> bool {
        v.estado == "disponible"
            && self.marca.as_ref().is_none_or(|m| *m == marca_de(v))
            && self.color.as_ref().is_none_or(|c| v.color.as_deref().is_some_and(|suyo| catalogo::de_color(c, suyo)))
            && self.anio.is_none_or(|a| v.anio == Some(a))
            && self.precio.is_none_or(|p| v.precio == Some(p))
    }
    /// Lo que falta se completa con lo que había dicho antes. Lo de ahora manda.
    fn con(self, antes: Self) -> Self {
        Self { marca: self.marca.or(antes.marca), color: self.color.or(antes.color), anio: self.anio.or(antes.anio), precio: self.precio.or(antes.precio) }
    }
}

fn marca_de(v: &Vehiculo) -> String {
    let m = normalizar(&v.nombre).split_whitespace().next().unwrap_or_default().to_owned();
    if m == "vw" { "volkswagen".into() } else { m }
}

/// Las pistas que da un mensaje. `None` si habla de su carro, de su plata o de un rango: «tengo 3.900», «del 2005 en adelante».
fn pistas(t: &str, vehiculos: &[Vehiculo]) -> Option<Pistas> {
    static OTRA_COSA: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(tengo|tenia|mi|mio|mia|vendo|cambio|doy|entrego|hasta|desde|menos de|mas de|adelante|para arriba|para abajo|entre|presupuesto|matricula\w*|debe|revision|multas?|otro color|no)\b|\bo mas\b")
    });
    static ANIO: LazyLock<Regex> = LazyLock::new(|| patron(r"(?:\b(?:del|de|ano|modelo|el|la|uno|es)\b|^) ?(?:ano |modelo )?(19[5-9]\d|20[0-3]\d)\b"));
    static PRECIO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:en|a|de|por|vale|cuesta) ?\$? ?(\d{1,3}(?:[.,]\d{3})|\d{4,5})\b"));
    let n = normalizar(t);
    if OTRA_COSA.is_match(&n) {
        return None;
    }
    let disponibles = || vehiculos.iter().filter(|v| v.estado == "disponible");
    let palabras: Vec<String> = n.split_whitespace().map(limpiar).map(|p| if p == "vw" { "volkswagen".into() } else { p }).collect();
    // «El verde o el azul»: son dos pedidos, no una sola seña.
    let color = disponibles().filter_map(|v| v.color.as_deref()).filter(|c| catalogo::de_color(&n, c)).map(normalizar).collect::<Vec<_>>();
    let distintos = color.iter().any(|c| !catalogo::de_color(&color[0], c) && !catalogo::de_color(c, &color[0]));
    let precio = PRECIO.captures(&n).and_then(|c| c[1].replace(['.', ','], "").parse::<i64>().ok()).filter(|p| disponibles().any(|v| v.precio == Some(*p)));
    Some(Pistas {
        marca: disponibles().map(marca_de).find(|m| palabras.contains(m)),
        color: color.first().filter(|_| !distintos).cloned(),
        anio: ANIO.captures(&n).and_then(|c| c[1].parse().ok()).filter(|a| precio != Some(i64::from(*a))),
        precio,
    })
}

/// Los carros de los que se ha hablado, del primero al último, cada uno una vez. Una lista que se le mandó no cuenta: ahí nadie escogió.
fn hablados<'a>(antes: &[Linea], vehiculos: &'a [Vehiculo]) -> Vec<&'a Vehiculo> {
    let mut v: Vec<&Vehiculo> = vec![];
    for t in antes.iter().take(40).rev().filter_map(|l| l.texto.as_deref()) {
        if crate::hilo::renglones(t).len() == 1
            && let [(uno, _)] = catalogo::que_le_interesa(&[t], None, vehiculos)[..]
            && uno.estado == "disponible"
            && !(t.contains('·') && catalogo::solo_por_la_marca(&[t], uno, vehiculos))
        {
            v.retain(|x| x.id != uno.id);
            v.push(uno);
        }
    }
    v
}

/// El más barato, el más nuevo… de esos, si uno solo lo es.
fn el_mas<'a>(n: &str, de: &[&'a Vehiculo]) -> Option<&'a Vehiculo> {
    let de: Vec<&Vehiculo> = de.iter().copied().filter(|v| v.estado != "vendido").collect();
    if de.len() < 2 {
        return None;
    }
    let mide = |v: &Vehiculo| -> Option<i64> {
        if n.contains("mas barat") || n.contains("mas econ") {
            v.precio.filter(|p| *p > 0)
        } else if n.contains("mas car") {
            v.precio.map(|p| -p)
        } else if n.contains("mas nuev") {
            v.anio.map(|a| -i64::from(a))
        } else {
            None
        }
    };
    let v: Vec<(i64, &Vehiculo)> = de.into_iter().filter_map(|v| mide(v).map(|m| (m, v))).collect();
    let menor = v.iter().map(|x| x.0).min()?;
    let mut son = v.into_iter().filter(|x| x.0 == menor);
    son.next().filter(|_| son.next().is_none()).map(|x| x.1)
}

/// «¿De qué color es el corsa más barato?», con dos Corsa: el más barato de esos.
pub(crate) fn el_mas_de_ese_nombre(t: &str, van: &[&Vehiculo], vehiculos: &[Vehiculo]) -> Option<String> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:el|la|del|al) \w+(?: \w+)?(?P<mas> mas (?:barat|economic|nuev|car)\w*)\b"));
    let n = normalizar(t);
    let c = R.captures(&n).filter(|_| n.split_whitespace().count() <= 14)?;
    let uno = el_mas(&n, van)?;
    let mas = c.name("mas")?;
    Some(format!("{}{} ({})", &n[..mas.start()], &n[mas.end()..], catalogo::para_leer(uno, vehiculos)))
}

/// «El primero que le pregunté», «y del otro», «de los dos cuál es más barato».
fn por_lo_hablado(t: &str, antes: &[Linea], vehiculos: &[Vehiculo]) -> Option<String> {
    static PRIMERO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?P<de>el|del|al|ese) (?P<n>primer[oa]?|1ro|segundo|2do|tercero|3ro)\b(?P<que>(?: que (?:le |te |me |yo )*(?:pregunt|dij|mand|pas|mostr|envi|habl|consult)\w*)?)"));
    static OTRO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?P<de>el|del|al|ese) otr[oa](?: carr\w+| auto)?\b"));
    static NO_ES: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(primer[oa]?|segundo|tercero|otr[oa]) (dia|lado|mes|patio|local|numero|precio|pago|dueno|color|de (enero|febrero|marzo|abril|mayo|junio|julio|agosto|septiembre|octubre|noviembre|diciembre))\b"));
    static DE_LOS_DOS: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(de|entre) (los|las|esos|esas|estos|estas) (dos|2)\b|\b(de|entre) (esos|esas|estos|estas|ellos|ellas)\b.{0,30}\bmas (barat|economic|nuev|car)|\bmas (barat|economic|nuev|car)\w+ (de|entre) (esos|esas|estos|estas|ellos|ellas|los que)\b|\bcual (de (los|esos|ellos) )?.{0,12}\bmas (barat|economic|nuev|car)\w+.{0,8}\b(dos|2)\b"));
    let n = normalizar(t);
    if n.split_whitespace().count() > 14 || NO_ES.is_match(&n) {
        return None;
    }
    let van = hablados(antes, vehiculos);
    let nombre = |v: &Vehiculo| catalogo::para_leer(v, vehiculos);
    // Si se le acaba de mandar una lista, habla de esa; si no, de los dos últimos que se conversaron.
    let lista = crate::hilo::mostrados(antes, vehiculos);
    if DE_LOS_DOS.is_match(&n) {
        let de = if lista.len() > 1 { &lista[..] } else { &van[van.len().saturating_sub(2)..] };
        return el_mas(&n, de).map(|uno| format!("me interesa el {}", nombre(uno)));
    }
    if let Some(c) = PRIMERO.captures(&n) {
        let de = if lista.len() > 1 && c["que"].is_empty() { &lista } else { &van };
        let cual = match &c["n"] { x if x.starts_with('p') || x == "1ro" => 0, "segundo" | "2do" => 1, _ => 2 };
        let uno = de.get(cual).filter(|v| de.len() > 1 && v.estado == "disponible")?;
        return Some(PRIMERO.replace(&n, format!("{} {}", if &c["de"] == "ese" { "el" } else { &c["de"] }, nombre(uno)).as_str()).into_owned());
    }
    // Con dos, el otro es el que no se estaba viendo. Con más, no se sabe.
    if let Some(c) = OTRO.captures(&n) && lista.len() < 2 && let [uno, _] = van[..] {
        return Some(OTRO.replace(&n, format!("{} {}", if &c["de"] == "ese" { "el" } else { &c["de"] }, nombre(uno)).as_str()).into_owned());
    }
    None
}

/// El mensaje con el nombre del carro que señala, si con lo que se sabe queda uno solo. `antes` va del más nuevo al más viejo.
pub(crate) fn cual_es(t: &str, antes: &[Linea], vehiculos: &[Vehiculo]) -> Option<String> {
    static SENALA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(el|la|un|una|uno|ese|esa|al|del) (que es |que era )?(de |del )?(ano |modelo )?(19|20)\d\d\b|\bes un[oa]? \w+"));
    // «Vi uno en 6.200»: el precio de un anuncio, si solo uno vale eso, dice cuál. «Busco uno de 6.200» dice cuánto quiere gastar.
    static VIO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(vi|vimos|publi\w+|anuncio|anunciado|sale|(el|la|ese|esa) (que|de|carrit\w+|carro|auto))\b"));
    if let Some(x) = por_lo_hablado(t, antes, vehiculos) {
        return Some(x);
    }
    let largo = t.split_whitespace().count();
    let ahora = pistas(t, vehiculos).filter(|p| p.cuantas() > 0 && largo <= 25)?;
    let el_unico = |p: &Pistas| {
        let mut v = vehiculos.iter().filter(|v| p.encaja(v));
        v.next().filter(|_| (p.cuantas() > 1 || p.precio.is_some() && VIO.is_match(&normalizar(t))) && v.next().is_none())
    };
    let uno = el_unico(&ahora).or_else(|| {
        // Sola no alcanza: se completa con lo que venía diciendo. «¿Es del 2001?» pregunta por el año, no escoge.
        if largo > 12 || !SENALA.is_match(&normalizar(t)) {
            return None;
        }
        let dicho = antes.iter().filter(|l| !l.propio).take(3).filter_map(|l| pistas(l.texto.as_deref()?, vehiculos)).fold(ahora.clone(), Pistas::con);
        if dicho == ahora { None } else { el_unico(&dicho) }
    })?;
    // El precio que lo señala no es lo que quiere gastar.
    let sin_precio = ahora.precio.map_or_else(|| t.to_owned(), |p| t.split_whitespace().filter(|x| x.chars().filter(char::is_ascii_digit).collect::<String>() != p.to_string()).collect::<Vec<_>>().join(" "));
    Some(format!("{sin_precio} ({})", catalogo::para_leer(uno, vehiculos)))
}
