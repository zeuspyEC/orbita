//! La ficha de un cliente: en qué va la venta, qué busca y cuándo volver a escribirle.

use sqlx::{FromRow, PgPool};

use crate::bandeja::puede_ver;
use crate::envios;
use crate::mensajes::CANAL_AVISOS;
use crate::sesiones::Persona;

pub const ETAPAS: [&str; 5] = ["interesado", "negociando", "vendido", "descartado", "sin_respuesta"];

#[derive(Debug, Clone, Default, PartialEq, Eq, FromRow)]
pub struct Ficha {
    pub nombre: Option<String>,
    pub etapa: Option<String>,
    pub busca: Option<String>,
    pub presupuesto: Option<i64>,
    pub notas: Option<String>,
    pub etiquetas: Vec<String>,
    /// AAAA-MM-DD.
    pub seguir_el: Option<String>,
    pub seguir_motivo: Option<String>,
    pub version: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Guardado {
    Hecho(Ficha),
    /// No existe, no la puede ver, o es un grupo.
    NoExiste,
    /// Alguien la cambió después de abrirla.
    Cambio,
    NoValido(&'static str),
}

const LEER: &str = "SELECT k.nombre, k.etapa, k.busca, k.presupuesto, k.notas, k.etiquetas, k.seguir_el::text AS seguir_el,
        k.seguir_motivo, k.ficha_version AS version
 FROM conversaciones c JOIN contactos k ON k.empresa_id = c.empresa_id AND k.id = c.contacto_id
 WHERE c.empresa_id = $1 AND c.id = $2 AND c.tipo = 'individual'";

pub async fn leer(base: &PgPool, p: &Persona, conversacion: i64) -> sqlx::Result<Option<Ficha>> {
    if !puede_ver(base, p, conversacion).await? {
        return Ok(None);
    }
    sqlx::query_as(LEER).bind(p.empresa).bind(conversacion).fetch_optional(base).await
}

/// Sin espacios de sobra; vacío es «sin dato». `Err` si pasa del largo.
fn limpio(t: Option<String>, largo: usize) -> Result<Option<String>, ()> {
    let t = t.map(|t| t.replace('\0', "").trim().to_owned()).filter(|t| !t.is_empty());
    if t.as_ref().is_some_and(|t| t.chars().count() > largo) { Err(()) } else { Ok(t) }
}

fn es_fecha(t: &str) -> bool {
    let b = t.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let n = |r: std::ops::Range<usize>| t.get(r).filter(|x| x.bytes().all(|c| c.is_ascii_digit())).and_then(|x| x.parse::<u32>().ok());
    let (Some(a), Some(m), Some(d)) = (n(0..4), n(5..7), n(8..10)) else { return false };
    let bisiesto = a % 4 == 0 && (a % 100 != 0 || a % 400 == 0);
    let dias = match m {
        4 | 6 | 9 | 11 => 30,
        2 => 28 + u32::from(bisiesto),
        1..=12 => 31,
        _ => return false,
    };
    (2000..2100).contains(&a) && (1..=dias).contains(&d)
}

fn revisar(f: Ficha) -> Result<Ficha, &'static str> {
    let mut etiquetas: Vec<String> = vec![];
    for e in f.etiquetas {
        let Some(e) = limpio(Some(e), 30).map_err(|()| "Cada etiqueta puede tener hasta 30 letras")? else { continue };
        if !etiquetas.iter().any(|x| x.to_lowercase() == e.to_lowercase()) {
            etiquetas.push(e);
        }
    }
    if etiquetas.len() > 12 {
        return Err("Hasta 12 etiquetas por cliente");
    }
    if f.etapa.as_deref().is_some_and(|e| !ETAPAS.contains(&e)) {
        return Err("Etapa no válida");
    }
    if f.presupuesto.is_some_and(|n| !(1..=1_000_000_000).contains(&n)) {
        return Err("Presupuesto no válido");
    }
    if f.seguir_el.as_deref().is_some_and(|d| !es_fecha(d)) {
        return Err("Fecha no válida");
    }
    Ok(Ficha {
        nombre: limpio(f.nombre, 120).map_err(|()| "El nombre es demasiado largo")?,
        busca: limpio(f.busca, 300).map_err(|()| "«Qué busca» es demasiado largo")?,
        notas: limpio(f.notas, 5000).map_err(|()| "Las notas son demasiado largas")?,
        // Un motivo sin fecha no avisaría nunca.
        seguir_motivo: limpio(f.seguir_motivo, 200).map_err(|()| "El motivo es demasiado largo")?.filter(|_| f.seguir_el.is_some()),
        etiquetas,
        ..f
    })
}

/// Guarda la ficha entera. `f.version` es la que veía la persona al abrirla.
pub async fn guardar(base: &PgPool, p: &Persona, conversacion: i64, f: Ficha) -> sqlx::Result<Guardado> {
    let f = match revisar(f) {
        Ok(f) => f,
        Err(m) => return Ok(Guardado::NoValido(m)),
    };
    if !puede_ver(base, p, conversacion).await? {
        return Ok(Guardado::NoExiste);
    }
    let mut t = base.begin().await?;
    let antes: Option<Ficha> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{LEER} FOR UPDATE OF k")))
        .bind(p.empresa)
        .bind(conversacion)
        .fetch_optional(&mut *t)
        .await?;
    let Some(antes) = antes else { return Ok(Guardado::NoExiste) };
    if antes.version != f.version {
        return Ok(Guardado::Cambio);
    }
    // Borrar el nombre no deja al cliente sin él: se conserva el que había.
    let nombre = f.nombre.clone().or_else(|| antes.nombre.clone());
    let cambios: Vec<&str> = [
        ("nombre", nombre != antes.nombre),
        ("etapa", f.etapa != antes.etapa),
        ("busca", f.busca != antes.busca),
        ("presupuesto", f.presupuesto != antes.presupuesto),
        ("notas", f.notas != antes.notas),
        ("etiquetas", f.etiquetas != antes.etiquetas),
        ("seguir", (&f.seguir_el, &f.seguir_motivo) != (&antes.seguir_el, &antes.seguir_motivo)),
    ]
    .into_iter()
    .filter_map(|(que, si)| si.then_some(que))
    .collect();
    if cambios.is_empty() {
        return Ok(Guardado::Hecho(antes));
    }
    sqlx::query(
        "UPDATE contactos k SET nombre = $3, nombre_origen = CASE WHEN $3 IS DISTINCT FROM k.nombre THEN 'manual' ELSE k.nombre_origen END,
                etapa = $4, busca = $5, presupuesto = $6, notas = $7, etiquetas = $8, seguir_el = $9::text::date,
                seguir_motivo = $10, ficha_version = ficha_version + 1
         FROM conversaciones c
         WHERE c.empresa_id = $1 AND c.id = $2 AND k.empresa_id = c.empresa_id AND k.id = c.contacto_id",
    )
    .bind(p.empresa)
    .bind(conversacion)
    .bind(&nombre)
    .bind(&f.etapa)
    .bind(&f.busca)
    .bind(f.presupuesto)
    .bind(&f.notas)
    .bind(&f.etiquetas)
    .bind(&f.seguir_el)
    .bind(&f.seguir_motivo)
    .execute(&mut *t)
    .await?;
    // Qué campos cambiaron, no lo que dicen.
    sqlx::query(
        "INSERT INTO auditoria (empresa_id, usuario_id, accion, entidad, entidad_id, detalle)
         VALUES ($1, $2, 'ficha', 'conversacion', $3, jsonb_build_object('campos', $4::text[]))",
    )
    .bind(p.empresa)
    .bind(p.usuario)
    .bind(conversacion)
    .bind(&cambios)
    .execute(&mut *t)
    .await?;
    sqlx::query("SELECT pg_notify($1, $2)")
        .bind(CANAL_AVISOS)
        .bind(format!("{}:{conversacion}", p.empresa))
        .execute(&mut *t)
        .await?;
    t.commit().await?;
    Ok(Guardado::Hecho(Ficha { nombre, version: antes.version + 1, ..f }))
}

pub const IGNORADOS: [&str; 9] = ["problema", "ya_compro", "no_es_cliente", "otro", "hizo_negocio", "comision", "hizo_cambio", "no_responder", "solo_credito"];

/// Nos compró a nosotros: su ficha dice «Vendido», tiene su etiqueta o ya se le entregó uno. Es cliente del negocio, y más adelante se le puede
/// ofrecer otro. Quien compró en otro lado, no: a ese no se le molesta más (dueño, 24-dic).
pub async fn nos_compro(base: &PgPool, conversacion: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM conversaciones c JOIN contactos k ON k.id = c.contacto_id WHERE c.id = $1 AND (k.etapa = 'vendido' OR k.ignorado IN ('ya_compro', 'hizo_negocio', 'hizo_cambio')))
             OR EXISTS (SELECT 1 FROM tratos t WHERE t.conversacion_id = $1 AND NOT t.prueba AND t.estado = 'entregado')",
    )
    .bind(conversacion)
    .fetch_one(base)
    .await
}

