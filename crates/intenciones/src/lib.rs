//! Qué pide un cliente en su mensaje. Solo lee texto: no usa IA, no guarda y no envía nada.
//!
//! Ante la duda no dice nada: entender mal es peor que dejar el mensaje para una persona.

pub mod campos;
mod cifras;
pub mod cuando;
pub mod habla;
pub mod modelos;
pub mod plazos;
mod presupuesto;
mod reglas;
mod senales;
pub mod comprobante;
pub mod ordenes;
pub mod tratos;
pub mod vendedor;

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

pub use presupuesto::{Presupuesto, presupuesto};
pub use senales::{Senal, senales};
pub use regex::Regex;
use unicode_normalization::UnicodeNormalization;

macro_rules! intenciones {
    ($($v:ident = $t:literal),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Intencion { $($v),* }

        impl Intencion {
            pub const TODAS: &[Self] = &[$(Self::$v),*];

            pub fn texto(self) -> &'static str {
                match self { $(Self::$v => $t),* }
            }

            pub fn leer(t: &str) -> Option<Self> {
                match t { $($t => Some(Self::$v),)* _ => None }
            }
        }
    };
}

intenciones! {
    Disponible = "disponible", Precio = "precio", Credito = "credito", Contado = "contado", Cambio = "cambio",
    Negociable = "negociable", Fotos = "fotos", Tecnico = "tecnico", Papeles = "papeles", Garantia = "garantia",
    Prueba = "prueba", Visita = "visita", Ubicacion = "ubicacion", Horario = "horario", Catalogo = "catalogo",
    Interes = "interes", Despues = "despues", Descarte = "descarte", Presupuesto = "presupuesto", Tipo = "tipo",
    Dia = "dia", Deuda = "deuda", Viaje = "viaje", Oferta = "oferta", Si = "si", No = "no", Saludo = "saludo",
    Cortesia = "cortesia", Estado = "estado", Vende = "vende", Queja = "queja",
    Humano = "humano", Dato = "dato",
}

impl Intencion {
    /// No dice qué quiere el cliente: solo abre, sigue o cierra la conversación.
    pub fn es_social(self) -> bool {
        matches!(self, Self::Saludo | Self::Cortesia | Self::Si | Self::No)
    }
}

/// Compila tratando letras y cifras como ASCII, que es lo que queda después de [`normalizar`].
pub fn patron(p: &str) -> Regex {
    let p = p.replace(r"\b", r"(?-u:\b)").replace(r"\d", "[0-9]").replace(r"\w", "[a-z0-9_]");
    Regex::new(&p).expect("patrón escrito en el programa")
}

static REGLAS: LazyLock<Vec<(Intencion, Regex)>> =
    LazyLock::new(|| reglas::REGLAS.iter().map(|(i, p)| (*i, patron(p))).collect());
static FORMULAS: LazyLock<Vec<(Option<Intencion>, Regex)>> =
    LazyLock::new(|| reglas::FORMULAS.iter().map(|(i, p)| (*i, patron(p))).collect());
static ASUNTOS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| reglas::ASUNTOS.iter().map(|(n, p)| (*n, patron(p))).collect());
/// De qué es una pregunta que el catálogo no contesta: «taxi», «airbags».
pub fn asunto(texto: &str) -> Option<&'static str> {
    let t = normalizar(texto);
    ASUNTOS.iter().find(|(_, r)| r.is_match(&t)).map(|x| x.0)
}
/// Las mismas, escritas como suenan: reconocen «presio», «ola», «bale», «kiero ber».
static REGLAS_SON: LazyLock<Vec<(Intencion, Regex)>> =
    LazyLock::new(|| reglas::REGLAS.iter().map(|(i, p)| (*i, patron(&patron_sonido(p)))).collect());
static FORMULAS_SON: LazyLock<Vec<(Option<Intencion>, Regex)>> =
    LazyLock::new(|| reglas::FORMULAS.iter().map(|(i, p)| (*i, patron(&patron_sonido(p)))).collect());

