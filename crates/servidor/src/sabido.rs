//! El último paso de cada respuesta: se mira toda la conversación y lo que el cliente ya contestó no se le vuelve a preguntar. «Es coger toda la conversación, en
//! base a todo lo que han hablado, y luego ver qué dices ahora» (dueño, 24-dic). Vale para cualquier respuesta, la escriba la regla que la escriba.

use std::sync::LazyLock;

use orbita_intenciones::cuando::{decir_dia, dias_que_nombra};
use orbita_intenciones::{Intencion, Regex, detectar_juntos, normalizar, patron};

use crate::flujos::{Adjunto, Contestacion, Situacion, frase, omitir, ya_escrita};
use crate::{hilo, natural, promesas, recomendar};

/// De qué es una pregunta. Dos distintas pueden preguntar lo mismo: «¿cuál te interesa?» y «¿cuál te gustó de los que te mandé?» (guía del live, 24-dic).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Que {
    Venir,
    Dia,
    Hora,
    Dinero,
    Cual,
    Ciudad,
}

pub(crate) fn de_que(oracion: &str) -> Option<Que> {
    let o = normalizar(oracion);
    let o = o.trim_start_matches('¿');
    // «Dime cuál te gustó» también pregunta, aunque no lleve signo.
    let manda = ["dime ", "digame ", "me cuentas ", "cuentame ", "cuenteme "].iter().any(|x| o.starts_with(x));
    if !oracion.trim_end().ends_with('?') && !manda {
        return None;
    }
    let tiene = |v: &[&str]| v.iter().any(|x| o.contains(x));
    // «¿De cuál te paso los datos?» aclara lo que él pidió: no es la misma pregunta.
    if tiene(&["de cual", "el modelo", "la foto", "a cual te refieres", "te refieres", "se refiere", "me preguntas", "me pregunta"]) {
        None
    } else if tiene(&["que ciudad", "de donde eres", "de donde es", "de que parte"]) {
        Some(Que::Ciudad)
    } else if tiene(&["a que hora"]) {
        Some(Que::Hora)
    } else if tiene(&DEL_DINERO) {
        Some(Que::Dinero)
    } else if tiene(&["que carrito", "que carro", "cual te ", "cual le ", "cual vienes", "te gusto alguno", "le gusto alguno", "por cual", "que modelo", "cual de los"]) {
        Some(Que::Cual)
    } else if tiene(&DEL_DIA) {
        Some(Que::Dia)
    } else if tiene(&["vienes", "viene ", "venir", "vengas", "visitas", "visitaria", "verlo", "verla", "verlos"]) {
        Some(Que::Venir)
    } else {
        None
    }
}

/// Lo que se le preguntó en lo último que se le escribió.
fn recien_preguntado(s: &Situacion) -> Vec<Que> {
    let mios = s.historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).filter_map(|l| l.texto.as_deref());
    mios.flat_map(natural::oraciones).filter_map(|o| de_que(&o)).collect()
}

/// Lleva una pregunta de lo mismo que se le acaba de preguntar.
pub(crate) fn repite_pregunta(texto: &str, s: &Situacion) -> bool {
    let antes = recien_preguntado(s);
    !antes.is_empty() && natural::oraciones(texto).iter().filter_map(|o| de_que(o)).any(|q| antes.contains(&q))
}

/// Ya se escribieron de ida y vuelta: no es alguien nuevo, y no hay que presentarse otra vez.
pub(crate) fn ya_conversaron(historia: &[orbita_datos::flujos::Linea]) -> bool {
    historia.iter().skip_while(|l| l.propio).filter(|l| l.propio && l.tipo == "texto").count() > 1
}

/// Todo lo que se revisa antes de que salga una respuesta.
pub(crate) fn revisar(c: Contestacion, s: &Situacion) -> Contestacion {
    sin_preguntar_lo_sabido(sin_preguntar_cual(sin_repetir_el_catalogo(solo_si_lo_pide(c, s), s), s), s)
}

