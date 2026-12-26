//! Qué pide un cliente en su mensaje. Solo lee texto: no usa IA, no guarda y no envía nada.
//!
//! Ante la duda no dice nada: entender mal es peor que dejar el mensaje para una persona.

pub mod campos;
mod cifras;
pub mod cuando;
pub mod habla;
pub mod lugares;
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
pub use regex::{Captures, Regex};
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

/// «Ya voy a ver», «voy a revisar».
static VOY_A_MIRAR: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(ya |ahorita |ahora )?(voy|vamos) a[ .]+(de )?(ver|revisar|mirar|chequear|analizar|pensar|leer)\b"));
/// Lo mismo, y nada más: ni qué día ni cuál carro. «El sábado voy a ver el Corsa» sí es una visita.
static SOLO_A_MIRAR: LazyLock<Regex> = LazyLock::new(|| {
    patron(
        r"^[^a-z0-9]*((ya|ok|okey|listo|bueno|dale|si|claro|gracias|amigo|ahorita|ahora|primero|entonces|igual|yo|por favor|le|les|te|los|las|lo|la|estimado|mi|pana|bro|nano)[ ,.]+)*((voy|vamos) a[ .]*(de )?(ver|revisar|mirar|chequear|analizar|leer)( (las|los|la|el|sus|tus|esas|esos|todas|todos|todas las|todos los) (fotos?|fotitos|videos?|catalogo|lista|pdf|informacion|carr\w*|autos?|modelos?|precios?))?|(dejeme|dejame|deje|deja) (ver|revisar|mirar|analizar|pensar))( (bien|con calma|tranquilo|ahorita|ahora|un rato|un ratito|nomas|primero))?([ ,.]*y (le|te|ya le|ya te) (aviso|digo|escribo|confirmo|cuento|comento))?[^a-z0-9]*$",
    )
});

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
/// «¿El compresor está bueno o dañado?», «¿el aire enfría?»: pregunta por el aire, no cómo está el carro.
static DEL_AIRE: LazyLock<Regex> = LazyLock::new(|| {
    patron(
        r"\b(compresor( del? aire)?( acondicionado)?|(aire|a/c)( acondicionado)? (esta|funciona|sirve|enfria|vale)|(funciona|sirve|enfria|vale)( bien)? (el |su )?aire( acondicionado)?)( (esta|es|si|le|funciona|sirve|enfria|vale))*( (bien|buen[oa]|mal[oa]?|danad[oa]))*( o (no|esta|buen[oa]|mal[oa]|danad[oa])\b)*\b",
    )
});
static ESTA_BUENO: LazyLock<Regex> = LazyLock::new(|| patron(r"\besta (bien|buen[oa]|mal[oa]?|danad[oa])\b"));
/// «¿Y si se daña?», «si me sale con fallas me devuelven la plata?»: pregunta por la garantía, no cómo está hoy.
static SI_SE_DANA: LazyLock<Regex> = LazyLock::new(|| {
    patron(
        r"\bsi (despues |luego |ya |de repente |al (rato|mes|ano) |en el camino )*((el (motor|carro|carrito|auto|vehiculo)|la (caja|moto|camioneta)) )?(((se|me|le|nos) )+(dan[ae]|danara|malogr[ae]|descompon[ea]|fund[ae]|fall[ae]|fallara)|(me |le |nos )?((sale|salga|saliera|resulta|viene)( despues| luego)*( con)?( algun[ao]?| un[ao]?| much[ao]s| el motor| la caja)*( mal[oa]?| fallad[oa]| danad[oa]| fallas?| problemas?| danos?| defectos?| desperfectos?)|(da|diera|presenta)( algun[ao]?| un[ao]?| much[ao]s)?( fallas?| problemas?| danos?| defectos?| desperfectos?)))( (en )?(el|la) (motor|caja|carro|carrito|auto|vehiculo|moto|camioneta))?( despues| luego| al (rato|mes|ano)| en el camino)*\b",
    )
});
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
    for c in texto.chars().take(LARGO).flat_map(char::to_lowercase).nfd().filter(|c| !('\u{300}'..='\u{36f}').contains(c) && *c != EL_SUYO) {
        if !c.is_whitespace() {
            s.push(c);
        } else if !s.ends_with(' ') {
            s.push(' ');
        }
    }
    cifras::con_numeros(&abreviaturas(&s))
}

