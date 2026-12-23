//! Notas de voz pasadas a texto. Aquí solo se guarda lo oído; escucharlas es cosa del servidor.

use sqlx::{FromRow, PgPool};

use crate::mensajes::CANAL_AVISOS;

/// Con esta certeza o más, lo oído vale como si el cliente lo hubiera escrito. Medido en `docs/VOZ.md`. Es la misma de `DICHO`.
pub const FIABLE: i16 = 90;

/// Con esta certeza se oyó lo principal, aunque falle alguna palabra: vale solo si de ahí sale con claridad qué quiere el cliente.
pub const DUDOSO: i16 = 80;

/// Lo que se puede dar por dicho en un mensaje: `a` es su archivo y `m`, el mensaje.
pub(crate) const DICHO: &str = "coalesce(m.texto, CASE WHEN a.certeza >= 90 AND a.oido <> '' THEN a.oido END)";

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct PorOir {
    pub id: i64,
    pub empresa: i64,
    pub ruta: String,
}

/// Pone en espera las que acaban de llegar, aunque falte bajarlas: nadie contesta hasta saber qué dicen.
pub async fn esperar(base: &PgPool) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE archivos a SET oido_en = now() FROM mensajes m
         WHERE m.id = a.mensaje_id AND m.tipo = 'audio' AND a.oido_en IS NULL AND a.estado <> 'no_recuperable'
           AND m.eliminado_en IS NULL AND m.enviado_en > now() - interval '10 minutes'",
    )
    .execute(base)
    .await
    .map(|_| ())
}

/// La siguiente por escuchar: primero lo último que mandó un cliente.
pub async fn siguiente(base: &PgPool) -> sqlx::Result<Option<PorOir>> {
    sqlx::query_as(
        "SELECT a.id, a.empresa_id AS empresa, a.ruta FROM archivos a JOIN mensajes m ON m.id = a.mensaje_id
         WHERE m.tipo = 'audio' AND a.estado = 'disponible' AND a.oido IS NULL AND a.oido_falla IS NULL AND m.eliminado_en IS NULL
         ORDER BY m.enviado_en < now() - interval '1 day', m.propio, m.enviado_en DESC NULLS LAST LIMIT 1",
    )
    .fetch_optional(base)
    .await
}

/// `Err` con el motivo si no se pudo.
pub async fn anotar(base: &PgPool, id: i64, r: Result<(&str, i16), &str>) -> sqlx::Result<()> {
    let (texto, certeza, falla) = match r {
        Ok((t, c)) => (Some(t.replace('\0', "")), Some(c.clamp(0, 100)), None),
        Err(e) => (None, None, Some(e)),
    };
    sqlx::query(
        "WITH a AS (UPDATE archivos SET oido = $2, certeza = $3, oido_falla = $4, oido_en = coalesce(oido_en, now())
                    WHERE id = $1 RETURNING mensaje_id)
         SELECT pg_notify($5, m.empresa_id || ':' || m.conversacion_id) FROM a JOIN mensajes m ON m.id = a.mensaje_id",
    )
    .bind(id)
    .bind(texto)
    .bind(certeza)
    .bind(falla)
    .bind(CANAL_AVISOS)
    .execute(base)
    .await
    .map(|_| ())
}

/// Cuántas hay escuchadas y cuántas faltan.
pub async fn cuenta(base: &PgPool, empresa: i64) -> sqlx::Result<(i64, i64)> {
    sqlx::query_as(
        "SELECT count(a.oido), count(*) FILTER (WHERE a.oido IS NULL AND a.oido_falla IS NULL)
         FROM archivos a JOIN mensajes m ON m.id = a.mensaje_id
         WHERE a.empresa_id = $1 AND m.tipo = 'audio' AND a.estado = 'disponible' AND m.eliminado_en IS NULL",
    )
    .bind(empresa)
    .fetch_one(base)
    .await
}

#[test]
fn la_misma_certeza_en_los_dos_sitios() {
    assert!(DICHO.contains(&format!("a.certeza >= {FIABLE} ")));
}