/// Todo lo que hay, solo a quien pregunta qué hay, los precios o las fotos. «Primero lo quiero revisar, claro» se contestaba con veintiséis fotos (tanda V, 26-dic; el dueño
/// lo cuenta como falla grave).
fn solo_si_lo_pide(c: Contestacion, s: &Situacion) -> Contestacion {
    use Intencion::{Catalogo, Contado, Disponible, Fotos, Interes, Negociable, Precio, Presupuesto, Tipo};
    if c.omitida.is_some() || !matches!(c.adjunto, Some(Adjunto::Catalogo | Adjunto::Todas)) || lo_pide(s) {
        return c;
    }
    let suyos: Vec<&str> = hilo::de_ahora(s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    let pide = detectar_juntos(&suyos);
    let revisa = suyos.iter().any(|t| crate::detalles::quiere_revisarlo(&normalizar(t)));
    if suyos.is_empty() || (!revisa && !(vio_el_anuncio(&suyos) && pide.iter().all(|i| i.es_social() || *i == Interes)) && pide.iter().any(|i| matches!(i, Catalogo | Contado | Disponible | Fotos | Interes | Negociable | Precio | Presupuesto | Tipo))) {
        return c;
    }
    c_o_pregunta(c, s, &suyos, revisa)
}

/// Dice de dónde viene, y nada más: falta saber cuál vio.
fn vio_el_anuncio(suyos: &[&str]) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(vi|vimos|vengo|escribo|llego|miraba|estaba viendo) (de |del |por |en )?(su|sus|tu|la|el|un|una|unas|unos|los|las)? ?(publicacion(es)?|anuncios?|post|facebook|marketplace|pagina)\b"));
    let t = normalizar(&suyos.join(" "));
    R.is_match(&t) && t.split_whitespace().count() <= 12 && !t.contains("carr") && !t.contains("todo")
}

fn c_o_pregunta(c: Contestacion, s: &Situacion, suyos: &[&str], revisa: bool) -> Contestacion {
    let (trato, _) = promesas::trato(s.historia);
    let claves = if vio_el_anuncio(suyos) { ["cual_viste", "te_paso_todo"] } else if revisa { ["primero_lo_revisas", "te_paso_todo"] } else { ["te_paso_todo", "ya_vio_todo"] };
    match claves.iter().find_map(|k| frase(k, s, &[("{trato}", trato)]).filter(|x| !ya_escrita(&x.0, s))) {
        Some((texto, gancho)) => Contestacion { texto: crate::flujos::saludando(s, suyos, &texto), gancho, adjunto: None, citas: vec![], ..c },
        None => c,
    }
}

/// Pregunta de cuál habla o qué carro busca.
fn pregunta_cual(oracion: &str) -> bool {
    let o = format!(" {} ", orbita_intenciones::limpiar(oracion));
    [" que carrito busca", " que carro busca", " de cual me pregunta", " de cual te paso", " de cual le paso", " de cual ", " dime el modelo", " digame el modelo", " que modelo tiene en mente", " que modelo tienes en mente", " que modelo busca"].iter().any(|x| o.contains(x))
}

