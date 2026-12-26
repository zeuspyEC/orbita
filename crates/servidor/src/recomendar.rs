//! Qué ofrecer a quien no nombra un vehículo, pero dice cómo lo quiere. Solo se afirma lo que el catálogo dice.

use std::sync::LazyLock;

use orbita_datos::catalogo::Vehiculo;
use orbita_datos::flujos::Linea;
use orbita_intenciones::{Intencion, Presupuesto, Regex, detectar, modelos, normalizar, patron, presupuesto};

use crate::catalogo::miles;
use crate::trato::usted;

/// Cómo se nombra, cómo lo dice un cliente y cómo lo dice el catálogo.
type Rasgo = (&'static str, &'static [&'static str]);
const CAJAS: [Rasgo; 2] = [("automático", &["automatico", "automatica", "automaticos", "automaticas"]), ("manual", &["manual", "manuales"])];
const MOTORES: [Rasgo; 4] = [
    ("a diésel", &["diesel"]),
    ("a gasolina", &["gasolina"]),
    ("híbrido", &["hibrido", "hibrida", "hibridos"]),
    ("eléctrico", &["electrico", "electrica", "electricos"]),
];
const TIPOS: [Rasgo; 7] = [
    ("camioneta", &["camioneta", "camionetas", "camionetita", "pickup", "cabina", "balde", "batea", "cajon"]),
    ("jeep", &["jeep", "jeeps", "suv", "suvs", "todoterreno"]),
    ("sedán", &["sedan", "sedanes"]),
    ("hatchback", &["hatchback", "hatchbacks"]),
    ("moto", &["moto", "motos", "motocicleta"]),
    ("furgoneta", &["furgoneta", "furgonetas", "furgoncito", "furgoncita", "furgonetita", "furgon", "van", "buseta", "busetita"]),
    // Lo que no es moto, camioneta ni furgoneta.
    ("liviano", &["liviano", "livianos"]),
];

/// El color como lo dice el catálogo, cómo lo dice un cliente y cuáles se le parecen.
type Color = (&'static str, &'static [&'static str], &'static [&'static str]);
const COLORES: [Color; 14] = [
    ("rojo", &["rojo", "roja", "rojos", "rojas", "rojito", "rojita", "rojitos"], &["vino", "tomate", "naranja"]),
    ("vino", &["vino", "guinda", "concho"], &["rojo"]),
    ("azul", &["azul", "azules", "azulito", "azulita"], &["celeste"]),
    ("celeste", &["celeste", "celestes", "celestito"], &["azul"]),
    ("verde", &["verde", "verdes", "verdecito"], &["esmeralda"]),
    ("esmeralda", &["esmeralda"], &["verde"]),
    ("blanco", &["blanco", "blanca", "blancos", "blancas", "blanquito", "blanquita"], &["beige", "crema", "gris"]),
    ("gris", &["gris", "grises", "plomo", "ploma", "plomos", "plomito", "plata", "plateado", "plateada", "plateados"], &["negro", "blanco"]),
    ("negro", &["negro", "negra", "negros", "negras", "negrito", "negrita"], &["gris"]),
    ("amarillo", &["amarillo", "amarilla", "amarillos"], &["dorado", "tomate", "naranja"]),
    ("dorado", &["dorado", "dorada", "dorados"], &["beige", "amarillo"]),
    ("beige", &["beige", "crema", "hueso"], &["blanco", "dorado"]),
    ("cafe", &["cafe", "cafes", "marron"], &["vino", "beige"]),
    ("tomate", &["tomate", "naranja", "anaranjado", "anaranjada"], &["rojo", "amarillo"]),
];

/// Los colores que pide, uno por bit: «uno rojo o azul», «carros blancos». «El rojo» y «¿es rojo?» hablan de uno que ya vio, y «no rojo» no lo pide.
fn colores_que_pide(p: &[&str]) -> u16 {
    let mut van = 0;
    for (i, x) in p.iter().enumerate() {
        let antes = i.checked_sub(1).map_or("", |n| p[n]);
        let senala = matches!(antes, "el" | "la" | "ese" | "esa" | "este" | "esta" | "del" | "al" | "es" | "era" | "mi" | "su" | "casa" | "luz");
        // «Vino con plata» no pide ningún color.
        let otra_cosa = matches!(*x, "vino" | "plata" | "concho" | "hueso" | "crema" | "cafe" | "tomate") && !matches!(antes, "en" | "color" | "uno" | "una" | "o" | "carro" | "auto" | "carrito" | "y");
        let niega = p[i.saturating_sub(4)..i].iter().any(|w| matches!(*w, "no" | "menos" | "excepto" | "ni"));
        if !senala && !otra_cosa && !niega
            && let Some(n) = COLORES.iter().position(|c| c.1.contains(x))
        {
            van |= 1 << n;
        }
    }
    van
}

/// Es de alguno de esos colores. Si el catálogo no dice de qué color es, no.
fn de_esos_colores(v: &Vehiculo, cuales: u16) -> bool {
    v.color.as_deref().is_some_and(|c| COLORES.iter().enumerate().any(|(n, x)| cuales & (1 << n) != 0 && crate::catalogo::de_color(x.0, c)))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Gusto {
    /// De estos colores: cada bit, uno de `COLORES`.
    colores: u16,
    caja: Option<usize>,
    motor: Option<usize>,
    tipo: Option<usize>,
    /// De este año en adelante.
    desde: Option<i32>,
    puertas: Option<u8>,
    /// Cilindraje en décimas de litro: 14 es 1.4.
    cilindros: Option<u16>,
    /// Pidió 4x4.
    cuatro: bool,
    /// Lo quiere con aire acondicionado.
    aire: bool,
    /// Doble cabina (`true`) o simple.
    doble: Option<bool>,
    /// Lo que se le mostró le pareció viejo.
    mas_nuevo: bool,
    /// Lo que costaba lo que se le mostró entonces.
    cerca_de: Option<i64>,
    pub dinero: Option<Presupuesto>,
    /// «Carros económicos», sin decir cuánto: lo más barato primero.
    pub barato: bool,
    /// Pidió motos. Si no, se le ofrecen carros (dueño, 21-dic).
    pub motos: bool,
    /// «Uno que no gaste mucho»: de motor pequeño.
    ahorra: bool,
}

impl Gusto {
    /// Cuántas cosas dijo sobre cómo lo quiere: con una sola casi todo encaja.
    pub fn cuanto_precisa(&self) -> usize {
        usize::from(self.caja.is_some()) + usize::from(self.motor.is_some()) + usize::from(self.tipo.is_some()) + usize::from(self.desde.is_some()) + usize::from(self.dinero.is_some())
            + usize::from(self.puertas.is_some())
            + usize::from(self.cilindros.is_some())
            + usize::from(self.colores != 0)
            + usize::from(self.cuatro)
            + usize::from(self.aire)
            + usize::from(self.doble.is_some())
            + usize::from(self.ahorra)
    }

    /// Cómo lo quiere, con palabras que `gusto` vuelve a entender: «de 3 puertas, motor 1.4, hasta $5.000». `solo`: no nombra un modelo.
    pub fn dicho(&self, solo: bool) -> String {
        let mut v: Vec<String> = vec![];
        let cabina = self.doble.map(|d| if d { "doble cabina" } else { "cabina simple" });
        match (self.tipo.filter(|_| solo).map(|t| TIPOS[t].0), cabina) {
            (Some(t), Some(c)) => v.push(format!("{t} {c}")),
            (Some(x), None) | (None, Some(x)) => v.push(x.to_owned()),
            _ => {}
        }
        v.extend(self.cuatro.then(|| "4x4".to_owned()));
        v.extend(self.aire.then(|| "con aire acondicionado".to_owned()));
        v.extend(self.ahorra.then(|| "que gaste poco".to_owned()));
        v.extend(self.caja.map(|c| CAJAS[c].0.to_owned()));
        v.extend(self.motor.map(|m| MOTORES[m].0.to_owned()));
        v.extend(self.desde.map(|a| format!("del {a} en adelante")));
        v.extend(self.puertas.map(|n| format!("de {n} puertas")));
        v.extend(self.cilindros.map(|n| format!("motor {}.{}", n / 10, n % 10)));
        let colores: Vec<&str> = COLORES.iter().enumerate().filter(|(n, _)| self.colores & (1 << n) != 0).map(|x| x.1.0).collect();
        v.extend((!colores.is_empty()).then(|| format!("en {}", colores.join(" o "))));
        v.extend(match self.dinero {
            Some(Presupuesto { min: Some(a), max: Some(b) }) => Some(format!("entre ${} y ${}", miles(a.into()), miles(b.into()))),
            Some(Presupuesto { max: Some(b), .. }) => Some(format!("hasta ${}", miles(b.into()))),
            Some(Presupuesto { min: Some(a), .. }) => Some(format!("desde ${}", miles(a.into()))),
            _ => None,
        });
        v.join(", ")
    }

    /// Nada de lo que se sabe de ese vehículo contradice lo que pide. Lo que el catálogo no dice no lo descarta.
    pub fn admite(&self, v: &Vehiculo) -> bool {
        let max = self.dinero.and_then(|d| d.max).map_or(i64::MAX, |m| i64::from(m) * 11 / 10);
        self.puertas.is_none_or(|n| puertas(v).is_none_or(|x| x == n))
            && (self.colores == 0 || v.color.is_none() || de_esos_colores(v, self.colores))
            && self.cilindros.is_none_or(|n| motor(v).is_none_or(|x| x == n))
            && self.caja.is_none_or(|c| cumple(v.transmision.as_deref(), c, &CAJAS) != Some(false))
            && self.motor.is_none_or(|c| cumple(v.combustible.as_deref(), c, &MOTORES) != Some(false))
            && self.tipo.is_none_or(|t| de_tipo(v, t))
            && self.desde.is_none_or(|a| v.anio.is_none_or(|x| x >= a))
            && (!self.cuatro || es_4x4(v))
            && (!self.aire || con_aire(v))
            && (!self.ahorra || motor(v).is_none_or(|m| m <= AHORRA))
            && self.doble.is_none_or(|d| cabina_doble(v).is_none_or(|x| x == d))
            && v.precio.is_none_or(|p| p <= max)
    }
}

fn palabras(t: &str) -> Vec<&str> {
    t.split(|c: char| !c.is_ascii_alphanumeric()).filter(|p| !p.is_empty()).collect()
}

/// «Para cargar material», «para la finca, que tenga fuerza»: eso pide una camioneta, aunque no la nombre. A quien trabaja en construcción se le mandaban los veintitrés más
/// baratos (quinta tanda del simulacro, 24-dic).
pub(crate) fn para_cargar(t: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(para|pa) (la |el |mi |una )?(carga\w*|materiales?|finca|hacienda|campo|construccion|fletes?|fletear|mudanzas?|acarre\w*)\b|\b(cargar|llevar|transportar|jalar) (los |las |el |mi |mis )?(material\w*|mercaderia|productos?|carga|sacos|herramient\w*|leche|animales|cosecha|legumbres|verduras|muebles|cemento|ladrillos?)\b|\bque (tenga (balde|cajon|fuerza)|aguante (el )?(peso|carga))\b|\b(para|pa) (repartir|entregar|hacer (entregas|repartos?|fletes?)|el reparto|reparto)\b|\btrabaj\w+ (en|de) (la )?(construccion|albanil\w*|fletes?|agricultura)\b")
    });
    R.is_match(t)
}

/// Cuál de los rasgos nombra. Si nombra dos («¿automático o manual?») o lo niega, ninguno.
fn cual(t: &[&str], de: &[Rasgo]) -> Option<usize> {
    let mut v = (0..de.len()).filter(|i| t.iter().any(|p| de[*i].1.contains(p)));
    let uno = v.next().filter(|_| v.next().is_none())?;
    let donde = t.iter().position(|p| de[uno].1.contains(p))?;
    let niega = t[donde.saturating_sub(3)..donde].iter().any(|p| ["no", "menos", "excepto"].contains(p));
    (!niega).then_some(uno)
}

fn minuscula(t: &str) -> String {
    let mut c = t.chars();
    match c.next() {
        Some('¿') => format!("¿{}", minuscula(c.as_str())),
        Some(p) => p.to_lowercase().chain(c).collect(),
        None => String::new(),
    }
}

/// De aquí para abajo, en décimas de litro, gasta poco: 1.5.
const AHORRA: u16 = 15;

/// «Que no gaste mucho», «ahorrador», «económico en gasolina». Recibe el texto normalizado.
pub(crate) fn que_gaste_poco(t: &str) -> bool {
    ["no trag", "trague poco", "traga poco", "poco tragon", "no sea tragon", "no sean tragon", "no gast", "gaste poco", "gasta poco", "gasten poco", "ahorrador", "poco consumo", "bajo consumo", "no consum", "consuma poco", "consume poco", "economico en gasolina", "economico de gasolina", "economico en combustible", "rinda ", "rendidor", "menos gast", "menos consum", "menos gasolina", "menos combustible", "poca gasolina", "poco combustible"].iter().any(|x| t.contains(x))
}

fn barato(p: &str) -> bool {
    p.starts_with("economic") || p.starts_with("barat")
}

fn desde(t: &[&str]) -> Option<i32> {
    let arriba = |v: &[&str]| v.first().is_some_and(|p| ["adelante", "arriba"].contains(p)) || v.get(1).is_some_and(|p| ["adelante", "arriba"].contains(p));
    t.iter().enumerate().find_map(|(i, p)| p.parse().ok().filter(|a| (1980..=2040).contains(a) && arriba(&t[i + 1..])))
}

/// «3 puertas», «de cinco puertas». En un audio sale también «tres puertos» o «tres pueblos».
fn puertas_que_pide(t: &[&str]) -> Option<u8> {
    let n = t.windows(2).find(|w| ["puerta", "puerto", "pueblo"].iter().any(|x| w[1].starts_with(x)))?[0];
    match n {
        "2" | "dos" => Some(2),
        "3" | "tres" => Some(3),
        "4" | "cuatro" => Some(4),
        "5" | "cinco" => Some(5),
        _ => None,
    }
}

/// Lo que el vendedor escribió a mano; si no dice nada de eso, el nombre.
fn a_mano(v: &Vehiculo) -> String {
    normalizar(v.rasgos.as_deref().unwrap_or(""))
}

/// Las que dice su ficha o su nombre en el catálogo: «Corsa 5P», «Accent Verna 4DR».
pub fn puertas(v: &Vehiculo) -> Option<u8> {
    puertas_que_pide(&palabras(&a_mano(v))).or_else(|| {
        v.nombre.split_whitespace().find_map(|p| {
            let p = p.to_uppercase();
            let n = ["PTS", "DR", "P"].iter().find_map(|f| p.strip_suffix(f))?;
            n.parse().ok().filter(|n| (2..=5).contains(n))
        })
    })
}

/// «1.4», «motor 1,6»: décimas de litro. «4.5 mil» y «$3.5» son dinero.
fn cilindraje(t: &str) -> Option<u16> {
    let b = t.as_bytes();
    let cifra = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    (1..b.len()).find_map(|i| {
        let es = matches!(b[i], b'.' | b',') && cifra(i - 1) && cifra(i + 1) && !cifra(i + 2) && (i < 2 || (!cifra(i - 2) && !matches!(b[i - 2], b'.' | b',' | b'$')));
        let resto = t.get(i + 2..).unwrap_or_default().trim_start();
        // «1.4L» también; «1.4 mil», «2.5 km» y «3.5%» no.
        let otra_cosa = ["mil", "k", "km", "%", "de la", "am", "pm"].iter().any(|x| resto.starts_with(x));
        let n = es.then(|| u16::from(b[i - 1] - b'0') * 10 + u16::from(b[i + 1] - b'0'))?;
        ((8..=66).contains(&n) && !otra_cosa).then_some(n)
    })
}

/// El de su ficha o su nombre: «Corsa 1.4L», «Megane 1.6 M/T».
pub fn motor(v: &Vehiculo) -> Option<u16> {
    cilindraje(&a_mano(v)).or_else(|| cilindraje(&normalizar(&v.nombre)))
}

/// Cómo se dice: «motor 1.6»; de una moto, «motor de 162 cc».
pub fn motor_dicho(v: &Vehiculo) -> Option<String> {
    let t = a_mano(v);
    let cc = t.find(" cc").map(|i| t[..i].rsplit(' ').next().unwrap_or("").to_owned()).filter(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()));
    cc.map(|n| format!("motor de {n} cc")).or_else(|| motor(v).map(|m| format!("motor {}.{}", m / 10, m % 10)))
}

/// Su nombre, su ficha y su detalle, para buscar una palabra.
fn todo(v: &Vehiculo) -> String {
    normalizar(&format!("{} {} {}", v.nombre, v.rasgos.as_deref().unwrap_or(""), v.detalle.as_deref().unwrap_or("")))
}

/// «LUV D-max CD», «Wingle CS», «doble cabina».
fn cabina_doble(v: &Vehiculo) -> Option<bool> {
    let t = todo(v);
    let p = palabras(&t);
    if t.contains("doble cabina") || p.contains(&"cd") {
        Some(true)
    } else if t.contains("cabina simple") || t.contains("cabina sencilla") || p.contains(&"cs") {
        Some(false)
    } else {
        None
    }
}

/// «Una doble cabina», «cabina simple». Si nombra las dos, ninguna.
fn cabina_que_pide(t: &str) -> Option<bool> {
    let doble = ["doble cabina", "cabina doble", "dobles cabina", "2 cabina"].iter().any(|x| t.contains(x));
    let simple = ["cabina simple", "cabina sencilla", "simple cabina", "sencilla cabina", "una cabina"].iter().any(|x| t.contains(x));
    (doble != simple).then_some(doble)
}

/// Lo dice su nombre, su ficha o su detalle: «Vitara 3P 4X4».
fn es_4x4(v: &Vehiculo) -> bool {
    traccion(v) == Some("4x4")
}

/// Lo que consta. Un auto casi siempre es 4x2, pero si no lo dice nadie no se afirma.
pub fn traccion(v: &Vehiculo) -> Option<&'static str> {
    let de = |t: &str| if ["4x4", "4wd", "awd"].iter().any(|x| t.contains(x)) { Some("4x4") } else { t.contains("4x2").then_some("4x2") };
    de(&a_mano(v)).or_else(|| de(&todo(v)))
}

/// Su nombre en el catálogo lo dice: «Corsa 5P A/C 1.4L», «Cheyenne 4X4 T/M A/A».
pub(crate) fn con_aire(v: &Vehiculo) -> bool {
    let t = format!(" {} ", normalizar(&format!("{} {}", v.nombre, v.detalle.as_deref().unwrap_or(""))).replace(',', " "));
    [" a/c ", " a/a ", " ac ", " aire acondicionado "].iter().any(|x| t.contains(x))
}

/// «Páseme los que vengan con aire», «busco uno con aire». «¿Tiene aire?» pregunta por el que está viendo.
pub(crate) fn pide_con_aire(t: &str) -> bool {
    let t = format!(" {} ", t.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" "));
    ["los que", "las que", "cuales", "alguno", "algun ", "alguna", "uno ", "una ", "carros", "carritos", "autos", "vehiculos"].iter().any(|x| t.contains(&format!(" {x}"))) && [" aire acondicionado ", " con aire ", " tengan aire ", " tienen aire "].iter().any(|x| t.contains(x))
}

/// «Busco un 4x4», «si hay un cuatro por cuatro, mejor», «¿tiene alguno 4x4?». Recibe el texto normalizado.
pub(crate) fn pide_4x4(t: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(busco|quiero|quisiera|necesito|hay|tien\w+|algun\w*|alguna|uno|una|un|los|las|que sea|seria mejor|prefiero) (\w+ ){0,4}4 ?(x|por) ?4\b"));
    R.is_match(t)
}

/// «Muchos años», «más nuevo», «algo más actual».
fn quiere_mas_nuevo(t: &str) -> bool {
    let t = format!(" {} ", t.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" "));
    [
        " muchos anos ", " demasiados anos ", " bastantes anos ", " muy viejo ", " muy vieja ", " muy viejos ", " muy antiguo ", " muy antiguos ", " mas nuevo ", " mas nuevos ", " mas nueva ", " mas actual ",
        " mas actuales ", " mas moderno ", " mas modernos ", " mas reciente ", " mas recientes ", " menos anos ", " no tan viejo ", " no tan antiguo ", " ano mas alto ", " anos mas altos ", " esta viejo ",
    ]
    .iter()
    .any(|x| t.contains(x))
}

