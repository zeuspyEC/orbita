//! Lo que se revisa según la hora y según lo que ya se le mandó: fuera del horario de atención solo se da información, la ubicación va con la visita, y lo mismo no se
//! repite en el mismo día (dueño, 25-dic). Y qué vehículos ofrece cada mensaje, para confirmarlos justo antes de mandarlo.

use std::sync::LazyLock;

use orbita_datos::catalogo::Vehiculo;
use orbita_datos::envios::Archivo;
use orbita_datos::flujos::{Ajustes, Linea};
use orbita_intenciones::cuando::{decir_dia, decir_hora};
use orbita_intenciones::{Intencion, Regex, detectar_juntos, normalizar, patron};

use crate::flujos::{Contestacion, Situacion, frase, ya_escrita};
use crate::sabido::{Que, de_que};
use crate::{catalogo, frases, hilo, natural, promesas};

/// «todos los días de 8:30 a 17:30», «de lunes a sábado de 8:30 a 17:30»: sale de los ajustes.
pub(crate) fn de_atencion(a: &Ajustes) -> String {
    const DIAS: [&str; 7] = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"];
    let mut d: Vec<usize> = a.dias.iter().filter_map(|d| usize::try_from(d - 1).ok()).filter(|d| *d < 7).collect();
    d.sort_unstable();
    d.dedup();
    let dias = match d[..] {
        [] | [_, _, _, _, _, _, _] => "todos los días".to_owned(),
        [x] => format!("los {}", DIAS[x]),
        [a, .., b] if d.len() > 2 && b - a + 1 == d.len() => format!("de {} a {}", DIAS[a], DIAS[b]),
        [ref antes @ .., b] => format!("{} y {}", antes.iter().map(|x| DIAS[*x]).collect::<Vec<_>>().join(", "), DIAS[b]),
    };
    format!("{dias} de {} a {}", decir_hora(a.citas_desde), decir_hora(a.citas_hasta))
}

/// Lo que se le dice fuera de horario, como lo escribió el dueño en Ajustes.
pub(crate) fn respaldo(a: &Ajustes) -> String {
    a.respaldo_noche.replace("{horario}", &de_atencion(a))
}

/// Cuenta como ya dicho: fue hoy (o hace unas horas), o todavía no ha contestado a eso. De un día para otro sí se puede repetir lo que vuelve a tener sentido.
pub(crate) fn sigue_dicho(l: &Linea, sin_respuesta: bool, ahora: i64, zona: i32) -> bool {
    let dia = |f: i64| (f.div_euclid(60) + i64::from(zona)).div_euclid(1440);
    sin_respuesta || l.fecha == 0 || dia(l.fecha) == dia(ahora) || ahora - l.fecha < 10 * 3600
}

/// La conversación sin lo nuestro de otros días: es con lo que se compara para no repetirse.
pub(crate) fn lo_de_hoy(historia: &[Linea], zona: i32) -> Vec<Linea> {
    let sin_respuesta = historia.first().is_some_and(|l| l.propio);
    let ahora = historia.first().map_or(0, |l| l.fecha);
    historia.iter().filter(|l| !l.propio || sigue_dicho(l, sin_respuesta, ahora, zona)).cloned().collect()
}

// ───────────── La ubicación, con la visita ─────────────

/// La dirección exacta, en cualquiera de sus versiones.
fn direcciones(s: &Situacion) -> Vec<String> {
    frases::de("direccion", s.frases).split("\n---").map(|d| normalizar(d.trim())).filter(|d| !d.is_empty()).collect()
}

fn es_la_direccion(t: &str, d: &[String]) -> bool {
    let t = normalizar(t);
    d.iter().any(|d| t.contains(d.as_str()))
}

/// Lo último que se le mandó fue la ubicación, y no ha contestado.
pub(crate) fn quedo_en_la_ubicacion(s: &Situacion) -> bool {
    let d = direcciones(s);
    s.historia.iter().take_while(|l| l.propio).take(4).any(|l| l.tipo == "ubicacion" || l.texto.as_deref().is_some_and(|t| es_la_direccion(t, &d)))
}

