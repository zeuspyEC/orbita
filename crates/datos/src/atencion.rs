//! Tomar, resolver y devolver conversaciones. Cada cambio queda en la auditoría.
//!
//! Una conversación en espera no es de nadie: así ningún cliente queda escondido detrás de quien no está.

use sqlx::{PgConnection, PgPool};

use crate::mensajes::CANAL_AVISOS;
use crate::sesiones::{Persona, Rol};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accion {
    /// Pasa a atenderla quien lo pide. Sirve también para reabrir una resuelta.
    Tomar,
    Resolver,
    /// Vuelve a la espera, sin responsable.
    Devolver,
}

impl Accion {
    pub fn leer(t: &str) -> Option<Self> {
        Some(match t {
            "tomar" => Self::Tomar,
            "resolver" => Self::Resolver,
            "devolver" => Self::Devolver,
            _ => return None,
        })
    }

    fn texto(self) -> &'static str {
        match self {
            Self::Tomar => "tomar",
            Self::Resolver => "resolver",
            Self::Devolver => "devolver",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resultado {
    Hecho,
    /// No existe, o esa persona no la puede ver: no se distingue.
    NoExiste,
    /// Ya no está como la veía quien lo pidió, o el cambio no corresponde.
    Cambio,
}

/// `desde` es el estado que veía la persona en pantalla: si ya no es ese, no se toca nada.
pub async fn aplicar(
    base: &PgPool,
    p: &Persona,
    conversacion: i64,
    accion: Accion,
    desde: &str,
) -> sqlx::Result<Resultado> {
    let mut t = base.begin().await?;
    let fila: Option<(String, String, Option<i64>)> = sqlx::query_as(
        "SELECT tipo, estado, responsable_id FROM conversaciones WHERE empresa_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(p.empresa)
    .bind(conversacion)
    .fetch_optional(&mut *t)
    .await?;
    let Some((tipo, estado, responsable)) = fila else { return Ok(Resultado::NoExiste) };
    if p.rol != Rol::Dueno && responsable.is_some_and(|r| r != p.usuario) {
        return Ok(Resultado::NoExiste);
    }
    let (nuevo, quien) = match accion {
        Accion::Tomar => ("atendiendo", Some(p.usuario)),
        Accion::Resolver => ("resuelta", responsable.or(Some(p.usuario))),
        Accion::Devolver => ("esperando", None),
    };
    if tipo != "individual" || estado != desde || (estado == nuevo && responsable == quien) {
        return Ok(Resultado::Cambio);
    }
    sqlx::query("UPDATE conversaciones SET estado = $3, responsable_id = $4 WHERE empresa_id = $1 AND id = $2")
        .bind(p.empresa)
        .bind(conversacion)
        .bind(nuevo)
        .bind(quien)
        .execute(&mut *t)
        .await?;
    anotar(&mut t, p.empresa, Some(p.usuario), conversacion, accion.texto(), &estado, responsable).await?;
    t.commit().await?;
    Ok(Resultado::Hecho)
}

/// Deja constancia y avisa a las pantallas. El estado en el aviso indica que cambió quién la puede ver.
pub(crate) async fn anotar(
    t: &mut PgConnection,
    empresa: i64,
    usuario: Option<i64>,
    conversacion: i64,
    accion: &str,
    antes: &str,
    responsable: Option<i64>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO auditoria (empresa_id, usuario_id, accion, entidad, entidad_id, detalle)
         VALUES ($1, $2, $3, 'conversacion', $4, jsonb_build_object('estado_anterior', $5::text,
                                                                    'responsable_anterior', $6::bigint))",
    )
    .bind(empresa)
    .bind(usuario)
    .bind(accion)
    .bind(conversacion)
    .bind(antes)
    .bind(responsable)
    .execute(&mut *t)
    .await?;
    sqlx::query("SELECT pg_notify($1, $2)")
        .bind(CANAL_AVISOS)
        .bind(format!("{empresa}:{conversacion}:estado"))
        .execute(&mut *t)
        .await
        .map(|_| ())
}

/// El cliente volvió a escribir: si estaba resuelta, vuelve a la espera. Exige la fila ya bloqueada.
pub(crate) async fn volvio_a_escribir(t: &mut PgConnection, empresa: i64, conversacion: i64) -> sqlx::Result<()> {
    let antes: Option<Option<i64>> = sqlx::query_scalar(
        "SELECT responsable_id FROM conversaciones
         WHERE empresa_id = $1 AND id = $2 AND tipo = 'individual' AND estado = 'resuelta'",
    )
    .bind(empresa)
    .bind(conversacion)
    .fetch_optional(&mut *t)
    .await?;
    let Some(responsable) = antes else { return Ok(()) };
    sqlx::query(
        "UPDATE conversaciones SET estado = 'esperando', responsable_id = NULL WHERE empresa_id = $1 AND id = $2",
    )
    .bind(empresa)
    .bind(conversacion)
    .execute(&mut *t)
    .await?;
    anotar(t, empresa, None, conversacion, "volvio_a_escribir", "resuelta", responsable).await
}
