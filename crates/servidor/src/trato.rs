//! Tratar de usted. Las frases están escritas de tú; a quien se le habla de usted se le cambian antes de mandarlas: «siempre con
//! respeto, el cliente nunca te ha dado esa confianza» (dueño, 22-dic). Lo que escribe una persona no se toca.

use orbita_datos::flujos::Linea;
use orbita_intenciones::normalizar;

/// De tú → de usted, palabra por palabra. Lo que no está aquí se queda igual.
#[rustfmt::skip]
const PALABRAS: &[(&str, &str)] = &[
    // Lo que hace el cliente.
    ("quieres", "quiere"), ("puedes", "puede"), ("podrías", "podría"), ("tienes", "tiene"), ("buscas", "busca"), ("necesitas", "necesita"), ("vienes", "viene"), ("sigues", "sigue"),
    ("estás", "está"), ("has", "ha"), ("andas", "anda"), ("prefieres", "prefiere"), ("animas", "anima"), ("visitas", "visita"), ("visitarías", "visitaría"), ("dices", "dice"),
    ("sabes", "sabe"), ("ves", "ve"), ("eres", "es"), ("vas", "va"), ("das", "da"), ("haces", "hace"), ("crees", "cree"), ("piensas", "piensa"), ("llevas", "lleva"), ("pagas", "paga"),
    ("compras", "compra"), ("vendes", "vende"), ("cambias", "cambia"), ("ofreces", "ofrece"), ("pides", "pide"), ("refieres", "refiere"), ("decides", "decide"), ("acuerdas", "acuerda"),
    ("matriculas", "matricula"), ("revisas", "revisa"), ("conversas", "conversa"), ("escoges", "escoge"), ("eliges", "elige"), ("miras", "mira"), ("esperas", "espera"), ("escribes", "escribe"),
    ("llegas", "llega"), ("pasas", "pasa"), ("traes", "trae"), ("deseas", "desea"), ("gustas", "gusta"), ("cuentas", "cuenta"), ("mandas", "manda"), ("envías", "envía"), ("confirmas", "confirma"), ("alcanzas", "alcanza"), ("avisas", "avisa"), ("preguntas", "pregunta"), ("repites", "repite"),
    ("querías", "quería"), ("buscabas", "buscaba"), ("tenías", "tenía"), ("estabas", "estaba"), ("querrías", "querría"), ("estarías", "estaría"), ("llevarías", "llevaría"), ("tendrías", "tendría"), ("vendrías", "vendría"), ("darías", "daría"),
    ("veas", "vea"), ("vengas", "venga"), ("puedas", "pueda"), ("quieras", "quiera"), ("tengas", "tenga"), ("llegues", "llegue"), ("pases", "pase"), ("pruebes", "pruebe"), ("escribas", "escriba"),
    ("decidas", "decida"), ("animes", "anime"), ("viajes", "viaje"), ("compres", "compre"), ("escojas", "escoja"), ("revises", "revise"), ("avises", "avise"), ("salgas", "salga"), ("sales", "sale"), ("coges", "coge"), ("mándamelas", "mándemelas"), ("difieres", "difiere"), ("tomas", "toma"), ("bajas", "baja"), ("pagaste", "pagó"), ("llegarías", "llegaría"), ("preocupes", "preocupe"), ("cuentes", "cuente"), ("ocupes", "ocupe"), ("alcances", "alcance"), ("necesites", "necesite"), ("completes", "complete"), ("retires", "retire"), ("deposites", "deposite"), ("pones", "pone"), ("pongas", "ponga"), ("lleves", "lleve"), ("traigas", "traiga"), ("acerques", "acerque"), ("firmes", "firme"), ("sepas", "sepa"), ("hagas", "haga"), ("pidas", "pida"),
    ("acercas", "acerca"), ("quedas", "queda"), ("arrepientes", "arrepiente"),
    ("pudiste", "pudo"), ("viste", "vio"), ("alcanzaste", "alcanzó"), ("escribiste", "escribió"), ("dijiste", "dijo"), ("mandaste", "mandó"), ("tuviste", "tuvo"), ("encontraste", "encontró"),
    ("conseguiste", "consiguió"), ("llamaste", "llamó"), ("preguntaste", "preguntó"), ("pediste", "pidió"), ("interesaste", "interesó"), ("viniste", "vino"), ("decidiste", "decidió"), ("volviste", "volvió"), ("quedaste", "quedó"), ("fuiste", "fue"), ("compraste", "compró"), ("llevaste", "llevó"),
    // Lo que se le pide.
    ("mira", "mire"), ("míralo", "mírelo"), ("dime", "dígame"), ("cuéntame", "cuénteme"), ("mándame", "mándeme"), ("envíame", "envíeme"), ("pásame", "páseme"), ("avísame", "avíseme"), ("déjame", "déjeme"), ("ayúdame", "ayúdeme"), ("súbele", "súbale"), ("tráeme", "tráigame"), ("llámale", "llámele"),
    ("escríbeme", "escríbame"), ("llámame", "llámeme"), ("confírmame", "confírmeme"), ("ven", "venga"), ("convérsalo", "convérselo"), ("dame", "deme"), ("disculpa", "disculpe"), ("perdona", "disculpe"), ("oye", "oiga"), ("llevártelo", "llevárselo"), ("llevártela", "llevársela"),
    ("bájate", "bájese"), ("tráelo", "tráigalo"), ("tráela", "tráigala"), ("véndelo", "véndalo"), ("véndela", "véndala"), ("coge", "coja"), ("pruébalo", "pruébelo"),
    ("fíjate", "fíjese"), ("ayudas", "ayuda"), ("firmaste", "firmó"), ("canceles", "cancele"), ("preguntes", "pregunte"), ("estés", "esté"), ("permíteme", "permítame"), ("digas", "diga"), ("hacerte", "hacerle"), ("vente", "véngase"), ("anímate", "anímese"), ("súbete", "súbase"), ("acércate", "acérquese"), ("tranquilo,", "tranquilo,"),
    // De quién y a quién.
    ("tu", "su"), ("tus", "sus"), ("tuyo", "suyo"), ("tuya", "suya"), ("tuyos", "suyos"), ("tuyas", "suyas"), ("ti", "usted"), ("contigo", "con usted"), ("tú", "usted"),
];