/// Se viene hablando de uno solo y se le iba a preguntar de cuál, o qué carro busca. Al que ya estaba consultando la deuda de un Forsa, con el dueño escribiéndole del Forsa, se le
/// preguntó «¿qué carrito busca?» (un cliente real, 25-dic). Cada camino lo preguntaba por su cuenta; aquí se mira una vez, para todos.
/// Si preguntó algo, se le contesta de ese; si no, se le invita a concretar.
pub(crate) fn sin_preguntar_cual(c: Contestacion, s: &Situacion) -> Contestacion {
    if c.omitida.is_some() || c.adjunto.is_some() || !natural::oraciones(&c.texto).iter().any(|o| pregunta_cual(o)) {
        return c;
    }
    let textos: Vec<&str> = hilo::de_ahora(s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    let pide = detectar_juntos(&textos);
    let t = format!(" {} ", orbita_intenciones::limpiar(&textos.join(" ")));
    // Busca otro, o habla del que él ofrece: ahí la pregunta sí hace falta.
    let otro = pide.iter().any(|i| matches!(i, Intencion::Catalogo | Intencion::Tipo | Intencion::Presupuesto | Intencion::Cambio | Intencion::Vende | Intencion::Descarte))
        || [" otro ", " otra ", " otros ", " otras ", " alguno ", " alguna "].iter().any(|x| t.contains(x))
        || !crate::razonar::ese_no(&textos.join(" "), s.vehiculos).is_empty();
    let Some(v) = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible" && !otro) else { return c };
    // La red lo entendió a medias («y cuánto me dijo que vale»): sabiendo de cuál, se contesta eso.
    if s.leido.is_none()
        && pide.iter().all(|i| i.es_social())
        && let Some(i) = crate::lectura::a_medias(&textos)
    {
        let r = crate::flujos::responder(&Situacion { leido: Some(i), ..*s });
        if r.omitida.is_none() && !natural::oraciones(&r.texto).iter().any(|o| pregunta_cual(o)) {
            return r;
        }
    }
    let nombre = crate::catalogo::hablado(v);
    let datos = [("{trato}", promesas::trato(s.historia).0), ("{el_vehiculo}", nombre.as_str())];
    let (resto, _) = quitar(&c.texto, pregunta_cual);
    let resto = if solo_relleno(&resto) || normalizar(&resto).contains("no te entendi") || normalizar(&resto).contains("no le entendi") { String::new() } else { resto };
    match ["concreta_ese", if crate::viaje::vive_lejos(s) { "lejos_ese" } else { "cierra_con_ese" }].iter().find_map(|k| frase(k, s, &datos).filter(|x| !ya_escrita(&x.0, s))) {
        Some((texto, gancho)) => Contestacion { texto: if resto.is_empty() { texto } else { format!("{resto}\n\n{texto}") }, gancho, ..c },
        None => c,
    }
}

/// Preguntan qué día viene.
const DEL_DIA: [&str; 11] = [
    "que dia", "vienes hoy", "viene hoy", "te queda bien", "te queda mejor", "le queda bien", "le queda mejor", "cuando podria", "te espero", "le espero", "mismo?",
];
/// Preguntan cuánto tiene.
const DEL_DINERO: [&str; 16] = [
    "hasta cuanto", "cuanto tienes pensado", "cuanto tiene pensado", "cuanto estas presupuestando", "cuanto esta presupuestando", "con cuanto cuentas", "con cuanto cuenta", "cuanto piensas invertir",
    "cuanto piensa invertir", "cuanto dispones", "cuanto dispone", "cuanto podrias", "cuanto podria", "cuanto tendrias", "cuanto tendria", "de cuanto es tu presupuesto",
];

/// Ya se le preguntó cuánto tiene, siguió escribiendo y no lo dijo. No se le insiste: a uno de otra provincia se le preguntó cuatro veces en una hora, no le alcanzaba y se
/// fue (un cliente real, 23-dic). Medido en las charlas del negocio: después de esa pregunta deja de escribir la mitad.
pub(crate) fn no_quiso_decir_cuanto(s: &Situacion) -> bool {
    let lo_ultimo = s.historia.first().map_or(0, |l| l.fecha);
    let antes = &s.historia[hilo::de_ahora(s.historia).len()..];
    let reciente = |l: &&orbita_datos::flujos::Linea| l.fecha == 0 || lo_ultimo - l.fecha < 4 * 86_400;
    antes.iter().take_while(reciente).filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).flat_map(natural::oraciones).any(|o| de_que(&o) == Some(Que::Dinero))
}
/// Ya no puede ese día, o quiere otro: ahí sí se conversa de nuevo.
const LO_MUEVE: [&str; 14] = [
    "no puedo", "no podre", "no voy a poder", "no alcanzo", "no voy a", "no pude", "no fui", "no ire", "otro dia", "cambi", "poster", "complic", "imposible", "mejor el",
];

/// Quita las oraciones que sobran, con el «así te ayudo…» que les seguía. Devuelve cómo queda y qué párrafos se fueron enteros.
fn quitar(texto: &str, sobra: impl Fn(&str) -> bool) -> (String, Vec<usize>) {
    let mut fuera = vec![];
    let mut quedan = vec![];
    for (n, p) in texto.split("\n\n").enumerate() {
        let mut antes_se_fue = false;
        let lineas: Vec<String> = p
            .lines()
            .map(|l| {
                let v: Vec<String> = natural::oraciones(l)
                    .into_iter()
                    .filter(|o| {
                        // «¿Te gustó alguno? Dime cuál y te cuento más»: lo que seguía a la pregunta se va con ella.
                        let va = !(sobra(o) || (antes_se_fue && ["Así ", "Dime ", "Dígame "].iter().any(|x| o.starts_with(x))));
                        antes_se_fue = !va;
                        va
                    })
                    .collect();
                v.join(" ")
            })
            .filter(|l| !l.is_empty())
            .collect();
        if lineas.is_empty() { fuera.push(n) } else { quedan.push(lineas.join("\n")) }
    }
    (quedan.join("\n\n"), fuera)
}

