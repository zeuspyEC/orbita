//! Lo que un cliente busca y no hay. Mientras espera, no se le insiste; cuando llega uno así, se le escribe (`seguimiento.rs`).

use sqlx::{FromRow, PgConnection, PgPool};

use crate::sesiones::{Persona, Rol};

/// Más de tres a la vez ya no es buscar algo puntual.
const VARIOS: i64 = 3;

#[derive(Debug, Clone, Default, PartialEq, Eq, FromRow)]
pub struct Pedido {
    pub id: i64,
    pub conversacion: i64,
    pub busca: String,
    /// Segundos desde 1970.
    pub creado: i64,
}

pub(crate) async fn anotar(t: &mut PgConnection, empresa: i64, conversacion: i64, mensaje: i64, busca: &str) -> sqlx::Result<()> {
    let busca: String = busca.trim().chars().take(160).collect();
    if busca.chars().count() < 2 {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO pedidos (empresa_id, conversacion_id, mensaje_id, busca) VALUES ($1, $2, $3, $4)
         ON CONFLICT (conversacion_id, busca) DO UPDATE SET mensaje_id = excluded.mensaje_id, cerrado_en = NULL",
    )
    .bind(empresa)
    .bind(conversacion)
    .bind(mensaje)
    .bind(busca)
    .execute(&mut *t)
    .await?;
    sqlx::query("UPDATE pedidos SET cerrado_en = now() WHERE conversacion_id = $1 AND cerrado_en IS NULL AND id NOT IN (SELECT id FROM pedidos WHERE conversacion_id = $1 AND cerrado_en IS NULL ORDER BY mensaje_id DESC, id DESC LIMIT $2)")
        .bind(conversacion)
        .bind(VARIOS)
        .execute(t)
        .await
        .map(|_| ())
}

/// Lo anota desde lo que ya se conversó: la persona le dijo «apenas me llegue uno le aviso». `false`: ya estaba.
pub async fn recordar(base: &PgPool, empresa: i64, conversacion: i64, mensaje: i64, busca: &str) -> sqlx::Result<bool> {
    let ya: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pedidos WHERE conversacion_id = $1 AND (busca = $2 OR mensaje_id >= $3))").bind(conversacion).bind(busca).bind(mensaje).fetch_one(base).await?;
    if !ya {
        let mut t = base.begin().await?;
        anotar(&mut t, empresa, conversacion, mensaje, busca).await?;
        t.commit().await?;
    }
    Ok(!ya)
}

/// Los de clientes a los que todavía se les puede escribir.
pub async fn abiertos(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Pedido>> {
    sqlx::query_as(
        "SELECT p.id, p.conversacion_id AS conversacion, p.busca, extract(epoch FROM p.creado_en)::bigint AS creado FROM pedidos p
           JOIN conversaciones c ON c.id = p.conversacion_id LEFT JOIN contactos k ON k.id = c.contacto_id
         WHERE p.empresa_id = $1 AND p.cerrado_en IS NULL AND p.creado_en > now() - interval '1 year' AND k.ignorado IS NULL ORDER BY p.id DESC LIMIT 5000",
    )
    .bind(empresa)
    .fetch_all(base)
    .await
}

pub async fn de_la_conversacion(base: &PgPool, empresa: i64, conversacion: i64) -> sqlx::Result<Vec<Pedido>> {
    sqlx::query_as(
        "SELECT id, conversacion_id AS conversacion, busca, extract(epoch FROM creado_en)::bigint AS creado FROM pedidos
         WHERE empresa_id = $1 AND conversacion_id = $2 AND cerrado_en IS NULL ORDER BY id DESC",
    )
    .bind(empresa)
    .bind(conversacion)
    .fetch_all(base)
    .await
}

/// Ya no lo busca. `false`: no existe o no la puede ver.
pub async fn cerrar(base: &PgPool, p: &Persona, id: i64) -> sqlx::Result<bool> {
    let n = sqlx::query(
        "UPDATE pedidos p SET cerrado_en = now() FROM conversaciones c
         WHERE p.empresa_id = $1 AND p.id = $2 AND p.cerrado_en IS NULL AND c.id = p.conversacion_id AND ($3 OR c.responsable_id IS NULL OR c.responsable_id = $4)",
    )
    .bind(p.empresa)
    .bind(id)
    .bind(p.rol == Rol::Dueno)
    .bind(p.usuario)
    .execute(base)
    .await?;
    Ok(n.rows_affected() > 0)
}