/// Un número de cuatro cifras que puede ser el año, y un precio con su signo, en lo que le dijimos.
fn anio_y_precio(t: &str) -> (Option<i32>, Option<i64>) {
    let anio = t.split(|c: char| !c.is_ascii_digit()).filter(|p| p.len() == 4).filter_map(|p| p.parse().ok()).find(|a| (1960..=2040).contains(a));
    let precio = t.split_once('$').and_then(|x| x.1.chars().take_while(|c| c.is_ascii_digit() || *c == '.').filter(char::is_ascii_digit).collect::<String>().parse().ok());
    (anio, precio)
}

/// Lo que ha ido diciendo el cliente: manda lo más nuevo. `historia` va del más nuevo al más viejo.
pub fn gusto(historia: &[Linea]) -> Gusto {
    let mut g = Gusto::default();
    for (donde, l) in historia.iter().enumerate().filter(|x| !x.1.propio) {
        let Some(t) = l.texto.as_deref() else { continue };
        // «Le doy mi camioneta» habla de la suya.
        if detectar(t).iter().any(|i| matches!(i, Intencion::Cambio | Intencion::Vende)) || orbita_intenciones::tiene_uno(t) {
            continue;
        }
        let normal = normalizar(t);
        let p = palabras(&normal);
        g.caja = g.caja.or_else(|| cual(&p, &CAJAS));
        // «Económico en gasolina» habla de cuánto gasta, no de qué motor lo quiere.
        g.motor = g.motor.or_else(|| cual(&p, &MOTORES).filter(|_| !que_gaste_poco(&normal)));
        g.tipo = g.tipo.or_else(|| cual(&p, &TIPOS)).or_else(|| para_cargar(&normal).then_some(0));
        g.puertas = g.puertas.or_else(|| puertas_que_pide(&p));
        // Al nombrar un vehículo del catálogo («Corsa 1.4») no pide un cilindraje.
        g.cilindros = g.cilindros.or_else(|| cilindraje(&normal).filter(|_| p.len() <= 8 && !t.contains('·') && modelos::modelo(t).is_none()));
        if g.colores == 0 && p.len() <= 14 && !t.contains('·') && modelos::modelo(t).is_none() {
            g.colores = colores_que_pide(&p);
        }
        if g.desde.is_none() && !g.mas_nuevo && quiere_mas_nuevo(&normal) {
            // Más nuevo que lo último que se le mostró.
            let mostrado = historia[donde + 1..].iter().skip_while(|x| !x.propio).take_while(|x| x.propio).filter_map(|x| x.texto.as_deref()).map(anio_y_precio);
            let (anio, precio) = mostrado.fold((None, None), |a, x| (a.0.max(x.0), a.1.max(x.1)));
            (g.mas_nuevo, g.desde, g.cerca_de) = (true, anio.map(|a| a + 1), precio);
        }
        g.desde = g.desde.or_else(|| desde(&p));
        g.dinero = g.dinero.or_else(|| presupuesto(&normal));
        let ahorra = que_gaste_poco(&normal);
        g.ahorra = g.ahorra || ahorra;
        g.barato = g.barato || !ahorra && p.iter().enumerate().any(|(i, x)| barato(x) && !p[i.saturating_sub(2)..i].iter().any(|w| ["no", "tan", "muy"].contains(w)));
        // «Uno no tan caro», «que no sea muy caro»: también pide algo económico.
        g.barato = g.barato || p.iter().enumerate().any(|(i, x)| ["caro", "cara", "caros", "caras"].contains(x) && p[i.saturating_sub(2)..i].contains(&"no"));
        g.doble = g.doble.or_else(|| cabina_que_pide(&normal));
        g.aire = g.aire || pide_con_aire(&normal);
        g.cuatro = g.cuatro || ["4x4", "4 x 4", "4 por 4", "4wd"].iter().any(|x| normal.contains(x));
        // «Con motor 1.6» no pide una moto.
        g.motos = g.motos || p.iter().any(|x| x.starts_with("moto") && !matches!(*x, "motor" | "motores"));
    }
    g
}

