//! A quién volver a escribirle, cuándo, con qué y cuándo parar. Todo lo que sale sin que el cliente acabe de escribir se decide
//! aquí: seguimientos, visitas y avisos de lo que llegó; y las aperturas (`campanas.rs`) esperan el mismo turno. El plan, las
//! reglas (S1 a S11) y sus números están en `docs/SEGUIMIENTO.md`.
//!
//! La agenda no se guarda: se calcula cada vez con lo que hay. Así nunca queda una lista vieja diciendo algo que ya no va.

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, State};
use orbita_datos::catalogo::Vehiculo;
use orbita_datos::flujos::{self, Ajustes, Linea, Regla};
use orbita_datos::seguimiento::{self, Posible, Toque};
use orbita_datos::sqlx::{self, PgPool};
use orbita_intenciones::{Intencion, detectar};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::flujos::{Adjunto, Contestacion, Negocio, Situacion, frase};
use crate::{Carpetas, Estado, Fallo, Yo, al_dia, campanas, catalogo, citas, flujos as motor, interes, recomendar};

const HORA: i64 = 3600;
/// Al que se le notan ganas se le escribe antes que a los demás, pero nunca el mismo día: después de invitarlo se espera a que escriba
/// (dueño, 22-dic). El primer día contesta la mitad; después de tres, casi nadie (medido).
const PRONTO: [i64; 3] = [20, 48, 96];
/// Pasado este tiempo de la hora prevista, el toque ya no viene al caso.
const CADUCA: i64 = 48 * HORA;
const AGOTADO: &str = "Ya se le escribió lo suficiente";
/// A quien volvimos a escribir nosotros y no contestó no se le insiste. El 23-dic, un cliente callado desde hacía un mes recibió tres mensajes en
/// un día; ya había comprado, y pidió que no le escribieran más (dueño, 24-dic: «va a ser molestoso»).
const NO_INSISTIR: &str = "Le volvimos a escribir y no contestó: no se le insiste";
/// Aunque llegue justo lo que buscaba, a quien no contestó lo último que le escribimos se le deja descansar.
const DESCANSO: i64 = 15 * 24 * HORA;
/// Preguntarle cuándo viene a quien solo quiere un carro que no hay es molestarlo (dueño, 22-dic).
const PUNTUAL: &str = "Busca algo que no hay: se le escribe cuando llegue uno así";

/// Lo siguiente que se le escribiría a un cliente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub conversacion: i64,
    pub conexion: i64,
    pub cliente: Option<String>,
    pub mensaje: i64,
    pub clase: &'static str,
    /// Quién va primero cuando varios tocan a la vez.
    pub orden: u8,
    /// Segundos desde 1970.
    pub para: i64,
    /// Por qué, para el dueño.
    pub por: String,
    pub regla: Option<i64>,
    pub vehiculo: Option<i64>,
    /// Los recién llegados que todavía no ha visto.
    pub nuevos: Vec<i64>,
    pub cita: Option<i64>,
    /// Para cuándo era, en segundos desde 1970.
    pub cita_para: Option<i64>,
    pub interes: i32,
    pub responde: bool,
    /// Dejó dicho que hablaban ese día.
    pub quedamos: bool,
}