/// Lo que cada quien se hace a sí mismo: «te animas» es «se anima», no «le anima».
const DE_SI_MISMO: [&str; 18] = [
    "animas", "animes", "animarías", "acuerdas", "decides", "decidas", "llevas", "lleves", "acercas", "acerques", "preocupes", "refieres", "arrepientes", "quedas", "fijas", "vas", "llevarías", "llevaste",
];

/// Terminan como «mostrarte» y no son «a ti».
const NO_ES_A_TI: [&str; 16] = [
    "parte", "aparte", "arte", "norte", "suerte", "fuerte", "muerte", "corte", "comparte", "reparte", "imparte", "advierte", "convierte", "invierte", "divierte", "vierte",
];

fn igual_de_grande(modelo: &str, t: &str) -> String {
    let mut letras = t.chars();
    match letras.next() {
        Some(c) if modelo.starts_with(char::is_uppercase) => c.to_uppercase().chain(letras).collect(),
        _ => t.to_owned(),
    }
}

/// La misma frase, de usted.
pub fn usted(texto: &str) -> String {
    // Se separan las palabras de lo demás para no tocar signos, renglones ni cifras.
    let mut trozos: Vec<String> = vec![];
    let mut en_palabra = false;
    for c in texto.chars() {
        let letra = c.is_alphabetic();
        if letra != en_palabra || trozos.is_empty() {
            trozos.push(String::new());
            en_palabra = letra;
        }
        if let Some(u) = trozos.last_mut() {
            u.push(c);
        }
    }
    let es_palabra = |t: &str| t.starts_with(char::is_alphabetic);
    // Las palabras que siguen y la que va antes, solo si las separa un espacio: en otra oración ya se habla de otra cosa.
    let vecina = |i: usize, adelante: bool| -> String {
        let (sep, otra) = if adelante { (i + 1, i + 2) } else { (i.wrapping_sub(1), i.wrapping_sub(2)) };
        match (trozos.get(sep), trozos.get(otra)) {
            (Some(s), Some(o)) if s == " " && es_palabra(o) => o.to_lowercase(),
            _ => String::new(),
        }
    };
    let mut v: Vec<String> = Vec::with_capacity(trozos.len());
    for (i, t) in trozos.iter().enumerate() {
        if !es_palabra(t) {
            v.push(t.clone());
            continue;
        }
        let p = t.to_lowercase();
        let (antes, sigue) = (vecina(i, false), vecina(i, true));
        let nueva = match p.as_str() {
            "te" if ["lo", "la", "los", "las"].contains(&sigue.as_str()) => {
                // «Te la paso» es «se la paso»; «te la llevas», «se la lleva».
                "se".to_owned()
            }
            "te" if DE_SI_MISMO.contains(&sigue.as_str()) => "se".to_owned(),
            "te" if sigue == "va" || sigue == "vas" => "le".to_owned(),
            "te" => "le".to_owned(),
            // «¿Cómo vas?» de usted suena mejor «¿cómo le va?».
            "vas" if antes == "cómo" || antes == "como" => "le va".to_owned(),
            // «Pregunta por mí» se le pide; «una pregunta» es una cosa.
            "pregunta" if sigue == "por" && !["una", "la", "su", "tu"].contains(&antes.as_str()) => "pregunte".to_owned(),
            // «Trae a tu mecánico» se le pide; «el que trae» lo cuenta.
            "trae" if sigue == "a" => "traiga".to_owned(),
            // «Lo pruebas» lo hace; «las pruebas» son cosas.
            "pruebas" if matches!(&*antes, "lo" | "la" | "los") => "prueba".to_owned(),
            // «¿Tranquilo?» y lo que ya está de usted, igual.
            _ => match PALABRAS.iter().find(|x| x.0 == p) {
                // «Las compras», «los viajes», «las visitas» son cosas.
                Some(_) if matches!(p.as_str(), "compras" | "viajes" | "visitas" | "cuentas" | "miras" | "ofertas" | "preguntas") && ["las", "los", "unas", "unos", "sus", "tus", "de"].contains(&antes.as_str()) => continue_igual(t),
                Some((_, u)) => (*u).to_owned(),
                None => match p.strip_suffix("te").filter(|r| p.len() > 4 && ["ar", "er", "ir", "ír", "ndo"].iter().any(|f| r.ends_with(f)) && !NO_ES_A_TI.contains(&p.as_str())) {
                    Some(r) => format!("{r}le"),
                    None => t.clone(),
                },
            },
        };
        v.push(igual_de_grande(t, &nueva));
    }
    // «Se la la», «con con»: no pasa con estas frases, pero una coma suelta sí se cuida.
    v.concat()
}