/// La dirección va junto con la visita: si la pide sin decir qué día viene, primero se le dice el sector y se le pregunta el día. Si insiste, se le manda.
/// El mismo día no se le manda dos veces.
pub(crate) fn con_la_visita(c: Contestacion, s: &Situacion) -> Contestacion {
    let d = direcciones(s);
    if c.omitida.is_some() || !es_la_direccion(&c.texto, &d) {
        return c;
    }
    let trato = [("{trato}", promesas::trato(s.historia).0)];
    let ya_viene = c.aviso.as_deref().is_some_and(|a| ["Ya viene", "Dice que viene"].iter().any(|x| a.contains(x)));
    let (pendientes, antes) = s.historia.split_at(hilo::de_ahora(s.historia).len());
    let suyos: Vec<&str> = pendientes.iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    let la_pide = detectar_juntos(&suyos).contains(&Intencion::Ubicacion);
    let ya_la_tiene = antes.iter().any(|l| l.propio && sigue_dicho(l, false, s.ahora, s.ajustes.zona) && l.texto.as_deref().is_some_and(|t| es_la_direccion(t, &d)));
    let pide_antes = antes.iter().filter(|l| !l.propio && sigue_dicho(l, false, s.ahora, s.ajustes.zona)).filter_map(|l| l.texto.as_deref()).any(|t| orbita_intenciones::detectar(t).contains(&Intencion::Ubicacion));
    // «Voy mañana, ¿dónde están?»: el día ya lo dijo, aunque falte la hora. Volver a preguntárselo es no haberlo leído (25-dic).
    let (hoy, _) = s.ajustes.local(s.ahora);
    let lo_dijo = suyos.iter().any(|t| { let t = normalizar(t); crate::flujos::piensa_venir(&t) && !t.contains("no puedo") && orbita_intenciones::cuando::dias_que_nombra(&t, hoy).iter().any(|d| *d >= hoy) });
    let con_dia = c.cita.is_some() || s.cita.is_some() || lo_dijo;
    // Ya está llegando, o pregunta cómo se llega: la necesita ahora.
    static LLEGANDO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(ya estoy|estoy (en|por|cerca|afuera|llegando)|voy saliendo|ya (salgo|voy|llego)|como (llego|hago para llegar|voy|se llega)|me (demoro|bajo|quedo)|por donde (es|queda|entro)|de ahi como)\b"));
    let ya_viene = ya_viene || suyos.iter().any(|t| LLEGANDO.is_match(&normalizar(t)));
    // Ya se le preguntó qué día viene, y contesta pidiendo dónde es: preguntarle otra vez cansa. Con esa pregunta ya hecha, va.
    let ya_se_le_pregunto = antes.iter().take_while(|l| l.propio).take(4).filter_map(|l| l.texto.as_deref()).flat_map(natural::oraciones).any(|o| matches!(de_que(&o), Some(Que::Dia | Que::Venir | Que::Hora)));
    // Lo que no es la dirección ni «al llegar pregunta por…».
    let otros = |sin_el_dia: bool| -> Vec<String> {
        c.texto
            .split("\n\n")
            .filter(|p| !es_la_direccion(p, &d) && !["pregunta por", "pregunte por"].iter().any(|x| normalizar(p).contains(x)))
            .filter(|p| !sin_el_dia || !natural::oraciones(p).iter().any(|o| o.trim_end().ends_with('?') && matches!(de_que(o), Some(Que::Dia | Que::Venir | Que::Hora))))
            .map(str::to_owned)
            .collect()
    };
    let cambia = |clave: &str, sector: Option<String>| {
        let (texto, gancho) = frase(clave, s, &trato)?;
        let mut p = otros(true);
        p.extend(sector);
        p.push(texto);
        Some(Contestacion { texto: p.join("\n\n"), gancho, citas: vec![], ..c.clone() })
    };
    // Ese todavía no se puede ver: ni la dirección ni qué día viene.
    if normalizar(&c.texto).contains("no se puede ver") {
        return Contestacion { texto: otros(true).join("\n\n"), citas: vec![], ..c };
    }
    if ya_la_tiene && la_pide && !ya_viene {
        return cambia(if con_dia { "ubicacion_ya_va_con_cita" } else { "ubicacion_ya_va" }, None).unwrap_or(c);
    }
    // De noche la visita no está confirmada todavía: el sector, y lo demás en la mañana.
    if ya_viene || (!s.solo_informa && (con_dia || ya_se_le_pregunto || (la_pide && pide_antes))) {
        // Va con el intento de cita: si no dice cuándo viene, que avise.
        // Si se le acaba de preguntar el día y la pide por primera vez, con esa pregunta basta.
        let sin_dia = !ya_viene && !con_dia && (pide_antes || !ya_se_le_pregunto) && !natural::oraciones(&c.texto).iter().any(|o| matches!(de_que(o), Some(Que::Dia | Que::Venir | Que::Hora)));
        if sin_dia && let Some((t, _)) = frase("avisa_el_dia", s, &trato).filter(|x| !ya_escrita(&x.0, s)) {
            return Contestacion { texto: format!("{}\n\n{t}", c.texto), ..c };
        }
        return c;
    }
    let sector = s.respuestas.iter().filter(|r| r.tema == Intencion::Ubicacion.texto()).map(|r| r.texto.clone()).find(|t| !es_la_direccion(t, &d) && !ya_escrita(t, s));
    if con_dia {
        let mut p = otros(false);
        p.extend(sector);
        return Contestacion { texto: p.join("\n\n"), citas: vec![], ..c };
    }
    cambia("ubicacion_primero", sector).unwrap_or(c)
}

