//! El primer mensaje para un número: lo arma con el nombre y la nota que escribió el dueño, y con lo que ya se habló si es
//! un cliente conocido. La nota es para Órbita: nunca se copia al cliente, y lo que ella no dice no se afirma.

use orbita_datos::catalogo::Vehiculo;
use orbita_datos::flujos::Linea;
use orbita_intenciones::{Intencion, Senal, detectar, modelos, normalizar, presupuesto, senales};

use crate::flujos::{Situacion, frase};
use crate::{catalogo, recomendar};

/// Fotos que van en el primer contacto. Las demás, cuando conteste: WhatsApp cuenta cada mensaje a quien no ha respondido.
pub const FOTOS: usize = 3;
const SOLO_TEXTO: &str = "[solo texto]";

/// De dónde salió el contacto: cómo lo escribe el dueño y cómo se le dice al cliente.
const ORIGENES: [(&[&str], &str); 8] = [
    (&["messenger", "mesenger", "msn"], "por Messenger"),
    (&["marketplace", "market place", "market"], "por Marketplace"),
    (&["instagram", "insta", " ig "], "por Instagram"),
    (&["tiktok", "tik tok"], "por TikTok"),
    (&["live", "en vivo", "transmision"], "en el live"),
    (&["facebook", " face ", " fb "], "por Facebook"),
    (&["llamo", "llamada", "por telefono"], "por teléfono"),
    (&["vino al patio", "estuvo en el patio", "paso por el patio", "visito"], "en el patio"),
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Apertura {
    /// Con `{saludo}` y `{presentacion}` por llenar: el saludo depende de la hora en que salga.
    pub texto: String,
    pub gancho: Option<String>,
    /// De qué vehículos van fotos y ficha.
    pub vehiculos: Vec<i64>,
    /// Lo que se sacó de la nota, para que el dueño vea que se entendió.
    pub sabe: Vec<String>,
}

fn origen(nota: &str) -> Option<&'static str> {
    let n = format!(" {} ", normalizar(nota));
    ORIGENES.iter().find(|(v, _)| v.iter().any(|x| n.contains(x))).map(|x| x.1)
}

/// Lo que trae la nota entre comillas: lo que escribió el cliente en otra parte («Donde esta uvicacion»), lo que se le contestó («le dijiste
/// «sí me llegaron más»») y el resto de la nota.
fn lo_que_escribio(nota: &str) -> (Vec<&str>, Vec<&str>, String) {
    let (mut dijo, mut dijimos) = (vec![], vec![]);
    let mut resto = String::new();
    let mut t = nota;
    let mut nuestro = false;
    while let Some((antes, sigue)) = t.split_once('«') {
        resto.push_str(antes);
        // Varias comillas seguidas son de la misma persona.
        if !antes.trim().is_empty() {
            nuestro = ["le dijiste", "le dije", "le dijimos"].iter().any(|x| antes.trim().to_lowercase().ends_with(x));
        }
        let Some((d, despues)) = sigue.split_once('»') else { break };
        if nuestro { dijimos.push(d.trim()) } else { dijo.push(d.trim()) }
        t = despues;
    }
    resto.push_str(t);
    (dijo, dijimos, resto)
}

/// «Sí me llegaron más carritos», dicho por el negocio.
pub(crate) fn llegaron(t: &str) -> bool {
    let n = format!(" {} ", orbita_intenciones::limpiar(t));
    [" llegaron ", " han llegado ", " me llego ", " nos llego ", " acaban de llegar ", " acaba de llegar "].iter().any(|x| n.contains(x)) && !n.contains(" no ")
}