pub(crate) fn sin_preguntar_lo_sabido(mut c: Contestacion, s: &Situacion) -> Contestacion {
    if c.omitida.is_some() || c.texto.is_empty() {
        return c;
    }
    let (hoy, _) = s.ajustes.local(s.ahora);
    let t = normalizar(&hilo::de_ahora(s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect::<Vec<_>>().join(" "));
    let lo_mueve = LO_MUEVE.iter().any(|x| t.contains(x)) || !dias_que_nombra(&t, hoy).is_empty();
    // El día que quedó en venir, si no se está poniendo otro ahora mismo.
    let dia = s.cita.map(|(para, _)| s.ajustes.local(para).0).filter(|d| *d >= hoy && c.cita.is_none() && !lo_mueve);
    let dinero = recomendar::gusto(s.historia).dinero.is_some() || no_quiso_decir_cuanto(s);
    let sabido = |o: &str| match de_que(o) {
        // Si en esta misma respuesta ya se le espera un día, preguntarle cuándo viene es no haberlo leído.
        Some(Que::Dia | Que::Venir) => dia.is_some() || c.cita.is_some(),
        Some(Que::Dinero) => dinero,
        _ => false,
    };
    // Un «sí» no contesta «¿qué día?»: ahí sí se le vuelve a preguntar. Y con carros nuevos al frente, «¿cuál te gusta?» es otra pregunta.
    let pide = detectar_juntos(&hilo::de_ahora(s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect::<Vec<_>>());
    let ensena = matches!(c.adjunto, Some(Adjunto::Catalogo | Adjunto::Todas | Adjunto::Opciones(_) | Adjunto::Economicos(_)));
    // Contestó la hora o el día: lo que sigue ya es otra pregunta.
    let contesto = orbita_intenciones::cuando::cuando(&t, hoy).is_some_and(|c| c.minuto.is_some() || c.dia.is_some());
    let antes = if ensena || contesto || (!pide.is_empty() && pide.iter().all(|i| i.es_social())) { vec![] } else { recien_preguntado(s) };
    // «No pude ir, se me complicó»: hay que ponerle otro día, aunque se le acabe de preguntar si vino.
    let antes: Vec<Que> = antes.into_iter().filter(|q| !(lo_mueve && matches!(q, Que::Dia | Que::Venir))).collect();
    let (mut texto, mut fuera) = quitar(&c.texto, sabido);
    // Lo mismo que se le acaba de preguntar tampoco se repite, si queda algo más que decirle.
    let (sin_repetir, otros) = quitar(&c.texto, |o| sabido(o) || de_que(o).is_some_and(|q| antes.contains(&q)));
    if !sin_repetir.is_empty() {
        (texto, fuera) = (sin_repetir, otros);
    }
    if texto == c.texto {
        return c;
    }
    // Lo que queda no dice nada: «qué bueno», «aquí estoy». Si se le preguntaba el día, que avise cuándo viene; lo demás se deja como estaba (24-dic).
    if solo_relleno(&texto) && c.adjunto.is_none() {
        let del_dia = natural::oraciones(&c.texto).iter().any(|o| matches!(de_que(o), Some(Que::Dia | Que::Venir)));
        let avisa = (del_dia && dia.is_none() && c.cita.is_none() && pide.iter().all(|i| i.es_social() || matches!(i, Intencion::Visita | Intencion::Dia)))
            .then(|| frase("me_avisas_el_dia", s, &[("{trato}", promesas::trato(s.historia).0)]).filter(|x| !ya_escrita(&x.0, s)))
            .flatten();
        return match avisa {
            Some((texto, gancho)) => Contestacion { texto, gancho, citas: vec![], ..c },
            None => c,
        };
    }
    if !texto.is_empty() || c.adjunto.is_some() {
        c.texto = texto;
        let mut n = 0;
        c.citas.retain(|_| {
            n += 1;
            !fuera.contains(&(n - 1))
        });
        return c;
    }
    // Solo se le preguntaba eso. Si ya se sabe el día, se le espera; y si también se le dijo, no hay nada nuevo que decirle.
    let (trato, _) = promesas::trato(s.historia);
    let Some(dia) = dia else { return sin_insistir(c, s) };
    let datos = [("{trato}", trato), ("{dia}", &*decir_dia(dia, hoy))];
    match ["te_espero", "agradece"].iter().find_map(|k| frase(k, s, &datos).filter(|x| !ya_escrita(&x.0, s))) {
        Some((texto, gancho)) => Contestacion { texto, gancho, citas: vec![], ..c },
        None => Contestacion { calma: true, etapa: c.etapa, ..omitir("Ya quedó en venir y no pide nada nuevo") },
    }
}

/// Dos o tres palabras de cortesía, y nada más.
fn solo_relleno(texto: &str) -> bool {
    const SON: [&str; 14] = ["que bueno", "con gusto", "perfecto", "aqui estoy", "claro", "claro que si", "listo", "dale", "por hoy ya estoy cerrando", "no te preocupes", "no se preocupe", "ya, aqui estoy", "tranquilo", "gracias"];
    !texto.is_empty() && natural::oraciones(texto).iter().all(|o| { let o = normalizar(o); let o = o.trim_matches(|c: char| !c.is_alphanumeric()); SON.iter().any(|x| o == *x || (o.starts_with(x) && o.split_whitespace().count() <= x.split_whitespace().count() + 2)) })
}

/// Lo único que se le iba a decir era preguntarle otra vez cuánto tiene. En lugar de eso, un paso que sí puede dar: ver lo suyo, el carro del que se habla o escoger uno.
fn sin_insistir(c: Contestacion, s: &Situacion) -> Contestacion {
    if !natural::oraciones(&c.texto).iter().any(|o| de_que(o) == Some(Que::Dinero)) || !no_quiso_decir_cuanto(s) {
        return c;
    }
    let (trato, _) = promesas::trato(s.historia);
    let lejos = crate::viaje::vive_lejos(s);
    let suyo = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible").map(crate::catalogo::hablado).unwrap_or_default();
    let datos = [("{trato}", trato), ("{el_vehiculo}", suyo.as_str())];
    let da_el_suyo = crate::flujos::habla_del_suyo(s).then_some(if lejos { "manda_lo_tuyo" } else { "trae_lo_tuyo" });
    let del_que_mira = (!suyo.is_empty()).then_some(if lejos { "lejos_ese" } else { "invita_uno" });
    match [da_el_suyo, del_que_mira, Some("vio_los_carritos")].into_iter().flatten().find_map(|k| frase(k, s, &datos).filter(|x| !ya_escrita(&x.0, s))) {
        Some((texto, gancho)) => Contestacion { texto, gancho, citas: vec![], ..c },
        None => c,
    }
}

/// Pide ver todo, o dijo que sí cuando se le ofreció.
pub(crate) fn lo_pide(s: &Situacion) -> bool {
    let suyos: Vec<&str> = s.historia.iter().skip_while(|l| l.propio).take_while(|l| !l.propio).filter_map(|l| l.texto.as_deref()).collect();
    let suyos: Vec<&str> = suyos.into_iter().rev().collect();
    let pide = detectar_juntos(&suyos);
    let t = format!(" {} ", normalizar(&suyos.join(" ")));
    let ofrecimos = || {
        let mios = s.historia.iter().skip_while(|l| l.propio).skip_while(|l| !l.propio).take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).map(normalizar);
        mios.into_iter().any(|t| t.contains('?') && ["carritos que tengo", "lo que tengo", "catalogo", "todos los carr", "todo lo que tengo"].iter().any(|x| t.contains(x)))
    };
    // Se le borraron los mensajes: ya no tiene lo que se le mandó.
    pide.contains(&Intencion::Catalogo) || suyos.iter().any(|t| orbita_intenciones::vendedor::perdio_los_mensajes(t)) || [" todos ", " todas ", " otra vez", " de nuevo", " nuevamente", " la lista"].iter().any(|x| t.contains(x)) || (pide.contains(&Intencion::Si) && ofrecimos())
}

/// Los carros que llegaron desde que lo vio todo. Las motos, solo si las pide: aquí no.
pub(crate) fn nuevos(s: &Situacion) -> Vec<i64> {
    s.visto.unwrap_or_default().iter().copied().filter(|id| s.vehiculos.iter().any(|v| v.id == *id && v.estado == "disponible" && !v.moto)).collect()
}

/// El catálogo completo se manda una sola vez. A quien ya lo vio, en PDF o en fotos, le van solo los que llegaron después; todo otra vez, únicamente si lo pide.
/// A uno se le mandaron 28 fotos dos días seguidos, la segunda minutos después de pedir un solo carro (regla principal del dueño, 24-dic).
/// La ficha del que se está hablando, si nunca se le mandó ni se le nombró.
fn su_ficha(s: &Situacion, c: &Contestacion) -> Option<Contestacion> {
    let v = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible")?;
    let ficha = Adjunto::Vehiculo(v.id);
    let nombre = normalizar(&v.nombre);
    if s.dichos.contains(&crate::flujos::nombre(&ficha, s.vehiculos)) || s.historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).any(|t| normalizar(t).contains(&nombre)) {
        return None;
    }
    let (texto, gancho) = frase("si_de_esa_marca", s, &[("{trato}", promesas::trato(s.historia).0), ("{el_vehiculo}", crate::catalogo::hablado(v).as_str())]).filter(|x| !ya_escrita(&x.0, s))?;
    Some(Contestacion { texto, gancho, adjunto: Some(ficha), citas: vec![], ..c.clone() })
}