/// Qué le toca a este cliente, o por qué no le toca nada.
pub fn planear(p: &Posible, a: &Ajustes, reglas: &[Regla], ahora: i64) -> Result<Plan, &'static str> {
    let plan = |clase, orden, para, por: String| Plan {
        conversacion: p.conversacion,
        conexion: p.conexion,
        cliente: p.cliente.clone(),
        mensaje: p.mensaje,
        clase,
        orden,
        para,
        por,
        regla: None,
        vehiculo: None,
        nuevos: vec![],
        cita: p.cita,
        cita_para: p.cita_para,
        interes: p.interes,
        responde: p.responde,
        quedamos: false,
    };
    // La visita manda sobre todo lo demás.
    if let (Some(para), Some(estado)) = (p.cita_para, p.cita_estado.as_deref()) {
        // Ese día no se va a atender: se le avisa ya, antes de que salga de su casa, y se le propone otro (dueño, 23-dic).
        if matches!(estado, "confirmada" | "por_confirmar") && para > ahora && a.cerrado(a.local(para).0).is_some() {
            return Ok(plan("cerrado", 0, ahora, "Ese día no se atiende: se le avisa y se le propone otro".into()));
        }
        // Lo de esos días, solo esos días; ofrecerle otro, hasta diez.
        let reciente = ahora - para < 4 * 24 * HORA;
        // Se le preguntó, o le escribió el dueño, y sigue sin saberse de él. Se quedaba callado para siempre. Unos días después, y entre semana, se le ofrece otro día,
        // sin reclamarle nada. Una sola vez (dueño, 25-dic).
        let segunda = || {
            let dijo = p.suyo.as_deref().map(detectar).unwrap_or_default();
            if p.cita_segunda {
                return Err("Se le ofreció otro día y no contestó: no se le insiste");
            }
            if !p.propio {
                return Err("Fue el último en escribir: primero se le contesta");
            }
            if p.espera {
                return Err("Espera a una persona");
            }
            if !p.llega {
                return Err("No le están llegando los mensajes");
            }
            if p.reabierto || dijo.contains(&Intencion::Descarte) || dijo[..] == [Intencion::No] {
                return Err("Dijo que no le interesa");
            }
            let (mut dia, _) = a.local(p.ultimo_en.max(para) + 48 * HORA);
            // El sábado y el domingo pasan al lunes.
            dia += match (dia + 3).rem_euclid(7) { 5 => 2, 6 => 1, _ => 0 };
            Ok(plan("segunda", 1, a_su_hora(a.instante(dia, a.iniciativa_desde + 60), p.suele, a, p.conversacion), "No se supo si vino: ofrecerle otro día".into()))
        };
        match estado {
            // La noche anterior y el mismo día (dueño, 22-dic). No se le recuerda lo que se acaba de hablar.
            "confirmada" if para > ahora => {
                let (dia, minuto) = a.local(para);
                let acordada = p.cita_acordada.unwrap_or(0);
                // Sin hora, esa mañana; con hora, un par de horas antes, o al abrir si es a primera hora.
                let ese_dia = a.instante(dia, if p.cita_sin_hora { a.iniciativa_desde + 30 } else { (minuto - 120).max(a.iniciativa_desde) });
                let noche = a.instante(dia - 1, a.iniciativa_hasta - 60);
                if !p.cita_vispera && ahora < ese_dia && noche > acordada + 3 * HORA {
                    return Ok(plan("vispera", 0, noche, "Recordarle la noche anterior que lo espero".into()));
                }
                if !p.cita_hecha && ese_dia > acordada + 2 * HORA {
                    return Ok(plan("recordar", 0, ese_dia, "Recordarle su visita el mismo día".into()));
                }
                return Err("Tiene una visita por delante");
            }
            "por_confirmar" if para > ahora => return Err("Tiene una visita por delante"),
            // Nadie anotó si vino, y nadie habló con él después: esa misma noche se le pregunta, y si no pudo se vuelve a agendar.
            "confirmada" if !p.cita_hecha && p.ultimo_en < para && reciente => {
                let (dia, _) = a.local(para);
                let noche = a.instante(dia, a.iniciativa_hasta - 60);
                // Si esa noche la PC estuvo apagada, a la mañana siguiente.
                let cuando = if ahora < noche + 2 * HORA { noche } else { a.instante(dia + 1, a.iniciativa_desde + 60) };
                return Ok(plan("paso", 1, a_su_hora(cuando.max(para), None, a, p.conversacion), "Pasó su visita y no se sabe si vino".into()));
            }
            "no_vino" if !p.cita_hecha && p.ultimo_en < para && reciente => return Ok(plan("no_vino", 1, a_su_hora(para + 3 * HORA, None, a, p.conversacion), "No llegó a su visita".into())),
            "confirmada" | "por_confirmar" | "no_vino" => return segunda(),
            "cumplida" if !p.cita_hecha && reciente => {
                let (dia, _) = a.local(para);
                let al_otro_dia = a.instante(dia + 1, a.iniciativa_desde + 120);
                return Ok(plan("despues", 1, a_su_hora(al_otro_dia, p.suele, a, p.conversacion), "Vino a ver y no se ha decidido".into()));
            }
            _ => {}
        }
    }
    if !p.propio {
        return Err("Fue el último en escribir: primero se le contesta");
    }
    // Lo último que pidió fue eso, y después solo saludó o dio las gracias.
    if let Some(m) = p.pedido
        && (p.suyo_id.is_none_or(|x| x <= m) || p.suyo.as_deref().is_some_and(|t| orbita_intenciones::solo_se_rie(t) || matches!(&detectar(t)[..], i @ [_, ..] if i.iter().all(|i| i.es_social()))))
    {
        return Err(PUNTUAL);
    }
    if p.espera {
        return Err("Espera a una persona");
    }
    if !p.llega {
        return Err("No le están llegando los mensajes");
    }
    let dijo = p.suyo.as_deref().map(detectar).unwrap_or_default();
    if dijo.contains(&Intencion::Descarte) || dijo[..] == [Intencion::No] {
        return Err("Dijo que no le interesa");
    }
    if p.reabierto {
        return Err(NO_INSISTIR);
    }
    // Nadie recibe más de dos seguidos sin haber contestado; tres, si se le notaban ganas de comprar.
    if p.seguidas >= if p.interes >= interes::LISTO { 3 } else { 2 } {
        return Err(AGOTADO);
    }
    let desde_que = p.ultimo_en.max(p.toque_en.unwrap_or(0));
    let mut q = if p.suyo_en.is_none() {
        // Le abrimos conversación y no contestó: una vez más, y nada más.
        if p.toques > 0 {
            return Err(AGOTADO);
        }
        plan("apertura", 6, desde_que + 48 * HORA, "No contestó cuando le escribimos".into())
    } else {
        // Se despidió, quedó en avisar o la llevaba una persona: se retoma a los días, no a las horas.
        let se_despidio = dijo.contains(&Intencion::Despues) || (!dijo.is_empty() && dijo.iter().all(|i| *i == Intencion::Cortesia));
        let con_calma = p.calma || !p.solo || se_despidio;
        let cuando = if con_calma { "retomar" } else { "silencio" };
        let mut lista: Vec<&Regla> = reglas.iter().filter(|r| r.activa && r.cuando == cuando && r.horas.is_some()).collect();
        lista.sort_by_key(|r| (r.horas, r.id));
        let (listo, mirando) = (p.interes >= interes::LISTO, p.interes < interes::MIRANDO - 10);
        let k = p.toques.max(0) as usize;
        if k >= if mirando { lista.len().min(1) } else { lista.len() } {
            return Err(AGOTADO);
        }
        let r = lista[k];
        let horas = i64::from(r.horas.unwrap_or(24));
        let (horas, orden, por) = match (con_calma, listo, mirando) {
            (false, true, _) => (horas.min(PRONTO[k.min(2)]), 2, "Se le notan ganas de comprar y dejó de escribir"),
            // Se despidió y se le notan ganas: al día siguiente, no a los tres.
            (true, true, _) => (horas.min(PRONTO[k.min(2)]), 3, "Se le notaban ganas y quedó pendiente"),
            (_, _, true) => (horas * 2, 7, "Solo estaba mirando"),
            (true, ..) => (horas, 5, "Quedó pendiente"),
            _ => (horas, 4, "Dejó de escribir"),
        };
        Plan { regla: Some(r.id), ..plan(cuando, orden, desde_que + horas * HORA, por.into()) }
    };
    let aplazado = p.desde.filter(|d| *d > q.para);
    q.para = aplazado.unwrap_or(q.para);
    q.quedamos = aplazado.is_some();
    // Con el que está listo no se espera a «su» hora: basta con que no sea de madrugada.
    q.para = a_su_hora(q.para, p.suele.filter(|_| q.orden != 2 && aplazado.is_none()), a, p.conversacion);
    if ahora - q.para > CADUCA {
        return Err("Ya pasó el momento");
    }
    Ok(q)
}