/// Lo que preguntó allá y se contesta de una vez, en el primer mensaje.
fn de_paso(dijo: &[&str], s: &Situacion) -> Vec<String> {
    let mut pide = orbita_intenciones::detectar_juntos(dijo);
    pide.extend(dijo.iter().filter(|d| detectar(d).is_empty()).filter_map(|d| crate::lectura::intencion(&[d])));
    let mut v = vec![];
    let mut pon = |si: bool, clave: &str| {
        if si {
            v.extend(frase(clave, s, &[("{trato}", "")]).map(|x| x.0));
        }
    };
    pon(pide.contains(&Intencion::Credito), "sin_credito");
    pon(pide.contains(&Intencion::Horario) && !pide.contains(&Intencion::Ubicacion), "horario");
    // «Pregunte por mí» se le dice al quedar el día: aquí ya van bastantes mensajes.
    pon(pide.contains(&Intencion::Ubicacion), "direccion");
    v
}

/// `general`: de dónde salieron todos, si la nota de este no lo dice. `s.historia`: lo que ya se habló con él.
pub fn abrir(nota: &str, general: Option<&str>, conversaba: bool, s: &Situacion) -> Option<Apertura> {
    let v = s.vehiculos;
    let mut sabe: Vec<String> = vec![];
    let (dijo, dijimos, sin_citas) = lo_que_escribio(nota);
    // «Escribió un audio», «me escribió por Messenger»: también vale, aunque no se sepa qué dijo.
    // Lo mismo si ya habían conversado: acaba de escribir, y se le contesta eso.
    let escribio = !dijo.is_empty() || normalizar(&sin_citas).contains("escribio");
    let viene = origen(&sin_citas).or_else(|| general.and_then(origen));
    if let Some(o) = viene {
        sabe.push(format!("Hablaron {o}"));
    }
    let dinero = presupuesto(&normalizar(nota));
    if let Some(d) = dinero.and_then(|d| d.max.or(d.min)) {
        sabe.push(format!("Tiene cerca de ${}", catalogo::miles(d.into())));
    }
    let da_algo = detectar(nota).contains(&Intencion::Cambio) || {
        let n = normalizar(nota);
        ["parte de pago", "tiene moto", "tiene carro", "tiene auto", "da su", "daria su", "cambio"].iter().any(|x| n.contains(x))
    };
    if da_algo {
        sabe.push("Daría algo en parte de pago".into());
    }
    if senales(nota).contains(&Senal::Urgencia) {
        sabe.push("Le urge".into());
    }
    // Primero lo que dice la nota; si no nombra ninguno, el que miraba cuando conversaron.
    // Lo que él escribió manda sobre el anuncio en que preguntó.
    // «Tal vez un cambio? Tengo un Nissan del 2001»: el que tiene es el suyo, no uno que busque aquí (dueño, 25-dic).
    let es_el_que_da = |t: &str| t.split(['?', '.', '\n', '!', ';']).find(|o| orbita_intenciones::tiene_uno(o) || orbita_intenciones::el_suyo_sin_nombre(o, false).is_some() || crate::flujos::es_suyo(&normalizar(o))).map(str::to_owned);
    let el_que_da: Option<String> = dijo.iter().find_map(|t| es_el_que_da(t)).or_else(|| es_el_que_da(&sin_citas));
    let suyo: Vec<&str> = dijo.iter().rev().copied().filter(|t| es_el_que_da(t).is_none()).chain([sin_citas.as_str()].into_iter().filter(|t| es_el_que_da(t).is_none())).collect();
    let mut miraba = catalogo::que_le_interesa(&suyo, None, v);
    if miraba.is_empty() && conversaba {
        let dijo: Vec<&str> = s.historia.iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).collect();
        miraba = catalogo::que_le_interesa(&dijo, None, v);
    }
    let hay: Vec<&Vehiculo> = miraba.iter().map(|x| x.0).filter(|x| x.estado == "disponible").collect();
    let (uno, opciones): (Option<&Vehiculo>, Vec<i64>) = match (&hay[..], &miraba[..]) {
        ([x], _) => (Some(x), vec![]),
        // Su nombre encaja en varios: se le muestran y que elija.
        ([_, _, ..], _) => (None, hay.iter().map(|x| x.id).collect()),
        // El que miraba ya no está: se le muestran parecidos, sin decirle que se vendió.
        ([], [(ido, _), ..]) => (None, catalogo::similares(ido, v).iter().map(|x| x.id).collect()),
        ([], []) => {
            let pedido = [Linea { texto: Some(nota.to_owned()), propio: false, tipo: "texto".into(), fecha: 0 }];
            (None, recomendar::ofrecer(&recomendar::gusto(&pedido), v, &pedido).map(|o| o.opciones).unwrap_or_default())
        }
    };
    if let Some(x) = uno {
        sabe.push(format!("Le interesa: {}", catalogo::corto(x)));
    } else if !opciones.is_empty() {
        let nombres: Vec<String> = v.iter().filter(|x| opciones.contains(&x.id)).map(catalogo::corto).collect();
        sabe.push(format!("Le muestro {}", nombres.join(", ")));
    }
    // Nombra uno que no hay, o solo dijo que quiere algo económico: se parte de eso, que es lo suyo.
    let ausente = if miraba.is_empty() { match &el_que_da { Some(o) => modelos::modelo(&nota.replace(o.as_str(), " ")), None => modelos::modelo(nota) } } else { None };
    // Escribió para un cambio y el que le gustaba no está: van todos, y se le pregunta por el suyo.
    let lo_suyo_es = el_que_da.as_deref().filter(|_| escribio && uno.is_none()).and_then(modelos::modelo);
    let economico = dinero.is_none() && recomendar::gusto(&[Linea { texto: Some(nota.to_owned()), propio: false, tipo: "texto".into(), fecha: 0 }]).barato;
    if let Some(m) = &ausente {
        sabe.push(format!("Busca {m}: no hay en el catálogo"));
    } else if economico {
        sabe.push("Busca algo económico".into());
    }
    // Escribió hace un momento en otra parte: no es «hace poco hablamos», es contestarle.
    let todos: Vec<i64> = if escribio && uno.is_none() && ((opciones.is_empty() && ausente.is_none()) || lo_suyo_es.is_some()) { crate::flujos::todas(v).iter().map(|x| x.id).collect() } else { vec![] };
    // Ya tiene sus fotos de cuando conversaron: solo se le contesta lo que preguntó ahora.
    let ya_lo_vio = uno.is_some_and(|u| s.historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).any(|t| catalogo::que_le_interesa(&[t], None, v).iter().any(|x| x.0.id == u.id)));
    let claves: &[&str] = match (conversaba, uno, opciones.is_empty()) {
        _ if lo_suyo_es.is_some() && !todos.is_empty() => &["captura_cambio", "captura_todos"],
        (true, Some(_), _) if escribio && ya_lo_vio => &["captura_conocido", "inicio_retomar"],
        (_, Some(_), _) if escribio => &["captura_vehiculo", "inicio_vehiculo"],
        (_, None, true) if !todos.is_empty() && dijimos.iter().any(|t| llegaron(t)) => &["captura_llegaron", "captura_todos", "inicio_nada"],
        (true, None, true) if !todos.is_empty() => &["captura_conocido_todos", "captura_todos", "inicio_retomar"],
        (_, None, true) if !todos.is_empty() => &["captura_todos", "inicio_nada"],
        (false, None, true) if ausente.is_some() && !da_algo => &["inicio_no_hay", "inicio_nada"],
        (false, None, true) if economico => &["inicio_economico", "inicio_nada"],
        (true, ..) => &["inicio_retomar"],
        (_, Some(_), _) => &["inicio_vehiculo"],
        (_, None, false) => &["inicio_opciones", "inicio_nada"],
        _ if da_algo => &["inicio_cambio", "inicio_nada"],
        _ => &["inicio_nada"],
    };
    let nombrado = uno.map(catalogo::hablado);
    let mut datos: Vec<(&str, &str)> = vec![];
    if let Some(o) = viene {
        datos.push(("{origen}", o));
    }
    if let Some(m) = &ausente {
        datos.push(("{modelo}", m));
    }
    if let Some(m) = &lo_suyo_es {
        datos.push(("{datos}", m));
    }
    if let Some(n) = &nombrado {
        datos.push(("{el_vehiculo}", n));
    }
    let (texto, gancho) = claves.iter().find_map(|c| frase(c, s, &datos))?;
    let solo = texto.starts_with(SOLO_TEXTO);
    let mut texto = texto.trim_start_matches(SOLO_TEXTO).trim().to_owned();
    // Con quien se habló esta semana no hace falta presentarse otra vez.
    if s.historia.iter().find(|l| l.propio).is_some_and(|l| l.fecha > 0 && s.ahora - l.fecha < 7 * 24 * 3600) {
        texto = texto.replace("{presentacion}", "");
    }
    let extra = if escribio { de_paso(&dijo, s) } else { vec![] };
    if !extra.is_empty() {
        // Antes de la pregunta con que cierra.
        let mut p: Vec<String> = texto.split("\n\n").map(str::to_owned).collect();
        let donde = p.iter().rposition(|x| x.contains('?')).unwrap_or(p.len());
        p.splice(donde..donde, extra);
        texto = p.join("\n\n");
        sabe.push("Le contesto lo que preguntó".into());
    }
    // Las fotos van con el que nombra el mensaje, o con las opciones que promete mostrar.
    let vehiculos = match (uno, &nombrado) {
        _ if solo || claves[0] == "captura_conocido" => vec![],
        (Some(x), Some(n)) if texto.contains(n) => vec![x.id],
        (None, _) if texto.contains("Mira") => opciones,
        (None, _) if !todos.is_empty() && claves.contains(&"captura_todos") => todos,
        _ => vec![],
    };
    Some(Apertura { texto: concordar(&texto, uno), gancho: gancho.or(Some(claves[0].to_owned())), vehiculos, sabe })
}