pub(crate) fn sin_repetir_el_catalogo(c: Contestacion, s: &Situacion) -> Contestacion {
    // El que ya escogió: con ese se cierra, aunque hayan llegado otros o nunca haya visto todo.
    let uno = hilo::el_de_ahora(s.historia, s.vehiculos).is_some_and(|v| v.estado == "disponible");
    if (s.visto.is_none() && !uno) || c.omitida.is_some() || !matches!(c.adjunto, Some(Adjunto::Catalogo | Adjunto::Todas)) || lo_pide(s) {
        return c;
    }
    // Lo que contesta otra cosa («ese ya está reservado») se queda.
    const DEL_CATALOGO: [&str; 9] = ["carritos que tengo", "carros que tengo", "fotos de todos", "catalogo", "todos los carr", "cual te interesa", "cual te gusto", "cual le interesa", "estos son"];
    let queda: Vec<&str> = c.texto.split("\n\n").filter(|p| !p.trim().is_empty() && !DEL_CATALOGO.iter().any(|x| normalizar(p).contains(x)) && normalizar(p) != normalizar(&s.ajustes.disponibles)).collect();
    let queda = queda.join("\n\n");
    let (trato, _) = promesas::trato(s.historia);
    let di = |clave: &str| frase(clave, s, &[("{trato}", trato)]).filter(|x| !ya_escrita(&x.0, s));
    let junta = |t: String| if queda.is_empty() { t } else { format!("{queda}\n\n{t}") };
    let van = nuevos(s);
    let c = Contestacion { adjunto: None, citas: vec![], ..c };
    if !uno
        && !van.is_empty()
        && let Some((texto, gancho)) = di("solo_los_nuevos")
    {
        return Contestacion { texto: junta(texto), gancho, adjunto: Some(Adjunto::Opciones(van)), ..c };
    }
    // Lo nombró y todavía no se le ha enseñado: primero su ficha. A «¿tienen jeep patriot?» se le hablaba de un descuento (25-dic).
    if queda.is_empty() && let Some(c) = su_ficha(s, &c) {
        return c;
    }
    // Habla de uno: se cierra con ese, hacia el día de la visita. Si no, cuál le gustó de los que vio.
    let claves = if uno { ["cierra_con_ese", "vio_los_carritos"] } else { ["vio_los_carritos", "ya_vio_todo"] };
    match claves.iter().find_map(|k| di(k)) {
        Some((texto, gancho)) => Contestacion { texto: junta(texto), gancho, ..c },
        None if !queda.is_empty() => Contestacion { texto: queda, ..c },
        None => Contestacion { calma: true, ..omitir("Ya vio todos los carros y no ha llegado ninguno nuevo") },
    }
}
