//! El cliente que vive en otra ciudad: de dónde es, cuánto tarda en llegar, cómo llega y cómo se cierra con él. A uno de Manabí se le dijo «ven mañana» y
//! «vienes hoy o te queda mejor mañana?»; él necesitaba el precio antes de gastar en el viaje (24-dic). Los kilómetros son para guiarse por dentro:
//! al cliente se le dice que está cerquita (dueño, el mismo día).

use std::sync::LazyLock;

use orbita_datos::catalogo::Vehiculo;
use orbita_datos::flujos::Linea;
use orbita_datos::punto::Punto;
use orbita_intenciones::lugares::{self, Donde};
use orbita_intenciones::cuando::{Cuando, cuando, decir_dia, dias_que_nombra};
use orbita_intenciones::{Intencion, Regex, detectar, limpiar, normalizar, patron, vendedor};

use crate::flujos::{Contestacion, Situacion, dudar, frase, ya_escrita};
use crate::{catalogo, directo, frases, hilo, promesas};

/// Dónde queda el negocio, si el dueño puso su punto en el mapa.
pub(crate) fn negocio(suyas: &[(String, String)]) -> Option<(f32, f32)> {
    Punto::leer(frases::de("mapa", suyas)).map(|p| (p.latitud as f32, p.longitud as f32))
}

/// De dónde es, según lo último que dijo: quien es de Loja y ya está en Quito, está en Quito.
pub(crate) fn de_donde_es(historia: &[Linea], negocio: Option<(f32, f32)>) -> Option<Donde> {
    historia.iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).find_map(|t| lugares::donde_vive(t, negocio).or_else(|| lugares::a_donde(t, negocio)))
}

pub(crate) fn vive_lejos(s: &Situacion) -> bool {
    match de_donde_es(s.historia, negocio(s.frases)) {
        Some(d) if d.km.is_some() => d.lejos(),
        _ => s.historia.iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).any(|t| lugares::dice_que_lejos(t) || (detectar(t).contains(&Intencion::Viaje) && lugares::donde_vive(t, None).is_some())),
    }
}

fn ciudad(s: &Situacion) -> Option<&'static str> {
    lugares::ciudad_de(negocio(s.frases)?).map(|l| l.nombre)
}

/// Se entrega en otras ciudades: lo contó el dueño.
fn entrega(s: &Situacion) -> bool {
    s.saberes.iter().any(|x| vendedor::pide_envio(&x.pregunta))
}

/// «Soy de Loja»: la provincia se llama igual que su capital, así que ya dijo la ciudad.
fn sabe_la_ciudad(d: &lugares::Donde) -> bool {
    d.lugar.nivel != lugares::Nivel::Provincia || d.lugar.nombre == d.lugar.canton
}

/// Vive lejos y no ha dicho en qué ciudad: para la entrega hace falta saberla. Ya se le preguntó: no se le repite.
pub(crate) fn falta_la_ciudad(s: &Situacion) -> bool {
    let sabe = de_donde_es(s.historia, negocio(s.frases)).is_some_and(|d| sabe_la_ciudad(&d));
    let ya = s.historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).any(|t| normalizar(t).contains("que ciudad"));
    !sabe && !ya && entrega(s)
}

/// «Pasa que vivo en Manabí»: no hay problema, cuánto tarda el bus, por dónde se entra y, si se le complica, que se lo llevan. Una vez.
pub(crate) fn animo(s: &Situacion) -> Option<(String, Option<String>)> {
    let d = de_donde_es(s.historia, negocio(s.frases))?;
    let ciudad = ciudad(s)?;
    let (trato, _) = promesas::trato(s.historia);
    let datos = [("{trato}", trato), ("{horas}", &*d.cuanto_tarda()?), ("{ciudad}", ciudad)];
    if !d.lejos() {
        // De un cantón vecino: a un rato.
        return (d.lugar.canton != ciudad).then(|| frase("cerca_animo", s, &datos)).flatten().filter(|x| !ya_escrita(&x.0, s));
    }
    let (t, g) = frase("lejos_animo", s, &datos).filter(|x| !ya_escrita(&x.0, s))?;
    // Los terminales son los de Quito: en otra ciudad, los que escriba el dueño.
    let entradas = frase("lejos_entradas", s, &datos).filter(|x| ciudad == "Quito" || x.0 != frases::de("lejos_entradas", &[]));
    let lleva = entrega(s).then(|| frase("lejos_entrega", s, &datos)).flatten();
    let partes: Vec<String> = std::iter::once(t).chain(entradas.map(|x| x.0)).chain(lleva.map(|x| x.0)).collect();
    Some((partes.join("\n\n"), g))
}