/// En lo que acaba de escribir dice cómo lo quiere: cuántas puertas, qué motor, manual, más nuevo.
pub fn pide_uno_asi(textos: &[&str]) -> bool {
    if textos.iter().map(|t| t.split_whitespace().count()).sum::<usize>() > 12 {
        return false;
    }
    let l: Vec<Linea> = textos.iter().rev().map(|t| Linea { texto: Some((*t).to_owned()), propio: false, tipo: "texto".into(), fecha: 0 }).collect();
    let g = gusto(&l);
    g.mas_nuevo || g.puertas.is_some() || g.cilindros.is_some() || g.desde.is_some() || g.caja.is_some() || g.motor.is_some() || g.tipo.is_some() || g.cuatro || g.aire || g.doble.is_some() || g.ahorra || g.colores != 0
}

/// «¿Qué carros rojos tiene?», «busco uno 1.6», «¿hay alguno automático?»: pide todos los que sean así, y no un dato del que está viendo.
pub(crate) fn pide_los_que_sean_asi(textos: &[&str]) -> bool {
    static PIDE: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(busco|buscaba|quiero|quisiera|necesito|me interesan?|algun\w*|algo|un[oa]|carr\w+|autos?|vehiculos?|motos?|camionetas?|los que|las que|cuales|opciones|muestr\w+|mand[ae]\w*|en color|de color|color)\b"));
    static DE_UNO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(es|sera|ese|esa|este|esta|una pregunta|una consulta)\b"));
    let t = normalizar(&textos.join(" "));
    pide_uno_asi(textos) && PIDE.is_match(&t) && !DE_UNO.is_match(&t)
}