fn continue_igual(t: &str) -> String {
    t.to_owned()
}

/// Un mensaje sin tildes ni signos, con un espacio a cada lado: para buscar palabras sueltas.
fn pelado(t: &str) -> String {
    let limpio: String = normalizar(t).chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    format!(" {} ", limpio.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Lo que dice el ajuste para quien todavía no ha dejado ver cómo habla.
pub fn de_entrada(frases: &[(String, String)]) -> bool {
    !normalizar(crate::frases::de("trato_inicial", frases)).trim().starts_with('t')
}

/// ¿De usted? Si el cliente tuteó alguna vez, de tú y sin volver atrás (dueño, 23-dic); si no, a quien habla de usted, de usted. Si no se sabe,
/// como se le venía hablando; y si es lo primero, `de_entrada`. Medido en sus chats, él empieza de usted nueve de cada diez veces.
/// `historia` va del más nuevo al más viejo.
pub fn de_usted(historia: &[Linea], de_entrada: bool) -> bool {
    const CLIENTE_USTED: [&str; 44] = [
        " usted ", " ud ", " senor ", " don ", " disculpe ", " ayudeme ", " digame ", " mandeme ", " envieme ", " paseme ", " deme ", " indiqueme ", " informeme ", " aviseme ", " escribame ", " cuenteme ", " tenga ", " me puede ", " me podria ", " me envia ",
        " me manda ", " me pasa ", " me ayuda ", " me avisa ", " me da ", " me dice ", " me deja ", " me recibe ", " puede enviar", " puede mandar", " su numero ", " su direccion ", " su patio ", " su local ", " le escribo ", " le llamo ", " le aviso ",
        " le visito ", " le caigo ", " le llego ", " le doy ", " le ofrezco ", " le confirmo ", " visitarle ",
    ];
    const CLIENTE_TU: [&str; 32] = [
        " tienes ", " puedes ", " podrias ", " mandame ", " enviame ", " pasame ", " dame ", " avisame ", " dime ", " ayudame ", " quieres ", " vendes ", " aceptas ", " recibes ", " me mandas ", " me envias ", " me pasas ", " me avisas ", " me dejas ", " me das ",
        " me dices ", " te escribo ", " te llamo ", " te aviso ", " te caigo ", " te llego ", " te doy ", " te ofrezco ", " como estas ", " tu numero ", " contigo ", " oye ",
    ];
    const DE_TU: [&str; 22] = [
        " te ", " tu ", " tus ", " ti ", " contigo ", " dime ", " cuentame ", " puedes ", " quieres ", " tienes ", " buscas ", " estas ", " sigues ", " vienes ", " animas ", " mandame ", " avisame ",
        " podrias ", " prefieres ", " mira ", " has ", " escribeme ",
    ];
    const DE_USTED: [&str; 20] = [
        " le ", " usted ", " su ", " sus ", " digame ", " cuenteme ", " puede ", " quiere ", " tiene ", " busca ", " esta buscando ", " mandeme ", " aviseme ", " podria ", " prefiere ", " mire ", " estimado ",
        " estimada ", " caballero ", " se lo ",
    ];
    let suyos: Vec<String> = historia.iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).map(pelado).collect();
    let dice = |v: &[&str]| suyos.iter().any(|t| v.iter().any(|x| t.contains(x)));
    if dice(&CLIENTE_TU) {
        return false;
    }
    if dice(&CLIENTE_USTED) {
        return true;
    }
    for l in historia.iter().filter(|l| l.propio && l.tipo == "texto").take(12) {
        let Some(t) = l.texto.as_deref().map(pelado) else { continue };
        let cuantas = |v: &[&str]| v.iter().filter(|x| t.contains(**x)).count();
        let (tu, usted) = (cuantas(&DE_TU), cuantas(&DE_USTED));
        if tu != usted {
            return usted > tu;
        }
    }
    de_entrada
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Que ninguna frase salga mitad de tú y mitad de usted.
    #[test]
    fn ninguna_frase_se_queda_a_medias() {
        // Terminan como si le hablaran de tú y son otra cosa. Si aquí falta una palabra, es que falta en `PALABRAS`.
        const COSAS: [&str; 36] = ["felicitaciones", "responsables", "válvulas", "nomás", "cuáles", "colores", "mándemelas", "unos", "antes", "después", "horas", "tres", "entregas", "ciudades", "dos", "buses", "carritos", "disculpas", "papeles", "mientras", "apenas", "detalles", "dias", "disponibles", "días", "estas", "gracias", "las", "más", "negociables", "opciones", "otras", "pendientes", "todas", "unas", "valores"];
        const DE_TU: [&str; 12] = ["te", "ti", "tu", "tus", "contigo", "dime", "ven", "mira", "déjame", "mándame", "cuéntame", "avísame"];
        for (clave, _, texto) in crate::frases::DE_FABRICA {
            for p in usted(texto).to_lowercase().split(|c: char| !c.is_alphabetic()).filter(|p| p.chars().count() > 1) {
                let de_tu = ["as", "es", "ás", "és", "aste", "iste"].iter().any(|f| p.ends_with(f)) && p != "es" && !COSAS.contains(&p);
                assert!(!de_tu && !DE_TU.contains(&p), "{clave}: «{p}»");
            }
        }
    }

    #[test]
    fn cambia_de_tu_a_usted_sin_danar_lo_demas() {
        for (t, u) in [
            ("Lo pones a tu nombre, y antes de llevártelo lo pruebas.", "Lo pone a su nombre, y antes de llevárselo lo prueba."),
            ("Para que lo pongas a tu nombre. ¿Te acercas mañana?", "Para que lo ponga a su nombre. ¿Se acerca mañana?"),
            ("¿Cuánto estás presupuestando? Veo si te ayudo con un descuento para que te animes a venir.", "¿Cuánto está presupuestando? Veo si le ayudo con un descuento para que se anime a venir."),
            ("Cuando llegues pregunta por mí, Ana, así tu cita queda válida.", "Cuando llegue pregunte por mí, Ana, así su cita queda válida."),
            ("Dame un momento, lo reviso bien y te escribo por aquí.", "Deme un momento, lo reviso bien y le escribo por aquí."),
            ("¿De cuál te paso fotos? Dime el modelo y te lo mando enseguida.", "¿De cuál le paso fotos? Dígame el modelo y se lo mando enseguida."),
            ("Claro, te lo recibo en parte de pago, o si prefieres te ayudo a venderlo.", "Claro, se lo recibo en parte de pago, o si prefiere le ayudo a venderlo."),
            ("Lo tuyo lo revisamos aquí para darte un buen valor. ¿Qué día podrías traerlo?", "Lo suyo lo revisamos aquí para darle un buen valor. ¿Qué día podría traerlo?"),
            ("Me acordé de ti por el Golf 1995. Te paso fotitos y la ficha.", "Me acordé de usted por el Golf 1995. Le paso fotitos y la ficha."),
            ("¿Te refieres al Corsa 2002 · $3.690 o al Corsa 2002 · $3.900?", "¿Se refiere al Corsa 2002 · $3.690 o al Corsa 2002 · $3.900?"),
            ("¿Cómo vas? ¿Te animas a venir a verlos hoy?", "¿Cómo le va? ¿Se anima a venir a verlos hoy?"),
            ("Hola, ¿cómo te va? ¿Pudiste pasar?\n\nSi no alcanzaste, dime qué día te queda bien y te espero.", "Hola, ¿cómo le va? ¿Pudo pasar?\n\nSi no alcanzó, dígame qué día le queda bien y le espero."),
            ("Puedes venir a revisarlo con calma y traer a tu mecánico de confianza.", "Puede venir a revisarlo con calma y traer a su mecánico de confianza."),
            // Lo que ya está de usted, los nombres y las cosas se quedan igual.
            ("Cuénteme mi estimado, ¿me visitaría hoy mismo? Atendemos hasta las 17:30.", "Cuénteme mi estimado, ¿me visitaría hoy mismo? Atendemos hasta las 17:30."),
            ("Tiene todas las pruebas y las compras en la parte norte", "Tiene todas las pruebas y las compras en la parte norte"),
            ("Tengo una pregunta por el precio", "Tengo una pregunta por el precio"),
        ] {
            assert_eq!(usted(t), u);
            assert_eq!(usted(&usted(t)), u, "dos veces da lo mismo");
        }
    }

    #[test]
    fn ninguna_frase_de_fabrica_queda_de_tu() {
        let sobra = [" te ", " tu ", " tus ", " ti ", " contigo ", " dime ", " mira ", " cuentame ", " mandame ", " dame ", " has ", " estas ", " ven "];
        for (clave, _, texto) in crate::frases::DE_FABRICA {
            let u = usted(texto);
            let limpio: String = normalizar(&u).chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
            let t = format!(" {} ", limpio.split_whitespace().collect::<Vec<_>>().join(" "));
            for s in sobra {
                // «Estás» y «estas» quedan iguales sin tilde: se mira con ella.
                assert!(!t.contains(s) || (s == " estas " && !u.to_lowercase().contains("estás")), "{clave}: «{s}» en {u}");
            }
        }
    }

    #[test]
    fn trata_a_cada_quien_como_habla() {
        let l = |propio: bool, t: &str| Linea { propio, tipo: "texto".into(), texto: Some(t.into()), fecha: 0 };
        let saludo = || l(true, "Muy buenas tardes estimado, le saluda Ana");
        assert!(de_usted(&[], true) && !de_usted(&[], false), "a quien no se conoce, lo que diga el ajuste");
        assert!(!de_usted(&[l(false, "tienes el corsa?"), saludo()], true), "tutea: de tú");
        assert!(de_usted(&[l(false, "me puede mandar fotos"), l(true, "Dale, te espero mañana")], false), "habla de usted: de usted");
        assert!(!de_usted(&[l(false, "disculpe, cuánto cuesta"), l(false, "tienes fotos?")], true), "tuteó una vez: de tú, y no se vuelve atrás");
        // No se sabe: como se le venía hablando.
        assert!(!de_usted(&[l(false, "precio?"), l(true, "Dale, te espero mañana"), saludo()], true));
        assert!(de_usted(&[l(true, "Listo"), l(true, "Cuénteme, ¿cuándo viene?"), l(true, "te espero")], false));
    }
}