/// Lo que tarda el bus y nada más: para cuando además pidió otra cosa.
pub(crate) fn cuanto_tarda(s: &Situacion) -> Option<(String, Option<String>)> {
    let d = de_donde_es(s.historia, negocio(s.frases))?;
    let ciudad = ciudad(s)?;
    let datos = [("{trato}", promesas::trato(s.historia).0), ("{horas}", &*d.cuanto_tarda()?), ("{ciudad}", ciudad)];
    d.lejos().then(|| frase("lejos_animo", s, &datos)).flatten().filter(|x| !ya_escrita(&x.0, s))
}

/// «¿Cuántas horas es?», cuando ya se le contó: se le repite el dato. Se le volvía a mandar la ficha (séptima tanda del simulacro, 24-dic).
pub(crate) fn cuantas_horas(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    static CUANTO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(cuant[ao]s? (horas?|tiempo)|que tiempo|cuanto (se |me |nos )?(demor|tard|hac|hag|es el viaje)\w*)\b"));
    if !textos.iter().any(|t| CUANTO.is_match(&normalizar(t))) || textos.iter().any(|t| { let t = normalizar(t); ["traspas", "tramite", "papel", "entrega", "llegar el", "notari"].iter().any(|x| t.contains(x)) }) {
        return None;
    }
    if let Some((texto, gancho)) = cuanto_tarda(s) {
        return Some(Contestacion { texto, gancho, etapa: Some("interesado"), ..Default::default() });
    }
    let d = de_donde_es(s.historia, negocio(s.frases)).filter(|d| d.lejos())?;
    let (texto, gancho) = frase("son_horas", s, &[("{trato}", promesas::trato(s.historia).0), ("{horas}", &*d.cuanto_tarda()?)])?;
    Some(Contestacion { texto, gancho, etapa: Some("interesado"), ..Default::default() })
}

/// «Soy de la costa»: no se sabe de qué ciudad. Con eso se le dice cuánto tarda; preguntarlo una vez avanza más que «le paso los detalles para que venga seguro»
/// (simulacro del 24-dic).
pub(crate) fn pregunta_ciudad(s: &Situacion) -> Option<(String, Option<String>)> {
    let sabe = de_donde_es(s.historia, negocio(s.frases)).is_some_and(|d| sabe_la_ciudad(&d));
    let ya = s.historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).any(|t| normalizar(t).contains("que ciudad"));
    if sabe || ya || !entrega(s) || ciudad(s).is_none() {
        return None;
    }
    frase("lejos_de_donde", s, &[("{trato}", promesas::trato(s.historia).0)])
}

/// «Vivo en Tumbaco», y nada más: está cerca. Que se anime.
pub(crate) fn vive_cerca(s: &Situacion, textos: &[&str]) -> Option<(String, Option<String>)> {
    let d = textos.iter().rev().find_map(|t| lugares::donde_vive(t, negocio(s.frases)))?;
    if d.lejos() || vive_lejos(s) {
        return None;
    }
    animo(s).or_else(|| frase("en_la_ciudad", s, &[("{trato}", promesas::trato(s.historia).0)])).filter(|x| !ya_escrita(&x.0, s))
}

/// «Uy, lejos»: ya se le dijo cuánto tarda. Que se lo pueden llevar, y que cuente cuál le gustó.
pub(crate) fn le_parece_lejos(s: &Situacion) -> Option<(String, Option<String>)> {
    (vive_lejos(s) && entrega(s)).then(|| frase("lejos_tranquilo", s, &[("{trato}", promesas::trato(s.historia).0)])).flatten().filter(|x| !ya_escrita(&x.0, s))
}

/// «Ya estoy en El Labrador»: a pocas cuadras del patio, según los lugares que puso el dueño.
pub(crate) fn ya_esta_cerca(s: &Situacion, textos: &[&str]) -> Option<(String, Option<String>)> {
    let t = format!(" {} ", limpiar(&textos.join(" ")));
    let esta = [" estoy ", " estamos ", " llegue ", " llegamos ", " ando ", " voy por ", " vamos por ", " ya en "].iter().any(|x| t.contains(x));
    let cerca = frases::de("lugares_cerca", s.frases).split([',', '\n']).map(limpiar).filter(|x| !x.is_empty()).any(|x| t.contains(&format!(" {x} ")));
    if !esta || !cerca || orbita_intenciones::cuando::nombra_otro_dia(&t) {
        return None;
    }
    frase("esta_cerquita", s, &[("{trato}", promesas::trato(s.historia).0)]).filter(|x| !ya_escrita(&x.0, s))
}