/// Escrita con «k» donde va «c» o «qu». `None`: no lleva, o es una marca o una medida.
fn con_c(p: &str) -> Option<String> {
    const SE_QUEDAN: [&str; 17] = ["kia", "kawasaki", "kwid", "kangoo", "kicks", "koleos", "karry", "kona", "kadett", "komatsu", "kenworth", "korando", "karoq", "kodiaq", "kids", "kymco", "keeway"];
    if p.len() < 4 || !p.contains('k') || SE_QUEDAN.contains(&p) || p.starts_with("kil") || p.contains("ck") || p.contains("tik") || !p.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    // «Spark», «truck», «pickup», «bank»: solo cuando detrás va una vocal, una r o una l.
    let l: Vec<char> = p.chars().collect();
    let mut s = String::with_capacity(p.len() + 2);
    for (i, c) in l.iter().enumerate() {
        match (c, l.get(i + 1)) {
            ('k', Some('e' | 'i')) => s.push_str("qu"),
            ('k', Some('a' | 'o' | 'u' | 'r' | 'l')) => s.push('c'),
            _ => s.push(*c),
        }
    }
    // Solo si queda una palabra que se conoce: «Kevin» y «Karla» son nombres.
    (s != p && (habla::conocida(&s) || s.strip_suffix('s').is_some_and(habla::conocida))).then_some(s)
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
            "dnd" | "onde" | "aonde" | "adonde" => "donde",
            "keda" => "queda",
            "kedan" => "quedan",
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
            "varato" | "varat" => "barato",
            "varatos" => "baratos",
            "varata" => "barata",
            "karro" | "karito" => "carro",
            "karrito" => "carrito",
            "karros" | "karritos" => "carros",
            "presio" => "precio",
            "canbio" => "cambio",
            "canbian" => "cambian",
            "conpra" => "compra",
            "conpran" => "compran",
            "tanbien" => "tambien",
            "asepta" | "asecta" => "acepta",
            "aseptan" => "aceptan",
            "resibe" | "resive" | "recive" => "recibe",
            "resiben" | "resiven" | "reciven" => "reciben",
            "nesesito" | "nesecito" | "necesito" => "necesito",
            "ase" => "hace",
            "asen" => "hacen",
            "kuanto" | "quanto" | "cuant" => "cuanto",
            "grasias" => "gracias",
            "saver" => "saber",
            "tdvia" | "todabia" | "todvia" => "todavia",
            "vusco" => "busco",
            "msj" => "mensaje",
            otra => otra,
        };
        // «Kredito», «karro», «akepta»: la k por la c. «Kia», «km», «kawasaki» y las demás marcas se quedan.
        let con_c = con_c(entera);
        let entera = con_c.as_deref().unwrap_or(entera);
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
static NO_LE_GUSTA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(no|nada|tampoco|ninguno|ninguna) (me |nos )?(gust|encant|agrad|llam)\w*|\bno (esta|se ve|es) (muy |tan )?(bonit|lind|chever|bacan)\w*"));
static NO_LO_TIENE: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(no tengo|tengo (un|una) .{0,25}(duda|pregunta|en mente|visto|presupuesto|interes)|(que|si|ya que) tengo)\b"));

/// Se le quitó el nombre a su vehículo, pero lo dijo: no hay que volver a pedírselo. No se ve ni cuenta al leer.
pub const EL_SUYO: char = '\u{2063}';