/// Los que más se acercan cuando no hay ninguno así: un color de la misma familia, un motor de dos décimas más o menos, y las demás cosas que pidió. Lo que no se parece en
/// nada no se ofrece como parecido (dueño, 25-dic).
fn los_mas_parecidos<'a>(g: &Gusto, todos: &'a [Vehiculo], meta: i64) -> Vec<&'a Vehiculo> {
    let familia = COLORES.iter().enumerate().filter(|(n, _)| g.colores & (1 << n) != 0).flat_map(|x| x.1.2).copied().collect::<Vec<_>>();
    let puntos = |v: &Vehiculo| {
        let mut p = 0;
        if g.colores != 0 {
            p += if de_esos_colores(v, g.colores) { 3 } else { v.color.as_deref().map_or(0, |c| if familia.iter().any(|x| crate::catalogo::de_color(x, c)) { 2 } else { 0 }) };
        }
        if let Some((pide, es)) = g.cilindros.zip(motor(v)) {
            p += match pide.abs_diff(es) { 0 => 3, 1 | 2 => 2, _ => 0 };
        }
        p += if g.puertas.is_some() && puertas(v) == g.puertas { 3 } else { 0 };
        p += if g.caja.is_some_and(|c| cumple(v.transmision.as_deref(), c, &CAJAS) == Some(true)) { 3 } else { 0 };
        p += if g.motor.is_some_and(|c| cumple(v.combustible.as_deref(), c, &MOTORES) == Some(true)) { 3 } else { 0 };
        p += if g.desde.zip(v.anio).is_some_and(|(a, es)| es >= a - 3) { 2 } else { 0 };
        p += if g.cuatro && es_4x4(v) { 3 } else if g.cuatro && clase(v) == Some("jeep") { 2 } else { 0 };
        p += if g.aire && con_aire(v) { 3 } else { 0 };
        p + if g.doble.is_some() && de_tipo(v, 0) { 2 } else { 0 }
    };
    // El tipo y el dinero no se cambian por otra cosa: a quien pide una camioneta no se le ofrece un sedán del mismo color.
    let tope = g.dinero.and_then(|d| d.max).map_or(i64::MAX, |m| i64::from(m) * 11 / 10);
    let mut v: Vec<(i32, &Vehiculo)> = todos
        .iter()
        .filter(|v| v.estado == "disponible" && v.moto == g.motos && g.tipo.is_none_or(|t| de_tipo(v, t)) && (g.dinero.is_none() || v.precio.is_some_and(|p| p <= tope)))
        .map(|v| (puntos(v), v))
        .filter(|x| x.0 > 0)
        .collect();
    v.sort_by_key(|(p, v)| (-p, (v.precio.unwrap_or(i64::MAX / 4) - meta).abs()));
    v.into_iter().take(4).map(|x| x.1).collect()
}

/// `None`: el catálogo no lo dice.
fn cumple(dice: Option<&str>, pide: usize, de: &[Rasgo]) -> Option<bool> {
    let t = normalizar(dice?);
    cual(&palabras(&t), de).map(|x| x == pide)
}

fn de_tipo(v: &Vehiculo, tipo: usize) -> bool {
    // Moto lo dice el catálogo (la misma regla de AutoPublicador), aunque el nombre no lo diga.
    if TIPOS[tipo].0 == "moto" {
        return v.moto;
    }
    if TIPOS[tipo].0 == "liviano" {
        return !v.moto && !matches!(clase(v), Some("camioneta" | "furgoneta"));
    }
    let t = todo(v);
    // El catálogo casi nunca lo escribe, pero todo el mundo sabe que una D-Max es una camioneta y un Vitara, un jeep.
    let nombre = format!(" {} ", normalizar(&v.nombre).split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" "));
    let es_de = |tipo: &str| CONOCIDOS.iter().filter(|x| x.0 == tipo).flat_map(|x| x.1).any(|m| nombre.contains(&format!(" {m} ")));
    let suyo = TIPOS[tipo].0;
    palabras(&t).iter().any(|p| TIPOS[tipo].1.contains(p)) || (suyo == "camioneta" && cabina_doble(v).is_some()) || (es_de(suyo) && crate::catalogo::no_existia(v).is_none())
}

/// «camioneta», «jeep» o «furgoneta»; nada si es un auto. Quien busca una camioneta no cambia por un auto del mismo precio.
pub(crate) fn clase(v: &Vehiculo) -> Option<&'static str> {
    CONOCIDOS.iter().map(|x| x.0).find(|c| TIPOS.iter().position(|t| t.0 == *c).is_some_and(|t| de_tipo(v, t)))
}