/// Deja de tratar con un cliente, diciendo por qué, o lo recupera si no hay motivo. No borra ni bloquea nada: se sigue guardando lo que escriba.
/// Lo hace Órbita cuando el cliente dice que ya compró. `false`: ya estaba ignorado.
pub async fn ignorar_solo(base: &PgPool, empresa: i64, conversacion: i64, motivo: &str) -> sqlx::Result<bool> {
    let mut t = base.begin().await?;
    let n = sqlx::query(
        "UPDATE contactos k SET ignorado = $3, ignorado_en = now() FROM conversaciones c
         WHERE c.empresa_id = $1 AND c.id = $2 AND c.tipo = 'individual' AND NOT c.de_prueba AND k.empresa_id = c.empresa_id AND k.id = c.contacto_id AND k.ignorado IS NULL",
    )
    .bind(empresa)
    .bind(conversacion)
    .bind(motivo)
    .execute(&mut *t)
    .await?;
    if n.rows_affected() == 0 {
        return Ok(false);
    }
    crate::etiquetas::pedir_motivo(&mut t, empresa, conversacion, None, Some(motivo)).await?;
    envios::anotar(&mut t, empresa, None, "ignorar", "conversacion", conversacion).await?;
    envios::avisar(&mut t, empresa, conversacion).await?;
    t.commit().await?;
    Ok(true)
}