/// Ya puso el día y viene de lejos: que avise al llegar, y se le dice cómo venir. Una vez.
pub(crate) fn que_avise(s: &Situacion) -> Option<String> {
    let ciudad = ciudad(s)?;
    vive_lejos(s).then(|| frase("lejos_avisa", s, &[("{ciudad}", ciudad)])).flatten().map(|x| x.0).filter(|t| !ya_escrita(t, s))
}

/// «Ya estoy en Quitumbe», «¿cómo llego?»: por dónde se viene desde ese terminal, como lo escribió el dueño. Si no dice en cuál está, el que le toca según
/// de dónde viene.
pub(crate) fn como_llegar(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    let t = format!(" {} ", limpiar(&textos.join(" ")));
    let lineas: Vec<(&str, &str)> = frases::de("como_llegar", s.frases).lines().filter_map(|l| l.split_once(':')).map(|(a, b)| (a.trim(), b.trim().trim_end_matches('.'))).filter(|x| !x.0.is_empty() && !x.1.is_empty()).collect();
    let nombra = |n: &str| t.contains(&format!(" {} ", normalizar(n)));
    let pregunta = ["como llego", "como llegar", "como voy", "como puedo llegar", "que bus", "en que bus", "que cojo", "que tomo", "hay buses", "hay bus ", "a que terminal", "en que terminal", "cual terminal", "por donde llego", "por donde me voy"].iter().any(|x| t.contains(x)) || crate::lectura::dice(textos, "terminal");
    // En su carro: por dónde se entra desde cada lado.
    let en_carro = [" mi carro ", " en carro ", " en auto ", " mi auto ", " manejando ", " carro propio ", " mi vehiculo "].iter().any(|x| t.contains(x));
    if en_carro
        && (pregunta || vive_lejos(s))
        && let Some((texto, gancho)) = frase("ruta_en_carro", s, &[]).filter(|x| !ya_escrita(&x.0, s))
    {
        // «Voy en mi carro el sábado, ¿por dónde llego?»: además puso el día, y nadie lo anotaba (simulacro del 24-dic).
        let (hoy, _) = s.ajustes.local(s.ahora);
        let dia = dias_que_nombra(&normalizar(&textos.join(" ")), hoy).into_iter().find(|d| s.ajustes.abre(*d)).filter(|_| s.cita.is_none());
        let espera = dia.and_then(|d| frase("te_espero", s, &[("{trato}", promesas::trato(s.historia).0), ("{dia}", &decir_dia(d, hoy))])).map(|x| x.0);
        let texto = espera.map_or(texto.clone(), |e| format!("{e}\n\n{texto}"));
        return Some(Contestacion { texto, gancho, cita: dia.map(|d| (d, None)), etapa: Some("negociando"), ..Default::default() });
    }
    let del_terminal = lineas.iter().find(|x| nombra(x.0));
    let cual = del_terminal.or_else(|| {
        let d = de_donde_es(s.historia, negocio(s.frases)).filter(|d| pregunta && d.lejos())?;
        lineas.iter().find(|x| normalizar(x.0) == normalizar(lugares::terminal(d.lugar.provincia)))
    })?;
    // «¿Está cerca de Carcelén?» pregunta dónde queda, no cómo venir.
    if del_terminal.is_some() && !pregunta && !["estoy", "llego", "llegue", "llegando", "bajo", "baje", "estamos", "desde", "ya en"].iter().any(|x| t.contains(&format!(" {x} "))) {
        return None;
    }
    let (trato, _) = promesas::trato(s.historia);
    // «¿A qué terminal llego?»: primero cuál es. Si ya está en uno, desde ahí.
    let clave = if del_terminal.is_none() || ["a que terminal", "en que terminal", "cual terminal", "que terminal"].iter().any(|x| t.contains(x)) { "al_terminal" } else { "desde_el_terminal" };
    let (texto, gancho) = frase(clave, s, &[("{trato}", trato), ("{terminal}", cual.0), ("{como}", cual.1)]).filter(|x| !ya_escrita(&x.0, s))?;
    Some(Contestacion { texto, gancho, aviso: del_terminal.map(|x| format!("Viene de lejos y habla del terminal {}", x.0)), etapa: Some("negociando"), ..Default::default() })
}

