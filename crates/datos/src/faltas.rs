//! Cuántas veces pidieron el catálogo y no había un PDF que mandar.

use sqlx::{AssertSqlSafe, FromRow, PgPool};

use crate::voz::DICHO;

#[derive(Debug, Clone, FromRow)]
pub struct Llegado {
    pub empresa: i64,
    pub conversacion: i64,
    pub mensaje: i64,
    pub texto: String,
}

/// Lo que escribieron los clientes en los últimos diez minutos, lo atienda quien lo atienda. Solo de negocios con un
/// catálogo conectado; una nota de voz aparece cuando ya se sabe qué dice.
pub async fn llegados(base: &PgPool) -> sqlx::Result<Vec<Llegado>> {
    sqlx::query_as(AssertSqlSafe(format!(
        "SELECT c.empresa_id AS empresa, c.id AS conversacion, m.id AS mensaje, {DICHO} AS texto
         FROM mensajes m JOIN conversaciones c ON c.empresa_id = m.empresa_id AND c.id = m.conversacion_id
         JOIN catalogos t ON t.empresa_id = c.empresa_id
         LEFT JOIN contactos k ON k.empresa_id = c.empresa_id AND k.id = c.contacto_id
         LEFT JOIN archivos a ON a.mensaje_id = m.id
         WHERE c.ultimo_mensaje_en > now() - interval '1 day' AND m.recibido_en > now() - interval '10 minutes'
           AND NOT m.propio AND m.origen = 'en_vivo' AND m.eliminado_en IS NULL AND c.tipo = 'individual' AND NOT c.de_prueba AND k.ignorado IS NULL
           AND {DICHO} IS NOT NULL ORDER BY m.id"
    )))
    .fetch_all(base)
    .await
}

/// Quien insiste en la misma hora cuenta una vez.
pub async fn anotar(base: &PgPool, l: &Llegado, motivo: &str) -> sqlx::Result<bool> {
    sqlx::query(
        "INSERT INTO faltas_catalogo (empresa_id, conversacion_id, mensaje_id, motivo) SELECT $1, $2, $3, $4
         WHERE NOT EXISTS (SELECT 1 FROM faltas_catalogo WHERE conversacion_id = $2 AND creada_en > now() - interval '1 hour')
         ON CONFLICT (mensaje_id) DO NOTHING",
    )
    .bind(l.empresa)
    .bind(l.conversacion)
    .bind(l.mensaje)
    .bind(motivo)
    .execute(base)
    .await
    .map(|r| r.rows_affected() > 0)
}

/// Cuántas veces y a cuántos clientes les faltó.
pub async fn cuantas(base: &PgPool, empresa: i64, dias: i32) -> sqlx::Result<(i64, i64)> {
    sqlx::query_as(
        "SELECT count(*), count(DISTINCT conversacion_id) FROM faltas_catalogo
         WHERE empresa_id = $1 AND creada_en > now() - make_interval(days => $2)",
    )
    .bind(empresa)
    .bind(dias)
    .fetch_one(base)
    .await
}
