//! Rutas de los grupos de clientes (listas), de la bandera de prioridad y de «retomar» a los dormidos.

use axum::Json;
use axum::extract::{Path, State};
use orbita_datos::campanas::{self, Nueva};
use orbita_datos::listas;
use orbita_datos::sesiones::Rol;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Estado, Fallo, Yo};

pub(crate) async fn ver(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    let v = listas::listar(&e.0.base, yo.persona.empresa).await?;
    Ok(Json(json!({
        "listas": v.iter().map(|l| json!({ "id": l.id, "nombre": l.nombre, "modo": l.modo, "miembros": l.miembros, "dormidos": l.dormidos })).collect::<Vec<_>>(),
        "modos": listas::MODOS,
    })))
}

#[derive(Deserialize)]
pub(crate) struct Escrita {
    #[serde(default)]
    id: Option<i64>,
    nombre: String,
    modo: String,
}

pub(crate) async fn guardar(State(e): State<Estado>, yo: Yo, Json(d): Json<Escrita>) -> Result<Json<Value>, Fallo> {
    match listas::guardar(&e.0.base, &yo.persona, d.id, &d.nombre, &d.modo).await? {
        Ok(id) => Ok(Json(json!({ "id": id }))),
        Err(m) => Err(Fallo::Invalido(m)),
    }
}

pub(crate) async fn quitar(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    if !listas::quitar(&e.0.base, &yo.persona, id).await? {
        return Err(Fallo::NoExiste);
    }
    Ok(Json(json!({ "quitado": id })))
}

#[derive(Deserialize)]
pub(crate) struct Miembros {
    /// `null` saca a las conversaciones de su grupo.
    lista: Option<i64>,
    conversaciones: Vec<i64>,
}

pub(crate) async fn miembros(State(e): State<Estado>, yo: Yo, Json(d): Json<Miembros>) -> Result<Json<Value>, Fallo> {
    match listas::asignar(&e.0.base, &yo.persona, d.lista, &d.conversaciones).await? {
        Ok(n) => Ok(Json(json!({ "cambiadas": n }))),
        Err(m) => Err(Fallo::Invalido(m)),
    }
}

#[derive(Deserialize)]
pub(crate) struct Prioridad {
    /// 1 alta, 2 media, 3 baja; `null` sin bandera.
    prioridad: Option<i16>,
}

pub(crate) async fn prioridad(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>, Json(d): Json<Prioridad>) -> Result<Json<Value>, Fallo> {
    if d.prioridad.is_some_and(|n| !(1..=3).contains(&n)) {
        return Err(Fallo::Invalido("La prioridad es 1 (alta), 2 (media) o 3 (baja)"));
    }
    if !listas::prioridad(&e.0.base, &yo.persona, id, d.prioridad).await? {
        return Err(Fallo::NoExiste);
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Retomar {
    texto: String,
    #[serde(default = "siete")]
    dias: i32,
    #[serde(default = "veinte")]
    por_dia: i32,
}
fn siete() -> i32 {
    listas::DORMIDO
}
fn veinte() -> i32 {
    20
}

/// Prepara, en pausa, un envío a varios con los dormidos del grupo: uno por cada número por el que se habló. No sale
/// nada hasta que el dueño lo revisa y lo empieza en «Enviar a varios».
pub(crate) async fn retomar(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>, Json(d): Json<Retomar>) -> Result<Json<Value>, Fallo> {
    if yo.persona.rol != Rol::Dueno {
        return Err(Fallo::NoExiste);
    }
    let b = &e.0.base;
    let grupos = match listas::dormidos(b, yo.persona.empresa, id, d.dias).await? {
        Ok(g) => g,
        Err(m) => return Err(Fallo::Invalido(m)),
    };
    if grupos.is_empty() {
        return Err(Fallo::Invalido("Nadie de este grupo lleva tantos días sin escribir"));
    }
    let nombre = listas::listar(b, yo.persona.empresa).await?.into_iter().find(|l| l.id == id).map(|l| l.nombre).unwrap_or_default();
    let mut creadas = vec![];
    for (conexion, clientes) in grupos {
        let n = Nueva {
            conexion,
            nombre: &format!("Retomar · {}", nombre.chars().take(60).collect::<String>()),
            texto: &d.texto,
            catalogo: false,
            sigue: true,
            por_dia: d.por_dia,
            clientes: &clientes[..clientes.len().min(campanas::MAXIMO)],
            telefonos: &[],
            aperturas: &[],
        };
        match campanas::crear(b, &yo.persona, &n).await? {
            Ok(c) => creadas.push(json!({ "campana": c, "clientes": clientes.len().min(campanas::MAXIMO) })),
            Err(m) => return Err(Fallo::Invalido(m)),
        }
    }
    Ok(Json(json!({ "preparadas": creadas })))
}