// ───────────── Fuera de horario ─────────────

/// Promete una visita, un precio o un negocio: de noche no.
fn compromete(oracion: &str) -> bool {
    if matches!(de_que(oracion), Some(Que::Venir | Que::Dia | Que::Hora)) {
        return true;
    }
    let o = format!(" {} ", orbita_intenciones::limpiar(oracion));
    [
        " te espero ", " le espero ", " ven a ", " venga a ", " ven manana ", " venga manana ", " ven hoy ", " venga hoy ", " visitame ", " visiteme ", " traelo ", " traigalo ", " traela ", " traigala ", " te ayudo con un descuento ",
        " le ayudo con un descuento ", " te lo dejo en ", " se lo dejo en ", " te puedo dejar ", " le puedo dejar ", " te lo reservo ", " se lo reservo ", " ven y ", " venga y ", " al llegar ",
    ]
    .iter()
    .any(|x| o.contains(x))
}

/// Fuera del horario de atención también se contesta, pero solo información: ni se cierra un negocio ni se promete una visita. Lo que no se sabe tampoco se calla: se le
/// dice el horario y que escriba en la mañana.
pub(crate) fn de_noche(c: Contestacion, s: &Situacion) -> Contestacion {
    // Insiste en el último precio: esa espera corre igual, y al cumplirse se le contesta a la hora que sea.
    if !s.solo_informa || c.pausa || c.aparta.is_some() {
        return c;
    }
    let trato = promesas::trato(s.historia).0;
    let aviso = respaldo(s.ajustes);
    // Si ya se le está diciendo a qué hora se abre, no se repite.
    let dice_la_hora = c.texto.contains(&decir_hora(s.ajustes.citas_desde)) || c.texto.contains("{abre}");
    let del_horario = || Some(aviso.clone()).filter(|t| !ya_escrita(t, s));
    let di = |clave: &str, mas: &[(&str, &str)]| {
        let datos: Vec<(&str, &str)> = [("{trato}", trato)].into_iter().chain(mas.iter().copied()).collect();
        frase(clave, s, &datos).map(|x| x.0).filter(|t| !ya_escrita(t, s))
    };
    if c.omitida.is_some() {
        // Dio las gracias, se ríe, se despide: no espera nada.
        if c.ayuda.is_none() {
            return c;
        }
        let p: Vec<String> = di("noche_confirmo", &[]).into_iter().chain(del_horario()).collect();
        return if p.is_empty() { c } else { Contestacion { omitida: None, texto: p.join("\n\n"), adjunto: None, gancho: None, etapa: c.etapa.or(Some("interesado")), ..c } };
    }
    let en_lugar = if c.rebaja.is_some() {
        di("noche_precio", &[])
    } else if let Some((dia, _)) = c.cita {
        di("noche_cita", &[("{dia}", &decir_dia(dia, s.ajustes.local(s.ahora).0))])
    } else if c.texto.contains("{cuenta}") {
        di("noche_trato", &[])
    } else {
        None
    };
    if let Some(t) = en_lugar {
        let p: Vec<String> = std::iter::once(t).chain(del_horario()).collect();
        return Contestacion { texto: p.join("\n\n"), adjunto: None, gancho: None, rebaja: None, citas: vec![], ..c };
    }
    let mut quito = false;
    let mut p: Vec<String> = vec![];
    for parrafo in c.texto.split("\n\n") {
        let (fuera, queda): (Vec<String>, Vec<String>) = natural::oraciones(parrafo).into_iter().partition(|o| compromete(o));
        if fuera.is_empty() {
            p.push(parrafo.to_owned());
            continue;
        }
        quito = true;
        if !queda.is_empty() {
            p.push(queda.join(" "));
        }
    }
    if !quito {
        return Contestacion { rebaja: None, ..c };
    }
    if !dice_la_hora || p.is_empty() {
        p.extend(del_horario());
    }
    if p.is_empty() {
        p.extend(di("noche_confirmo", &[]));
    }
    // Todo era una invitación y ya se le dijo el horario: se deja la respuesta, antes que callar.
    if p.is_empty() {
        return Contestacion { rebaja: None, ..c };
    }
    Contestacion { texto: p.join("\n\n"), citas: vec![], rebaja: None, ..c }
}