/// «Tengo un Chevrolet Aveo 2009» → «Tengo un carro 2009»; «cambio mi Corsa por el Captiva» → «cambio mi carro por el Captiva». El que nombra es el suyo: dicho así, ningún
/// camino lo confunde con uno de los que se venden. A quien contó que tiene un Aveo se le contestaba «sí, tengo estos» con todos los Chevrolet (quinta tanda del simulacro,
/// 24-dic). `contesta`: se le acaban de pedir los datos del suyo («es un Aveo 2009»).
pub fn el_suyo_sin_nombre(texto: &str, contesta: bool) -> Option<String> {
    const TIENE: [&str; 3] = ["tengo", "poseo", "tenemos"];
    const ENTREGA: [&str; 12] = ["doy", "daria", "entrego", "entregaria", "cambio", "cambiaria", "cambiar", "vendo", "vender", "pongo", "permuto", "cruzo"];
    const PAGAN: [&str; 12] = ["dan", "darian", "da", "daria", "pagan", "pagarian", "reconocen", "ofrecen", "cogen", "cojen", "darias", "reconoceria"];
    const UNO: [&str; 3] = ["un", "una", "mi"];
    const CUALQUIERA: [&str; 5] = ["un", "una", "mi", "el", "la"];
    const CORTA: [&str; 34] = [
        "lo", "la", "y", "o", "para", "por", "que", "del", "de", "ano", "modelo", "con", "a", "en", "se", "me", "le", "pero", "si", "cuanto", "como", "esta", "es", "al", "mas", "full", "matriculado", "matriculada", "vale", "color", "negro", "rojo",
        "blanco", "tiene",
    ];
    const MOTOS: [&str; 14] = ["yamaha", "bajaj", "tvs", "ktm", "kawasaki", "pulsar", "haojue", "shineray", "daytona", "gixxer", "apache", "dominar", "benelli", "keeway"];
    let t = normalizar(texto);
    if texto.len() > 600 || (!contesta && NO_LO_TIENE.is_match(&t)) {
        return None;
    }
    let p: Vec<&str> = texto.split_whitespace().collect();
    let n: Vec<String> = p.iter().map(|x| normalizar(x).trim_matches(|c: char| !c.is_alphanumeric()).to_owned()).collect();
    let es = |i: usize, v: &[&str]| n.get(i).is_some_and(|x| v.contains(&x.as_str()));
    let anio = |x: &str| x.len() == 4 && x.parse::<u32>().is_ok_and(|a| (1950..=2040).contains(&a));
    // Contesta a «mándame fotos, el año…» sin preguntar nada: «un Aveo 2009», «es una Pulsar».
    let cuenta = contesta && !texto.contains('?') && (n.iter().any(|x| anio(x)) || es(0, &["es", "un", "una", "tengo", "seria"])) && !es(0, &["el", "la"]) && !n.iter().any(|x| matches!(x.as_str(), "quiero" | "busco" | "gusta" | "interesa" | "precio" | "cuanto"));
    // «Necesito vender mi carro, es un Sail 2014»: el que dice es el que vende.
    let vende = n.iter().any(|x| matches!(x.as_str(), "vender" | "vendo" | "venderlo" | "venderla")) || n.windows(2).any(|w| w[0] == "mi" && ["carro", "auto", "moto", "camioneta", "vehiculo", "carrito"].contains(&w[1].as_str()));
    let empieza = (0..p.len()).filter_map(|i| {
        if vende && es(i, &["es", "seria"]) && es(i + 1, &UNO) || es(i, &TIENE) && es(i + 1, &UNO) || es(i, &ENTREGA) && es(i + 1, &CUALQUIERA) {
            Some(i + 2)
        } else if es(i, &PAGAN) && es(i + 1, &["por"]) && es(i + 2, &CUALQUIERA) {
            Some(i + 3)
        } else if es(i, &["mi"]) {
            Some(i + 1)
        } else if cuenta && i == 0 {
            (0..p.len().min(4)).find(|j| !es(*j, &["es", "seria", "son", "un", "una", "mi", "tengo", "si", "bueno", "pues", "ya", "ok", "claro"]))
        } else {
            None
        }
    });
    for desde in empieza {
        let mut hasta = desde;
        while hasta < p.len() && hasta - desde < 5 && !n[hasta].is_empty() && !anio(&n[hasta]) && !CORTA.contains(&n[hasta].as_str()) {
            hasta += 1;
            if p[hasta - 1].ends_with([',', '.', ';', '?', '!', ':']) {
                break;
            }
        }
        // La marca o el modelo tienen que ir enseguida: «mi hermano quiere un Corsa» no es el suyo.
        if hasta == desde || modelos::modelo(&p[desde..hasta.min(desde + 2)].join(" ")).is_none() {
            continue;
        }
        let grupo = n[desde..hasta].join(" ");
        let una = desde > 0 && es(desde - 1, &["una", "la"]);
        let cilindraje = una && n[desde..hasta].iter().any(|x| x.parse::<u32>().is_ok_and(|c| (90..=1300).contains(&c)));
        let es_moto = MOTOS.iter().any(|m| grupo.split(' ').any(|g| g == *m)) || cilindraje;
        let nombre = if es_moto { "moto" } else if una { "camioneta" } else { "carro" };
        let signo: String = p[hasta - 1].chars().rev().take_while(|c| !c.is_alphanumeric()).collect::<Vec<_>>().into_iter().rev().collect();
        let nuevo = p[..desde].iter().map(|x| (*x).to_owned()).chain([format!("{nombre}{signo}")]).chain(p[hasta..].iter().map(|x| (*x).to_owned())).collect::<Vec<_>>().join(" ");
        return Some(el_suyo_sin_nombre(&nuevo, false).unwrap_or(nuevo));
    }
    None
}