/// Mueve la hora a la que el cliente suele escribir (`suele`, en minutos de hora universal), si no lo atrasa más de medio día, y
/// siempre dentro del horario para escribir primero. `quien` reparte los minutos para que no salgan todos en punto.
fn a_su_hora(para: i64, suele: Option<i32>, a: &Ajustes, quien: i64) -> i64 {
    let (dia, minuto) = a.local(para);
    let (abre, cierra) = (a.iniciativa_desde, a.iniciativa_hasta);
    let suya = suele.map(|s| (s + a.zona).rem_euclid(1440)).filter(|m| (abre..cierra).contains(m));
    let destino = match suya {
        Some(s) if minuto <= s && s - minuto <= 720 => s,
        Some(s) if minuto > s + 120 && s + 1440 - minuto <= 720 => s + 1440,
        _ => minuto,
    };
    let (dia, minuto) = (dia + i64::from(destino / 1440), destino % 1440);
    let pico = quien.rem_euclid(23) as i32;
    if minuto < abre {
        a.instante(dia, abre + pico)
    } else if minuto >= cierra {
        a.instante(dia + 1, abre + pico)
    } else {
        a.instante(dia, minuto)
    }
}

/// La agenda completa: lo que sigue, por hora, y a quién no le toca nada y por qué.
pub struct Agenda {
    pub sigue: Vec<Plan>,
    pub detenidos: Vec<(i64, &'static str)>,
    /// Recibieron todos sus toques y pasó un día sin que contestaran.
    agotados: Vec<i64>,
}

pub(crate) async fn agenda(base: &PgPool, empresa: i64, n: &Negocio) -> sqlx::Result<Agenda> {
    let ahora = motor::ahora();
    let v = seguimiento::posibles(base, empresa).await?;
    let mut x = Agenda { sigue: vec![], detenidos: vec![], agotados: vec![] };
    for p in &v {
        match planear(p, &n.ajustes, &n.reglas, ahora) {
            Ok(q) => x.sigue.push(q),
            Err(m) => {
                x.detenidos.push((p.conversacion, m));
                if m == AGOTADO && p.toque_en.is_some_and(|t| ahora - t > 24 * HORA) {
                    x.agotados.push(p.conversacion);
                }
            }
        }
    }
    let buscan = orbita_datos::pedidos::abiertos(base, empresa).await?;
    // Llegó lo que buscaba: es la mejor razón para escribirle, aunque ya no le tocara nada.
    // Un carro con una falla que el dueño contó no se anuncia: se le explica a quien pregunte (dueño, 23-dic).
    let con_falla = |id: i64| n.saberes.iter().any(|x| x.vehiculo == Some(id) && (orbita_intenciones::vendedor::de_fallas(&x.pregunta) || orbita_intenciones::vendedor::de_fallas(&x.respuesta)));
    for id in seguimiento::recien_llegados(base, empresa).await? {
        let Some(nuevo) = n.vehiculos.iter().find(|x| x.id == id && !con_falla(x.id)) else { continue };
        for b in seguimiento::buscaban(base, empresa, id).await? {
            let Some(p) = v.iter().find(|p| p.conversacion == b.conversacion) else { continue };
            let impide = x.detenidos.iter().find(|d| d.0 == p.conversacion).map(|d| d.1);
            let puede = matches!(impide, None | Some(AGOTADO | NO_INSISTIR | "Ya pasó el momento" | PUNTUAL));
            // Si pidió algo preciso, solo eso: a quien quiere un Corsa de 3 puertas no se le ofrece el de 5.
            let mut suyos = buscan.iter().filter(|y| y.conversacion == b.conversacion).peekable();
            let es = if suyos.peek().is_some() { suyos.any(|y| crate::pedidos::cumple(&y.busca, nuevo)) } else { lo_buscaba(&b.dijo, nuevo) };
            // Ya se le escribió hoy y no ha contestado: otro mensaje a los tres minutos cansa (un cliente real, 23-dic).
            if ahora - p.ultimo_en < if p.reabierto || p.seguidas > 0 { DESCANSO } else { UNA_AL_DIA } {
                continue;
            }
            if !puede || !p.propio || x.sigue.iter().any(|q| q.conversacion == p.conversacion && q.orden < 3) || !es {
                continue;
            }
            x.sigue.retain(|q| q.conversacion != p.conversacion);
            x.detenidos.retain(|d| d.0 != p.conversacion);
            x.sigue.push(Plan {
                conversacion: p.conversacion,
                conexion: p.conexion,
                cliente: p.cliente.clone(),
                mensaje: p.mensaje,
                clase: "llego",
                orden: 3,
                para: a_su_hora(ahora, p.suele, &n.ajustes, p.conversacion),
                por: format!("Llegó {}, que es lo que buscaba", catalogo::hablado(nuevo)),
                regla: None,
                vehiculo: Some(id),
                nuevos: vec![],
                cita: None,
                cita_para: None,
                interes: p.interes,
                responde: p.responde,
                quedamos: false,
            });
        }
    }
    // Venía por un carro que ya no está, o esperaba un dato de él: se le dice antes de que pierda el viaje (dueño, 23-dic).
    if n.vehiculos.iter().any(|v| crate::salio::recien(v, ahora)) {
        for id in seguimiento::esperan_uno(base, empresa).await? {
            let Some(p) = v.iter().find(|p| p.conversacion == id && p.propio && p.llega) else { continue };
            let historia = flujos::historia(base, id).await?;
            let de_la_visita = orbita_datos::citas::vehiculo_de(base, id).await?;
            let salio = crate::salio::el_que_salio(&historia, &n.vehiculos, ahora).or_else(|| crate::salio::el_de_su_visita(&historia, &n.vehiculos, ahora, de_la_visita));
            let Some((suyo, true)) = salio.filter(|(v, _)| !crate::salio::quiza_es_suyo(&historia, v.salio_en.unwrap_or(ahora))) else { continue };
            // Ya tiene visita: no se le avisa. Que venga, y se lleva otro (dueño, 24-dic). El dueño sí se entera (`cerebro.rs`, `visitas_sin_su_carro`).
            if p.cita_para.is_some_and(|c| c > ahora) {
                continue;
            }
            x.sigue.retain(|q| q.conversacion != id);
            x.detenidos.retain(|d| d.0 != id);
            x.sigue.push(Plan {
                conversacion: id,
                conexion: p.conexion,
                cliente: p.cliente.clone(),
                mensaje: p.mensaje,
                clase: "negociado",
                orden: 0,
                para: ahora,
                por: format!("{} ya no está: se le avisa y se le muestran parecidos", catalogo::hablado(suyo)),
                regla: None,
                vehiculo: Some(suyo.id),
                nuevos: vec![],
                cita: None,
                cita_para: p.cita_para,
                interes: p.interes,
                responde: p.responde,
                quedamos: false,
            });
        }
    }
    // Llegaron varios que no ha visto: enseñárselos vale más que preguntarle otra vez si sigue interesado.
    for (id, nuevos) in seguimiento::novedades(base, empresa).await? {
        let nuevos: Vec<i64> = nuevos.into_iter().filter(|v| !con_falla(*v)).collect();
        if nuevos.is_empty() {
            continue;
        }
        let Some(p) = v.iter().find(|p| p.conversacion == id && p.propio && !p.espera) else { continue };
        let impide = x.detenidos.iter().find(|d| d.0 == id).map(|d| d.1);
        if !matches!(impide, None | Some(AGOTADO | "Ya pasó el momento")) || x.sigue.iter().any(|q| q.conversacion == id && q.orden <= 3) {
            continue;
        }
        x.sigue.retain(|q| q.conversacion != id);
        x.detenidos.retain(|d| d.0 != id);
        x.sigue.push(Plan {
            conversacion: id,
            conexion: p.conexion,
            cliente: p.cliente.clone(),
            mensaje: p.mensaje,
            clase: "novedades",
            // Primero a quienes se les notan más ganas.
            orden: if p.interes >= interes::LISTO { 3 } else { 4 },
            para: a_su_hora(ahora, p.suele, &n.ajustes, id),
            por: format!("Llegaron {} que no ha visto", nuevos.len()),
            regla: None,
            vehiculo: None,
            nuevos,
            cita: None,
            cita_para: None,
            interes: p.interes,
            responde: p.responde,
            quedamos: false,
        });
    }
    x.sigue.sort_by_key(|q| (q.para, q.orden));
    Ok(x)
}

/// Entre dos mensajes que Órbita manda por su cuenta a la misma persona, si no contesta.
const UNA_AL_DIA: i64 = 20 * HORA;

/// Nombró ese modelo, o esa marca sin decir nada que no le cuadre, o dijo con precisión cómo lo quería y este cumple.
fn lo_buscaba(dijo: &str, v: &Vehiculo) -> bool {
    const COLORES: [&str; 14] = ["gris", "plomo", "plateado", "blanco", "negro", "rojo", "azul", "verde", "amarillo", "dorado", "beige", "vino", "cafe", "celeste"];
    let lineas: Vec<&str> = dijo.lines().collect();
    let uno = std::slice::from_ref(v);
    if !catalogo::que_le_interesa(&lineas, None, uno).is_empty() {
        let modelo = Vehiculo { nombre: v.nombre.split_once(' ').map_or(v.nombre.clone(), |x| x.1.to_owned()), ..v.clone() };
        if !catalogo::que_le_interesa(&lineas, None, std::slice::from_ref(&modelo)).is_empty() {
            return true;
        }
        // «El Chevrolet gris», un carro: una camioneta azul de esa marca no es lo que buscaba (un cliente real, 23-dic).
        let t = orbita_intenciones::normalizar(dijo);
        let hay = |p: &str| t.split(|c: char| !c.is_alphanumeric()).any(|x| x == p);
        let color = v.color.as_deref().is_some_and(|suyo| COLORES.iter().any(|c| hay(c)) && !t.lines().any(|l| catalogo::de_color(l, suyo)));
        let clase = recomendar::clase(v).is_some_and(|c| ["carro", "carrito", "caro", "auto", "sedan"].iter().any(|x| hay(x)) && !t.contains(c));
        return !color && !clase;
    }
    let h: Vec<Linea> = lineas.iter().map(|t| Linea { texto: Some((*t).to_owned()), propio: false, tipo: "texto".into(), fecha: 0 }).collect();
    let g = recomendar::gusto(&h);
    g.cuanto_precisa() >= 2 && recomendar::ofrecer(&g, uno, &[]).is_some_and(|o| o.opciones.contains(&v.id))
}

/// Un paso: si algún número tiene el turno libre, le escribe a **una** persona. Primero a quien ya es cliente; si no le toca a
/// nadie, a la siguiente apertura.
pub async fn ronda(base: &PgPool, c: &Carpetas) -> sqlx::Result<()> {
    for empresa in flujos::empresas(base).await? {
        let libres = seguimiento::libres(base, empresa).await?;
        if libres.is_empty() {
            continue;
        }
        orbita_datos::citas::al_otro_dia(base, empresa).await?;
        let n = motor::negocio(base, empresa).await?;
        let ahora = motor::ahora();
        if !n.ajustes.con_iniciativa(ahora) {
            continue;
        }
        let mut x = agenda(base, empresa, &n).await?;
        // El día de Navidad y el de Año Nuevo solo se escribe a quien quedó en venir. A quien escribe se le contesta igual.
        // Si dijo que ese día sí atiende, es un día como los demás.
        let hoy = n.ajustes.local(ahora).0;
        if motor::es_fiesta(hoy) && !n.ajustes.especial(hoy).is_some_and(|e| e.atiende) {
            x.sigue.retain(|q| matches!(q.clase, "recordar" | "vispera" | "paso" | "cerrado" | "negociado"));
        }
        seguimiento::ordenar(base, &x.agotados).await?;
        for conexion in libres {
            let mut tocan: Vec<&Plan> = x.sigue.iter().filter(|q| q.conexion == conexion && q.para <= ahora).collect();
            tocan.sort_by_key(|q| (q.orden, q.para));
            let mut escrito = false;
            for q in tocan {
                // Si a ese no se le pudo escribir (cambió algo, no sonaba bien), el turno pasa al siguiente.
                if escribir(base, c, empresa, &n, q).await? && q.responde {
                    escrito = true;
                    break;
                }
            }
            // Después, los que ya esperaban respuesta y el dueño eligió contestar.
            if !escrito {
                al_dia::paso(base, c, &n, conexion).await?;
            }
        }
    }
    // Las aperturas esperan el mismo turno.
    campanas::ronda(base, c).await
}

/// Lo que se le diría.
fn decir(s: &Situacion, q: &Plan) -> Contestacion {
    let suyo = q.vehiculo.and_then(|id| s.vehiculos.iter().find(|v| v.id == id));
    let nombre = suyo.map(catalogo::hablado);
    let datos: Vec<(&str, &str)> = nombre.iter().map(|n| ("{el_vehiculo}", n.as_str())).collect();
    let hablaban = de_que_hablaban(s);
    let de_eso: Vec<(&str, &str)> = hablaban.iter().map(|n| ("{el_vehiculo}", n.as_str())).collect();
    let con = |clave: &str, datos: &[(&str, &str)]| {
        frase(clave, s, datos).map(|(texto, gancho)| Contestacion { texto, gancho: gancho.or(Some(clave.to_owned())), ..Default::default() })
    };
    let nada = || Contestacion { omitida: Some("No hay una frase nueva para decirle".into()), ..Default::default() };
    match q.clase {
        // Lo que miraba acaba de salir: eso es lo que hay que contarle, no preguntarle si le sigue gustando.
        "negociado" | "silencio" | "retomar" if let Some((v, true)) = crate::salio::el_que_salio(s.historia, s.vehiculos, s.ahora) => {
            crate::salio::avisar(s, v).unwrap_or_else(|| Contestacion { omitida: Some("Puede ser quien se llevó ese carro".into()), ..Default::default() })
        }
        "negociado" => nada(),
        "no_vino" => con("cita_no_vino", &[]).unwrap_or_else(nada),
        "cerrado" => {
            let (hoy, _) = s.ajustes.local(s.ahora);
            let dia = q.cita_para.map_or(hoy, |p| s.ajustes.local(p).0);
            let motivo = s.ajustes.cerrado(dia).and_then(|e| e.motivo.clone()).unwrap_or_default();
            con("cerrado_aviso", &[("{dia}", &orbita_intenciones::cuando::decir_dia(dia, hoy)), ("{motivo}", &motivo)]).map(|d| Contestacion { texto: d.texto.replace("\n\n\n\n", "\n\n"), ..d }).unwrap_or_else(nada)
        }
        "paso" => {
            let (hoy, _) = s.ajustes.local(s.ahora);
            // La noche del mismo día se dice «hoy»; si se pregunta después, qué día era.
            let dia = q.cita_para.map_or_else(|| "hoy".into(), |p| orbita_intenciones::cuando::decir_dia(s.ajustes.local(p).0, hoy));
            con("cita_paso", &[("{dia}", dia.as_str())]).unwrap_or_else(nada)
        }
        "segunda" => con("cita_segunda", &de_eso).unwrap_or_else(nada),
        // Ya contó qué le pareció.
        "despues" if s.historia.iter().take(30).filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).map(orbita_intenciones::normalizar).any(|t| t.contains("carrito fue el que mas") || t.contains("vaya avisando cuando lleguen")) => nada(),
        "despues" => con("cita_despues", &de_eso).unwrap_or_else(nada),
        "llego" => {
            // Preguntó por ese mismo cuando ya no estaba: «¿se acuerda de…?».
            let no_estaba = s.historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).map(orbita_intenciones::normalizar).any(|t| t.contains("reservad") || t.contains("se vendio"));
            let lo_nombro = suyo.is_some_and(|v| s.historia.iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).any(|t| !catalogo::que_le_interesa(&[t], None, std::slice::from_ref(v)).is_empty()));
            con(if no_estaba && lo_nombro { "volvio" } else { "llego" }, &datos).or_else(|| con("llego", &datos)).unwrap_or_else(nada)
        }
        "novedades" => {
            // Uno pudo venderse mientras tanto: solo los que siguen.
            let van: Vec<i64> = q.nuevos.iter().copied().filter(|id| s.vehiculos.iter().any(|v| v.id == *id && v.estado == "disponible")).collect();
            if van.len() < 2 {
                return nada();
            }
            con("novedades", &[]).map(|d| Contestacion { adjunto: Some(Adjunto::Opciones(van)), ..d }).unwrap_or_else(nada)
        }
        "apertura" => con("apertura_sin_respuesta", &[]).unwrap_or_else(nada),
        _ => {
            let Some(r) = s.reglas.iter().find(|r| Some(r.id) == q.regla) else { return nada() };
            if q.quedamos
                && let Some(d) = con("como_quedamos", &de_eso)
            {
                return d;
            }
            // Cada toque trae algo. Al segundo, uno parecido al que miraba, con su foto.
            if q.clase == "silencio"
                && s.historia.iter().take_while(|l| l.propio).count() > 0
                && ya_insistio(s)
                && let Some(otro) = uno_parecido(s)
                && let Some(d) = con("otro_parecido", &[("{el_vehiculo}", &catalogo::hablado(otro))])
            {
                return Contestacion { adjunto: Some(Adjunto::Opciones(vec![otro.id])), ..d };
            }
            if q.clase == "silencio" && s.interes >= interes::LISTO && !ya_insistio(s)
                && let Some(d) = con("listo_y_callado", &de_eso)
            {
                return d;
            }
            motor::insistir(s, r)
        }
    }
}