// ───────────── Lo que ofrece cada mensaje ─────────────

/// Qué vehículos ofrece cada mensaje. Al ir a mandarlo se confirma que sigan disponibles; si alguno ya no es seguro, en su lugar va `si_cae`.
pub(crate) fn que_ofrece(piezas: &[(String, Option<Archivo>)], v: &[Vehiculo], conversado: Option<i64>, s: &Situacion) -> Vec<(Vec<i64>, String)> {
    let libres: Vec<&Vehiculo> = v.iter().filter(|x| x.estado == "disponible").collect();
    let suyo = conversado.and_then(|id| libres.iter().find(|x| x.id == id).copied());
    let trato = promesas::trato(s.historia).0;
    // Afirma que está, le pone precio o lo invita a verlo, sin decir cuál: es del que se hablaba.
    const DE_ESE: [&str; 14] = ["disponible", "lo tengo", "la tengo", "te lo dejo", "se lo dejo", "verlo", "verla", "$", "te espero", "le espero", "lo tenemos", "la tenemos", "sigue aqui", "esta en el patio"];
    piezas
        .iter()
        .map(|(texto, archivo)| {
            let t = normalizar(texto);
            let del_archivo = archivo.as_ref().map(|a| normalizar(a.nombre.rsplit_once('.').map_or(a.nombre.as_str(), |x| x.0))).unwrap_or_default();
            let mut ids: Vec<i64> = libres
                .iter()
                .filter(|x| {
                    let n = normalizar(&catalogo::corto(x));
                    del_archivo.contains(&n) || t.contains(&n) || t.contains(&normalizar(&x.nombre))
                })
                .map(|x| x.id)
                .collect();
            if ids.is_empty() && archivo.is_none() && let Some(x) = suyo.filter(|x| t.contains(&normalizar(&catalogo::hablado(x))) || DE_ESE.iter().any(|d| t.contains(d))) {
                ids.push(x.id);
            }
            let cual = match ids[..] {
                [id] => libres.iter().find(|x| x.id == id).map(|x| catalogo::sin_confundir(x, v)),
                _ => None,
            };
            let si_cae = if ids.is_empty() {
                None
            } else if let Some(n) = &cual {
                frase("confirmo_si_sigue", s, &[("{trato}", trato), ("{el_vehiculo}", n)])
            } else {
                frase("confirmo_cuales_siguen", s, &[("{trato}", trato)])
            };
            (ids, si_cae.map(|x| x.0).unwrap_or_default())
        })
        .collect()
}