/// Se le preguntó por cuál se anima, para solicitarle un descuento. Lo pudo escribir el dueño.
fn se_le_pregunto(s: &Situacion) -> bool {
    let mios = s.historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).map(normalizar);
    mios.into_iter().any(|t| t.contains("descuent") && ["animad", "animas", "anima ", "llevarias", "llevaria", "solicit"].iter().any(|x| t.contains(x)))
}

fn solicitar(s: &Situacion, suyo: Option<&Vehiculo>, aviso: &str) -> Contestacion {
    let (trato, _) = promesas::trato(s.historia);
    let de = suyo.map(|v| format!(" por {} (está en ${})", catalogo::hablado(v), catalogo::miles(v.precio.unwrap_or_default()))).unwrap_or_default();
    let ayuda = format!("Vive lejos y quiere el valor final{de}: dile en cuánto se lo dejas. {aviso}").trim().to_owned();
    match frase("lejos_solicito", s, &[("{trato}", trato)]).filter(|x| !ya_escrita(&x.0, s)) {
        Some((texto, gancho)) => Contestacion { texto, gancho, etapa: Some("negociando"), ayuda: Some(ayuda), ..Default::default() },
        None => dudar(ayuda),
    }
}

/// Pide rebaja y vive lejos: «ven y lo vemos» no le sirve. Primero, por cuál se anima; cuando ya se sabe, el valor final lo pone el dueño (así cerró él, 24-dic).
/// `ofrece`: puso un precio.
pub(crate) fn rebaja(s: &Situacion, suyo: Option<&Vehiculo>, ofrece: bool, aviso: &str) -> Option<Contestacion> {
    if !vive_lejos(s) {
        return None;
    }
    if suyo.is_some() && (ofrece || se_le_pregunto(s)) {
        return Some(solicitar(s, suyo, aviso));
    }
    let (trato, _) = promesas::trato(s.historia);
    let nombre = suyo.map(|v| catalogo::sin_confundir(v, s.vehiculos)).unwrap_or_default();
    let clave = if suyo.is_some() { "lejos_ese" } else { "lejos_cual" };
    match frase(clave, s, &[("{trato}", trato), ("{el_vehiculo}", &nombre)]).filter(|x| !ya_escrita(&x.0, s)) {
        Some((texto, gancho)) => Some(Contestacion { texto, gancho, etapa: Some("negociando"), aviso: Some(aviso.to_owned()), ..Default::default() }),
        None => Some(solicitar(s, suyo, aviso)),
    }
}

/// «El azul», «sí, el Corsa»: contesta por cuál se anima. Queda pedirle el descuento al dueño.
pub(crate) fn se_anima(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Disponible, Interes, Negociable, Oferta, Precio, Tipo};
    // «Sí, me gusta bastante», del que ya vio y sin que se le haya preguntado nada: es el momento de decirle que se le consigue un descuento (así cierra el dueño con
    // los de provincia). Se quedaba sin respuesta (simulacro del 24-dic).
    if !se_le_pregunto(s)
        && pide.contains(&Interes)
        && pide.iter().all(|i| i.es_social() || matches!(i, Interes | Disponible))
        && !textos.iter().any(|t| t.contains('?'))
        && vive_lejos(s)
        && let [v] = directo::de_cuales(s, textos)[..]
        && crate::flujos::ya_lo_vio(s, v)
        && let Some((texto, gancho)) = frase("lejos_ese", s, &[("{trato}", promesas::trato(s.historia).0), ("{el_vehiculo}", &catalogo::sin_confundir(v, s.vehiculos))]).filter(|x| !ya_escrita(&x.0, s))
    {
        return Some(Contestacion { texto, gancho, etapa: Some("negociando"), aviso: Some(format!("Vive lejos y le gusta {}", catalogo::hablado(v))), ..Default::default() });
    }
    if !se_le_pregunto(s) || pide.iter().any(|i| !i.es_social() && !matches!(i, Disponible | Interes | Negociable | Oferta | Precio | Tipo)) || textos.iter().any(|t| t.contains('?')) {
        return None;
    }
    let nombra = match directo::de_cuales(s, textos)[..] {
        [v] => Some(v),
        _ => None,
    };
    let acepta = pide.contains(&Intencion::Si) || pide.contains(&Interes);
    let suyo = nombra.or_else(|| hilo::el_de_ahora(s.historia, s.vehiculos).filter(|_| acepta))?;
    (suyo.estado == "disponible").then(|| solicitar(s, Some(suyo), ""))
}