/// Se le había apartado porque solo buscaba crédito, y vuelve con otra cosa («tengo 2.500 en efectivo»): se le atiende como a cualquiera. `false`: no estaba apartado
/// por eso.
pub async fn vuelve_de_credito(base: &PgPool, conversacion: i64) -> sqlx::Result<bool> {
    let n = sqlx::query(
        "UPDATE contactos k SET ignorado = NULL, etapa = 'interesado', ficha_version = ficha_version + 1 FROM conversaciones c WHERE c.id = $1 AND k.id = c.contacto_id AND k.ignorado = 'solo_credito'",
    )
    .bind(conversacion)
    .execute(base)
    .await?;
    Ok(n.rows_affected() > 0)
}

pub async fn ignorar(base: &PgPool, p: &Persona, conversacion: i64, motivo: Option<&str>) -> sqlx::Result<bool> {
    if !puede_ver(base, p, conversacion).await? {
        return Ok(false);
    }
    let mut t = base.begin().await?;
    let antes: Option<Option<String>> = sqlx::query_scalar(
        "SELECT k.ignorado FROM contactos k JOIN conversaciones c ON k.empresa_id = c.empresa_id AND k.id = c.contacto_id
         WHERE c.empresa_id = $1 AND c.id = $2 FOR UPDATE OF k",
    )
    .bind(p.empresa)
    .bind(conversacion)
    .fetch_optional(&mut *t)
    .await?;
    let n = sqlx::query(
        "UPDATE contactos k SET ignorado = $3 FROM conversaciones c
         WHERE c.empresa_id = $1 AND c.id = $2 AND c.tipo = 'individual' AND k.empresa_id = c.empresa_id AND k.id = c.contacto_id",
    )
    .bind(p.empresa)
    .bind(conversacion)
    .bind(motivo)
    .execute(&mut *t)
    .await?;
    if n.rows_affected() == 0 {
        return Ok(false);
    }
    crate::etiquetas::pedir_motivo(&mut t, p.empresa, conversacion, antes.flatten().as_deref(), motivo).await?;
    let accion = if motivo.is_some() { "ignorar" } else { "dejar_de_ignorar" };
    envios::anotar(&mut t, p.empresa, Some(p.usuario), accion, "conversacion", conversacion).await?;
    envios::avisar(&mut t, p.empresa, conversacion).await?;
    t.commit().await?;
    Ok(true)
}

#[cfg(test)]
mod pruebas {
    use super::es_fecha;

    #[test]
    fn solo_fechas_que_existen() {
        for si in ["2026-12-31", "2028-02-29", "2026-04-30"] {
            assert!(es_fecha(si), "{si}");
        }
        for no in ["2026-02-29", "2026-13-01", "2026-04-31", "2026-1-1", "26-01-01", "2026-00-10", "2026-01-00", "ñ026-01-1", "+026-01-01", ""] {
            assert!(!es_fecha(no), "{no}");
        }
    }
}