/// Cómo suena un texto ya normalizado, como se escribe en el chat: sin hache muda; z, s y c suave iguales; b y v
/// iguales; ll como y; qu y k como c fuerte («kiero», «qiero»).
pub fn sonido(t: &str) -> String {
    let c: Vec<char> = t.chars().collect();
    let mut s = String::with_capacity(t.len());
    let mut i = 0;
    while i < c.len() {
        let (x, sig) = (c[i], c.get(i + 1).copied());
        match x {
            'h' if i == 0 || c[i - 1] != 'c' => {}
            'z' => s.push('s'),
            'c' if matches!(sig, Some('e' | 'i')) => s.push('s'),
            'v' => s.push('b'),
            'l' if sig == Some('l') => {
                s.push('y');
                i += 1;
            }
            'k' => s.push('q'),
            x => s.push(x),
        }
        i += 1;
    }
    s
}

/// Como [`sonido`], y además «karo» es «caro», «kual» es «cual», «comfianza» es «confianza» y «siii» es «si». Es otra porque de [`sonido`]
/// depende lo que ya aprendió la red neuronal.
pub(crate) fn como_suena(t: &str) -> String {
    let c: Vec<char> = t.chars().collect();
    let suave = |x: Option<&char>| matches!(x, Some('e' | 'i'));
    let mut s = String::with_capacity(t.len());
    let mut i = 0;
    while i < c.len() {
        let (x, sig, otro) = (c[i], c.get(i + 1), c.get(i + 2));
        match (x, sig) {
            ('c', Some('h')) => {
                s.push_str("ch");
                i += 1;
            }
            ('h', _) => {}
            ('z', _) => s.push('s'),
            ('c', _) if suave(sig) => s.push('s'),
            ('q', Some('u')) if suave(otro) => {
                s.push('q');
                i += 1;
            }
            ('c' | 'k', _) => s.push('q'),
            ('g', Some('u')) if suave(otro) => {
                s.push('g');
                i += 1;
            }
            ('g', _) if suave(sig) => s.push('j'),
            ('v', _) => s.push('b'),
            ('l', Some('l')) => {
                s.push('y');
                i += 1;
            }
            ('m', Some('f' | 'v' | 'b' | 'p')) => s.push('n'),
            ('a' | 'e' | 'i' | 'o' | 'u', _) if s.ends_with(x) => {}
            _ => s.push(x),
        }
        i += 1;
    }
    s
}

/// [`sonido`] aplicado a las letras de un patrón, sin tocar sus `\b`, `\w`, `\d` ni lo que va entre corchetes.
fn patron_sonido(p: &str) -> String {
    patron_como(p, sonido)
}

pub(crate) fn patron_como(p: &str, sonido: fn(&str) -> String) -> String {
    let c: Vec<char> = p.chars().collect();
    let (mut s, mut letras, mut i, mut corchete) = (String::new(), String::new(), 0, false);
    let soltar = |s: &mut String, l: &mut String| {
        s.push_str(&sonido(l));
        l.clear();
    };
    while i < c.len() {
        let x = c[i];
        if corchete {
            s.push(x);
            if x == ']' {
                corchete = false;
            }
        } else if x == '\\' {
            soltar(&mut s, &mut letras);
            s.push(x);
            if let Some(n) = c.get(i + 1) {
                s.push(*n);
                i += 1;
            }
        } else if x == '[' {
            soltar(&mut s, &mut letras);
            s.push(x);
            corchete = true;
        } else if x.is_ascii_lowercase() {
            letras.push(x);
        } else {
            soltar(&mut s, &mut letras);
            s.push(x);
        }
        i += 1;
    }
    soltar(&mut s, &mut letras);
    s
}
static BIENVENIDA: LazyLock<Regex> =
    LazyLock::new(|| patron(r"^gracias por (comunicar(te|se)|contactar(nos|te|se)|escribirnos|ponerte en contacto|(tu|su) mensaje)\b"));