/// Lo que se le contesta en esa situación, si no se le dijo ya.
fn di(s: &Situacion, clave: &str, datos: &[(&str, &str)]) -> Option<Contestacion> {
    let (trato, _) = promesas::trato(s.historia);
    let todos: Vec<(&str, &str)> = std::iter::once(("{trato}", trato)).chain(datos.iter().copied()).collect();
    let (texto, gancho) = frase(clave, s, &todos).filter(|x| !ya_escrita(&x.0, s) && !crate::sabido::repite_pregunta(&x.0, s))?;
    Some(Contestacion { texto, gancho, calma: true, etapa: Some("interesado"), ..Default::default() })
}

/// Con mayúscula: para empezar la oración con el día.
fn mayuscula(t: &str) -> String {
    let mut c = t.chars();
    c.next().map_or_else(String::new, |p| p.to_uppercase().chain(c).collect())
}

/// El día que quedó en venir, como se dice, y si puso la hora.
fn acordado(s: &Situacion) -> Option<(i64, String, bool)> {
    let (hoy, _) = s.ajustes.local(s.ahora);
    let (d, m) = s.ajustes.local(s.cita?.0);
    (d >= hoy).then(|| (d, decir_dia(d, hoy), m < s.ajustes.citas_hasta))
}

/// Contesta algo que se le preguntó: seguir con la hora no es repetirse.
fn sigue(s: &Situacion, clave: &str, datos: &[(&str, &str)]) -> Option<Contestacion> {
    let (trato, _) = promesas::trato(s.historia);
    let todos: Vec<(&str, &str)> = std::iter::once(("{trato}", trato)).chain(datos.iter().copied()).collect();
    let (texto, gancho) = frase(clave, s, &todos).filter(|x| !ya_escrita(&x.0, s))?;
    Some(Contestacion { texto, gancho, etapa: Some("negociando"), ..Default::default() })
}

/// «Estoy en el trabajo»: a qué hora sale y hasta qué hora se atiende; si hoy ya no alcanza, el otro día (guía del live, 24-dic).
pub(crate) fn en_el_trabajo(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Despues, Dia, Interes, Visita};
    static TRABAJA: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(estoy|ando|sigo|estamos|aqui|aca) (aun |todavia |ahorita |ahora |aqui |aca |full |a full )?(trabajando|en (el |mi |pleno )?(trabajo|camello|turno)|en la oficina|de turno|camellando)\b|\b(salga|salgo|saliendo) (de|del) (trabajar|trabajo|camello|turno|la oficina)\b")
    });
    let t = normalizar(&textos.join(" "));
    // «Que salga del trabajo reviso las fotos» no habla de venir; «salgo a las 5» ya dice la hora.
    if !(TRABAJA.is_match(&t) || pide.is_empty() && crate::lectura::dice(textos, "trabaja")) || pide.iter().any(|i| !i.es_social() && !matches!(i, Despues | Dia | Interes | Visita)) || cuando(&t, 0).is_some_and(|c| c.minuto.is_some()) || dias_que_nombra(&t, 0).iter().any(|d| *d > 0) || t.contains("fotos") || t.contains("trabajo en ") {
        return None;
    }
    let hoy = s.ajustes.local(s.ahora).0;
    let (dia_a, _) = crate::flujos::proximos_dias(s);
    match acordado(s) {
        Some((d, dia, con_hora)) if d > hoy => di(s, if con_hora { "trabajo_ya_puso_hora" } else { "trabajo_con_cita" }, &[("{dia}", &mayuscula(&dia))]),
        _ if vive_lejos(s) => di(s, "lejos_trabajo", &[]).or_else(|| di(s, "lejos_cual", &[])),
        _ if dia_a == "hoy" => di(s, "trabajo", &[]),
        _ => di(s, "trabajo_manana", &[("{dia}", &mayuscula(&dia_a))]),
    }
}

