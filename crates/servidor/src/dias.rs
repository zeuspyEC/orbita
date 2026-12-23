//! Los días que no son como los demás. El dueño lo dice con sus palabras en su propio chat («hoy no se atiende, hay un programa», «mañana hasta
//! las 2») o lo pone en la pantalla. Desde ahí nadie queda para ese día, y a quien ya tenía visita se le avisa (`seguimiento.rs`).

use axum::Json;
use axum::extract::{Path, State};
use orbita_datos::flujos::{self, Ajustes, Especial};
use orbita_datos::sqlx::{self, PgPool};
use orbita_intenciones::cuando::{decir_dia, decir_hora};
use orbita_intenciones::normalizar;
use orbita_intenciones::ordenes::{Orden, motivo, ordenes};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::flujos::{self as motor, Negocio};
use crate::{Estado, Fallo, Yo, perfiles};

/// «hoy», «mañana y el viernes 25».
fn juntos(dias: &[i64], hoy: i64) -> String {
    let v: Vec<String> = dias.iter().map(|d| decir_dia(*d, hoy)).collect();
    match v.split_last() {
        Some((ultimo, antes)) if !antes.is_empty() => format!("{} y {ultimo}", antes.join(", ")),
        _ => v.concat(),
    }
}

/// Lo que se le contesta: qué se entendió, a quién se avisa y qué se le va a decir a la gente. Así corrige si algo no es así.
fn confirmacion(a: &Ajustes, v: &[Orden], por: Option<&str>, esperados: &[String], hoy: i64) -> String {
    let cerrados: Vec<i64> = v.iter().filter(|o| !o.atiende).map(|o| o.dia).collect();
    let mut partes = vec![];
    if !cerrados.is_empty() {
        partes.push(format!("Listo, {} no agendo a nadie.", juntos(&cerrados, hoy)));
        let libres: Vec<String> = (hoy..hoy + 15).filter(|d| a.abre(*d) && !cerrados.contains(d)).take(2).map(|d| decir_dia(d, hoy)).collect();
        if !esperados.is_empty() {
            let (le, propongo) = if esperados.len() == 1 { ("Le", "le") } else { ("Les", "les") };
            partes.push(format!("{le} aviso a {} y {propongo} propongo {}.", esperados.join(", "), libres.join(" o ")));
        }
        partes.push(format!("A quien pregunte le digo: «Mil disculpas, {} no atendemos.{}»", juntos(&cerrados[..1], hoy), por.map(|p| format!(" {p}")).unwrap_or_default()));
    }
    for o in v.iter().filter(|o| o.atiende) {
        let (abre, cierra) = a.visitas(o.dia);
        let dia = decir_dia(o.dia, hoy);
        partes.push(format!("{}{} sí atiendo, de {} a {}.", dia[..1].to_uppercase(), &dia[1..], decir_hora(abre), decir_hora(cierra)));
    }
    partes.push("Si algo no es así, dímelo aquí.".into());
    partes.join("\n\n")
}

/// Lo que dijo en su chat sobre los días de atención: se aplica, y devuelve lo que se le confirma.
pub(crate) async fn orden(base: &PgPool, n: &Negocio, d: &flujos::Dicho) -> sqlx::Result<Option<String>> {
    let (hoy, _) = n.ajustes.local(motor::ahora());
    let v = ordenes(&d.texto, hoy);
    if v.is_empty() {
        return Ok(None);
    }
    let por = motivo(&d.texto);
    aplicar(base, d.empresa, &v, por.clone()).await?;
    let a = flujos::ajustes(base, d.empresa).await?;
    let mut esperan = vec![];
    for o in v.iter().filter(|o| !o.atiende) {
        let quienes = orbita_datos::citas::esperados(base, d.empresa, a.instante(o.dia, 0), a.instante(o.dia + 1, 0)).await?;
        esperan.extend(quienes.into_iter().map(|q| q.map_or_else(|| "un cliente".into(), |q| perfiles::completo(&q).unwrap_or(q))));
    }
    Ok(Some(confirmacion(&a, &v, por.as_deref(), &esperan, hoy)))
}

async fn aplicar(base: &PgPool, empresa: i64, v: &[Orden], por: Option<String>) -> sqlx::Result<()> {
    for o in v {
        let e = Especial { dia: o.dia as i32, atiende: o.atiende, desde: o.desde, hasta: o.hasta, motivo: por.clone().filter(|_| !o.atiende) };
        flujos::poner_especial(base, empresa, &e).await?;
    }
    Ok(())
}