/// «Tengo un carro 2010», «yo tengo una moto»: tiene el suyo, aunque no diga para qué lo cuenta. Sirve para venderlo o para el
/// cambio.
pub fn tiene_uno(texto: &str) -> bool {
    let t = normalizar(texto);
    (TIENE_UNO.is_match(&t) || vende_antes(&t)) && !NO_LO_TIENE.is_match(&t) && !texto.contains('?')
}

/// «Primero tengo que vender el mío», «apenas venda mi carro»: tiene uno, y eso lo frena. Recibe el texto normalizado.
pub fn vende_antes(normalizado: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(tengo que|debo|necesito|me toca|me falta|primero|antes|cuando|apenas|hasta que|falta|estoy) (\w+ )?(vender|vendo|venda|vendiendo) (el mio|la mia|lo mio|mi \w+|el que tengo|la que tengo)\b|\b(vender|vendo|venda) (primero|antes) (el mio|la mia|mi \w+)\b"));
    R.is_match(normalizado)
}

/// «Una foto de usted», «una foto del patio»: quiere saber con quién trata. Recibe el texto normalizado.
pub fn foto_de_la_persona(normalizado: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(foto\w*|selfie|imagen)( \w+){0,2} (de usted|de ud|de ti|suya|tuya|suyas|tuyas|de su cara|de quien (atiende|vende)|del (dueno|vendedor|asesor|senor|patio|local|negocio|lugar))\b"));
    R.is_match(normalizado) && !["foto suya del", "fotos suyas del"].iter().any(|x| normalizado.contains(x))
}

static COMPRAN: LazyLock<Regex> = LazyLock::new(|| {
    patron(r"\b((ustedes|usted|uds) (tambien )?(compra|compran)|(me |nos )(compran|compra|comprarian?|comprarias) (el|la|mi|un|una)|(tambien )?compran (carros?|autos?|vehiculos?|motos?|usados?|camionetas?))\b|\btambien compran\b")
});