static DESPEDIDA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(hasta (luego|manana|pronto)|gracias por (la |el |su |tu |toda la )?(informacion|info|catalogo|fotos?|videos?|ayuda))\b"));
static TIENE_PAPELES: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(tienen?|tienes|hay) (ya )?(todos |todo )?(los |sus )?(papeles|documentos)\b"));
static SIGUE_BUSCANDO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b((si|todavia|aun|sigo|claro)\b.{0,25}\bbuscando|si\b.{0,12}\bbusco)\b"));
static NO_BUSCA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(no|deje de) (.{0,12})?busc"));
static AHORA_NO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b((por|de|en) (el |este |lo )?(ahora|momento|pronto) (ya )?no|(ahorita|ahora) no) gracias\b"));
static DIRECCION_DEL_CARRO: LazyLock<Regex> = LazyLock::new(|| patron(r"\bdireccion (es |esta |la tiene )?(hidraulica|electrica|asistida|mecanica|dura|suave)\b"));
/// «Veo las fotos», «ya reviso las fotos».
static VERA_LAS_FOTOS: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(veo|vere|reviso|revisare|miro|mirare|voy a (ver|revisar|mirar)) (bien |con calma )?(las|los|sus|todas las|todos los|esas|esos) (fotos|videos|carros|autos|vehiculos|modelos)\b"));
/// «¿Qué motor tiene?» pide el cilindraje; «¿cómo está el motor?», cómo está.
static QUE_MOTOR: LazyLock<Regex> = LazyLock::new(|| patron(r"\b((de )?que motor( es| tiene| trae| lleva| seria)?|cual es el motor|motor de cuanto\w*|(el |su )?motor (es|sera) (de |un )?[0-9]([.,][0-9])?)\b"));
static ALGO_ASI: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(algo|alguno|alguna) (que sea )?(automatic[oa]|manual|a? ?diesel)\b"));
static POR_QUE_BARATO: LazyLock<Regex> = LazyLock::new(|| patron(r"\bpor ?que .{0,15}(tan|asi de) (barat|economic|bajo)"));
/// «¿Me lo traen a la casa para verlo?»: se le dice dónde está, no se le agenda.
static TRAERLO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(traer|llevar|traen|llevan)\w*\b.*"));
/// «¿Dónde se puede ver?» pregunta el lugar; no dice todavía que venga.
static DONDE_VERLO: LazyLock<Regex> = LazyLock::new(|| patron(r"\bdonde (se |lo |la |los |las |les |le )*(puede[ns]?|puedo|podemos|podria|podriamos) \w+"));
static CON_SIGNO: LazyLock<Regex> = LazyLock::new(|| patron(r"\$ ?\d"));
static NO_GRACIAS: LazyLock<Regex> = LazyLock::new(|| patron(r"^(ya )?no (muchas )?gracias$"));
/// «Le doy 3000 km» o «en 3000 cuotas» no es una oferta de dinero.
static NO_ES_OFERTA: LazyLock<Regex> = LazyLock::new(|| patron(r"^ ?(km|cuotas)"));

/// Letras que se miran de un mensaje. Nadie necesita más para decir qué quiere, y uno enorme frenaría a los demás.
const LARGO: usize = 2000;

/// Minúsculas, sin tildes, con espacios simples y las cifras en números. Solo del principio, si es enorme.
pub fn normalizar(texto: &str) -> String {
    let mut s = String::with_capacity(texto.len());
    for c in texto.chars().take(LARGO).flat_map(char::to_lowercase).nfd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)) {
        if !c.is_whitespace() {
            s.push(c);
        } else if !s.ends_with(' ') {
            s.push(' ');
        }
    }
    cifras::con_numeros(&abreviaturas(&s))
}

/// Las abreviaturas sueltas del chat, escritas enteras: «q tal» → «que tal», «gracias x la info» → «gracias por la info».
fn abreviaturas(s: &str) -> String {
    let mut v = Vec::new();
    for p in s.split(' ') {
        let fin = p.trim_end_matches(|c: char| !c.is_alphanumeric());
        let resto = &p[fin.len()..];
        let entera = match fin {
            "q" | "k" | "ke" | "qe" => "que",
            "x" => "por",
            "d" => "de",
            "xq" | "pq" | "xk" => "porque",
            "xfa" | "porfa" | "plis" | "pls" | "porfavor" | "porfavorcito" | "profavor" => "por favor",
            "tb" | "tmb" | "tbn" => "tambien",
            "dnd" => "donde",
            "ud" => "usted",
            "uds" => "ustedes",
            "info" => "informacion",
            "bn" => "bien",
            "asta" => "hasta",
            "porq" | "porqe" | "xque" | "porke" => "porque",
            "mnn" | "mna" | "mnana" | "manna" | "maniana" => "manana",
            "oi" | "oy" | "hoi" => "hoy",
            "voi" | "boi" => "voy",
            "ubi" | "ubic" => "ubicacion",
            "uste" => "usted",
            "boy" => "voy",
            "kiero" => "quiero",
            "kiere" => "quiere",
            "msj" => "mensaje",
            otra => otra,
        };
        // «Descuentito», «papelitos»: la palabra entera, si es de las que se entienden.
        let suelta = habla::entera(entera);
        let entera = suelta.as_deref().unwrap_or(entera);
        v.push(format!("{entera}{resto}"));
    }
    v.join(" ")
}