/// Se lo dijo a un cliente a mano («hoy no atendemos, venga mañana»): vale para todos. Solo si nombra hoy o mañana, y se le cuenta al dueño.
pub(crate) async fn dicho_a_un_cliente(base: &PgPool, n: &Negocio, d: &flujos::Dicho) -> sqlx::Result<()> {
    let t = normalizar(&d.texto);
    // «Hoy no puedo atenderle»: a él, no a todos.
    let a_el = ["atenderl", "atenderte", "recibirl", "recibirte"].iter().any(|x| t.contains(x));
    if a_el || !["hoy", "manana"].iter().any(|x| t.split(|c: char| !c.is_alphanumeric()).any(|p| p == *x)) {
        return Ok(());
    }
    let (hoy, _) = n.ajustes.local(motor::ahora());
    let v: Vec<Orden> = ordenes(&d.texto, hoy).into_iter().filter(|o| !o.atiende && (hoy..=hoy + 1).contains(&o.dia) && n.ajustes.abre(o.dia)).collect();
    if v.is_empty() {
        return Ok(());
    }
    aplicar(base, d.empresa, &v, motivo(&d.texto)).await?;
    let dias: Vec<i64> = v.iter().map(|o| o.dia).collect();
    let texto = format!("Dijiste que {} no atiendes: no agendo a nadie ese día. Si no es así, escríbeme en tu chat «{} sí atiendo»", juntos(&dias, hoy), juntos(&dias, hoy));
    orbita_datos::avisos::avisar(base, d.empresa, d.conversacion, d.mensaje, 2, &texto).await
}

pub(crate) fn es_orden(texto: &str, hoy: i64) -> bool {
    !ordenes(texto, hoy).is_empty()
}

// ───────────── Rutas ─────────────

pub(crate) async fn ver(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    let a = flujos::ajustes(&e.0.base, yo.persona.empresa).await?;
    let (hoy, _) = a.local(motor::ahora());
    let v: Vec<Value> = a
        .especiales
        .iter()
        .filter(|x| i64::from(x.dia) >= hoy)
        .map(|x| json!({ "dia": x.dia, "atiende": x.atiende, "desde": x.desde, "hasta": x.hasta, "motivo": x.motivo }))
        .collect();
    Ok(Json(json!({ "hoy": hoy, "dias": v, "abre": a.citas_desde, "cierra": a.citas_hasta })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Escrito {
    /// Días desde 1970, donde está el negocio.
    dia: i32,
    atiende: bool,
    desde: Option<i32>,
    hasta: Option<i32>,
    motivo: Option<String>,
}

pub(crate) async fn poner(State(e): State<Estado>, yo: Yo, Json(d): Json<Escrito>) -> Result<Json<Value>, Fallo> {
    motor::dueno(&yo)?;
    let a = flujos::ajustes(&e.0.base, yo.persona.empresa).await?;
    let (hoy, _) = a.local(motor::ahora());
    let motivo = d.motivo.map(|m| m.replace('\0', "").trim().to_owned()).filter(|m| !m.is_empty() && !d.atiende);
    if !(hoy..hoy + 366).contains(&i64::from(d.dia)) {
        return Err(Fallo::Invalido("Elige un día de hoy en adelante"));
    }
    if motivo.as_ref().is_some_and(|m| m.chars().count() > 200) {
        return Err(Fallo::Invalido("El motivo es muy largo: hasta 200 letras"));
    }
    let (desde, hasta) = (d.desde.filter(|_| d.atiende), d.hasta.filter(|_| d.atiende));
    let (abre, cierra) = (desde.unwrap_or(a.citas_desde), hasta.unwrap_or(a.citas_hasta));
    if !(0..1440).contains(&abre) || !(1..=1440).contains(&cierra) || abre >= cierra {
        return Err(Fallo::Invalido("Ese horario no es válido"));
    }
    flujos::poner_especial(&e.0.base, yo.persona.empresa, &Especial { dia: d.dia, atiende: d.atiende, desde, hasta, motivo }).await?;
    ver(State(e), yo).await
}

pub(crate) async fn quitar(State(e): State<Estado>, yo: Yo, Path(dia): Path<i32>) -> Result<Json<Value>, Fallo> {
    motor::dueno(&yo)?;
    flujos::quitar_especial(&e.0.base, yo.persona.empresa, dia).await?;
    ver(State(e), yo).await
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn le_cuenta_al_dueno_lo_que_entendio() {
        // Miércoles 23 de diciembre de 2026.
        let hoy = 20_810;
        let dicho = "Hoy no se va a atender porque se organizó una cena, el 24 y el 25 sí se atiende";
        let v = ordenes(dicho, hoy);
        let a = Ajustes { especiales: v.iter().map(|o| Especial { dia: o.dia as i32, atiende: o.atiende, ..Default::default() }).collect(), ..Default::default() };
        let t = confirmacion(&a, &v, motivo(dicho).as_deref(), &["Ana Prueba".into()], hoy);
        for x in ["Listo, hoy no agendo a nadie.", "Le aviso a Ana Prueba y le propongo mañana o el viernes 25.", "«Mil disculpas, hoy no atendemos. Se organizó una cena.»", "Mañana sí atiendo, de 8:30 a 17:30.", "El viernes 25 sí atiendo", "dímelo aquí"] {
            assert!(t.contains(x), "falta «{x}» en:\n{t}");
        }
    }
}