/// «¿A qué hora sales?» … «a las 4»: es hoy, si alcanza a llegar; si no, el otro día.
pub(crate) fn sale_del_trabajo(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    let t = normalizar(&textos.join(" "));
    // «Salgo a las 6 del trabajo», sin que se le haya preguntado: lo mismo (sexta tanda del simulacro, 24-dic).
    let lo_cuenta = t.contains("salgo") && (t.contains("trabaj") || t.contains("salgo a las") || t.contains("salgo tipo") || t.contains("salgo como"));
    let pregunto = lo_cuenta || s.historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).any(|t| normalizar(t).contains("a que hora sal"));
    let (hoy, _) = s.ajustes.local(s.ahora);
    let c = cuando(&t, hoy).filter(|c| pregunto && c.dia.is_none())?;
    // Del trabajo se sale en la tarde: «a las 6» son las 18:00.
    let c = Cuando { minuto: c.minuto.map(|m| if m < 8 * 60 { m + 12 * 60 } else { m }), ..c };
    let (dia_a, _) = crate::flujos::proximos_dias(s);
    if dia_a == "hoy" && c.minuto? + 30 <= s.ajustes.visitas(hoy).1 {
        let c = sigue(s, "sale_a_tiempo", &[])?;
        return Some(Contestacion { texto: crate::flujos::con_direccion(c.texto, s), cita: Some((hoy, None)), ..c });
    }
    let dia_a = if dia_a == "hoy" { crate::flujos::proximos_dias(s).1 } else { dia_a };
    sigue(s, "hoy_no_alcanza", &[("{dia}", &mayuscula(&dia_a))])
}

/// «Ya voy a ver», «déjeme revisar»: que cuente cuál le gustó y a qué hora vendría. Sirve también si quiso decir que ya viene.
pub(crate) fn va_a_mirar(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    let vio = s.visto.is_some() || s.catalogo_dado || s.historia.iter().take(30).any(|l| l.propio && matches!(l.tipo.as_str(), "imagen" | "documento"));
    if !vio || !(textos.iter().any(|t| orbita_intenciones::va_a_mirar(t)) || pide.is_empty() && crate::lectura::dice(textos, "mira")) || pide.iter().any(|i| !i.es_social() && *i != Intencion::Despues) {
        return None;
    }
    match acordado(s) {
        Some((_, dia, false)) => di(s, "mira_con_cita", &[("{dia}", &mayuscula(&dia))]).or_else(|| di(s, "mira", &[])),
        Some(_) => di(s, "mira", &[]),
        None if vive_lejos(s) => di(s, "lejos_cual", &[]).or_else(|| di(s, "mira", &[])),
        None => di(s, "mira_y_viene", &[]).or_else(|| di(s, "mira", &[])),
    }
}

/// No está para andar: lo dicen sus datos o lo contó el dueño.
fn no_operativo(v: &Vehiculo, s: &Situacion) -> bool {
    const SENAS: [&str; 13] = ["no esta operativ", "no operativ", "inoperativ", "no enciende", "no prende", "no arranca", "soplado", "sin motor", "fundido", "para reparar", "hay que repararle", "no rueda", "motor danado"];
    let dice = |t: &str| { let t = normalizar(t); SENAS.iter().any(|x| t.contains(x)) };
    dice(&v.nombre) || v.rasgos.as_deref().is_some_and(dice) || s.saberes.iter().any(|x| x.vehiculo == Some(v.id) && dice(&x.respuesta))
}

/// A la entrega de uno que no está operativo se le suma la grúa y lo que cuesta. Si el dueño no ha puesto el valor, se le dice que se le confirma antes de
/// coordinar, y se le pregunta a él: no se inventa.
pub(crate) fn con_grua(c: Contestacion, s: &Situacion, textos: &[&str]) -> Contestacion {
    let [v] = directo::de_cuales(s, textos)[..] else { return c };
    if !no_operativo(v, s) {
        return c;
    }
    let costo = frases::de("grua_costo", s.frases).trim();
    let clave = if costo.is_empty() { "entrega_grua_sin_costo" } else { "entrega_grua" };
    let Some((t, _)) = frase(clave, s, &[("{costo}", costo)]).filter(|x| !costo.is_empty() || !ya_escrita(&x.0, s)) else { return c };
    let aviso = costo.is_empty().then(|| format!("Pregunta la entrega de {}, que no está operativo: dile cuánto cuesta la grúa", catalogo::hablado(v)));
    Contestacion { texto: format!("{t}\n\n{}", c.texto), aviso: aviso.or(c.aviso.clone()), ..c }
}