/// Sin las palabras de trato del principio y del final («amigo», «por favor», «mi hermano»): «amigo ya estoy afuera por
/// favor» → «ya estoy afuera». Recibe el texto normalizado.
pub fn sin_trato(t: &str) -> String {
    const TRATO: [&str; 14] = [
        "amigo", "amiga", "amigazo", "mi", "por favor", "favor", "veci", "vecino", "jefe", "hermano", "bro", "pana", "estimado", "senor",
    ];
    let mut t = t.trim_matches(|c: char| c.is_whitespace() || c == ',').to_owned();
    loop {
        let antes = t.len();
        for p in TRATO {
            if let Some(r) = t.strip_prefix(p).filter(|r| r.is_empty() || r.starts_with([' ', ','])) {
                t = r.trim_start_matches([' ', ',']).to_owned();
            }
            if let Some(r) = t.strip_suffix(p).filter(|r| r.is_empty() || r.ends_with([' ', ','])) {
                t = r.trim_end_matches([' ', ',']).to_owned();
            }
        }
        if t.len() == antes {
            return t;
        }
    }
}

/// Solo letras, cifras y `$`: así se comparan dos frases sin importar signos ni emojis.
pub fn limpiar(texto: &str) -> String {
    let mut s = String::new();
    for c in normalizar(texto).chars() {
        match c {
            'a'..='z' | '0'..='9' | '$' => s.push(c),
            '👍' | '👌' | '✅' | '🤝' => s.push_str(" ok "),
            '🙏' => s.push_str(" gracias "),
            _ => s.push(' '),
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn es_emoji(c: char) -> bool {
    matches!(c, '\u{1F000}'..='\u{1FAFF}' | '\u{2600}'..='\u{27BF}' | '\u{2B00}'..='\u{2BFF}')
}

fn sociales(texto: &str) -> Vec<Intencion> {
    let limpio = sin_trato(&limpiar(texto));
    if limpio.is_empty() {
        // «Por favor», y nada más: insiste en lo que ya pidió, o acepta.
        if normalizar(texto).contains("favor") {
            return vec![Intencion::Si];
        }
        // Solo emojis: no hay frase que entender.
        return if texto.chars().any(es_emoji) { vec![Intencion::Cortesia] } else { vec![] };
    }
    let leer = |texto: &str, formulas: &[(Option<Intencion>, Regex)]| {
        let (mut resto, mut vistas) = (texto, vec![]);
        while !resto.is_empty() {
            let (i, fin) = formulas.iter().find_map(|(i, r)| r.find(resto).map(|m| (*i, m.end())))?;
            agregar(&mut vistas, i);
            resto = resto[fin..].trim_start();
        }
        Some(vistas)
    };
    leer(&limpio, &FORMULAS).or_else(|| leer(&sonido(&limpio), &FORMULAS_SON)).unwrap_or_default()
}

fn agregar(v: &mut Vec<Intencion>, nuevas: impl IntoIterator<Item = Intencion>) {
    for i in nuevas {
        if !v.contains(&i) {
            v.push(i);
        }
    }
}

static YA_COMPRO: LazyLock<Regex> = LazyLock::new(|| {
    patron(r"\b(ya (me |lo |la )?(compre|consegui|adquiri|compramos|conseguimos)|(me |lo |la )?compre (ya|en otr[oa] (lado|parte|patio|lugar|sitio)))\b")
});

static TIENE_UNO: LazyLock<Regex> = LazyLock::new(|| {
    patron(r"\b(yo )?(tengo|poseo|tenemos|cuento con) (un|una|mi) (carr(o|ito)|auto|vehiculo|moto|motito|camioneta|furgoneta|jeep)\b")
});
static NO_LO_TIENE: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(no tengo|tengo (un|una) .{0,25}(duda|pregunta|en mente|visto|presupuesto|interes)|(que|si|ya que) tengo)\b"));

/// «Tengo un carro 2010», «yo tengo una moto»: tiene el suyo, aunque no diga para qué lo cuenta. Sirve para venderlo o para el
/// cambio.
pub fn tiene_uno(texto: &str) -> bool {
    let t = normalizar(texto);
    TIENE_UNO.is_match(&t) && !NO_LO_TIENE.is_match(&t) && !texto.contains('?')
}

static COMPRAN: LazyLock<Regex> = LazyLock::new(|| {
    patron(r"\b((ustedes|usted|uds) (tambien )?(compra|compran)|(me |nos )(compran|compra|comprarian?|comprarias) (el|la|mi|un|una)|(tambien )?compran (carros?|autos?|vehiculos?|motos?|usados?|camionetas?))\b|\btambien compran\b")
});

static APARTAR: LazyLock<Regex> = LazyLock::new(|| {
    patron(r"\b((me |te |se )?l[oa]s? (separa|aparta|guarda|reserva)n?s?|(separ|apart|guard|reserv)(e|a|ar|en)(me|melo|mela|lo|la|selo|sela)|reservar(lo|la)?|(una |la )?reserva(cion)?|separar(lo|la)?|apartar(lo|la)?|abono|anticipo|(dejar|dejo|doy) (algo|una parte|un adelanto|una sena))\b")
});

static SE_RIE: LazyLock<Regex> = LazyLock::new(|| patron(r"^((a?(ja|je|ji|jo){2,}[jaeio]*|xd+|lol)[ .,!]*)+$"));

/// «Jajaja», y nada más: no pide respuesta.
pub fn solo_se_rie(texto: &str) -> bool {
    SE_RIE.is_match(normalizar(texto).trim())
}

/// «¿Me lo separa?», «¿con cuánto lo reservo?»: quiere que no se lo vendan a otro.
pub fn quiere_apartarlo(texto: &str) -> bool {
    let t = normalizar(texto);
    APARTAR.is_match(&t) && !["reserva de dominio", "sin compromiso"].iter().any(|x| t.contains(x))
}

/// «¿Ustedes también compran?», «¿me compran mi carro?»: pregunta si se lo compran, no que se lo vendan.
pub fn pregunta_si_compran(texto: &str) -> bool {
    COMPRAN.is_match(&normalizar(texto))
}

static NO_MAS: LazyLock<Regex> = LazyLock::new(|| {
    patron(r"\b(dej[ea](n|me)? de (escribir|molestar|mandar|enviar)\w*|no (me )?(escriba|escribas|escriban|moleste|molestes|molesten|mande|mandes|manden|envie|envies|envien) (mas|mensajes?|nada)|no me (escriba|escribas|moleste|molestes)|ya no (me )?(envi|mand|escrib)\w+ (mas|mensajes?|nada mas)|^ ?no (moleste|molestes|molesten)|(borre|elimine|quite|saque)(me|n|s)? (mi numero|de (la|su|tu) lista)|(lo |te |los )(voy a )?(reporto|reportar|bloqueo|bloquear))\b")
});

/// «Deje de escribirme», «quíteme de su lista»: no se le escribe nunca más.
pub fn no_quiere_mas(textos: &[&str]) -> bool {
    NO_MAS.is_match(&normalizar(&textos.join(" ")))
}

/// «Ya compré, gracias», «ya conseguí en otro lado»: no busca más. Si además pregunta o pide algo, no cuenta.
pub fn ya_compro(textos: &[&str]) -> bool {
    // «¿Cómo está? Ya compré, gracias»: saludar no es preguntar.
    static SALUDA: LazyLock<Regex> = LazyLock::new(|| patron(r"^[^a-z]*((hola|buen\w*|dias|tardes|noches|senor\w*|amigo|estimado|que|y) ?,? ?)*(como (esta|estan|estas|le va|te va|les va|ha estado|has estado|se encuentra)|que tal|que dice|que fue)\b.{0,24}\?$"));
    let junto = textos.join(" ");
    let pregunta = junto.split_inclusive('?').any(|o| o.ends_with('?') && !SALUDA.is_match(&normalizar(o)));
    !pregunta && YA_COMPRO.is_match(&normalizar(&junto)) && detectar_juntos(textos).iter().all(|i| *i == Intencion::Descarte || i.es_social())
}

/// Lo ya entendido: para decidir una respuesta se relee la misma conversación muchas veces. Vive solo en memoria.
static ENTENDIDOS: LazyLock<Mutex<HashMap<String, Vec<Intencion>>>> = LazyLock::new(Mutex::default);
const RECORDAR: usize = 4096;

/// Intenciones de un mensaje suelto.
pub fn detectar(texto: &str) -> Vec<Intencion> {
    if let Some(v) = ENTENDIDOS.lock().unwrap_or_else(PoisonError::into_inner).get(texto) {
        return v.clone();
    }
    let v = entender(texto);
    let mut m = ENTENDIDOS.lock().unwrap_or_else(PoisonError::into_inner);
    if m.len() >= RECORDAR {
        m.clear();
    }
    if texto.len() <= LARGO {
        m.insert(texto.to_owned(), v.clone());
    }
    v
}

fn entender(texto: &str) -> Vec<Intencion> {
    let t = normalizar(texto);
    // La bienvenida automática del WhatsApp de otro negocio: aunque nombre los precios, no pregunta nada.
    if BIENVENIDA.is_match(&t) && !texto.contains('?') {
        return vec![Intencion::Cortesia];
    }
    // «Hasta luego» es una despedida, no «luego le aviso»; «gracias por toda la información» no la pide.
    let sin_despedida = DESPEDIDA.replace_all(&t, " ");
    let suena = sonido(&sin_despedida);
    let mut v: Vec<Intencion> = vec![];
    // Una intención puede tener varias reglas: cuenta una vez.
    let halladas = REGLAS
        .iter()
        .zip(REGLAS_SON.iter())
        .filter(|((i, r), (_, son))| match i {
            Intencion::Oferta => {
                r.find_iter(&sin_despedida).any(|m| !NO_ES_OFERTA.is_match(&sin_despedida[m.end()..]))
            }
            _ => r.is_match(&sin_despedida) || son.is_match(&suena),
        })
        .map(|((i, _), _)| *i);
    agregar(&mut v, halladas);
    // «¿Tiene los papeles?» y «¿por qué tan barato?» no preguntan si está ni piden uno económico.
    if v.contains(&Intencion::Papeles) && TIENE_PAPELES.is_match(&t) {
        v.retain(|i| *i != Intencion::Disponible);
    }
    // «Sí, todavía estoy buscando, ya le reviso»: lo que importa es que sigue buscando.
    if SIGUE_BUSCANDO.is_match(&t) && !NO_BUSCA.is_match(&t) {
        v.retain(|i| *i != Intencion::Despues);
        if v.is_empty() {
            v.push(Intencion::Interes);
        }
    }
    if ASUNTOS.iter().any(|(_, r)| r.is_match(&sin_despedida)) {
        v.push(Intencion::Dato);
    }
    // «¿Aceptan tarjeta de crédito?» pregunta cómo se paga: el crédito con la casa es otra cosa.
    if v.contains(&Intencion::Credito) && v.contains(&Intencion::Contado) && vendedor::difiere(texto) {
        let sin = ["tarjetas de credito", "tarjeta de credito", "cuotas", "meses", "a plazos"].iter().fold(t.clone(), |t, x| t.replace(x, "tarjeta"));
        if !REGLAS.iter().any(|(i, r)| *i == Intencion::Credito && r.is_match(&sin)) {
            v.retain(|i| *i != Intencion::Credito);
        }
    }
    // «¿Se puede matricular a mi nombre?» pregunta por el traspaso, no cuánto debe.
    if v.contains(&Intencion::Deuda) && t.contains("a mi nombre") {
        v.retain(|i| *i != Intencion::Deuda);
        agregar(&mut v, std::iter::once(Intencion::Papeles));
    }
    // «¿Cuánto gasta de gasolina?» no pregunta si es a gasolina.
    if v.contains(&Intencion::Dato) && matches!(asunto(texto), Some("consumo" | "frenos")) {
        v.retain(|i| *i != Intencion::Tecnico);
    }
    // «¿Cuántos dueños ha tenido?» no pregunta por los papeles.
    if v.contains(&Intencion::Papeles) && asunto(texto) == Some("duenos") {
        v.retain(|i| *i != Intencion::Papeles);
    }
    // «Que salga del trabajo reviso las fotos»: ya las tiene, no las pide.
    if v.contains(&Intencion::Despues) && VERA_LAS_FOTOS.is_match(&t) {
        v.retain(|i| *i != Intencion::Fotos);
    }
    // «¿Este auto es ex taxi?» pregunta eso, no si sigue en venta.
    if v.contains(&Intencion::Dato) {
        let del_timon = DIRECCION_DEL_CARRO.is_match(&t);
        v.retain(|i| !matches!(i, Intencion::Tipo | Intencion::Estado) && !(del_timon && *i == Intencion::Ubicacion));
    }
    // «Por ahora no, gracias» deja la puerta abierta: no es un «no me interesa».
    if AHORA_NO.is_match(&t) {
        v.retain(|i| *i != Intencion::Descarte);
    }
    // «Cojen otros vehículos por pago?» no pide ver otros.
    if v.contains(&Intencion::Cambio) && !t.contains("catalogo") && !t.contains("que tiene") {
        v.retain(|i| *i != Intencion::Catalogo);
    }
    if ALGO_ASI.is_match(&t) {
        v.retain(|i| *i != Intencion::Tecnico);
    }
    if QUE_MOTOR.is_match(&t) {
        let sin = QUE_MOTOR.replace_all(&sin_despedida, " ");
        let como_esta = REGLAS.iter().any(|(i, r)| *i == Intencion::Estado && r.is_match(&sin));
        v.retain(|i| *i != Intencion::Estado || como_esta);
        agregar(&mut v, std::iter::once(Intencion::Tecnico));
    }
    if POR_QUE_BARATO.is_match(&t) {
        v.retain(|i| !matches!(i, Intencion::Tipo | Intencion::Catalogo | Intencion::Presupuesto));
    }
    if v.contains(&Intencion::Visita) && v.contains(&Intencion::Ubicacion) {
        let sin_donde = DONDE_VERLO.replace_all(&sin_despedida, " ");
        let sin_donde = TRAERLO.replace_all(&sin_donde, " ");
        let viene = REGLAS.iter().any(|(i, r)| *i == Intencion::Visita && r.is_match(&sin_donde));
        v.retain(|i| *i != Intencion::Visita || viene);
    }
    if presupuesto(&t).is_some() {
        v.push(Intencion::Presupuesto);
    }
    // «Tengo $3000» o «le doy $3000» llevan una cifra, pero no preguntan el precio.
    if v.contains(&Intencion::Presupuesto) || v.contains(&Intencion::Oferta) {
        let sin_cifras = CON_SIGNO.replace_all(&sin_despedida, " ");
        let pregunta = REGLAS.iter().any(|(i, r)| *i == Intencion::Precio && r.is_match(&sin_cifras));
        v.retain(|i| *i != Intencion::Precio || pregunta);
    }
    if v.is_empty() { sociales(texto) } else { v }
}

/// Intenciones de varios mensajes seguidos, leídos como uno solo: «cuánto» + «cuesta?».
pub fn detectar_juntos(textos: &[&str]) -> Vec<Intencion> {
    if let [uno] = textos {
        return detectar(uno);
    }
    let mut v = vec![];
    for t in textos {
        agregar(&mut v, detectar(t));
    }
    let junto = textos.join(" ");
    // «No» + «me interesa la otra» no es un descarte: al unir solo se acepta «no» + «gracias».
    let descarta = NO_GRACIAS.is_match(&limpiar(&junto));
    agregar(&mut v, detectar(&junto).into_iter().filter(|i| *i != Intencion::Descarte || descarta));
    if v.contains(&Intencion::Descarte) {
        v.retain(|i| *i != Intencion::No);
    }
    if v.iter().any(|i| !i.es_social()) {
        v.retain(|i| !i.es_social());
    }
    v
}