/// «Furgoncito» → la clase, si es de las que el catálogo distingue.
pub(crate) fn clase_que_dice(palabra: &str) -> Option<&'static str> {
    TIPOS.iter().find(|t| t.1.contains(&palabra)).map(|t| t.0).filter(|t| CONOCIDOS.iter().any(|x| x.0 == *t))
}

/// Qué color es esa palabra.
pub(crate) fn color_que_dice(palabra: &str) -> Option<usize> {
    COLORES.iter().position(|c| c.1.contains(&palabra))
}
pub(crate) fn es_de_color(v: &Vehiculo, color: usize) -> bool {
    de_esos_colores(v, 1 << color)
}

/// De qué tipo son los modelos que más se venden aquí.
const CONOCIDOS: [(&str, &[&str]); 3] = [
    (
        "camioneta",
        &["d-max", "dmax", "luv", "hilux", "ranger", "bt-50", "bt50", "frontier", "navara", "np300", "l200", "amarok", "cheyenne", "silverado", "colorado", "f-150", "f150", "wingle", "poer", "tacoma", "tundra", "saveiro", "strada", "montana", "stout", "b2200", "b2600", "actyon", "t6", "t8"],
    ),
    (
        "jeep",
        &[
            "vitara", "grand vitara", "sportage", "sorento", "tucson", "santa fe", "captiva", "tracker", "trailblazer", "blazer", "rav4", "fortuner", "prado", "4runner", "land cruiser", "x-trail", "xtrail", "qashqai", "kicks", "murano", "pathfinder",
            "patrol", "cx-3", "cx-5", "cx-7", "cx-9", "cx-30", "ecosport", "explorer", "escape", "bronco", "cr-v", "hr-v", "pilot", "tiguan", "duster", "koleos", "captur", "niva", "21214", "montero", "outlander", "nativa", "asx", "jimny", "samurai",
            "sx4", "xl7", "tiggo", "haval", "h5", "h3", "rexton", "korando", "terios", "cherokee", "wrangler", "renegade", "compass", "patriot", "forester", "journey", "durango", "trooper", "rodeo", "creta", "seltos", "equinox", "tahoe",
        ],
    ),
    ("furgoneta", &["safari", "n300", "n200", "h1", "pregio", "carnival", "berlingo", "partner", "kangoo", "fiorino", "hiace", "urvan", "sprinter", "sc1011bg", "astro"]),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Oferta {
    pub texto: String,
    /// No hay ninguno así: que vea todo.
    pub catalogo: bool,
    /// Los que se le ofrecen: van uno por mensaje, cada uno con su foto con precio.
    pub opciones: Vec<i64>,
    /// Dijo cómo lo quiere: se cierra invitándolo, sin preguntarle nada más.
    pub invita: bool,
    /// No hay ninguno así: queda anotado para avisarle.
    pub no_hay: bool,
}

/// Ya se le preguntó cuánto tiene, con las palabras que sean: las de hoy, las de antes o las del dueño.
fn le_pregunto_cuanto(t: &str) -> bool {
    let n = normalizar(t);
    ["hasta cuanto", "tienes pensado", "tiene pensado", "presupuestando", "que presupuesto", "piensas invertir", "piensa invertir"].iter().any(|x| n.contains(x))
}

const PREGUNTAS: [&str; 3] =
    ["¿Hasta cuánto tienes pensado?", "¿Lo prefieres manual o automático?", "¿Cuál vienes a ver?"];

/// Sin su signo de apertura: así sale escrita.
fn pelada(p: &str) -> &str {
    p.trim_start_matches('¿')
}

/// `None` si no dijo nada que sirva para elegir.
pub fn ofrecer(g: &Gusto, todos: &[Vehiculo], historia: &[Linea]) -> Option<Oferta> {
    // Lo que ya se le presentó en esta conversación no se le vuelve a ofrecer como algo nuevo (y si dijo que no le gusta,
    // menos). Las motos, solo si las pidió.
    let presentados: Vec<i64> = historia
        .iter()
        .filter(|l| l.propio)
        .filter_map(|l| l.texto.as_deref())
        .flat_map(|t| crate::catalogo::que_le_interesa(&[t], None, todos))
        .map(|x| x.0.id)
        .collect();
    // Pide una característica ahora mismo: van todos los que la cumplen, aunque alguno ya se le haya enviado (dueño, 25-dic).
    let ahora: Vec<&str> = historia.iter().take_while(|l| !l.propio).filter_map(|l| l.texto.as_deref()).collect();
    let pide_ahora = !ahora.is_empty() && pide_uno_asi(&ahora) && !g.mas_nuevo && ahora.iter().all(|t| presupuesto(&normalizar(t)).is_none() && !normalizar(t).contains("otr"));
    let libres: Vec<&Vehiculo> =
        todos.iter().filter(|v| v.estado == "disponible" && v.moto == g.motos && (pide_ahora || !presentados.contains(&v.id))).collect();
    // Si el catálogo no distingue ese tipo, no se puede decir ni que hay ni que no hay.
    let tipo = g.tipo.filter(|t| libres.iter().any(|v| de_tipo(v, *t)));
    if libres.is_empty() || (tipo.is_none() && (g.tipo.is_some() || ((g.caja, g.motor, g.desde, g.dinero, g.puertas, g.cilindros, g.cuatro, g.aire, g.doble, g.ahorra) == Default::default() && !g.barato && g.colores == 0))) {
        return None;
    }
    // «Económico» sin decir cuánto: lo más barato del patio puede ofender a quien piensa en $15.000. Se pregunta.
    if g.barato && g.colores == 0 && (g.dinero, g.caja, g.motor, g.desde, g.tipo, g.puertas, g.cilindros, g.cuatro, g.aire, g.doble, g.ahorra) == Default::default() {
        let ya = historia.iter().any(|l| l.propio && l.texto.as_deref().is_some_and(le_pregunto_cuanto));
        return (!ya).then(|| Oferta {
            texto: format!("Tengo varios carritos. Para pasarte los que mejor te queden, {}", minuscula(PREGUNTAS[0])),
            catalogo: false,
            opciones: vec![],
            invita: false,
            no_hay: false,
        });
    }
    // Con un tope, tampoco se ofrece lo que cuesta menos de la mitad: no es lo que busca.
    let (min, max) = g.dinero.map_or((0, i64::MAX), |d| {
        let max = d.max.map_or(i64::MAX, i64::from);
        (d.min.map_or(if max == i64::MAX { 0 } else { max / 2 }, i64::from), max)
    });
    // Un poco por encima todavía sirve: se conversa en persona.
    let tope = if max == i64::MAX { max } else { max * 11 / 10 };
    let es_asi = |v: &Vehiculo| {
        tipo.is_none_or(|t| de_tipo(v, t))
            && g.caja.is_none_or(|c| cumple(v.transmision.as_deref(), c, &CAJAS) == Some(true))
            && g.motor.is_none_or(|c| cumple(v.combustible.as_deref(), c, &MOTORES) == Some(true))
            && g.desde.is_none_or(|a| v.anio.is_some_and(|x| x >= a))
            && (g.dinero.is_none() || v.precio.is_some_and(|p| (min..=tope).contains(&p)))
            && g.puertas.is_none_or(|n| puertas(v) == Some(n))
            && g.cilindros.is_none_or(|n| motor(v) == Some(n))
            && (g.colores == 0 || de_esos_colores(v, g.colores))
            && (!g.cuatro || es_4x4(v))
            && (!g.aire || con_aire(v))
            && (!g.ahorra || motor(v).is_some_and(|m| m <= AHORRA))
            && g.doble.is_none_or(|d| cabina_doble(v) == Some(d))
            // Más nuevo, pero no de otro mundo: hasta el doble de lo que costaba el que vio.
            && (g.dinero.is_some() || g.cerca_de.is_none_or(|c| v.precio.is_some_and(|p| p <= c * 2)))
    };
    let mut van: Vec<&Vehiculo> = libres.into_iter().filter(|v| es_asi(v)).collect();
    let meta = if max == i64::MAX { g.cerca_de.unwrap_or(min) } else { max };
    van.sort_by_key(|v| (if g.ahorra { motor(v) } else { None }, (v.precio.unwrap_or(i64::MAX / 4) - meta).abs()));
    // Con más opciones a la vista escoge mejor (dueño, 22-dic).
    van.truncate(6);

    if van.is_empty() && g.dinero.is_some() {
        // «Hasta 8.000», después de ver cinco automáticos: a varios de esos les alcanza. Se le contestaba «no tengo uno así» (simulacro del 24-dic).
        let mut ya: Vec<&Vehiculo> = todos.iter().filter(|v| v.estado == "disponible" && v.moto == g.motos && presentados.contains(&v.id) && es_asi(v)).collect();
        ya.sort_by_key(|v| std::cmp::Reverse(v.precio));
        ya.truncate(3);
        if !ya.is_empty() {
            let datos: Vec<String> = ya.iter().map(|v| crate::flujos::en_una_linea(v)).collect();
            return Some(Oferta { texto: format!("De los que te pasé te alcanza para {}:\n\n{}", if ya.len() == 1 { "este" } else { "estos" }, datos.join("\n")), catalogo: false, opciones: vec![], invita: false, no_hay: false });
        }
    }
    // «Tengo 800»: no alcanza para ninguno. Lo más económico que hay, dicho claro; mandarle los veintisiete no lo ayuda (cuarta tanda del simulacro, 24-dic).
    if van.is_empty()
        && max != i64::MAX
        && let Some(v) = todos.iter().filter(|v| v.estado == "disponible" && v.moto == g.motos).min_by_key(|v| v.precio.unwrap_or(i64::MAX))
        && v.precio.is_some_and(|p| p > tope)
        && !presentados.contains(&v.id)
    {
        let texto = format!("Lo más económico que tengo es {}, está en ${} negociable.", crate::catalogo::hablado(v), miles(v.precio.unwrap_or_default()));
        return Some(Oferta { texto, catalogo: false, opciones: vec![v.id], invita: true, no_hay: true });
    }
    // «Uno no tan caro», y lo de «camioneta» o «3 puertas» fue antes: lo que pide ahora es el precio. Se le contestaba «camioneta de 3 puertas no me queda» (examen, 26-dic).
    let recientes = &historia[..historia.iter().take_while(|l| !l.propio).count()];
    if van.is_empty() && recientes.len() < historia.len() && !pide_ahora {
        let solo = gusto(recientes);
        if solo.barato && solo != *g {
            return ofrecer(&solo, todos, historia);
        }
    }
    // Ninguno es así: se le dice, y van los que más se parecen. Nunca como si fueran lo que pidió (dueño, 25-dic).
    let parecidos = if van.is_empty() && pide_ahora { los_mas_parecidos(g, todos, meta) } else { vec![] };
    if van.is_empty() {
        // Ya vio lo que hay: mandárselo otra vez no le sirve. Se le avisa cuando llegue uno así.
        if (g.puertas.is_some() || g.cilindros.is_some() || g.mas_nuevo || g.cuatro || g.aire || g.doble.is_some()) && !presentados.is_empty() || g.colores != 0 || !parecidos.is_empty() {
            let asi = g.dicho(true);
            let mut l = asi.chars();
            let asi: String = l.next().map(|c| c.to_uppercase().chain(l).collect()).unwrap_or_default();
            let (ninguno, uno) = if g.doble.is_some() || g.tipo.is_some_and(|t| matches!(TIPOS[t].0, "camioneta" | "moto" | "furgoneta")) { ("ninguna", "una") } else { ("ninguno", "uno") };
            let mut texto = format!("{asi} no me queda {ninguno} por ahora, apenas me llegue {uno} te aviso.");
            match parecidos.len() {
                0 => {}
                1 => texto.push_str("\n\nLo más parecido que tengo es esto:"),
                _ => texto.push_str("\n\nLos más parecidos que tengo son estos:"),
            }
            return Some(Oferta { texto, catalogo: false, invita: !parecidos.is_empty(), opciones: parecidos.iter().map(|v| v.id).collect(), no_hay: true });
        }
        // Pidió una camioneta doble cabina y no hay: van las camionetas que sí. Se le mandaban los veintiséis carros sin pedirlos (tanda V, 26-dic).
        if let Some(tipo) = g.tipo {
            let mut del_tipo: Vec<&Vehiculo> = todos.iter().filter(|v| v.estado == "disponible" && de_tipo(v, tipo)).collect();
            del_tipo.sort_by_key(|v| v.precio);
            if !del_tipo.is_empty() {
                let opciones = del_tipo.iter().take(4).map(|v| v.id).collect();
                return Some(Oferta { texto: "Por ahora no tengo uno así. Lo más parecido que tengo es esto:".into(), catalogo: false, opciones, invita: false, no_hay: true });
            }
        }
        return Some(Oferta { texto: "Por ahora no tengo uno así, apenas me llegue uno te aviso.\n\n¿Quieres que te pase todo lo que tengo, por si alguno te sirve?".into(), catalogo: false, opciones: vec![], invita: false, no_hay: true });
    }
    // En el mismo trato: la pregunta está escrita de tú y salió de usted.
    let dichas: Vec<String> = historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).map(usted).collect();
    let falta = [g.dinero.is_none(), g.caja.is_none(), true];
    // «Solo quiero 1.4 nomás»: ya dijo lo que quiere, no se le pregunta más.
    let invita = g.colores != 0 || g.cilindros.is_some() || g.puertas.is_some() || g.mas_nuevo || g.cuatro || g.aire || g.doble.is_some() || g.ahorra;
    let pregunta = if invita { "" } else { PREGUNTAS.iter().zip(falta).enumerate().map(|(i, (p, f))| (p, f && !(i == 0 && dichas.iter().any(|d| le_pregunto_cuanto(d))))).find(|(p, f)| *f && !dichas.iter().any(|d| d.contains(&usted(pelada(p))))).map_or("", |x| x.0) };
    // «En rojo tengo estas opciones»: se le contesta con lo que pidió (dueño, 25-dic).
    let como = if g.colores != 0 || g.cilindros.is_some() {
        let asi = g.dicho(true);
        let asi = if asi.starts_with("motor") { format!("con {asi}") } else { asi };
        let mut l = asi.chars();
        let asi: String = l.next().map(|c| c.to_uppercase().chain(l).collect()).unwrap_or_default();
        format!("{asi} tengo {}:", if van.len() == 1 { "esta opción" } else { "estas opciones" })
    } else {
        String::new()
    };
    let intro = if g.mas_nuevo {
        "Más nuevos tengo estos:"
    } else if !como.is_empty() {
        &como
    } else if g.ahorra {
        if van.len() == 1 { "De los que menos gastan tengo este:" } else { "De los que menos gastan tengo estos:" }
    } else {
        // «¿Tiene camionetas?»: se le contesta de camionetas.
        let ellas = g.tipo.map(|t| TIPOS[t].0).filter(|t| matches!(*t, "camioneta" | "moto" | "furgoneta")).or_else(|| g.motos.then_some("moto"));
        match (ellas, van.len()) {
            (Some("camioneta"), 1) => "Mira, esta camioneta es la que mejor te queda:",
            (Some("camioneta"), _) => "Mira, estas camionetas son las que mejor te quedan:",
            (Some("furgoneta"), 1) => "Mira, esta furgoneta es la que mejor te queda:",
            (Some("furgoneta"), _) => "Mira, estas furgonetas son las que mejor te quedan:",
            (Some(_), 1) => "Mira, esta moto es la que mejor te queda:",
            (Some(_), _) => "Mira, estas motos son las que mejor te quedan:",
            (None, 1) => "Mira, este carrito es el que mejor te queda:",
            (None, _) => "Mira, estos carritos son los que mejor te quedan:",
        }
    };
    Some(Oferta { texto: format!("{intro}\n\n{pregunta}").trim().to_owned(), catalogo: false, opciones: van.iter().map(|v| v.id).collect(), invita, no_hay: false })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn v(nombre: &str, anio: i32, precio: i64, caja: &str, motor: &str) -> Vehiculo {
        let algo = |t: &str| (!t.is_empty()).then(|| t.to_owned());
        Vehiculo { nombre: nombre.into(), anio: Some(anio), precio: Some(precio), transmision: algo(caja), combustible: algo(motor), estado: "disponible".into(), ..Default::default() }
    }
    fn patio() -> Vec<Vehiculo> {
        vec![
            v("Marca Cometa", 2016, 8900, "Automática", "Gasolina"),
            v("Marca Lucero", 2012, 5200, "Manual", "Gasolina"),
            v("Marca Trueno doble cabina", 2014, 12_500, "Manual", "Diésel"),
            v("Marca Nube", 2018, 11_000, "", ""),
            Vehiculo { estado: "vendido".into(), ..v("Marca Sol", 2019, 8000, "Automática", "Gasolina") },
        ]
    }
    fn dice(t: &[&str]) -> Vec<Linea> {
        t.iter().map(|t| Linea { texto: Some((*t).into()), propio: false, tipo: "texto".into(), fecha: 0 }).collect()
    }
    fn para(t: &[&str]) -> Option<Oferta> {
        let p: Vec<Vehiculo> = patio().into_iter().enumerate().map(|(i, v)| Vehiculo { id: i as i64 + 1, ..v }).collect();
        ofrecer(&gusto(&dice(t)), &p, &dice(t))
    }
    /// Los nombres de lo que se le ofrece, en orden.
    fn van(o: &Oferta) -> String {
        o.opciones.iter().map(|id| patio()[*id as usize - 1].nombre.clone()).collect::<Vec<_>>().join(", ")
    }

    #[test]
    fn economicos_sin_cifra_son_los_mas_baratos() {
        // Prueba real del dueño, 21-dic: «Hola» + «Carros económicos» quedó sin respuesta.
        // Sin decir cuánto, se pregunta: lo más barato del patio puede ofender a quien piensa en $15.000.
        for t in ["Carros económicos", "algo barato", "tiene carritos baratos?"] {
            let o = para(&[t]).unwrap_or_else(|| panic!("{t}"));
            assert!(o.texto.ends_with("¿hasta cuánto tienes pensado?") && o.opciones.is_empty(), "{t}: {}", o.texto);
        }
        // Con cuánto, van los de ese rango: ni la mitad de barato ni mucho más caro.
        let o = para(&["algo económico", "tengo 9000"]).unwrap();
        assert_eq!(van(&o), "Marca Cometa, Marca Lucero");
        assert!(para(&["no tan barato, algo bueno"]).is_none());
    }

    #[test]
    fn ofrece_segun_lo_que_dijo() {
        let o = para(&["Busco uno automático, tengo hasta nueve mil dólares"]).unwrap();
        assert_eq!(o.texto, "Mira, este carrito es el que mejor te queda:\n\n¿Cuál vienes a ver?");
        assert_eq!(van(&o), "Marca Cometa");
        let o = para(&["Estoy buscando una camioneta doble cabina, que sea a diésel."]).unwrap();
        assert!(van(&o) == "Marca Trueno doble cabina" && o.invita, "ya dijo cómo la quiere: se le invita, no se le pregunta más: {}", o.texto);
        // Lo que dijo antes sigue valiendo, y manda lo más nuevo.
        let o = para(&["mejor hasta 6000", "quiero uno manual", "tengo 15000"]).unwrap();
        assert_eq!(van(&o), "Marca Lucero");
        assert!(van(&para(&["algo del 2015 en adelante"]).unwrap()).contains("Nube"));
    }

    #[test]
    fn no_afirma_lo_que_no_sabe() {
        // La transmisión del Nube no consta, y el Sol ya no está.
        let o = para(&["quiero automático"]).unwrap();
        let n = van(&o);
        assert!(!n.contains("Nube") && !n.contains("Sol"), "{n}");
        // Nada en el catálogo dice cuál es sedán.
        assert_eq!(para(&["busco un sedán"]), None);
        // No le alcanza para ninguno: el más económico, dicho claro.
        let o = para(&["tengo 2000 dólares"]).unwrap();
        assert!(o.texto.contains("Lo más económico que tengo") && o.opciones.len() == 1 && !o.catalogo, "{o:?}");
        for nada in ["hola", "¿es automático o manual?", "que no sea automático", "le doy mi camioneta en parte de pago"] {
            assert_eq!(para(&[nada]), None, "{nada}");
        }
    }

    #[test]
    fn no_ofrece_motos_sin_pedirlas_ni_lo_que_ya_le_presento() {
        let mut p: Vec<Vehiculo> = patio().into_iter().enumerate().map(|(i, v)| Vehiculo { id: i as i64 + 1, ..v }).collect();
        p.push(Vehiculo { id: 9, moto: true, ..v("Marca Rayo", 2020, 4500, "Manual", "Gasolina") });
        let nombres = |o: &Oferta| o.opciones.iter().map(|id| p.iter().find(|v| v.id == *id).unwrap().nombre.clone()).collect::<Vec<_>>();
        // Hasta 6000: la moto de 4500 no va si no pidió motos.
        let h = dice(&["busco algo hasta 6000"]);
        assert_eq!(nombres(&ofrecer(&gusto(&h), &p, &h).unwrap()), ["Marca Lucero"]);
        let h = dice(&["busco una moto hasta 6000"]);
        assert_eq!(nombres(&ofrecer(&gusto(&h), &p, &h).unwrap()), ["Marca Rayo"]);
        // Ya se le presentó el Lucero y no le gustó: no se le vuelve a ofrecer.
        let mut h = dice(&["ese vehículo no es de mi gusto", "busco algo hasta 6000"]);
        h.insert(1, Linea { texto: Some("Te recomiendo el Marca Lucero".into()), propio: true, tipo: "texto".into(), fecha: 0 });
        assert!(ofrecer(&gusto(&h), &p, &h).is_none_or(|o| !nombres(&o).contains(&"Marca Lucero".to_owned())));
    }

    /// Lo que el vendedor escribió a mano en la ficha (23-dic): a «busco un 4x4» solo le salía el que lo llevaba en el nombre.
    #[test]
    fn lo_escrito_a_mano_sirve_para_buscar_y_para_contestar() {
        let con = |id, nombre: &str, rasgos: &str| Vehiculo { id, rasgos: (!rasgos.is_empty()).then(|| rasgos.to_owned()), ..v(nombre, 2010, 9000, "Manual", "Gasolina") };
        let patio = [con(1, "Marca Cometa 4X4", ""), con(2, "Marca Lucero", "3 puertas · 4x4 · SUV"), con(3, "Marca Faro 4DR 1.4I", "motor 1.6 · 5 puertas · Sedán"), con(4, "Marca Trueno 4X2 1.8", "")];
        assert_eq!(patio.iter().map(traccion).collect::<Vec<_>>(), [Some("4x4"), Some("4x4"), None, Some("4x2")]);
        assert_eq!(patio.iter().map(puertas).collect::<Vec<_>>(), [None, Some(3), Some(5), None], "lo escrito manda sobre «4DR»");
        assert_eq!(patio.iter().map(|x| motor_dicho(x).unwrap_or_default()).collect::<Vec<_>>(), ["", "", "motor 1.6", "motor 1.8"]);
        let moto = Vehiculo { moto: true, ..con(5, "Marca Rayo DR160", "motor 162 cc") };
        assert_eq!(motor_dicho(&moto).as_deref(), Some("motor de 162 cc"));
        let jeep = TIPOS.iter().position(|t| t.0 == "jeep").unwrap();
        assert_eq!(patio.iter().filter(|x| de_tipo(x, jeep)).map(|x| x.id).collect::<Vec<_>>(), [2]);
    }

    /// «En rojo tengo estas opciones»: todos los que cumplen, aunque ya se le hayan enviado; y si no hay, lo más parecido, dicho claro (dueño, 25-dic).
    #[test]
    fn manda_todos_los_que_cumplen_y_si_no_hay_lo_mas_parecido() {
        let c = |id, nombre: &str, precio, color: &str| Vehiculo { id, color: Some(color.into()), ..v(nombre, 2005, precio, "Manual", "Gasolina") };
        let patio = [c(1, "Marca Cometa 1.4", 3000, "Rojo"), c(2, "Marca Lucero 1.6", 4000, "Rojo"), c(3, "Marca Trueno 1.6", 5000, "Vino"), c(4, "Marca Sol 2.4", 6000, "Celeste Perlado"), c(5, "Marca Faro 3.0", 7000, "Negro"),
            Vehiculo { estado: "vendido".into(), ..c(6, "Marca Nube 1.6", 3500, "Rojo") }, Vehiculo { moto: true, ..c(7, "Marca Rayo", 2000, "Rojo") }];
        let l = |propio: bool, t: &str| Linea { texto: Some(t.into()), propio, tipo: "texto".into(), fecha: 0 };
        let visto = |t: &str| vec![l(false, t), l(true, "Marca Cometa 1.4 2005 · $3.000"), l(true, "Marca Sol 2.4 2005 · $6.000")];
        let va = |t: &str| ofrecer(&gusto(&visto(t)), &patio, &visto(t)).unwrap_or_else(|| panic!("{t}"));
        for t in ["tiene carros rojos?", "busco uno rojo", "algo en rojo", "en color rojo tiene?", "rojo"] {
            let o = va(t);
            assert!(o.opciones == [1, 2] && o.texto.starts_with("En rojo tengo estas opciones:") && !o.no_hay, "{t}: {o:?}");
        }
        for t in ["uno con motor 1.6", "que motores 1.6 tiene en carros?"] {
            assert!(!gusto(&[l(false, t)]).motos, "{t}");
        }
        let o = va("quiero uno 1.6");
        assert!(o.opciones == [2, 3] && o.texto.starts_with("Con motor 1.6 tengo estas opciones:"), "{o:?}");
        assert_eq!(va("uno rojo 1.6").opciones, [2], "las dos cosas a la vez");
        assert_eq!(va("uno rojo o negro").opciones, [1, 2, 5]);
        // No hay: se le dice, y lo que más se acerca.
        for (t, van, dice) in [("busco uno azul", vec![4], "En azul no me queda"), ("quiero uno 1.5", vec![1, 2, 3], "Motor 1.5 no me queda"), ("uno blanco 1.4", vec![1, 2, 3], "no me queda")] {
            let o = va(t);
            assert!(o.opciones == van && o.no_hay && o.texto.contains(dice) && o.texto.contains("parecido"), "{t}: {o:?}");
        }
        // Nada se le parece: no se le manda cualquier cosa, y queda anotado.
        let o = va("busco uno verde");
        assert!(o.opciones.is_empty() && o.no_hay && !o.catalogo && o.texto.starts_with("En verde no me queda"), "{o:?}");
        // Esto no pide un color.
        for t in ["el rojo", "es rojo?", "que no sea rojo", "ya vino mi hermano", "tengo la plata lista", "me gusta ese azul"] {
            assert_eq!(gusto(&[l(false, t)]).colores, 0, "{t}");
        }
        assert!(pide_los_que_sean_asi(&["que carros rojos tiene?"]) && pide_los_que_sean_asi(&["hay alguno automatico"]) && !pide_los_que_sean_asi(&["ese es automatico?"]) && !pide_los_que_sean_asi(&["buenas tardes"]));
        // Lo que queda anotado se vuelve a entender cuando llegue uno así.
        assert_eq!(gusto(&[l(false, &format!("busco uno {}", gusto(&[l(false, "uno rojo 1.6")]).dicho(true)))]), gusto(&[l(false, "uno rojo 1.6")]));
    }

    /// Un cliente real, 22-dic: vio el Corsa 2002, dijo «muchos años», luego «solo quiero 1.4 nomás»; otro pidió «3 puertas».
    #[test]
    fn busca_mas_nuevo_con_ese_motor_o_esas_puertas() {
        let patio = [
            Vehiculo { id: 1, ..v("Marca Cometa 5P 1.4L", 2002, 3900, "Manual", "Gasolina") },
            Vehiculo { id: 2, ..v("Marca Lucero 5P 1.6", 2008, 3990, "Manual", "Gasolina") },
            Vehiculo { id: 3, ..v("Marca Trueno 1.4 4P", 2013, 7200, "Manual", "Gasolina") },
            Vehiculo { id: 4, ..v("Marca Sol 3.6L", 2010, 17_450, "Automática", "Gasolina") },
        ];
        let l = |propio: bool, t: &str| Linea { texto: Some(t.into()), propio, tipo: "texto".into(), fecha: 0 };
        let va = |h: &[Linea]| ofrecer(&gusto(h), &patio, h).unwrap();
        let visto = [l(true, "Está en $3.900 negociable"), l(true, "Marca Cometa 5P 1.4L 2002 · $3.900")];
        let con = |t: &str| [vec![l(false, t)], visto.to_vec()].concat();
        let o = va(&con("Muchos años"));
        assert!(o.opciones == [2, 3] && o.texto.starts_with("Más nuevos tengo estos"), "{o:?}");
        assert_eq!(va(&con("Solo quiero 1.4 nomás")).opciones, [1, 3], "el Cometa también es 1.4, aunque ya lo vio");
        let o = va(&con("3 puertas"));
        assert!(o.opciones.is_empty() && !o.catalogo && o.texto.starts_with("De 3 puertas no me queda ninguno por ahora"), "{o:?}");
        assert_eq!(va(&con("de 4 puertas")).opciones, [3]);
        // Lo que pide ahora es el precio; las 3 puertas fueron antes.
        let luego = [vec![l(false, "por favor busco uno pero no tan caro"), l(true, "Ya le paso"), l(false, "uno de 3 puertas tal vez")], visto.to_vec()].concat();
        let o = va(&luego);
        assert!(o.texto.contains('?') && !o.texto.contains("puertas") && !o.catalogo, "{o:?}");
        assert_eq!((cilindraje("tengo 4.5 mil"), cilindraje("$3.5"), cilindraje("en 3.900"), cilindraje("motor 1,6")), (None, None, None, Some(16)));
        assert_eq!((puertas(&patio[0]), motor(&patio[0]), motor(&patio[3])), (Some(5), Some(14), Some(36)));
    }

    #[test]
    fn no_pregunta_dos_veces_lo_mismo() {
        let mut h = dice(&["busco un manual"]);
        h.push(Linea { texto: Some("¿Hasta cuánto piensas invertir?".into()), propio: true, tipo: "texto".into(), fecha: 0 });
        assert!(ofrecer(&gusto(&h), &patio(), &h).unwrap().texto.ends_with("¿Cuál vienes a ver?"));
    }
}
