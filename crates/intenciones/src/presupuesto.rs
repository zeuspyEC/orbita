//! Presupuesto que el cliente dice: «tengo 3000», «hasta 4 mil», «entre 3000 y 5000».

use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::patron;

/// En la moneda del negocio. Al menos uno de los dos está presente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Presupuesto {
    pub min: Option<u32>,
    pub max: Option<u32>,
}

const MINIMO: f64 = 500.0;
const MAXIMO: f64 = 150_000.0;

/// «3000», «3.000», «3,500.00», «4 mil», «3 mil 500», «3k», con o sin `$` o «dólares». Cinco grupos.
const MONTO: &str = r"(\$ ?)?(\d{1,3}(?:[.,]\d{3})+(?:[.,]\d{2})?|\d{1,6}(?:[.,]\d{1,2})?)( ?mil(?: (\d{3}))?| ?k)?\b(?: ?(dolares|dolaritos|usd|\$))?";
const TENGO: &str = "(?:tengo|(?:ando|estoy|voy|vengo) con|cuento con|cuento solo con|dispongo(?: de)?|solo tengo|presupuesto(?: es| seria| maximo| aproximado)*(?: de| hasta)?|alcanza(?: para| con)?)";
const APROX: &str = "(?: (?:como|unos|unas|solo|solamente|hasta|maximo|aproximadamente|alrededor de|mas o menos|ahorrado|de))*";

static CIFRA: LazyLock<Regex> = LazyLock::new(|| patron(r"\d"));
static MILES: LazyLock<Regex> = LazyLock::new(|| patron(r"[.,]\d{3}(?:[.,]|$)"));
static CENTAVOS: LazyLock<Regex> = LazyLock::new(|| patron(r"[.,]\d{2}$"));
/// Lo que sigue a la cifra y demuestra que no es dinero disponible.
static NO_ES_DINERO: LazyLock<Regex> = LazyLock::new(|| {
    patron(r"^ ?(km|kms|kilometros?|de entrada|entrada|mensual\w*|al mes|por mes|cuotas?|anos?|cc|personas|meses|dias|de cuota|(?:am|pm)\b|\d)")
});
static RANGO: LazyLock<Regex> =
    LazyLock::new(|| patron(&format!(r"\b(?:entre|de|desde|unos) {MONTO} (?:y|a|hasta|o) {MONTO}")));
static ES_ANIO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(ano|anos|modelo|modelos)\b"));
static TOPE: LazyLock<Regex> = LazyLock::new(|| {
    patron(&format!(r"\b(?:no (?:tengo|cuento con|paso de|puedo)(?: pagar)? ?(?:mas (?:de|que))?|maximo(?: de| hasta| unos)?|hasta(?: unos| los| maximo)?|menos de|por debajo de|que no pase de|(?:un |el )rango de)(?: los| unos)? {MONTO}"))
});
/// «De 3.000 para abajo», «5.000 o menos», «4.000 como máximo».
static ABAJO: LazyLock<Regex> = LazyLock::new(|| patron(&format!(r"\b{MONTO} (?:(?:para|pa|hacia) abajo|o menos|como (?:maximo|mucho|tope)|maximo|de tope)\b")));
/// «Menos de mil», sin cifra.
static MIL: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(menos de|hasta|maximo|por debajo de|algo de) mil\b"));
static Y_MEDIO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(dos|tres|cuatro|cinco|seis|siete|ocho|nueve|[2-9])( mil)? y medio\b"));
static NO_TENGO: LazyLock<Regex> = LazyLock::new(|| patron(r"\bno (tengo|cuento con) (\$ ?)?\d"));
static NO: LazyLock<Regex> = LazyLock::new(|| patron(r"\bno\b"));
static DESDE: LazyLock<Regex> = LazyLock::new(|| patron(&format!(r"\bmas de {MONTO}")));
/// «Algo de 5000», «busco uno por 8 mil», «un carro en 6000»: lo que quiere gastar (prueba real del dueño, 21-dic).
static BUSCA: LazyLock<Regex> = LazyLock::new(|| {
    patron(&format!(
        r"\b(?:algo|alguno|uno|una|carros?|carritos?|autos?|vehiculos?|camionetas?|motos?|busco|buscando|quiero|necesito)(?: \w+)? (?:de|por|en|para) (?:(?:un |el )?(?:rango|precio|valor) (?:de )?)?(?:los |unos |unas |mas o menos |como )?{MONTO}"
    ))
});
/// «Algo de 2000»: el dinero. «Algo del 2000» es el año.
static ALGO_DE_DOS_MIL: LazyLock<Regex> = LazyLock::new(|| patron(r"\balgo( \w+)? (de|por|en)( unos| los)? 2[.,]?000\b"));
/// «De dos mil, ¿algo que tenga?», «por 3000 qué me ofrece» (quinta tanda del simulacro, 24-dic).
static POR_ESO: LazyLock<Regex> = LazyLock::new(|| {
    patron(&format!(r"\b(?:de|por|con|en)(?: unos| los)? {MONTO} ?,? ?(?:algo|alguno|alguna|cual|que (?:tiene\w*|tenga|hay|haya|me (?:alcanza|ofrece|ofreces|da|vende|recomienda)|carr\w+|auto))\b"))
});
static DISPONE: LazyLock<Regex> = LazyLock::new(|| patron(&format!(r"\b{TENGO}{APROX} {MONTO}")));
static SOLO: LazyLock<Regex> = LazyLock::new(|| {
    patron(&format!(r"^(?:como|unos|mas o menos|aproximadamente|alrededor de)(?: unos)? {MONTO}(?: mas o menos| maximo| de contado| en efectivo| digamos| por ahi| nomas| no mas| a lo mucho| tal vez)?[ .!]*$"))
});

