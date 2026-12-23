//! Etiquetas de WhatsApp Business en las dos direcciones. Cada motivo para dejar de tratar con un cliente tiene su
//! etiqueta: ponerla en el teléfono lo ignora en Órbita y marcarlo en Órbita la pone en el teléfono.
//! El conector lee las etiquetas en cada ronda, aplica lo que cambió y lleva allá lo que se pidió aquí.

use std::collections::HashSet;

use sqlx::{PgConnection, PgPool};

use crate::envios;
use crate::sesiones::{Persona, Rol};

/// Motivo de ignorar, nombre de su etiqueta y color (de los 20 que tiene WhatsApp).
pub const MOTIVOS: [(&str, &str, i32); 9] = [
    ("ya_compro", "Ya compró", 5),
    ("hizo_negocio", "Ya hizo negocio", 6),
    ("hizo_cambio", "Ya hizo un cambio", 9),
    ("comision", "Carro a comisión", 11),
    ("no_responder", "No responder", 1),
    ("no_es_cliente", "No es cliente", 14),
    ("problema", "Cliente problema", 0),
    ("otro", "Ignorado", 17),
    ("solo_credito", "Solo crédito", 10),
];

fn clave(nombre: &str) -> String {
    nombre.trim().to_lowercase()
}

/// El motivo que corresponde a una etiqueta, por su nombre y sin importar mayúsculas.
pub fn motivo_de(nombre: &str) -> Option<&'static str> {
    let n = clave(nombre);
    MOTIVOS.iter().find(|m| clave(m.1) == n).map(|m| m.0)
}

