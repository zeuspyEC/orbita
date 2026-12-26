//! Responder solo: qué se contesta a cada mensaje. No usa IA y no inventa: junta las reglas y respuestas del negocio con
//! lo que dice su catálogo. Si algo de lo que pide el cliente no tiene regla, no contesta nada y lo deja a una persona.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::{Path, State};
use orbita_datos::catalogo::{self as vehiculos, Vehiculo};
use orbita_datos::cerebro::Saber;
use orbita_datos::envios::Archivo;
use orbita_datos::flujos::{self, ATENDIDO, Ajustes, Caso, Decision, Linea, Regla};
use orbita_datos::respuestas::{self, Respuesta};
use orbita_datos::sesiones::{Persona, Rol};
use orbita_datos::sqlx::{self, PgPool};
use orbita_datos::tratos::{self, Imagen, Paso, Trato};
use orbita_intenciones::cuando::{Cuando, Parte, cuando, decir_dia, decir_hora, dias_que_nombra, nombra_otro_dia, solo_dice_cuando};
use orbita_intenciones::plazos::plazo;
use orbita_intenciones::{Intencion, Regex, detectar, detectar_juntos, limpiar, modelos, normalizar, patron, presupuesto};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::aprender::{self, Ganchos};
use crate::hilo::Pregunta;
use crate::{Carpetas, Estado, Fallo, Yo, acceso, catalogo, frases, hilo, interes, lectura, lo_suyo, mapa, natural, negociar, nombres, pdf, pedidos, recomendar, seguimiento, trato, viaje};

const RONDA: Duration = Duration::from_secs(2);
/// Más temas en un mensaje suenan a máquina.
const PARTES: usize = 2;
/// Más palabras que estas sobre un solo tema cuentan algo que una regla no ve.
const LARGO: usize = 45;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Adjunto {
    Catalogo,
    /// De uno que se sabe cuál es, todo: su ficha en PDF y después sus fotos.
    Vehiculo(i64),
    /// Solo fotos, vehículo por vehículo y en orden: la primera de cada uno lleva su ficha (características y precio) y
    /// después van las demás. Para quien pide fotos de uno o de varios.
    Fotos(Vec<i64>),
    /// En lugar del que ya no está: cada uno con su foto con precio y su nombre de pie, uno por mensaje.
    Opciones(Vec<i64>),
    /// La foto con precio de todos los carros disponibles, seguidas y sin pie: para quien ya tiene el PDF.
    Todas,
    /// Lo mismo, solo de los que cuestan eso o menos.
    Economicos(i64),
}

/// Así se anota [`Adjunto::Todas`].
const TODAS: &str = "Todas las fotos con precio";
/// Las dos formas de enseñar todo la primera vez. Con estos nombres se cuenta cuánto contestan a cada una.
const CATALOGO_COMO: [&str; 2] = ["Catálogo en PDF", "Catálogo en fotos"];
/// Con menos no parece un catálogo.
const POCAS: usize = 3;
/// Señala por dentro dónde va la ficha de un vehículo. Nunca sale.
const FICHA: char = '\u{1}';

/// Las que caben de un vehículo en una respuesta: como las manda el dueño, casi todas.
pub const FOTOS: usize = 25;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Contestacion {
    pub regla: Option<i64>,
    pub omitida: Option<String>,
    pub texto: String,
    pub adjunto: Option<Adjunto>,
    /// Hace falta una persona, y por qué.
    pub ayuda: Option<String>,
    /// La venta está madura y sigue una persona.
    pub entrega: bool,
    /// Si se enfría, retomar a los días.
    pub calma: bool,
    pub etapa: Option<&'static str>,
    /// El caso de la base de casos que permitió entenderlo.
    pub caso: Option<i64>,
    /// Qué versión de la frase se usó, si había varias.
    pub gancho: Option<String>,
    /// El cliente puso día (contado desde 1970) y minuto del día para venir.
    pub cita: Option<(i64, Option<i32>)>,
    /// Los otros días en que tal vez venga.
    pub otros: Vec<i64>,
    /// El mensaje del cliente que contesta cada párrafo, en orden. Vacío: ese no cita a ninguno.
    pub citas: Vec<String>,
    /// Lo que preguntó y no se sabe, y de qué vehículo: lo contesta el dueño y Órbita lo recuerda.
    pub pregunta: Option<(Option<i64>, String)>,
    /// Insiste en el último precio: en este chat se espera al dueño.
    pub pausa: bool,
    pub pausa_de: Option<i64>,
    /// La única rebaja que se le hace de ese vehículo: cuál y en cuánto.
    pub rebaja: Option<(i64, i64)>,
    /// Algo que le conviene saber al dueño. Órbita sigue encargándose.
    pub aviso: Option<String>,
    /// Contó que sí vino: la visita queda cumplida.
    pub vino: bool,
    /// Después de contestarle, pasa a ignorados por este motivo.
    pub aparta: Option<&'static str>,
    /// Lo que busca y no hay: se anota para escribirle cuando llegue.
    pub pedido: Option<String>,
    /// Lo dejó para después: antes de este día (contado desde 1970) no se le insiste.
    pub seguir: Option<i64>,
    /// Reserva, paga o manda un comprobante: lo que se registra junto con la respuesta.
    pub trato: Option<Paso>,
}

/// No hay nada que contestar.
pub(crate) fn omitir(m: impl Into<String>) -> Contestacion {
    Contestacion { omitida: Some(m.into()), ..Default::default() }
}

/// Órbita no sabe qué hacer: se calla y llama a una persona.
pub(crate) fn dudar(m: impl Into<String>) -> Contestacion {
    let m = m.into();
    Contestacion { omitida: Some(m.clone()), ayuda: Some(m), ..Default::default() }
}

/// Lo que se sabe al decidir.
pub struct Situacion<'a> {
    /// Del más nuevo al más viejo.
    pub historia: &'a [Linea],
    pub primero: bool,
    pub abierto: bool,
    pub ajustes: &'a Ajustes,
    pub reglas: &'a [Regla],
    pub respuestas: &'a [Respuesta],
    pub vehiculos: &'a [Vehiculo],
    /// Lo que ya se le contestó solo hoy.
    pub dichos: &'a [String],
    /// Para no usar siempre la misma de varias respuestas guardadas.
    pub turno: usize,
    /// Frases reales y el tema que piden: para entender lo que las reglas fijas no reconocen.
    pub casos: &'a [orbita_datos::casos::Caso],
    /// Ahora se recibe a los clientes en persona (horario de visitas).
    pub citas: bool,
    /// Fuera del horario de atención: se contesta, pero solo información (`horario.rs`).
    pub solo_informa: bool,
    /// Segundos desde 1970.
    pub ahora: i64,
    /// Las frases que el dueño cambió (`frases.rs`).
    pub frases: &'a [(String, String)],
    /// Cuánto contestan a cada forma de decirlo.
    pub ganchos: &'a Ganchos,
    /// Qué tantas ganas de comprar se le notan, de 0 a 100.
    pub interes: i32,
    /// La visita que ya tiene por delante: segundos desde 1970 y si está confirmada.
    pub cita: Option<(i64, bool)>,
    /// Ya se le mandó el PDF general alguna vez.
    pub catalogo_dado: bool,
    /// Ya vio todo lo que hay, en PDF o en fotos: los carros que llegaron después. `None`: todavía no lo ha visto entero.
    pub visto: Option<&'a [i64]>,
    /// Lo que ya contestó una persona y el catálogo no trae (`saberes.rs`).
    pub saberes: &'a [Saber],
    /// Lo que entendió la red neuronal cuando nada más lo entendió (`lectura.rs`).
    pub leido: Option<Intencion>,
    /// Lo que está reservando o pagando.
    pub tratos: &'a [Trato],
    /// Las fotos que mandó hace poco: las que ya son un comprobante y las que no se sabe.
    pub imagenes: &'a [Imagen],
}

pub static SIN_GANCHOS: LazyLock<Ganchos> = LazyLock::new(Ganchos::new);

/// Acompañan a otra pregunta, pero solas no bastan para saber qué contestar.
fn acompana(i: Intencion) -> bool {
    matches!(i, Intencion::Interes | Intencion::Presupuesto | Intencion::Tipo)
}

/// «¿Cuánto me dan por la moto?» … «quiero el Megane, ¿puedo ir mañana?»: lo primero lo dice el dueño y se le avisa; lo que pidió después se
/// contesta igual. Antes una sola cosa sin respuesta dejaba muda toda la charla (23-dic).
fn lo_que_si_se_sabe(s: &Situacion, duda: Contestacion) -> Contestacion {
    // Con dinero de por medio, o si no se oyó bien un audio, no se salta nada: lo ve una persona entero.
    const NO: [&str; 5] = ["Habla de un pago", "o un pago", "comprobante", "audio", "abono"];
    let pendientes = hilo::de_ahora(s.historia).len();
    let motivo = duda.omitida.clone().unwrap_or_default();
    if pendientes < 2 || duda.ayuda.is_none() || NO.iter().any(|x| motivo.contains(x)) {
        return duda;
    }
    // Del más nuevo al más viejo: se van dejando fuera los primeros que mandó.
    for quedan in (1..pendientes).rev() {
        let sin: Vec<Linea> = s.historia[..quedan].iter().chain(&s.historia[pendientes..]).cloned().collect();
        let dice: Vec<&str> = sin[..quedan].iter().filter_map(|l| l.texto.as_deref()).collect();
        let pide = detectar_juntos(&dice);
        // De una historia larga no se saca un pedido suelto.
        if dice.iter().any(|t| t.split_whitespace().count() > 12) || pide.iter().all(|i| i.es_social() || matches!(i, Intencion::Cambio | Intencion::Vende | Intencion::Despues)) {
            continue;
        }
        let c = responder(&Situacion { historia: &sin, ..*s });
        if c.omitida.is_none() && c.ayuda.is_none() {
            return Contestacion { aviso: c.aviso.clone().or(Some(motivo)), pausa: duda.pausa, pausa_de: duda.pausa_de, ..c };
        }
    }
    duda
}

pub fn contestar(s: &Situacion) -> Contestacion {
    let mut c = responder(s);
    if c.omitida.is_some() {
        c = lo_que_si_se_sabe(s, c);
        c = crate::maestro::lo_averiguo(s, c);
        c = siempre_algo(s, c);
    }
    if lo_suyo::es_ella(s) {
        c.texto = lo_suyo::en_femenino(&c.texto);
    }
    // Puso un día para venir, con hora o sin ella: el dueño se entera siempre. Antes solo avisaba si decía la hora, y casi nadie la dice (23-dic).
    if let Some((dia, minuto)) = c.cita.filter(|_| c.omitida.is_none() && c.ayuda.is_none() && s.ajustes.citas_solas) {
        let (hoy, _) = s.ajustes.local(s.ahora);
        let ya_se_sabia = minuto.is_none() && c.otros.is_empty() && s.cita.is_some_and(|(para, _)| s.ajustes.local(para).0 == dia);
        let venir = negociar::aviso_de_cita(s, dia, minuto, &c.otros);
        c.aviso = match c.aviso.take() {
            Some(a) if a.contains(&decir_dia(dia, hoy)) => Some(a),
            // El nombre de la regla («Quiere venir») no dice qué día.
            Some(a) if !s.reglas.iter().any(|r| r.nombre == a) => Some(format!("{venir}. {a}")),
            _ if ya_se_sabia => None,
            _ => Some(venir),
        };
    }
    // Si se entendió gracias a la base de casos, se anota cuál: así se sabe qué casos sirven.
    if c.caso.is_none() && c.omitida.is_none() {
        let textos: Vec<&str> = hilo::de_ahora(s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
        if detectar_juntos(&textos).is_empty() {
            c.caso = crate::casos::reconocer(&textos.join(" "), s.casos).map(|x| x.id);
        }
    }
    c = crate::sabido::revisar(con_el_que_nombra(con_lo_que_falta(negociar::con_reserva(c, s), s), s), s);
    c = crate::anotado::revisar(c, s);
    c = crate::horario::de_noche(crate::horario::con_la_visita(c, s), s);
    // El primer mensaje lleva quién le escribe, lo arme la regla que lo arme: a quien preguntó por un envío o puso el día se le contestaba sin presentarse
    // (simulacro del 24-dic).
    if s.primero && c.omitida.is_none() && !c.texto.is_empty() && !["{presentacion}", "{saludo}", "{asesor} de"].iter().any(|x| c.texto.contains(x)) {
        c.texto = format!("{{saludo}}{{presentacion}}. {}", c.texto);
    }
    if c.cita.is_none() && s.cita.is_none() {
        let textos: Vec<&str> = hilo::de_ahora(s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
        let (hoy, _) = s.ajustes.local(s.ahora);
        c.seguir = plazo(&normalizar(&textos.join(" ")), hoy).filter(|_| textos.iter().map(|t| t.split_whitespace().count()).sum::<usize>() <= 25).or(c.seguir);
    }
    c
}

/// Cada cosa que pide, por separado: «el corsa cuánto y me lo traen?» son dos.
fn partir(t: &str) -> Vec<String> {
    let mut v: Vec<Vec<&str>> = vec![vec![]];
    for linea in t.lines() {
        for p in linea.split_whitespace() {
            let une = matches!(limpiar(p).as_str(), "y" | "e" | "pero" | "ademas" | "tambien");
            if une {
                v.push(vec![]);
                continue;
            }
            if let Some(u) = v.last_mut() {
                u.push(p);
            }
            if p.ends_with(['?', ';', '.', ',', '!']) {
                v.push(vec![]);
            }
        }
        v.push(vec![]);
    }
    v.into_iter().map(|p| p.join(" ")).filter(|p| p.chars().any(char::is_alphanumeric)).collect()
}

/// «¿El Corsa cuánto, y me lo traen?»: se le contestaba la entrega y no el precio. Lo que pidió y la respuesta no toca se le contesta también, en su propio mensaje (quinta
/// tanda del simulacro, 24-dic). Una cosa más, no todas; y nunca dinero, citas ni lo que ve una persona.
fn con_lo_que_falta(c: Contestacion, s: &Situacion) -> Contestacion {
    use Intencion::{Cambio, Credito, Deuda, Horario, Papeles, Precio, Ubicacion};
    if c.omitida.is_some() || c.texto.is_empty() || c.ayuda.is_some() || c.trato.is_some() || c.aparta.is_some() || c.cita.is_some() || c.entrega || c.calma {
        return c;
    }
    let pendientes = hilo::de_ahora(s.historia);
    let textos: Vec<&str> = pendientes.iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    let trozos: Vec<String> = textos.iter().flat_map(|t| partir(t)).collect();
    if trozos.len() < 2 || textos.iter().map(|t| t.split_whitespace().count()).sum::<usize>() > 40 {
        return c;
    }
    let mia = normalizar(&c.texto);
    let hay = |v: &[&str]| v.iter().any(|x| mia.contains(x));
    static HORA: LazyLock<Regex> = LazyLock::new(|| patron(r"\d{1,2}:\d{2}"));
    let una_ficha = matches!(c.adjunto, Some(Adjunto::Vehiculo(_) | Adjunto::Fotos(_)));
    let con_precios = una_ficha || c.texto.contains('$') || matches!(c.adjunto, Some(Adjunto::Opciones(_) | Adjunto::Todas | Adjunto::Catalogo | Adjunto::Economicos(_)));
    let direccion = frase("direccion", s, &[]).and_then(|d| natural::oraciones(&d.0).into_iter().next()).map(|d| normalizar(&d)).unwrap_or_default();
    let ya = |i: Intencion| match i {
        Precio => con_precios || hay(&["conversamos", "negociable", "descuento"]),
        Deuda => una_ficha || hay(&["matricula", "debe "]),
        Ubicacion => (!direccion.is_empty() && mia.contains(direccion.trim_end_matches('.'))) || hay(&["mapa", "terminal", "metro", "entrega", "llevamos"]),
        Horario => HORA.is_match(&mia) || hay(&["atiendo", "abro"]),
        Cambio => hay(&["parte de pago", "recib", "vender", "viendol", "traigal", "trael", "compramos", "cuanto te damos", "cuanto le damos"]),
        Credito => hay(&["contado", "financ", "credito"]),
        Papeles => hay(&["papel", "traspaso", "notari", "a su nombre", "a tu nombre", "placa"]),
        _ => true,
    };
    let nombra = |t: &str| !catalogo::que_le_interesa(&[t], None, s.vehiculos).is_empty();
    let pregunta = |t: &str| {
        let v: Vec<Intencion> = detectar(t).into_iter().filter(|i| matches!(i, Cambio | Credito | Deuda | Horario | Papeles | Precio | Ubicacion)).collect();
        // «El corsa cuánto»: el precio, sin el verbo.
        if v.is_empty() && limpiar(t).ends_with("cuanto") && nombra(t) { vec![Precio] } else { v }
    };
    // «El Lada, ¿cuánto cuesta y cuánto debe?», con tres Lada: van las fotos con precio, y lo que debe cada uno (sexta tanda del simulacro, 24-dic).
    if let Some(Adjunto::Opciones(ids)) = &c.adjunto
        && ids.len() <= 4
        && !ya(Deuda)
        && trozos.iter().any(|t| pregunta(t).contains(&Deuda))
    {
        let datos: Vec<String> = ids.iter().filter_map(|id| s.vehiculos.iter().find(|v| v.id == *id)).map(|v| capital(&en_una_linea(v).replacen(&catalogo::hablado(v), &catalogo::sin_confundir(v, s.vehiculos), 1))).collect();
        let mut p: Vec<String> = c.texto.split("\n\n").map(str::to_owned).collect();
        let i = p.iter().rposition(|x| !x.contains('?')).map_or(0, |i| i + 1);
        p.insert(i, datos.join("\n"));
        return Contestacion { texto: p.join("\n\n"), ..c };
    }
    let Some((donde, suelta)) = trozos.iter().enumerate().find(|(_, t)| pregunta(t).into_iter().any(|i| !ya(i))) else { return c };
    // «Cuánto vale», y el carro lo dijo en la otra mitad.
    let suelta = match trozos.iter().find(|t| nombra(t)) {
        Some(cual) if !nombra(suelta) && pregunta(suelta).iter().any(|i| matches!(i, Precio | Deuda | Papeles)) => format!("{cual} {suelta}"),
        _ => suelta.clone(),
    };
    let mut h: Vec<Linea> = s.historia[pendientes.len()..].to_vec();
    h.insert(0, Linea { texto: Some(suelta), propio: false, tipo: "texto".into(), fecha: s.historia[0].fecha });
    let otra = responder(&Situacion { historia: &h, primero: false, ..*s });
    if otra.omitida.is_some() || otra.ayuda.is_some() || otra.trato.is_some() || otra.cita.is_some() || otra.aparta.is_some() || otra.entrega
        || matches!(otra.adjunto, Some(Adjunto::Todas | Adjunto::Catalogo | Adjunto::Economicos(_))) || (otra.adjunto.is_some() && c.adjunto.is_some())
    {
        return c;
    }
    // De la otra, lo que contesta: ni otra pregunta ni otra invitación.
    let invita = |p: &str| { let p = normalizar(p); p.contains('?') || ["ven a ver", "venga a ver", "te espero", "le espero", "ven manana", "venga manana", "mandame", "mandeme"].iter().any(|x| p.contains(x)) };
    let limpio = otra.texto.replace("{saludo}{presentacion}. ", "");
    let suyas: Vec<&str> = limpio.split("\n\n").filter(|p| !p.trim().is_empty() && !invita(p) && !mia.contains(normalizar(p).trim_end_matches('.'))).take(2).collect();
    if suyas.is_empty() {
        return c;
    }
    let (saluda, resto) = match c.texto.strip_prefix("{saludo}{presentacion}. ") {
        Some(r) => ("{saludo}{presentacion}. ", r.to_owned()),
        None => ("", c.texto.clone()),
    };
    // Lo que preguntó primero, primero; si no, antes de la pregunta o la invitación con que se cierra.
    let texto = if donde == 0 || otra.adjunto.is_some() {
        format!("{saluda}{}\n\n{resto}", suyas.join("\n\n"))
    } else {
        let mut p: Vec<&str> = resto.split("\n\n").collect();
        let i = p.iter().rposition(|x| !invita(x)).map_or(0, |i| i + 1);
        p.splice(i..i, suyas);
        format!("{saluda}{}", p.join("\n\n"))
    };
    Contestacion { texto: una_pregunta(&texto), adjunto: c.adjunto.clone().or(otra.adjunto), aviso: c.aviso.clone().or(otra.aviso), pregunta: c.pregunta.clone().or(otra.pregunta), citas: vec![], ..c }
}

/// Ya se le enseñó ese en esta charla: con foto, con su ficha o por escrito.
pub(crate) fn ya_lo_vio(s: &Situacion, v: &Vehiculo) -> bool {
    s.historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).any(|t| catalogo::que_le_interesa(&[t], None, s.vehiculos).iter().any(|x| x.0.id == v.id))
}

/// «Vivo en Chone y me gusta el azul», «me gusta el Megane, lo converso con mi esposa»: además de contestarle eso, van sus fotos si todavía no lo vio. Es lo que vino
/// a buscar, y se quedaba sin verlo (simulacro del 24-dic).
fn con_el_que_nombra(c: Contestacion, s: &Situacion) -> Contestacion {
    use Intencion::{Despues, Disponible, Interes, Viaje, Visita};
    if c.omitida.is_some() || c.texto.is_empty() || c.adjunto.is_some() || c.cita.is_some() || c.trato.is_some() || c.ayuda.is_some() || c.aparta.is_some() || s.cita.is_some() || !s.abierto {
        return c;
    }
    let textos: Vec<&str> = hilo::de_ahora(s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    let pide = detectar_juntos(&textos);
    if !pide.iter().any(|i| matches!(i, Interes | Viaje | Disponible | Visita)) || !pide.iter().all(|i| i.es_social() || matches!(i, Despues | Disponible | Interes | Viaje | Visita)) || (textos.iter().any(|t| t.contains('?')) && !pide.contains(&Viaje)) {
        return c;
    }
    let nuevos: Vec<&str> = textos.iter().rev().copied().collect();
    let [(v, "nombrado")] = catalogo::que_le_interesa(&nuevos, None, s.vehiculos)[..] else { return c };
    if v.estado != "disponible" || ya_lo_vio(s, v) || (v.tarjeta.is_none() && v.fotos.is_empty()) {
        return c;
    }
    let entrada = entrar_en_tema(pregunta_si_hay(&textos), true, s.turno).trim_end();
    let (antes, resto) = match c.texto.strip_prefix("{saludo}{presentacion}. ") {
        Some(r) => ("{saludo}{presentacion}. ", r.to_owned()),
        None => ("", c.texto.clone()),
    };
    Contestacion { texto: format!("{antes}{entrada}\n\n{resto}"), adjunto: Some(Adjunto::Vehiculo(v.id)), citas: vec![], ..c }
}

/// Qué pide el cliente en lo que escribió sin contestar: lo de las reglas, o lo de la base de casos si las reglas no lo
/// entienden (con el caso usado), o «disponible» si solo nombra un vehículo o elige uno de los mostrados.
pub fn entender<'a>(s: &Situacion<'a>, textos: &[&str]) -> (Vec<Intencion>, Option<&'a orbita_datos::casos::Caso>) {
    if let Some(i) = s.leido {
        return (vec![i], None);
    }
    let mut pide = detectar_juntos(textos);
    let mut caso = None;
    // «¿Qué día le queda bien?» … «el domingo sí»: pone el día. Una frase parecida de otro cliente preguntaba por el horario (simulacro del 24-dic).
    if pide.iter().all(|i| i.es_social())
        && !textos.iter().any(|t| t.contains('?'))
        && matches!(hilo::pregunta_pendiente(s.historia), Some(Pregunta::Dia | Pregunta::Venir))
        && textos.iter().map(|t| t.split_whitespace().count()).sum::<usize>() <= 6
        && cuando(&normalizar(&textos.join(" ")), 0).is_some_and(|c| c.dia.is_some())
        && !pide.contains(&Intencion::No)
    {
        return (vec![Intencion::Dia], None);
    }
    // «¿El precio ya incluye todo?» pregunta por los papeles y el traspaso.
    if textos.iter().any(|t| { let t = normalizar(t); ["incluye todo", "incluido todo", "todo incluido", "con todo incluido", "ya con todo?"].iter().any(|x| t.contains(x)) }) {
        pide.retain(|i| !matches!(i, Intencion::Precio | Intencion::Tecnico | Intencion::Disponible));
        if !pide.contains(&Intencion::Papeles) {
            pide.push(Intencion::Papeles);
        }
    }
    // Las reglas fijas no lo entienden: se busca en la base de casos una frase real que se le parezca sin duda.
    if pide.is_empty()
        && let Some(c) = crate::casos::reconocer(&textos.join(" "), s.casos)
    {
        caso = Some(c);
        if let Some(i) = Intencion::leer(&c.tema) {
            pide = vec![i];
        }
    }
    // «¿Aceptas un Golf del 95?»: ofrece el suyo, aunque no diga «mi carro».
    if !pide.contains(&Intencion::Cambio)
        && textos.iter().any(|t| normalizar(t).split_whitespace().any(|p| p.starts_with("acept") || p.starts_with("recib")) && modelos::modelo(t).is_some())
    {
        pide.retain(|i| i.es_social());
        pide.push(Intencion::Cambio);
    }
    // «¿Tienes automáticos?», «el más económico en gasolina»: dice cómo lo busca. No pregunta el dato de ninguno (simulacro del 24-dic).
    if pide.contains(&Intencion::Tipo) && pide.contains(&Intencion::Tecnico) && catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty() && textos.iter().any(|t| orbita_intenciones::campos::campos(t).is_empty() || recomendar::pide_uno_asi(&[*t])) {
        pide.retain(|i| *i != Intencion::Tecnico);
    }
    // «Que sea fácil de manejar» no pide una prueba de manejo, y «¿dan garantía de motor y caja?» pregunta por la garantía, no cómo está (24-dic).
    static COMO_ES: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(facil|suave|comod\w|dificil|aprend\w+|sabe|se) (de |a )?manejar\b"));
    if pide.contains(&Intencion::Prueba) && textos.iter().any(|t| COMO_ES.is_match(&normalizar(t))) {
        pide.retain(|i| *i != Intencion::Prueba);
    }
    if pide.contains(&Intencion::Garantia) {
        pide.retain(|i| !matches!(i, Intencion::Estado | Intencion::Tecnico));
    }
    // «¿Qué compresión tiene el motor?», «¿de qué medida son las llantas?»: un dato que se consulta, no cómo está (caso 23 del dueño, 25-dic).
    if textos.iter().any(|t| orbita_intenciones::asunto(t) == Some("medidas")) {
        pide.retain(|i| !matches!(i, Intencion::Estado | Intencion::Tecnico));
        if !pide.contains(&Intencion::Dato) {
            pide.push(Intencion::Dato);
        }
    }
    // «Tengo 2.500 en efectivo»: dice cuánto tiene, no pregunta cómo se paga (simulacro del 24-dic).
    if pide.contains(&Intencion::Presupuesto) && pide.contains(&Intencion::Contado) && !textos.iter().any(|t| t.contains('?')) {
        pide.retain(|i| *i != Intencion::Contado);
    }
    // «Páseme los que vengan con aire»: busca uno así, no pregunta por el que está viendo.
    if textos.iter().any(|t| recomendar::pide_con_aire(&normalizar(t))) {
        pide.retain(|i| i.es_social());
        pide.push(Intencion::Tipo);
    }
    // «Busco un 4x4» también; «¿ese es 4x4?» sí pregunta por uno.
    if textos.iter().any(|t| recomendar::pide_4x4(&normalizar(t)) && !orbita_intenciones::campos::campos(t).contains(&orbita_intenciones::campos::Campo::Traccion)) {
        pide.retain(|i| *i != Intencion::Tecnico);
        if !pide.contains(&Intencion::Tipo) {
            pide.push(Intencion::Tipo);
        }
    }
    // «Un corsa»: con solo nombrarlo está preguntando por él.
    if pide.iter().all(|i| i.es_social()) && !catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty() {
        pide = vec![Intencion::Disponible];
    }
    // «208», hablando de Peugeot; «el cerato», que no está: nombra uno, lo haya o no.
    if pide.iter().all(|i| i.es_social()) && textos.iter().map(|t| t.split_whitespace().count()).sum::<usize>() <= 8 && pedidos::modelo_que_nombra(s.historia, textos).is_some() {
        pide = vec![Intencion::Disponible];
    }
    // «El plomo», «el de 3.690», y nada más: también señala uno.
    if pide.iter().all(|i| i.es_social()) && por_senas(s, textos).is_some() {
        pide = vec![Intencion::Disponible];
    }
    // «Sí, por favor» a «el Corsa lo tengo todavía»: no se le preguntó nada, pero quiere saber de ese.
    if pide.contains(&Intencion::Si)
        && pide.iter().all(|i| i.es_social())
        && !pide.contains(&Intencion::Cortesia)
        && textos.iter().any(|t| normalizar(t).contains("por favor"))
        && hilo::pregunta_pendiente(s.historia).is_none()
        && hilo::mostrados(s.historia, s.vehiculos).len() == 1
    {
        pide = vec![Intencion::Tecnico];
    }
    // «Sí está en el catálogo el corsita» … «sí, por favor»: quiere ver los que se le acaban de nombrar, aunque sean dos.
    if pide.contains(&Intencion::Si) && pide.iter().all(|i| i.es_social()) && !pide.contains(&Intencion::Cortesia) && hilo::pregunta_pendiente(s.historia).is_none() {
        let mios: Vec<&str> = s.historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio && l.tipo == "texto").filter_map(|l| l.texto.as_deref()).collect();
        let nombrados = catalogo::que_le_interesa(&mios, None, s.vehiculos).into_iter().filter(|x| x.0.estado == "disponible").count();
        if textos.iter().any(|t| normalizar(t).contains("favor")) && (1..=3).contains(&nombrados) {
            pide = vec![Intencion::Disponible];
        }
    }
    // «El segundo», justo después de preguntarle cuál de varios: elige uno.
    if pide.iter().all(|i| i.es_social())
        && textos.iter().any(|t| cual_de_ellos(&normalizar(t)).is_some())
        && hilo::mostrados(s.historia, s.vehiculos).len() > 1
    {
        pide = vec![Intencion::Disponible];
    }
    // «Solo quiero 1.4 nomás», «3 puertas», «muchos años», «manual»: dice cómo lo quiere.
    // «¿Qué carros rojos tiene?», «mándeme los 1.6»: pide los que sean así, se diga como se diga (dueño, 25-dic).
    let los_asi = recomendar::pide_los_que_sean_asi(textos)
        && pide.iter().all(|i| i.es_social() || matches!(i, Intencion::Disponible | Intencion::Interes | Intencion::Catalogo | Intencion::Fotos | Intencion::Tecnico | Intencion::Dato | Intencion::Tipo))
        && catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty()
        && !textos.iter().any(|t| es_suyo(&normalizar(t)));
    if los_asi || pide.iter().all(|i| i.es_social()) && recomendar::pide_uno_asi(textos) {
        pide = vec![Intencion::Tipo];
    }
    // «Sí», «claro», «ok»: contesta a lo que se le acaba de preguntar. Con las gracias, se despide.
    if pide.contains(&Intencion::Si)
        && pide.iter().all(|i| matches!(i, Intencion::Si | Intencion::Saludo))
        && let Some(p) = hilo::pregunta_pendiente(s.historia)
    {
        match p {
            Pregunta::Venir | Pregunta::Dia => pide = vec![Intencion::Visita],
            Pregunta::Ofrece => pide = vec![Intencion::Tecnico],
            Pregunta::Interes => pide = vec![Intencion::Interes],
            Pregunta::Otra => {}
        }
    }
    // «El lunes viajo para allá», de quien vive lejos: pone el día en que viene. No pregunta nada del viaje (simulacro, 24-dic).
    if pide.contains(&Intencion::Viaje) && pide.iter().all(|i| i.es_social() || matches!(i, Intencion::Viaje | Intencion::Interes)) {
        static VIAJA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(viaj(o|amos|are|aremos|aria)|salgo|voy|vamos|subo|bajo|estoy|estare|llego)\b"));
        let t = normalizar(&textos.join(" "));
        let para_aca = viaje::vive_lejos(s) || [" para alla", " hacia alla", " a quito", " para quito", " en quito"].iter().any(|x| t.contains(x));
        if para_aca && VIAJA.is_match(&t) && cuando(&t, 0).is_some_and(|c| c.dia.is_some()) && !textos.iter().any(|t| t.contains('?')) && !["no puedo", "no voy", "no podre", "no alcanzo"].iter().any(|x| t.contains(x)) {
            pide = vec![Intencion::Dia];
        }
    }
    // «Mañana a las 10 voy», «ya mi bro mañana estare por ahi»: pone el día o la hora y dice que viene, en el orden que sea. Si se le
    // acaba de invitar, basta con el día: «ya mi pana, mañana».
    if pide.iter().all(|i| i.es_social()) {
        let t = normalizar(&textos.join(" "));
        let niega = ["no voy", "no puedo", "no ire", "no podre", "no alcanzo"].iter().any(|x| t.contains(x));
        if !niega && cuando(&t, 0).is_some_and(|c| c.dia.is_some() || c.minuto.is_some()) && (viene(&t) || solo_dice_cuando(&t) && negociar::se_le_invito(s)) {
            pide = vec![Intencion::Dia];
        }
    }
    // Se le preguntó cuándo y contesta solo con el día o la hora, aunque sea con palabras sueltas.
    if pide.iter().all(|i| i.es_social())
        && matches!(hilo::pregunta_pendiente(s.historia), Some(Pregunta::Dia | Pregunta::Venir))
        && cuando(&normalizar(&textos.join(" ")), 0).is_some_and(|c| c.dia.is_some() || c.minuto.is_some())
    {
        pide = vec![Intencion::Dia];
    }
    (pide, caso)
}

/// Señala uno sin nombrarlo: por el color o por el precio.
pub(crate) fn por_senas<'a>(s: &Situacion<'a>, textos: &[&str]) -> Option<&'a Vehiculo> {
    por_color(s, textos).or_else(|| por_precio(s, textos))
}

/// «El de 3.690», «el que está en 3900»: solo uno cuesta eso.
fn por_precio<'a>(s: &Situacion<'a>, textos: &[&str]) -> Option<&'a Vehiculo> {
    let t = normalizar(&textos.join(" "));
    if ![" el de ", " la de ", " ese de ", " esa de ", " del de ", " el que ", " la que ", " el que esta en "].iter().any(|x| format!(" {t} ").contains(x)) {
        return None;
    }
    let cifras = catalogo::cifras(&t);
    let mut v = s.vehiculos.iter().filter(|v| v.estado == "disponible" && v.precio.is_some_and(|p| cifras.contains(&p)));
    v.next().filter(|_| v.next().is_none())
}

/// «El plomo», «la roja»: un color con artículo señala uno de los que se nombraron en la conversación o, si no se ha nombrado
/// ninguno de ese color, el único que hay.
fn por_color<'a>(s: &Situacion<'a>, textos: &[&str]) -> Option<&'a Vehiculo> {
    const SENALA: [&str; 8] = ["el", "la", "ese", "esa", "este", "esta", "del", "al"];
    let dice: Vec<String> = textos
        .iter()
        .flat_map(|t| {
            let t = limpiar(t);
            let p: Vec<&str> = t.split(' ').collect();
            p.windows(2).filter(|w| SENALA.contains(&w[0])).map(|w| w[1].to_owned()).collect::<Vec<_>>()
        })
        .collect();
    let de_ese: Vec<&Vehiculo> = s
        .vehiculos
        .iter()
        .filter(|v| v.estado == "disponible" && v.color.as_deref().is_some_and(|c| dice.iter().any(|d| catalogo::de_color(d, c))))
        .collect();
    if de_ese.is_empty() {
        return None;
    }
    let nombrados: Vec<i64> =
        s.historia.iter().filter_map(|l| l.texto.as_deref()).flat_map(|t| catalogo::que_le_interesa(&[t], None, s.vehiculos)).map(|x| x.0.id).collect();
    let hablados: Vec<&Vehiculo> = de_ese.iter().copied().filter(|v| nombrados.contains(&v.id)).collect();
    match (&hablados[..], &de_ese[..]) {
        ([uno], _) | ([], [uno]) => Some(uno),
        _ => None,
    }
}

/// Dice que viene, con todas las formas de decirlo: «voy», «le caigo», «estaré por ahí», «me doy una vuelta». Recibe el texto normalizado.
fn viene(t: &str) -> bool {
    static COMO: LazyLock<Regex> = LazyLock::new(|| {
        patron(
            r"\b(voy|vamos|ire|iremos|iria|iriamos|paso|pasamos|pasare|pasaremos|llego|llegamos|llegare|llegaremos|llegaria|caigo|caemos|caere|asomo|asomare|asomarme|acerco|acercamos|acercare|acercaremos|visito|visitamos|visitare|visitaremos)\b|\b(ahi|alla|alli|aca) (le |les |ya |yo |si )*(estoy|estamos|estare|estaremos)\b|\b(estoy|estamos|estare|estaremos|estaria|ando|andamos|andare) (por )?(ahi|alla|alli|aca|su patio|el patio|su local|el local|es[oe]s? (lados?|rumbos?|sector))\b|\bnos (vemos|veremos)\b|\b(le|se|te) (lo |la )?(llevo|llevamos|traigo|traemos)\b|\b(lo |la )?(retiro|recojo|retiramos|recogemos)\b|\b(a|para) (retirar|recoger)(lo|la)?\b|\b(una vuelt(a|ita)|un (salto|brinco))\b|\bsin falta\b",
        )
    });
    COMO.is_match(t)
}

/// Habla de venir, aunque sea como posibilidad. Recibe el texto normalizado.
pub(crate) fn piensa_venir(t: &str) -> bool {
    viene(t)
        || t.split(|c: char| !c.is_alphanumeric()).any(|p| {
            matches!(
                p,
                "ir" | "pasar" | "subo" | "subir" | "bajo" | "bajar" | "puedo" | "podria" | "podemos" | "visitar" | "chance" | "descanso" | "sube" | "suba" | "vengo" | "venir" | "acercarme" | "acercarnos" | "vuelta" | "libre"
            )
        })
}

/// «el viernes 25 o el sábado 26».
pub(crate) fn o_juntos(v: &[String]) -> String {
    match v.split_last() {
        Some((ultimo, antes)) if !antes.is_empty() => format!("{} o {ultimo}", antes.join(", ")),
        _ => v.concat(),
    }
}

/// Con la visita puesta dice otro día: «mejor el martes, mañana trabajo». Se cambia. Se quedaba en el de antes, o callado (tanda T, 26-dic).
fn cambia_el_dia(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    static CAMBIA: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(mejor|cambi\w+|pas(emos|emoslo|arlo|ar) para|muev\w+|mov\w+|en vez de|en lugar de|preferi\w+|prefiero|que sea|dejemoslo para|dejem(os|e) para|no (puedo|voy a poder|alcanzo|podre)|trabajo|ocupad[oa]|se me (complic|presento|hizo)\w*)\b")
    });
    let (hoy, _) = s.ajustes.local(s.ahora);
    let t = normalizar(&textos.join(" "));
    let antes = s.ajustes.local(s.cita?.0).0;
    let [dia] = dias_que_nombra(&t, hoy)[..] else { return None };
    if dia == antes || dia < hoy || !CAMBIA.is_match(&t) || t.split_whitespace().count() > 20 || format!(" {} ", limpiar(&t)).contains(" o ") {
        return None;
    }
    if !pide.iter().all(|i| i.es_social() || matches!(i, Intencion::Dia | Intencion::Visita | Intencion::Interes | Intencion::Despues | Intencion::No)) {
        return None;
    }
    let d = poner_dia(s, textos)?;
    Some(Contestacion { texto: d.texto, gancho: d.gancho, cita: d.cita, etapa: Some("negociando"), aviso: d.cita.map(|(x, _)| format!("Cambió su visita: ahora viene {}", decir_dia(x, hoy))), ..Default::default() })
}

/// «El viernes o el sábado puedo»: dos o tres días. No se le hace escoger ni se le pregunta la hora: se le espera esos días, va la
/// dirección si no la tiene, y se le recuerda la mañana de cada uno (dueño, 22-dic).
fn dos_dias(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    let t = normalizar(&textos.join(" "));
    let (hoy, ahora) = s.ajustes.local(s.ahora);
    let viene = s.cita.is_some() || piensa_venir(&t) || matches!(hilo::pregunta_pendiente(s.historia), Some(Pregunta::Dia | Pregunta::Venir));
    if !viene || pide.iter().any(|i| matches!(i, Intencion::Horario | Intencion::Queja | Intencion::Descarte)) || cuando(&t, hoy).is_some_and(|c| c.minuto.is_some()) {
        return None;
    }
    let abre = |d: i64| s.ajustes.abre(d) && (d > hoy || ahora + 60 < s.ajustes.visitas(d).1);
    let mut dias: Vec<i64> = dias_que_nombra(&t, hoy).into_iter().filter(|d| abre(*d)).collect();
    // «Voy el sábado» … «o el domingo si no alcanzo»: valen los dos.
    if let ([uno], Some((para, _))) = (&dias[..], s.cita) {
        let (antes, n) = (s.ajustes.local(para).0, format!(" {} ", limpiar(&t)));
        let tambien = n.starts_with(" o ") || [" o el ", " o si no ", " si no alcanzo ", " si no puedo ", " sino el ", " tal vez el "].iter().any(|x| n.contains(x));
        if tambien && *uno != antes && abre(antes) {
            dias.push(antes);
        }
    }
    dias.sort_unstable();
    if !(2..=3).contains(&dias.len()) {
        return None;
    }
    let dichos: Vec<String> = dias.iter().map(|d| decir_dia(*d, hoy)).collect();
    let dias_dichos = o_juntos(&dichos);
    let mut l = dias_dichos.chars();
    let mayuscula: String = l.next().map(|c| c.to_uppercase().chain(l).collect()).unwrap_or_default();
    let (como, _) = crate::promesas::trato(s.historia);
    let (texto, gancho) = frase("cita_abierta", s, &[("{trato}", como), ("{dias}", &mayuscula)])?;
    if s.cita.is_some() && pide.iter().all(|i| i.es_social() || matches!(i, Intencion::Dia | Intencion::Visita | Intencion::Interes)) && ya_escrita(&texto, s) {
        return Some(omitir("Ya se le dijo que se le espera esos días"));
    }
    let texto = if pide.contains(&Intencion::Ubicacion) {
        format!("{texto}\n\n{}", frase("direccion", s, &[]).map(|x| x.0).unwrap_or_default()).trim().to_owned()
    } else {
        con_direccion(texto, s)
    };
    Some(Contestacion {
        texto: que_pregunte(texto, s),
        gancho,
        etapa: Some("negociando"),
        cita: Some((dias[0], None)),
        otros: dias[1..].to_vec(),
        ..Default::default()
    })
}

/// «En estos días le visito», «la próxima semana voy»: se le espera, sin pedirle el día. Insistir a quien ya dijo que viene cansa.
fn un_dia_de_estos(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    let t = format!(" {} ", limpiar(&textos.join(" ")));
    let vago = [
        " estos dias ", " un dia de estos ", " uno de estos dias ", " la proxima semana ", " la otra semana ", " la semana que viene ", " entre semana ", " en la semana ", " cualquier rato ", " cuando pueda ", " cuando tenga tiempo ",
    ];
    let viene = piensa_venir(&t) || pide.iter().any(|i| matches!(i, Intencion::Visita | Intencion::Dia)) || negociar::se_le_invito(s) || matches!(hilo::pregunta_pendiente(s.historia), Some(Pregunta::Dia | Pregunta::Venir));
    let lejos = plazo(&t, s.ajustes.local(s.ahora).0).is_some_and(|d| d > s.ajustes.local(s.ahora).0 + 2);
    let otra_cosa = pide.iter().any(|i| !i.es_social() && !matches!(i, Intencion::Visita | Intencion::Dia | Intencion::Despues | Intencion::Prueba));
    if s.cita.is_some() || otra_cosa || !viene || !(lejos || vago.iter().any(|x| t.contains(x))) || t.contains(" no puedo ") || t.contains(" no voy ") {
        return None;
    }
    let (como, _) = crate::promesas::trato(s.historia);
    let (texto, gancho) = frase("visita_vaga", s, &[("{trato}", como)]).filter(|x| !ya_escrita(&x.0, s))?;
    Some(Contestacion { texto: con_direccion(texto, s), gancho, calma: true, etapa: Some("negociando"), ..Default::default() })
}

/// «Algo económico», sin decir cuánto: las fotos de todos los de cinco mil para abajo (o lo que diga el dueño), y cuánto presupuesta.
fn economicos(s: &Situacion, textos: &[&str], pide: &[Intencion], busca: bool) -> Option<Contestacion> {
    let g = recomendar::gusto(s.historia);
    if !busca || !g.barato || g.cuanto_precisa() > 0 || !pide.iter().all(|i| i.es_social() || matches!(i, Intencion::Tipo | Intencion::Catalogo | Intencion::Interes | Intencion::Disponible)) {
        return None;
    }
    let tope: i64 = frase("economico_hasta", s, &[])?.0.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok()?;
    let a = Adjunto::Economicos(tope);
    if todas(s.vehiculos).iter().filter(|v| v.precio.is_some_and(|p| p <= tope)).count() < POCAS || s.dichos.contains(&nombre(&a, s.vehiculos)) {
        return None;
    }
    let (texto, gancho) = frase("los_economicos", s, &[("{tope}", &catalogo::miles(tope))])?;
    Some(Contestacion { texto: saludando(s, textos, &texto), gancho, adjunto: Some(a), etapa: Some("interesado"), ..Default::default() })
}

/// «Este quiero», «entre estos dos»: señaló dos o tres. Se le dice lo de cada uno, corto, y se le invita a verlos.
fn entre_varios(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    if !pide.iter().all(|i| i.es_social() || matches!(i, Intencion::Disponible | Intencion::Interes | Intencion::Precio | Intencion::Tecnico)) || s.cita.is_some() {
        return None;
    }
    let mut van: Vec<&Vehiculo> = vec![];
    for t in textos {
        // Cada mensaje señala el suyo; uno que encaja en varios no dice cuál. «Me gusta el Twingo y el Megane» señala dos.
        let dichos = catalogo::que_le_interesa(&[*t], None, s.vehiculos);
        let n = format!(" {} ", limpiar(t));
        let gustan = dichos.len() == 1 || ([" gusta", " interesa", " quiero ", " llama la atencion ", " entre "].iter().any(|x| n.contains(x)) && n.contains(" y "));
        if gustan && dichos.len() <= 3 && dichos.iter().all(|x| x.1 == "nombrado") {
            for (v, _) in dichos {
                if !van.iter().any(|x| x.id == v.id) {
                    van.push(v);
                }
            }
        }
    }
    if !(2..=3).contains(&van.len()) || van.iter().any(|v| v.estado != "disponible") {
        return None;
    }
    // «Entre el Twingo y el Mille, ¿cuál gasta menos?»: eso, y no los datos de los dos.
    if let Some(c) = cual_de_esos(s, &format!(" {} ", limpiar(&textos.join(" "))), &van) {
        return Some(Contestacion { texto: saludando(s, textos, &c.texto), ..c });
    }
    let datos = van.iter().map(|v| en_una_linea(v)).collect::<Vec<_>>().join("\n\n");
    let (texto, gancho) = frase("entre_varios", s, &[("{datos}", &datos)]).filter(|x| !ya_escrita(&x.0, s))?;
    Some(Contestacion { texto, gancho, etapa: Some("negociando"), ..Default::default() })
}

/// «El Chevrolet Corsa 2004 está en $4.300 y debe $119 de matrícula»: para comparar dos.
pub(crate) fn en_una_linea(v: &Vehiculo) -> String {
        let precio = v.precio.map(|p| format!(" está en ${}", catalogo::miles(p))).unwrap_or_default();
        // «Matrícula pagada hasta 2025. Debe $119, que se pagan aparte» → «debe $119 de matrícula».
        let debe = v.matricula.as_deref().and_then(|m| {
            let n: String = m.split_once("Debe $")?.1.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
            (!n.is_empty()).then(|| format!(" y debe ${} de matrícula", n.trim_end_matches('.')))
        });
        let al_dia = v.matricula.as_deref().is_some_and(|m| m.contains("No tiene valores pendientes")).then(|| " y no debe nada".to_owned());
        let n = catalogo::hablado(v);
        let mut l = n.chars();
        let n: String = l.next().map(|c| c.to_uppercase().chain(l).collect()).unwrap_or_default();
        format!("{n}{precio}{}", debe.or(al_dia).unwrap_or_default())
}

/// Los de hasta ese precio, el más cercano primero. Las motos, solo a quien mira motos.
pub(crate) fn por_ofrecer(s: &Situacion, tope: i64, motos: bool) -> Vec<i64> {
    let mut van: Vec<&Vehiculo> = s.vehiculos.iter().filter(|v| v.estado == "disponible" && v.moto == motos && v.precio.is_some_and(|p| p <= tope)).collect();
    van.sort_by_key(|v| tope - v.precio.unwrap_or(0));
    van.iter().take(4).map(|v| v.id).collect()
}

/// A quien dijo cómo lo quiere se le enseña, se le ofrece ayuda con el precio y se espera a que escriba (dueño, 22-dic).
fn con_invitacion(o: recomendar::Oferta, s: &Situacion) -> recomendar::Oferta {
    if !o.invita || o.opciones.is_empty() || s.cita.is_some() {
        return o;
    }
    let Some((t, _)) = frase(if o.opciones.len() == 1 { "invita_uno" } else { "invita_varios" }, s, &[]) else { return o };
    recomendar::Oferta { texto: format!("{}\n\n{t}", o.texto), ..o }
}

/// Se le preguntó si pudo venir. Si no, se vuelve a agendar; si sí, se anota y se averigua quién lo atendió: a veces lo atiende otro
/// vendedor y nadie supo que ya venía recomendado (dueño, 22-dic).
fn tras_la_visita(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    let t = format!(" {} ", limpiar(&textos.join(" ")));
    let hay = |v: &[&str]| v.iter().any(|x| t.contains(x));
    let antes = &s.historia[hilo::de_ahora(s.historia).len()..];
    let pregunto = |t: &String| {
        ["pudo venir", "pudiste venir", "pudo pasar", "pudiste pasar", "pudo acercarse", "pudiste acercarte", "estuve esperando", "le espere", "te espere", "puedo esperar", "preguntara por mi", "se te complico", "se le complico", "no vino", "no viniste", "vino al patio", "se acerco al patio", "paso por el patio", "acerco el dia de hoy"]
            .iter()
            .any(|x| t.contains(x))
    };
    let mias: Vec<String> = antes.iter().take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).map(normalizar).collect();
    let se_le_pregunto = mias.iter().any(pregunto);
    let no_fue = hay(&[" no fui ", " no fuimos ", " no he ido ", " no pude ir ", " no pude venir ", " no pase ", " no llegue ", " no asisti "]);
    let no_pudo = no_fue
        || hay(&[" no pude", " no alcance", " no he podido", " no logre", " no me dio tiempo", " se me complico", " se me hizo tarde", " no pudimos", " no me fue posible", " tuve un problema", " tuve una emergencia", " tuve que ", " me salio un ", " me salio una "]);
    // «No amigo, sí fui, pero no preguntó nadie»: lo que manda es que fue. Con la pregunta hecha se oye de más maneras.
    static FUE: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(si|claro que|pero|yo|ya|tambien) (si |yo |ya )?(fui|fuimos|pase|pasamos|estuve|estuvimos|vine|vinimos|asisti|asistimos|llegue|llegamos|me acerque|nos acercamos)\b|\b(fui|fuimos|pase|pasamos|estuve|estuvimos|vine|vinimos|asisti|asistimos|llegue|me acerque) (yo|pero|ayer|hoy|anteayer|nomas|alla|ahi|aca|al patio|al lugar|en el patio|por (alla|ahi|el patio)|el (lunes|martes|miercoles|jueves|viernes|sabado|domingo)|a ver\w*|con mi)\b")
    });
    let otro_lado = hay(&[" otro patio ", " otro lado ", " otro lugar ", " a mi casa ", " al trabajo ", " comprobante ", " foto ", " fotos ", " los datos ", " el numero ", " el pago ", " el deposito ", " la ubicacion "]);
    let si_vino = !otro_lado
        && (hay(&[
            " si fui ", " ya fui ", " si pase ", " ya pase ", " si estuve ", " ya estuve ", " fui ayer ", " fui hoy ", " pase hoy ", " pase ayer ", " estuve ahi ", " estuve alla ", " me atendio ", " me atendieron ", " si vine ",
            " si fuimos ", " ya fuimos ",
        ]) || (se_le_pregunto && FUE.is_match(t.trim())));
    let (como, _) = crate::promesas::trato(s.historia);
    let decir = |clave: &str| frase(clave, s, &[("{trato}", como)]).filter(|x| !ya_escrita(&x.0, s));
    let dice_si = pide.contains(&Intencion::Si) && pide.iter().all(|i| i.es_social()) && !pide.contains(&Intencion::No);
    // Qué le pareció: lo dice de una vez, o cuando se le pregunta cuál le gustó más.
    static NINGUNO: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(ninguno|ninguna|ningun carr\w+)\b|\b(no|nada|tampoco) (me |nos )?(gust\w+|convenc\w+|interes(o|aron)|llamo la atencion|llamaron la atencion|agrad\w+)|\bno (encontre|habia|hubo|vi|halle|encontramos|vimos) (nada|lo que|el que|uno que)\b|\bno (era|eran|es) lo que (busco|buscaba|quiero|queria|esperaba)\b")
    });
    static SIN_VERME: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\bnadie (me |nos )?(atendio|ayudo|paro bola|hizo caso|supo)\b|\b(mal|mala|pesima) (atencion|atendid\w*)\b|\batendieron (mal|feo)\b|\bde mal (genio|modo|humor)\b|\bno me (hicieron caso|pararon bola|atendieron|quisieron atender)\b|\b(las|sus) caras\b|\bno (le|lo|la|te) (encontre|halle|vi)\b|\bno (estaba|estuvo|estabas) (usted|ud|tu)\b|\busted no (estaba|estuvo)\b")
    });
    let cual_gusto = mias.iter().any(|t| t.contains("carrito fue el que mas"));
    let nuevos: Vec<&str> = textos.iter().rev().copied().collect();
    let gusto = || match catalogo::que_le_interesa(&nuevos, None, s.vehiculos)[..] {
        [(v, _), ..] if v.estado == "disponible" => Some(catalogo::hablado(v)),
        _ => None,
    };
    let contada = |clave: &str, v: Option<&str>| {
        let (texto, gancho) = frase(clave, s, &[("{trato}", como), ("{el_vehiculo}", v.unwrap_or_default())]).filter(|x| !ya_escrita(&x.0, s))?;
        Some(Contestacion { texto, gancho, etapa: Some("negociando"), ..Default::default() })
    };
    let que_dice = || {
        if SIN_VERME.is_match(t.trim()) && !cual_gusto {
            return contada("vino_sin_verme", None);
        }
        if NINGUNO.is_match(t.trim()) {
            return contada("vino_y_ninguno", None).map(|c| Contestacion { calma: true, ..c });
        }
        gusto().and_then(|v| contada("vino_y_le_gusto", Some(&v)))
    };
    if si_vino && !no_fue || (se_le_pregunto && dice_si && !no_pudo && !mias.iter().any(|t| t.contains("puedo esperar"))) {
        let c = que_dice().or_else(|| contada("si_vino", None))?;
        return Some(Contestacion { vino: true, aviso: Some("Dice que ya vino al patio: revisa quién lo atendió".into()), ..c });
    }
    // Contesta a «¿qué carrito fue el que más te gustó?». Si además pregunta algo, se le contesta eso.
    if cual_gusto
        && !textos.iter().any(|t| t.contains('?'))
        && pide.iter().all(|i| i.es_social() || matches!(i, Intencion::Interes | Intencion::Disponible | Intencion::Descarte | Intencion::Visita))
        && let Some(c) = que_dice()
    {
        return Some(c);
    }
    if mias.iter().any(|t| t.contains("vaya avisando cuando lleguen")) && (dice_si || hay(&[" avis", " actualice", " por favor ", " porfa", " me escribe ", " estare pendiente "])) && !pide.contains(&Intencion::No) {
        return contada("nuevos_te_aviso", None).map(|c| Contestacion { calma: true, etapa: Some("interesado"), ..c });
    }
    // Si dice otro día, ese queda anotado más abajo.
    let dice_dia = cuando(&normalizar(&textos.join(" ")), 0).is_some_and(|c| c.dia.is_some());
    let dice_no = !pide.is_empty() && pide.iter().all(|i| *i == Intencion::No);
    if !dice_dia && ((se_le_pregunto && (no_pudo || dice_no)) || (no_pudo && s.cita.is_some())) {
        let (texto, gancho) = decir("reagendar")?;
        return Some(Contestacion { texto, gancho, etapa: Some("negociando"), ..Default::default() });
    }
    None
}

/// Solo busca crédito, y aquí se vende de contado: se le dice con respeto y se aparta (dueño, 22-dic). Si ya dijo que tiene efectivo, se le
/// sigue atendiendo.
fn solo_credito(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Cambio, Contado, Credito, Dia, Oferta, Presupuesto, Vende, Visita};
    // Quien da el suyo en parte de pago no «solo busca crédito»: se le apartaría cuarenta días.
    if !pide.contains(&Credito) || pide.iter().any(|i| matches!(i, Cambio | Vende | Visita | Dia | Contado | Oferta)) || s.cita.is_some() || habla_del_suyo(s) {
        return None;
    }
    let (como, _) = crate::promesas::trato(s.historia);
    if recomendar::gusto(s.historia).dinero.is_some() || pide.contains(&Presupuesto) {
        // Con el vehículo y el presupuesto a la vista, lo que sigue lo arma el resto; aquí, solo si no pidió nada más.
        if !pide.iter().all(|i| i.es_social() || *i == Credito) {
            return None;
        }
        // «Tengo 1.500 de entrada»: para qué le alcanza de contado, con sus fotos.
        let tiene = recomendar::gusto(s.historia).dinero.and_then(|d| d.max.or(d.min)).map(i64::from);
        let van = tiene.map(|t| por_ofrecer(s, t * 11 / 10, false)).unwrap_or_default();
        if !van.is_empty()
            && let Some((texto, gancho)) = frase("con_eso_te_alcanza", s, &[("{trato}", como)]).filter(|x| !ya_escrita(&x.0, s))
        {
            return Some(Contestacion { texto: saludando(s, textos, &texto), gancho, adjunto: Some(Adjunto::Opciones(van)), etapa: Some("interesado"), ..Default::default() });
        }
        let (texto, gancho) = frase("tiene_efectivo", s, &[("{trato}", como)]).filter(|x| !ya_escrita(&x.0, s))?;
        let texto = saludando(s, textos, &con_sondeo(texto, s));
        return Some(Contestacion { texto, gancho, etapa: Some("interesado"), ..Default::default() });
    }
    // «Solo tengo 1.000 de entrada»: es lo que tiene. Decirle «con lo que tenga le digo cuál le alcanza» es no haberlo leído (quinta tanda del simulacro, 24-dic).
    if textos.iter().any(|t| normalizar(t).contains("entrada"))
        && let Some(tiene) = negociar::monto(&normalizar(&textos.join(" ")))
    {
        let van = por_ofrecer(s, tiene * 11 / 10, false);
        if !van.is_empty()
            && let Some((texto, gancho)) = frase("con_eso_te_alcanza", s, &[("{trato}", como)]).filter(|x| !ya_escrita(&x.0, s))
        {
            let texto = if van.len() == 1 { texto.replace("para estos:", "para este:") } else { texto };
            return Some(Contestacion { texto: saludando(s, textos, &texto), gancho, adjunto: Some(Adjunto::Opciones(van)), etapa: Some("interesado"), ..Default::default() });
        }
    }
    // Ya se le dijo e insiste («¿y si traigo garante?»): se le contesta una vez más, con otras palabras.
    if s.historia.iter().any(|l| l.propio && l.texto.as_deref().is_some_and(|t| normalizar(t).contains("financiamiento no manejo")))
        && let Some((texto, gancho)) = frase("credito_con_garante", s, &[("{trato}", como)]).filter(|x| !ya_escrita(&x.0, s))
    {
        return Some(Contestacion { texto, gancho, etapa: Some("descartado"), aparta: Some("solo_credito"), ..Default::default() });
    }
    let (texto, gancho) = frase("solo_credito", s, &[("{trato}", como)])?;
    Some(Contestacion { texto: saludando(s, textos, &texto), gancho, etapa: Some("descartado"), aparta: Some("solo_credito"), ..Default::default() })
}

/// Una vez por conversación, al hablar de dinero: por si tiene un carro o una moto para sumar (dueño, 22-dic: «ir sondeando»).
pub(crate) fn con_sondeo(texto: String, s: &Situacion) -> String {
    let ya = s.historia.iter().filter_map(|l| l.texto.as_deref()).any(|t| {
        let i = detectar(t);
        i.contains(&Intencion::Cambio) || i.contains(&Intencion::Vende) || normalizar(t).contains("parte de pago")
    });
    match frase("sondea_cambio", s, &[]) {
        Some((x, _)) if !ya => format!("{texto}\n\n{x}"),
        _ => texto,
    }
}

/// Agradece o se despide, y no pide nada.
fn despedida(textos: &[&str], pide: &[Intencion]) -> bool {
    static SE_VA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(gracias|agradezco|agradecid[oa]|bendig\w*|muy (amable|gentil)|hasta (luego|manana|pronto)|chao|(tenga|pase) (un )?(buen|lindo|feliz)|(buen|feliz|lindo) (resto|fin))\b"));
    pide.iter().all(|i| i.es_social() || *i == Intencion::Despues) && !textos.iter().any(|t| t.contains('?')) && textos.iter().any(|t| SE_VA.is_match(&normalizar(t)))
}

/// A quien agradece se le contesta con cortesía, una sola vez y sin pedirle nada; si vuelve a agradecer, ya no (guía del dueño, 23-dic).
fn despedirse(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    let ya = s.historia.iter().filter(|l| l.propio).take(20).filter_map(|l| l.texto.as_deref()).any(|t| { let t = normalizar(t); t.contains("con gusto") && !t.contains("ahi van") });
    if ya || !despedida(textos, pide) || !s.historia.iter().any(|l| l.propio) {
        return None;
    }
    let t = normalizar(&textos.join(" "));
    let por_la_info = pide.contains(&Intencion::Despues) || ["informacion", "catalogo", "fotos", "ayuda", "datos"].iter().any(|x| t.contains(x));
    // Con una visita acordada no hace falta animarlo.
    let clave = if por_la_info && s.cita.is_none() { "agradece_info" } else { "agradece" };
    let (como, _) = crate::promesas::trato(s.historia);
    let (texto, gancho) = frase(clave, s, &[("{trato}", como)]).filter(|x| !ya_escrita(&x.0, s))?;
    Some(Contestacion { texto, gancho, calma: true, etapa: Some("interesado"), ..Default::default() })
}

/// «Ok», «listo», «ahí estaré» a «venga mañana»: queda en venir ese día. Va la dirección si no la tiene, y se le recuerda.
fn acepta_el_dia(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    static DE_UNA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(de una|dale|dele|hecho|de ley|nos vemos|quedamos|alla (nos|le|te)|ahi (nos|le|te))\b"));
    let t = normalizar(&textos.join(" "));
    let sin_dia = cuando(&t, 0).is_none();
    // «Ya, muchas gracias» agradece: no queda en venir. Se le ponía una cita que nadie pidió (tanda S, 26-dic).
    if t.contains("gracias") && !viene(&t) && !DE_UNA.is_match(&t) {
        return None;
    }
    let acepta = pide.contains(&Intencion::Si) || (sin_dia && DE_UNA.is_match(&t)) || (sin_dia && viene(&t));
    if s.cita.is_some() || !acepta || !pide.iter().all(|i| i.es_social() || (sin_dia && matches!(i, Intencion::Visita | Intencion::Dia))) || pide.contains(&Intencion::No) || textos.iter().any(|t| t.split_whitespace().count() > 6) {
        return None;
    }
    let antes = &s.historia[hilo::de_ahora(s.historia).len()..];
    // Solo si la invitación fue lo último que se le dijo.
    let ultimo = antes.iter().find(|l| l.propio && l.tipo == "texto").and_then(|l| l.texto.as_deref()).map(normalizar)?;
    if !["a verlo", "a verla", "a verlos", "a verlas", "te espero", "le espero", " venga ", " ven "].iter().any(|x| format!(" {ultimo} ").contains(x)) {
        return None;
    }
    let (hoy, ahora) = s.ajustes.local(s.ahora);
    let dia = dias_que_nombra(&ultimo, hoy).into_iter().next()?;
    // Se le invitó para un día que después se cerró («hoy no se atiende»).
    if let Some((texto, gancho)) = cerrado(s, dia) {
        return Some(Contestacion { texto, gancho, etapa: Some("negociando"), ..Default::default() });
    }
    if !s.ajustes.abre(dia) || (dia == hoy && ahora + 60 >= s.ajustes.visitas(dia).1) {
        return None;
    }
    let (como, _) = crate::promesas::trato(s.historia);
    let (texto, gancho) = frase("te_espero", s, &[("{trato}", como), ("{dia}", &decir_dia(dia, hoy))])?;
    Some(Contestacion { texto: con_direccion(texto, s), gancho, etapa: Some("negociando"), cita: Some((dia, None)), ..Default::default() })
}

/// Se le preguntó cuánto presupuesta para un vehículo y contesta. Si está cerca del precio, se conversa en persona; si no, los que
/// sí le alcanzan.
fn para_ese(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    /// Con tres cuartos del precio ya hay de qué conversar.
    const CERCA: i64 = 75;
    if !pide.contains(&Intencion::Presupuesto) || !catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty() {
        return None;
    }
    let antes = &s.historia[hilo::de_ahora(s.historia).len()..];
    if !antes.iter().take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).any(|t| ["presupuestando", "pensado invertir", "tienes pensado", "tiene pensado"].iter().any(|x| normalizar(t).contains(x))) {
        return None;
    }
    let tiene = i64::from(presupuesto(&normalizar(&textos.join(" ")))?.max?);
    let suyo = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible")?;
    if tiene * 100 >= suyo.precio? * CERCA {
        return negociar::casi_le_alcanza(s, suyo, tiene);
    }
    let o = recomendar::ofrecer(&recomendar::gusto(s.historia), s.vehiculos, s.historia).filter(|o| !o.opciones.is_empty())?;
    // «Tengo 2.000, ¿el resto me financian?»: primero eso, y lo que le alcanza.
    let credito = pide.contains(&Intencion::Credito).then(|| frase("sin_credito", s, &[])).flatten().map(|x| format!("{}\n\n", x.0)).unwrap_or_default();
    let o = recomendar::Oferta { texto: con_sondeo(format!("{credito}{}", o.texto), s), ..o };
    Some(Contestacion { texto: o.texto, adjunto: Some(Adjunto::Opciones(o.opciones)), etapa: Some("interesado"), ..Default::default() })
}

/// De unos cuantos que se tienen al frente, el que es más así: el más económico, el más nuevo, el que menos gasta o el que menos debe, con el dato que lo demuestra.
fn cual_de_esos(s: &Situacion, t: &str, de: &[&Vehiculo]) -> Option<Contestacion> {
    let hay = |v: &[&str]| v.iter().any(|x| t.contains(x));
    let debe = |v: &Vehiculo| v.matricula.as_deref().map(|m| m.split_once("Debe $").map_or(0, |x| x.1.chars().take_while(|c| c.is_ascii_digit() || *c == '.').filter(char::is_ascii_digit).collect::<String>().parse::<i64>().unwrap_or(0)));
    let (cual, v, detalle) = if hay(&[" gasta", " consum", " gasolina ", " combustible "]) && hay(&[" cual ", " menos ", " mas economic", " mas barat", " ahorra"]) {
        // Entre dos o tres, con uno sin el motor anotado, no se sabe: se dijo que gastaba menos un 3.6 porque del otro faltaba el dato (25-dic).
        let faltan = de.iter().any(|v| recomendar::motor(v).is_none());
        if faltan && de.len() <= 3 {
            let nombres = de.iter().map(|v| v.nombre.as_str()).collect::<Vec<_>>().join(" y ");
            return crate::seguido::lo_confirma(s, None, &[&format!("Cuál gasta menos: {nombres}")], format!("Pregunta cuál gasta menos y falta anotar el motor de alguno: {nombres}"));
        }
        let v = de.iter().filter(|v| recomendar::motor(v).is_some()).min_by_key(|v| recomendar::motor(v))?;
        (if faltan { "el de motor más pequeño que tengo anotado" } else { "el que menos gasta" }, v, recomendar::motor_dicho(v).map(|m| format!(", {m}")).unwrap_or_default())
    } else if hay(&[" mas nuev", " mas actual", " mas reciente", " mas modern"]) {
        let v = de.iter().max_by_key(|v| v.anio)?;
        ("el más nuevo", v, String::new())
    } else if hay(&[" menos debe", " debe menos", " debe mas poco", " menos deuda"]) {
        let v = de.iter().filter(|v| debe(v).is_some()).min_by_key(|v| debe(v))?;
        ("el que menos debe", v, match debe(v)? { 0 => ", no debe nada".into(), d => format!(", ${}", catalogo::miles(d)) })
    } else if hay(&[" mas barat", " mas economic", " menor precio ", " menos precio ", " cuesta menos "]) {
        let v = de.iter().filter(|v| v.precio.is_some()).min_by_key(|v| v.precio)?;
        ("el más económico", v, format!(", está en ${} negociable", catalogo::miles(v.precio?)))
    } else {
        return None;
    };
    let (texto, gancho) = frase("de_esos_es", s, &[("{cual}", cual), ("{el_vehiculo}", &catalogo::sin_confundir(v, s.vehiculos)), ("{detalle}", &detalle)])?;
    let sigue = frase("invita_uno", s, &[]).map(|x| format!("\n\n{}", x.0)).unwrap_or_default();
    Some(Contestacion { texto: format!("{texto}{sigue}"), gancho, etapa: Some("interesado"), ..Default::default() })
}

/// Pregunta que se contesta enseñando unos cuantos: el más barato, los que no deben, los de un color. También «¿quién es?», que
/// pregunta quien no se acuerda de haber escrito.
fn de_varios(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    let t = format!(" {} ", limpiar(&textos.join(" ")));
    let hay = |v: &[&str]| v.iter().any(|x| t.contains(x));
    if pide.iter().all(|i| i.es_social()) && hay(&[" quien es ", " quien eres ", " quien habla ", " quien me escribe ", " quien escribe ", " de donde me escribe", " mi numero ", " de donde es ", " con quien hablo "]) {
        // A quien escribe por primera vez no se le dice «me escribiste hace unos días» (simulacro del 24-dic).
        let (texto, gancho) = frase(if s.primero { "quien_soy_primero" } else { "quien_soy" }, s, &[("{trato}", crate::promesas::trato(s.historia).0)])?;
        return Some(Contestacion { texto, gancho, ..Default::default() });
    }
    // Si nombra uno, habla de ese.
    if !catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty() || presupuesto(&normalizar(&t)).is_some() {
        return None;
    }
    let vistos: Vec<&Vehiculo> = hilo::mostrados(s.historia, s.vehiculos).into_iter().filter(|v| v.estado == "disponible").collect();
    // «¿Es mejor el Sentra o el Accent?» … «¿y cuál gasta menos?»: los dos que nombró él (sexta tanda del simulacro, 24-dic).
    // «El más económico en gasolina»: el que gasta poco, no el que cuesta poco. Si ya vio unos cuantos, de esos.
    if recomendar::que_gaste_poco(&normalizar(&t)) && vistos.len() < 2 {
        return None;
    }
    let vistos = if vistos.len() > 1 {
        vistos
    } else {
        let antes = &s.historia[hilo::de_ahora(s.historia).len()..];
        let suyos = antes.iter().filter(|l| !l.propio).take(3).filter_map(|l| l.texto.as_deref()).map(|t| catalogo::que_le_interesa(&[t], None, s.vehiculos)).find(|v| (2..=3).contains(&v.len()) && v.iter().all(|x| x.1 == "nombrado" && x.0.estado == "disponible"));
        // Entre medio se contestó otra cosa («ese dato te lo confirmo»): siguen siendo los dos que se le mostraron.
        let suyos = suyos.or_else(|| {
            antes.chunk_by(|a, b| a.propio == b.propio).filter(|b| b[0].propio).take(3).find_map(|b| {
                let v: Vec<_> = hilo::mostrados(b, s.vehiculos).into_iter().filter(|v| v.estado == "disponible").map(|v| (v, "nombrado")).collect();
                (2..=3).contains(&v.len()).then_some(v)
            })
        });
        suyos.map_or(vistos, |v| v.into_iter().map(|x| x.0).collect())
    };
    let barato = hay(&[" mas barat", " mas economic", " menor precio ", " menos precio "]);
    let de_esos = hay(&[" de esos ", " de ellos ", " de estos ", " de esas ", " de ellas ", " de los que me "]);
    // «El más barato de esos», «¿cuál es más nuevo?»: de los que se le acaban de pasar. No otros.
    let entre_ellos = barato && vistos.len() <= 3 && hay(&[" cual es ", " cual sale ", " cual esta "]) && !hay(&[" tiene", " hay ", " todos "]);
    if vistos.len() > 1 && (de_esos || entre_ellos || !barato && vistos.len() <= 8 && t.split_whitespace().count() <= 7)
        && let Some(c) = cual_de_esos(s, &t, &vistos)
    {
        return Some(c);
    }
    let mut libres: Vec<&Vehiculo> = s.vehiculos.iter().filter(|v| v.estado == "disponible" && !v.moto).collect();
    libres.sort_by_key(|v| v.precio.unwrap_or(i64::MAX));
    // «El más barato automático»: de los que son así, no de todos (séptima tanda del simulacro, 24-dic).
    let asi = recomendar::gusto(&textos.iter().rev().map(|t| Linea { texto: Some((*t).to_owned()), propio: false, tipo: "texto".into(), fecha: 0 }).collect::<Vec<_>>());
    if asi.cuanto_precisa() > 0 && libres.iter().any(|v| asi.admite(v)) {
        libres.retain(|v| asi.admite(v));
    }
    // «¿Algo más barato tiene?», mirando uno: los que cuestan menos que ese, los más cercanos primero.
    if barato
        && (hay(&[" algo ", " uno ", " otro ", " alguno ", " tiene ", " tienes ", " tendra ", " hay "]) || t.split_whitespace().count() <= 4 && !hay(&[" el mas ", " los mas ", " cual "]))
        && let Some(tope) = hilo::el_de_ahora(s.historia, s.vehiculos).and_then(|v| v.precio).or_else(|| vistos.iter().filter_map(|v| v.precio).min())
    {
        let (como, _) = crate::promesas::trato(s.historia);
        let van: Vec<i64> = libres.iter().rev().filter(|v| v.precio.is_some_and(|p| p < tope)).take(4).map(|v| v.id).collect();
        let (texto, gancho) = frase(if van.is_empty() { "no_hay_mas_barato" } else { "mas_baratos" }, s, &[("{trato}", como)])?;
        return Some(Contestacion { texto: saludando(s, textos, &texto), gancho, adjunto: (!van.is_empty()).then_some(Adjunto::Opciones(van)), etapa: Some("interesado"), ..Default::default() });
    }
    let (clave, van): (&str, Vec<i64>) = if hay(&[" mas barat", " mas economic", " menos precio ", " mas bajo "]) && hay(&[" cual ", " cuales ", " el mas ", " los mas ", " que "]) && !hay(&[" uno mas ", " algo mas ", " otro mas "]) {
        ("los_mas_baratos", libres.iter().take(3).map(|v| v.id).collect())
    } else if hay(&[" mas nuev", " mas actual", " mas reciente"]) && hay(&[" cual ", " cuales ", " el mas ", " los mas "]) {
        let mut v = libres.clone();
        v.sort_by_key(|x| std::cmp::Reverse(x.anio));
        ("los_mas_nuevos", v.iter().take(3).map(|v| v.id).collect())
    } else if pide.contains(&Intencion::Deuda) && hay(&[" cual ", " cuales ", " todos ", " alguno ", " algun "]) {
        // Con lo que dijo tener: a quien tiene $2.500 no se le muestra uno de $15.900. Si ninguno le alcanza, los de menor precio (tanda W, 26-dic).
        let mut v: Vec<&&Vehiculo> = libres.iter().filter(|v| v.matricula.as_deref().is_some_and(|m| m.contains("No tiene valores pendientes"))).collect();
        if let Some(tiene) = crate::recomendar::gusto(s.historia).dinero.and_then(|d| d.max) {
            v.sort_by_key(|x| x.precio);
            let alcanza = v.iter().filter(|x| x.precio.is_some_and(|p| p <= i64::from(tiene) * 11 / 10)).count();
            v = v.into_iter().take(if alcanza > 0 { alcanza } else { 2 }).collect();
        }
        ("los_al_dia", v.iter().take(4).map(|v| v.id).collect())
    } else if let Some(t) = textos.iter().rev().map(|t| limpiar(t)).find(|t| (t.split_whitespace().count() <= 5 || t.split_whitespace().count() <= 16 && [" cual ", " carrito ", " carro ", " auto ", " uno ", " cuanto el ", " cuanto la ", " precio del ", " precio de la ", " vale el ", " cuesta el "].iter().any(|x| format!(" {t} ").contains(x))) && t.split_whitespace().any(|p| p.len() > 3 && libres.iter().any(|v| v.color.as_deref().is_some_and(|c| catalogo::de_color(p, c)))))
        && pide.iter().all(|i| i.es_social() || matches!(i, Intencion::Interes | Intencion::Precio))
        && por_color(s, textos).is_none()
    {
        let suyos: Vec<i64> = libres
            .iter()
            .filter(|v| v.color.as_deref().is_some_and(|c| catalogo::de_color(&t, c)))
            .map(|v| v.id)
            .collect();
        ("los_de_ese_color", if suyos.len() <= 6 { suyos } else { vec![] })
    } else {
        return None;
    };
    if van.is_empty() {
        return None;
    }
    let (texto, gancho) = frase(clave, s, &[])?;
    Some(Contestacion { texto, gancho, adjunto: Some(Adjunto::Opciones(van)), etapa: Some("interesado"), ..Default::default() })
}

/// Pide un modelo que no hay. Se le dice la verdad y se le ayuda con lo que sí hay: preguntar «¿de cuál?» a quien ya dijo cuál
/// parece que nadie lo leyó.
fn no_lo_tengo(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Cambio, Dia, Horario, Oferta, Papeles, Prueba, Queja, Ubicacion, Vende, Viaje, Visita};
    if pide.iter().any(|i| matches!(i, Cambio | Vende | Oferta | Visita | Dia | Prueba | Ubicacion | Horario | Viaje | Papeles | Queja)) {
        return None;
    }
    // Nombrar una marca contando otra cosa no es pedirla. Sin una pregunta clara, solo vale un mensaje corto.
    let palabras: usize = textos.iter().map(|t| t.split_whitespace().count()).sum();
    if palabras > if pide.iter().any(|i| !i.es_social()) { 25 } else { 8 } {
        return None;
    }
    let dice: Vec<String> = textos.iter().map(|t| format!(" {} ", normalizar(t))).collect();
    let hay = |v: &[&str]| dice.iter().any(|t| v.iter().any(|x| t.contains(x)));
    // «Tengo un Spark» habla del suyo.
    if hay(&[" tengo un", " tengo el ", " tengo la ", " doy ", " dar un", " daria ", " entrego ", " vendo ", " por mi "]) || dice.iter().any(|t| es_suyo(t)) {
        return None;
    }
    // «Me pasa el catálogo, busco un Vitara»: primero lo que pide. «El Vitara no está en el catálogo» sí pregunta por él.
    if pide.contains(&Intencion::Catalogo) && !hay(&[" no esta", " no veo", " no hay", " no sale", " no aparece", " no tiene"]) {
        return None;
    }
    let modelo = pedidos::modelo_que_nombra(s.historia, textos)?;
    // «¿Tiene un Suzuki Vitara?», con un Suzuki Forsa en el patio: coincide la marca, no lo que pidió. Se le contestaba «sí, aquí está el carrito» y le llegaba otro
    // (simulacro del 24-dic). Se le dice la verdad y se le enseña lo que hay de esa marca.
    let de_la_marca: Vec<&Vehiculo> = catalogo::que_le_interesa(textos, None, s.vehiculos).into_iter().map(|x| x.0).collect();
    let pide_la_marca = modelos::marca(&modelo) == Some(modelo.as_str());
    if !de_la_marca.is_empty() && (pide_la_marca || !de_la_marca.iter().all(|v| catalogo::solo_por_la_marca(textos, v, s.vehiculos))) {
        return None;
    }
    // Antes de decir que no hay, se busca en el catálogo por marca, modelo y nombre. «¿Tiene la Jeep?» contestaba que no, con una Jeep Patriot en el patio (dueño, 25-dic).
    let hay_de_ese = catalogo::del_patio(&modelo, s.vehiculos);
    if de_la_marca.is_empty() && let Some(uno) = hay_de_ese.first() {
        let clave = if hay_de_ese.len() == 1 { "si_de_esa_marca" } else { "tengo_estos" };
        let (texto, gancho) = frase(clave, s, &[("{el_vehiculo}", catalogo::hablado(uno).as_str()), ("{trato}", crate::promesas::trato(s.historia).0)])?;
        let adjunto = if hay_de_ese.len() == 1 { Adjunto::Vehiculo(uno.id) } else { Adjunto::Opciones(hay_de_ese.iter().map(|v| v.id).collect()) };
        return Some(Contestacion { texto: saludando(s, textos, &texto), gancho, adjunto: Some(adjunto), etapa: Some("interesado"), ..Default::default() });
    }
    let de_la_marca: Vec<&Vehiculo> = de_la_marca.into_iter().filter(|v| v.estado == "disponible").collect();
    let (como, _) = crate::promesas::trato(s.historia);
    let pedido = pedidos::que_busca(s, textos);
    let nuestros: Vec<String> =
        s.historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).filter(|t| modelos::modelo(t).as_deref() == Some(modelo.as_str())).map(normalizar).collect();
    let no_hay = |t: &String| ["no tengo", "no me queda", "me llegue", "apenas tenga"].iter().any(|x| t.contains(x));
    // Ya sabe que no hay e insiste: se le avisará cuando llegue (`seguimiento.rs`). Decirle otra cosa sería inventar.
    if nuestros.iter().any(no_hay) {
        let (texto, gancho) = frase("te_aviso", s, &[("{modelo}", modelo.as_str()), ("{trato}", como)]).filter(|x| !ya_escrita(&x.0, s))?;
        return Some(Contestacion { texto, gancho, calma: true, etapa: Some("interesado"), pedido, ..Default::default() });
    }
    // Se lo ofrecimos nosotros: para el cliente está reservado.
    let ofrecido = !nuestros.is_empty();
    let (primero, gancho) = frase(if ofrecido { "ya_no_esta" } else { "no_lo_tengo" }, s, &[("{modelo}", modelo.as_str()), ("{trato}", como)])?;
    if !ofrecido
        && !de_la_marca.is_empty()
        && let Some((t, _)) = frase(if de_la_marca.len() == 1 { "de_la_marca_uno" } else { "de_la_marca" }, s, &[])
    {
        let van = de_la_marca.iter().map(|v| v.id).collect();
        return Some(Contestacion { texto: saludando(s, textos, &format!("{primero}\n\n{t}")), adjunto: Some(Adjunto::Opciones(van)), gancho, etapa: Some("interesado"), pedido, ..Default::default() });
    }
    // Ya vio lo que hay y pide justo ese: se le avisa cuando llegue, sin mandarle otra vez lo mismo (dueño, 22-dic).
    if !ofrecido && (hilo::presentados(s.historia, s.vehiculos) > 1 || s.dichos.iter().any(|d| d == TODAS)) {
        return Some(Contestacion { texto: saludando(s, textos, &primero), gancho, calma: true, etapa: Some("interesado"), pedido, ..Default::default() });
    }
    let oferta = recomendar::ofrecer(&recomendar::gusto(s.historia), s.vehiculos, s.historia).filter(|o| !o.opciones.is_empty());
    let (sigue, adjunto) = match oferta {
        Some(o) => (o.texto, Some(Adjunto::Opciones(o.opciones))),
        None => (frase("que_presupuesto", s, &[]).filter(|x| !ya_escrita(&x.0, s)).map(|x| x.0).unwrap_or_default(), None),
    };
    let texto = una_pregunta(&saludando(s, textos, &format!("{primero}\n\n{sigue}")));
    Some(Contestacion { texto, adjunto, gancho, etapa: Some("interesado"), pedido, ..Default::default() })
}

/// «Muy buenos días», a media charla: se devuelve el saludo y se sigue por lo que falta, según en qué quedó: la visita, su carro, el día, cuál le gustó o cuánto tiene
/// (dueño, 25-dic).
fn saluda_y_sigue(s: &Situacion) -> Option<Contestacion> {
    let (trato, _) = crate::promesas::trato(s.historia);
    let di = |clave: &str, datos: &[(&str, &str)]| {
        let datos: Vec<(&str, &str)> = datos.iter().copied().chain([("{trato}", trato)]).collect();
        frase(clave, s, &datos).filter(|x| !ya_escrita(&x.0, s)).map(|(texto, gancho)| Contestacion { texto, gancho, ..Default::default() })
    };
    let (hoy, _) = s.ajustes.local(s.ahora);
    if let Some((para, _)) = s.cita {
        let dia = s.ajustes.local(para).0;
        return if dia < hoy { None } else { di("saluda_con_visita", &[("{cuando}", &decir_dia(dia, hoy))]) };
    }
    let mias = || s.historia.iter().filter(|l| l.propio).take(4).filter_map(|l| l.texto.as_deref()).map(normalizar);
    if lo_suyo::se_los_pedimos(s) || (habla_del_suyo(s) && mias().any(|t| t.contains("fotos") && (t.contains("mandame") || t.contains("pasame") || t.contains("enviame")))) {
        return di("saluda_falta_el_suyo", &[]);
    }
    if let Some(v) = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible") {
        if viaje::vive_lejos(s) {
            return None;
        }
        let nombre = catalogo::hablado(v);
        let mut l = nombre.chars();
        let mayuscula: String = l.next().map(|c| c.to_uppercase().chain(l).collect()).unwrap_or_default();
        return di("saluda_que_dia", &[("{el_vehiculo}", &nombre), ("{El_vehiculo}", &mayuscula)]);
    }
    if hilo::mostrados(s.historia, s.vehiculos).len() > 1 || s.visto.is_some() {
        return di("saluda_cual", &[]);
    }
    let gusto = recomendar::gusto(s.historia);
    if gusto.dinero.is_some() {
        let van = recomendar::ofrecer(&gusto, s.vehiculos, s.historia).filter(|o| !o.opciones.is_empty())?.opciones;
        return di("saluda_con_su_dinero", &[]).map(|c| Contestacion { adjunto: Some(Adjunto::Opciones(van)), etapa: Some("interesado"), ..c });
    }
    if mias().any(|t| t.contains("hasta cuanto")) { di("saluda_cuanto", &[]) } else { None }
}

/// Si saludó, se le saluda de vuelta antes de lo demás.
pub(crate) fn saludando(s: &Situacion, textos: &[&str], texto: &str) -> String {
    // Leídos juntos, «hola» + «carros económicos» es solo un pedido: el saludo se mira mensaje por mensaje.
    let saluda = s.primero || textos.iter().any(|t| detectar(t).contains(&Intencion::Saludo));
    format!("{}{texto}", if saluda && !texto.is_empty() && !texto.starts_with('{') { "{saludo}{presentacion}. " } else { "" })
}

/// Una frase de las que llevan hacia la cita, con sus datos. Las marcas que dependen del cliente o de la hora de envío
/// (`{saludo}`, `{nombre}`, `{asesor}`…) quedan para `completar`. Una versión que pide un dato que falta no se usa.
pub(crate) fn frase(clave: &str, s: &Situacion, datos: &[(&str, &str)]) -> Option<(String, Option<String>)> {
    let (a, b) = proximos_dias(s);
    // A quien vive en otra ciudad no se le dice «ven mañana» ni «vienes hoy o mañana»: necesita planear el viaje (dueño, 24-dic).
    let clave = match clave {
        "si_quiere_venir" | "si_le_interesa" | "listo_para_comprar" | "con_papeles" if viaje::vive_lejos(s) => "lejos_que_dia",
        "invita_uno" | "invita_varios" | "relevo_de_uno" | "cierra_con_ese" if viaje::vive_lejos(s) => if clave != "invita_varios" && viaje::falta_la_ciudad(s) { "lejos_ciudad" } else { "lejos_invita" },
        // Con la visita puesta no se le invita a venir hoy (tanda T, 26-dic).
        "invita_uno" if s.cita.is_some() => "ese_dia_lo_ves",
        // Ya los vio: no se le ofrecen otra vez, se le pregunta cuál le gustó.
        "quiza_todo" if s.visto.is_some() => "vio_los_carritos",
        c => c,
    };
    let (abre, cierra) = (decir_hora(s.ajustes.citas_desde), decir_hora(s.ajustes.citas_hasta));
    let dia_cita = s.cita.map(|(para, _)| decir_dia(s.ajustes.local(para).0, s.ajustes.local(s.ahora).0)).unwrap_or_default();
    let fijos = [("{dia_cita}", dia_cita.as_str()), ("{dia_a}", a.as_str()), ("{dia_b}", b.as_str()), ("{abre}", &abre), ("{cierra}", &cierra)];
    // «Hablamos de el Corsa» es «del Corsa».
    // Lo que se dice de ese día manda sobre lo de siempre: el 24 se puede cerrar antes.
    let llena = |t: &str| datos.iter().chain(&fijos).fold(t.to_owned(), |t, (m, v)| t.replace(m, v)).replace(" de el ", " del ").replace(" a el ", " al ");
    let texto = frases::de(clave, s.frases);
    let sirven: Vec<&str> = texto
        .split("\n---")
        .map(str::trim)
        .filter(|v| !v.is_empty() && !["{de_eso}", "{a_las}", "{rebaja}", "{dias}", "{tope}", "{datos}", "{monto}", "{saldo}", "{lleva}", "{valor}", "{con}", "{trato}", "{dia}", "{hora}", "{cerca}", "{el_vehiculo}", "{origen}", "{horas}", "{ciudad}", "{terminal}", "{como}", "{el_otro}", "{razon}", "{vispera}", "{costo}"].iter().any(|m| llena(v).contains(m)))
        .collect();
    if sirven.is_empty() {
        return None;
    }
    // De lejos, mejor la versión que no propone un día.
    let sin_dia: Vec<&str> = sirven.iter().copied().filter(|v| !v.contains("{dia_a}")).collect();
    let sirven = if !sin_dia.is_empty() && sin_dia.len() < sirven.len() && viaje::vive_lejos(s) { sin_dia } else { sirven };
    // Primero, una que no se le haya dicho.
    let nunca: Vec<&str> = sirven.iter().copied().filter(|v| !crate::flujos::escrita(&llena(v), s, true)).collect();
    // Si ya se le dijeron todas, una que hoy no.
    let nuevas: Vec<&str> = if nunca.is_empty() { sirven.iter().copied().filter(|v| !ya_escrita(&llena(v), s)).collect() } else { nunca };
    // Y de esas, una que no pregunte lo mismo que se le acaba de preguntar.
    let otra: Vec<&str> = nuevas.iter().copied().filter(|v| !crate::sabido::repite_pregunta(&llena(v), s)).collect();
    let nuevas = if otra.is_empty() { nuevas } else { otra };
    let de = if nuevas.is_empty() { &sirven } else { &nuevas };
    let elegida = *de.get(aprender::elegir(de, s.ganchos, s.turno))?;
    Some((llena(elegida), (texto.contains("\n---")).then(|| elegida.to_owned())))
}

/// Los carros con foto, del más barato al más caro. Las motos, solo si las pide.
pub(crate) fn todas(v: &[Vehiculo]) -> Vec<&Vehiculo> {
    let mut v: Vec<&Vehiculo> = v.iter().filter(|x| x.estado == "disponible" && !x.moto && (x.tarjeta.is_some() || !x.fotos.is_empty())).collect();
    v.sort_by_key(|x| x.precio);
    v
}

/// Todo lo que hay, ¿en fotos o en PDF? A quien ya tuvo el PDF y lo vuelve a pedir le tocan las fotos, una vez al día: otra vez
/// lo mismo casi nadie lo contesta.
pub(crate) fn toca_fotos(s: &Situacion) -> bool {
    if todas(s.vehiculos).len() < POCAS || s.dichos.iter().any(|d| d == TODAS) {
        return false;
    }
    // La primera vez se prueban las dos formas y va ganando la que más contestan (dueño, 22-dic).
    s.catalogo_dado || aprender::elegir(&CATALOGO_COMO, s.ganchos, s.turno) == 1
}

/// La cita ya quedó: se le dice dónde es, si no se le dijo antes.
pub(crate) fn con_direccion(texto: String, s: &Situacion) -> String {
    let mut t = texto;
    if let Some((d, _)) = frase("direccion", s, &[]).filter(|d| !ya_escrita(&d.0, s)) {
        t = format!("{t}\n\n{d}");
    }
    que_pregunte(t, s)
}

/// «Al llegar pregunta por…»: con la dirección y al quedar la cita, y nunca más de dos veces.
fn que_pregunte(texto: String, s: &Situacion) -> String {
    // Quien viene de otra ciudad primero tiene que llegar: que avise, y se le dice cómo venir.
    if let Some(p) = viaje::que_avise(s) {
        return format!("{texto}\n\n{p}");
    }
    let lo_dice = |t: &str| ["pregunta por", "pregunte por"].iter().any(|x| normalizar(t).contains(x));
    let veces = s.historia.iter().filter(|l| l.propio && l.texto.as_deref().is_some_and(lo_dice)).count();
    match frase("pregunta_por_mi", s, &[]) {
        Some((p, _)) if veces < 2 && !lo_dice(&texto) => format!("{texto}\n\n{p}"),
        _ => texto,
    }
}

/// «¿De qué provincia es la placa?»: lo dice su primera letra.
pub(crate) fn provincia(placa: &str) -> Option<(char, &'static str)> {
    let l = placa.chars().next()?.to_ascii_uppercase();
    let p = match l {
        'A' => "Azuay", 'B' => "Bolívar", 'C' => "Carchi", 'E' => "Esmeraldas", 'G' => "Guayas", 'H' => "Chimborazo",
        'I' => "Imbabura", 'J' => "Santo Domingo", 'K' => "Sucumbíos", 'L' => "Loja", 'M' => "Manabí", 'N' => "Napo",
        'O' => "El Oro", 'P' => "Pichincha", 'Q' => "Orellana", 'R' => "Los Ríos", 'S' => "Pastaza", 'T' => "Tungurahua",
        'U' => "Cañar", 'V' => "Morona Santiago", 'W' => "Galápagos", 'X' => "Cotopaxi", 'Y' => "Santa Elena",
        'Z' => "Zamora Chinchipe", _ => return None,
    };
    Some((l, p))
}

/// Los dos próximos días en que se recibe gente, como se dicen: «hoy» y «mañana», «mañana» y «el lunes 28».
pub(crate) fn proximos_dias(s: &Situacion) -> (String, String) {
    let (hoy, minuto) = s.ajustes.local(s.ahora);
    let mut v = (hoy..hoy + 15).filter(|d| s.ajustes.abre(*d) && (*d > hoy || minuto + 60 < s.ajustes.visitas(*d).1)).map(|d| decir_dia(d, hoy));
    (v.next().unwrap_or_else(|| "mañana".into()), v.next().unwrap_or_else(|| "otro día".into()))
}

/// Ya se le dijo a qué hora y qué día: el día (contado desde 1970), el minuto y si todavía falta algo.
pub(crate) struct Dia {
    pub(crate) texto: String,
    gancho: Option<String>,
    pub(crate) cita: Option<(i64, Option<i32>)>,
}

/// Ese día no se atiende porque el dueño lo cerró («hoy hay un programa»): se le piden disculpas, se le dice por qué y se le proponen otros.
pub(crate) fn cerrado(s: &Situacion, dia: i64) -> Option<(String, Option<String>)> {
    let e = s.ajustes.cerrado(dia)?;
    let (hoy, _) = s.ajustes.local(s.ahora);
    let (como, _) = crate::promesas::trato(s.historia);
    let (texto, gancho) = frase("cerrado", s, &[("{trato}", como), ("{dia}", &decir_dia(dia, hoy)), ("{motivo}", e.motivo.as_deref().unwrap_or_default())])?;
    // Sin motivo no queda el hueco.
    Some((texto.replace("\n\n\n\n", "\n\n"), gancho))
}

/// Quiere venir: se le ayuda a poner el día y la hora, una cosa a la vez. `None`: todavía no dijo ninguna de las dos.
pub(crate) fn poner_dia(s: &Situacion, textos: &[&str]) -> Option<Dia> {
    let (hoy, ahora) = s.ajustes.local(s.ahora);
    let mut c = cuando(&normalizar(&textos.join(" ")), hoy).unwrap_or_default();
    if c == Cuando::default() {
        return None;
    }
    // Era sábado: preguntó «¿abren el sábado?», se le dijo «¿le espero hoy?» y contestó «a las once estoy ahí». Es hoy, no dentro de una semana (tanda S, 26-dic).
    let le_dije_hoy = s.historia[hilo::de_ahora(s.historia).len()..].iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).take(6).any(|t| format!(" {} ", limpiar(&normalizar(t))).contains(" hoy "));
    if c.dia.is_none() && le_dije_hoy && c.minuto.is_some_and(|m| m > ahora) && s.cita.is_none() {
        let dijo = s.historia.iter().filter(|l| !l.propio).take(4).filter_map(|l| cuando(&normalizar(l.texto.as_deref()?), hoy)?.dia).next();
        if dijo.is_none_or(|d| d == hoy + 7) {
            c.dia = Some(hoy);
        }
    }
    // «El sábado» … «a las 10»: lo que dijo hace un rato completa lo de ahora.
    let reciente = s.historia.first().map_or(0, |l| l.fecha) - 24 * 3600;
    for l in s.historia.iter().filter(|l| !l.propio && (l.fecha == 0 || l.fecha >= reciente)).take(10) {
        if c.dia.is_some() && c.minuto.is_some() {
            break;
        }
        if let Some(antes) = l.texto.as_deref().and_then(|t| cuando(&normalizar(t), hoy)) {
            c.dia = c.dia.or(antes.dia);
            c.minuto = c.minuto.or(antes.minuto);
        }
    }
    // «A las 3», con el día ya acordado: es para ese día.
    if c.dia.is_none() && c.minuto.is_some() {
        c.dia = s.cita.map(|(para, _)| s.ajustes.local(para).0).filter(|d| *d >= hoy);
    }
    let abre = |d: i64| s.ajustes.abre(d);
    // El horario de ese día, que puede no ser el de siempre.
    let (desde, hasta) = c.dia.map_or((s.ajustes.citas_desde, s.ajustes.citas_hasta), |d| s.ajustes.visitas(d));
    let (desde_dicho, hasta_dicho) = (decir_hora(desde), decir_hora(hasta));
    let decir = |clave: &str, datos: &[(&str, &str)]| {
        let datos: Vec<(&str, &str)> = datos.iter().copied().chain([("{abre}", desde_dicho.as_str()), ("{cierra}", hasta_dicho.as_str())]).collect();
        frase(clave, s, &datos).map(|(texto, gancho)| Dia { texto, gancho, cita: None })
    };
    if let Some((texto, gancho)) = c.dia.filter(|d| *d >= hoy).and_then(|d| cerrado(s, d)) {
        return Some(Dia { texto, gancho, cita: None });
    }
    let (como, _) = crate::promesas::trato(s.historia);
    match (c.dia, c.minuto) {
        (Some(d), _) if d < hoy || !abre(d) => decir("dia_cerrado", &[]),
        (Some(d), Some(m)) => {
            let dia = decir_dia(d, hoy);
            if !s.ajustes.recibe(d, m) || (d == hoy && m <= ahora) {
                // La hora posible más cercana a la que pidió.
                let cerca = if d == hoy && m <= ahora { (ahora / 30 + 2) * 30 } else { m }.clamp(desde, hasta - 30);
                if d == hoy && cerca <= ahora {
                    return decir("hoy_ya_cierra", &[("{trato}", como)]);
                }
                return decir("fuera_de_visitas", &[("{dia}", &dia), ("{cerca}", &decir_hora(cerca))]);
            }
            let clave = if s.ajustes.citas_solas { "cita_confirmada" } else { "cita_anotada" };
            let (texto, gancho) = frase(clave, s, &[("{dia}", &dia), ("{hora}", &decir_hora(m))])?;
            let texto = con_direccion(texto, s);
            Some(Dia { texto, gancho, cita: Some((d, Some(m))) })
        }
        // Hoy, cuando ya no alcanza a llegar.
        (Some(d), None) if d == hoy && ahora + 60 >= hasta => decir("hoy_ya_cierra", &[("{trato}", como)]),
        // «Mañana en la noche»: a esa hora no hay nadie.
        (Some(d), None) if c.parte == Some(Parte::Noche) && hasta < 19 * 60 => {
            decir("fuera_de_visitas", &[("{dia}", &decir_dia(d, hoy)), ("{cerca}", &decir_hora(hasta - 30))])
        }
        // El día basta: se le espera sin preguntarle la hora (dueño, 22-dic), y se le recuerda. Si lo tiene que confirmar una persona, sí hace falta.
        (Some(d), None) if s.ajustes.citas_solas => {
            // «En la tarde», «a primera hora»: se le repite, para que vea que se le entendió.
            let parte = match c.parte {
                Some(Parte::Manana) => " en la mañana",
                Some(Parte::Tarde) => " en la tarde",
                _ => "",
            };
            // Falta más de un día: la noche anterior se le escribe, y se le dice («el domingo en la noche le hago acuerdo», dueño, 24-dic).
            let acuerdo = (d >= hoy + 2).then(|| frase("te_hago_acuerdo", s, &[("{vispera}", &decir_dia(d - 1, hoy))])).flatten().filter(|x| !ya_escrita(&x.0, s));
            let con = |t: String| match &acuerdo {
                Some((a, _)) => format!("{t} {a}"),
                None => t,
            };
            decir("te_espero_ese_dia", &[("{dia}", &format!("{}{parte}", decir_dia(d, hoy))), ("{trato}", como)]).map(|x| Dia { cita: Some((d, None)), texto: con_direccion(con(x.texto), s), ..x })
        }
        (Some(d), None) => decir("falta_hora", &[("{dia}", &decir_dia(d, hoy))]),
        // Ningún día se atiende a esa hora: se le dice antes de preguntarle cuál.
        (None, Some(m)) if !(s.ajustes.citas_desde..=s.ajustes.citas_hasta).contains(&m) => {
            let cerca = m.clamp(s.ajustes.citas_desde, s.ajustes.citas_hasta - 30);
            let dia = proximos_dias(s).0;
            let dia = if dia == "hoy" && cerca <= ahora { proximos_dias(s).1 } else { dia };
            decir("fuera_de_visitas", &[("{dia}", &dia), ("{cerca}", &decir_hora(cerca))])
        }
        (None, Some(_)) => decir("falta_dia", &[]),
        (None, None) => None,
    }
}

/// A cuál de sus mensajes se contesta. Se cita solo si escribió varios y la pregunta no quedó al final: ahí ayuda a entender a qué se
/// responde; citar siempre delata a la máquina.
fn a_cual(historia: &[Linea]) -> Option<String> {
    let suyos: Vec<&str> = historia.iter().take_while(|l| !l.propio).filter(|l| l.tipo == "texto").filter_map(|l| l.texto.as_deref()).collect();
    if suyos.len() < 2 {
        return None;
    }
    let pide = |t: &str| detectar(t).iter().any(|i| !i.es_social());
    // Del más nuevo al más viejo: si lo último ya es lo que pide, no hace falta.
    let n = suyos.iter().position(|t| pide(t))?;
    (n > 0).then(|| suyos[n].to_owned())
}

/// Lo que ya se le dijo se quita y sale lo demás. Callar todo por una frase repetida dejaba sin respuesta a quien cambiaba el día de su
/// visita. Lo que el cliente vuelve a preguntar sí se repite.
fn sin_repetir(p: Piezas, historia: &[Linea]) -> Piezas {
    let mios: Vec<String> = historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).take(12).flat_map(natural::oraciones).collect();
    let suyos: Vec<&str> = hilo::de_ahora(historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    let pedido = detectar_juntos(&suyos);
    let sobra = |t: &str| {
        let o = natural::oraciones(t);
        // Un número de cuenta se repite las veces que lo pida.
        !o.is_empty() && !natural::es_cuenta(t) && !t.contains('$') && !t.contains('·') && o.iter().all(|x| mios.iter().any(|m| natural::parecidas(x, m)) && !detectar(x).iter().any(|i| pedido.contains(i)))
    };
    let mut queda: Piezas = p.iter().filter(|x| x.1.is_some() || !sobra(&x.0)).cloned().collect();
    // «¿Qué día le queda bien?» … «Qué bueno»: se quitó lo que seguía y quedó suelto al final (tanda R, 25-dic).
    while queda.len() > 1 && queda.last().is_some_and(|x| x.1.is_none() && matches!(orbita_intenciones::limpiar(&x.0).as_str(), "que bueno" | "excelente" | "perfecto" | "con gusto" | "le cuento")) {
        queda.pop();
    }
    // Si todo era repetido, se deja como estaba: lo juzga la naturalidad y lo ve una persona.
    if queda.is_empty() { p } else { queda }
}

/// Qué mensaje del cliente cita cada uno de los nuestros. Cuando preguntó varias cosas, cada respuesta cita la suya (dueño, 22-dic).
fn que_cita(citas: &[String], texto: &str, piezas: &Piezas, historia: &[Linea]) -> Vec<(usize, String)> {
    if citas.is_empty() {
        return piezas.iter().position(|p| p.1.is_none()).zip(a_cual(historia)).into_iter().collect();
    }
    let mut v: Vec<(usize, String)> = vec![];
    for (parrafo, cita) in texto.split("\n\n").zip(citas).filter(|x| !x.1.is_empty()) {
        let Some(empieza) = natural::en_mensajes(parrafo).first().map(|t| natural::a_mano(t)) else { continue };
        let desde = v.last().map_or(0, |x| x.0 + 1);
        if let Some(n) = piezas.iter().enumerate().skip(desde).find(|(_, p)| p.1.is_none() && p.0.contains(&empieza)).map(|x| x.0) {
            v.push((n, cita.clone()));
        }
    }
    v
}

/// No se entiende qué pide. Antes se callaba cuatro minutos por si aparecía una persona; en ese rato el cliente se va (simulacro del 24-dic). Se le pregunta enseguida,
/// como lo haría cualquiera, una vez. Si tampoco así, lo ve el dueño.
fn no_te_entendi(s: &Situacion, textos: &[&str]) -> Contestacion {
    const M: &str = "No queda claro qué pide";
    if let Some((texto, gancho)) = viaje::vive_cerca(s, textos) {
        return Contestacion { texto: saludando(s, textos, &texto), gancho, etapa: Some("interesado"), ..Default::default() };
    }
    let mios = s.historia.iter().filter(|l| l.propio).take(12).filter_map(|l| l.texto.as_deref()).any(|t| normalizar(&trato::usted(t)).contains("no le entendi bien"));
    // «Mi hijo está enfermo», «estoy en una reunión»: cuenta algo, no pide nada. A eso no se le contesta «no te entendí»: lo ve una persona.
    static PIDE: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(cual|cuales|cuanto|cuanta|cuantos|cuantas|como|donde|cuando|quien|hay|tiene[ns]?|puede[ns]?|podria[ns]?|quiero|quisiera|busco|necesito|mand[ae]\w*|pas[ae]me\w*|envi[ae]\w*|deme|digame|dime|muestr\w+|ofrece\w*|sirve|vale|cuesta|que (carr\w+|otro|otra|tiene\w*|hay|precio|ano|modelo|color|tal))\b")
    });
    // «???», justo después de lo que se le mandó: no dice qué no entendió. Se le ayuda a escoger, no se le pide que lo escriba de otra forma.
    if textos.iter().all(|t| !t.chars().any(char::is_alphanumeric))
        && let Some((texto, gancho)) = frase("signos", s, &[("{trato}", crate::promesas::trato(s.historia).0)]).filter(|x| !s.primero && !ya_escrita(&x.0, s))
    {
        return Contestacion { texto, gancho, etapa: Some("interesado"), ..Default::default() };
    }
    let pide_algo = textos.iter().any(|t| t.contains('?') || PIDE.is_match(&normalizar(t))) || textos.iter().map(|t| t.split_whitespace().count()).sum::<usize>() <= 2;
    // «¿Con casco viene?», del que se le acaba de mostrar: es un dato que falta, no algo que no se entiende (tanda W, 26-dic).
    if !mios
        && s.cita.is_none()
        && s.tratos.is_empty()
        && !s.primero
        && textos.len() == 1
        && textos[0].contains('?')
        && (2..=12).contains(&textos[0].split_whitespace().count())
        && !lo_suyo::lo_ve_una_persona(s)
        && !hilo::queda_en_avisar(s.historia)
        && let Some(v) = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible")
        && let Some(c) = crate::seguido::lo_confirma(s, Some(v.id), textos, format!("Falta un dato: «{}»", textos[0]))
    {
        return c;
    }
    if !pide_algo {
        // Es lo primero que escribe: callar es perderlo. Se le saluda y se le pregunta en qué se le ayuda, y el dueño se entera (tandas U y V, 26-dic).
        let primera = || s.primero.then(|| frase("cuentame", s, &[("{trato}", crate::promesas::trato(s.historia).0)])).flatten();
        return crate::seguido::cual_ese(s, textos)
            .or_else(|| crate::seguido::comenta(s, textos))
            .or_else(|| primera().map(|(texto, gancho)| Contestacion { texto: saludando(s, textos, &texto), gancho, aviso: Some(format!("{M}: «{}»", textos.join(" · "))), etapa: Some("interesado"), ..Default::default() }))
            .unwrap_or_else(|| dudar(M));
    }
    // Con la visita puesta pregunta algo que no se entiende: se le confirma, y se avisa. Callar lo dejaba esperando (tanda S, 26-dic).
    if s.cita.is_some()
        && !mios
        && s.tratos.is_empty()
        && textos.iter().any(|t| t.contains('?'))
        && !lo_suyo::lo_ve_una_persona(s)
        && !hilo::queda_en_avisar(s.historia)
        && let Some(c) = crate::seguido::lo_confirma(s, hilo::el_de_ahora(s.historia, s.vehiculos).map(|v| v.id), textos, format!("Falta un dato: «{}»", textos.join(" · ")))
    {
        return c;
    }
    // Lo que se está cerrando con una persona, o con una cita puesta, no se interrumpe con eso.
    if mios || s.cita.is_some() || !s.tratos.is_empty() || lo_suyo::lo_ve_una_persona(s) || hilo::queda_en_avisar(s.historia) {
        return dudar(M);
    }
    let suyo = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible").map(|v| catalogo::sin_confundir(v, s.vehiculos)).unwrap_or_default();
    let datos = [("{trato}", crate::promesas::trato(s.historia).0), ("{el_vehiculo}", suyo.as_str())];
    match frase(if suyo.is_empty() { "no_te_entendi" } else { "no_te_entendi_de_ese" }, s, &datos).filter(|x| !ya_escrita(&x.0, s)) {
        Some((texto, gancho)) => Contestacion { texto: saludando(s, textos, &texto), gancho, aviso: Some(format!("{M}: «{}»", textos.join(" · "))), etapa: Some("interesado"), ..Default::default() },
        None => dudar(M),
    }
}

/// Órbita le preguntó algo, o ya tiene su visita, y lo que contesta no se entiende: es una respuesta, y callar la deja en el aire. Va lo que siempre viene al caso, una vez.
/// «Llevo a mi esposa para que lo maneje», con la cita puesta, se quedaba sin nada (tanda W, 26-dic).
fn siempre_algo(s: &Situacion, c: Contestacion) -> Contestacion {
    let motivo = c.omitida.as_deref().unwrap_or_default();
    if !(motivo.starts_with("No queda claro qué pide") || motivo.starts_with("Conversa sin pedir nada")) || !s.abierto || s.primero || !s.tratos.is_empty() {
        return c;
    }
    let ahora = hilo::de_ahora(s.historia);
    let textos: Vec<&str> = ahora.iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    let le_pregunto = s.historia[ahora.len()..].iter().take_while(|l| l.propio).take(3).filter_map(|l| l.texto.as_deref()).any(|t| t.contains('?'));
    let palabras = textos.iter().map(|t| t.split_whitespace().count()).sum::<usize>();
    if !(s.cita.is_some() || le_pregunto) || !(3..=20).contains(&palabras) || crate::seguido::es_personal(&normalizar(&textos.join(" "))) || lo_suyo::lo_ve_una_persona(s) || hilo::queda_en_avisar(s.historia) {
        return c;
    }
    sostener(s, c)
}

/// Nadie intervino y el cliente espera: algo que mantiene la conversación sin prometer nada, una vez por asunto.
/// `duda` es lo que Órbita habría callado.
fn sostener(s: &Situacion, duda: Contestacion) -> Contestacion {
    let motivo = duda.omitida.clone().unwrap_or_default();
    let textos: Vec<&str> = hilo::de_ahora(s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    let pide = detectar_juntos(&textos);
    let tiene = |v: &[Intencion]| pide.iter().any(|i| v.contains(i));
    // A quien está molesto no se le entretiene: lo atiende una persona.
    if tiene(&[Intencion::Queja]) {
        return omitir("Está molesto: lo tiene que atender una persona");
    }
    // Da las gracias y no pregunta nada: decirle «dame un momento, lo reviso» no contesta a lo que dijo.
    if textos.iter().any(|t| normalizar(t).contains("gracias")) && !textos.iter().any(|t| t.contains('?')) && pide.iter().all(|i| i.es_social()) {
        return omitir("Da las gracias y no pregunta nada");
    }
    let (hoy, _) = s.ajustes.local(s.ahora);
    let (dia, hora) = s.cita.map_or_else(Default::default, |(para, _)| {
        let (d, m) = s.ajustes.local(para);
        (decir_dia(d, hoy), decir_hora(m))
    });
    let clave = if tiene(&[Intencion::Humano]) {
        "sostener_persona"
    } else if motivo.contains("audio") {
        "sostener_audio"
    } else if motivo.contains("foto") {
        // Son las de su vehículo, las que se le pidieron: no se le pregunta qué quiere saber (un cliente real, 23-dic).
        if habla_del_suyo(s) { if s.historia.iter().any(|l| l.propio && l.texto.as_deref().is_some_and(|t| normalizar(t).contains("recibi las fotos"))) { "datos_del_suyo" } else { "fotos_del_suyo" } } else { "sostener_foto" }
    } else if s.cita.is_some() && (pide.iter().all(|i| i.es_social()) || tiene(&[Intencion::Dia, Intencion::Visita, Intencion::Horario])) {
        "sostener_cita"
    } else if tiene(&[Intencion::Oferta, Intencion::Negociable]) || motivo.contains("valor final") {
        // «¿Qué día vienes?» no le dice nada a quien quiere saber el precio antes de viajar.
        if viaje::vive_lejos(s) { "sostener_lejos" } else { "sostener_oferta" }
    } else if motivo.contains("para el cambio") || tiene(&[Intencion::Cambio]) {
        "sostener_cambio"
    } else if textos.iter().any(|t| t.contains('?')) {
        "sostener_duda"
    } else if s.cita.is_some() {
        "la_fija_con_cita"
    } else if no_viene_pronto(s) || hilo::de_ahora(s.historia).first().is_some_and(|l| l.tipo == "audio") {
        // Lo que no se entendió de un audio se pide escrito, como lo hace el dueño: «escriba panita».
        "la_fija_escribe"
    } else {
        // No preguntó nada y no se entiende: lo que siempre viene al caso (dueño, 22-dic).
        "la_fija"
    };
    // Acordaron el día y no la hora: no se le dice una que nadie puso.
    let sin_hora = s.cita.is_some_and(|(para, _)| s.ajustes.local(para).1 >= s.ajustes.citas_hasta);
    let clave = if clave == "sostener_cita" && sin_hora { "cita_abierta" } else { clave };
    let mayuscula: String = dia.chars().take(1).flat_map(char::to_uppercase).chain(dia.chars().skip(1)).collect();
    let datos = [("{dia}", dia.as_str()), ("{hora}", hora.as_str()), ("{dias}", mayuscula.as_str()), ("{trato}", "")];
    let Some((texto, gancho)) = frase(clave, s, if s.cita.is_some() { &datos } else { &[] }) else { return duda };
    if ya_escrita(&texto, s) {
        return omitir("Ya se le sostuvo la conversación y sigue esperando a una persona");
    }
    crate::sabido::sin_preguntar_cual(Contestacion { texto, gancho, omitida: None, adjunto: None, ..duda }, s)
}

pub(crate) fn responder(s: &Situacion) -> Contestacion {
    let sin_responder = hilo::de_ahora(s.historia);
    if sin_responder.is_empty() {
        return omitir("Ya está contestado");
    }
    // Llamó y nadie alcanzó a contestar: es la señal más clara de que quiere comprar. Se le escribe enseguida y el dueño se entera, para que le devuelva la llamada.
    // A uno se le siguió escribiendo como si nada, y se enfrió (23-dic).
    let llamo = |l: &Linea| !l.propio && l.texto.as_deref() == Some(orbita_datos::mensajes::LLAMADA_PERDIDA);
    if sin_responder.iter().any(|l| llamo(l)) {
        const AVISO: &str = "Te llamó y no alcanzaste a contestar: devuélvele la llamada";
        let quedan: Vec<Linea> = s.historia.iter().enumerate().filter(|(n, l)| *n >= sin_responder.len() || !llamo(l)).map(|x| x.1.clone()).collect();
        if quedan.first().is_some_and(|l| !l.propio) {
            let c = responder(&Situacion { historia: &quedan, ..*s });
            return Contestacion { aviso: Some(c.aviso.as_ref().map_or_else(|| AVISO.into(), |a| format!("{AVISO}. {a}"))), ..c };
        }
        let trato = [("{trato}", crate::promesas::trato(s.historia).0)];
        return match frase("llamada_perdida", s, &trato).filter(|x| s.abierto && !ya_escrita(&x.0, s)) {
            Some((texto, gancho)) => Contestacion { texto, gancho, aviso: Some(AVISO.into()), etapa: Some("negociando"), ..Default::default() },
            None => Contestacion { aviso: Some(AVISO.into()), ..omitir("Volvió a llamar y ya se le escribió") },
        };
    }
    // Una foto puede ser un comprobante. Va primero: con dinero de por medio no se adivina.
    let escritos: Vec<&str> = sin_responder.iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    if s.abierto && let Some(c) = crate::tratos::imagen(s, &escritos) {
        return c;
    }
    // Las fotos de lo que quiere vender o cambiar: se le agradecen y se sigue; el valor lo pone una persona.
    if sin_responder.iter().any(|l| matches!(l.tipo.as_str(), "imagen" | "video"))
        // Un álbum trae, además de sus fotos, un mensaje vacío.
        && sin_responder.iter().all(|l| matches!(l.tipo.as_str(), "imagen" | "video" | "texto" | "no_soportado"))
        && habla_del_suyo(s)
        && let Some((texto, gancho)) = frase("fotos_del_suyo", s, &[]).filter(|x| !ya_escrita(&x.0, s))
    {
        return Contestacion { texto, gancho, ayuda: Some("Mandó fotos del vehículo que quiere vender o cambiar: dile cuánto".into()), etapa: Some("negociando"), ..Default::default() };
    }
    if !escritos.is_empty() && escritos.iter().all(|t| orbita_intenciones::es_automatico(t)) {
        return omitir("Es el mensaje automático de otro negocio");
    }
    // De un audio oído a medias, lo que pide suele estar claro: un cliente dijo «el sábado más seguro» y se le pidió que lo escribiera.
    let claro = |l: &Linea| {
        l.tipo == "audio" && l.texto.as_deref().is_some_and(|t| detectar(t).iter().any(|i| !i.es_social()) || (piensa_venir(&normalizar(t)) && !dias_que_nombra(&normalizar(t), 0).is_empty()))
    };
    let confuso = |l: &&&Linea| l.tipo != "texto" && !claro(l);
    if sin_responder.iter().any(|l| l.tipo == "audio" && !claro(l)) {
        return dudar("Mandó un audio que no se entiende bien");
    }
    if let Some(c) = negociar::nos_corrige(s) {
        return c;
    }
    if sin_responder.iter().any(|l| confuso(&l)) {
        // Una foto que no es de las nuestras, con algo escrito: manda lo que dice.
        let textos: Vec<&str> = sin_responder.iter().rev().filter(|l| matches!(l.tipo.as_str(), "texto" | "imagen")).filter_map(|l| l.texto.as_deref()).collect();
        let (pide, _) = entender(s, &textos);
        if let Some(c) = negociar::foto_ajena(s, &textos, &pide) {
            return c;
        }
        if pide.iter().all(|i| i.es_social()) {
            return dudar("Mandó una foto o un archivo");
        }
        let sin_foto: Vec<Linea> = s.historia.iter().enumerate().filter(|(n, l)| *n >= sin_responder.len() || !confuso(&l)).map(|x| x.1.clone()).collect();
        let c = responder(&Situacion { historia: &sin_foto, ..*s });
        return Contestacion { aviso: c.aviso.clone().or(Some("También mandó una foto".into())), ..c };
    }
    let textos: Vec<&str> = sin_responder.iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    // Un «.» o un «?» suelto, sin palabras ni emojis: no hay nada que contestar.
    if !textos.is_empty() && textos.iter().all(|t| t.chars().all(|c| c.is_ascii_punctuation() || c.is_whitespace())) && !textos.iter().any(|t| t.contains('?')) {
        return omitir("Solo un signo");
    }
    if !textos.is_empty() && textos.iter().all(|t| orbita_intenciones::solo_se_rie(t)) {
        return omitir("Solo se ríe");
    }
    // «Ok listo, ya reviso» … «Saludos»: a media charla se despide. Contestarle otra vez «muy buenos días» no lo hace nadie (un cliente, 23-dic).
    let conversaban = s.historia.iter().find(|l| l.propio).zip(sin_responder.last()).is_some_and(|(mio, suyo)| suyo.fecha - mio.fecha < 3 * 3600);
    let se_va = |l: &Linea| l.texto.as_deref().is_some_and(|t| matches!(limpiar(t).as_str(), "saludos" | "un saludo" | "saludos cordiales" | "muchos saludos" | "saludos amigo" | "saludos estimado"));
    if conversaban && sin_responder.iter().any(|l| se_va(l)) {
        let quedan: Vec<Linea> = s.historia.iter().enumerate().filter(|(n, l)| *n >= sin_responder.len() || !se_va(l)).map(|x| x.1.clone()).collect();
        return if quedan.first().is_some_and(|l| !l.propio) { responder(&Situacion { historia: &quedan, ..*s }) } else { omitir("Se despide") };
    }
    // «Ya no, gracias, compré otro» … «oiga, pero mi hermano sí busca»: vale lo último que dijo.
    let adios = |l: &Linea| l.texto.as_deref().is_some_and(|t| detectar(t).contains(&Intencion::Descarte));
    if sin_responder.len() > 1 && !adios(sin_responder[0]) && sin_responder.iter().any(|l| adios(l)) && vuelve_a_preguntar(&Situacion { historia: &s.historia[..1], ..*s }) {
        let quedan: Vec<Linea> = s.historia.iter().enumerate().filter(|(n, l)| *n >= sin_responder.len() || !adios(l)).map(|x| x.1.clone()).collect();
        return responder(&Situacion { historia: &quedan, ..*s });
    }
    let (mut pide, caso) = entender(s, &textos);
    // «No gracias, está muy antiguo»: descarta ese por viejo, no se despide.
    if s.abierto && let Some(c) = crate::seguido::muy_viejo(s, &normalizar(&textos.join(" ")), &pide) {
        return c;
    }
    // «Ok», «listo, gracias» a «se lo confirmo y le aviso»: queda esperando. Lo que sigue es cumplirle.
    if hilo::queda_en_avisar(s.historia) && !pide.is_empty() && pide.iter().all(|i| matches!(i, Intencion::Si | Intencion::Cortesia)) && !textos.iter().any(|t| t.contains('?')) {
        return omitir("Queda esperando lo que se le dijo que se le avisa");
    }
    if let Some(c) = crate::detalles::con_sinceridad(s, &textos).filter(|_| s.abierto).or_else(|| crate::detalles::agradece_de_entrada(s, &textos)).or_else(|| crate::detalles::antes_que_nada(s, &textos).filter(|_| s.abierto)).or_else(|| crate::maestro::primero(s, &textos, &pide)) {
        return c;
    }
    // Reserva, abona, pregunta cuánto le falta o se quiere llevar lo suyo.
    if s.abierto && let Some(c) = crate::tratos::contestar(s, &textos) {
        return c;
    }
    if let Some(c) = caso.filter(|c| c.tema == "persona") {
        return Contestacion { caso: Some(c.id), ..dudar(format!("Lo atiende una persona: se parece a «{}»", c.frase)) };
    }
    // «Sí fui, pero no me gustó ninguno», «fui y nadie me atendió»: cuenta que vino. Va antes que el «no me gustó» y que la queja sueltos, que son solo un pedazo de la frase.
    if s.abierto && let Some(c) = crate::seguido::no_lo_vio(s, &textos).or_else(|| crate::seguido::desconfia(s, &textos)).or_else(|| tras_la_visita(s, &textos, &pide).filter(|c| c.vino || c.calma)) {
        return Contestacion { texto: saludando(s, &textos, &c.texto), ..c };
    }
    // «Nadie me contesta»: se le contesta. Es lo único que se queja de eso.
    if textos.iter().any(|t| orbita_intenciones::vendedor::nadie_le_contesta(t))
        && let Some((texto, gancho)) = frase("disculpa_demora", s, &[("{trato}", crate::promesas::trato(s.historia).0)]).filter(|x| s.abierto && !ya_escrita(&x.0, s))
    {
        return Contestacion { texto, gancho, aviso: Some("Dice que nadie le contesta".into()), etapa: Some("interesado"), ..Default::default() };
    }
    // «Qué pésima atención»: se le piden disculpas enseguida y se le contesta lo demás que pida. Quedarse callado le daba la razón (simulacro del 24-dic). Un reclamo de
    // verdad lo atiende una persona.
    if s.abierto
        && textos.iter().any(|t| orbita_intenciones::vendedor::molesto_por_la_atencion(t))
        && let Some((perdon, gancho)) = frase("disculpa_molesto", s, &[("{trato}", crate::promesas::trato(s.historia).0)]).filter(|x| !ya_escrita(&x.0, s))
    {
        const MOLESTO: &str = "Está molesto por la atención: escríbele tú también";
        let demas: Vec<String> = textos.iter().flat_map(|t| t.split([',', '.', ';', '\n'])).map(str::trim).filter(|t| !t.is_empty() && !orbita_intenciones::vendedor::molesto_por_la_atencion(t)).map(str::to_owned).collect();
        if demas.iter().any(|t| detectar(t).iter().any(|i| !i.es_social())) {
            let mut h: Vec<Linea> = s.historia[sin_responder.len()..].to_vec();
            h.insert(0, Linea { texto: Some(demas.join(", ")), propio: false, tipo: "texto".into(), fecha: s.historia[0].fecha });
            let c = responder(&Situacion { historia: &h, primero: false, ..*s });
            if c.omitida.is_none() {
                let primero = natural::oraciones(&perdon).into_iter().next().unwrap_or_default();
                return Contestacion { texto: format!("{primero}\n\n{}", c.texto.replace("{saludo}{presentacion}. ", "")), aviso: Some(MOLESTO.into()), ..c };
            }
        }
        return Contestacion { texto: perdon, gancho, aviso: Some(MOLESTO.into()), etapa: Some("interesado"), ..Default::default() };
    }
    // «Ya me mandaron eso tres veces»: se le piden disculpas y se sigue con el que le gustó.
    if s.abierto
        && pide.iter().all(|i| i.es_social() || matches!(i, Intencion::Fotos | Intencion::Catalogo | Intencion::Interes))
        && textos.iter().any(|t| orbita_intenciones::vendedor::ya_se_lo_mandamos(t))
        && let Some((texto, gancho)) = frase("ya_lo_tiene", s, &[("{trato}", crate::promesas::trato(s.historia).0)]).filter(|x| !ya_escrita(&x.0, s))
    {
        return Contestacion { texto, gancho, aviso: Some("Dice que ya se le mandó lo mismo varias veces".into()), etapa: Some("interesado"), ..Default::default() };
    }
    // Quiere tratar con alguien, o pregunta si habla con un programa: contesta una persona, nunca «sí, soy una persona».
    if pide.contains(&Intencion::Humano) {
        return crate::vendedor::llamada(s, &textos).filter(|_| s.abierto).unwrap_or_else(|| dudar("Quiere hablar con una persona"));
    }
    if pide.contains(&Intencion::Descarte) {
        // «Ya no me interesa el Golf. Mejor muéstreme algo más alto»: lo último es lo que quiere (tanda W, 26-dic).
        if let Some(ultimo) = sin_responder.iter().find_map(|l| l.texto.as_deref()).filter(|_| sin_responder.len() > 1) {
            let quiere = detectar(ultimo);
            if !quiere.contains(&Intencion::Descarte) && quiere.iter().any(|i| !i.es_social()) {
                let quedan: Vec<Linea> = s.historia.iter().enumerate().filter(|(n, _)| *n == 0 || *n >= sin_responder.len()).map(|x| x.1.clone()).collect();
                return responder(&Situacion { historia: &quedan, ..*s });
            }
        }
        // Callar es dejarlo hablando solo: se le agradece, una vez, y ya.
        let conversaban = (s.historia.iter().any(|l| l.propio) || textos.iter().any(|t| t.split_whitespace().count() > 6)) && textos.iter().all(|t| !t.contains('?'));
        return match frase("ya_no_le_interesa", s, &[("{trato}", crate::promesas::trato(s.historia).0)]).filter(|x| s.abierto && conversaban && !ya_escrita(&x.0, s)) {
            Some((texto, gancho)) => Contestacion { texto, gancho, calma: true, etapa: Some("descartado"), ..Default::default() },
            None => Contestacion { etapa: Some("descartado"), ..omitir("Dice que ya no le interesa") },
        };
    }
    if s.abierto && let Some(c) = lo_suyo::como_se_vende(s, &textos) {
        return c;
    }
    let suyo = textos.iter().any(|t| orbita_intenciones::tiene_uno(t));
    // «¿Ustedes compran?» no es lo mismo que pedir ayuda para venderlo (dueño, 22-dic).
    let compran = textos.iter().any(|t| orbita_intenciones::pregunta_si_compran(t));
    // Preguntó si se recibe uno en parte de pago y ahora dice cuál tiene: ya dijo para qué. Se le piden los datos, no se le vuelve a preguntar (tanda T, 26-dic).
    let para_eso = suyo && s.historia.iter().filter(|l| l.tipo == "texto").filter_map(|l| l.texto.as_deref()).take(8).any(|t| { let t = normalizar(t); ["parte de pago", "parte de pag", "en permuta", "hacen cambio", "aceptan cambio"].iter().any(|x| t.contains(x)) });
    if s.abierto
        && para_eso
        && !compran
        && !lo_suyo::se_los_pedimos(s)
        && !textos.iter().any(|t| t.contains('?'))
        && pide.iter().all(|i| i.es_social() || matches!(i, Intencion::Cambio))
        // «Un Aveo 2008»: el año coincide con uno nuestro, y es el suyo.
        && !catalogo::que_le_interesa(&textos, None, s.vehiculos).iter().any(|x| x.1 == "nombrado")
        && let Some((texto, gancho)) = frase("datos_para_recibirlo", s, &[("{trato}", crate::promesas::trato(s.historia).0), ("{datos}", &lo_suyo::lo_que_falta(s))]).filter(|x| !ya_escrita(&x.0, s))
    {
        return Contestacion { texto: saludando(s, &textos, &texto), gancho, etapa: Some("negociando"), ..Default::default() };
    }
    let clave = if compran {
        Some("si_compramos")
    } else if pide.contains(&Intencion::Vende) {
        Some("vende_el_suyo")
    } else if suyo && !lo_suyo::se_los_pedimos(s) && pide.iter().all(|i| i.es_social() || matches!(i, Intencion::Presupuesto | Intencion::Contado)) && textos.iter().any(|t| { let t = normalizar(t); t.contains("alcanza") || t.contains("dolar") || t.contains("efectivo") }) {
        Some("da_el_suyo_y_dinero")
    } else if suyo && pide.iter().all(|i| i.es_social()) && !lo_suyo::se_los_pedimos(s) {
        Some("tiene_uno")
    } else {
        None
    };
    if s.abierto
        && let Some(clave) = clave
        && let Some((texto, gancho)) = if clave == "vende_el_suyo" { lo_suyo::lo_quiere_vender(s) } else { frase(clave, s, &[]).filter(|x| !ya_escrita(&x.0, s)) }
    {
        // Sin llamar a nadie todavía: Órbita junta los datos y las fotos, y con eso avisa.
        return Contestacion { texto: saludando(s, &textos, &texto), gancho, etapa: Some("negociando"), ..Default::default() };
    }
    let de = |cuando: &str| s.reglas.iter().find(|r| r.activa && r.cuando == cuando);
    if !s.abierto {
        return match de("fuera") {
            Some(r) => de_momento(s, r),
            None => omitir("Fuera del horario"),
        };
    }

    if let Some(c) = crate::maestro::contestar(s, &textos, &pide)
        .or_else(|| crate::detalles::contestar(s, &textos, &pide))
        .or_else(|| crate::anotado::contestar(s, &textos, &pide))
        .or_else(|| negociar::el_que_le_di(s, &textos, &pide))
        .or_else(|| crate::seguido::contestar(s, &textos, &pide))
        .or_else(|| crate::salio::contestar(s, &textos, &pide))
        .or_else(|| crate::salio::el_que_ya_no_esta(s, &textos, &pide))
        .or_else(|| lo_suyo::hacer_cuentas(s, &textos, &pide))
        .or_else(|| lo_suyo::trata(s, &textos, &pide))
        .or_else(|| donde_exactamente(s, &textos, &pide))
        .or_else(|| en_otro_color(s, &textos, &pide))
        .or_else(|| lo_sabe_el_dueno(s, &textos))
        .or_else(|| crate::otros_temas::contestar(s, &textos, &pide))
        .or_else(|| crate::vendedor::contestar(s, &textos, &pide))
        .or_else(|| crate::vendedor::lo_consulta(s, &textos, &pide))
        .or_else(|| crate::seguido::gasta_menos(s, &textos))
        .or_else(|| crate::otros_temas::segun_la_leccion(s, &textos, &pide))
    {
        return c;
    }
    // «Después me consigo la diferencia, ¿qué carrito tiene?»: pide algo ahora. El «después» ya no despide a nadie.
    if pide.iter().any(|i| !i.es_social() && !matches!(i, Intencion::Despues | Intencion::Interes | Intencion::Disponible | Intencion::Dia | Intencion::Visita)) {
        pide.retain(|i| *i != Intencion::Despues);
    }
    // Se le borraron los mensajes: se le manda todo de nuevo, con las palabras del dueño (24-dic).
    if (textos.iter().any(|t| orbita_intenciones::vendedor::perdio_los_mensajes(t)) || pide.is_empty() && lectura::dice(&textos, "borrado")) && !todas(s.vehiculos).is_empty() {
        let (como, _) = crate::promesas::trato(s.historia);
        if let Some((texto, gancho)) = frase("se_le_borro", s, &[("{trato}", como)]) {
            return Contestacion { texto, gancho, adjunto: Some(if toca_fotos(s) { Adjunto::Todas } else { Adjunto::Catalogo }), etapa: Some("interesado"), ..Default::default() };
        }
    }
    // «Explíqueme por escrito»: habla de un audio nuestro. Lo que decía lo sabe quien lo grabó.
    if textos.iter().any(|t| orbita_intenciones::vendedor::lo_quiere_escrito(t)) && s.historia.iter().take(20).any(|l| l.propio && l.tipo == "audio") {
        return dudar("Te pide que le escribas lo que le dijiste en el audio");
    }
    // «Ya voy a ver», «estoy en el trabajo»: algo que avance, no «cualquier duda me escribes» (guía del live, 24-dic).
    if let Some(c) = viaje::sale_del_trabajo(s, &textos).or_else(|| viaje::en_el_trabajo(s, &textos, &pide)).or_else(|| viaje::va_a_mirar(s, &textos, &pide)) {
        return c;
    }
    // «Mil gracias ya estoy mirando»: agradece y no pide nada.
    if pide.contains(&Intencion::Despues) && negociar::por_ahora_no(s, &textos, &pide).is_none() && textos.iter().any(|t| normalizar(t).contains("gracias")) && despedida(&textos, &pide) {
        return despedirse(s, &textos, &pide).unwrap_or_else(|| Contestacion { calma: true, etapa: Some("interesado"), ..omitir("Agradece y avisa después") });
    }
    let de_tema = |i: &Intencion| s.reglas.iter().find(|r| r.activa && r.cuando == "tema" && r.temas.iter().any(|t| t == i.texto()));
    if pide == [Intencion::Despues] && de_tema(&Intencion::Despues).is_none() {
        return Contestacion { calma: true, etapa: Some("interesado"), ..omitir("Dice que avisa después") };
    }
    // Habla de su propio vehículo (el que daría en parte de pago): cuánto vale, qué tiene, lo tasa una persona.
    let suyo = textos.iter().any(|t| es_suyo(&normalizar(t)));
    let ofrecia: bool = s.historia.iter().filter(|l| !l.propio).take(10).filter_map(|l| l.texto.as_deref()).any(|t| detectar(t).contains(&Intencion::Cambio));
    let pregunta_por_uno = pide.iter().any(|i| matches!(i, Intencion::Tecnico | Intencion::Precio | Intencion::Deuda | Intencion::Estado | Intencion::Papeles));
    // Si después del cambio se habló de uno nuestro («ese es el Corsa»), «qué precio tiene y qué detalles» es del nuestro.
    let del_nuestro = !suyo && (hilo::el_de_ahora(s.historia, s.vehiculos).is_some() || !hilo::dudosos(s.historia, s.vehiculos).is_empty());
    if (suyo || (ofrecia && !pide.contains(&Intencion::Cambio) && !del_nuestro))
        && pregunta_por_uno
        && catalogo::que_le_interesa(&textos, None, s.vehiculos).is_empty()
    {
        // «¿Cuánto valoran esa?» puede ser la nuestra: solo si dice que es la suya se le invita a traerla.
        const TASA: &str = "Habla de su vehículo para el cambio: lo tasa una persona";
        return if suyo || pide.contains(&Intencion::Cambio) { lo_suyo::tasar(s, TASA) } else { dudar(TASA) };
    }
    // Ya se le pidieron los datos de lo suyo y vuelve a preguntar cuánto le dan: eso lo tasa una persona.
    let ya_ofrecio = s.historia[sin_responder.len()..].iter().filter(|l| !l.propio).take(10).filter_map(|l| l.texto.as_deref()).any(|t| detectar(t).contains(&Intencion::Cambio));
    if pide.contains(&Intencion::Cambio) && (ya_ofrecio || (lo_suyo::pregunta_cuanto(&textos) && habla_del_suyo(&Situacion { historia: &s.historia[sin_responder.len()..], ..*s }))) {
        const YA: &str = "Ya dijo qué daría en parte de pago: lo tasa una persona";
        // Si en lo mismo dice qué día viene, se atiende la visita: el valor queda avisado.
        return if pide.iter().any(|i| matches!(i, Intencion::Dia | Intencion::Visita)) { dudar(YA) } else { lo_suyo::tasar(s, YA) };
    }
    // «Ya estoy en El Labrador, ¿por dónde es?»: está a un paso. Preguntarle «¿qué día le queda bien?» es no haberlo leído (simulacro del 24-dic). Los lugares los pone el
    // dueño, porque dependen de dónde queda el patio.
    if s.citas
        && let Some((texto, gancho)) = viaje::ya_esta_cerca(s, &textos)
    {
        let hoy = s.ajustes.local(s.ahora).0;
        return Contestacion {
            texto: con_direccion(texto, s),
            gancho,
            aviso: Some("Ya viene, está cerca del patio: espéralo".into()),
            cita: s.cita.is_none().then_some((hoy, None)),
            etapa: Some("negociando"),
            ..Default::default()
        };
    }
    // Ya viene o ya llegó: cliente caliente. Se le espera (si es horario de visitas) y se avisa a una persona enseguida.
    if textos.iter().any(|t| ya_viene(&normalizar(t))) || (textos.len() > 1 && ya_viene(&normalizar(&textos.join(" ")))) || (pide.is_empty() && lectura::dice(&textos, "viene")) {
        let Some(r) = de_tema(&Intencion::Visita) else { return dudar("Dice que viene ahora mismo") };
        const FUERA: &str = "Dice que viene ahora, fuera del horario de visitas";
        // «Hoy no se atiende»: que no venga de gana.
        if let Some((texto, gancho)) = cerrado(s, s.ajustes.local(s.ahora).0).filter(|x| !ya_escrita(&x.0, s)) {
            return Contestacion { texto, gancho, aviso: Some(FUERA.into()), etapa: Some("negociando"), ..Default::default() };
        }
        if !s.citas {
            // Que no llegue y encuentre cerrado: se le dice a qué hora. El dueño se entera enseguida, por si lo puede esperar.
            let (hoy, ahora) = s.ajustes.local(s.ahora);
            let temprano = s.ajustes.abre(hoy) && ahora < s.ajustes.visitas(hoy).0;
            let (como, _) = crate::promesas::trato(s.historia);
            let Some((texto, gancho)) = frase(if temprano { "aun_no_abre" } else { "hoy_ya_cierra" }, s, &[("{trato}", como)]).filter(|x| !ya_escrita(&x.0, s)) else { return dudar(FUERA) };
            let texto = if temprano { con_direccion(texto, s) } else { texto };
            return Contestacion { texto, gancho, cita: temprano.then_some((hoy, None)), aviso: Some(FUERA.into()), etapa: Some("negociando"), ..Default::default() };
        }
        // «Llego en 40 minutos», cuando faltan veinte para cerrar: que lo sepa antes de salir (cuarta tanda del simulacro, 24-dic).
        let (hoy, ahora) = s.ajustes.local(s.ahora);
        let (abre, cierra) = s.ajustes.visitas(hoy);
        if dentro_de(&normalizar(&textos.join(" "))).is_some_and(|m| ahora + m > cierra + 10)
            && let Some((texto, gancho)) = frase("no_alcanza_hoy", s, &[("{trato}", crate::promesas::trato(s.historia).0), ("{abre}", &decir_hora(abre)), ("{cierra}", &decir_hora(cierra))]).filter(|x| !ya_escrita(&x.0, s))
        {
            return Contestacion { texto, gancho, aviso: Some("Ya viene, y llegaría después de cerrar: dile si lo esperas".into()), etapa: Some("negociando"), ..Default::default() };
        }
        // «Ya estoy afuera»: que pase. «Voy para allá»: que se le espera.
        let t = format!(" {} ", limpiar(&textos.join(" ")));
        let llego = [" afuera ", " ya llegue ", " ya llegamos ", " estoy aqui ", " estamos aqui ", " estoy en el patio ", " estamos en el patio "].iter().any(|x| t.contains(x));
        // «Ya voy», sin decir a qué hora: «dime a qué hora estarías aquí para estar al pendiente», y nada más (dueño, 24-dic).
        let dice_cuando = cuando(&normalizar(&textos.join(" ")), 0).is_some_and(|c| c.minuto.is_some()) || [" minut", " hora", " horita", " ratito", " cerca ", " llegando ", " por ahi "].iter().any(|x| t.contains(x));
        let clave = if llego { Some("ya_llego") } else { (!dice_cuando).then_some("viene_ahora") };
        let dicho = clave.and_then(|k| frase(k, s, &[("{trato}", crate::promesas::trato(s.historia).0)])).map(|x| x.0).filter(|t| !ya_escrita(t, s));
        let solo_la_hora = clave == Some("viene_ahora") && dicho.is_some();
        let dicho = dicho.unwrap_or_else(|| "Perfecto, aquí te espero. Al llegar pregunta por {asesor}.".into());
        // La dirección, si todavía no la tiene; lo demás sobra.
        let sin_direccion = frase("direccion", s, &[]).is_none_or(|d| ya_escrita(&d.0, s));
        let mut c = terminar(s, r, if solo_la_hora && sin_direccion { dicho } else { con_direccion(dicho, s) }, None);
        if c.omitida.is_none() {
            c.etapa = Some("negociando");
            if s.ajustes.citas_solas {
                // El dueño se entera enseguida y Órbita sigue ahí: a «en una hora llego», justo después, nadie le contestaba (simulacro del 24-dic).
                c.aviso = Some(crate::salio::el_suyo_ya_no_esta(s).map_or_else(|| "Ya viene: espéralo".into(), |v| format!("Ya viene: espéralo. Preguntaba por {v}, que ya no está: tenle listo otro parecido")));
                c.cita = s.cita.is_none().then(|| (s.ajustes.local(s.ahora).0, None));
            } else {
                c.ayuda = Some("Viene ahora mismo: atiéndelo".into());
                c.entrega = true;
            }
        }
        return c;
    }
    if let Some(c) = viaje::cuantas_horas(s, &textos).or_else(|| viaje::como_llegar(s, &textos)).or_else(|| viaje::se_anima(s, &textos, &pide)) {
        return c;
    }
    if let Some(c) = negociar::por_ahora_no(s, &textos, &pide)
        .or_else(|| tras_la_visita(s, &textos, &pide))
        .or_else(|| solo_credito(s, &textos, &pide))
        .or_else(|| negociar::aparta(s, &textos, &pide))
        .or_else(|| negociar::no_puede_ese_dia(s, &textos, &pide))
        .or_else(|| acepta_el_dia(s, &textos, &pide))
    {
        return c;
    }
    if let Some(c) = cambia_el_dia(s, &textos, &pide).or_else(|| dos_dias(s, &textos, &pide)).or_else(|| un_dia_de_estos(s, &textos, &pide)) {
        return c;
    }
    // «Podría ir el jueves, ¿atiende?»: dice qué día viene y de paso pide algo. El día ya está dicho: se anota y no se le vuelve a preguntar.
    let dice_el_dia = |t: &str| piensa_venir(t) && !["no puedo", "no voy", "no podre", "no podria"].iter().any(|x| t.contains(x)) && cuando(t, 0).is_some_and(|c| c.dia.is_some());
    // «Tengo la plata lista, quiero el Corsa gris hoy»: pone el día aunque no diga «voy» (quinta tanda del simulacro, 24-dic).
    static LO_QUIERE_HOY: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(quiero|compro|comprar\w*|llevo|llevar\w*|necesito|retiro|retirar\w*)\b[^?]{0,30}\bhoy( mismo)?\b|\bhoy( mismo)? (lo |la |me lo |me la )?(compro|quiero|llevo|retiro|necesito)\b"));
    let lo_quiere_hoy = |t: &str| LO_QUIERE_HOY.is_match(t) && !t.contains("no ");
    if pide.iter().any(|i| matches!(i, Intencion::Ubicacion | Intencion::Horario | Intencion::Interes | Intencion::Disponible | Intencion::Precio)) && !pide.contains(&Intencion::Dia) && textos.iter().any(|t| { let t = normalizar(t); dice_el_dia(&t) || lo_quiere_hoy(&t) }) {
        pide.push(Intencion::Dia);
    }
    // «Ando buscando uno que esté al día en papeles, tengo 3.500»: dice cómo lo quiere; no pregunta qué debe uno (octava tanda del simulacro, 25-dic).
    static LO_QUIERE_AL_DIA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(busc\w+|quiero|quisiera|necesito|ando)\b.{0,60}\bque (este|esten|tenga|tengan|sea|no deba)\b.{0,30}\b(al dia|papeles|en regla|matricula\w*|nada)\b"));
    if pide.iter().any(|i| matches!(i, Intencion::Tipo | Intencion::Presupuesto)) && LO_QUIERE_AL_DIA.is_match(&normalizar(&textos.join(" "))) {
        pide.retain(|i| !matches!(i, Intencion::Deuda | Intencion::Papeles | Intencion::Estado));
    }
    // «¿Tiene la matrícula de este año?»: el año es el de la matrícula, no el que busca.
    if pide.contains(&Intencion::Deuda) && textos.iter().any(|t| { let t = normalizar(t); t.contains("matricul") && ["este ano", "del ano", "ano actual", "ano en curso"].iter().any(|x| t.contains(x)) }) {
        pide.retain(|i| !matches!(i, Intencion::Tipo | Intencion::Disponible));
    }
    // «¿Todos tienen deudas?» no habla de uno: preguntarle «¿de cuál?» no contesta.
    if pide.contains(&Intencion::Deuda) && textos.iter().any(|t| format!(" {} ", normalizar(t)).contains(" todos ")) && catalogo::que_le_interesa(&textos, None, s.vehiculos).is_empty() {
        return de_varios(s, &textos, &pide).unwrap_or_else(|| dudar("Pregunta por las deudas de todos: contéstale tú"));
    }
    if let Some(c) = negociar::pide_que_le_avisen(s, &textos, &pide).or_else(|| no_lo_tengo(s, &textos, &pide)) {
        return c;
    }
    if let Some(c) = negociar::caro(s, &textos, &pide) {
        return c;
    }
    if let Some(c) = de_varios(s, &textos, &pide) {
        return c;
    }
    if let Some(c) = negociar::lo_ultimo(s, &textos, &pide) {
        return c;
    }
    // «Q cilindraje», «mande fotos y q año es»: una respuesta corta por cada mensaje.
    if let Some(c) = crate::directo::contestar(s, &textos, &pide) {
        return c;
    }
    // «¿Cuánto cuesta el traspaso?» no pregunta el precio del carro.
    if pide.contains(&Intencion::Papeles) && pregunta_el_traspaso(s, &textos) && catalogo::que_le_interesa(&textos, None, s.vehiculos).is_empty() {
        pide.retain(|i| !matches!(i, Intencion::Precio | Intencion::Negociable));
    }
    if let Some(c) = para_ese(s, &textos, &pide) {
        return c;
    }
    if let Some(c) = entre_varios(s, &textos, &pide) {
        return c;
    }
    // «¿De contado o a crédito?» se contesta una vez: las dos respuestas dicen lo mismo.
    if pide.contains(&Intencion::Credito) {
        pide.retain(|i| *i != Intencion::Contado);
    }
    // «Información del vehículo 3, 4 y 12»: habla de los números del catálogo que tiene. Lo ve una persona.
    if textos.iter().any(|t| por_numero(&normalizar(t))) {
        return dudar("Pide vehículos por su número en el catálogo");
    }
    // Dijo que no a lo que se le ofrecía: se le pregunta qué busca, una vez. Insistir con lo mismo cansa.
    if pide.contains(&Intencion::No)
        && pide.iter().all(|i| i.es_social())
        && matches!(hilo::pregunta_pendiente(s.historia), Some(Pregunta::Venir | Pregunta::Interes | Pregunta::Ofrece))
        && let Some((texto, gancho)) = frase("no_le_interesa", s, &[])
        && !ya_escrita(&texto, s)
    {
        return Contestacion { texto, gancho, calma: true, ..Default::default() };
    }
    // Dijo que sí le interesa y ya tiene los datos: lo que sigue es poner el día.
    if textos.len() == 1
        && matches!(detectar(textos[0])[..], [Intencion::Si])
        && hilo::pregunta_pendiente(s.historia) == Some(Pregunta::Interes)
        && hilo::el_de_ahora(s.historia, s.vehiculos).is_some()
        && let Some((texto, gancho)) = frase("si_le_interesa", s, &[])
        && !ya_escrita(&texto, s)
    {
        return Contestacion { texto, gancho, etapa: Some("interesado"), ..Default::default() };
    }
    // «Sí, me gusta bastante», del que ya vio: lo que sigue es ponerle el día, no volver a enseñárselo.
    if pide.contains(&Intencion::Interes)
        && pide.iter().all(|i| i.es_social() || *i == Intencion::Interes)
        && !textos.iter().any(|t| t.contains('?'))
        && catalogo::que_le_interesa(&textos, None, s.vehiculos).is_empty()
        && s.cita.is_none()
        && hilo::el_de_ahora(s.historia, s.vehiculos).is_some_and(|v| v.estado == "disponible" && ya_lo_vio(s, v))
        && let Some((texto, gancho)) = frase("si_le_interesa", s, &[]).filter(|x| !ya_escrita(&x.0, s))
    {
        return Contestacion { texto, gancho, etapa: Some("interesado"), ..Default::default() };
    }
    let claros: Vec<Intencion> = pide.iter().copied().filter(|i| !i.es_social()).collect();
    let temas = if claros.is_empty() { pide.iter().copied().filter(|i| de_tema(i).is_some()).collect() } else { claros };
    if temas.is_empty() {
        // Saludar a quien preguntó algo que no se entiende parecería que nadie lo leyó.
        // Con un saludo delante, cuatro palabras que no se entienden ya son algo que quiso decir.
        let cortas = if pide.contains(&Intencion::Saludo) { 3 } else { 8 };
        // Aunque venga junto a un «buen día»: «¿ustedes podrian venir hasta aca?» no se contesta con un saludo.
        let pregunta = textos.iter().any(|t| {
            detectar(t).is_empty() && t.chars().any(char::is_alphanumeric) && (t.contains('?') || t.split_whitespace().count() > cortas)
        });
        // El primer mensaje que las reglas no conocen lo lee la red antes de contestarle solo con el saludo: «los feriados trabajan», «reciben Diners»
        // recibían «¿qué carrito busca?» aunque la red sí los entendía (cimientos, 25-dic).
        // Solo si nadie le ha escrito todavía: a media charla puede estar atendiéndolo una persona.
        if s.leido.is_none()
            && !pregunta
            && !s.historia.iter().any(|l| l.propio)
            && textos.iter().any(|t| detectar(t).is_empty() && t.split_whitespace().filter(|p| p.chars().any(char::is_alphabetic)).count() > 1)
            && let Some(i) = lectura::intencion(&textos).filter(|i| !i.es_social() && !matches!(i, Intencion::Descarte | Intencion::Humano))
        {
            return responder(&Situacion { leido: Some(i), ..*s });
        }
        // Un «hola» suelto en un chat que ya tenía conversación también se contesta: callar parece que nadie lo leyó.
        // Las gracias o un «ok», no.
        // «Bueno gracias, buen día» en una conversación que ya iba: es despedida, no saludo.
        let despide = !s.primero && pide.contains(&Intencion::Cortesia);
        return match de("primero").filter(|_| (s.primero || pide.contains(&Intencion::Saludo)) && !pregunta && !despide) {
            // Vuelve a saludar en una conversación que ya iba: se sigue desde donde quedó, sin presentarse otra vez.
            Some(r) if !s.primero && s.historia.iter().any(|l| l.propio) => {
                if let Some(c) = saluda_y_sigue(s) {
                    return c;
                }
                let suyo = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible").map(catalogo::hablado);
                let datos: Vec<(&str, &str)> = suyo.iter().map(|v| ("{el_vehiculo}", v.as_str())).collect();
                match frase("vuelve_a_saludar", s, &datos) {
                    Some((texto, gancho)) => Contestacion { gancho, ..terminar(s, r, texto, None) },
                    None => de_momento(s, r),
                }
            }
            Some(r) => de_momento(s, r),
            None if pide.is_empty() || pregunta => {
                // Con una persona viendo lo de su vehículo no se adivina: «¿qué pasó, cuénteme?» pregunta por eso.
                if lo_suyo::lo_ve_una_persona(s) {
                    return dudar("Pregunta por lo de su vehículo: contéstale tú");
                }
                let t = format!(" {} ", limpiar(&textos.join(" ")));
                if let Some(c) = crate::seguido::mismo_anuncio(s, &t) {
                    return c;
                }
                if [" es el mismo ", " es la misma ", " es lo mismo ", " son los mismos ", " son las mismas "].iter().any(|x| t.contains(x)) {
                    return dudar("Dice que es lo mismo que ya le mandaste");
                }
                // «¿En el patio o en otro lado?» … «en otro lado»: escoge de lo que se le dijo. No pide nada: sigue quien le preguntó.
                let mios: Vec<String> = s.historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).take(4).filter_map(|l| l.texto.as_deref()).map(|m| format!(" {} ", limpiar(m))).collect();
                if (2..=5).contains(&t.split_whitespace().count()) && mios.iter().any(|m| m.contains(&t)) {
                    return dudar("Te contestó lo que le preguntaste");
                }
                // Nadie lo entendió: lo lee la red neuronal, que reconoce lo mal escrito.
                if s.leido.is_none()
                    && let Some(i) = lectura::intencion(&textos).or_else(|| (negociar::se_le_invito(s) && lectura::quiza_viene(&textos)).then_some(Intencion::Visita))
                {
                    return responder(&Situacion { leido: Some(i), ..*s });
                }
                lectura::sin_reglas(s, &textos).unwrap_or_else(|| no_te_entendi(s, &textos))
            }
            None => despedirse(s, &textos, &pide).unwrap_or_else(|| omitir("Solo saluda o agradece")),
        };
    }
    // «¿Y ese gasta mucho?» … «el domingo voy»: el dato que no se sabe no deja mudo lo demás. Se le contesta lo otro y al dueño se le pregunta
    // eso; si solo preguntó eso y no se sabe de cuál, se le pregunta a él (ensayo de charlas enteras, 23-dic).
    if temas.contains(&Intencion::Dato) && de_tema(&Intencion::Dato).is_none() {
        let solo_dato = |t: &str| detectar(t).iter().all(|i| i.es_social() || *i == Intencion::Dato) && detectar(t).contains(&Intencion::Dato);
        let falta = textos.iter().copied().filter(|t| detectar(t).contains(&Intencion::Dato)).collect::<Vec<_>>().join(" · ");
        let quedan: Vec<Linea> = s.historia.iter().enumerate().filter(|(n, l)| *n >= sin_responder.len() || !l.texto.as_deref().is_some_and(solo_dato)).map(|x| x.1.clone()).collect();
        if quedan.len() < s.historia.len() && quedan.first().is_some_and(|l| !l.propio) {
            let c = responder(&Situacion { historia: &quedan, ..*s });
            if c.omitida.is_none() {
                return Contestacion { aviso: c.aviso.clone().or_else(|| Some(format!("Falta un dato: «{falta}»"))), pregunta: c.pregunta.clone().or(Some((None, falta))), ..c };
            }
        }
        let (como, _) = crate::promesas::trato(s.historia);
        if temas.iter().all(|i| *i == Intencion::Dato)
            && let Some((texto, gancho)) = frase("de_cual_dato", s, &[("{trato}", como)]).filter(|x| !ya_escrita(&x.0, s))
        {
            return Contestacion { texto: saludando(s, &textos, &texto), gancho, etapa: Some("interesado"), ..Default::default() };
        }
    }
    let mut con_regla: Vec<(Intencion, &Regla)> = temas.iter().filter_map(|i| de_tema(i).map(|r| (*i, r))).collect();
    // «Soy de Guayaquil, ¿dónde quedan?»: primero cuánto se demora; dónde es y qué día viene, después.
    if con_regla.iter().any(|x| x.0 == Intencion::Ubicacion) {
        con_regla.sort_by_key(|x| x.0 != Intencion::Viaje);
    }
    // «Vivo en Chone y me gusta el Megane», que ya vio: no se le repite la ficha.
    if con_regla.len() > 1 && con_regla.iter().any(|x| x.0 == Intencion::Viaje) && let [(v, "nombrado")] = catalogo::que_le_interesa(&textos, None, s.vehiculos)[..] && ya_lo_vio(s, v) {
        con_regla.retain(|x| x.0 != Intencion::Interes);
    }
    if let Some(i) = temas.iter().find(|i| de_tema(i).is_none() && (con_regla.is_empty() || !acompana(**i))) {
        // «¿Tiene aire y vidrios eléctricos?», otro dato que falta: se le dice que también se le averigua, y se le pregunta al dueño. Se quedaba sin respuesta.
        if *i == Intencion::Dato && let Some(c) = crate::seguido::lo_confirma(s, hilo::el_de_ahora(s.historia, s.vehiculos).map(|v| v.id), &textos, format!("Falta un dato: «{}»", textos.join(" · "))) {
            return Contestacion { texto: saludando(s, &textos, &c.texto), ..c };
        }
        return dudar(format!("Pregunta algo sin regla: {}", i.texto()));
    }

    if temas.len() == 1 && textos.iter().map(|t| t.split_whitespace().count()).sum::<usize>() > LARGO {
        return dudar("Cuenta algo largo: mejor que lo veas tú");
    }

    // No nombra ninguno, pero dice cómo lo quiere.
    let sin_nombrar = |t: &[&str]| catalogo::que_le_interesa(t, None, s.vehiculos).is_empty();
    let dichas: Vec<&str> = s.historia.iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).collect();
    // «Algo hasta 4.000»: busca, aunque antes hubiera hablado de uno.
    let algo = textos.iter().any(|t| [" algo ", " alguno ", " algun ", " otro ", " otros ", " opciones ", " que tiene", " carros ", " carritos ", " cuales "].iter().any(|x| format!(" {} ", limpiar(t)).contains(x)));
    let busca = pide.contains(&Intencion::Tipo) || (pide.contains(&Intencion::Presupuesto) && (algo || sin_nombrar(&dichas)));
    let oferta = if busca && sin_nombrar(&textos) { recomendar::ofrecer(&recomendar::gusto(s.historia), s.vehiculos, s.historia).map(|o| con_invitacion(o, s)) } else { None };

    // «Uno automático» dice cómo lo busca: no pregunta un dato de ninguno.
    let con_regla: Vec<(Intencion, &Regla)> = con_regla.into_iter().filter(|x| oferta.is_none() || x.0 != Intencion::Tecnico || textos.iter().any(|t| !orbita_intenciones::campos::campos(t).is_empty())).collect();

    let usadas_por_pedido = oferta.as_ref().is_some_and(|o| o.no_hay);
    if let Some(c) = economicos(s, &textos, &pide, busca) {
        return c;
    }
    let mut partes: Vec<String> = vec![];
    let mut adjunto = None;
    let mut entrada = "";
    let mut usadas: Vec<i64> = vec![];
    let mut aclarar: Option<String> = None;
    let mut escoge: Option<Adjunto> = None;
    let mut gancho: Option<String> = None;
    let mut cita: Option<(i64, Option<i32>)> = None;
    // Todavía no puso el día y la hora: Órbita sigue ayudándole; no hace falta llamar a nadie.
    let mut falta_el_dia = false;
    // «¿Podría acercarme el jueves, atiende?»: al decirle que se le espera ese día ya va el horario.
    let ya_pone_dia = con_regla.iter().any(|x| matches!(x.0, Intencion::Visita | Intencion::Dia | Intencion::Prueba)) && poner_dia(s, &textos).is_some_and(|d| d.cita.is_some());
    // Quien pide la dirección puede estar por salir: si hoy no se atiende, que lo sepa.
    let con_ubicacion = if s.ajustes.cerrado(s.ajustes.local(s.ahora).0).is_some() { "con_ubicacion_cerrado" } else { "con_ubicacion" };
    let invitar = |clave: &str, partes: &mut Vec<String>, gancho: &mut Option<String>| {
        // Si también dice que quiere venir, el día se le pregunta ahí.
        let ya = s.cita.is_some() || partes.iter().any(|p| p.contains('?')) || con_regla.iter().any(|(i, _)| matches!(i, Intencion::Visita | Intencion::Dia | Intencion::Prueba));
        if !ya && let Some((t, g)) = frase(clave, s, &[]).filter(|x| !ya_escrita(&x.0, s)) {
            *gancho = gancho.take().or(g);
            partes.push(t);
        }
    };
    for (i, r) in &con_regla {
        // «Voy el 27 con mi mecánico»: el día ya está dicho; ni el horario ni «qué día le queda bien» hacen falta.
        if ya_pone_dia && matches!(i, Intencion::Horario | Intencion::Estado) {
            continue;
        }
        if matches!(i, Intencion::Visita | Intencion::Dia | Intencion::Prueba) {
            if usadas.contains(&r.id) {
                continue;
            }
            usadas.push(r.id);
            falta_el_dia = true;
            if let Some(d) = poner_dia(s, &textos) {
                // «¿Tiene aire y puedo verlo hoy a las 4?»: el dato también (tanda U, 26-dic).
                partes.extend(crate::directo::de_paso(s, &textos));
                falta_el_dia = d.cita.is_none_or(|c| c.1.is_none());
                cita = d.cita;
                gancho = d.gancho;
                partes.push(sin_exclamar(d.texto, !partes.is_empty()));
                continue;
            }
            // Ya dijo qué día viene: «vienes hoy o te queda mejor mañana?» suena a «ya vienes, ya vienes» (dueño, 24-dic). Se le espera, y nada más.
            let hoy = s.ajustes.local(s.ahora).0;
            if let Some(dia) = s.cita.map(|(para, _)| s.ajustes.local(para).0).filter(|d| *d >= hoy) {
                falta_el_dia = false;
                let datos = [("{trato}", crate::promesas::trato(s.historia).0), ("{dia}", &*decir_dia(dia, hoy))];
                if let Some((t, g)) = ["te_espero", "agradece"].iter().find_map(|k| frase(k, s, &datos).filter(|x| !ya_escrita(&x.0, s))) {
                    gancho = gancho.take().or(g);
                    partes.push(t);
                }
                continue;
            }
            // Dijo que sí, o se le notan muchas ganas: se le dan dos días para elegir, que es más fácil que pensar uno.
            let clave = match hilo::pregunta_pendiente(s.historia) {
                Some(Pregunta::Venir | Pregunta::Dia) => Some("si_quiere_venir"),
                _ if s.interes >= interes::LISTO => Some("listo_para_comprar"),
                _ => None,
            };
            let (t, g) = clave.and_then(|c| frase(c, s, &[])).filter(|x| !ya_escrita(&x.0, s)).unwrap_or_else(|| version(r.texto.as_deref().unwrap_or_default(), s));
            gancho = g;
            partes.push(sin_exclamar(t, !partes.is_empty()));
            continue;
        }
        if matches!(i, Intencion::Tipo | Intencion::Presupuesto)
            && let Some(o) = &oferta
        {
            usadas.push(r.id);
            // «Económico, hasta 8000» pide dos cosas y se contesta con una.
            if !partes.contains(&o.texto) {
                partes.push(o.texto.clone());
            }
            if o.catalogo || pide.contains(&Intencion::Catalogo) {
                adjunto = Some(if toca_fotos(s) { Adjunto::Todas } else { Adjunto::Catalogo });
            } else if let [uno] = o.opciones[..]
                && pide.contains(&Intencion::Fotos)
            {
                // Pidió fotos y solo hay uno así: van todas las suyas.
                adjunto = Some(Adjunto::Fotos(vec![uno]));
            } else if !o.opciones.is_empty() {
                adjunto = Some(Adjunto::Opciones(o.opciones.clone()));
            }
            continue;
        }
        if r.adjunto.as_deref() == Some("ficha") {
            if usadas.contains(&r.id) {
                continue;
            }
            usadas.push(r.id);
            if *i == Intencion::Deuda {
                let v = catalogo::que_le_interesa(&s.historia.iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).collect::<Vec<_>>(), None, s.vehiculos);
                let dicho: Option<Vec<String>> =
                    v.iter().filter(|x| x.0.estado == "disponible").map(|x| Some(format!("{}\n{}", catalogo::linea(x.0), x.0.matricula.as_ref()?))).collect();
                match dicho.filter(|d| !d.is_empty()) {
                    Some(d) => partes.push(d.join("\n\n")),
                    None => return dudar("Pregunta qué debe un vehículo y el catálogo no lo dice"),
                }
                continue;
            }
            let Some((mut texto, a, cuantos)) = del_catalogo(s, &textos, &pide) else { return dudar("El catálogo está vacío") };
            // Falta saber de qué vehículo habla: eso se pregunta primero y solo, sin lo demás de esa regla.
            if cuantos == 0 && a.is_none() && texto.starts_with('¿') {
                aclarar = Some(texto);
                continue;
            }
            // Hay dos o tres que se llaman así: van sus fotos y escoge; lo demás que se le preguntaría, después.
            if cuantos == 0 && matches!(a, Some(Adjunto::Opciones(_))) && texto.ends_with('?') {
                (aclarar, escoge) = (Some(texto), a);
                continue;
            }
            if cuantos > 0 {
                entrada = entrar_en_tema(pide.contains(&Intencion::Disponible) && pregunta_si_hay(&textos), cuantos == 1, s.turno);
                // La moto: «la tengo», «aquí está la motito».
                if matches!(a, Some(Adjunto::Vehiculo(id)) if s.vehiculos.iter().any(|v| v.id == id && v.moto)) {
                    entrada = match entrada {
                        "Sí, todavía lo tengo:\n" => "Sí, todavía la tengo:\n",
                        "Sí, aquí está el carrito:\n" => "Sí, aquí está la moto:\n",
                        e => e,
                    };
                }
            }
            // Pide fotos de uno solo: van sus fotos, sin el PDF, y el pie dice cuál es y cuánto cuesta.
            adjunto = match a {
                Some(Adjunto::Vehiculo(id)) if pide.contains(&Intencion::Fotos) => match s.vehiculos.iter().find(|v| v.id == id && !v.fotos.is_empty()) {
                    Some(_) => {
                        // La ficha va de pie de la primera foto: no se repite suelta.
                        texto = String::new();
                        entrada = "Ahí van las fotos:\n";
                        Some(Adjunto::Fotos(vec![id]))
                    }
                    None => a,
                },
                a => a,
            };
            // La ficha y las fotos de un vehículo, una vez al día: después basta el texto. Si vuelve a pedir fotos que
            // ya tiene, mejor una persona (quizá quiere un video o un detalle).
            let dado = |id: i64| [Adjunto::Vehiculo(id), Adjunto::Fotos(vec![id])].iter().any(|a| s.dichos.contains(&nombre(a, s.vehiculos)));
            adjunto = match adjunto {
                Some(Adjunto::Fotos(ids)) if ids.len() == 1 && dado(ids[0]) => return crate::vendedor::mas_fotos(s, ids[0]),
                Some(Adjunto::Vehiculo(id)) if dado(id) => None,
                a => a,
            };
            // Delante de la ficha va su entrada («ahí van los datos:»), aunque antes se conteste otra cosa.
            partes.push(format!("{FICHA}{texto}"));
            // Sin saber de qué vehículo habla, la frase del negocio podría no venir al caso.
            // Si además pregunta dónde, por los papeles o cuándo puede venir, esa respuesta ya lo invita: dos veces sobra.
            let ya_invita = con_regla.iter().any(|(i, _)| matches!(i, Intencion::Visita | Intencion::Dia | Intencion::Prueba | Intencion::Ubicacion | Intencion::Papeles | Intencion::Negociable | Intencion::Oferta | Intencion::Viaje));
            if cuantos > 0 && !ya_invita {
                let nuestras = s.historia.iter().filter(|l| l.propio).count();
                // Según las ganas que se le noten: al que está listo, el día; al que solo mira, qué necesita; a los demás, la
                // invitación de siempre.
                // A quien vive lejos no se le pregunta cuándo viene ni cuánto tiene: se le consigue un descuento y se cierra por aquí (dueño, 24-dic).
                let lejos = viaje::vive_lejos(s);
                let clave = if lejos {
                    Some("lejos_ese")
                } else if s.interes >= interes::LISTO && nuestras > 0 {
                    Some("listo_para_comprar")
                } else if (pide.contains(&Intencion::Interes) || nuestras > 0) && recomendar::gusto(s.historia).dinero.is_none() && !pide.contains(&Intencion::Fotos) {
                    // Preguntarle cuánto tiene ayuda con el precio (dueño, 22-dic), pero deja callada a la mitad. Se turnan según lo que más deja conversando.
                    Some(crate::jugadas::cierre(s))
                } else if s.interes < interes::MIRANDO - 10 && nuestras > 2 {
                    Some("que_necesita")
                } else {
                    None
                };
                let nombre = hilo::el_de_ahora(s.historia, s.vehiculos).map(|v| catalogo::sin_confundir(v, s.vehiculos)).unwrap_or_default();
                let datos = [("{trato}", crate::promesas::trato(s.historia).0), ("{el_vehiculo}", nombre.as_str())];
                let suya = clave.filter(|_| !(lejos && nombre.is_empty())).and_then(|c| frase(c, s, &datos)).filter(|x| !ya_escrita(&x.0, s));
                if let Some((t, g)) = suya.or_else(|| r.texto.as_ref().filter(|_| !lejos).filter(|t| !ya_dicha(t, s)).map(|t| version(t, s))) {
                    gancho = gancho.or(g);
                    partes.push(t);
                }
            }
            continue;
        }
        if usadas.contains(&r.id) && r.texto.is_some() {
            continue;
        }
        usadas.push(r.id);
        if r.adjunto.as_deref() == Some("catalogo") {
            if !s.vehiculos.iter().any(|v| v.estado == "disponible") {
                return dudar("El catálogo está vacío");
            }
            adjunto = Some(if toca_fotos(s) { Adjunto::Todas } else { Adjunto::Catalogo });
        }
        match &r.texto {
            Some(t) => {
                // Ya las vio y las pide otra vez: con otras palabras, que las de antes no se repiten.
                let de_nuevo = textos.iter().any(|t| ["otra vez", "de nuevo", "nuevamente", "vuelv"].iter().any(|x| normalizar(t).contains(x)));
                let otra_vez = (de_nuevo && matches!(adjunto, Some(Adjunto::Todas | Adjunto::Catalogo)) && r.adjunto.is_some() && s.visto.is_some())
                    .then(|| frase("todo_otra_vez", s, &[("{trato}", crate::promesas::trato(s.historia).0)]))
                    .flatten();
                let suya = otra_vez.or_else(|| (adjunto == Some(Adjunto::Todas) && r.adjunto.is_some()).then(|| frase("todas_las_fotos", s, &[])).flatten());
                let (t, g) = suya.unwrap_or_else(|| version(t, s));
                gancho = gancho.or(g);
                partes.push(t);
            }
            None => {
                // La placa no son los papeles: se contesta con la del vehículo del que habla.
                if *i == Intencion::Papeles && textos.iter().any(|t| pregunta_la_placa(&normalizar(t))) {
                    let suyo = catalogo::que_le_interesa(&textos, None, s.vehiculos).first().map(|x| x.0).or_else(|| hilo::el_de_ahora(s.historia, s.vehiculos));
                    let Some((l, p)) = suyo.and_then(|v| provincia(v.externo.as_deref()?)) else {
                        return match frase("dato_confirmo", s, &[]).filter(|x| !ya_escrita(&x.0, s)) {
                            Some((texto, gancho)) => Contestacion { texto: saludando(s, &textos, &texto), gancho, etapa: Some("interesado"), aviso: Some("Pregunta por la placa de un vehículo".into()), pregunta: Some((suyo.map(|v| v.id), textos.join(" · "))), ..Default::default() },
                            None => dudar("Pregunta por la placa de un vehículo"),
                        };
                    };
                    partes.push(format!("Es placa {l}, de {p}."));
                    continue;
                }
                // Lo que cuesta el traspaso se dice solo a quien lo pregunta, o a quien insiste con los papeles.
                if *i == Intencion::Papeles && pregunta_el_traspaso(s, &textos) {
                    match frase("traspaso_aparte", s, &[]) {
                        Some((t, _)) => partes.push(t),
                        None => return dudar("Pregunta cuánto cuesta el traspaso"),
                    }
                    invitar("con_papeles", &mut partes, &mut gancho);
                    continue;
                }
                if *i == Intencion::Ubicacion
                    && let Some((d, _)) = frase("direccion", s, &[])
                {
                    partes.push(que_pregunte(d, s));
                    invitar(con_ubicacion, &mut partes, &mut gancho);
                    continue;
                }
                // «Pasa que vivo en Manabí»: cuánto tarda el bus, y que se anime.
                if *i == Intencion::Viaje
                    && con_regla.iter().all(|x| matches!(x.0, Intencion::Viaje | Intencion::Interes))
                    && !ya_pone_dia
                    && let Some((t, g)) = viaje::animo(s).or_else(|| viaje::pregunta_ciudad(s)).or_else(|| viaje::le_parece_lejos(s))
                {
                    gancho = gancho.take().or(g);
                    partes.push(t);
                    continue;
                }
                // Pidió además otra cosa: cuánto se demora, y ya.
                if *i == Intencion::Viaje && let Some((t, g)) = viaje::cuanto_tarda(s) {
                    gancho = gancho.take().or(g);
                    partes.push(t);
                    continue;
                }
                let v: Vec<_> = s.respuestas.iter().filter(|x| x.tema == i.texto()).collect();
                if v.is_empty() && r.adjunto.is_none() {
                    return dudar(format!("No hay una respuesta guardada para: {}", i.texto()));
                }
                partes.extend(v.get(s.turno % v.len().max(1)).map(|x| x.texto.clone()));
                // Solo la dirección cierra la charla (medido): se aprovecha para preguntar qué día viene.
                match i {
                    Intencion::Ubicacion => invitar(con_ubicacion, &mut partes, &mut gancho),
                    Intencion::Papeles => invitar("con_papeles", &mut partes, &mut gancho),
                    _ => {}
                }
            }
        }
    }
    // Con el catálogo van todos los precios: «¿de cuál te paso los datos?» sobra.
    // Ya se le están enseñando los que encajan con lo que busca: «¿de cuál te paso los datos?» sobra, y se llevaba las fotos (séptima tanda del simulacro, 24-dic).
    let ya_ensena = oferta.as_ref().is_some_and(|o| o.catalogo || !o.opciones.is_empty());
    if let Some(t) = aclarar.filter(|_| cita.is_none() && !ya_ensena).filter(|_| !(pide.contains(&Intencion::Catalogo) && matches!(adjunto, Some(Adjunto::Catalogo | Adjunto::Todas)))) {
        // Lo que se contesta sin preguntar (horario, dónde, cómo se paga) queda; las preguntas esperan a saber cuál.
        partes.retain(|p| !p.contains('?'));
        partes.push(t);
        adjunto = escoge.or(adjunto.filter(|a| *a == Adjunto::Catalogo));
    }
    // El catálogo solo, sin una palabra, casi nadie lo contesta (medido: 1 de 83).
    if adjunto == Some(Adjunto::Catalogo)
        && partes.iter().all(|p| p.trim().is_empty())
        && let Some((t, g)) = frase("con_catalogo", s, &[])
    {
        gancho = g;
        partes.push(t);
    }
    // «¿Qué modelos tiene?»: con el catálogo basta. Lo mismo dicho de dos formas parece una descarga.
    if pide.contains(&Intencion::Catalogo) && partes.len() > 1 {
        partes.retain(|p| p.strip_prefix(FICHA).unwrap_or(p) != s.ajustes.disponibles);
    }
    partes.dedup();
    if !s.catalogo_dado {
        match adjunto {
            Some(Adjunto::Catalogo) => gancho = Some(CATALOGO_COMO[0].into()),
            Some(Adjunto::Todas) => gancho = Some(CATALOGO_COMO[1].into()),
            _ => {}
        }
    }
    // La ficha y su frase cuentan como una sola cosa.
    let de_mas = partes.len() > PARTES + 1;
    partes.truncate(PARTES + 1);
    let regla = con_regla[0].1;
    let mut c = terminar(s, regla, partes.join("\n\n").replace(FICHA, ""), adjunto);
    if c.omitida.is_none() {
        // Solo fotos: «aquí tienes las fotos:» va por su lado, para que la pregunta salga después de ellas.
        let con: Vec<String> = partes.iter().map(|p| match p.strip_prefix(FICHA) { Some("") => entrada.trim_end().to_owned(), Some(t) => format!("{entrada}{t}"), None => p.clone() }).filter(|p| !p.trim().is_empty()).collect();
        c.texto = una_pregunta(&saludando(s, &textos, con.join("\n\n").trim()));
        c.etapa = Some("interesado");
        c.gancho = gancho;
        c.cita = cita;
        if usadas_por_pedido {
            c.pedido = pedidos::que_busca(s, &textos);
        }
        // Mientras solo falta el día o la hora, sigue Órbita: llamar a una persona dejaría al cliente esperando.
        let avisa = con_regla.iter().find(|x| x.1.avisa && !(falta_el_dia && matches!(x.0, Intencion::Visita | Intencion::Dia | Intencion::Prueba)));
        c.calma = pide.contains(&Intencion::Despues) || avisa.is_some();
        if falta_el_dia || cita.is_some() {
            c.etapa = Some("negociando");
        }
        if let Some((d, Some(m))) = cita {
            let (hoy, _) = s.ajustes.local(s.ahora);
            if s.ajustes.citas_solas {
                // Quedó confirmada: Órbita sigue atendiéndolo y el dueño solo se entera.
                c.aviso = Some(negociar::aviso_de_cita(s, d, Some(m), &[]));
            } else {
                c.ayuda = Some(format!("Quiere venir {} a las {}: confírmaselo", decir_dia(d, hoy), decir_hora(m)));
                c.entrega = true;
            }
        } else if let Some((_, r)) = avisa {
            // Si el dueño dejó que Órbita se encargue, se le avisa y la conversación sigue.
            if s.ajustes.citas_solas {
                c.aviso = Some(r.nombre.clone());
            } else {
                c.ayuda = Some(r.nombre.clone());
                c.entrega = true;
            }
            c.etapa = Some("negociando");
        } else if de_mas {
            let m = Some("Preguntó varias cosas y falta contestar alguna".into());
            if s.ajustes.citas_solas { c.aviso = m } else { c.ayuda = m }
        }
    }
    // «¿Y las llantas?», «¿le han cambiado algo?», después de «venga a revisarlo con calma»: es otra pregunta. Se le averigua, en vez de callar (tanda O, 25-dic).
    if c.omitida.as_deref() == Some("Hoy ya se le dijo lo mismo")
        && pide.iter().any(|i| matches!(i, Intencion::Estado | Intencion::Garantia | Intencion::Dato))
        && !pide.iter().any(|i| matches!(i, Intencion::Precio | Intencion::Negociable))
        && s.abierto
        && let Some(v) = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible")
        && let Some(c) = crate::seguido::lo_confirma(s, Some(v.id), &textos, format!("Pregunta algo más de {}: «{}»", catalogo::hablado(v), textos.join(" · ")))
    {
        return c;
    }
    // «Cuánto?», con los dos recién mandados: lo que cuesta cada uno, no silencio (cuarta tanda del simulacro, 24-dic).
    if c.omitida.as_deref() == Some("Hoy ya se le dijo lo mismo") && pide.iter().any(|i| matches!(i, Intencion::Precio | Intencion::Disponible | Intencion::Interes | Intencion::Tecnico)) {
        let mut vistos: Vec<&Vehiculo> = hilo::mostrados(s.historia, s.vehiculos).into_iter().filter(|v| v.estado == "disponible").collect();
        // Del que se habla puede no haberse mandado todavía la ficha.
        if vistos.is_empty() {
            vistos.extend(hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible" && !s.dichos.iter().any(|d| d.contains(&catalogo::linea(v)))));
        }
        if (1..=4).contains(&vistos.len()) {
            let iguales = |v: &Vehiculo| vistos.iter().filter(|x| catalogo::hablado(x) == catalogo::hablado(v)).count() > 1;
            let lineas: Vec<String> = vistos
                .iter()
                .map(|v| {
                    let suya = en_una_linea(v);
                    if iguales(v) { let n = catalogo::conversado(v, &vistos); suya.replacen(&capital(&catalogo::hablado(v)), &capital(&n), 1) } else { suya }
                })
                .collect();
            let texto = lineas.join("\n");
            if !ya_escrita(&texto, s) {
                let sigue = frase(if vistos.len() == 1 { "invita_uno" } else { "invita_varios" }, s, &[]).filter(|x| !ya_escrita(&x.0, s)).map(|x| format!("\n\n{}", x.0)).unwrap_or_default();
                return Contestacion { texto: format!("{texto}{sigue}"), etapa: Some("interesado"), ..Default::default() };
            }
        }
    }
    c
}

/// Con la primera letra en mayúscula.
fn capital(t: &str) -> String {
    let mut l = t.chars();
    l.next().map(|c| c.to_uppercase().chain(l).collect()).unwrap_or_default()
}

/// «Claro que sí, aún está disponible» y «¡Claro que sí! Dime el día»: la segunda exclamación sobra.
fn sin_exclamar(t: String, sigue: bool) -> String {
    match t.split_once("! ") {
        Some((e, resto)) if sigue && e.starts_with('¡') && !resto.trim().is_empty() => resto.to_owned(),
        _ => t,
    }
}

/// «¿Los papeles van notariados?», «¿cuánto cuesta el traspaso?», «¿el traspaso está incluido?».
fn pregunta_el_traspaso(s: &Situacion, textos: &[&str]) -> bool {
    let t = normalizar(&textos.join(" "));
    let tiene = |v: &[&str]| v.iter().any(|x| t.contains(x));
    let insiste = || {
        s.historia[hilo::de_ahora(s.historia).len()..].iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).any(|t| detectar(t).contains(&Intencion::Papeles))
    };
    tiene(&["notari", "incluye todo", "incluido todo", "todo incluido", "con todo incluid"]) || (tiene(&["traspas"]) && (tiene(&["cuanto", "cuest", "vale", "valor", "costo", "incluy", "inclui", "precio", "paga", "gasto", "aparte", "adicional", "corre"]) || insiste()))
}

/// «¿De dónde es la placa?», «¿es placa P?». Recibe el texto normalizado.
fn pregunta_la_placa(t: &str) -> bool {
    static LA_MANDA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(le|te|ya|les) (mando|envio|paso|doy|comparto|hago llegar)\b.{0,40}\bplacas?\b"));
    if LA_MANDA.is_match(t) {
        return false;
    }
    t.contains("placa") || t.contains("provincia") || t.contains("de donde es la plata")
}

/// Dos preguntas seguidas atosigan («¿manual o automático?» y «¿te gustaría venir a verlo?»): queda la primera, que
/// es la que sigue en la conversación. Las otras oraciones que preguntan se quitan; lo demás queda igual.
fn una_pregunta(texto: &str) -> String {
    let mut ya = false;
    let parrafos: Vec<String> = texto
        .split("\n\n")
        .map(|p| {
            p.lines()
                .filter_map(|l| {
                    let pregunta = l.trim_end().ends_with('?');
                    let antes = ya;
                    ya |= pregunta;
                    if !(pregunta && antes) {
                        return Some(l.to_owned());
                    }
                    // «Viéndolo en persona lo conversamos. ¿Cuándo podrías venir?»: queda lo que afirma, sin su pregunta.
                    let resto = l[..l.rfind('¿').unwrap_or(0)].trim_end();
                    (!resto.is_empty()).then(|| resto.to_owned())
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .filter(|p| !p.trim().is_empty())
        .collect();
    parrafos.join("\n\n")
}

/// «Sí, tengo estos», solo a quien pregunta si hay.
fn sin_el_si(t: String, textos: &[&str]) -> String {
    if pregunta_si_hay(textos) { t } else { t.replacen("Sí, tengo estos", "De esos tengo estos", 1) }
}

/// Pregunta si hay o si sigue ahí. «¿Es de tres puertas?», «en el anuncio decía 1.500»: contestarle «sí» a eso es decir algo que no se sabe (quinta tanda del simulacro, 24-dic).
fn pregunta_si_hay(textos: &[&str]) -> bool {
    static HAY: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(tien\w*|tendra\w*|hay|habra|queda\w*|sigue\w*|disponib\w*|todavia|aun|vend\w*|en venta|esta (ahi|alli)|cuenta con)\b"));
    static OTRA_COSA: LazyLock<Regex> = LazyLock::new(|| patron(r"\btien\w* (los |las |el |la |algun\w* |mucho |buen\w* )?(papeles|matricula|aire|deuda\w*|multas?|fallas?|garantia|motor|llantas|choques?|kilometraje|km|\d+ (km|mil|puertas))\b"));
    textos.iter().any(|t| { let t = normalizar(t); HAY.is_match(&t) && !OTRA_COSA.is_match(&t) })
}

/// Nadie contesta con la ficha a secas: primero responde a lo que le preguntaron.
fn entrar_en_tema(disponible: bool, uno: bool, turno: usize) -> &'static str {
    let v = match (disponible, uno) {
        (true, true) => ["Sí, todavía lo tengo:\n", "Sí, aquí está el carrito:\n", "Sí, sigue disponible:\n"],
        (false, true) => ["Ahí van los datos:\n", "Con gusto, ahí van los datos:\n", "Te cuento:\n"],
        (true, false) => ["Sí, tengo estos:\n", "Mira, de esos tengo:\n", "Sí, estos tengo ahora:\n"],
        (false, false) => ["Mira, de esos tengo:\n", "Ahí van los que tengo:\n", "Con gusto, ahí van:\n"],
    };
    v[turno % v.len()]
}

/// Esas mismas palabras ya se le escribieron. Lo que se dice sale partido en mensajes cortos y sin punto final: se compara
/// oración por oración.
///
/// Cuenta lo de hoy: el mismo mensaje no se repite el mismo día, y otro día sí, si vuelve a venir al caso (dueño, 25-dic).
pub(crate) fn ya_escrita(texto: &str, s: &Situacion) -> bool {
    escrita(texto, s, false)
}

/// Lo mismo, contando también los otros días: para escoger primero una forma de decirlo que nunca se le haya dicho.
pub(crate) fn escrita(texto: &str, s: &Situacion, alguna_vez: bool) -> bool {
    // De usted los dos: la frase está escrita de tú y salió de usted.
    let pelada = |t: &str| normalizar(&trato::usted(t)).replace(['¿', '¡'], "").trim_matches(|c: char| !c.is_alphanumeric()).to_owned();
    let suyas: Vec<String> = natural::oraciones(texto).iter().map(|o| pelada(o)).filter(|o| !o.is_empty()).collect();
    if suyas.is_empty() {
        return false;
    }
    let sin_respuesta = s.historia.first().is_some_and(|l| l.propio);
    let dichas: Vec<String> = s
        .historia
        .iter()
        .filter(|l| l.propio && (alguna_vez || crate::horario::sigue_dicho(l, sin_respuesta, s.ahora, s.ajustes.zona)))
        .filter_map(|l| l.texto.as_deref())
        .flat_map(natural::oraciones)
        .map(|o| pelada(&o))
        .collect();
    // La misma pregunta otra vez cansa, aunque después diga otra cosa.
    let pregunta = natural::oraciones(texto).iter().filter(|o| o.ends_with('?') && o.split_whitespace().count() > 2).any(|o| dichas.contains(&pelada(o)));
    pregunta || suyas.iter().all(|o| dichas.contains(o))
}

/// La frase del negocio que acompaña a un vehículo («¿te gustaría venir a verlo?») ya se dijo en esta conversación: ella
/// misma (en cualquiera de sus versiones) o su tema, lo escribiera Órbita o una persona. Con el segundo vehículo va solo
/// su información: repetir la invitación, el viaje o la forma de pago delata a la máquina (dueño, 21-dic).
fn ya_dicha(frase: &str, s: &Situacion) -> bool {
    let sin_respuesta = s.historia.first().is_some_and(|l| l.propio);
    let mias: Vec<&str> = s.historia.iter().filter(|l| l.propio && crate::horario::sigue_dicho(l, sin_respuesta, s.ahora, s.ajustes.zona)).filter_map(|l| l.texto.as_deref()).collect();
    let versiones: Vec<&str> = frase.split("\n---").map(str::trim).filter(|x| !x.is_empty()).collect();
    if versiones.iter().any(|v| ya_escrita(v, s)) {
        return true;
    }
    let suyos: Vec<Intencion> = versiones.iter().flat_map(|v| detectar(v)).filter(|i| !i.es_social()).collect();
    if !suyos.is_empty() && mias.iter().any(|d| detectar(d).iter().any(|i| suyos.contains(i))) {
        return true;
    }
    // La invitación a venir: basta con que ya se haya invitado o coordinado la visita, con las palabras que sean.
    const VISITA: [&str; 11] = ["venir", "visita", "verlo", "verla", "que dia", "te espero", "le espero", "coordinamos", "vienes a", "viene a", "ven a"];
    let invita = |t: &str| {
        let t = normalizar(t);
        VISITA.iter().any(|v| t.contains(v))
    };
    versiones.iter().any(|v| invita(v)) && mias.iter().any(|d| invita(d))
}

/// Un mensaje puede tener varias versiones separadas por un renglón con «---». A cada cliente le toca una que no haya
/// recibido ya. `{vehiculo}` es el que miraba.
///
/// Devuelve también cuál fue, si había varias: así se aprende a cuál contestan más.
fn version(t: &str, s: &Situacion) -> (String, Option<String>) {
    let escribio: Vec<&str> = s.historia.iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).collect();
    let suyo = catalogo::el_suyo(&escribio, s.vehiculos);
    let vehiculo = suyo.as_deref().unwrap_or("un carrito");
    let mut v: Vec<&str> = t.split("\n---").map(str::trim).filter(|x| !x.is_empty()).collect();
    // «¿Le quedó alguna duda con un vehículo?» no lo dice nadie (23-dic). Si no se sabe cuál miraba, se le pregunta por lo que se le pasó,
    // o qué busca.
    if suyo.is_none() && v.iter().any(|x| x.contains("{vehiculo}")) {
        v.retain(|x| !x.contains("{vehiculo}"));
        if v.is_empty() {
            let vio = s.catalogo_dado || s.historia.iter().any(|l| l.propio && matches!(l.tipo.as_str(), "imagen" | "documento"));
            v = crate::frases::de(if vio { "vio_los_carritos" } else { "sigue_buscando" }, s.frases).split("\n---").map(str::trim).filter(|x| !x.is_empty()).collect();
        }
    }
    let dichos: Vec<String> = s.dichos.iter().map(|d| trato::usted(d)).collect();
    let nuevas: Vec<&str> = v.iter().copied().filter(|x| !dichos.iter().any(|d| d.contains(&trato::usted(&x.replace("{vehiculo}", vehiculo))))).collect();
    let de = if nuevas.is_empty() { &v[..v.len().min(1)] } else { &nuevas[..] };
    let Some(elegida) = de.get(aprender::elegir(de, s.ganchos, s.turno)) else { return Default::default() };
    (elegida.replace("{vehiculo}", vehiculo), (v.len() > 1).then(|| (*elegida).to_owned()))
}

fn de_momento(s: &Situacion, r: &Regla) -> Contestacion {
    let (texto, gancho) = version(r.texto.as_deref().unwrap_or_default(), s);
    Contestacion { gancho, ..terminar(s, r, texto, None) }
}

fn terminar(s: &Situacion, r: &Regla, texto: String, adjunto: Option<Adjunto>) -> Contestacion {
    let texto = texto.trim().to_owned();
    if texto.is_empty() && adjunto.is_none() {
        return dudar("La regla no tiene mensaje");
    }
    let suyo = trato::usted(&texto);
    if s.dichos.iter().any(|d| trato::usted(d).ends_with(&suyo)) {
        // Fuera de horario, con una vez basta. Dentro, si vuelve a preguntar es que no quedó conforme.
        let m = "Hoy ya se le dijo lo mismo";
        return if r.cuando == "tema" { dudar(m) } else { omitir(m) };
    }
    let adjunto = adjunto.or_else(|| (r.adjunto.as_deref() == Some("catalogo") && r.cuando != "tema").then_some(Adjunto::Catalogo));
    Contestacion { regla: Some(r.id), texto, adjunto, ..Default::default() }
}

/// Navidad y Año Nuevo: ese día no se le escribe a nadie por iniciativa propia.
pub(crate) fn es_fiesta(dia: i64) -> bool {
    !SIN_FIESTAS.load(std::sync::atomic::Ordering::Relaxed) && matches!(orbita_intenciones::cuando::fecha(dia), (_, 12, 25) | (_, 1, 1))
}

/// Para las pruebas, que también se corren en Navidad.
#[doc(hidden)]
pub static SIN_FIESTAS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// «En 40 minutos», «en media hora», «en 2 horas»: cuántos minutos. Recibe el texto normalizado.
fn dentro_de(t: &str) -> Option<i32> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\ben (?:unos |unas |como |mas o menos )*(media hora|(?:\d{1,3}|una|un) (?:minut\w*|min|horas?|horitas?))\b"));
    let que = R.captures(t)?.get(1)?.as_str().to_owned();
    if que == "media hora" {
        return Some(30);
    }
    let (n, unidad) = que.split_once(' ')?;
    let n = n.parse::<i32>().unwrap_or(1);
    Some(if unidad.starts_with("min") { n } else { n * 60 })
}

/// «Ya estoy afuera», «en 10 minutos llego», «ya bajo», «voy para allá»: viene ahora. Recibe el texto normalizado.
pub(crate) fn ya_viene(t: &str) -> bool {
    let t = format!(" {} ", orbita_intenciones::sin_trato(&orbita_intenciones::limpiar(t)));
    // «Mañana estoy por ahí»: viene, pero no ahora.
    if nombra_otro_dia(&t) {
        return false;
    }
    let fijo = [
        " ya estoy aqui", " ya estoy ahi", " ya estoy alla", " estoy afuera", " ya llegue", " ya bajo", " voy para alla", " voy saliendo", " saliendo para alla", " saliendo hacia alla", " saliendo al patio", " saliendo para el patio", " salgo para alla", " salimos para alla", " estoy yendo para alla", " ya vamos para alla",
        " estoy en camino", " ya salgo", " estoy llegando", " estoy por ahi", " ya mismo llego", " ya estoy por ", " estoy cerca", " ando cerca", " ando por ahi", " estamos afuera", " estamos cerca", " estamos llegando", " estamos en camino",
        " ya estamos por ", " vamos llegando", " vamos en camino", " vamos para alla",
    ];
    // «Ya mismo le caigo», «ahorita voy»: no «ahorita voy a ver las fotos».
    static AHORITA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(salgo|salimos|saliendo|arranco) (en este (mismo )?(momento|instante|rato)|ahora mismo|ahorita|enseguida|de una)\b|\b(ya mismo|ahorita( mismo)?|ahora mismo|enseguida|al toque|de una) (yo )?(le |les |te )?((caigo|llego|salgo|bajo|paso)\b|voy( (para|saliendo)\b| *$))"));
    if AHORITA.is_match(&t) {
        return true;
    }
    // «Ya estoy», «ya voy», «afuera» solos, al final del mensaje: no «ya estoy viendo cuál me gusta».
    let fin = [" ya estoy", " ya voy", " afuera", " ya llego", " llegando"];
    if fijo.iter().any(|x| t.contains(x)) || fin.iter().any(|x| t.trim_end().ends_with(x)) {
        return true;
    }
    // «En 10 minutos llego», «en 1 horita estoy por ahí», «en media hora llego».
    let p: Vec<&str> = t.split_whitespace().collect();
    p.windows(3).any(|w| {
        w[0] == "en"
            && (w[1].parse::<u32>().is_ok_and(|n| n <= 90) || matches!(w[1], "media" | "una" | "un"))
            && (w[2].starts_with("minut") || w[2].starts_with("hor") || w[2] == "ratito" || w[2] == "rato")
    }) && p.iter().any(|w| matches!(*w, "llego" | "estoy" | "voy" | "paso" | "llegamos" | "estamos"))
}

/// «El vehículo 3, 4 y 12», «el número 5 del catálogo». Recibe el texto normalizado.
fn por_numero(t: &str) -> bool {
    let p: Vec<&str> = t.split_whitespace().collect();
    p.windows(2).any(|w| matches!(w[0], "vehiculo" | "vehiculos" | "numero" | "numeros" | "nro") && w[1].trim_matches(',').parse::<u32>().is_ok_and(|n| n < 200))
}

/// En lo último que se habló quería vender el suyo o darlo en parte de pago.
pub(crate) fn habla_del_suyo(s: &Situacion) -> bool {
    // Un álbum son muchas líneas: cuentan los mensajes de estos días, no los últimos veinte.
    let lo_ultimo = s.historia.first().map_or(0, |l| l.fecha);
    let de_estos_dias = |l: &&Linea| l.fecha == 0 || lo_ultimo - l.fecha < 3 * 86_400;
    s.historia.iter().take(80).filter(de_estos_dias).filter_map(|l| Some((l.propio, l.texto.as_deref()?))).take(24).any(|(propio, t)| {
        if propio {
            let t = normalizar(t);
            // «También recibo carros o motos en parte de pago»: lo ofrecemos nosotros, él no ha dicho que tenga uno. A un «muy caro» se le contestaba «tráelo y lo vemos»
            // (tercera tanda del simulacro, 24-dic).
            let sondeo = t.contains("tambien recib") || t.contains("que no ocup");
            !sondeo && ["mandame unas fotos", "te ayudo a vender", "en parte de pago"].iter().any(|x| t.contains(x)) || crate::lo_suyo::lo_nombra(&t)
        } else {
            orbita_intenciones::tiene_uno(t) || detectar(t).iter().any(|i| matches!(i, Intencion::Vende | Intencion::Cambio))
        }
    })
}

/// Ya tiene la dirección con su mapa y pregunta «¿pero en qué parte exactamente?»: se le guía. Se le contestaba con el descuento (quinta tanda del simulacro, 24-dic).
fn donde_exactamente(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    static MAS: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(exact\w+|que (parte|sector|calle|esquina|lado)|cual (calle|esquina)|referencia\w*|cerca de que|frente a que|al frente de|mas o menos (por )?donde|no (encuentro|doy|ubico|conozco)|por donde)\b"));
    if !pide.iter().all(|i| i.es_social() || *i == Intencion::Ubicacion) || !textos.iter().any(|t| MAS.is_match(&normalizar(t))) || !frase("direccion", s, &[]).is_some_and(|d| ya_escrita(&d.0, s)) {
        return None;
    }
    let (texto, gancho) = frase("te_voy_guiando", s, &[("{trato}", crate::promesas::trato(s.historia).0)]).filter(|x| !ya_escrita(&x.0, s))?;
    Some(Contestacion { texto, gancho, etapa: Some("interesado"), ..Default::default() })
}

/// «¿El Corsa no lo tiene en rojo?»: de ese color no hay. Se le dice, y en cuáles sí. Se le contestaba «sí, tengo estos» (quinta tanda del simulacro, 24-dic).
fn en_otro_color(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Disponible, Interes, Precio, Tecnico, Tipo};
    static EN: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(?:en|de color|color|tiene\w*|hay|(?:tiene|hay|busco|quiero) un[oa]?) (roj[oa]|azul|blanc[oa]|negr[oa]|gris|plom[oa]|platead[oa]|plata|verde|amarill[oa]|dorad[oa]|beige|cafe|vino|celeste|naranja|tomate|crema)\b")
    });
    if !pide.iter().all(|i| i.es_social() || matches!(i, Disponible | Interes | Precio | Tecnico | Tipo)) {
        return None;
    }
    let t = normalizar(&textos.join(" "));
    let color = EN.captures(&t)?.get(1)?.as_str().to_owned();
    let nuevos: Vec<&str> = textos.iter().rev().copied().collect();
    let de: Vec<&Vehiculo> = catalogo::que_le_interesa(&nuevos, None, s.vehiculos).into_iter().map(|x| x.0).filter(|v| v.estado == "disponible").collect();
    if de.is_empty() || de.iter().any(|v| v.color.as_deref().is_none_or(|c| catalogo::de_color(&color, c))) {
        return None;
    }
    let mut colores: Vec<String> = de.iter().filter_map(|v| v.color.as_deref().map(str::to_lowercase)).collect();
    colores.dedup();
    let (texto, gancho) = frase("no_en_ese_color", s, &[("{trato}", crate::promesas::trato(s.historia).0), ("{color}", &color), ("{el_vehiculo}", &catalogo::conversado(de[0], &[])), ("{colores}", &colores.join(" y "))]).filter(|x| !ya_escrita(&x.0, s))?;
    let ids = de.iter().map(|v| v.id).collect();
    Some(Contestacion { texto: saludando(s, textos, &texto), gancho, adjunto: Some(Adjunto::Opciones(ids)), etapa: Some("interesado"), ..Default::default() })
}

/// «¿Ustedes podrian venir hasta aca?»: si van o no lo sabe el dueño. Se le pregunta una vez y Órbita lo recuerda.
fn lo_sabe_el_dueno(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    static VENGAN: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(ustedes|usted|me|nos|lo|la)? ?(puede|pueden|podria|podrian|puedes) (venir|traer(lo|la|me|melo|mela)|llegar) (hasta )?(aca|aqui|a mi|a donde|hasta mi|mi casa|mi ciudad|mi domicilio|a domicilio)\b|\b(van|va|vienen) (a|hasta) (domicilio|mi casa|donde (estoy|vivo))\b|\b(puede|pueden|puedes|podria|podrian) (traer|llevar)(lo|la|me|melo|mela|noslo)? (a|hasta) (la |el |los |las |mi )?\w{3,}\b"));
    // Qué pregunta, y qué se le avisa al dueño si no lo ha contestado nunca. Cuánto cuesta el envío es otra pregunta que si lo hacen.
    type Pregunta = (fn(&str) -> bool, &'static str);
    // «¿Con tarjeta de crédito?»: si ya dijo cómo se difiere, eso; si no, basta con cómo se paga.
    if textos.iter().any(|t| orbita_intenciones::vendedor::difiere(t))
        && let Some(r) = s.saberes.iter().find(|x| x.vehiculo.is_none() && orbita_intenciones::vendedor::difiere(&x.pregunta))
    {
        return Some(Contestacion { texto: r.respuesta.clone(), etapa: Some("interesado"), ..Default::default() });
    }
    let casos: [Pregunta; 6] = [
        (|t| normalizar(t).contains("diferi"), "Pregunta si con la tarjeta puede diferir"),
        (|t| orbita_intenciones::vendedor::pide_requisitos(t) && !detectar(t).contains(&Intencion::Credito), "Pregunta qué documentos necesita para comprar"),
        // Llevarlo a que lo vea su mecánico es otra cosa.
        (|t| VENGAN.is_match(&normalizar(t)) && !["mecanico", "ver ", "verlo", "verla", "probar", "revisar"].iter().any(|x| normalizar(t).contains(x)), "Pregunta si pueden ir hasta donde está"),
        (orbita_intenciones::vendedor::cuanto_envio, "Pregunta cuánto cuesta la entrega en otra ciudad"),
        (|t| orbita_intenciones::vendedor::pide_envio(t) && !orbita_intenciones::vendedor::cuanto_envio(t), "Pregunta si hacen entregas en otra ciudad"),
        (orbita_intenciones::vendedor::otra_forma_de_pago, "Pregunta si puede pagar de otra forma"),
    ];
    // «Soy de Loja» … «¿me lo puede enviar?»: de dónde es lo dijo antes. «Me lo manda por favor», cuando se le ofreció un video, es el video.
    let ofrecimos_otra_cosa = || {
        let mios: String = s.historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).map(|t| format!(" {} ", normalizar(t))).collect();
        ["video", "foto", "catalogo", "ubicacion", "audio"].iter().any(|x| mios.contains(x)) && !["entrega", "llevamos"].iter().any(|x| mios.contains(x))
    };
    let del_carro = |t: &str| { let t = format!(" {} ", limpiar(t)); ["llev", "traig", "traer", "traen", "entreg", "viaj", " aca ", " hasta ", " grua"].iter().any(|x| t.contains(x)) };
    let de_lejos = (viaje::vive_lejos(s) || s.historia.iter().filter(|l| !l.propio).take(12).filter_map(|l| l.texto.as_deref()).any(|t| detectar(t).contains(&Intencion::Viaje)))
        && (textos.iter().any(|t| del_carro(t)) || !ofrecimos_otra_cosa());
    let (que, aviso, t) = casos
        .iter()
        .find_map(|(que, aviso)| Some((que, *aviso, textos.iter().find(|t| que(t))?)))
        .or_else(|| Some((&casos[4].0, casos[4].1, textos.iter().find(|t| de_lejos && orbita_intenciones::vendedor::que_se_lo_lleven(t))?)))?;
    if let Some(r) = s.saberes.iter().find(|x| que(&x.pregunta)) {
        let c = Contestacion { texto: r.respuesta.clone(), etapa: Some("interesado"), ..Default::default() };
        // El que no está operativo va en grúa, y lo que cuesta se dice antes de que se ilusione (guía del live, 24-dic).
        return Some(if aviso.contains("entregas") || aviso.contains("hasta donde está") || aviso.contains("entrega en otra") { viaje::con_grua(c, s, textos) } else { c });
    }
    // Que sí se lo llevan ya se sabe; falta cuánto. Las dos cosas, en ese orden.
    let si_llevan = aviso.contains("cuánto cuesta la entrega") && s.saberes.iter().any(|x| orbita_intenciones::vendedor::pide_envio(&x.pregunta));
    let cuanto_sale = si_llevan.then(|| frase("entrega_cuanto", s, &[("{trato}", crate::promesas::trato(s.historia).0)])).flatten();
    let (texto, gancho) = cuanto_sale.into_iter().chain(frase("dato_confirmo", s, &[])).find(|x| !ya_escrita(&x.0, s))?;
    Some(Contestacion { texto, gancho, pregunta: Some((None, (*t).to_owned())), aviso: Some(aviso.into()), etapa: Some("interesado"), ..Default::default() })
}

/// «El que quieras», «cualquiera», «de los que tengas». Recibe el texto normalizado.
fn el_que_quieras(t: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b((el|la|los|las) que (quieras?|quiera|gustes?|guste|sea|sean|tengas?|tenga|tengan|haya)|cualquiera|cualquier (carr\w*|auto|modelo))\b"));
    R.is_match(t)
}

/// Vive lejos, o ya dijo que por ahora no puede: «ven mañana» sería no haberlo leído (un cliente real, 23-dic).
fn no_viene_pronto(s: &Situacion) -> bool {
    static AHORA_NO: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(lejos|imposible|(en|para|hasta|por) (enero|febrero|marzo|abril|mayo|junio|julio|agosto|septiembre|octubre|noviembre|diciembre)|(el )?(proximo|otro) mes|(a )?fin(es)? de mes|no (puedo|podria|voy a poder|alcanzo a) (ir|venir|viajar|acercarme)|estoy de viaje|fuera de la ciudad)\b")
    });
    let lo_ultimo = s.historia.first().map_or(0, |l| l.fecha);
    let hace_poco = |l: &&Linea| !l.propio && (l.fecha == 0 || lo_ultimo - l.fecha < 7 * 86_400);
    s.historia.iter().filter(hace_poco).take(20).filter_map(|l| l.texto.as_deref()).any(|t| AHORA_NO.is_match(&normalizar(t)) || detectar(t).contains(&Intencion::Viaje))
}

/// «La mía», «mi moto», «mi carro»: habla de lo suyo, no del catálogo. Recibe el texto normalizado.
pub(crate) fn es_suyo(t: &str) -> bool {
    let t = format!(" {t} ");
    [" la mia ", " el mio ", " mi moto", " mi carr", " mi auto", " mi camioneta", " mi vehiculo", " mi motito", " mis motos"].iter().any(|x| t.contains(x))
}

/// «El primero», «el segundo», «el 2»: cuál de los que se le acaban de nombrar. Recibe el texto normalizado.
fn cual_de_ellos(t: &str) -> Option<usize> {
    let t = format!(" {t} ");
    // «Lo último» es «el precio más bajo» (chats reales): no sirve para elegir.
    [("primer", 0), ("segund", 1), ("tercer", 2)].iter().find_map(|(p, n)| {
        t.split_whitespace().any(|w| w.starts_with(p)).then_some(*n)
    })
    .or_else(|| ["el 1 ", "el 2 ", "el 3 "].iter().position(|x| t.contains(x)))
}

/// «De todos», «de los dos», «de ambos»: habla de los que se le acaban de mostrar. Recibe el texto normalizado.
pub(crate) fn de_todos(t: &str) -> bool {
    let t = format!(" {t} ");
    // `normalizar` deja los números en cifras: «los dos» llega como «los 2».
    ["todos", "todas", "ambos", "ambas", "los 2", "las 2", "los 3", "las 3", "los dos", "las dos", "cada uno", "de esos", "de esas"]
        .iter()
        .any(|x| t.contains(&format!(" {x} ")))
}

/// Lo que dice el catálogo de lo que pregunta: el texto, qué lo acompaña y de cuántos vehículos se sabe que habla.
fn del_catalogo(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<(String, Option<Adjunto>, usize)> {
    let hay = s.vehiculos.iter().any(|v| v.estado == "disponible");
    // Primero lo que nombra ahora; si no nombra ninguno, el que se sabe sin duda que miraba (hilo.rs).
    // `textos` va del más viejo al más nuevo; aquí manda lo más nuevo.
    let nuevos: Vec<&str> = textos.iter().rev().copied().collect();
    let dinero = nuevos.iter().find_map(|t| presupuesto(&normalizar(t)));
    let mut v = catalogo::que_le_interesa(&nuevos, dinero, s.vehiculos);
    // «De los dos» manda sobre cualquier parecido suelto de una palabra con un nombre.
    if pide.contains(&Intencion::Fotos) && nuevos.iter().any(|t| de_todos(&normalizar(t))) {
        let m: Vec<_> = hilo::mostrados(s.historia, s.vehiculos).into_iter().map(|x| (x, "nombrado")).collect();
        if !m.is_empty() {
            v = m;
        }
    }
    // Se le preguntó «¿te refieres al A o al B?» y contesta «el primero», «el segundo»…
    if v.is_empty()
        && let Some(n) = nuevos.iter().find_map(|t| cual_de_ellos(&normalizar(t)))
        && let Some(x) = hilo::mostrados(s.historia, s.vehiculos).get(n)
    {
        v = vec![(*x, "nombrado")];
    }
    // Quien busca otra cosa («y una moto económica») no sigue hablando del de antes.
    let busca_otro = pide.iter().any(|i| matches!(i, Intencion::Tipo | Intencion::Presupuesto | Intencion::Catalogo));
    if v.is_empty() && !busca_otro {
        v = match por_senas(s, &nuevos).or_else(|| hilo::el_de_ahora(s.historia, s.vehiculos)) {
            Some(x) => vec![(x, "nombrado")],
            None => hilo::dudosos(s.historia, s.vehiculos).into_iter().map(|x| (x, "dudoso")).collect(),
        };
    }
    if v.is_empty() {
        // Pide fotos o datos de «ese» sin que se sepa cuál: se pregunta, no se adivina.
        // «Fotos de todos», «fotos de los carros que tiene»: de cada uno, la suya con precio.
        let varios = |t: &str| de_todos(t) || [" los carr", " los aut", " los vehic", " sus carr", " que tiene"].iter().any(|x| format!(" {t}").contains(x));
        if pide.contains(&Intencion::Fotos) && todas(s.vehiculos).len() >= POCAS && !s.dichos.iter().any(|d| d == TODAS) && nuevos.iter().any(|t| varios(&normalizar(t))) {
            return Some((frase("todas_las_fotos", s, &[])?.0, Some(Adjunto::Todas), 0));
        }
        // «Envíame la foto, el que quieras»: que se le muestre algo que le sirva, no que vuelva a decir cuál (un cliente real, 23-dic).
        if pide.contains(&Intencion::Fotos) && nuevos.iter().any(|t| el_que_quieras(&normalizar(t))) {
            if let Some(o) = recomendar::ofrecer(&recomendar::gusto(s.historia), s.vehiculos, s.historia).filter(|o| !o.opciones.is_empty()) {
                return Some((o.texto, Some(Adjunto::Opciones(o.opciones)), 0));
            }
            if todas(s.vehiculos).len() >= POCAS && !s.dichos.iter().any(|d| d == TODAS) {
                return Some((frase("todas_las_fotos", s, &[])?.0, Some(Adjunto::Todas), 0));
            }
        }
        // «Precio», y nada más, sin haber visto ninguno: todos, con su precio. Preguntarle de cuál lo deja callado (medido).
        if pide.contains(&Intencion::Precio) && !pide.contains(&Intencion::Fotos) && s.visto.is_none() && !s.catalogo_dado && !s.dichos.iter().any(|d| d == TODAS) && todas(s.vehiculos).len() >= POCAS && !s.historia.iter().any(|l| l.propio && l.tipo == "imagen") {
            return frase("todas_las_fotos", s, &[]).map(|x| (x.0, Some(Adjunto::Todas), 0));
        }
        if hay && pide.iter().any(|i| matches!(i, Intencion::Fotos | Intencion::Precio | Intencion::Tecnico | Intencion::Deuda)) {
            let que = if pide.contains(&Intencion::Fotos) { "fotos" } else { "los datos" };
            return Some((format!("¿De cuál te paso {que}? Dime el modelo del carrito y te lo mando."), None, 0));
        }
        if s.dichos.iter().any(|d| d == TODAS) {
            return frase("ya_vio_todo", s, &[]).map(|x| (x.0, None, 0));
        }
        if toca_fotos(s) {
            return frase("todas_las_fotos", s, &[]).map(|x| (x.0, Some(Adjunto::Todas), 0));
        }
        return hay.then(|| (s.ajustes.disponibles.clone(), Some(Adjunto::Catalogo), 0));
    }
    let libres: Vec<&Vehiculo> = v.iter().map(|x| x.0).filter(|v| v.estado == "disponible").collect();
    // Casi seguro no es seguro: con un nombre que encaja en dos o tres, se confirma cuál antes de mandar nada.
    // «¿Tienen kia?» pregunta por la marca y se le dicen los que hay; «el kia», «precio del kia» habla de uno solo.
    let de_uno = pide.iter().any(|i| matches!(i, Intencion::Precio | Intencion::Fotos | Intencion::Tecnico | Intencion::Deuda | Intencion::Papeles))
        || nuevos.iter().any(|t| {
            let t = format!(" {} ", normalizar(t));
            [" el ", " la ", " ese ", " esa ", " del ", " al "].iter().any(|x| t.contains(x))
        });
    // «El corsa plomo»: el color dice cuál, si solo uno de ellos es de ese color.
    let libres = if libres.len() > 1 { catalogo::por_senas(&nuevos, libres) } else { libres };
    let v: Vec<(&Vehiculo, &str)> = if libres.len() == 1 && v.len() > 1 { vec![(libres[0], "nombrado")] } else { v };
    // «Fotos de esos corsa»: de todos los que se llaman así, uno tras otro.
    let plural = nuevos.iter().any(|t| {
        let t = format!(" {} ", normalizar(t));
        [" los ", " las ", " ambos ", " todos "].iter().any(|x| t.contains(x))
    });
    if libres.len() > 1 && pide.contains(&Intencion::Fotos) && plural && v.iter().all(|x| x.1 == "dudoso") {
        return Some(("Ahí van las fotos de cada uno:".into(), Some(Adjunto::Fotos(libres.iter().map(|v| v.id).collect())), 0));
    }
    // Preguntar «¿te refieres a…?» vale con dos o tres; con más, es mejor mostrarlos y que elija.
    if libres.len() > 1 && libres.len() <= 3 && de_uno && v.iter().all(|x| x.1 == "dudoso") {
        // Con sus fotos con precio escoge solo; preguntarle por nombres casi iguales confunde.
        if libres.iter().all(|v| v.tarjeta.is_some() || !v.fotos.is_empty())
            && let Some((t, _)) = frase("tengo_estos", s, &[])
        {
            return Some((sin_el_si(t, &nuevos), Some(Adjunto::Opciones(libres.iter().map(|v| v.id).collect())), 0));
        }
        let nombres: Vec<String> = libres.iter().map(|v| format!("al {}", catalogo::distinto(v, &libres))).collect();
        let (ultimo, antes) = nombres.split_last().expect("hay más de uno");
        return Some((format!("¿Te refieres {} o {ultimo}? Dime cuál y te paso los datos.", antes.join(", ")), None, 0));
    }
    match libres[..] {
        // Al cliente nunca se le dice que se vendió.
        [] => {
            let otros: Vec<i64> = catalogo::similares(v[0].0, s.vehiculos).iter().map(|x| x.id).collect();
            // El catálogo en PDF es solo de carros: a quien quería una moto no le sirve.
            let a = if otros.is_empty() { (hay && !v[0].0.moto).then_some(Adjunto::Catalogo) } else { Some(Adjunto::Opciones(otros)) };
            Some((catalogo::reservado(v[0].0, s.vehiculos, &s.ajustes.reservado), a, 0))
        }
        [uno] => Some((catalogo::ficha(uno), Some(Adjunto::Vehiculo(uno.id)), 1)),
        // Fotos de varios: cada uno con su ficha y sus fotos, uno detrás de otro.
        _ if pide.contains(&Intencion::Fotos) => {
            Some(("Ahí van las fotos de cada uno:".into(), Some(Adjunto::Fotos(libres.iter().map(|v| v.id).collect())), 0))
        }
        // Con foto se escoge mejor que leyendo una lista.
        _ if libres.len() <= 6 && libres.iter().all(|v| v.tarjeta.is_some()) => frase("tengo_estos", s, &[]).map(|(t, _)| (sin_el_si(t, &nuevos), Some(Adjunto::Opciones(libres.iter().map(|v| v.id).collect())), 0)),
        _ => Some((libres.iter().map(|v| catalogo::linea(v)).collect::<Vec<_>>().join("\n"), None, libres.len())),
    }
}

/// Las de fábrica. Se crean cuando la persona lo pide y las puede cambiar o quitar.
fn recomendadas() -> Vec<Regla> {
    let tema = |nombre: &str, temas: &[&str], texto: Option<&str>, adjunto: Option<&str>| Regla {
        id: 0,
        nombre: nombre.into(),
        cuando: "tema".into(),
        temas: temas.iter().map(|t| (*t).to_owned()).collect(),
        texto: texto.map(Into::into),
        adjunto: adjunto.map(Into::into),
        horas: None,
        avisa: false,
        activa: true,
    };
    let momento = |nombre: &str, cuando: &str, texto: &str, horas: Option<i32>, activa: bool| Regla {
        nombre: nombre.into(),
        cuando: cuando.into(),
        texto: Some(texto.into()),
        horas,
        activa,
        ..Default::default()
    };
    vec![
        tema("Avisa después", &["despues"], Some("Ya, aquí estoy. Cualquier duda me escribes.\n---\nListo, quedo pendiente. Cualquier duda me escribes."), None),
        tema("Pide el catálogo", &["catalogo", "tipo"], Some("Te paso los carritos que tengo disponibles. Dime cuál te interesa y te cuento."), Some("catalogo")),
        tema("Pregunta por un vehículo", &["disponible", "precio", "fotos", "tecnico", "interes", "presupuesto", "deuda"], Some("¿Lo vienes a ver o te cuento más?"), Some("ficha")),
        Regla {
            avisa: true,
            ..tema("Quiere venir", &["visita", "prueba", "dia"], Some("Perfecto. ¿Qué día te queda bien para verlo?\n---\nCon gusto. Dime qué día vienes y te espero."), None)
        },
        tema("Cómo está mecánicamente", &["estado"], Some("Ven a revisarlo con calma, lo probamos y trae a tu mecánico, sin compromiso. ¿Qué día te queda bien?"), None),
        Regla {
            avisa: true,
            ..tema("Ofrece algo en parte de pago", &["cambio"], Some("Sí te lo recibo en parte de pago, o te ayudo a venderlo si prefieres.\n\nMándame fotos, el año, el kilometraje y si está al día."), None)
        },
        Regla {
            avisa: true,
            ..tema("Quiere rebaja", &["negociable", "oferta"], Some("El precio lo conversamos viéndolo. ¿Cuándo vienes?"), None)
        },
        Regla {
            avisa: true,
            ..tema("Molesto o con un reclamo", &["queja"], Some("Lamento mucho la molestia. Ya le pasé tu mensaje a quien lleva tu caso y te escribe enseguida."), None)
        },
        tema("Dónde, horario y trámites", &["ubicacion", "horario", "credito", "contado", "papeles", "garantia", "viaje"], None, None),
        momento("Primer contacto", "primero", "{saludo}{presentacion}. ¿Qué carrito buscas? Dime la marca o hasta cuánto quieres invertir y te paso opciones.", None, true),
        momento("Fuera de horario", "fuera", "Ya recibí tu mensaje. Estoy fuera de horario, te escribo apenas abramos. Si me cuentas qué carrito buscas, te tengo opciones listas.", None, true),
        momento("Primer seguimiento", "silencio", "¿Cómo estás? ¿Te sigue interesando {vehiculo}?\n---\n¿Te quedó alguna duda con {vehiculo}? Cuéntame y te ayudo.", Some(24), true),
        momento("Segundo seguimiento", "silencio", "¿Sigues buscando un carrito? Dime qué buscas y te ayudo a encontrarlo.\n---\n¿Todavía buscas un carrito? Dime la marca o hasta cuánto tienes pensado y te paso lo que mejor te quede.", Some(48), true),
        momento("Retomar con calma", "retomar", "¿Cómo has estado? ¿Alguna novedad? Cuéntame qué día puedes venir.\n---\n¿Cómo has estado? Me acordé de ti por {vehiculo}. ¿Te sigue interesando?", Some(48), true),
        momento("Retomar a la semana", "retomar", "Tengo más carritos. ¿Sigues buscando? Dime cuál tienes en mente y te cuento qué tengo.\n---\n¿Pudiste resolver lo del carrito o seguimos buscando? Aquí ando para ayudarte.", Some(144), true),
        momento("Último seguimiento", "silencio", "No quiero ser insistente. Si más adelante te animas, escríbeme por aquí y te ayudo. Que tengas buen día.", Some(72), true),
    ]
}

// ───────────── Mientras Órbita está encendida ─────────────

pub fn ahora() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

pub async fn mantener(base: PgPool, c: Carpetas) {
    let mut vuelta = 0u32;
    loop {
        // Contestar va primero. Lo que sale por iniciativa propia tiene su módulo y su turno: una persona por vez.
        let r = async {
            ronda(&base, &c).await?;
            crate::promesas::escuchar(&base).await?;
            crate::promesas::ronda(&base, &c).await?;
            if vuelta.is_multiple_of(5) {
                retomar(&base, &c).await?;
                crate::pendientes::ronda(&base).await?;
            }
            if vuelta.is_multiple_of(10) {
                seguimiento::ronda(&base, &c).await?;
            }
            Ok::<(), sqlx::Error>(())
        };
        if let Err(e) = r.await {
            eprintln!("respuestas automáticas: {e}");
            tokio::time::sleep(RONDA * 5).await;
        }
        vuelta = vuelta.wrapping_add(1);
        tokio::time::sleep(RONDA).await;
    }
}

/// Con qué contesta una empresa.
pub(crate) struct Negocio {
    pub ajustes: Ajustes,
    pub reglas: Vec<Regla>,
    pub respuestas: Vec<Respuesta>,
    pub vehiculos: Vec<Vehiculo>,
    pub casos: Vec<orbita_datos::casos::Caso>,
    pub frases: Vec<(String, String)>,
    pub ganchos: Ganchos,
    pub pesos: interes::Rasgos,
    pub saberes: Vec<Saber>,
    /// Cómo escriben sus clientes: (lo que se lee, lo que quiere decir).
    pub palabras: Vec<(String, String)>,
}

pub(crate) async fn negocio(base: &PgPool, empresa: i64) -> sqlx::Result<Negocio> {
    Ok(Negocio {
        ajustes: flujos::ajustes(base, empresa).await?,
        reglas: flujos::reglas(base, empresa).await?,
        respuestas: respuestas::listar(base, empresa).await?,
        vehiculos: vehiculos::listar(base, empresa).await?,
        casos: orbita_datos::casos::listar(base, empresa).await?,
        frases: orbita_datos::frases::listar(base, empresa).await?,
        ganchos: {
            let mut g = aprender::ganchos(base, empresa).await?;
            g.extend(crate::jugadas::sabidas(base, empresa).await?);
            g
        },
        pesos: aprender::pesos(base, empresa).await?,
        saberes: orbita_datos::cerebro::saberes(base, empresa).await?,
        palabras: orbita_datos::cerebro::palabras(base, empresa).await?,
    })
}

/// Decide con los que esperan. Es pública para poder probarla sin reloj.
pub async fn ronda(base: &PgPool, c: &Carpetas) -> sqlx::Result<()> {
    decidir_todos(base, c, flujos::pendientes(base).await?).await
}

/// Clientes que esperan a una persona que no aparece: contesta lo que sabe o sostiene la conversación.
pub async fn retomar(base: &PgPool, c: &Carpetas) -> sqlx::Result<()> {
    decidir_todos(base, c, flujos::pausas_vencidas(base).await?).await?;
    decidir_todos(base, c, flujos::olvidados(base).await?).await
}

async fn decidir_todos(base: &PgPool, c: &Carpetas, casos: Vec<Caso>) -> sqlx::Result<()> {
    let mut negocios: HashMap<i64, Negocio> = HashMap::new();
    for caso in casos {
        if let std::collections::hash_map::Entry::Vacant(v) = negocios.entry(caso.empresa_id) {
            v.insert(negocio(base, caso.empresa_id).await?);
        }
        uno(base, c, &caso, &negocios[&caso.empresa_id]).await?;
    }
    Ok(())
}

/// Cuánto se espera por si sigue escribiendo. A una pregunta clara se le contesta pronto, que es cuando más responden; después
/// de un «hola» casi siempre viene otra línea.
fn paciencia(historia: &[Linea], espera: i32) -> i64 {
    // «Ya voy a»: dejó la frase a medias y falta el resto.
    if hilo::de_ahora(historia).first().is_some_and(|l| l.tipo == "texto" && l.texto.as_deref().is_some_and(hilo::queda_colgando)) {
        return i64::from(espera.max(10) * 2);
    }
    let textos: Vec<&str> = hilo::de_ahora(historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    let claro = detectar_juntos(&textos).iter().any(|i| !i.es_social());
    i64::from(if claro { (espera / 2).max(5) } else { espera })
}

/// Lo que se sabe de una conversación al momento de decidir qué decirle.
pub(crate) struct Escena {
    pub historia: Vec<Linea>,
    pub dichos: Vec<String>,
    pub ahora: i64,
    pub interes: i32,
    pub cita: Option<(i64, bool)>,
    pub catalogo_dado: bool,
    /// Lo que llegó después de que lo vio todo.
    pub visto: Option<Vec<i64>>,
    /// Lo que se puso al día («mañana» dicho ayer es «hoy»), como quedó y como lo escribieron: para citarlo hace falta el original.
    pub al_dia: Vec<(String, String)>,
    pub tratos: Vec<Trato>,
    pub imagenes: Vec<Imagen>,
    /// El catálogo visto por quien tiene un trato: el suyo está apartado para los demás, no para él.
    pub vehiculos: Option<Vec<Vehiculo>>,
}

pub(crate) async fn escena(base: &PgPool, n: &Negocio, conversacion: i64, responde: bool) -> sqlx::Result<Escena> {
    let mut historia = flujos::historia(base, conversacion).await?;
    let mut imagenes = tratos::imagenes(base, conversacion).await?;
    crate::fichas_vistas::nombrar(&mut historia, &mut imagenes, &n.vehiculos);
    let juntas = hilo::de_corrido(&mut historia);
    hilo::sin_lo_reenviado(&mut historia);
    hilo::con_palabras(&mut historia, &n.palabras);
    hilo::con_presupuesto(&mut historia);
    let mut juntas = juntas;
    let suyos = hilo::sin_el_suyo(&mut historia).into_iter().map(|(como, era)| { let era = juntas.iter().find(|j| j.0 == era).map_or(era, |j| j.1.clone()); (como, era) }).collect::<Vec<_>>();
    juntas.extend(suyos);
    let elegidos = hilo::con_el_elegido(&mut historia, &n.vehiculos).into_iter().map(|(como, era)| { let era = juntas.iter().find(|j| j.0 == era).map_or(era, |j| j.1.clone()); (como, era) }).collect::<Vec<_>>();
    juntas.extend(elegidos);
    let ahora = ahora();
    let mut al_dia = hilo::al_dia(&mut historia, &n.ajustes, ahora);
    // De una frase que llegó en dos mensajes se cita el último.
    for x in &mut al_dia {
        if let Some((_, b)) = juntas.iter().find(|j| j.0 == x.1) {
            x.1.clone_from(b);
        }
    }
    al_dia.extend(juntas);
    let tratos = tratos::de_conversacion(base, conversacion).await?;
    let suyo = |v: &Vehiculo| tratos.iter().any(|t| t.vehiculo == Some(v.id));
    // Lo que ya se le rebajó, aunque haya pasado tanto que no salga en la conversación.
    negociar::guardar_lo_dejado(base, conversacion, &historia, &n.vehiculos).await?;
    let dejados = flujos::rebajas(base, conversacion).await?;
    let con_lo_dejado = |v: Vehiculo| {
        let d = dejados.iter().find(|d| d.0 == v.id);
        Vehiculo { dejado: d.map(|d| d.1), dejado_por_persona: d.is_some_and(|d| d.2), ..v }
    };
    let vehiculos = (!tratos.is_empty() || !dejados.is_empty()).then(|| n.vehiculos.iter().cloned().map(con_lo_dejado).map(|v| if suyo(&v) { Vehiculo { estado: "disponible".into(), salio_en: None, ..v } } else { v }).collect());
    Ok(Escena {
        imagenes,
        tratos,
        vehiculos,
        al_dia,
        interes: interes::medir(&historia, &n.vehiculos, ahora, &n.pesos).puntos,
        dichos: flujos::dichos(base, conversacion, responde).await?,
        cita: orbita_datos::citas::vigente(base, conversacion).await?.map(|z| (z.para, z.estado == "confirmada")),
        catalogo_dado: flujos::catalogo_dado(base, conversacion).await?,
        visto: flujos::visto_todo(base, conversacion).await?,
        historia,
        ahora,
    })
}

impl Negocio {
    /// `turno` reparte entre varias formas de decir lo mismo.
    pub(crate) fn situacion<'a>(&'a self, e: &'a Escena, primero: bool, turno: usize) -> Situacion<'a> {
        Situacion {
            historia: &e.historia,
            primero,
            abierto: self.ajustes.fuera_horario || self.ajustes.en_citas(e.ahora),
            ajustes: &self.ajustes,
            reglas: &self.reglas,
            respuestas: &self.respuestas,
            vehiculos: e.vehiculos.as_deref().unwrap_or(&self.vehiculos),
            dichos: &e.dichos,
            turno,
            casos: &self.casos,
            citas: self.ajustes.en_citas(e.ahora),
            solo_informa: !self.ajustes.en_citas(e.ahora),
            ahora: e.ahora,
            frases: &self.frases,
            ganchos: &self.ganchos,
            interes: e.interes,
            cita: e.cita,
            catalogo_dado: e.catalogo_dado,
            visto: e.visto.as_deref(),
            saberes: &self.saberes,
            leido: None,
            tratos: &e.tratos,
            imagenes: &e.imagenes,
        }
    }
}

/// Qué tan pronto conviene que Órbita ayude en un chat que una persona atendía y dejó.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Relevo {
    /// No puede esperar: ya viene, o pregunta por algo nuevo que Órbita sabe seguro. Tres minutos.
    Pronto,
    /// Sigue con lo mismo, contesta a lo que se le preguntó, pone un día o vuelve a saludar. Lo que diga el ajuste.
    Normal,
    /// Es de quien lo atendía (rebaja, su carro, una foto, algo que no se entiende). El triple, y solo se sostiene la charla.
    Delicado,
    /// No espera nada, o está molesto: Órbita no se mete.
    Nunca,
}

fn que_relevo(s: &Situacion, textos: &[&str]) -> Relevo {
    use Intencion::{Cambio, Catalogo, Contado, Cortesia, Credito, Descarte, Despues, Deuda, Dia, Disponible, Estado, Fotos, Garantia, Horario, Interes, Papeles, Precio, Presupuesto, Prueba, Queja, Saludo, Tecnico, Tipo, Ubicacion, Viaje, Visita};
    if textos.iter().any(|t| ya_viene(&normalizar(t))) {
        return Relevo::Pronto;
    }
    let (mut pide, _) = entender(s, textos);
    if pide.is_empty() {
        pide.extend(lectura::intencion(textos));
    }
    let tiene = |v: &[Intencion]| pide.iter().any(|i| v.contains(i));
    if tiene(&[Queja, Descarte, Despues]) {
        return Relevo::Nunca;
    }
    if pide.is_empty() {
        return Relevo::Delicado;
    }
    if pide.iter().all(|i| i.es_social()) {
        // «Gracias», «ok»: no espera nada. «Hola» otra vez, o un «?», sí.
        return if tiene(&[Cortesia]) || !tiene(&[Saludo]) { Relevo::Nunca } else { Relevo::Normal };
    }
    let de_datos = |i: &Intencion| matches!(i, Catalogo | Contado | Credito | Deuda | Disponible | Estado | Fotos | Garantia | Horario | Interes | Papeles | Precio | Presupuesto | Tecnico | Tipo | Ubicacion | Viaje);
    let de_fecha = |i: &Intencion| matches!(i, Dia | Prueba | Visita);
    if tiene(&[Cambio]) || !pide.iter().all(|i| i.es_social() || de_datos(i) || de_fecha(i)) {
        return Relevo::Delicado;
    }
    if pide.iter().any(de_fecha) {
        return Relevo::Normal;
    }
    let ahora = hilo::de_ahora(s.historia).len();
    let antes: Vec<i64> =
        s.historia[ahora..].iter().filter_map(|l| l.texto.as_deref()).flat_map(|t| catalogo::que_le_interesa(&[t], None, s.vehiculos)).map(|x| x.0.id).collect();
    let otro = catalogo::que_le_interesa(textos, None, s.vehiculos).iter().any(|x| !antes.contains(&x.0.id));
    if otro || tiene(&[Catalogo, Tipo, Presupuesto, Ubicacion, Horario]) { Relevo::Pronto } else { Relevo::Normal }
}

/// Una persona lo atendía y lo dejó. Según lo que pida el cliente, Órbita ayuda pronto, espera a que esa persona vuelva o solo
/// mantiene la charla. `None`: todavía no, o no le toca. La tabla completa está en `docs/VISION.md`.
fn relevo(s: &Situacion, edad: i64, espera: i64) -> Option<Contestacion> {
    // «Entré al chat a propósito sin contestar, y se demoró»: con un pedido claro no se espera un minuto (dueño, 24-dic).
    const PRONTO: i64 = 25;
    let textos: Vec<&str> = hilo::de_ahora(s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    let clase = que_relevo(s, &textos);
    let delicado = |d: &Contestacion| d.omitida.is_some() || (d.ayuda.is_some() && d.cita.is_none() && clase != Relevo::Pronto);
    match clase {
        Relevo::Nunca => None,
        Relevo::Pronto | Relevo::Normal => {
            let d = contestar(s);
            if delicado(&d) {
                // Parecía un dato y resultó de la persona.
                return (edad >= 3 * espera && d.ayuda.is_some()).then(|| sostener(s, d)).filter(|d| d.omitida.is_none());
            }
            (edad >= if clase == Relevo::Pronto { PRONTO.min(espera) } else { espera }).then_some(d)
        }
        Relevo::Delicado => {
            if edad < 3 * espera {
                return None;
            }
            let d = contestar(s);
            Some(if d.ayuda.is_some() { sostener(s, Contestacion { omitida: d.omitida.clone().or(d.ayuda.clone()), ..d }) } else { d }).filter(|d| d.omitida.is_none())
        }
    }
}

/// Lo aparta para siempre y deja escrito por qué.
async fn ignorar(base: &PgPool, caso: &Caso, n: &Negocio, e: &Escena, motivo: &str, dicho: &str) -> sqlx::Result<()> {
    let d = Contestacion { etapa: Some("descartado"), ..omitir(dicho) };
    let (decision, _) = redactar(base, caso.empresa_id, caso.conversacion_id, n, e, d, vec![]).await?;
    flujos::decidir(base, caso, &decision, &[], &[]).await?;
    orbita_datos::fichas::ignorar_solo(base, caso.empresa_id, caso.conversacion_id, motivo).await.map(|_| ())
}

async fn uno(base: &PgPool, c: &Carpetas, caso: &Caso, n: &Negocio) -> sqlx::Result<()> {
    let a = &n.ajustes;
    // Una foto puede ser un comprobante: antes de decidir se lee. Si todavía se está bajando, se espera un poco.
    if crate::tratos::mirar(base, c, caso.conversacion_id).await? && caso.edad < 90 {
        return Ok(());
    }
    let e = escena(base, n, caso.conversacion_id, caso.responde).await?;
    if !caso.rescate && caso.edad < paciencia(&e.historia, a.espera) {
        return Ok(());
    }
    let s = n.situacion(&e, caso.primero, caso.mensaje_id.unsigned_abs() as usize);
    // En su propio chat el dueño también le habla a Órbita: «hoy no se atiende», o la respuesta a algo que ella le preguntó. No es un cliente.
    if caso.de_prueba && {
        let (hoy, _) = a.local(e.ahora);
        let dice: Vec<&str> = hilo::de_ahora(s.historia).iter().filter_map(|l| l.texto.as_deref()).collect();
        caso.contesta_pregunta || dice.iter().any(|t| crate::dueno::es_para_orbita(t, hoy, s.vehiculos)) || crate::tratos::es_para_orbita(base, caso.empresa_id, &dice, &n.vehiculos).await?
    } {
        let (d, _) = redactar(base, caso.empresa_id, caso.conversacion_id, n, &e, omitir("Se lo dice a Órbita"), vec![]).await?;
        return flujos::decidir(base, caso, &d, &[], &[]).await.map(|_| ());
    }
    // «No me escriban más»: nunca más se le molesta. Va antes que «ya compré»: si dice las dos cosas, manda esta.
    if caso.responde && orbita_intenciones::no_quiere_mas(&hilo::de_ahora(s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect::<Vec<_>>()) {
        return ignorar(base, caso, n, &e, "no_responder", "Pidió que no le escriban más: no se le vuelve a molestar").await;
    }
    // «Ya compré, gracias»: se aparta enseguida, lo atienda quien lo atienda. Compró en otro lado, así que no se le molesta más; a quien nos
    // compró a nosotros sí se le puede ofrecer otro más adelante (dueño, 24-dic).
    let dice_que_compro = caso.responde && s.tratos.is_empty() && {
        let dice: Vec<&str> = hilo::de_ahora(s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
        // Lo último manda: preguntó algo y enseguida avisa que ya compró.
        // Primero se le felicita y se le pregunta cuál, una vez (dueño, 25-dic). Si ya se hizo, o lo atiende una persona, se aparta.
        orbita_intenciones::ya_compro(&dice) || dice.last().is_some_and(|t| orbita_intenciones::ya_compro(&[t]))
    };
    // A quien nos compró a nosotros no se le pregunta dónde compró.
    let nuestro = dice_que_compro && orbita_datos::fichas::nos_compro(base, caso.conversacion_id).await?;
    if dice_que_compro && (nuestro || caso.atendido || {
        let dice: Vec<&str> = hilo::de_ahora(s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
        crate::maestro::ya_compro(&s, &dice).is_none()
    }) {
        let (motivo, dicho) = if nuestro { ("ya_compro", "Ya nos compró: se le puede ofrecer otro más adelante") } else { ("no_responder", "Compró en otro lado: no se le vuelve a molestar") };
        return ignorar(base, caso, n, &e, motivo, dicho).await;
    }
    if caso.vencida {
        return nadie_contesto(base, c, caso, n, &e, &s).await;
    }
    let d = if caso.atendido && caso.rescate {
        // Todavía no: se vuelve a mirar en la próxima ronda, sin anotar nada.
        // Quien lleva minutos sin escribir ya no está en ese chat: entró a mirar y lo dejó (dueño, 24-dic).
        const SE_FUE: i64 = 180;
        const YA_NO_ESTA: i64 = 45;
        let espera = i64::from(a.rescate) * 60;
        let espera = if caso.persona_hace.is_some_and(|h| h > SE_FUE + caso.edad) { espera.min(YA_NO_ESTA) } else { espera };
        let Some(d) = relevo(&s, caso.edad, espera) else { return Ok(()) };
        d
    } else if caso.atendido {
        // No se le contesta, pero lo del dinero se registra igual.
        let d = contestar(&s);
        if d.trato.is_some() { Contestacion { trato: d.trato, aviso: d.aviso, ..omitir(ATENDIDO) } } else { omitir(ATENDIDO) }
    } else if caso.hoy >= i64::from(a.tope) {
        dudar("Llegó al máximo de respuestas automáticas de hoy")
    } else if s.tratos.is_empty() && matches!(caso.etapa.as_deref(), Some("vendido" | "descartado")) && !quiere_otro(&s) && !(caso.etapa.as_deref() == Some("descartado") && vuelve_a_preguntar(&s)) {
        let textos: Vec<&str> = hilo::de_ahora(s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
        // Quien nos compró y pregunta por lo suyo (los papeles, una falla) no se queda sin respuesta: se la da una persona.
        let pregunta = textos.iter().any(|t| t.contains('?')) || detectar_juntos(&textos).iter().any(|i| !i.es_social() && *i != Intencion::Despues);
        if caso.etapa.as_deref() == Some("vendido") && pregunta { dudar("Ya nos compró y te pregunta algo: contéstale tú") } else { omitir("Su ficha dice que ya se cerró") }
    } else {
        let d = contestar(&s);
        let d = if caso.rescate && !d.pausa && d.omitida.is_some() && d.ayuda.is_some() { sostener(&s, d) } else { d };
        // «Financiamiento no manejo, cuando cuentes con el efectivo me escribes» … «tengo 2.500 en efectivo»: escribió, y nadie le contestaba (simulacro del 24-dic).
        if caso.responde && d.aparta.is_none() {
            orbita_datos::fichas::vuelve_de_credito(base, caso.conversacion_id).await?;
        }
        d
    };
    // Tardó en contestarse (estaba apagada, no supo antes): se le saluda y se le pide disculpas.
    let d = if caso.edad > 90 * 60 && d.omitida.is_none() && !d.texto.is_empty() && !d.texto.contains("isculpa") {
        let resto = d.texto.strip_prefix("{saludo}{presentacion}. ").unwrap_or(&d.texto);
        let citas = if d.citas.is_empty() || d.citas[0].is_empty() { d.citas.clone() } else { std::iter::once(String::new()).chain(d.citas.iter().cloned()).collect() };
        Contestacion { texto: format!("{{saludo}}{{presentacion}}, disculpa la demora.\n\n{resto}"), citas, ..d }
    } else {
        d
    };
    let (usado, aparta) = (d.caso, d.aparta);
    let (decision, piezas) = armar(base, c, n, caso.empresa_id, caso.conversacion_id, &e, d, caso.responde).await?;
    // Sale del mensaje que contesta: si se repitiera, WhatsApp vería el mismo identificador.
    let ids: Vec<String> = (0..piezas.len()).map(|n| externo(&format!("solo:{}:{}:{n}", caso.empresa_id, caso.mensaje_id))).collect();
    let hecho = flujos::decidir(base, caso, &decision, &ids, &piezas).await?;
    if let Some(motivo) = aparta.filter(|_| hecho && decision.omitida.is_none() && caso.responde) {
        orbita_datos::fichas::ignorar_solo(base, caso.empresa_id, caso.conversacion_id, motivo).await?;
    }
    if let Some(id) = usado {
        orbita_datos::casos::usado(base, caso.empresa_id, id).await?;
    }
    Ok(())
}

/// Se esperó al dueño y no contestó: se le dice lo que él escribió en Ajustes y, si mientras tanto preguntó otra cosa, también se le contesta. A la hora que se cumpla: de
/// noche va además el horario de atención (dueño, 25-dic).
async fn nadie_contesto(base: &PgPool, c: &Carpetas, caso: &Caso, n: &Negocio, e: &Escena, s: &Situacion<'_>) -> sqlx::Result<()> {
    // Mientras se esperaba se vendió o se apartó: que venga a verlo ya no es verdad. Se le dice lo que pasó.
    let cual = flujos::pausa_de(base, caso.conversacion_id).await?;
    if s.vehiculos.iter().any(|v| Some(v.id) == cual && v.estado != "disponible") {
        let r = contestar(s);
        let r = if r.pausa || r.omitida.is_some() || r.texto.is_empty() { dudar("Insistía en el precio de uno que ya no está disponible: contéstale tú") } else { r };
        let (decision, piezas) = armar(base, c, n, caso.empresa_id, caso.conversacion_id, e, r, caso.responde).await?;
        let ids: Vec<String> = (0..piezas.len()).map(|k| externo(&format!("precio:{}:{}:{k}", caso.empresa_id, caso.mensaje_id))).collect();
        return flujos::decidir(base, caso, &decision, &ids, &piezas).await.map(|_| ());
    }
    let nuevas = hilo::de_ahora(s.historia).len();
    let del_precio = |l: &Linea| l.texto.as_deref().is_none_or(|t| detectar(t).iter().any(|i| matches!(i, Intencion::Negociable | Intencion::Oferta)) || detectar(t).iter().all(|i| i.es_social()));
    let otras: Vec<Linea> = s.historia.iter().enumerate().filter(|(i, l)| *i >= nuevas || !del_precio(l)).map(|x| x.1.clone()).collect();
    let mas = otras.first().is_some_and(|l| !l.propio).then(|| contestar(&Situacion { historia: &otras, primero: false, ..*s }));
    // Preguntó algo que no se sabe: eso lo contesta el dueño. Se perdía sin decírselo a nadie.
    let ayuda = mas.as_ref().and_then(|m| m.ayuda.clone());
    let mas = mas.filter(|m| m.omitida.is_none() && m.ayuda.is_none());
    let (mut decision, mut piezas) = armar(base, c, n, caso.empresa_id, caso.conversacion_id, e, mas.unwrap_or_else(|| omitir("Nadie contestó al último precio")), caso.responde).await?;
    if decision.omitida.is_some() {
        piezas.clear();
        decision.texto.clear();
    }
    let mut dice = vec![n.ajustes.respaldo_precio.clone()];
    let horario = crate::horario::respaldo(&n.ajustes);
    if !s.citas && !decision.texto.contains(&horario) && !ya_escrita(&horario, s) {
        dice.push(horario);
    }
    decision.texto = format!("{}\n\n{}", dice.join("\n\n"), decision.texto).trim().to_owned();
    let van = dice.len();
    // Que venga a verlo, solo si sigue ahí: se confirma al mandarlo.
    let si_cae = frase("confirmo_si_sigue", s, &[("{trato}", crate::promesas::trato(s.historia).0), ("{el_vehiculo}", &s.vehiculos.iter().find(|v| Some(v.id) == cual).map(|v| catalogo::sin_confundir(v, s.vehiculos)).unwrap_or_default())]).map(|x| x.0).unwrap_or_default();
    let ofrece = dice.iter().enumerate().map(|(i, _)| (cual.filter(|_| i == 0).into_iter().collect(), si_cae.clone())).collect::<Vec<_>>();
    decision.ofrece.splice(0..0, ofrece);
    piezas.splice(0..0, dice.into_iter().map(|t| (t, None)));
    decision.citar.iter_mut().for_each(|x| x.0 += van);
    decision = Decision { omitida: None, ayuda, pausa: false, aviso: Some("Nadie contestó al último precio: le dije que venga al patio".into()), ..decision };
    let ids: Vec<String> = (0..piezas.len()).map(|k| externo(&format!("precio:{}:{}:{k}", caso.empresa_id, caso.mensaje_id))).collect();
    flujos::decidir(base, caso, &decision, &ids, &piezas).await.map(|_| ())
}

/// Ya se cerró su ficha (nos compró, o no le interesó) y vuelve a preguntar por un vehículo: busca otro. Se le atiende como a cualquiera (dueño, 24-dic).
/// Se había descartado y pregunta algo: sigue ahí. «¿Y si traigo garante?» se quedaba sin respuesta (tercera tanda del simulacro, 24-dic).
fn vuelve_a_preguntar(s: &Situacion) -> bool {
    let textos: Vec<&str> = hilo::de_ahora(s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    // «Ah ya, y cuál es el más barato que tiene», sin el signo: también pregunta (octava tanda del simulacro, 25-dic).
    static PREGUNTA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(muestr|ensen|mand[ae]|pas[ae]|envi[ae])\w*(me|nos|eme)\b|^mejor (el|la|un|uno|una|algo|ese|esa|otro|otra)\b|\b(cual(es)?|cuant[oa]s?|donde|como|a que hora|que (otr[oa]s?|mas|carr\w+|autos?|tiene\w*|precio|valor))\b|^(y |pero |a ver |mejor )?(algo|algun\w*|un[oa]) \w+|\ben adelante\b|\b(busco|busca|quiero|necesito)\b|\btienen? algo\b|\b(junto|reuno|completo) (todo|el dinero|la plata|lo que falta)\b"));
    textos.iter().any(|t| t.contains('?') || PREGUNTA.is_match(&normalizar(t))) || detectar_juntos(&textos).iter().any(|i| !i.es_social() && !matches!(i, Intencion::Despues | Intencion::Descarte))
}

fn quiere_otro(s: &Situacion) -> bool {
    use Intencion::{Cambio, Catalogo, Dia, Disponible, Fotos, Garantia, Interes, Negociable, Oferta, Papeles, Precio, Presupuesto, Queja, Tipo, Vende, Visita};
    let textos: Vec<&str> = hilo::de_ahora(s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    let pide = detectar_juntos(&textos);
    let de_otro = pide.iter().any(|i| matches!(i, Cambio | Catalogo | Dia | Disponible | Fotos | Interes | Negociable | Oferta | Precio | Presupuesto | Tipo | Vende | Visita));
    // «Tengo 1.500 de entrada», «¿y si traigo garante?»: sigue queriendo comprar.
    let del_dinero = textos.iter().any(|t| presupuesto(&normalizar(t)).is_some() || negociar::monto(&normalizar(t)).is_some()) || (pide.contains(&Intencion::Credito) && s.historia.iter().take(12).filter(|l| l.propio).count() < 6);
    (de_otro || del_dinero || !catalogo::que_le_interesa(&textos, None, s.vehiculos).is_empty()) && !pide.iter().any(|i| matches!(i, Garantia | Papeles | Queja))
}

/// Los mensajes de una respuesta, en orden: un texto, o un archivo con su pie.
pub(crate) type Piezas = Vec<(String, Option<Archivo>)>;

/// Convierte lo decidido en lo que se manda: trae los archivos, llena las marcas, lo reparte en mensajes cortos y no deja salir
/// lo que no suena natural.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn armar(
    base: &PgPool,
    c: &Carpetas,
    n: &Negocio,
    empresa: i64,
    conversacion: i64,
    e: &Escena,
    mut d: Contestacion,
    responde: bool,
) -> sqlx::Result<(Decision, Piezas)> {
    let v = &n.vehiculos[..];
    let mut archivos: Vec<(Archivo, Option<String>)> = vec![];
    if responde && let Some(x) = &d.adjunto.clone() {
        // «Ese ya está reservado»: es lo que preguntó. Se le dice, vaya lo que vaya después en lugar del PDF.
        let ya = natural::oraciones(&d.texto.replace("{saludo}{presentacion}. ", "")).into_iter().find(|o| ["está reservad", "se vendió", "no tengo uno así", "no me queda"].iter().any(|x| o.contains(x)));
        let ya = ya.map(|o| format!("{o}\n\n")).unwrap_or_default();
        let hecho = match preparar(base, c, empresa, x, v).await {
            // Sin el PDF van las fotos: sirven igual para elegir.
            Err(m) if *x == Adjunto::Catalogo => match preparar(base, c, empresa, &Adjunto::Todas, v).await {
                Ok(a) => {
                    // «No te preocupes, ya te envío nuevamente todos los carritos» sirve igual con las fotos.
                    // Lo que se le dice de su propio carro no se cambia por la frase de las fotos.
                    if !["nuevamente", "otra vez", "parte de pago"].iter().any(|x| normalizar(&d.texto).contains(x)) && let Some((t, g)) = frase("todas_las_fotos", &n.situacion(e, false, 0), &[]) {
                        let saluda = if d.texto.starts_with("{saludo}{presentacion}.") { "{saludo}{presentacion}. " } else { "" };
                        (d.texto, d.gancho) = (format!("{saluda}{ya}{t}"), g);
                    }
                    d.adjunto = Some(Adjunto::Todas);
                    Ok(a)
                }
                Err(_) => Err(m),
            },
            r => r,
        };
        match hecho {
            Ok(a) => archivos = a,
            // La ficha vale sin su foto; prometer un catálogo que no llega, no.
            // Pero callar tampoco: se le pregunta qué busca, una vez, y se le ayuda con eso. El dueño ve el aviso de que falta.
            Err(m) if *x == Adjunto::Catalogo => {
                let s = n.situacion(e, false, 0);
                d = match frase("sin_catalogo", &s, &[]).filter(|t| !ya_escrita(&t.0, &s)) {
                    Some((t, gancho)) => {
                        let saluda = if d.texto.starts_with("{saludo}{presentacion}.") { "{saludo}{presentacion}. " } else { "" };
                        let tarde = if d.texto.contains("Disculpa la demora.") { "Disculpa la demora. " } else { "" };
                        Contestacion { texto: format!("{saluda}{tarde}\n\n{ya}{t}").trim().to_owned(), adjunto: None, gancho, ..d }
                    }
                    None => dudar(m),
                };
            }
            // Sin fotos, lo que se ofrece va escrito: nunca «mira estos» sin decir cuáles.
            Err(_) if matches!(x, Adjunto::Opciones(_) | Adjunto::Fotos(_)) => {
                let (Adjunto::Opciones(ids) | Adjunto::Fotos(ids)) = x else { unreachable!() };
                let lista: Vec<String> = ids.iter().filter_map(|id| v.iter().find(|y| y.id == *id)).map(catalogo::ficha).collect();
                let mut p: Vec<String> = d.texto.split("\n\n").map(str::to_owned).collect();
                p.insert(1.min(p.len()), lista.join("\n\n"));
                d.texto = p.join("\n\n");
                d.adjunto = None;
            }
            Err(_) => d.adjunto = None,
        }
    }
    let (mut decision, mut piezas) = redactar(base, empresa, conversacion, n, e, d, archivos).await?;
    let direccion = frases::de("direccion", &n.frases);
    if responde
        && !direccion.is_empty()
        && let Some(m) = mapa::archivo(base, c, empresa, conversacion).await?
    {
        direccion.split("\n---").for_each(|d| if !piezas.iter().any(|p| p.1.as_ref().is_some_and(|a| a.mime == m.mime)) { mapa::acompanar(&mut piezas, d, m.clone()) });
    }
    // Lo que no suena natural no sale: lo ve una persona, con el motivo a la vista.
    if let Some(p) = decision.puntos.filter(|p| *p < natural::MINIMO) {
        let m = format!("No sonaba natural ({p} de 100): {}", decision.peros.join("; "));
        piezas.clear();
        decision = Decision { omitida: Some(m.clone()), ayuda: Some(m), entrega: false, cita: None, gancho: None, ..decision };
    }
    // El mapa y lo que se quitó ya están resueltos: cada mensaje con lo que ofrece.
    let s = n.situacion(e, false, 0);
    let conversado = decision.pausa_de.or_else(|| hilo::el_de_ahora(&e.historia, v).map(|x| x.id));
    for (ids, si_cae) in crate::horario::que_ofrece(&piezas, v, conversado, &s) {
        let si_cae = if si_cae.is_empty() { si_cae } else { natural::a_mano(&completar(base, empresa, Some(conversacion), &si_cae, &e.historia, n.ajustes.zona).await?) };
        decision.ofrece.push((ids, si_cae));
    }
    Ok((decision, piezas))
}

async fn redactar(
    base: &PgPool,
    empresa: i64,
    conversacion: i64,
    n: &Negocio,
    e: &Escena,
    d: Contestacion,
    archivos: Vec<(Archivo, Option<String>)>,
) -> sqlx::Result<(Decision, Piezas)> {
    let a = &n.ajustes;
    // El vehículo por el que viene, si se sabe.
    let vehiculo = hilo::el_de_ahora(&e.historia, &n.vehiculos).map(|x| x.id);
    let texto = completar(base, empresa, Some(conversacion), &d.texto, &e.historia, a.zona).await?;
    let de_hoy = crate::horario::lo_de_hoy(&e.historia, a.zona);
    let mut piezas = sin_repetir(con_medida(en_piezas(&texto, archivos), &e.historia), &de_hoy);
    let mut j = d.omitida.is_none().then(|| valorar(&piezas, &de_hoy));
    // Por una frase de más no se deja al cliente sin lo que pidió: se quita esa y sale lo demás (un cliente real, 22-dic).
    if j.as_ref().is_some_and(|j| j.puntos < natural::MINIMO)
        && let Some((otras, mejor)) = podar(&piezas, &de_hoy)
    {
        (piezas, j) = (otras, Some(mejor));
    }
    let decision = Decision {
        regla: d.regla,
        omitida: d.omitida,
        texto: texto.clone(),
        adjunto: d.adjunto.map(|x| nombre(&x, &n.vehiculos)),
        ayuda: d.ayuda.clone(),
        pausa: d.pausa,
        pausa_de: d.pausa_de,
        rebaja: d.rebaja,
        entrega: d.entrega,
        calma: d.calma,
        etapa: d.etapa,
        puntos: j.as_ref().map(|j| j.puntos),
        peros: j.map(|j| j.peros).unwrap_or_default(),
        gancho: d.gancho,
        cita: d.cita.map(|(dia, minuto)| orbita_datos::citas::Nueva {
            vehiculo,
            para: a.instante(dia, minuto.unwrap_or(a.citas_hasta)),
            // De noche se anota y se confirma en la mañana.
            confirmada: a.citas_solas && a.en_citas(e.ahora),
            sin_hora: minuto.is_none(),
            otros: d.otros.iter().map(|x| a.instante(*x, a.citas_hasta)).collect(),
        }),
        citar: que_cita(&d.citas, &texto, &piezas, &e.historia)
            .into_iter()
            .map(|(i, dijo)| (i, e.al_dia.iter().find(|x| x.0 == dijo).map_or(dijo, |x| x.1.clone())))
            .collect(),
        pregunta: d.pregunta,
        nivel: negociar::nivel(d.ayuda.as_deref().or(d.aviso.as_deref()).unwrap_or_default()),
        aviso: d.aviso,
        vino: d.vino,
        pedido: d.pedido,
        // A media mañana de ese día.
        seguir: d.seguir.map(|dia| a.instante(dia, a.citas_desde + 60)),
        trato: d.trato,
        // Se llena cuando ya se sabe qué mensajes salen.
        ofrece: vec![],
    };
    Ok((decision, piezas))
}

/// Cómo quedaría, sin traer archivos ni enviar nada: para enseñárselo al dueño.
pub(crate) async fn ensayo(base: &PgPool, empresa: i64, conversacion: i64, n: &Negocio, e: &Escena, d: Contestacion) -> sqlx::Result<(Decision, Vec<String>)> {
    let (d, piezas) = redactar(base, empresa, conversacion, n, e, d, vec![]).await?;
    Ok((d, piezas.into_iter().map(|p| p.0).collect()))
}

/// El texto tal como le llega al cliente: el saludo de la hora y quién atiende. Nada del negocio va escrito en las
/// respuestas: sale de la cuenta. Quién atiende se dice una sola vez por conversación.
pub(crate) async fn completar(
    base: &PgPool,
    empresa: i64,
    conversacion: Option<i64>,
    texto: &str,
    historia: &[Linea],
    zona: i32,
) -> sqlx::Result<String> {
    let (negocio, asesor) = flujos::quienes(base, empresa).await?;
    let mut texto = texto.to_owned();
    // Los nombres propios se apartan antes de pasar a usted: «Tu Auto Ideal» no es «Su Auto Ideal» (22-dic).
    for (nombre, marca) in [(&negocio, "{negocio}"), (&asesor, "{asesor}")] {
        if !nombre.is_empty() {
            texto = texto.replace(nombre.as_str(), marca);
        }
    }
    let dicho = historia.iter().any(|l| l.propio && l.texto.as_deref().is_some_and(|t| t.contains(&asesor) || crate::promesas::en_el_patio(t))) || crate::sabido::ya_conversaron(historia);
    texto = texto.replace("{presentacion}", if dicho { "" } else { ", te saluda {asesor} de {negocio}" });
    if trato::de_usted(historia, trato::de_entrada(&orbita_datos::frases::listar(base, empresa).await?)) {
        texto = trato::usted(&texto);
    }
    if texto.contains("{nombre}") || texto.contains("{estimado}") {
        let suyo = match conversacion {
            Some(c) => flujos::a_quien(base, c).await?.and_then(|(n, escrito)| nombres::de_pila(&n, escrito)),
            None => None,
        };
        texto = nombres::poner(&texto, suyo.as_deref());
    }
    texto = texto.replace("{negocio}", &negocio).replace("{asesor}", &asesor);
    // La cuenta va tal cual la escribió el dueño: no pasa por ningún cambio.
    if texto.contains("{cuenta}") {
        texto = texto.replace("{cuenta}", &crate::tratos::cuenta(&orbita_datos::frases::listar(base, empresa).await?).unwrap_or_default());
    }
    if texto.contains("{saludo}") {
        let minuto = (ahora().div_euclid(60) + i64::from(zona)).rem_euclid(1440);
        texto = texto.replace("{saludo}", crate::campanas::saludo(minuto));
    }
    Ok(texto)
}

/// La respuesta en los mensajes que se mandan: cada archivo con su pie y cada idea en su propio mensaje corto.
pub(crate) fn en_piezas(texto: &str, archivos: Vec<(Archivo, Option<String>)>) -> Vec<(String, Option<Archivo>)> {
    repartir(texto, archivos)
        .into_iter()
        .flat_map(|(t, a)| match a {
            None => natural::en_mensajes(&t).into_iter().map(|t| (natural::a_mano(&t), None)).collect(),
            a => vec![(t, a)],
        })
        .collect()
}

/// Al empezar hay que presentarse y enseñar el catálogo. Después, por cada mensaje del cliente salen uno o dos, tres como mucho, y
/// uno más si va una foto o la ubicación: cinco seguidos por un solo audio presionan (dueño, 22-dic).
fn con_medida(mut p: Piezas, historia: &[Linea]) -> Piezas {
    let suyos = hilo::de_ahora(historia).len();
    let antes = &historia[suyos.min(historia.len())..];
    if suyos == 0 {
        return p;
    }
    // La primera vez hay uno más: quién le escribe. Sin tope, a «¿puedo ir el sábado a ver el azul?» le llegaban siete mensajes seguidos (simulacro del 24-dic).
    let presentado = antes.iter().any(|l| l.propio) && antes.iter().any(|l| !l.propio);
    let tope = if presentado { 3 + (suyos - 1).min(2) } else { 4 };
    // La cuenta va sola y tal cual, como la ubicación: ni cuenta en el tope ni se junta con nada.
    let texto = |x: &(String, Option<Archivo>)| x.1.is_none() && !natural::es_cuenta(&x.0);
    let textos = |p: &Piezas| p.iter().filter(|x| texto(x)).count();
    // Primero sobra lo que adorna; lo que contesta se queda. Quién lo espera es lo último que se quita.
    let quitar = |p: &mut Piezas, adornos: &[&str]| {
        for adorno in adornos {
            if textos(p) > tope
                // «Son $300 que se descuentan…» no adorna: es lo que cuesta.
                && let Some(n) = p.iter().rposition(|x| x.1.is_none() && !x.0.contains(['?', '$']) && normalizar(&x.0).contains(adorno)).filter(|n| *n > 0)
            {
                p.remove(n);
            }
        }
    };
    // Si todo contesta algo, dos frases cortas van juntas.
    let juntar = |p: &mut Piezas, hasta: usize| {
        while textos(p) > tope {
            let largo = |n: usize| p[n - 1].0.chars().count() + p[n].0.chars().count();
            // Juntas no pueden pasar de lo que cabe en un mensaje: salía un párrafo de 33 palabras, no sonaba natural y a quien ponía el día no se le contestaba
            // nada (decimotercera tanda, 25-dic). Un mensaje de más se nota menos; cinco
            // seguidos, en cambio, ya parecen una descarga: ahí se juntan dos cortas aunque queden en treinta.
            let caben = if textos(p) > 4 { 30 } else { 22 };
            let palabras = |n: usize| p[n - 1].0.split_whitespace().count() + p[n].0.split_whitespace().count();
            // Una ficha se lee mejor sola: se junta solo si no queda otra.
            let ficha = |n: usize| [n - 1, n].iter().any(|i| p[*i].0.contains(['·', '\n']));
            let juntas = (1..p.len()).filter(|n| texto(&p[n - 1]) && texto(&p[*n]) && !p[n - 1].0.contains('?') && largo(*n) <= hasta && (ficha(*n) || palabras(*n) <= caben)).min_by_key(|n| (ficha(*n), largo(*n)));
            let Some(n) = juntas else { break };
            let (otra, _) = p.remove(n);
            let una = p[n - 1].0.trim_end_matches('.');
            // «Tengo estos:» sigue en el renglón de abajo, sin un punto que lo corte.
            p[n - 1].0 = if una.ends_with(':') { format!("{una}\n{otra}") } else { format!("{una}. {otra}") };
        }
    };
    quitar(&mut p, &["asegurarlo", "descuent"]);
    juntar(&mut p, 125);
    quitar(&mut p, &["pregunta por", "pregunte por"]);
    juntar(&mut p, usize::MAX);
    p
}

/// Qué tan natural suena lo que se va a mandar. Lo que el cliente vuelve a preguntar se puede volver a decir.
fn valorar(piezas: &[(String, Option<Archivo>)], historia: &[Linea]) -> natural::Juicio {
    let textos: Vec<String> = piezas.iter().filter(|p| p.1.is_none()).map(|p| p.0.clone()).collect();
    let mios: Vec<&str> = historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).collect();
    let suyos: Vec<&str> = hilo::de_ahora(historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    // Saludar otra vez al día siguiente es lo normal; a la media hora, no.
    let ahora = ahora();
    let saludado = historia.iter().any(|l| l.propio && ahora - l.fecha < 10 * 3600 && l.texto.as_deref().is_some_and(natural::saluda));
    natural::juzgar(&textos, &mios, &detectar_juntos(&suyos), saludado)
}

/// Quita, de a uno, los mensajes de texto que hacen que no suene natural, empezando por el final. Lo que lleva foto o archivo se queda.
/// `None`: ni así.
fn podar(piezas: &Piezas, historia: &[Linea]) -> Option<(Piezas, natural::Juicio)> {
    let mut p = piezas.clone();
    let mios: Vec<String> = historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).take(12).flat_map(natural::oraciones).collect();
    let repite = |t: &str| natural::oraciones(t).iter().any(|o| mios.iter().any(|m| natural::parecidas(o, m)));
    loop {
        let j = valorar(&p, historia);
        if j.puntos >= natural::MINIMO {
            return (!p.is_empty()).then_some((p, j));
        }
        let preguntas = p.iter().filter(|x| x.0.contains('?')).count();
        let sobra = p.iter().rposition(|x| x.1.is_none() && repite(&x.0)).or_else(|| p.iter().rposition(|x| x.1.is_none() && x.0.contains('?')).filter(|_| preguntas > 1));
        p.remove(sobra?);
    }
}

/// La forma que usa WhatsApp Web para los suyos.
pub fn externo(semilla: &str) -> String {
    acceso::huella(semilla)[..9].iter().fold("3EB0".to_owned(), |s, b| s + &format!("{b:02X}"))
}

/// Lo que dice una regla de seguimiento. A quién y cuándo lo decidió `seguimiento.rs`.
pub(crate) fn insistir(s: &Situacion, r: &Regla) -> Contestacion {
    // Lo último que se le mandó fue la ubicación: lo que sigue es la visita, no la ubicación otra vez (dueño, 25-dic).
    if crate::horario::quedo_en_la_ubicacion(s)
        && let Some((texto, gancho)) = frase("tras_la_ubicacion", s, &[("{trato}", crate::promesas::trato(s.historia).0)]).filter(|x| !ya_escrita(&x.0, s))
    {
        return Contestacion { regla: Some(r.id), texto, gancho, calma: r.cuando == "retomar", ..Default::default() };
    }
    crate::sabido::revisar(Contestacion { calma: r.cuando == "retomar", ..de_momento(s, r) }, s)
}

/// Los archivos de la respuesta y el pie de cada uno.
async fn preparar(base: &PgPool, c: &Carpetas, empresa: i64, a: &Adjunto, lista: &[Vehiculo]) -> Result<Vec<(Archivo, Option<String>)>, String> {
    let buscar = |id: &i64| lista.iter().find(|x| x.id == *id).ok_or("Ese vehículo ya no está en el catálogo");
    // La primera foto lleva de pie su ficha (o su nombre y precio); las demás van solas.
    let con_pie = |fotos: Vec<Archivo>, pie: String| fotos.into_iter().enumerate().map(move |(n, f)| (f, (n == 0).then(|| pie.clone())));
    match a {
        Adjunto::Catalogo => Ok(vec![(pdf::general(base, c, empresa).await?, None)]),
        Adjunto::Economicos(tope) => {
            let van: Vec<&Vehiculo> = todas(lista).into_iter().filter(|v| v.precio.is_some_and(|p| p <= *tope)).collect();
            let fotos = en_fotos(base, c, empresa, &van).await;
            if fotos.len() < POCAS { Err("No llegaron las fotos de los vehículos".into()) } else { Ok(fotos.into_iter().map(|f| (f, None)).collect()) }
        }
        Adjunto::Todas => {
            let fotos = en_fotos(base, c, empresa, &todas(lista)).await;
            if fotos.len() < POCAS { Err("No llegaron las fotos de los vehículos".into()) } else { Ok(fotos.into_iter().map(|f| (f, None)).collect()) }
        }
        Adjunto::Vehiculo(id) => {
            // Como lo pidió el dueño (21-dic): la foto con precio con la ficha de pie, las demás fotos y al final la ficha
            // en PDF de AutoPublicador (la de su catálogo). Si todavía no la tiene al día, van las fotos solas.
            let v = buscar(id)?;
            let mut todo: Vec<(Archivo, Option<String>)> = con_pie(fotos(base, c, empresa, v, FOTOS).await.unwrap_or_default(), catalogo::ficha(v)).collect();
            match pdf::de_uno(base, c, empresa, v).await {
                Ok(pdf) => {
                    let pie = todo.is_empty().then(|| catalogo::ficha(v));
                    todo.push((pdf, pie));
                }
                Err(m) if todo.is_empty() => return Err(m),
                Err(m) => eprintln!("ficha en PDF de {}: {m}", v.nombre),
            }
            Ok(todo)
        }
        Adjunto::Fotos(ids) => {
            let mut todo = vec![];
            for v in ids.iter().filter_map(|id| buscar(id).ok()) {
                match fotos(base, c, empresa, v, FOTOS).await {
                    Ok(f) => todo.extend(con_pie(f, catalogo::ficha(v))),
                    Err(m) => eprintln!("fotos: sin fotos de {}: {m}", v.nombre),
                }
            }
            if todo.is_empty() { Err("Ninguno tiene fotos".into()) } else { Ok(todo) }
        }
        Adjunto::Opciones(ids) => {
            let mut todo = vec![];
            for v in ids.iter().filter_map(|id| buscar(id).ok()) {
                match principal(base, c, empresa, v).await {
                    Ok(f) => todo.push((f, Some(catalogo::linea(v)))),
                    Err(m) => eprintln!("opciones: sin foto de {}: {m}", v.nombre),
                }
            }
            if todo.is_empty() { Err("Ninguna de las opciones tiene foto".into()) } else { Ok(todo) }
        }
    }
}

/// Reparte la respuesta en mensajes, como los mandaría una persona: lo que dice primero, cada archivo con su pie, y la
/// pregunta que hace avanzar al final. Lo que va de pie de una foto no se repite suelto.
pub(crate) fn repartir(texto: &str, archivos: Vec<(Archivo, Option<String>)>) -> Vec<(String, Option<Archivo>)> {
    let pies: Vec<&str> = archivos.iter().filter_map(|a| a.1.as_deref()).collect();
    let mut dichos: Vec<String> = texto
        .split("\n\n")
        .map(|p| {
            let mut p = p.to_owned();
            for pie in &pies {
                p = p.replace(pie, "");
            }
            // Las líneas de una lista que ya va en fotos, fuera.
            p.lines().filter(|l| !matches!(l.trim(), "" | "•")).collect::<Vec<_>>().join("\n").trim().to_owned()
        })
        .filter(|p| !p.is_empty())
        .collect();
    // «Todavía lo tengo:» y enseguida sus fotos; lo demás (dónde es, por quién preguntar, qué día) va cuando ya las vio.
    // Si lo primero era la ficha, que va de pie de la foto, lo demás también va después de verla.
    let empieza_por_la_foto = pies.iter().any(|pie| !pie.is_empty() && texto.starts_with(pie));
    let presenta = dichos.iter().position(|p| p.ends_with(':'));
    let pide = |p: &String| p.contains('?') || normalizar(p).contains("dime ");
    let despues = match presenta {
        _ if archivos.is_empty() => vec![],
        Some(n) => dichos.split_off(n + 1),
        None if empieza_por_la_foto => std::mem::take(&mut dichos),
        None if dichos.len() > 1 && dichos.last().is_some_and(pide) => dichos.split_off(dichos.len() - 1),
        None => vec![],
    };
    let mut piezas: Vec<(String, Option<Archivo>)> = dichos.into_iter().map(|t| (t, None)).collect();
    piezas.extend(archivos.into_iter().map(|(a, pie)| (pie.unwrap_or_default(), Some(a))));
    piezas.extend(despues.into_iter().map(|t| (t, None)));
    piezas
}

/// La foto con precio de cada uno, en ese orden. La que no llega se salta.
pub(crate) async fn en_fotos(base: &PgPool, c: &Carpetas, empresa: i64, v: &[&Vehiculo]) -> Vec<Archivo> {
    let mut fotos = vec![];
    for x in v {
        match principal(base, c, empresa, x).await {
            Ok(f) => fotos.push(f),
            Err(m) => eprintln!("todas las fotos: sin la de {}: {m}", x.nombre),
        }
    }
    fotos
}

/// Las fotos de un vehículo, en el orden del catálogo. La que no llega se salta; sin la principal no va ninguna.
pub(crate) async fn fotos(base: &PgPool, c: &Carpetas, empresa: i64, v: &Vehiculo, cuantas: usize) -> Result<Vec<Archivo>, String> {
    if v.fotos.is_empty() {
        return Ok(vec![]);
    }
    let mut todas = vec![principal(base, c, empresa, v).await?];
    for n in 1..v.fotos.len().min(cuantas) {
        match catalogo::foto_para_enviar(base, c, empresa, v.id, n as i32).await {
            Ok(a) => todas.push(de(a, v)),
            Err(m) => eprintln!("fotos de un vehículo: la {} no llegó: {m}", n + 1),
        }
    }
    Ok(todas)
}

/// La que va primero: la foto con precio como se publica; si no está o no llega, la principal tal cual.
pub(crate) async fn principal(base: &PgPool, c: &Carpetas, empresa: i64, v: &Vehiculo) -> Result<Archivo, String> {
    if v.tarjeta.is_some()
        && let Some(t) = catalogo::foto_con_precio(base, c, empresa, v.id).await
    {
        return Ok(de(t, v));
    }
    catalogo::foto_para_enviar(base, c, empresa, v.id, 0).await.map(|a| de(a, v))
}

/// Con el nombre del vehículo: si el cliente contesta tocando esa foto, se sabe de cuál habla.
fn de(a: Archivo, v: &Vehiculo) -> Archivo {
    Archivo { nombre: format!("{}.jpg", catalogo::corto(v)), ..a }
}

pub(crate) fn nombre(a: &Adjunto, v: &[Vehiculo]) -> String {
    match a {
        Adjunto::Todas => TODAS.into(),
        Adjunto::Economicos(tope) => format!("Fotos con precio hasta ${}", catalogo::miles(*tope)),
        Adjunto::Catalogo => "Catálogo en PDF".into(),
        Adjunto::Vehiculo(id) => format!("Ficha en PDF y fotos de {}", v.iter().find(|x| x.id == *id).map_or("un vehículo", |x| &x.nombre)),
        Adjunto::Fotos(ids) => format!(
            "Fotos de {}",
            ids.iter().filter_map(|id| v.iter().find(|x| x.id == *id)).map(|x| x.nombre.as_str()).collect::<Vec<_>>().join(", ")
        ),
        Adjunto::Opciones(ids) => format!("Opciones: {}", v.iter().filter(|x| ids.contains(&x.id)).map(|x| x.nombre.as_str()).collect::<Vec<_>>().join(", ")),
    }
}

// ───────────── Rutas ─────────────

pub(crate) fn dueno(yo: &Yo) -> Result<(), Fallo> {
    if yo.persona.rol == Rol::Dueno { Ok(()) } else { Err(Fallo::NoExiste) }
}

pub(crate) async fn ver(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    let (b, empresa) = (&e.0.base, yo.persona.empresa);
    let a = flujos::ajustes(b, empresa).await?;
    let reglas: Vec<_> = flujos::reglas(b, empresa)
        .await?
        .into_iter()
        .map(|r| json!({ "id": r.id, "nombre": r.nombre, "cuando": r.cuando, "temas": r.temas, "texto": r.texto, "adjunto": r.adjunto, "horas": r.horas, "avisa": r.avisa, "activa": r.activa }))
        .collect();
    let hechas: Vec<_> = flujos::hechas(b, &yo.persona)
        .await?
        .into_iter()
        .map(|d| {
            json!({ "id": d.id, "conversacion": d.conversacion, "cliente": d.cliente, "escribio": d.escribio, "resultado": d.resultado,
                    "motivo": d.motivo, "texto": d.texto, "adjunto": d.adjunto, "regla": d.regla, "fecha": d.fecha,
                    "puntos": d.puntos, "peros": d.peros, "rescate": d.rescate, "toque": d.toque })
        })
        .collect();
    let temas: Vec<_> = Intencion::TODAS.iter().map(|i| i.texto()).collect();
    Ok(Json(json!({
        "ajustes": { "modo": a.modo, "desde": a.desde, "hasta": a.hasta, "dias": a.dias, "zona": a.zona, "espera": a.espera,
                     "pausa": a.pausa, "tope": a.tope, "reservado": a.reservado, "disponibles": a.disponibles,
                     "citas_desde": a.citas_desde, "citas_hasta": a.citas_hasta, "rescate": a.rescate, "citas_solas": a.citas_solas, "meta": a.meta,
                     "iniciativa_desde": a.iniciativa_desde, "iniciativa_hasta": a.iniciativa_hasta, "espera_precio": a.espera_precio,
                     "respaldo_precio": a.respaldo_precio, "fuera_horario": a.fuera_horario, "respaldo_noche": a.respaldo_noche, "comprobacion": a.comprobacion,
                     "horario": crate::horario::de_atencion(&a) },
        "reglas": reglas, "hechas": hechas, "temas": temas,
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AjustesEscritos {
    modo: String,
    desde: i32,
    hasta: i32,
    dias: Vec<i32>,
    zona: i32,
    espera: i32,
    pausa: i32,
    tope: i32,
    reservado: String,
    disponibles: String,
    /// Si no vienen, quedan los que había.
    #[serde(default)]
    citas_desde: Option<i32>,
    #[serde(default)]
    citas_hasta: Option<i32>,
    #[serde(default)]
    rescate: Option<i32>,
    #[serde(default)]
    citas_solas: Option<bool>,
    #[serde(default)]
    meta: Option<i32>,
    #[serde(default)]
    iniciativa_desde: Option<i32>,
    #[serde(default)]
    iniciativa_hasta: Option<i32>,
    #[serde(default)]
    espera_precio: Option<i32>,
    #[serde(default)]
    respaldo_precio: Option<String>,
    #[serde(default)]
    fuera_horario: Option<bool>,
    #[serde(default)]
    respaldo_noche: Option<String>,
    #[serde(default)]
    comprobacion: Option<i32>,
    /// Cómo se lee el horario de atención: sale de lo demás, no se guarda.
    #[serde(default)]
    #[allow(dead_code)]
    horario: Option<String>,
}

pub(crate) async fn ajustar(State(e): State<Estado>, yo: Yo, Json(d): Json<AjustesEscritos>) -> Result<Json<Value>, Fallo> {
    dueno(&yo)?;
    let antes = flujos::ajustes(&e.0.base, yo.persona.empresa).await?;
    let a = Ajustes {
        modo: d.modo,
        desde: d.desde,
        hasta: d.hasta,
        dias: d.dias,
        zona: d.zona,
        espera: d.espera,
        pausa: d.pausa,
        tope: d.tope,
        reservado: d.reservado,
        disponibles: d.disponibles,
        citas_desde: d.citas_desde.unwrap_or(antes.citas_desde),
        citas_hasta: d.citas_hasta.unwrap_or(antes.citas_hasta),
        rescate: d.rescate.unwrap_or(antes.rescate),
        citas_solas: d.citas_solas.unwrap_or(antes.citas_solas),
        meta: d.meta.unwrap_or(antes.meta),
        iniciativa_desde: d.iniciativa_desde.unwrap_or(antes.iniciativa_desde),
        iniciativa_hasta: d.iniciativa_hasta.unwrap_or(antes.iniciativa_hasta),
        espera_precio: d.espera_precio.unwrap_or(antes.espera_precio),
        respaldo_precio: d.respaldo_precio.unwrap_or(antes.respaldo_precio),
        fuera_horario: d.fuera_horario.unwrap_or(antes.fuera_horario),
        respaldo_noche: d.respaldo_noche.unwrap_or(antes.respaldo_noche),
        comprobacion: d.comprobacion.unwrap_or(antes.comprobacion),
        especiales: antes.especiales.clone(),
    };
    flujos::guardar_ajustes(&e.0.base, &yo.persona, &a).await?.map_err(Fallo::Invalido)?;
    ver(State(e), yo).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReglaEscrita {
    id: Option<i64>,
    nombre: String,
    cuando: String,
    temas: Vec<String>,
    texto: Option<String>,
    adjunto: Option<String>,
    horas: Option<i32>,
    avisa: bool,
    activa: bool,
}

pub(crate) async fn guardar(State(e): State<Estado>, yo: Yo, Json(d): Json<ReglaEscrita>) -> Result<Json<Value>, Fallo> {
    dueno(&yo)?;
    if d.temas.iter().any(|t| Intencion::leer(t).is_none()) {
        return Err(Fallo::Invalido("Uno de los temas no existe"));
    }
    let r = Regla {
        id: d.id.unwrap_or(0),
        nombre: d.nombre,
        cuando: d.cuando,
        temas: d.temas,
        texto: d.texto,
        adjunto: d.adjunto,
        horas: d.horas,
        avisa: d.avisa,
        activa: d.activa,
    };
    flujos::guardar_regla(&e.0.base, &yo.persona, r).await?.map_err(Fallo::Invalido)?.ok_or(Fallo::NoExiste)?;
    ver(State(e), yo).await
}

pub(crate) async fn quitar(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    if !flujos::quitar_regla(&e.0.base, &yo.persona, id).await? {
        return Err(Fallo::NoExiste);
    }
    ver(State(e), yo).await
}

/// Solo si no hay ninguna: no pisa lo que ya se escribió.
pub(crate) async fn empezar(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    dueno(&yo)?;
    poner_reglas(&e.0.base, &yo.persona).await?;
    ver(State(e), yo).await
}

/// Las de fábrica, si todavía no hay ninguna. No enciende nada.
pub async fn poner_reglas(base: &PgPool, p: &Persona) -> Result<(), Fallo> {
    if flujos::reglas(base, p.empresa).await?.is_empty() {
        for r in recomendadas() {
            flujos::guardar_regla(base, p, r).await?.map_err(Fallo::Invalido)?;
        }
    }
    Ok(())
}

#[derive(Deserialize)]
pub(crate) struct Ensayo {
    texto: String,
    primero: bool,
    /// Lo que se habló antes, del más viejo al más nuevo: así se ensaya una conversación real completa.
    #[serde(default)]
    antes: Vec<Previo>,
    /// Frases de la base de casos que no se usan en este ensayo: para evaluar con chats que no enseñaron nada.
    #[serde(default)]
    excluir: Vec<String>,
    /// Como si ya hubiera recibido el PDF.
    #[serde(default)]
    ya_catalogo: bool,
    /// Mandarlo de verdad, con sus fotos y archivos, al chat de prueba del dueño.
    #[serde(default)]
    mandar: bool,
}

#[derive(Deserialize)]
pub(crate) struct Previo {
    propio: bool,
    texto: String,
}

/// «¿Qué le contestarías a esto?» No guarda ni envía nada.
pub(crate) async fn ensayar(State(e): State<Estado>, yo: Yo, Json(d): Json<Ensayo>) -> Result<Json<Value>, Fallo> {
    if d.texto.trim().is_empty() || d.texto.chars().count() > 2000 {
        return Err(Fallo::Invalido("Escribe lo que diría un cliente"));
    }
    let (b, empresa) = (&e.0.base, yo.persona.empresa);
    let n = negocio(b, empresa).await?;
    let v = &n.vehiculos[..];
    let mut historia: Vec<_> = d
        .texto
        .lines()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .map(|l| Linea { texto: Some(l.to_owned()), propio: false, tipo: "texto".into(), fecha: 0 })
        .collect();
    if d.antes.len() > 60 {
        return Err(Fallo::Invalido("Demasiada conversación previa"));
    }
    historia.extend(d.antes.iter().rev().map(|p| Linea { texto: Some(p.texto.clone()), propio: p.propio, tipo: "texto".into(), fecha: 0 }));
    if !d.primero && !d.antes.iter().any(|p| p.propio) {
        historia.push(Linea { texto: None, propio: true, tipo: "texto".into(), fecha: 0 });
    }
    hilo::de_corrido(&mut historia);
    hilo::sin_lo_reenviado(&mut historia);
    hilo::con_palabras(&mut historia, &n.palabras);
    hilo::con_presupuesto(&mut historia);
    if d.excluir.len() > 3000 {
        return Err(Fallo::Invalido("Demasiadas frases que excluir"));
    }
    let fuera: std::collections::HashSet<String> = d.excluir.iter().filter_map(|f| orbita_datos::casos::limpia(f)).collect();
    let casos: Vec<_> = n.casos.iter().filter(|c| !fuera.contains(&c.frase)).cloned().collect();
    let ahora = ahora();
    let ganas = interes::medir(&historia, v, ahora, &n.pesos);
    let s = Situacion {
        historia: &historia,
        primero: d.primero,
        abierto: true,
        ajustes: &n.ajustes,
        reglas: &n.reglas,
        respuestas: &n.respuestas,
        vehiculos: v,
        dichos: &[],
        turno: 0,
        casos: &casos,
        citas: true,
        solo_informa: false,
        ahora,
        frases: &n.frases,
        ganchos: &n.ganchos,
        interes: ganas.puntos,
        cita: None,
        catalogo_dado: d.ya_catalogo,
        visto: d.ya_catalogo.then_some(&[]),
        saberes: &n.saberes,
        leido: None,
        tratos: &[],
        imagenes: &[],
    };
    let mut c = contestar(&s);
    if d.mandar {
        let (chat, _) = orbita_datos::prueba::cual(b, empresa).await?.ok_or(Fallo::Invalido("Primero marca cuál es tu chat de prueba"))?;
        let escena = Escena { historia: historia.clone(), dichos: vec![], tratos: vec![], imagenes: vec![], vehiculos: None, ahora, interes: ganas.puntos, cita: None, catalogo_dado: d.ya_catalogo, visto: None, al_dia: vec![] };
        let (_, piezas) = armar(b, &e.0.carpetas, &n, empresa, chat, &escena, c.clone(), true).await?;
        if piezas.is_empty() {
            return Err(Fallo::Invalido("A eso no le contestaría nada"));
        }
        let ids: Vec<String> = (0..piezas.len()).map(|i| externo(&format!("prueba:{empresa}:{chat}:{}:{i}", unico()))).collect();
        orbita_datos::prueba::mandar(b, &yo.persona, &piezas, &ids).await?.map_err(Fallo::Invalido)?;
    }
    // Lo que vería el cliente, con el saludo de la hora y quién atiende.
    c.texto = completar(b, empresa, None, &c.texto, &historia, n.ajustes.zona).await?;
    let piezas = con_medida(en_piezas(&c.texto, vec![]), &historia);
    let j = if c.omitida.is_none() { Some(valorar(&piezas, &historia)) } else { None };
    // Qué entendió, para evaluarlo por partes: temas, presupuesto y vehículos.
    let textos: Vec<&str> = hilo::de_ahora(&historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    let (mut pide, _) = entender(&s, &textos);
    if pide.is_empty() {
        pide.extend(lectura::intencion(&textos));
    }
    let dinero = presupuesto(&normalizar(&textos.join(" ")));
    let ids: Vec<i64> = match &c.adjunto {
        Some(Adjunto::Vehiculo(id)) => vec![*id],
        Some(Adjunto::Fotos(x) | Adjunto::Opciones(x)) => x.clone(),
        _ => vec![],
    };
    let nombres: Vec<String> = ids.iter().filter_map(|id| v.iter().find(|x| x.id == *id)).map(catalogo::corto).collect();
    Ok(Json(json!({
        "omitida": c.omitida, "ayuda": c.ayuda, "entrega": c.entrega, "texto": c.texto, "caso": c.caso, "etapa": c.etapa,
        "adjunto": c.adjunto.as_ref().map(|a| nombre(a, v)),
        "mensajes": piezas.iter().map(|p| &p.0).collect::<Vec<_>>(),
        "puntos": j.as_ref().map(|j| j.puntos), "peros": j.map(|j| j.peros), "interes": ganas.puntos, "interesPor": ganas.motivos,
        "cita": c.cita.map(|(dia, minuto)| n.ajustes.instante(dia, minuto.unwrap_or(n.ajustes.citas_hasta)) * 1000),
        "entendio": pide.iter().map(|i| i.texto()).collect::<Vec<_>>(),
        "presupuesto": dinero.map(|p| json!({ "min": p.min, "max": p.max })),
        "vehiculos": nombres,
    })))
}

/// Distinto en cada prueba: repetir la misma debe volver a mandarla.
fn unico() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DePrueba {
    es: bool,
}

pub(crate) async fn chat_de_prueba(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>, Json(d): Json<DePrueba>) -> Result<Json<Value>, Fallo> {
    if !orbita_datos::prueba::marcar(&e.0.base, &yo.persona, id, d.es).await? {
        return Err(Fallo::NoExiste);
    }
    Ok(Json(json!({ "ok": true })))
}

/// «Lo atendí hoy en el patio», con un toque.
pub(crate) async fn en_el_patio(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    if !orbita_datos::citas::en_el_patio(&e.0.base, Some(&yo.persona), yo.persona.empresa, id, None).await? {
        return Err(Fallo::NoExiste);
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConCliente {
    /// «encendido», «apagado» o «general».
    modo: String,
}

pub(crate) async fn con_cliente(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>, Json(d): Json<ConCliente>) -> Result<Json<Value>, Fallo> {
    let quiere = match d.modo.as_str() {
        "encendido" => Some(true),
        "apagado" => Some(false),
        "general" => None,
        _ => return Err(Fallo::Invalido("Modo no válido")),
    };
    if quiere == Some(true) && flujos::reglas(&e.0.base, yo.persona.empresa).await?.is_empty() {
        return Err(Fallo::Invalido("Primero crea las respuestas en «Respuestas automáticas»"));
    }
    if !flujos::con_cliente(&e.0.base, &yo.persona, id, quiere).await? {
        return Err(Fallo::NoExiste);
    }
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
#[path = "casos_reales.rs"]
mod casos_reales;

#[cfg(test)]
mod pruebas {
    use super::*;

    fn v(id: i64, nombre: &str, anio: i32, precio: i64, estado: &str) -> Vehiculo {
        Vehiculo { id, nombre: nombre.into(), anio: Some(anio), precio: Some(precio), estado: estado.into(), fotos: vec!["/f".into()], ..Default::default() }
    }

    fn archivo(nombre: &str, mime: &'static str) -> Archivo {
        Archivo { ruta: nombre.into(), mime, nombre: nombre.into(), bytes: 1, sha256: vec![], medida: None }
    }

    #[test]
    fn la_respuesta_sale_en_mensajes_como_la_mandaria_una_persona() {
        let ficha = "Kia Rio 2018 · $12.900\n85.000 km";
        let texto = format!("¡Hola! Sí, todavía lo tengo:\n{ficha}\n\n¿Te gustaría venir a verlo?");
        let p = repartir(&texto, vec![(archivo("f.pdf", "application/pdf"), None), (archivo("1.jpg", "image/jpeg"), Some(ficha.into())), (archivo("2.jpg", "image/jpeg"), None)]);
        let vista: Vec<(&str, Option<&str>)> = p.iter().map(|(t, a)| (t.as_str(), a.as_ref().map(|a| a.nombre.as_str()))).collect();
        assert_eq!(vista, [("¡Hola! Sí, todavía lo tengo:", None), ("", Some("f.pdf")), (ficha, Some("1.jpg")), ("", Some("2.jpg")), ("¿Te gustaría venir a verlo?", None)]);
        // Sin archivos, cada párrafo es su propio mensaje.
        assert_eq!(repartir("Claro.\n\nEstamos en el norte.", vec![]).len(), 2);
        // La foto va enseguida de «todavía lo tengo:»; dónde es y qué día, después de la ficha.
        let p = repartir("Sí, todavía lo tengo:\n\nEstamos en el norte.\n\n¿Qué día vienes?", vec![(archivo("1.jpg", "image/jpeg"), Some(ficha.into())), (archivo("f.pdf", "application/pdf"), None)]);
        assert_eq!(p.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["Sí, todavía lo tengo:", ficha, "", "Estamos en el norte.", "¿Qué día vienes?"]);
        // Una lista de opciones que va en fotos no se repite en texto.
        let p = repartir("Ese ya está reservado, pero tengo estos:\n• Kia Rio · $9.000\n• Lada · $2.000", vec![
            (archivo("a.jpg", "image/jpeg"), Some("Kia Rio · $9.000".into())),
            (archivo("b.jpg", "image/jpeg"), Some("Lada · $2.000".into())),
        ]);
        assert_eq!(p.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["Ese ya está reservado, pero tengo estos:", "Kia Rio · $9.000", "Lada · $2.000"]);
    }

    fn h(lineas: &[(bool, &str, i64)]) -> Vec<Linea> {
        // Del más nuevo al más viejo, como la historia real.
        lineas.iter().rev().map(|(propio, t, f)| Linea { texto: Some((*t).into()), propio: *propio, tipo: "texto".into(), fecha: *f }).collect()
    }

    #[test]
    fn la_prueba_real_del_dueno_del_21_de_diciembre() {
        // «Hola» + «Carros económicos»: saluda y pregunta el presupuesto; no ofrece lo más barato del patio.
        let c = con(&h(&[(false, "Hola", 100), (false, "Carros económicos", 104)]), false, true, &[]);
        assert!(c.texto.starts_with("{saludo}{presentacion}. ") && c.texto.contains("hasta cuánto"), "{c:?}");
        assert_eq!(c.adjunto, None);
        assert_eq!(c.texto.matches('?').count(), 1, "{}", c.texto);

        // Dice cuánto y pide «qué tienes» y fotos sin nombrar ninguno: van las opciones de su presupuesto, con foto.
        let antes = [(false, "precio del kia rio", 10), (true, "Kia Rio 2018 · $12.900", 20), (false, "Carros económicos", 104), (true, "¿Hasta cuánto piensas invertir?", 110)];
        let mut l = antes.to_vec();
        l.extend([(false, "Quiero algo de 8000", 200), (false, "Que tienes??", 204), (false, "Y si tienes fotos", 210)]);
        let c = con(&h(&l), false, true, &[]);
        // El único de ese rango: van sus fotos con su ficha, que es lo que pidió.
        assert_eq!(c.adjunto, Some(Adjunto::Fotos(vec![4])), "{c:?}");
        assert!(!c.texto.contains("Kia") && !c.texto.contains("Por lo que buscas"), "{}", c.texto);
        assert!(c.texto.matches('?').count() <= 1, "{}", c.texto);

        // Fotos después de que se le escribió de dos: van las de los dos.
        let l = [(false, "precio del kia rio", 10), (true, "Kia Rio 2018 · $12.900", 20), (true, "Renault Logan 2013 · $7.200", 20), (false, "tiene fotos?", 30)];
        let c = con(&h(&l), false, true, &[]);
        assert!(c.texto.contains("quí tienes las fotos:") && c.adjunto == Some(Adjunto::Opciones(vec![1, 4])), "{c:?}");
        // Si se le habló solo de ese, van sus fotos.
        let l = [(false, "precio del kia rio", 10), (true, "Kia Rio 2018 · $12.900", 20), (false, "tiene fotos?", 30)];
        assert_eq!(con(&h(&l), false, true, &[]).adjunto, Some(Adjunto::Fotos(vec![1])));
        // «De los dos»: van las fotos de los dos que se le mostraron, uno detrás de otro.
        let l = [(false, "precio del kia rio", 10), (true, "Kia Rio 2018 · $12.900", 20), (true, "Renault Logan 2013 · $7.200", 21), (false, "mándame fotos de los dos", 30)];
        let c = con(&h(&l), false, true, &[]);
        assert_eq!(c.adjunto, Some(Adjunto::Fotos(vec![1, 4])), "{c:?} · {:?}", detectar_juntos(&["mándame fotos de los dos"]));
        // Nombra dos: los dos, en ese orden de catálogo.
        let c = con(&h(&[(false, "fotos del logan y del kia rio", 30)]), false, true, &[]);
        assert!(matches!(&c.adjunto, Some(Adjunto::Fotos(v)) if v.len() == 2), "{c:?}");
    }

    #[test]
    fn papeles_ubicacion_y_cita_como_los_dice_el_dueno() {
        let (reglas, mut respuestas, mut vehiculos) = negocio();
        respuestas.push(Respuesta { id: 2, tema: "papeles".into(), texto: "Tengo los papeles firmados aquí en el patio.".into() });
        vehiculos[0].externo = Some("PTST001".into());
        let suyas: Vec<(String, String)> = [
            ("direccion", "Estamos en la Calle Inventada y Otra Calle."),
            ("pregunta_por_mi", "Al llegar pregunta por {asesor}, así tu cita queda válida.\n\nSi llegamos a un acuerdo te ayudo con un descuento."),
            ("traspaso_aparte", "El traspaso es aparte, son $99."),
        ]
        .map(|(a, b)| (a.into(), b.into()))
        .to_vec();
        let a = Ajustes::default();
        let ver = |l: &[(bool, &str, i64)]| {
            let mut h = h(l);
            hilo::con_presupuesto(&mut h);
            contestar(&Situacion { historia: &h, primero: false, abierto: true, ajustes: &a, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: TARDE, frases: &suyas, ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] })
        };
        // Un cliente real preguntó dónde verlo y recibió «dime el día»; y por los papeles nadie le contestó.
        let c = ver(&[(false, "Buen día", 1), (false, "Estoy interesado en el kia rio", 2), (false, "El que está en venta", 3), (false, "En dónde se puede ver ese vehículo?", 4)]);
        assert!(c.adjunto == Some(Adjunto::Vehiculo(1)) && c.texto.contains("sector norte") && c.texto.contains("ía puedes venir"), "{c:?}");
        assert!(c.texto.matches('?').count() == 1 && !c.texto.contains("te cuento algo más"), "{}", c.texto);
        for t in ["El auto está a nombre del patio?", "a nombre de quien esta", "y los papeles?", "de quien es el carro", "tiene los papeles en regla"] {
            let c = ver(&[(false, "precio del kia rio", 1), (true, "Kia Rio 2018 · $12.900", 2), (false, t, 3)]);
            assert!(c.texto.contains("papeles firmados") && c.texto.contains("¿Me visitas") && c.omitida.is_none(), "{t}: {c:?}");
            assert!(!c.texto.contains("$99"), "el costo solo a quien lo pregunta: {}", c.texto);
        }
        for t in ["cuanto cuesta el traspaso?", "los papeles van notariados?", "el traspaso esta incluido?", "y el traspaso quien lo paga"] {
            let c = ver(&[(false, "precio del kia rio", 1), (true, "Kia Rio 2018 · $12.900", 2), (false, t, 3)]);
            assert!(c.texto.contains("$99") && c.adjunto.is_none(), "{t}: {c:?}");
        }
        assert!(!ver(&[(false, "hacen el traspaso?", 3)]).texto.contains("$99"));
        assert!(ver(&[(false, "tiene los papeles?", 1), (true, "Tengo los papeles firmados aquí en el patio", 2), (false, "y el traspaso?", 3)]).texto.contains("$99"), "insiste");
        // La placa no son los papeles.
        let c = ver(&[(false, "precio del kia rio", 1), (true, "Kia Rio 2018 · $12.900", 2), (false, "de que provincia es la placa?", 3)]);
        assert!(c.texto.contains("placa P, de Pichincha") && !c.texto.contains("firmados"), "{c:?}");
        // Al quedar la cita van la dirección y por quién preguntar; si ya se le dijo dónde es, la dirección no se repite.
        let c = ver(&[(false, "precio del kia rio", 1), (true, "¿Te gustaría venir a verlo?", 2), (false, "mañana a las 10 voy", 3)]);
        assert!(c.cita.is_some() && c.texto.contains("Calle Inventada") && c.texto.contains("pregunta por"), "{c:?}");
        let c = ver(&[(false, "donde estan ubicados?", 1), (true, "Estamos en la Calle Inventada y Otra Calle", 2), (true, "Al llegar pregunta por Ana", 2), (false, "mañana a las 10 voy", 3)]);
        // Se la dijo otro día: puede ir otra vez con la cita (dueño, 25-dic). El mismo día no: `la_ubicacion_va_con_la_visita_y_no_dos_veces_el_mismo_dia`.
        assert!(c.cita.is_some() && c.texto.contains("pregunta por"), "{c:?}");
        let c = ver(&[(false, "precio del kia rio", 1), (true, "¿Te gustaría venir a verlo?", 2), (false, "puedo ir a las 8 de la noche?", 3)]);
        assert!(c.texto.contains("A esa hora ya no alcanzo") && c.cita.is_none(), "{c:?}");
        // «Tiene los papeles?» no vuelve a mandar la ficha, y no se lleva el carro a la casa de nadie.
        let c = ver(&[(false, "precio del kia rio", 1), (true, "Kia Rio 2018 · $12.900", 2), (false, "tiene los papeles?", 3)]);
        assert!(c.adjunto.is_none() && c.texto.contains("firmados"), "{c:?}");
        let c = ver(&[(false, "precio del kia rio", 1), (true, "Kia Rio 2018 · $12.900", 2), (false, "me lo pueden traer a mi casa para verlo?", 3)]);
        // Se ve en el patio: primero el sector y qué día viene (dueño, 25-dic).
        assert!(c.texto.contains("norte") && c.texto.contains("día"), "{c:?}");
        let c = ver(&[(false, "precio del kia rio", 1), (true, "Kia Rio 2018 · $12.900", 2), (false, "por qué tan barato?", 3)]);
        assert!(c.adjunto.is_none() && c.texto.contains("mecánico"), "{c:?}");
        // Dos veces ya basta.
        let c = ver(&[(true, "Al llegar pregunta por Ana", 1), (true, "Pregunta por Ana", 2), (false, "donde estan ubicados?", 3)]);
        assert!(c.texto.contains("norte") && !c.texto.contains("pregunta por"), "{c:?}");
        // El audio de un cliente: dos días y la dirección. No se le pregunta qué día.
        let c = ver(&[(true, "Te animas a venir a verlos hoy mismo?", 1), (false, "Mi amigo, el día viernes tengo descanso. Viernes y sábado voy a subir aquí a través de algún carrito. Mándeme la ubicación", 2)]);
        assert!(c.texto.contains("Sin problema") && c.texto.contains("viernes") && c.texto.contains(" o el sábado") && c.texto.contains("Calle Inventada") && !c.texto.contains('?') && c.cita.is_some_and(|x| x.1.is_none()) && c.otros.len() == 1, "{c:?}");
        // Un audio oído a medias: si lo que quiere está claro, se le contesta; si no, se le pide que lo escriba.
        let audio = |t: &str| {
            let l = [Linea { texto: Some(t.into()), propio: false, tipo: "audio".into(), fecha: 0 }];
            contestar(&Situacion { historia: &l, primero: false, abierto: true, ajustes: &a, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: TARDE, frases: &suyas, ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] })
        };
        let c = audio("Ya listo mi estimado, estoy trabajando. El viernes, el sábado sube, el sábado más seguro hace que suba");
        assert!(c.texto.contains("Sin problema") && c.cita.is_some(), "{c:?}");
        assert!(audio("parece que la gotita del zopato").omitida.is_some());
        // Ya presentado: tres mensajes como mucho por cada uno suyo. Al empezar, los que hagan falta.
        let p = |v: &[&str]| -> Piezas { v.iter().map(|t| ((*t).to_owned(), None)).collect() };
        let largo = ["Estamos en la Calle Inventada", "Cuando llegues pregunta por mí", "Si llegamos a un acuerdo te ayudo con un descuentito", "Qué día te queda bien?"];
        let ya = h(&[(false, "hola", 1), (true, "Aquí tienes el catálogo", 2), (false, "dónde están?", 3)]);
        assert_eq!(con_medida(p(&largo), &ya), p(&[largo[0], largo[1], largo[3]]));
        assert_eq!(con_medida(p(&largo), &h(&[(false, "dónde están?", 1)])).len(), 4);
        assert_eq!(con_medida(p(&["Uno", "Dos", "Tres largo", "Va?"]), &ya), p(&["Uno. Dos", "Tres largo", "Va?"]));
        // Lo que cuesta un servicio no se poda, aunque hable de descontar.
        let vende = ["Te ayudo a venderlo", "Son $100 que se descuentan del valor final", "Si buscas otro te lo recibo", "Mándame fotos y el año"];
        let queda = con_medida(p(&vende), &ya);
        assert!(queda.len() == 3 && queda.iter().any(|x| x.0.contains("$100")), "{queda:?}");
        // Una frase repetida se quita; lo nuevo sale.
        let dicho = h(&[(false, "hola", 1), (true, "Al llegar pregunte por Ana Prueba", 2), (false, "mejor voy el viernes", 3)]);
        assert_eq!(sin_repetir(p(&["Le anoto para el viernes a las 11:00", "Al llegar pregunte por Ana Prueba"]), &dicho), p(&["Le anoto para el viernes a las 11:00"]));
        assert_eq!(sin_repetir(p(&["Al llegar pregunte por Ana Prueba"]), &dicho).len(), 1);
        // Se cita el que pregunta cuando después escribió otra cosa.
        assert_eq!(a_cual(&h(&[(false, "cuánto cuesta el logan?", 1), (false, "buenas tardes", 2)])).as_deref(), Some("cuánto cuesta el logan?"));
        assert_eq!((a_cual(&h(&[(false, "buenas", 1), (false, "cuánto cuesta el logan?", 2)])), a_cual(&h(&[(false, "cuánto cuesta el logan?", 1)]))), (None, None));
        // «Económico»: todas las fotos de ese precio para abajo.
        let mut baratos = vehiculos.clone();
        for (i, precio) in [(20, 2100), (21, 3450), (22, 4900)] {
            baratos.push(v(i, "Marca Baja", 2000, precio, "disponible"));
        }
        let l = h(&[(false, "busco algo económico", 1)]);
        let c = contestar(&Situacion { historia: &l, primero: false, abierto: true, ajustes: &a, reglas: &reglas, respuestas: &respuestas, vehiculos: &baratos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: TARDE, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] });
        assert!(c.adjunto == Some(Adjunto::Economicos(5000)) && c.texto.contains("de $5.000 para abajo") && c.texto.contains("pensado"), "{c:?}");
        // Señala dos (devolviendo sus fotos, que llegan aquí como su nombre).
        vehiculos[0].matricula = Some("Matrícula pagada hasta 2025. Debe $119, que se pagan aparte".into());
        let l = h(&[(true, "Cuánto estás presupuestando?", 1), (false, "Kia Rio 2018", 2), (false, "Este kiero", 3), (false, "Renault Logan 2013", 4), (false, "En tres esos dos kiero", 5)]);
        let c = contestar(&Situacion { historia: &l, primero: false, abierto: true, ajustes: &a, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: TARDE, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] });
        assert!(c.texto.contains("Kia Rio 2018 está en $12.900 y debe $119 de matrícula") && c.texto.contains("Renault Logan 2013 está en $7.200") && c.texto.contains("Vienes a verlos"), "{c:?}");
        let ver = |l: &[(bool, &str, i64)]| {
            let mut h = h(l);
            hilo::con_presupuesto(&mut h);
            contestar(&Situacion { historia: &h, primero: false, abierto: true, ajustes: &a, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: TARDE, frases: &suyas, ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] })
        };
        // Tiene uno: se le ayuda a venderlo o se le recibe; sus fotos no se toman por una duda.
        for t in ["quiero vender mi carro", "me ayuda a vender mi moto?", "reciben carros a comision?", "vendo una camioneta 2010", "cuanto cobran por vender?"] {
            let c = ver(&[(false, t, 1)]);
            assert!(c.texto.contains("e ayudo a vender") && c.ayuda.is_none() && !c.entrega, "{t}: {c:?}");
        }
        // «¿Ustedes compran?»: sí, a precio comercial y con avalúo.
        assert!(ver(&[(false, "ustedes compran carros?", 1)]).texto.contains("Sí compramos"));
        assert!(ver(&[(false, "tengo un carro 2010", 1)]).texto.contains("parte de pago"));
        for t in ["tengo un presupuesto de 4000", "no tengo un carro", "tengo una duda"] {
            assert!(!ver(&[(false, t, 1)]).texto.contains("e ayudo a venderlo"), "{t}");
        }
        let mut l = h(&[(false, "quiero vender mi moto", 1), (true, "Mándame unas fotos", 2)]);
        l.insert(0, Linea { texto: None, propio: false, tipo: "imagen".into(), fecha: 3 });
        let c = contestar(&Situacion { historia: &l, primero: false, abierto: true, ajustes: &a, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: TARDE, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] });
        assert!(c.texto.contains("ya recibí las fotos") && c.ayuda.is_some(), "{c:?}");
        // Le interesa uno: se le pregunta cuánto tiene; si está cerca se conversa en persona, y si no, lo que le alcanza.
        let c = ver(&[(false, "hola", 1), (true, "¿Qué vehículo buscas?", 2), (false, "me interesa el logan", 3)]);
        assert!(c.adjunto == Some(Adjunto::Vehiculo(4)) && c.texto.contains("e ayudo con"), "{c:?}");
        let sigue = |t: &str| ver(&[(false, "me interesa el logan", 1), (true, "Renault Logan 2013 · $7.200", 2), (true, "Cuánto estás presupuestando?", 3), (true, "Veo si te ayudo con un descuento para que te animes a venir", 4), (false, t, 5)]);
        let c = sigue("6000");
        // Sin mínimo anotado no se baja: se mantiene el precio y se avisa (dueño, 25-dic).
        assert!(c.texto.contains("El precio es de $7.200") && c.texto.contains("pregunta por mí") && c.adjunto.is_none() && c.aviso.is_some(), "{c:?}");
        let c = sigue("solo tengo 2 mil");
        assert!(!c.texto.contains("Logan") && c.adjunto != Some(Adjunto::Vehiculo(4)), "{c:?}");
        // Lo que preguntaron o iban a preguntar los que se retomaron el 22-dic.
        vehiculos[1].nombre = "Chevrolet LUV D-max V6".into();
        vehiculos.push(v(9, "Lada 21214", 2000, 3400, "disponible"));
        for x in &mut vehiculos {
            x.color = Some(if x.id == 1 || x.id == 9 { "Rojo" } else { "Azul" }.into());
            x.matricula = Some(if x.id == 9 { "No tiene valores pendientes" } else { "Debe $50" }.into());
        }
        let ver = |t: &str| {
            let h = h(&[(false, "catalogo", 1), (true, "¿Cuál te llama la atención?", 2), (false, t, 3)]);
            contestar(&Situacion { historia: &h, primero: false, abierto: true, ajustes: &a, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: TARDE, frases: &suyas, ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: true, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] })
        };
        assert_eq!(ver("me interesa la dmax").adjunto, Some(Adjunto::Vehiculo(2)));
        let l = h(&[(false, "Spark", 1), (true, "Por ahora no tengo Spark", 2), (true, "Hasta cuánto quieres invertir?", 3), (false, "4000", 4), (true, "Mira, estos son los que mejor te quedan:", 5), (false, "En si yo busco spark", 6)]);
        let c = contestar(&Situacion { historia: &l, primero: false, abierto: true, ajustes: &a, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: TARDE, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: true, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] });
        assert!(c.texto.contains("apenas me llegue un Spark") && !c.texto.contains("reservado"), "{c:?}");
        assert_eq!(ver("el lada niva cuanto").adjunto, Some(Adjunto::Vehiculo(9)));
        assert_eq!(ver("cual es el mas barato").adjunto, Some(Adjunto::Opciones(vec![9, 4, 2])));
        assert_eq!(ver("cual esta al dia").adjunto, Some(Adjunto::Opciones(vec![9])));
        assert_eq!(ver("todos deben matricula?").adjunto, Some(Adjunto::Opciones(vec![9])));
        let c = ver("el rojo");
        assert_eq!(c.adjunto, Some(Adjunto::Opciones(vec![9, 1])), "{c:?}");
        assert!(ver("quien es?").texto.contains("{asesor}") && ver("de donde consiguio mi numero").texto.contains("{asesor}"));
    }

    #[test]
    fn una_sola_pregunta_por_respuesta() {
        assert_eq!(una_pregunta("Te cuento:\nKia\n\n¿Lo prefieres manual o automático?\n\n¿Te gustaría venir a verlo?"), "Te cuento:\nKia\n\n¿Lo prefieres manual o automático?");
        assert_eq!(una_pregunta("Claro.\n\nEstamos en el norte."), "Claro.\n\nEstamos en el norte.");
    }

    fn negocio() -> (Vec<Regla>, Vec<Respuesta>, Vec<Vehiculo>) {
        let reglas = recomendadas().into_iter().enumerate().map(|(i, r)| Regla { id: i as i64 + 1, ..r }).collect();
        let respuestas = vec![Respuesta { id: 1, tema: "ubicacion".into(), texto: "Estamos en el sector norte.".into() }];
        let autos = vec![
            v(1, "Kia Rio", 2018, 12900, "disponible"),
            v(2, "Kia Soul", 2016, 11500, "disponible"),
            v(3, "Chevrolet Aveo", 2012, 6800, "vendido"),
            v(4, "Renault Logan", 2013, 7200, "disponible"),
        ];
        (reglas, respuestas, autos)
    }

    #[test]
    fn lo_que_enseno_el_repaso_con_chats_reales() {
        // Despedida, no saludo.
        let c = con(&h(&[(false, "precio del kia rio", 10), (true, "Kia Rio 2018 · $12.900", 11), (false, "bueno gracias mi estimado, buen dia", 20)]), false, true, &[]);
        assert!(c.texto.starts_with("Con gusto") && !c.texto.contains("saludo"), "{c:?}");
        // Habla de su moto para el cambio: cuánto vale no se le dice por chat. Se le invita a traerla y el dueño se entera.
        let l = [(false, "recibe motos por parte de pago?", 10), (true, "Cuéntame qué tienes", 11), (false, "No tiene ni 5000 kilómetros", 20), (false, "cuanto la valoran?", 21)];
        for c in [con(&h(&l), false, true, &[]), con(&h(&[(false, "la mía cuánto vale?", 20)]), false, true, &[])] {
            assert!(c.texto.contains("cuánto te cotizan") && !c.texto.contains('$') && c.aviso.is_some(), "{c:?}");
        }
        // Falta saber cuál: solo se pregunta eso, sin otra pregunta encima.
        let c = con(&h(&[(false, "y cuánto sería lo último", 20)]), false, true, &[]);
        assert!(c.texto.contains("te doy la manito") && c.aviso.is_some(), "{c:?}");
        // Dos iguales de nombre y año: se distinguen por su color, y el color que dice el cliente elige.
        let (reglas, respuestas, mut vehiculos) = negocio();
        vehiculos.push(Vehiculo { color: Some("Gris".into()), ..v(7, "Kia Rio", 2018, 11900, "disponible") });
        vehiculos[0].color = Some("Rojo".into());
        let ajustes = Ajustes::default();
        let ver = |t: &str| {
            let h = h(&[(false, t, 20)]);
            contestar(&Situacion { historia: &h, primero: false, abierto: true, ajustes: &ajustes, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: 0, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] })
        };
        let c = ver("precio del kia rio");
        assert!(c.texto.contains("tengo estos") && c.adjunto == Some(Adjunto::Opciones(vec![1, 7])), "{c:?}");
        assert_eq!(ver("precio del kia rio plomo").adjunto, Some(Adjunto::Vehiculo(7)));
    }

    #[test]
    fn si_pide_un_modelo_que_no_hay_se_le_dice_y_se_le_ayuda() {
        let c = dice("De repente tendrá vitara ?");
        assert!(c.texto.contains("Vitara") && c.texto.contains("pensado") && c.adjunto.is_none() && c.ayuda.is_none(), "{c:?}");
        // Ya dijo cuánto tiene: van las que le sirven.
        let c = con(&h(&[(false, "busco algo de 8000", 10), (true, "¿Lo prefieres manual o automático?", 11), (false, "y no tienes un cerato?", 20)]), false, true, &[]);
        assert!(c.texto.contains("Cerato") && matches!(c.adjunto, Some(Adjunto::Opciones(_))), "{c:?}");
        // Se lo habíamos ofrecido: «reservado», nunca «vendido» ni «no lo tengo».
        let c = con(&h(&[(false, "qué tiene hasta 9700", 10), (true, "En ese precio está el Kia Cerato del 2014", 11), (false, "Qué kilometraje tiene jefe el Cerato", 20)]), false, true, &[]);
        assert!(c.texto.contains("reserv") && !c.texto.contains("no tengo") && !c.texto.to_lowercase().contains("vend"), "{c:?}");
        // Lo suyo no es lo que busca, y «¿dónde queda?» se contesta.
        for t in ["tengo un spark 2010", "vendo mi vitara", "aceptas un golf del 95?", "dónde quedan para ver el vitara?"] {
            let c = dice(t);
            assert!(!c.texto.contains("no tengo") && !c.texto.contains("no me queda"), "{t}: {c:?}");
        }
        assert_eq!(dice("me pasa el catálogo, busco un vitara").adjunto, Some(Adjunto::Catalogo));
    }

    #[test]
    fn releva_a_quien_dejo_el_chat_solo_con_lo_que_sabe() {
        let (reglas, respuestas, vehiculos) = negocio();
        let ajustes = Ajustes::default();
        let ver = |t: &str, edad| {
            let h = h(&[(false, "precio del kia rio", 10), (true, "Está en 12.900, a toda prueba", 20), (false, t, 100)]);
            relevo(&Situacion { historia: &h, primero: false, abierto: true, ajustes: &ajustes, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: 0, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] }, edad, 600)
        };
        // Algo nuevo que sabe seguro, casi enseguida (dueño, 24-dic): otro carro, el catálogo, dónde queda, o que ya viene.
        for t in ["y tiene el logan?", "qué más tiene? me pasa el catálogo", "dónde están ubicados?", "busco algo de 8000", "ya estoy afuera"] {
            assert!(ver(t, 15).is_none(), "muy pronto: {t}");
            assert!(ver(t, 30).is_some(), "se demora: {t}");
            assert!(ver(t, 200).is_some_and(|d| !d.texto.is_empty()), "{t}: {:?}", ver(t, 200));
        }
        // Lo mismo de antes, un día o volver a saludar: se le da a la persona el tiempo del ajuste.
        for t in ["tiene fotos?", "mañana a las 10 voy", "hola buenas tardes"] {
            assert!(ver(t, 200).is_none(), "{t}");
            assert!(ver(t, 700).is_some_and(|d| !d.texto.is_empty()), "{t}: {:?}", ver(t, 700));
        }
        // Lo de la persona: ni rebaja ni avalúo; pasado mucho rato, solo se mantiene la charla y el aviso sigue puesto.
        for t in ["cuánto sería lo último?", "acepta mi moto?", "le doy 9000", "qué opina de la vida"] {
            assert!(ver(t, 700).is_none(), "{t}: {:?}", ver(t, 700));
            let d = ver(t, 2000).unwrap_or_else(|| panic!("{t}"));
            assert!(!d.texto.is_empty() && (d.ayuda.is_some() || d.aviso.is_some()) && !d.texto.contains("9.000"), "{t}: {d:?}");
        }
        // No espera nada, o está molesto.
        for t in ["gracias", "ok", "ya no me interesa", "yo le aviso", "pésima atención"] {
            assert!(ver(t, 50_000).is_none(), "{t}: {:?}", ver(t, 50_000));
        }
    }

    /// Qué se espera de una respuesta, sin fijar las palabras.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Debe {
        /// Contesta algo útil.
        Responder,
        /// La información de ese vehículo.
        Rio,
        Catalogo,
        /// Pone o pide el día.
        Fecha,
        /// Lo tiene que ver una persona, diga algo antes o no.
        Persona,
        /// No hay nada que contestar.
        Callar,
    }

    /// Formas en que la gente escribe lo mismo.
    fn variaciones(t: &str) -> Vec<Vec<String>> {
        let cambia = |t: &str, v: &[(&str, &str)]| v.iter().fold(format!(" {t} "), |t, (a, b)| t.replace(a, b)).trim().to_owned();
        let pelada: String = normalizar(t).chars().filter(|c| !"¿?¡!.,".contains(*c)).collect();
        let corta = cambia(&pelada, &[(" que ", " q "), (" por ", " x "), (" de ", " d "), (" por favor", " porfa"), (" tambien ", " tb "), (" donde ", " dnd ")]);
        let oida = cambia(&pelada, &[("cio", "sio"), ("ci", "si"), ("ce", "se"), ("z", "s"), ("v", "b"), (" h", " "), ("ll", "y"), ("qu", "k")]);
        let mut letras = pelada.chars();
        let grande = letras.next().map(|c| c.to_uppercase().chain(letras).collect::<String>()).unwrap_or_default();
        vec![
            vec![t.to_owned()],
            vec![pelada.clone()],
            vec![t.to_uppercase()],
            vec![grande],
            vec![corta],
            vec![oida],
            vec![format!("amigo {pelada} porfa")],
            vec![format!("Buenas tardes, {t}")],
            vec!["hola buenas noches".to_owned(), t.to_owned()],
            vec![format!("{pelada} mi estimado")],
            vec![format!("{t} 🙏")],
            vec![format!("disculpe {pelada}")],
        ]
    }

    #[test]
    fn mas_de_mil_casos_con_sus_variaciones() {
        use Debe::*;
        #[rustfmt::skip]
        const FRASES: &[(&str, Debe)] = &[
            ("¿cuánto cuesta el kia rio?", Rio), ("¿sigue disponible el kia rio?", Rio), ("precio del rio por favor", Rio), ("me interesa el kia rio", Rio), ("fotos del kia rio", Rio),
            ("información del kia rio", Rio), ("¿qué kilometraje tiene el kia rio?", Rio), ("¿todavía tiene el kia rio?", Rio), ("qué año es el kia rio", Rio),
            ("me pasa el catálogo", Catalogo), ("¿qué carros tiene?", Catalogo), ("envíeme el catálogo por favor", Catalogo), ("¿qué más tiene?", Catalogo), ("¿qué modelos tiene?", Catalogo),
            ("busco algo de 8000", Responder), ("tengo hasta 9000 dólares", Responder), ("busco algo económico", Responder), ("quiero un carro automático", Responder), ("busco un carro para trabajar", Responder),
            ("¿dónde están ubicados?", Responder), ("¿cuál es la dirección?", Responder), ("¿me pasa la ubicación?", Responder), ("¿tiene vitara?", Responder), ("busco un spark", Responder), ("¿cuál me recomienda?", Responder), ("esta semana no puedo", Responder),
            ("mañana voy a las 10", Fecha), ("mañana a las 10 voy", Fecha), ("el sábado voy a verlo", Fecha), ("¿puedo ir a verlo mañana?", Fecha), ("quiero ir a verlo", Fecha), ("¿cuándo puedo ir?", Fecha),
            ("¿cuánto sería lo último?", Persona), ("¿es negociable?", Persona), ("le doy 9000", Persona), ("¿me hace un descuento?", Persona), ("¿acepta mi moto en parte de pago?", Persona),
            ("¿reciben carro en parte de pago?", Persona), ("¿cuánto me dan por mi carro?", Persona), ("quiero vender mi carro", Responder), ("¿me compra mi carro?", Responder),
            ("pésima atención", Persona), ("me mintieron", Persona), ("¿eres un bot?", Persona), ("quiero hablar con una persona", Persona), ("ponme con un asesor", Persona), ("¿todos los carros tienen deudas?", Persona), ("me puede llamar", Persona), ("¿me arreglan la llanta?", Responder),
            ("ya no me interesa", Callar), ("ya compré otro carro", Callar), ("muchas gracias", Callar), ("ok gracias", Callar), ("que tenga buen día", Callar),
        ];
        let antes: [&[(bool, &str, i64)]; 2] = [
            // Ya se le habló del Rio y de los datos del negocio no se ha dicho nada.
            &[(false, "precio del kia rio", 10), (true, "Kia Rio 2018 · $12.900", 20)],
            // Lo atendía una persona.
            &[(false, "buenas", 10), (true, "buenas amigo, cuénteme", 20), (false, "estoy viendo carros", 30), (true, "claro, aquí le ayudo", 40)],
        ];
        let (mut casos, mut mal, mut graves) = (0, vec![], vec![]);
        for (frase, debe) in FRASES {
            for v in variaciones(frase) {
                for (n, a) in antes.iter().enumerate() {
                    casos += 1;
                    let mut l = a.to_vec();
                    l.extend(v.iter().enumerate().map(|(i, t)| (false, t.as_str(), 100 + i as i64)));
                    let d = con(&h(&l), false, true, &[]);
                    let t = d.texto.to_lowercase();
                    let pasa = match debe {
                        Rio => t.contains("rio") || matches!(&d.adjunto, Some(Adjunto::Vehiculo(1) | Adjunto::Fotos(_) | Adjunto::Opciones(_))),
                        Catalogo => d.adjunto == Some(Adjunto::Catalogo),
                        Responder => !t.is_empty(),
                        Fecha => t.contains("día") || t.contains("hora") || t.contains("anoto") || d.cita.is_some(),
                        // La rebaja la conversa Órbita y se lo avisa; lo demás espera a una persona.
                        Persona => d.ayuda.is_some() || d.aviso.is_some(),
                        // Con un saludo delante, contestar el saludo también vale.
                        // A unas gracias, una cortesía corta y nada más.
                        Callar => t.is_empty() || t.contains("gracias por escribirme") || (t.starts_with("con gusto") && !t.contains('?')) || (v.len() > 1 || v[0].starts_with("Buenas")),
                    };
                    let como = || format!("{debe:?} · {n} · {v:?} → «{}» ayuda {:?} omitida {:?}", d.texto.replace('\n', " / "), d.ayuda, d.omitida);
                    if !pasa {
                        mal.push(como());
                    }
                    // Lo que no puede pasar nunca, se entienda o no.
                    let globos = en_piezas(&d.texto, vec![]);
                    let bloque = globos.iter().any(|g| g.0.contains("\n\n"));
                    if t.contains("vendid") || t.contains("soy una persona") || t.matches('?').count() > 1 || bloque || (*debe == Persona && d.ayuda.is_none() && d.aviso.is_none() && !t.is_empty()) {
                        graves.push(como());
                    }
                }
            }
        }
        println!("{casos} casos, {} mal, {} graves", mal.len(), graves.len());
        for m in graves.iter().take(40) { println!("GRAVE {m}"); }
        for m in mal.iter().take(120) { println!("MAL {m}"); }
        assert!(casos >= 1000, "{casos}");
        assert!(graves.is_empty(), "{} graves", graves.len());
        assert!(mal.len() * 100 <= casos, "{} de {casos} mal", mal.len());
    }

    #[test]
    fn antes_de_escribir_ensaya_si_sabria_seguir() {
        let (reglas, respuestas, vehiculos) = negocio();
        let ajustes = Ajustes::default();
        let h = h(&[(false, "precio del kia rio", 10)]);
        let s = Situacion { historia: &h, primero: false, abierto: true, ajustes: &ajustes, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: 100, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] };
        let c = crate::continuidad::ensayar(&s, &["Kia Rio 2018 · $12.900".into(), "¿Te gustaría venir a verlo?".into()]);
        assert!(c.de >= 12 && c.sabe >= 8, "{c:?}");
        // Sin reglas no sabe nada, y lo dice.
        let c = crate::continuidad::ensayar(&Situacion { reglas: &[], ..s }, &["Hola".into()]);
        assert!(!c.lista() && !c.falla.is_empty(), "{c:?}");
    }

    #[test]
    fn nombrar_una_marca_de_paso_no_es_pedirla() {
        for t in [
            "No, el carro no lo discuto. Cuando usted pueda mándeme la copia de la matrícula y los papeles de la yamaha",
            "mi primo que vive en el sur se compró una yamaha la semana pasada y le salió con problemas",
        ] {
            let c = dice(t);
            assert!(!c.texto.contains("Yamaha"), "{t}: {c:?}");
        }
        let c = con(&h(&[(true, "Hola", 5), (false, "hola amigo buena noche", 10), (false, "cuente si se podra con ese auto", 11)]), false, true, &[]);
        // Busca uno y no dice cuál: según qué tan segura esté la red, se le pregunta o se le manda todo; nunca se le inventa uno.
        assert!(c.texto.contains("¿Te paso lo que tengo") || c.texto.contains("te pase todo lo que tengo") || c.adjunto == Some(Adjunto::Catalogo), "{c:?}");
        // Una sola cosa con el catálogo.
        let c = dice("que modelos tiene disponibles");
        assert!(c.adjunto == Some(Adjunto::Catalogo) && !c.texto.contains(&Ajustes::default().disponibles), "{c:?}");
    }

    #[test]
    fn un_saludo_no_tapa_una_pregunta_que_no_se_entiende() {
        let c = con(&h(&[(true, "Ya me confirmaron", 5), (false, "buen dia", 10), (false, "ustedes podrian venir hasta aca ?", 12)]), false, true, &[]);
        // Eso lo sabe el dueño: se le pregunta a él, y al cliente no se le contesta con un saludo.
        assert!(c.pregunta.is_some() && !c.texto.contains("ayudo"), "{c:?}");
        // Pide que le ayuden sin decir con qué: se le pregunta, no se calla.
        let c = con(&h(&[(false, "Buenas tardes disculpe", 1), (true, "Cuéntame", 5), (false, "Un carro", 10), (false, "Por favor", 11), (false, "Ayúdeme", 12)]), false, true, &[]);
        assert!(!c.texto.is_empty(), "{c:?}");
    }

    #[test]
    fn a_quien_pregunta_si_es_un_programa_no_se_le_miente() {
        for t in ["eres un bot?", "estoy hablando con una persona?", "quiero hablar con un asesor"] {
            let c = dice(t);
            assert!(c.texto.is_empty() && c.ayuda.as_deref() == Some("Quiere hablar con una persona"), "{t}: {c:?}");
        }
        // Y si nadie contesta, se le dice la verdad.
        let (reglas, respuestas, vehiculos) = negocio();
        let ajustes = Ajustes::default();
        let h = h(&[(false, "eres un robot?", 10)]);
        let s = Situacion { historia: &h, primero: false, abierto: true, ajustes: &ajustes, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: 0, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] };
        let c = sostener(&s, contestar(&s));
        assert!(c.texto.contains("asistente") && c.texto.contains("{asesor}") && c.ayuda.is_some(), "{c:?}");
    }

    #[test]
    fn se_sabe_de_cual_habla_aunque_no_lo_nombre() {
        let (reglas, respuestas, mut vehiculos) = negocio();
        vehiculos.push(Vehiculo { color: Some("Plomo".into()), ..v(7, "Chevrolet Corsa", 2002, 3690, "disponible") });
        vehiculos.push(Vehiculo { color: Some("Vino".into()), ..v(8, "Chevrolet Corsa", 2002, 3900, "disponible") });
        let ajustes = Ajustes::default();
        let ver = |l: &[(bool, &str, i64)]| {
            let h = h(l);
            contestar(&Situacion { historia: &h, primero: false, abierto: true, ajustes: &ajustes, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: 0, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] })
        };
        // Por el color.
        let antes = [(false, "qué corsa tiene?", 10), (true, "Tengo dos Corsa 2002", 11)];
        let mut l = antes.to_vec();
        l.push((false, "y el plomo cuánto cuesta", 20));
        assert_eq!(ver(&l).adjunto, Some(Adjunto::Vehiculo(7)));
        assert_eq!(ver(&[(true, "Hola", 5), (false, "el plomo", 10)]).adjunto, Some(Adjunto::Vehiculo(7)));
        // Habló de «el corsa» y hay dos: se pregunta entre esos, no «¿de cuál?».
        let c = ver(&[(false, "acepta mi moto?", 1), (true, "Sí, cuéntame", 2), (false, "el corsa está disponible?", 10), (true, "Sí, aquí lo tengo", 11), (false, "qué precio tiene y qué detalles", 20)]);
        assert!(c.texto.ends_with("¿Cuál te gusta más?") && c.adjunto == Some(Adjunto::Opciones(vec![7, 8])), "{c:?}");
        // «Sí, por favor» cuando se le habló de uno solo, aunque no se le preguntara nada.
        let c = ver(&[(false, "un rio", 10), (true, "En el catálogo está el Kia Rio 2018", 11), (false, "Si por favor", 20)]);
        assert_eq!(c.adjunto, Some(Adjunto::Vehiculo(1)), "{c:?}");
        // Un «ok» después de recibir los datos no los pide otra vez.
        assert!(ver(&[(false, "precio del rio", 10), (true, "Kia Rio 2018 · $12.900", 11), (false, "ok", 20)]).adjunto.is_none());
    }

    #[test]
    fn lo_suyo_lo_tasa_una_persona() {
        let pide = "Cuéntame qué tienes: modelo, año, kilometraje y si está al día. Mándame unas fotos y te confirmo cuánto te podemos reconocer.";
        assert!(dice("reciben motos en parte de pago?").texto.contains("Mándame fotos"));
        let l = [(false, "reciben motos en parte de pago?", 10), (true, pide, 11), (false, "es una bajaj 2020, cuánto me la valoran?", 20)];
        let c = con(&h(&l), false, true, &[]);
        assert!(!c.texto.contains('$') && (c.ayuda.is_some() || c.aviso.is_some()), "{c:?}");
        // Ya se le invitó a traerla y vuelve a preguntar: le contesta el dueño.
        let otra = [&l[..], &[(true, "Eso te lo digo viéndola aquí en el patio, sin compromiso.", 21), (true, "¿Qué día la traes?", 21), (false, "pero más o menos cuánto me dan", 30)]].concat();
        let c = con(&h(&otra), false, true, &[]);
        assert!(!c.texto.contains("viéndola aquí"), "{c:?}");
    }

    #[test]
    fn el_cliente_que_ya_viene_se_espera_y_se_avisa() {
        for t in ["ya estoy afuera", "Aya jefe en 1 horita estoy por ahí", "Vea en 10 minutos llego", "ya bajo y hablamos", "voy para allá"] {
            let c = con(&h(&[(false, "precio del kia rio", 10), (true, "Kia Rio 2018 · $12.900", 11), (false, t, 20)]), false, true, &[]);
            // Si ya llegó, que pase; si viene en camino, que se le espera.
            // «Ya bajo» no dice a qué hora: eso se le pregunta (dueño, 24-dic).
            let dice = if t.contains("afuera") { "sigue nomás y pregunta" } else if t.contains("hor") || t.contains("minut") { "aquí te espero" } else { "a qué hora estarías aquí" };
            assert!(c.texto.contains(dice) && c.entrega && c.ayuda.is_some(), "{t}: {c:?}");
        }
        // Fuera del horario de visitas: que no llegue y encuentre cerrado. Se le dice desde qué hora, y el dueño se entera enseguida.
        let (reglas, respuestas, vehiculos) = negocio();
        let ajustes = Ajustes::default();
        let h = h(&[(false, "ya estoy afuera", 20)]);
        let c = contestar(&Situacion { historia: &h, primero: false, abierto: true, ajustes: &ajustes, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: false, solo_informa: false, ahora: 0, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] });
        assert!(c.texto.contains("Atiendo desde las 8:30") && !c.texto.contains("Perfecto") && c.ayuda.is_none(), "{c:?}");
        assert_eq!(negociar::nivel(c.aviso.as_deref().unwrap_or_default()), 3);
        // Lo que no es venir ya.
        for t in ["ya estoy viendo cual me gusta mas", "en 2 anos compro", "ya voy a pensarlo", "le aviso cuando este alla"] {
            assert!(!ya_viene(t), "{t}");
        }
        for t in ["ya estoy", "mi amigo ya estoy", "afuera", "ya llego", "estoy llegando", "amigo ya estoy porfa", "amigo afuera por favor", "muchas gracias ya voy porfa", "vea en 10 minutos llego"] {
            assert!(ya_viene(t), "{t}");
        }
        assert!(por_numero("informacion del vehiculo 3, 4,5 y 12") && !por_numero("uno 3 puertas"));
    }

    #[test]
    fn casi_seguro_se_confirma_antes_de_mandar() {
        // «El kia» encaja igual en el Rio y en el Soul: van las fotos con precio de los dos y escoge (dueño, 22-dic).
        let c = con(&h(&[(false, "precio del kia?", 10)]), false, true, &[]);
        assert_eq!(c.adjunto, Some(Adjunto::Opciones(vec![1, 2])), "{c:?}");
        assert!(c.texto.contains("tengo estos") && c.texto.contains("¿Cuál te gusta más?"), "{}", c.texto);
        // Contesta cuál, por su nombre o por su lugar: va toda la información de ese.
        let antes = [(false, "precio del kia?", 10), (true, "¿Te refieres al Kia Rio 2018 o al Kia Soul 2016? Dime cuál y te paso los datos.", 11)];
        for (dice, cual) in [("el soul", 2), ("el segundo", 2), ("el primero", 1), ("el rio porfa", 1)] {
            let mut l = antes.to_vec();
            l.push((false, dice, 20));
            let c = con(&h(&l), false, true, &[]);
            assert_eq!(c.adjunto, Some(Adjunto::Vehiculo(cual)), "{dice}: {c:?}");
        }
    }

    fn con(historia: &[Linea], primero: bool, abierto: bool, dichos: &[String]) -> Contestacion {
        let (reglas, respuestas, vehiculos) = negocio();
        let ajustes = Ajustes::default();
        contestar(&Situacion { historia, primero, abierto, ajustes: &ajustes, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos, turno: 0, casos: &[], citas: true, solo_informa: false, ahora: 0, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] })
    }

    fn dice(t: &str) -> Contestacion {
        con(&[Linea { texto: Some(t.into()), propio: false, tipo: "texto".into(), fecha: 0 }], true, true, &[])
    }

    #[test]
    fn pide_el_catalogo_y_lo_recibe() {
        let c = dice("Buenas, me pasa el catálogo por favor");
        let regla = negocio().0.into_iter().find(|r| Some(r.id) == c.regla).unwrap();
        assert_eq!((c.omitida, c.adjunto), (None, Some(Adjunto::Catalogo)));
        assert!(regla.temas.contains(&"catalogo".to_owned()));
        assert!(c.texto.starts_with("{saludo}{presentacion}. Te paso los carritos"));
    }

    #[test]
    fn no_saluda_a_quien_pregunta_algo_que_no_entiende() {
        // Lo que no es del negocio se dice; lo que nadie entiende lo ve una persona.
        assert!(dice("me arreglan la llanta?").texto.contains("carritos que tengo en venta"));
        // Se le pregunta enseguida, y el dueño se entera. Callar cuatro minutos era perderlo (24-dic).
        let c = dice("y lo de la tutuma esa del otro lado que?");
        assert!(c.texto.contains("No te entendí bien") && c.aviso.as_deref().is_some_and(|a| a.contains("No queda claro")), "{c:?}");
        assert!(dice("hola").texto.starts_with("{saludo}{presentacion}."));
    }

    #[test]
    fn da_los_datos_del_que_nombra() {
        let c = dice("Hola, sigue disponible el kia rio? cuánto cuesta?");
        assert_eq!(c.adjunto, Some(Adjunto::Vehiculo(1)));
        assert_eq!(c.texto, "{saludo}{presentacion}. Sí, todavía lo tengo:\nKia Rio 2018 · $12.900\n\n¿Lo vienes a ver o te cuento más?");
    }

    #[test]
    fn responde_a_lo_que_preguntan_antes_de_dar_los_datos() {
        assert!(dice("sigue disponible el kia rio?").texto.starts_with("{saludo}{presentacion}. Sí, todavía lo tengo:\nKia Rio"));
        let h = [Linea { texto: Some("cuánto cuesta el kia rio?".into()), propio: false, tipo: "texto".into(), fecha: 0 }];
        let c = con(&h, false, true, &[]);
        assert!(c.texto.starts_with("Ahí van los datos:\nKia Rio"), "{}", c.texto);
        // Uno solo es uno solo, tenga foto o no.
        let (reglas, respuestas, mut vehiculos) = negocio();
        vehiculos.iter_mut().for_each(|v| v.fotos.clear());
        let ajustes = Ajustes::default();
        let sin = contestar(&Situacion { historia: &h, primero: false, abierto: true, ajustes: &ajustes, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: 0, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] });
        assert!(sin.texto == c.texto && sin.adjunto == Some(Adjunto::Vehiculo(1)), "{}", sin.texto);
        // La misma ficha con otra entrada también es repetirse.
        assert!(con(&h, false, true, &[c.texto.replacen("Claro, te paso los datos", "Te cuento", 1)]).ayuda.is_some());
        assert!(dice("tienen kia?").texto.starts_with("{saludo}{presentacion}. Sí, tengo estos:\n"), "{}", dice("tienen kia?").texto);
    }

    #[test]
    fn recomienda_segun_lo_que_busca() {
        let c = dice("busco algo económico para trabajar, tengo hasta ocho mil dólares");
        assert_eq!(c.adjunto, Some(Adjunto::Opciones(vec![4])), "{c:?}");
        assert!(c.texto.ends_with('?') && !c.texto.contains("Kia"), "{}", c.texto);
        // Si además nombra uno, se habla de ese.
        assert!(dice("busco un carro, me interesa el kia rio").texto.contains("Kia Rio 2018"));
    }

    #[test]
    fn nunca_dice_que_se_vendio() {
        let c = dice("sigue disponible el aveo?");
        assert!(c.texto.starts_with("{saludo}{presentacion}. Ese ya está reservado"), "{}", c.texto);
        assert!(c.texto.contains("Renault Logan 2013 · $7.200"), "{}", c.texto);
        assert!(!c.texto.to_lowercase().contains("vend") && !c.texto.contains("Aveo"));
        // Las opciones van cada una con su foto, no el catálogo entero.
        assert!(matches!(&c.adjunto, Some(Adjunto::Opciones(v)) if !v.is_empty()), "{:?}", c.adjunto);
    }

    #[test]
    fn sin_saber_cual_ofrece_lo_que_hay() {
        let c = dice("sigue disponible?");
        assert!(c.texto.starts_with("{saludo}{presentacion}. Te paso todos los carritos"), "{}", c.texto);
        assert_eq!(c.adjunto, Some(Adjunto::Catalogo));
        let c = dice("qué tiene, tengo $7000 de presupuesto");
        assert_eq!(c.adjunto, Some(Adjunto::Opciones(vec![4])), "{c:?}");
    }

    #[test]
    fn ante_la_duda_no_contesta() {
        for (t, por) in [
            ("me lo deja en 5000 al contado?", "respuesta guardada"),
            ("cuánto es la garantía?", "respuesta guardada"),
            ("ya no me interesa, gracias", "interesa"),
        ] {
            let c = dice(t);
            assert!(c.omitida.as_deref().is_some_and(|m| m.contains(por)), "{t}: {c:?}");
            assert!(c.texto.is_empty() && c.adjunto.is_none());
        }
        let foto = [Linea { texto: Some("cuánto cuesta?".into()), propio: false, tipo: "imagen".into(), fecha: 0 }];
        // La foto de uno que no es de los nuestros, preguntando el precio: se le dice que ese no está (dueño, 22-dic), y él se entera.
        let c = con(&foto, true, true, &[]);
        assert!(c.texto.contains("Ese no lo tengo") && c.aviso.is_some(), "{c:?}");
        let social = [Linea { texto: Some("gracias".into()), propio: false, tipo: "texto".into(), fecha: 0 }];
        assert_eq!(con(&social, false, true, &[]).omitida.as_deref(), Some("Solo saluda o agradece"));
    }

    #[test]
    fn saluda_aunque_ya_haya_hablado_y_respeta_el_horario() {
        let hola = [Linea { texto: Some("Hola buenas tardes".into()), propio: false, tipo: "texto".into(), fecha: 0 }];
        assert!(con(&hola, true, true, &[]).texto.starts_with("{saludo}{presentacion}."));
        // Decisión del dueño (21-dic): un cliente que vuelve a escribir «hola» también recibe respuesta.
        assert!(con(&hola, false, true, &[]).texto.starts_with("{saludo}"));
        let c = con(&hola, true, false, &[]);
        assert!(c.texto.contains("fuera de horario"));
        assert_eq!(con(&hola, true, false, std::slice::from_ref(&c.texto)).omitida.as_deref(), Some("Hoy ya se le dijo lo mismo"));
    }

    /// Lunes 21 de diciembre de 2026, dos de la tarde.
    const TARDE: i64 = 20_808 * 86_400 + 14 * 3600;

    /// Una conversación que ya iba: del más viejo al más nuevo, `true` es nuestro. Con lo que se nota de ganas.
    fn sigue(l: &[(bool, &str)], interes: i32, a: &Ajustes) -> Contestacion {
        let (reglas, respuestas, vehiculos) = negocio();
        let n = l.len() as i64;
        let historia: Vec<Linea> = l
            .iter()
            .enumerate()
            .rev()
            .map(|(i, (propio, t))| Linea { texto: Some((*t).into()), propio: *propio, tipo: "texto".into(), fecha: TARDE - (n - i as i64) * 60 })
            .collect();
        contestar(&Situacion { historia: &historia, primero: false, abierto: true, ajustes: a, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: TARDE, frases: &[], ganchos: &SIN_GANCHOS, interes, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] })
    }

    #[test]
    fn lleva_del_si_hasta_la_cita_sin_llamar_a_nadie_antes_de_tiempo() {
        let a = Ajustes::default();
        let mut l = vec![(false, "precio del kia rio"), (true, "Kia Rio 2018 · $12.900"), (true, "¿Te gustaría venir a verlo o te cuento algo más?"), (false, "si")];
        let c = sigue(&l, 50, &a);
        assert!(c.texto.contains("¿Qué día te queda mejor, hoy o mañana?") && c.ayuda.is_none(), "{c:?}");
        l.extend([(true, "¡Qué bueno! ¿Qué día te queda mejor, hoy o mañana?"), (false, "mañana")]);
        let c = sigue(&l, 50, &a);
        assert!(c.texto.contains("¿A qué hora te queda bien mañana?") && c.ayuda.is_none() && c.cita.is_none_or(|x| x == (20_809, None)), "{c:?}");
        l.extend([(true, "¡Listo! ¿A qué hora te queda bien mañana?"), (false, "a las 10")]);
        let c = sigue(&l, 50, &a);
        assert_eq!(c.cita, Some((20_809, Some(600))), "{c:?}");
        assert!(c.texto.contains("mañana a las 10:00") && c.entrega && c.ayuda.as_deref().is_some_and(|x| x.contains("confírmaselo")), "{c:?}");
        // Si el dueño lo permite, la confirma sola.
        let c = sigue(&l, 50, &Ajustes { citas_solas: true, ..Ajustes::default() });
        assert!(c.texto.contains("Te espero mañana a las 10:00"), "{c:?}");
    }

    #[test]
    fn no_acepta_una_hora_en_que_no_hay_nadie_y_propone_otra() {
        let a = Ajustes::default();
        let l = |t| [(true, "¿Qué día y a qué hora te queda bien?"), (false, t)];
        for (t, dice) in [
            ("puedo ir el sábado a las 9 de la noche", "¿Te queda bien el sábado 26 a las 17:00?"),
            ("mañana a las 7 am", "¿Te queda bien mañana a las 8:30?"),
            ("hoy a las 9 am", "¿Te queda bien hoy a las 15:00?"),
            ("a las 10", "¿Qué día sería, hoy o mañana?"),
        ] {
            let c = sigue(&l(t), 50, &a);
            assert!(c.texto.contains(dice) && c.cita.is_none() && c.ayuda.is_none(), "{t}: {c:?}");
        }
        let c = sigue(&l("el domingo a las 10"), 50, &Ajustes { dias: (1..=6).collect(), ..Ajustes::default() });
        assert!(c.texto.contains("Ese día no atiendo") && c.cita.is_none(), "{c:?}");
    }

    #[test]
    fn si_y_no_se_entienden_por_lo_que_se_pregunto() {
        let a = Ajustes::default();
        let c = sigue(&[(true, "Te escribo por el Kia Rio 2018 que te interesó. ¿Te paso las fotos y la ficha?"), (false, "si por favor")], 50, &a);
        assert_eq!(c.adjunto, Some(Adjunto::Vehiculo(1)), "{c:?}");
        let l = [(true, "Me acordé de ti por el Kia Rio 2018. ¿Lo sigues buscando?"), (false, "si")];
        let c = sigue(&l, 50, &a);
        assert!(c.texto.contains("hoy o mañana") && c.adjunto.is_none(), "{c:?}");
        let mut l = vec![(true, "Me acordé de ti por el Kia Rio 2018. ¿Lo sigues buscando?"), (false, "no")];
        let c = sigue(&l, 50, &a);
        assert!(c.texto.contains("¿Buscas algo distinto?") && c.ayuda.is_none(), "{c:?}");
        // Otro «no» ya no se discute.
        l.extend([(true, "Sin problema. ¿Buscas algo distinto? Dime qué necesitas y te digo qué tengo"), (false, "no")]);
        assert!(sigue(&l, 50, &a).texto.is_empty());
        // Las gracias despiden: no son un «sí».
        assert!(sigue(&[(true, "¿Te gustaría venir a verlo?"), (false, "ok gracias")], 50, &a).texto.starts_with("Con gusto"));
    }

    #[test]
    fn al_que_quiere_comprar_se_le_pone_dia_y_al_curioso_se_le_pregunta_que_necesita() {
        let a = Ajustes::default();
        let l = [(false, "hola"), (true, "Hola"), (true, "¿Qué buscas?"), (true, "Te ayudo"), (false, "precio del kia rio")];
        assert!(sigue(&l, 80, &a).texto.contains("Te lo muestro hoy"), "{:?}", sigue(&l, 80, &a));
        // Sin saber cuánto tiene, eso va primero: con el monto se le puede ayudar.
        // Lo que más deja conversando, medido: invitarlo. Preguntarle cuánto tiene deja callada a la mitad (24-dic).
        assert!(sigue(&l, 10, &a).texto.contains("e ayudo con") && !sigue(&l, 50, &a).texto.contains("invertir"), "{:?}", sigue(&l, 50, &a));
        let l = [(false, "tengo hasta 13000"), (true, "Hola"), (true, "¿Qué buscas?"), (true, "Te ayudo"), (false, "precio del kia rio")];
        assert!(sigue(&l, 10, &a).texto.contains("¿Lo necesitas para ya"), "{:?}", sigue(&l, 10, &a));
        assert!(sigue(&l, 50, &a).texto.contains("¿Lo vienes a ver"));
    }

    #[test]
    fn el_catalogo_nunca_va_sin_palabras() {
        let (mut reglas, respuestas, vehiculos) = negocio();
        for r in &mut reglas {
            if r.adjunto.as_deref() == Some("catalogo") {
                r.texto = None;
            }
        }
        let h = [Linea { texto: Some("me pasa el catálogo".into()), propio: false, tipo: "texto".into(), fecha: 0 }];
        let a = Ajustes::default();
        let c = contestar(&Situacion { historia: &h, primero: false, abierto: true, ajustes: &a, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: 0, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] });
        assert!(c.adjunto == Some(Adjunto::Catalogo) && c.texto.contains("¿Cuál te interesa?"), "{c:?}");
    }

    #[test]
    fn sostiene_la_conversacion_una_vez_y_sin_prometer() {
        let a = Ajustes::default();
        let (reglas, respuestas, vehiculos) = negocio();
        let s = |t: &str, tipo: &str, mios: &[&str], duda: &str, cita: Option<(i64, bool)>| {
            let mut h = vec![Linea { texto: Some(t.into()), propio: false, tipo: tipo.into(), fecha: TARDE }];
            h.extend(mios.iter().map(|m| Linea { texto: Some((*m).into()), propio: true, tipo: "texto".into(), fecha: TARDE - 60 }));
            sostener(&Situacion { historia: &h, primero: false, abierto: true, ajustes: &a, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: TARDE, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] }, dudar(duda))
        };
        assert!(s("", "audio", &[], "Mandó un audio que no se entiende bien", None).texto.contains("se me cortó el audio"));
        assert!(s("le doy 5000", "texto", &[], "Quiere rebaja", None).texto.contains("viéndolo"));
        let c = s("y eso que dice ahi?", "texto", &[], "No queda claro qué pide", None);
        assert!(c.texto.starts_with("Dame un momento") && c.ayuda.is_some(), "el aviso a la persona sigue puesto: {c:?}");
        assert!(s("hola??", "texto", &["Dame un momento, lo reviso bien y te escribo por aquí"], "No queda claro qué pide", None).texto.is_empty());
        assert!(s("me confirma?", "texto", &[], "No queda claro qué pide", Some((TARDE + 20 * 3600, false))).texto.contains("mañana a las 10:00"));
        assert!(s("son unos estafadores, me engañaron", "texto", &[], "Molesto", None).texto.is_empty(), "a quien reclama lo atiende una persona");
    }

    #[test]
    fn llama_a_una_persona_cuando_toca() {
        // Mientras falte la hora, Órbita la pregunta y sigue ella. Con día y hora, avisa.
        let c = dice("puedo ir a verlo mañana?");
        assert!(c.texto.contains("qué hora") && c.ayuda.is_none() && !c.entrega, "{c:?}");
        let c = dice("puedo ir a verlo mañana a las 10?");
        assert!(c.entrega && c.ayuda.is_some_and(|a| a.starts_with("Quiere venir")));
        assert!(dice("me lo deja en 5000 al contado?").ayuda.is_some(), "no sabe qué decidir");
        assert!(dice("ya no me interesa, gracias").ayuda.is_none());
        assert_eq!(dice("ya no me interesa, gracias").etapa, Some("descartado"));
        assert_eq!(dice("cuánto cuesta el kia rio?").etapa, Some("interesado"));
    }

    #[test]
    fn el_vehiculo_del_que_hablo_el_vendedor_no_se_vuelve_a_preguntar() {
        // Un punto suelto: nada que contestar ni que pasar a una persona.
        let c = con(&h(&[(true, "Te paso el catálogo", 5), (false, ".", 20)]), false, true, &[]);
        assert!(c.texto.is_empty() && c.ayuda.is_none(), "{c:?}");
        // Venía ofreciendo su moto, pero se le habló de uno nuestro: pregunta por el nuestro.
        let l = [(false, "recibe motos por parte de pago?", 5), (true, "Sí, te la recibimos. Ese es el Kia Soul, vale 11.500", 6), (false, "qué precio tiene y qué detalles", 20)];
        let c = con(&h(&l), false, true, &[]);
        assert!(c.ayuda.is_none() && c.texto.contains("Kia Soul"), "{c:?}");
        // Chats reales: el vendedor nombró uno y el cliente pide fotos o el precio sin nombrarlo.
        let c = con(&h(&[(false, "busco algo económico", 10), (true, "Ese es el Kia Soul, vale 11.500", 11), (false, "me puede enviar fotos?", 20)]), false, true, &[]);
        assert!(!c.texto.contains("De cuál"), "{c:?}");
        // Si se le habló de dos, el precio de cada uno: preguntarle cuál es hacerle escribir de más.
        let c = con(&h(&[(true, "Tengo el Kia Soul y el Renault Logan", 11), (false, "que precio?", 20)]), false, true, &[]);
        assert!(c.texto.contains("El Kia Soul está en $11.500") && c.texto.contains("El Renault Logan está en $7.200"), "{c:?}");
    }

    #[test]
    fn no_deja_una_palabra_suelta_al_final() {
        let t = |v: &[&str]| -> Piezas { v.iter().map(|x| ((*x).to_owned(), None)).collect() };
        let l = h(&[(true, "Qué bueno. Lo mejor es que lo vea y lo pruebe", 10), (false, "dice que sí", 11)]);
        assert_eq!(sin_repetir(t(&["¿Qué día le queda bien?", "Qué bueno"]), &l), t(&["¿Qué día le queda bien?"]));
        assert_eq!(sin_repetir(t(&["Qué bueno"]), &l).len(), 1, "sola, se queda");
    }

    #[test]
    fn no_repite_lo_que_ya_se_dijo_en_la_conversacion() {
        // Lo que pregunta se contesta aunque ya se le haya dicho: en los chats reales el dueño lo repite.
        let antes = [(false, "donde están ubicados?", 10), (true, "Estamos en el sector norte.", 11)];
        let c = con(&h(&[antes[0], antes[1], (false, "y donde quedan?", 20)]), false, true, &[]);
        assert!(c.texto.contains("sector norte"), "{c:?}");
        // El segundo vehículo va solo con su información: sin volver a invitar a la visita, que ya se habló.
        let l = [(false, "precio del kia rio?", 10), (true, "Kia Rio 2018 · $12.900\n\n¿Lo vienes a ver o te cuento más?", 11), (false, "y el renault logan?", 20)];
        let c = con(&h(&l), false, true, &[]);
        assert!(c.texto.contains("Logan") && !c.texto.contains("vienes a ver"), "{c:?}");
        let l = [(false, "precio del kia rio?", 10), (true, "Kia Rio 2018 · $12.900", 11), (false, "puedo ir el sábado?", 12), (true, "Claro, ¿qué día te queda bien?", 13), (false, "y el renault logan?", 20)];
        let c = con(&h(&l), false, true, &[]);
        assert!(c.texto.contains("Logan") && !c.texto.contains("vienes a ver"), "si ya se habló del día, tampoco: {c:?}");
        // El primero sí la lleva.
        let c = con(&h(&[(false, "precio del renault logan?", 10)]), false, true, &[]);
        assert!(c.texto.contains("vienes a ver"), "{c:?}");
    }

    #[test]
    fn entiende_lo_que_se_da_por_dicho() {
        assert!(dice("y el kia rio").texto.contains("Kia Rio"));
        assert!(dice("luego le aviso").ayuda.is_none());
        assert!(dice("recibe mi moto?").ayuda.is_some());
        // Se queja de la atención: se le piden disculpas enseguida y el dueño se entera. Un reclamo de verdad lo atiende una persona.
        let c = dice("pésima atención, nadie me contesta");
        assert!(c.texto.contains("disculpas") && c.aviso.is_some_and(|a| a.contains("molesto")));
        assert!(dice("esto es un engaño, voy a denunciarlos").ayuda.is_some_and(|a| a.starts_with("Molesto")), "molesto: a una persona");
        let (reglas, respuestas, mut vehiculos) = negocio();
        for v in &mut vehiculos {
            v.matricula = Some("Matrícula pagada hasta 2024. Debe $90, que se pagan aparte".into());
        }
        let h = [Linea { texto: Some("el kia rio está al día?".into()), propio: false, tipo: "texto".into(), fecha: 0 }];
        let ajustes = Ajustes::default();
        let c = contestar(&Situacion { historia: &h, primero: false, abierto: true, ajustes: &ajustes, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: 0, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] });
        assert!(c.texto.contains("Matrícula pagada hasta 2024, debe $90") && !c.texto.contains("Logan"), "{c:?}");
    }

    #[test]
    fn no_repite_la_misma_version() {
        let h = [Linea { texto: Some("puedo ir a verlo?".into()), propio: false, tipo: "texto".into(), fecha: 0 }];
        let uno = con(&h, false, true, &[]).texto;
        let dos = con(&h, false, true, std::slice::from_ref(&uno)).texto;
        assert!(uno != dos && !dos.contains("---"));
        let tres = con(&h, false, true, &[uno, dos]);
        assert!(tres.ayuda.is_some() && tres.texto.is_empty(), "sin versiones nuevas, mejor una persona");
    }

    #[test]
    fn usa_las_respuestas_del_negocio() {
        // La dirección sola cierra la charla: se aprovecha para preguntar qué día viene.
        assert_eq!(dice("dónde están ubicados?").texto, "{saludo}{presentacion}. Estamos en el sector norte.\n\n¿Qué día te queda bien para pasar?");
        let c = dice("dónde están ubicados? me pasa el catálogo");
        assert!(c.texto.contains("sector norte") && c.adjunto == Some(Adjunto::Catalogo), "{c:?}");
    }

    #[test]
    fn el_seguimiento_habla_de_lo_que_miraba() {
        let (reglas, respuestas, vehiculos) = negocio();
        let ajustes = Ajustes::default();
        let toque = |t: &str| {
            let h = [Linea { texto: Some("ahí le mandé".into()), propio: true, tipo: "texto".into(), fecha: 0 }, Linea { texto: Some(t.into()), propio: false, tipo: "texto".into(), fecha: 0 }];
            insistir(&Situacion { historia: &h, primero: false, abierto: true, ajustes: &ajustes, reglas: &reglas, respuestas: &respuestas, vehiculos: &vehiculos, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: 0, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] }, reglas.iter().find(|r| r.cuando == "silencio").unwrap()).texto
        };
        assert!(toque("cuánto cuesta el kia rio?").contains("interesando el Kia Rio"));
        // El Aveo ya no está: no se le pregunta por él, ni por «un vehículo».
        let t = toque("sigue el aveo?");
        assert!(!t.contains("Aveo") && !t.contains("vehículo") && t.contains("un carrito"), "{t}");
    }
}