#[derive(Clone, Copy)]
struct Cifra {
    valor: f64,
    /// Con `$`, «mil» o «dólares» no hay duda de que es dinero; «2010» a secas puede ser un año.
    marca: bool,
}

/// Lee los cinco grupos de [`MONTO`] a partir de `g`.
fn cifra(c: &Captures, g: usize) -> Cifra {
    let numero = &c[g + 1];
    let limpio = if MILES.is_match(numero) {
        CENTAVOS.replace(numero, "").replace(['.', ','], "")
    } else {
        numero.replacen(',', ".", 1)
    };
    let mut valor: f64 = limpio.parse().unwrap_or(0.0);
    let mil = c.get(g + 2).is_some();
    if mil && valor < 1000.0 {
        valor = valor * 1000.0 + c.get(g + 3).map_or(0.0, |r| r.as_str().parse().unwrap_or(0.0));
    }
    Cifra { valor: valor.round(), marca: c.get(g).is_some() || mil || c.get(g + 4).is_some() }
}

fn valida(c: Cifra, fuerte: bool) -> bool {
    if !(MINIMO..=MAXIMO).contains(&c.valor) {
        return false;
    }
    // Sin marca de dinero, 1950–2035 es un año («tengo 2010»), salvo «tengo 2000», que es la cifra redonda.
    c.marca || !(1950.0..=2035.0).contains(&c.valor) || (fuerte && c.valor == 2000.0)
}

fn buscar(t: &str, r: &Regex, fuerte: bool) -> Option<u32> {
    r.captures_iter(t).find_map(|m| {
        let c = cifra(&m, 1);
        (valida(c, fuerte) && !NO_ES_DINERO.is_match(&t[m.get_match().end()..])).then_some(c.valor as u32)
    })
}

/// Recibe el texto ya normalizado.
pub fn presupuesto(normalizado: &str) -> Option<Presupuesto> {
    let t = MIL.replace(normalizado.trim(), "$1 1000 dolares");
    // «Unos tres y medio»: tres mil quinientos (tanda S, 26-dic). «Tres y media» es una hora.
    let miles = |x: &str| ["dos", "tres", "cuatro", "cinco", "seis", "siete", "ocho", "nueve"].iter().position(|n| *n == x).map(|n| n + 2).or_else(|| x.parse().ok()).unwrap_or(0);
    let t = &*Y_MEDIO.replace_all(&t, |c: &Captures| format!("{}500 dolares", miles(&c[1])));
    if !CIFRA.is_match(t) {
        return None;
    }
    if let Some(m) = RANGO.captures(t) {
        let donde = m.get_match();
        if !NO_ES_DINERO.is_match(&t[donde.end()..]) && !ES_ANIO.is_match(&t[..donde.start()]) {
            let (mut a, b) = (cifra(&m, 1), cifra(&m, 6));
            // «De 3 a 5 mil»: el «mil» del segundo vale para los dos.
            if b.marca && a.valor < 1000.0 && b.valor >= 1000.0 {
                a.valor *= 1000.0;
            }
            let marca = a.marca || b.marca;
            if valida(Cifra { marca, ..a }, false) && valida(Cifra { marca, ..b }, false) && a.valor < b.valor {
                return Some(Presupuesto { min: Some(a.valor as u32), max: Some(b.valor as u32) });
            }
        }
    }
    let hasta = |v| Some(Presupuesto { min: None, max: Some(v) });
    // «No tengo 4000» no es un presupuesto; «no tengo más de 3000» sí.
    if NO_TENGO.is_match(t) {
        return None;
    }
    if let Some(v) = buscar(t, &TOPE, false).or_else(|| buscar(t, &ABAJO, true)) {
        return hasta(v);
    }
    if let Some(v) = buscar(t, &DESDE, false).filter(|_| !NO.is_match(t)) {
        return Some(Presupuesto { min: Some(v), max: None });
    }
    if let Some(v) = buscar(t, &DISPONE, true) {
        return hasta(v);
    }
    if let Some(v) = buscar(t, &BUSCA, false) {
        return hasta(v);
    }
    if let Some(v) = buscar(t, &POR_ESO, true).filter(|_| !ES_ANIO.is_match(t)) {
        return hasta(v);
    }
    if ALGO_DE_DOS_MIL.is_match(t) && !ES_ANIO.is_match(t) {
        return hasta(2000);
    }
    // «Unos 3500» como mensaje completo: contesta a «¿hasta cuánto piensa gastar?».
    let c = cifra(&SOLO.captures(t)?, 1);
    if valida(c, false) { hasta(c.valor as u32) } else { None }
}