/// Cómo nombrar el vehículo del que se hablaba, si sigue disponible.
fn de_que_hablaban(s: &Situacion) -> Option<String> {
    let dijo: Vec<&str> = s.historia.iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).collect();
    catalogo::que_le_interesa(&dijo, None, s.vehiculos).into_iter().map(|x| x.0).find(|v| v.estado == "disponible").map(catalogo::hablado)
}

/// Lo último nuestro ya era un toque: hay más de un rato entre dos mensajes nuestros seguidos.
fn ya_insistio(s: &Situacion) -> bool {
    let mios: Vec<i64> = s.historia.iter().take_while(|l| l.propio).map(|l| l.fecha).collect();
    mios.windows(2).any(|w| w[0] - w[1] > 2 * HORA)
}

/// Otro que le puede servir y que todavía no se le ha mostrado.
fn uno_parecido<'a>(s: &Situacion<'a>) -> Option<&'a Vehiculo> {
    let dijo: Vec<&str> = s.historia.iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).collect();
    let miraba = catalogo::que_le_interesa(&dijo, None, s.vehiculos).into_iter().next()?.0;
    let mostrados: Vec<i64> =
        s.historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).flat_map(|t| catalogo::que_le_interesa(&[t], None, s.vehiculos)).map(|x| x.0.id).collect();
    catalogo::similares(miraba, s.vehiculos).into_iter().find(|v| v.id != miraba.id && !mostrados.contains(&v.id) && !v.fotos.is_empty())
}