static APARTAR: LazyLock<Regex> = LazyLock::new(|| {
    patron(r"\b(para )?que no (me |se )?(lo |la )?vend[a-z]+\b|\b((me |te |se )?l[oa]s? (separa|aparta|guarda|reserva)n?s?|(separ|apart|guard|reserv)(e|a|ar|en)(me|melo|mela|lo|la|selo|sela)|reservar(lo|la)?|(una |la )?reserva(cion)?|separar(lo|la)?|apartar(lo|la)?|abono|anticipo|(dejar|dejo|doy) (algo|una parte|un adelanto|una sena))\b")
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
    // «Estoy viendo el live» cuenta de dónde viene; no se despide.
    if v.contains(&Intencion::Interes) && ["live", "en vivo", "tiktok", "tik tok", "transmision"].iter().any(|x| t.contains(x)) {
        v.retain(|i| *i != Intencion::Despues);
    }
    // «No me gusta ese»: lo contrario de que le interese.
    if v.contains(&Intencion::Interes) && NO_LE_GUSTA.is_match(&t) && !["me interesa", "interesad", "informacion"].iter().any(|x| t.contains(x)) {
        v.retain(|i| *i != Intencion::Interes);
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
    // «¿Cambia por una moto?»: la moto es la suya, no la que busca.
    static CAMBIA_POR: LazyLock<Regex> = LazyLock::new(|| patron(r"\bcambi\w+ (por|con|x) (un|una|mi|otr[oa])\b"));
    if v.contains(&Intencion::Cambio) && CAMBIA_POR.is_match(&t) {
        v.retain(|i| *i != Intencion::Tipo);
    }
    // «¿Aceptan carro como entrada?» ofrece el suyo; no pide crédito.
    if v.contains(&Intencion::Cambio) && t.contains("entrada") && !["cuota", "mensual", "plazo", "financ"].iter().any(|x| t.contains(x)) {
        v.retain(|i| *i != Intencion::Credito);
    }
    // «De contado, ¿cuánto el Forsa?» pregunta el precio, no cómo se paga.
    static DE_CONTADO_CUANTO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(de|al|en) (contado|efectivo)\b.{0,16}\b(cuanto|que precio|a como|precio)\b|\b(cuanto|precio|a como)\b.{0,24}\b(de|al|en) (contado|efectivo)\b"));
    if DE_CONTADO_CUANTO.is_match(&t) && !["tarjeta", "transfer", "credito", "forma"].iter().any(|x| t.contains(x)) {
        v.retain(|i| *i != Intencion::Contado);
        agregar(&mut v, std::iter::once(Intencion::Precio));
    }
    // «Caja de la Captiva», y nada más: si es manual o automática, no cómo está.
    static SU_CAJA: LazyLock<Regex> = LazyLock::new(|| patron(r"^ ?(y |que )?(la )?(caja|transmision)( (de|del|tiene|trae)( (la|el|ese|esa))?( \w+){0,3})?[ ?.]*$"));
    if SU_CAJA.is_match(&t) && !["buen", "mal", "falla", "original", "golpe"].iter().any(|x| t.contains(x)) {
        v.retain(|i| *i != Intencion::Estado);
        agregar(&mut v, std::iter::once(Intencion::Tecnico));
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
    // Si aparte pregunta cómo está el motor, eso también se contesta.
    for (r, es) in [(&*DEL_AIRE, Intencion::Tecnico), (&*SI_SE_DANA, Intencion::Garantia)] {
        if r.is_match(&t) {
            // «El compresor de los corsa está bueno»: lo que está bueno o no es el compresor, aunque haya palabras en medio.
            let sin = ESTA_BUENO.replace_all(&r.replace_all(&sin_despedida, " "), " ").into_owned();
            let aparte = |que: Intencion| REGLAS.iter().any(|(i, r)| *i == que && r.is_match(&sin));
            v.retain(|i| !matches!(i, Intencion::Estado | Intencion::Despues) || aparte(*i));
            agregar(&mut v, std::iter::once(es));
        }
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
    // «Ya voy a ver» es que va a mirar lo que se le mandó, no que viene (un cliente real, 24-dic).
    if v.contains(&Intencion::Visita) && VOY_A_MIRAR.is_match(&t) {
        let sin = VOY_A_MIRAR.replace_all(&sin_despedida, " ");
        let viene = REGLAS.iter().any(|(i, r)| *i == Intencion::Visita && r.is_match(&sin));
        v.retain(|i| *i != Intencion::Visita || viene);
    }
    if SOLO_A_MIRAR.is_match(&t) {
        v.retain(|i| !matches!(i, Intencion::Catalogo | Intencion::Fotos | Intencion::Tipo));
        agregar(&mut v, std::iter::once(Intencion::Despues));
    }
    // «Vivo en Manabí», «soy de Chone»: de otro cantón.
    if !v.contains(&Intencion::Viaje) && (lugares::dice_que_lejos(&t) || lugares::donde_vive(&t, None).is_some_and(|d| d.lugar.nivel <= lugares::Nivel::Canton && !(d.lugar.canton == "Quito" || d.lugar.nivel == lugares::Nivel::Provincia && d.lugar.provincia == "Pichincha"))) {
        v.push(Intencion::Viaje);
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

/// Lo escribió el WhatsApp automático de otro negocio: contestarle es hablar con una máquina.
pub fn es_automatico(texto: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(mensaje automatico|respuesta automatica|(te|le|lo|la|los) (atendera|atenderemos|responderemos|contactaremos)|nos pondremos en contacto|hemos (pasado|transferido) (la|tu|su) conversacion|nuestro horario de atencion)\b")
    });
    let t = normalizar(texto);
    !texto.contains('?') && (R.is_match(&t) || BIENVENIDA.is_match(&t))
}

/// «Ya voy a ver», «déjeme revisar», y nada más: va a mirar lo que se le mandó.
pub fn va_a_mirar(texto: &str) -> bool {
    SOLO_A_MIRAR.is_match(&normalizar(texto))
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
