//! Ponerse al día con quienes ya esperaban. El dueño ve lo que se le diría a cada uno, elige y sale una persona por turno
//! (regla S1). Nada empieza solo.

use axum::Json;
use axum::extract::State;
use orbita_datos::al_dia::{self, Atrasado};
use orbita_datos::flujos::{self, ATENDIDO};
use orbita_datos::sqlx::{self, PgPool};
use orbita_intenciones::cuando::cuando;
use orbita_intenciones::{Intencion, detectar_juntos, normalizar};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::flujos::{self as motor, Contestacion, Escena, Negocio};
use crate::{Carpetas, Estado, Fallo, Yo, continuidad, hilo};

/// Pasado este tiempo se pide disculpas por la demora.
const TARDE: i64 = 12 * 3600;

/// Lo que se le diría a alguien que escribió hace rato.
fn decir(n: &Negocio, e: &Escena, x: &Atrasado) -> Contestacion {
    let callar = |m: &str| Contestacion { omitida: Some(m.into()), ayuda: Some(m.into()), ..Default::default() };
    if x.caso.atendido {
        return callar(ATENDIDO);
    }
    let textos: Vec<&str> = hilo::de_ahora(&e.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    let viejo = e.ahora - x.escribio_en > TARDE;
    // «Mañana voy», escrito ayer, es hoy: se le espera. Si el día o la hora que dijo ya pasó, eso lo ve una persona. «En estos días le visito»
    // no tiene fecha: todavía se le puede preguntar cuál.
    let quedo_atras = |t: &str| e.al_dia.iter().any(|(nuevo, antes)| nuevo == t && ["ayer", "ese día"].iter().any(|p| nuevo.to_lowercase().contains(p) && !antes.to_lowercase().contains(p)));
    let ya_paso = textos.iter().any(|t| quedo_atras(t)) || cuando(&normalizar(&textos.join(" ")), 0).is_some_and(|c| c.dia.is_none() && c.minuto.is_some());
    let de_venir = textos.iter().any(|t| motor::piensa_venir(&normalizar(t))) || detectar_juntos(&textos).iter().any(|i| matches!(i, Intencion::Dia | Intencion::Visita));
    if viejo && (ya_paso && de_venir || textos.iter().any(|t| motor::ya_viene(&normalizar(t)))) {
        return callar("Hablaba de venir y ya pasó tiempo: mejor contéstale tú");
    }
    let mut c = motor::contestar(&n.situacion(e, x.caso.primero, x.caso.mensaje_id.unsigned_abs() as usize));
    // Más de cuatro ideas de golpe, después de días, es una descarga: mejor una persona.
    if viejo && motor::en_piezas(&c.texto, vec![]).len() > 4 {
        return callar("Preguntó varias cosas: mejor contéstale tú");
    }
    if viejo && c.omitida.is_none() && !c.texto.is_empty() {
        let resto = c.texto.trim_start_matches("{saludo}{presentacion}.").trim_start_matches("{saludo}.").trim_start().trim_start_matches("¡Hola de nuevo!").trim_start();
        c.texto = format!("{{saludo}}{{presentacion}}. Disculpa la demora.\n\n{resto}");
    }
    c
}

/// Un paso, con el turno libre de ese número: contesta al siguiente de la fila. `true`: se le escribió.
pub(crate) async fn paso(base: &PgPool, c: &Carpetas, n: &Negocio, conexion: i64) -> sqlx::Result<bool> {
    // A quien no se le puede contestar se le salta; el turno es para el primero al que sí.
    while let Some(mut x) = al_dia::siguiente(base, conexion).await? {
        if !al_dia::tomar(base, x.caso.conversacion_id).await? {
            return Ok(false);
        }
        x.caso.responde = true;
        let e = motor::escena(base, n, x.caso.conversacion_id, true).await?;
        let (d, piezas) = motor::armar(base, c, n, x.caso.empresa_id, x.caso.conversacion_id, &e, decir(n, &e, &x), true).await?;
        let ids: Vec<String> = (0..piezas.len()).map(|i| motor::externo(&format!("solo:{}:{}:{i}", x.caso.empresa_id, x.caso.mensaje_id))).collect();
        let anotada = flujos::decidir(base, &x.caso, &d, &ids, &piezas).await?;
        let motivo = d.omitida.as_deref().or((!anotada).then_some("La conversación cambió: revísala tú"));
        al_dia::hecho(base, conexion, x.caso.conversacion_id, motivo).await?;
        if motivo.is_none() {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) async fn ver(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    motor::dueno(&yo)?;
    let (b, empresa) = (&e.0.base, yo.persona.empresa);
    let n = motor::negocio(b, empresa).await?;
    let mut v = vec![];
    for x in al_dia::listar(b, empresa).await? {
        let s = motor::escena(b, &n, x.caso.conversacion_id, true).await?;
        let dijo: Vec<&str> = hilo::de_ahora(&s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
        let (d, mensajes) = motor::ensayo(b, empresa, x.caso.conversacion_id, &n, &s, decir(&n, &s, &x)).await?;
        // Lo que le contestaría el cliente, ensayado: ¿sabría seguir?
        let c = if d.omitida.is_none() { continuidad::ensayar(&n.situacion(&s, false, 0), &mensajes) } else { Default::default() };
        v.push(json!({
            "sigue": json!({ "sabe": c.sabe, "de": c.de, "falla": c.falla, "lista": d.omitida.is_none() && c.lista() }),
            "conversacion": x.caso.conversacion_id, "mensaje": x.caso.mensaje_id, "cliente": x.cliente, "telefono": x.telefono, "desde": x.escribio_en * 1000,
            "dijo": dijo.join("\n").chars().take(400).collect::<String>(), "interes": s.interes, "enFila": x.en_fila, "quedo": x.motivo,
            "mensajes": if d.omitida.is_some() { vec![] } else { mensajes }, "adjunto": d.adjunto, "puntos": d.puntos, "impide": d.omitida,
        }));
    }
    Ok(Json(json!(v)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Elegidos {
    /// Conversación y el último mensaje que se vio en la vista previa. Vacío: parar.
    contestar: Vec<(i64, i64)>,
}

pub(crate) async fn elegir(State(e): State<Estado>, yo: Yo, Json(d): Json<Elegidos>) -> Result<Json<Value>, Fallo> {
    motor::dueno(&yo)?;
    if d.contestar.len() > 200 {
        return Err(Fallo::Invalido("Son demasiados: elige hasta 200"));
    }
    let b = &e.0.base;
    if d.contestar.is_empty() {
        al_dia::parar(b, &yo.persona).await?;
    } else if al_dia::elegir(b, &yo.persona, &d.contestar, true).await? == 0 {
        return Err(Fallo::NoExiste);
    }
    ver(State(e), yo).await
}