async fn escribir(base: &PgPool, c: &Carpetas, empresa: i64, n: &Negocio, q: &Plan) -> sqlx::Result<bool> {
    let e = motor::escena(base, n, q.conversacion, q.responde).await?;
    let s = n.situacion(&e, false, q.mensaje.unsigned_abs() as usize);
    let d = if matches!(q.clase, "recordar" | "vispera") {
        let clave = if q.clase == "vispera" { "cita_vispera" } else { "cita_recordatorio" };
        match citas::vigente_con_texto(base, q.conversacion, clave).await? {
            Some(texto) => Contestacion { texto, gancho: Some(clave.into()), ..Default::default() },
            None => return Ok(false),
        }
    } else {
        decir(&s, q)
    };
    let (d, piezas) = motor::armar(base, c, n, empresa, q.conversacion, &e, d, q.responde).await?;
    let toque = Toque {
        empresa,
        conversacion: q.conversacion,
        clase: q.clase,
        regla: q.regla,
        vehiculo: q.vehiculo,
        mensaje: q.mensaje,
        cita: q.cita,
        responde: q.responde,
    };
    let ids: Vec<String> = (0..piezas.len()).map(|i| motor::externo(&format!("toque:{empresa}:{}:{}:{i}", q.conversacion, q.mensaje))).collect();
    let bien = d.omitida.is_none();
    Ok(seguimiento::escribir(base, &toque, &d, &ids, &piezas).await? && bien)
}

