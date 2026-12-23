//! Números y cuentas por los que entran los mensajes.

use sqlx::PgPool;

use crate::mensajes::CANAL_AVISOS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estado {
    Desconectada,
    /// Muestra un QR o un código y espera al teléfono.
    Vinculando,
    Conectada,
    /// No se arregla sola: hay que vincular de nuevo, esperar un bloqueo o actualizar.
    RequiereIntervencion,
}

impl Estado {
    fn texto(self) -> &'static str {
        match self {
            Self::Desconectada => "desconectada",
            Self::Vinculando => "vinculando",
            Self::Conectada => "conectada",
            Self::RequiereIntervencion => "requiere_intervencion",
        }
    }
}

pub async fn crear(base: &PgPool, empresa: i64, canal: &str, nombre: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar("INSERT INTO conexiones (empresa_id, canal, nombre) VALUES ($1, $2, $3) RETURNING id")
        .bind(empresa)
        .bind(canal)
        .bind(nombre)
        .fetch_one(base)
        .await
}

pub async fn empresa_de(base: &PgPool, conexion: i64, canal: &str) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar("SELECT empresa_id FROM conexiones WHERE id = $1 AND canal = $2")
        .bind(conexion)
        .bind(canal)
        .fetch_optional(base)
        .await
}

/// Todas las de un canal, con su empresa.
pub async fn del_canal(base: &PgPool, canal: &str) -> sqlx::Result<Vec<(i64, i64)>> {
    sqlx::query_as("SELECT id, empresa_id FROM conexiones WHERE canal = $1 ORDER BY id").bind(canal).fetch_all(base).await
}

/// Si pasa este tiempo sin señales de un conector «conectado», se da por caído.
const SILENCIO: &str = "45 seconds";

/// El conector lo repite cada pocos segundos: así se nota también cuando se cae sin despedirse.
/// Avisa a las pantallas solo si hay algo que cambiar.
pub async fn latir(base: &PgPool, conexion: i64, estado: Estado, motivo: Option<&str>) -> sqlx::Result<()> {
    sqlx::query(
        "WITH antes AS (SELECT empresa_id, estado, motivo, latido_en FROM conexiones WHERE id = $1 FOR UPDATE),
         c AS (UPDATE conexiones SET estado = $2, motivo = $3, latido_en = now() WHERE id = $1)
         SELECT pg_notify($4, empresa_id || ':conexion') FROM antes
         WHERE (estado, motivo) IS DISTINCT FROM ($2, $3) OR latido_en IS NULL OR latido_en < now() - $5::interval",
    )
    .bind(conexion)
    .bind(estado.texto())
    .bind(motivo)
    .bind(CANAL_AVISOS)
    .bind(SILENCIO)
    .execute(base)
    .await
    .map(|_| ())
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Conexion {
    pub id: i64,
    pub canal: String,
    pub nombre: String,
    pub estado: String,
    pub motivo: Option<String>,
    /// Una persona permitió responder desde aquí.
    pub envia: bool,
    /// Nunca entró un teléfono ni tiene conversaciones: se puede quitar.
    pub sin_usar: bool,
}

pub async fn listar(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Conexion>> {
    sqlx::query_as(
        "SELECT id, canal, nombre, CASE WHEN caido THEN 'desconectada' ELSE estado END AS estado,
                CASE WHEN caido THEN 'El conector no da señales' ELSE motivo END AS motivo, envia,
                cuenta IS NULL AND NOT EXISTS (SELECT 1 FROM conversaciones v WHERE v.conexion_id = c.id) AS sin_usar
         FROM (SELECT *, estado = 'conectada' AND coalesce(latido_en, '-infinity') < now() - $2::interval AS caido
               FROM conexiones WHERE empresa_id = $1) c ORDER BY id",
    )
    .bind(empresa)
    .bind(SILENCIO)
    .fetch_all(base)
    .await
}