/// «La moto… ¿la sigues buscando?»: las frases hablan de un carro.
fn concordar(t: &str, v: Option<&Vehiculo>) -> String {
    if !v.is_some_and(|v| v.moto) {
        return t.to_owned();
    }
    [("¿Lo sigues", "¿La sigues"), ("lo vienes a ver", "la vienes a ver"), ("¿Lo vienes a ver", "¿La vienes a ver"), ("verlo", "verla"), ("lo revises", "la revises"), ("lo veas", "la veas"), ("lo pruebes", "la pruebes")]
        .iter()
        .fold(t.to_owned(), |t, (de, a)| t.replace(de, a))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::flujos::SIN_GANCHOS;
    use orbita_datos::flujos::Ajustes;

    fn patio() -> Vec<Vehiculo> {
        let v = |id, nombre: &str, anio, precio, estado: &str, moto| Vehiculo {
            id,
            nombre: nombre.into(),
            anio: Some(anio),
            precio: Some(precio),
            estado: estado.into(),
            moto,
            fotos: vec!["/f".into()],
            ..Default::default()
        };
        vec![
            v(1, "Chevrolet Corsa 5P A/C 1.4L", 2002, 3690, "disponible", false),
            v(2, "Kia Rio", 2018, 12_900, "disponible", false),
            v(3, "Suzuki Forsa", 1989, 2900, "vendido", false),
            v(4, "Haojue DR160", 2022, 2200, "disponible", true),
        ]
    }

    fn arma(nota: &str, general: Option<&str>, historia: &[Linea], turno: usize) -> Apertura {
        let (a, v) = (Ajustes::default(), patio());
        let s = Situacion {
            historia,
            primero: historia.is_empty(),
            abierto: true,
            ajustes: &a,
            reglas: &[],
            respuestas: &[],
            vehiculos: &v,
            dichos: &[],
            turno,
            casos: &[],
            citas: true,
            solo_informa: false,
            ahora: 0,
            frases: &[],
            ganchos: &SIN_GANCHOS,
            interes: 50,
            cita: None,
            catalogo_dado: false,
            visto: None,
            saberes: &[],
        leido: None,
        tratos: &[],
        imagenes: &[],
        };
        abrir(nota, general, !historia.is_empty(), &s).unwrap()
    }

    /// Escribió por un cambio y el que le gustaba ya no está (dueño, 25-dic): el que tiene es el suyo, no uno que busque.
    #[test]
    fn quien_ofrece_un_cambio_por_uno_que_ya_no_esta() {
        for (nota, ido, suyo) in [
            ("Dijo: «Tal vez un cambio? Tengo un Chevrolet Vitara del 2003 4x4». Escribió por Marketplace por el Hyundai Tucson 2008", "Tucson", "Vitara"),
            ("Escribió por Messenger por el Hyundai Tucson. Tengo un Mazda 323 del 98 para cambio", "Tucson", "Mazda"),
        ] {
            let a = arma(nota, None, &[], 0);
            assert!(!a.texto.contains(ido) && !a.texto.contains("no lo tengo") && a.texto.contains("¿Aún lo tienes disponible?") && a.texto.contains("te ayudo a venderlo") && a.texto.contains(suyo) && a.texto.contains("sector"), "{nota}: {a:?}");
            assert_eq!(a.vehiculos, [1, 2], "van todos los carros que hay, sin la moto: {a:?}");
        }
    }

    #[test]
    fn con_contexto_habla_de_lo_suyo_y_sin_copiar_la_nota() {
        let a = arma("me escribio por messenger por el kia rio, tiene moto para dar, medio pesado", None, &[], 0);
        assert!(a.texto.contains("por Messenger") && a.texto.contains("el Kia Rio 2018"), "{a:?}");
        assert!(!a.texto.contains("pesado") && !a.texto.contains("moto"), "la nota no se copia: {a:?}");
        assert_eq!((&a.vehiculos[..], a.sabe.len()), (&[2][..], 3), "{a:?}");
    }

    /// Lo que se saca de una captura: qué anuncio era y lo que escribió, entre comillas.
    #[test]
    fn contesta_lo_que_escribio_en_marketplace() {
        let a = arma("por Marketplace, VENDO HERMOSO KIA RIO 2018, escribió «Hola. ¿Sigue estando disponible?» «Por favor envíeme detalles y fotos»", None, &[], 0);
        assert!(a.texto.contains("por Marketplace") && a.texto.contains("Kia Rio 2018") && !a.texto.contains("Hace poco hablamos") && a.vehiculos == [2], "{a:?}");
        // Preguntó por otro distinto del anuncio: manda lo suyo.
        let a = arma("por Facebook, VENDO KIA RIO 2018, escribió «el corsa sigue disponible?»", None, &[], 0);
        assert_eq!(a.vehiculos, [1], "{a:?}");
        // Una feria: no se sabe cuál, van todos.
        let a = arma("por Facebook, escribió «Hola. ¿Sigue estando disponible?»", None, &[], 0);
        assert!(a.vehiculos.len() == 2 && a.texto.contains("carritos que tengo"), "{a:?}");
    }

    /// Ya tenía las fotos por WhatsApp y preguntó por Facebook. No se sabe qué fue primero: se le dice de una forma que siempre es cierta, y sin
    /// repetirle todo ni presentarse otra vez.
    #[test]
    fn a_quien_ya_vio_el_carro_no_se_le_manda_otra_vez() {
        let h = [Linea { texto: Some("Kia Rio 2018 · $12.900".into()), propio: true, tipo: "imagen".into(), fecha: 20 }, Linea { texto: Some("el rio?".into()), propio: false, tipo: "texto".into(), fecha: 10 }];
        let a = arma("por Facebook, escribió «El kia rio» «Donde es»", None, &h, 0);
        assert!(a.vehiculos.is_empty() && a.texto.contains("Vi tu mensaje por Facebook, el Kia Rio") && !a.texto.contains("volviste") && !a.texto.contains("{presentacion}"), "{a:?}");
    }

    /// Un caso real (22-dic): ya habían conversado, y en Messenger el dueño le dijo que le llegaron más. Se sigue desde ahí.
    #[test]
    fn sigue_desde_lo_que_el_dueno_le_dijo_alla() {
        let h = [Linea { texto: Some("déjeme ver con mi esposa".into()), propio: false, tipo: "texto".into(), fecha: 20 }, Linea { texto: Some("Es un paso obligatorio".into()), propio: true, tipo: "texto".into(), fecha: 10 }];
        let a = arma("por Facebook, escribió preguntando, le dijiste «Si me llegaron más carritos»", None, &h, 0);
        assert!(a.texto.contains("Como te dije por Facebook, me llegaron más") && !a.texto.contains("{presentacion}") && a.vehiculos.len() == 2, "{a:?}");
        // Si no se le dijo nada de eso, no se inventa.
        let a = arma("por Facebook, escribió «hola»", None, &h, 0);
        assert!(a.texto.contains("Vi tu mensaje por Facebook") && !a.texto.contains("llegaron") && a.vehiculos.len() == 2, "{a:?}");
        // Quien escribe por primera vez sí necesita saber quién le habla.
        let a = arma("por Facebook, escribió «hola», le dijiste «Si me llegaron más carritos»", None, &[], 0);
        assert!(a.texto.contains("{presentacion}") && a.texto.contains("me llegaron más"), "{a:?}");
        assert!(llegaron("Si me llegaron más carritos") && !llegaron("Deme su número para verle") && !llegaron("no me han llegado"));
    }

    #[test]
    fn no_afirma_lo_que_nadie_le_dijo() {
        for t in 0..4 {
            let a = arma("kia rio", None, &[], t);
            assert!(!a.texto.contains("Messenger") && !a.texto.contains("hablamos") && !a.texto.contains("{origen}"), "{a:?}");
            let a = arma("", None, &[], t);
            assert!(a.vehiculos.is_empty() && !a.texto.contains("{origen}") && a.texto.contains('?'), "{a:?}");
        }
        // Dicho para todos, vale para cada uno.
        assert!(arma("kia rio", Some("Messenger"), &[], 0).texto.contains("por Messenger"));
    }

    #[test]
    fn lo_que_ya_no_esta_no_se_ofrece_y_se_muestran_parecidos() {
        let a = arma("quería el suzuki forsa", Some("facebook"), &[], 0);
        assert!(!a.vehiculos.contains(&3) && !a.texto.to_lowercase().contains("vendid"), "{a:?}");
        let a = arma("busca algo hasta 4000", None, &[], 1);
        assert_eq!(a.vehiculos, [1], "{a:?}");
    }

    #[test]
    fn lo_que_dice_la_nota_se_nota_en_el_mensaje() {
        let a = arma("busca algo económico", Some("Messenger"), &[], 0);
        assert!(a.texto.contains("económico") && a.texto.contains("pensado"), "{a:?}");
        let a = arma("le interesa el vitara", Some("Messenger"), &[], 0);
        assert!(a.texto.contains("Vitara") && a.vehiculos.is_empty() && !a.texto.contains("Te mando"), "{a:?}");
    }

    #[test]
    fn a_un_conocido_no_se_le_presenta_de_nuevo() {
        let h = [
            Linea { texto: Some("$12.900".into()), propio: true, tipo: "texto".into(), fecha: 20 },
            Linea { texto: Some("precio del kia rio".into()), propio: false, tipo: "texto".into(), fecha: 10 },
        ];
        let a = arma("", None, &h, 0);
        assert!(!a.texto.contains("{presentacion}") && a.texto.contains("Kia Rio"), "{a:?}");
    }

    #[test]
    fn el_nombre_del_vehiculo_se_dice_como_se_habla_y_concuerda() {
        assert!(arma("corsa", None, &[], 1).texto.contains("el Chevrolet Corsa 2002"));
        for t in 0..3 {
            let a = arma("la haojue, por tiktok", None, &[], t);
            assert!(a.texto.contains("la moto Haojue") && !a.texto.contains("verlo") && !a.texto.contains("¿Lo "), "{a:?}");
        }
    }
}