// ───────────── Rutas ─────────────

fn visible(q: &Plan) -> Value {
    json!({ "conversacion": q.conversacion, "cliente": q.cliente, "clase": q.clase, "para": q.para * 1000, "por": q.por, "interes": q.interes, "sale": q.responde })
}

/// Lo que sigue: a quién le va a escribir, cuándo y por qué. Y cuántos no, con su motivo.
pub(crate) async fn ver(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    motor::dueno(&yo)?;
    let (b, empresa) = (&e.0.base, yo.persona.empresa);
    let n = motor::negocio(b, empresa).await?;
    let x = agenda(b, empresa, &n).await?;
    let mut porque: HashMap<&str, i64> = HashMap::new();
    for d in &x.detenidos {
        *porque.entry(d.1).or_default() += 1;
    }
    let mut porque: Vec<(&str, i64)> = porque.into_iter().collect();
    porque.sort_by_key(|p| (-p.1, p.0));
    Ok(Json(json!({
        "sigue": x.sigue.iter().take(100).map(visible).collect::<Vec<_>>(),
        "detenidos": porque.iter().map(|p| json!({ "por": p.0, "cuantos": p.1 })).collect::<Vec<_>>(),
        "frenado": flujos::frenado(b, empresa).await?.map(|s| s * 1000),
        "resultados": seguimiento::resultados(b, empresa, 90).await?.iter().map(|r| json!({ "clase": r.0, "veces": r.1, "contestaron": r.2 })).collect::<Vec<_>>(),
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pedido {
    /// `ver` lo que diría, `ya` escribirle ahora, `luego` dejarlo para mañana, `quitar` no escribirle.
    accion: String,
}

pub(crate) async fn mover(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>, Json(d): Json<Pedido>) -> Result<Json<Value>, Fallo> {
    motor::dueno(&yo)?;
    let (b, empresa) = (&e.0.base, yo.persona.empresa);
    let ahora = motor::ahora();
    match d.accion.as_str() {
        "luego" => {
            if !seguimiento::aplazar(b, &yo.persona, id, Some(ahora + 24 * HORA)).await? {
                return Err(Fallo::NoExiste);
            }
        }
        "quitar" => {
            if !seguimiento::aplazar(b, &yo.persona, id, None).await? {
                return Err(Fallo::NoExiste);
            }
        }
        "ver" | "ya" => {
            let n = motor::negocio(b, empresa).await?;
            let x = agenda(b, empresa, &n).await?;
            let q = x.sigue.iter().find(|q| q.conversacion == id).ok_or(Fallo::Cambio("A ese cliente ya no le toca nada"))?;
            if d.accion == "ver" {
                let escena = motor::escena(b, &n, id, true).await?;
                let s = n.situacion(&escena, false, q.mensaje.unsigned_abs() as usize);
                let c = if matches!(q.clase, "recordar" | "vispera") {
                    let clave = if q.clase == "vispera" { "cita_vispera" } else { "cita_recordatorio" };
                    Contestacion { texto: citas::vigente_con_texto(b, id, clave).await?.unwrap_or_default(), ..Default::default() }
                } else {
                    decir(&s, q)
                };
                let (d, mensajes) = motor::ensayo(b, empresa, id, &n, &escena, c).await?;
                return Ok(Json(json!({ "mensajes": mensajes, "puntos": d.puntos, "peros": d.peros, "adjunto": d.adjunto, "omitida": d.omitida })));
            }
            if !q.responde {
                return Err(Fallo::Invalido("Órbita solo está observando: enciéndela para ese cliente"));
            }
            if !seguimiento::libres(b, empresa).await?.contains(&q.conexion) {
                return Err(Fallo::Cambio("Acaba de salir otro mensaje. Va uno por vez: inténtalo en unos minutos"));
            }
            if !escribir(b, &e.0.carpetas, empresa, &n, q).await? {
                return Err(Fallo::Cambio("No salió: la conversación cambió o no había nada nuevo que decirle"));
            }
        }
        _ => return Err(Fallo::Invalido("Eso no se puede hacer")),
    }
    ver(State(e), yo).await
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Lunes 21 de diciembre de 2026, dos de la tarde.
    const AHORA: i64 = 20_808 * 86_400 + 14 * HORA;

    fn reglas() -> Vec<Regla> {
        [("silencio", 24), ("silencio", 48), ("silencio", 72), ("retomar", 48), ("retomar", 144)]
            .iter()
            .enumerate()
            .map(|(i, (cuando, horas))| Regla { id: i as i64 + 1, cuando: (*cuando).into(), horas: Some(*horas), activa: true, ..Default::default() })
            .collect()
    }

    /// Preguntó por uno, se le contestó sola hace `horas` y no ha dicho nada más.
    fn callado(horas: i64) -> Posible {
        Posible {
            conversacion: 1,
            conexion: 1,
            mensaje: 9,
            propio: true,
            solo: true,
            llega: true,
            responde: true,
            interes: 50,
            ultimo_en: AHORA - horas * HORA,
            suyo_en: Some(AHORA - horas * HORA - 60),
            suyo: Some("cuánto cuesta el rio?".into()),
            ..Default::default()
        }
    }

    fn horas(p: &Posible) -> Result<i64, &'static str> {
        planear(p, &Ajustes::default(), &reglas(), AHORA).map(|q| (q.para - p.ultimo_en.max(p.toque_en.unwrap_or(0))) / HORA)
    }

    #[test]
    fn la_cadencia_depende_de_las_ganas() {
        let p = callado(1);
        assert_eq!(horas(&Posible { interes: 80, ..p.clone() }), Ok(20));
        assert_eq!(horas(&p), Ok(24));
        // A quien solo mira se le escribe una vez, con más calma, y nada más.
        assert_eq!(horas(&Posible { interes: 10, ..p.clone() }), Ok(48));
        assert_eq!(horas(&Posible { interes: 10, toques: 1, ..p.clone() }), Err(AGOTADO));
        assert_eq!(horas(&Posible { toques: 1, ..p.clone() }), Ok(48));
        assert_eq!(horas(&Posible { toques: 3, ..p.clone() }), Err(AGOTADO));
        // La llevaba una persona, o quedó en avisar: a los días.
        // Con ganas, al día siguiente.
        assert_eq!(horas(&Posible { solo: false, interes: 80, ..p.clone() }), Ok(20));
        assert_eq!(horas(&Posible { solo: false, ..p.clone() }), Ok(48));
        // Quien solo quiere uno que no hay: nada, hasta que pida otra cosa.
        let puntual = Posible { pedido: Some(9), suyo_id: Some(9), suyo: Some("3 puertas".into()), ..p.clone() };
        assert_eq!(horas(&puntual), Err(PUNTUAL));
        assert_eq!(horas(&Posible { suyo_id: Some(12), suyo: Some("muchas gracias".into()), ..puntual.clone() }), Err(PUNTUAL));
        assert_eq!(horas(&Posible { suyo_id: Some(12), suyo: Some("y el megane cuánto?".into()), ..puntual }), Ok(24));
        for t in ["ya le aviso gracias", "muchas gracias", "luego le aviso"] {
            assert_eq!(horas(&Posible { suyo: Some(t.into()), ..p.clone() }), Ok(48), "{t}");
        }
        // Volvimos a escribirle nosotros y no contestó: nada más, aunque se le notaran ganas. Y a nadie más de dos seguidos.
        assert_eq!(horas(&Posible { reabierto: true, interes: 80, ..p.clone() }), Err(NO_INSISTIR));
        assert_eq!(horas(&Posible { reabierto: true, suyo: None, suyo_en: None, ..p.clone() }), Err(NO_INSISTIR));
        assert_eq!((horas(&Posible { toques: 1, seguidas: 1, ..p.clone() }), horas(&Posible { toques: 1, seguidas: 2, ..p.clone() })), (Ok(48), Err(AGOTADO)));
        assert!(horas(&Posible { toques: 2, seguidas: 2, interes: 80, ..p.clone() }).is_ok());
        // Preguntó en otro lado, le abrimos y no contestó: una vez más.
        let nuevo = Posible { suyo: None, suyo_en: None, ..p };
        assert_eq!((horas(&nuevo), horas(&Posible { toques: 1, ..nuevo.clone() })), (Ok(48), Err(AGOTADO)));
    }

    #[test]
    fn se_detiene_cuando_corresponde() {
        let p = callado(1);
        for (x, m) in [
            (Posible { propio: false, ..p.clone() }, "Fue el último en escribir: primero se le contesta"),
            (Posible { espera: true, ..p.clone() }, "Espera a una persona"),
            (Posible { llega: false, ..p.clone() }, "No le están llegando los mensajes"),
            (Posible { suyo: Some("ya no me interesa".into()), ..p.clone() }, "Dijo que no le interesa"),
            (Posible { suyo: Some("no".into()), ..p.clone() }, "Dijo que no le interesa"),
            (callado(24 + 49), "Ya pasó el momento"),
            (Posible { cita_para: Some(AHORA + 90 * HORA), cita_estado: Some("por_confirmar".into()), ..p.clone() }, "Tiene una visita por delante"),
        ] {
            assert_eq!(horas(&x), Err(m), "{x:?}");
        }
    }

    #[test]
    fn la_visita_se_sigue_de_principio_a_fin() {
        let a = Ajustes::default();
        // `AHORA` es el día 20.808 a mediodía. Quedaron ayer.
        let de = |estado: &str, para: i64| Posible {
            cita: Some(3),
            cita_para: Some(para),
            cita_estado: Some(estado.into()),
            cita_acordada: Some(AHORA - 24 * HORA),
            ..callado(30)
        };
        let va = |p: &Posible, ahora: i64| planear(p, &a, &reglas(), ahora).map(|q| (q.clase, a.local(q.para)));
        let noche = a.iniciativa_hasta - 60;
        // Mañana a las 15:00: esta noche, y mañana a la 13:00.
        let p = de("confirmada", a.instante(20_809, 15 * 60));
        assert_eq!(va(&p, AHORA), Ok(("vispera", (20_808, noche))));
        let recordada = Posible { cita_vispera: true, ..p.clone() };
        assert_eq!(va(&recordada, AHORA), Ok(("recordar", (20_809, 13 * 60))));
        // A primera hora, al abrir. Sin hora, esa mañana.
        assert_eq!(va(&Posible { cita_para: Some(a.instante(20_809, 9 * 60)), ..recordada.clone() }, AHORA), Ok(("recordar", (20_809, a.iniciativa_desde))));
        let sin_hora = Posible { cita_para: Some(a.instante(20_809, a.citas_hasta)), cita_sin_hora: true, ..recordada.clone() };
        assert_eq!(va(&sin_hora, AHORA), Ok(("recordar", (20_809, a.iniciativa_desde + 30))));
        // Ese día se cerró: se le avisa ya, aunque ya se le hubiera recordado.
        let cerrado = Ajustes { especiales: vec![orbita_datos::flujos::Especial { dia: 20_809, atiende: false, ..Default::default() }], ..Ajustes::default() };
        assert_eq!(planear(&recordada, &cerrado, &reglas(), AHORA).map(|q| (q.clase, q.para, q.orden)), Ok(("cerrado", AHORA, 0)));
        // Quedaron hace un rato para hoy mismo: no hace falta recordárselo.
        let hoy = Posible { cita_acordada: Some(AHORA - HORA), ..de("confirmada", AHORA + 2 * HORA) };
        assert!(va(&hoy, AHORA).is_err());
        // Ya se le recordó las dos veces.
        assert!(va(&Posible { cita_hecha: true, ..recordada }, AHORA).is_err());
        // Pasó y nadie anotó si vino: esa misma noche se le pregunta; si no se pudo, a la mañana siguiente. Si ya se habló con él, no.
        let paso = de("confirmada", AHORA - 2 * HORA);
        assert_eq!(va(&paso, AHORA), Ok(("paso", (20_808, noche))));
        assert_eq!(va(&paso, a.instante(20_809, a.iniciativa_desde)).map(|x| (x.0, x.1.0)), Ok(("paso", 20_809)));
        // Le escribió el dueño y tampoco contestó: dos días después se le ofrece otro. El 20.808 es lunes, así que toca el miércoles.
        let hablado = Posible { ultimo_en: AHORA - HORA, ..paso.clone() };
        assert_eq!(va(&hablado, AHORA).map(|x| (x.0, x.1.0)), Ok(("segunda", 20_810)));
        // Si cae en fin de semana, el lunes: un jueves (20.811) → lunes 20.815.
        let jueves = a.instante(20_811, 16 * 60);
        let p = Posible { cita_para: Some(jueves), ultimo_en: jueves + HORA, cita_hecha: true, ..de("no_vino", jueves) };
        assert_eq!(va(&p, jueves + 2 * HORA).map(|x| (x.0, x.1.0)), Ok(("segunda", 20_815)));
        // Una sola vez, y nunca a quien espera respuesta, a una persona, o dijo que no.
        for x in [Posible { cita_segunda: true, ..p.clone() }, Posible { propio: false, ..p.clone() }, Posible { espera: true, ..p.clone() }, Posible { suyo: Some("ya no me interesa".into()), ..p.clone() }] {
            assert!(va(&x, jueves + 90 * HORA).is_err(), "{x:?}");
        }
        let q = planear(&de("no_vino", AHORA - 2 * HORA), &a, &reglas(), AHORA).unwrap();
        assert_eq!((q.clase, a.local(q.para).0), ("no_vino", 20_808));
        let q = planear(&de("cumplida", AHORA - 2 * HORA), &a, &reglas(), AHORA).unwrap();
        assert_eq!((q.clase, a.local(q.para).0), ("despues", 20_809));
    }

    #[test]
    fn escribe_a_su_hora_y_nunca_de_madrugada() {
        let a = Ajustes::default();
        let en = |dia: i64, h: i32, suele: Option<i32>| a.local(a_su_hora(a.instante(dia, h), suele, &a, 5));
        assert_eq!(en(10, 14 * 60, None), (10, 14 * 60));
        assert_eq!(en(10, 3 * 60, None), (10, 8 * 60 + 35), "de madrugada, no: al abrir y con unos minutos de más");
        assert_eq!(en(10, 21 * 60, None), (11, 8 * 60 + 35));
        assert_eq!(en(10, 11 * 60, Some(18 * 60)), (10, 18 * 60), "suele escribir a las seis");
        assert_eq!(en(10, 19 * 60, Some(18 * 60)), (10, 19 * 60), "acaba de pasar su hora: ahora está bien");
        assert_eq!(en(10, 14 * 60, Some(3 * 60)), (10, 14 * 60), "si suele de madrugada, no se le sigue el juego");
        // Lo que aplazó el dueño se respeta.
        let p = Posible { desde: Some(AHORA + 30 * HORA), ..callado(20) };
        assert!(planear(&p, &a, &reglas(), AHORA).unwrap().para >= AHORA + 30 * HORA);
    }

    #[test]
    fn avisa_de_lo_que_llego_solo_a_quien_lo_buscaba() {
        let v = |nombre: &str, precio| Vehiculo { id: 7, nombre: nombre.into(), anio: Some(2010), precio: Some(precio), estado: "disponible".into(), transmision: Some("Automática".into()), ..Default::default() };
        let vitara = v("Suzuki Vitara", 9000);
        assert!(lo_buscaba("hola\nde pronto tiene vitara?", &vitara));
        assert!(lo_buscaba("busco algo automático\nhasta 9500", &vitara), "dijo cómo lo quería, con precisión");
        assert!(!lo_buscaba("tengo hasta 9500", &vitara), "solo el precio no basta: sería escribirle por todo");
        assert!(!lo_buscaba("precio del corsa", &vitara) && !lo_buscaba("gracias", &vitara));
        // Solo la marca: vale si nada de lo que dijo lo contradice.
        let camioneta = Vehiculo { nombre: "Chevrolet Cheyenne 4X4".into(), color: Some("Azul".into()), ..vitara.clone() };
        assert!(lo_buscaba("tiene algo en chevrolet?", &camioneta) && lo_buscaba("busco una camioneta chevrolet", &camioneta) && lo_buscaba("la cheyenne gris", &camioneta));
        assert!(!lo_buscaba("me interesa el chevrolet\nel gris", &camioneta) && !lo_buscaba("me interesa el carro chevrolet", &camioneta));
    }
}