pub fn etiqueta_de(motivo: &str) -> Option<(&'static str, i32)> {
    MOTIVOS.iter().find(|m| m.0 == motivo).map(|m| (m.1, m.2))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leida {
    pub id: String,
    pub nombre: String,
    pub color: Option<i32>,
    pub propia: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Pedido {
    pub id: i64,
    pub accion: String,
    pub nombre: String,
    pub color: Option<i32>,
    pub chat: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Etiqueta {
    pub conexion: i64,
    pub nombre: String,
    pub color: Option<i32>,
    pub chats: i64,
    pub motivo: Option<String>,
}

/// Pide cambiar la etiqueta del chat en WhatsApp cuando cambia el motivo en Órbita. Va en la misma transacción.
pub(crate) async fn pedir_motivo(t: &mut PgConnection, empresa: i64, conversacion: i64, antes: Option<&str>, ahora: Option<&str>) -> sqlx::Result<()> {
    if antes == ahora {
        return Ok(());
    }
    for (accion, motivo) in [("quitar", antes), ("poner", ahora)] {
        let Some((nombre, color)) = motivo.and_then(etiqueta_de) else { continue };
        sqlx::query(
            "INSERT INTO etiquetas_pedidos (empresa_id, conexion_id, accion, nombre, color, chat)
             SELECT empresa_id, conexion_id, $3, $4, $5, id_externo FROM conversaciones WHERE empresa_id = $1 AND id = $2 AND tipo = 'individual'",
        )
        .bind(empresa)
        .bind(conversacion)
        .bind(accion)
        .bind(nombre)
        .bind(color)
        .execute(&mut *t)
        .await?;
    }
    Ok(())
}

/// Pide crear en cada número las etiquetas de los motivos que todavía no tiene. Solo el dueño. Devuelve cuántas pidió.
pub async fn crear_todas(base: &PgPool, p: &Persona) -> sqlx::Result<Option<u64>> {
    if p.rol != Rol::Dueno {
        return Ok(None);
    }
    let mut t = base.begin().await?;
    let mut n = 0;
    for (_, nombre, color) in MOTIVOS {
        n += sqlx::query(
            "INSERT INTO etiquetas_pedidos (empresa_id, conexion_id, accion, nombre, color)
             SELECT x.empresa_id, x.id, 'crear', $2, $3 FROM conexiones x
             WHERE x.empresa_id = $1 AND x.canal = 'whatsapp'
               AND NOT EXISTS (SELECT 1 FROM etiquetas e WHERE e.conexion_id = x.id AND lower(e.nombre) = lower($2))
               AND NOT EXISTS (SELECT 1 FROM etiquetas_pedidos d WHERE d.conexion_id = x.id AND d.hecho_en IS NULL AND d.accion = 'crear' AND lower(d.nombre) = lower($2))",
        )
        .bind(p.empresa)
        .bind(nombre)
        .bind(color)
        .execute(&mut *t)
        .await?
        .rows_affected();
    }
    envios::anotar(&mut t, p.empresa, Some(p.usuario), "crear_etiquetas", "empresa", p.empresa).await?;
    t.commit().await?;
    Ok(Some(n))
}

/// Las etiquetas leídas de cada número, con cuántos chats tienen y, si la tiene, qué motivo representan.
pub async fn ver(base: &PgPool, p: &Persona) -> sqlx::Result<Vec<Etiqueta>> {
    let filas: Vec<(i64, String, Option<i32>, i64)> = sqlx::query_as(
        "SELECT e.conexion_id, e.nombre, e.color, (SELECT count(*) FROM etiquetas_chats c WHERE c.conexion_id = e.conexion_id AND c.etiqueta = e.id_externo)
         FROM etiquetas e WHERE e.empresa_id = $1 ORDER BY e.conexion_id, e.nombre",
    )
    .bind(p.empresa)
    .fetch_all(base)
    .await?;
    Ok(filas
        .into_iter()
        .map(|(conexion, nombre, color, chats)| Etiqueta { conexion, motivo: motivo_de(&nombre).map(str::to_owned), nombre, color, chats })
        .collect())
}

pub async fn pendientes(base: &PgPool, conexion: i64) -> sqlx::Result<Vec<Pedido>> {
    sqlx::query_as("SELECT id, accion, nombre, color, chat FROM etiquetas_pedidos WHERE conexion_id = $1 AND hecho_en IS NULL ORDER BY id LIMIT 50")
        .bind(conexion)
        .fetch_all(base)
        .await
}

pub async fn hecho(base: &PgPool, pedido: i64, error: Option<&str>) -> sqlx::Result<()> {
    sqlx::query("UPDATE etiquetas_pedidos SET hecho_en = now(), error = $2 WHERE id = $1").bind(pedido).bind(error).execute(base).await.map(|_| ())
}

/// La conversación de un chat de WhatsApp: por su dirección o, si WhatsApp la da en la otra forma (número o LID),
/// por la identidad del contacto.
const CONVERSACION: &str = "SELECT c.id, c.contacto_id FROM conversaciones c
     WHERE c.conexion_id = $1 AND c.tipo = 'individual' AND (c.id_externo = $2 OR EXISTS (
       SELECT 1 FROM identidades i WHERE i.empresa_id = c.empresa_id AND i.contacto_id = c.contacto_id AND i.canal = 'whatsapp'
         AND i.valor = split_part($2, '@', 1)
         AND i.tipo = CASE WHEN $2 LIKE '%@lid' THEN 'lid' ELSE 'telefono' END))
     ORDER BY c.id_externo = $2 DESC, c.id LIMIT 1";

/// Guarda lo que se leyó del teléfono y aplica a los clientes lo que cambió desde la vez anterior: una etiqueta de
/// motivo puesta allá lo ignora aquí y quitada lo recupera (si seguía ignorado por ese motivo). La primera lectura de
/// un número trae todo lo que ya estaba etiquetado. Los chats con algo pedido desde aquí sin hacer se dejan para la
/// ronda siguiente, para no deshacer lo que alguien acaba de marcar. Devuelve a cuántos clientes cambió.
pub async fn guardar_vista(base: &PgPool, empresa: i64, conexion: i64, leidas: &[Leida], chats: &[(String, String)]) -> sqlx::Result<u64> {
    let mut t = base.begin().await?;
    // Una ronda a la vez por número.
    sqlx::query("SELECT pg_advisory_xact_lock(7019, $1::int)").bind(conexion as i32).execute(&mut *t).await?;
    let antes: Vec<(String, String)> = sqlx::query_as(
        "SELECT e.nombre, c.chat FROM etiquetas_chats c JOIN etiquetas e ON e.conexion_id = c.conexion_id AND e.id_externo = c.etiqueta
         WHERE c.conexion_id = $1",
    )
    .bind(conexion)
    .fetch_all(&mut *t)
    .await?;
    let nombre_de = |id: &str| leidas.iter().find(|l| l.id == id).map(|l| l.nombre.as_str());
    let ahora: HashSet<(&'static str, &str)> = chats.iter().filter_map(|(e, c)| Some((motivo_de(nombre_de(e)?)?, c.as_str()))).collect();
    let previo: HashSet<(&'static str, &str)> = antes.iter().filter_map(|(n, c)| Some((motivo_de(n)?, c.as_str()))).collect();

    sqlx::query("DELETE FROM etiquetas WHERE conexion_id = $1").bind(conexion).execute(&mut *t).await?;
    for l in leidas {
        sqlx::query("INSERT INTO etiquetas (empresa_id, conexion_id, id_externo, nombre, color, propia) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(empresa)
            .bind(conexion)
            .bind(&l.id)
            .bind(&l.nombre)
            .bind(l.color)
            .bind(l.propia)
            .execute(&mut *t)
            .await?;
    }
    for (e, c) in chats {
        if nombre_de(e).is_some() {
            sqlx::query("INSERT INTO etiquetas_chats (conexion_id, etiqueta, chat) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING")
                .bind(conexion)
                .bind(e)
                .bind(c)
                .execute(&mut *t)
                .await?;
        }
    }

    let mut cambios = 0;
    let puestos = ahora.difference(&previo).map(|(m, c)| (*m, *c, true));
    let quitados = previo.difference(&ahora).map(|(m, c)| (*m, *c, false));
    for (motivo, chat, puesto) in puestos.chain(quitados).collect::<Vec<_>>() {
        let Some((conv, contacto)): Option<(i64, i64)> = sqlx::query_as(CONVERSACION).bind(conexion).bind(chat).fetch_optional(&mut *t).await? else {
            continue;
        };
        let esperando: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM etiquetas_pedidos WHERE conexion_id = $1 AND chat = $2 AND hecho_en IS NULL)")
                .bind(conexion)
                .bind(chat)
                .fetch_one(&mut *t)
                .await?;
        if esperando {
            continue;
        }
        let n = if puesto {
            sqlx::query("UPDATE contactos SET ignorado = $3 WHERE empresa_id = $1 AND id = $2 AND ignorado IS DISTINCT FROM $3")
        } else {
            sqlx::query("UPDATE contactos SET ignorado = NULL WHERE empresa_id = $1 AND id = $2 AND ignorado = $3")
        }
        .bind(empresa)
        .bind(contacto)
        .bind(motivo)
        .execute(&mut *t)
        .await?
        .rows_affected();
        if n > 0 {
            let accion = if puesto { "ignorar_por_etiqueta" } else { "dejar_de_ignorar_por_etiqueta" };
            envios::anotar(&mut t, empresa, None, accion, "conversacion", conv).await?;
            envios::avisar(&mut t, empresa, conv).await?;
            cambios += n;
        }
    }
    t.commit().await?;
    Ok(cambios)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn cada_motivo_tiene_su_etiqueta_y_vuelve() {
        for (m, n, _) in MOTIVOS {
            assert_eq!(motivo_de(n), Some(m));
            assert_eq!(motivo_de(&format!("  {}  ", n.to_uppercase())), Some(m), "sin importar mayúsculas ni espacios");
            assert_eq!(etiqueta_de(m).map(|x| x.0), Some(n));
        }
        assert_eq!(motivo_de("Nuevo cliente"), None, "las etiquetas que no son de motivo no ignoran a nadie");
        let colores: HashSet<i32> = MOTIVOS.iter().map(|m| m.2).collect();
        assert_eq!(colores.len(), MOTIVOS.len(), "cada una con su color");
        assert!(MOTIVOS.iter().all(|m| crate::fichas::IGNORADOS.contains(&m.0)));
        assert_eq!(MOTIVOS.len(), crate::fichas::IGNORADOS.len());
    }
}
