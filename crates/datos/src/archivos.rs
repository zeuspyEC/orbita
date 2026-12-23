//! Fotos, audios, videos y documentos de los mensajes. Aquí solo consta qué son; el contenido va a una carpeta,
//! con su huella por nombre: el mismo archivo reenviado diez veces ocupa una vez.

use sqlx::{FromRow, PgPool};

use crate::bandeja::puede_ver;
use crate::mensajes::{CANAL_AVISOS, Identidad, Nuevo};
use crate::sesiones::Persona;

/// Mayor que esto no se baja: llenaría la memoria al descifrarlo.
pub const MAXIMO: i64 = 100 << 20;
/// Hasta aquí se baja solo. Un video espera a que alguien lo pida.
const SOLO: i64 = 10 << 20;
/// Lo que puede ocupar lo que se baja solo. Después, solo lo que alguien pida.
const TOPE: i64 = 2 << 30;
const INTENTOS: i32 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adjunto {
    pub mime: Option<String>,
    pub nombre: Option<String>,
    pub bytes: Option<i64>,
    pub sha256: Vec<u8>,
    pub ruta_canal: String,
    pub clave: Vec<u8>,
    pub huella_canal: Vec<u8>,
    /// Ancho y alto, si es una imagen o un video.
    pub medida: Option<(i32, i32)>,
}

/// Anota los de mensajes ya guardados. Repetirlo no cambia nada.
pub async fn anotar(base: &PgPool, empresa: i64, conversacion: i64, lote: &[(&Nuevo, Adjunto)]) -> sqlx::Result<()> {
    for (m, a) in lote {
        let Identidad::Externa(id) = &m.identidad else { continue };
        let limpio = |t: &Option<String>| t.as_ref().map(|t| t.replace('\0', ""));
        sqlx::query(
            "INSERT INTO archivos (empresa_id, mensaje_id, mime, nombre, bytes, sha256, ruta_canal, clave, huella_canal,
                                   ancho, alto)
             SELECT empresa_id, id, $6, $7, $8, $9, $10, $11, $12, $13, $14 FROM mensajes
             WHERE empresa_id = $1 AND conversacion_id = $2 AND id_externo = $3 AND autor_externo = $4 AND propio = $5
             ON CONFLICT (mensaje_id) DO NOTHING",
        )
        .bind(empresa)
        .bind(conversacion)
        .bind(id)
        .bind(&m.autor)
        .bind(m.propio)
        .bind(limpio(&a.mime))
        .bind(limpio(&a.nombre))
        .bind(a.bytes.filter(|b| *b >= 0))
        .bind(&a.sha256)
        .bind(&a.ruta_canal)
        .bind(&a.clave)
        .bind(&a.huella_canal)
        .bind(a.medida.map(|m| m.0))
        .bind(a.medida.map(|m| m.1))
        .execute(base)
        .await?;
    }
    Ok(())
}

#[derive(Debug, Clone, FromRow)]
pub struct Pendiente {
    pub id: i64,
    pub tipo: String,
    pub bytes: Option<i64>,
    pub sha256: Vec<u8>,
    pub ruta_canal: String,
    pub clave: Vec<u8>,
    pub huella_canal: Vec<u8>,
    /// Alguien lo espera: si el canal ya no lo tiene, merece la pena pedírselo al teléfono.
    pub pedido: bool,
    pub chat: String,
    pub mensaje: String,
    pub autor: String,
    pub propio: bool,
}

/// El siguiente por bajar: con `pedidos`, lo que alguien espera; sin él, lo reciente y ligero. Van por separado porque
/// pedirle uno antiguo al teléfono puede tardar medio minuto.
pub async fn siguiente(base: &PgPool, conexion: i64, pedidos: bool) -> sqlx::Result<Option<Pendiente>> {
    sqlx::query_as(
        "SELECT a.id, m.tipo, a.bytes, a.sha256, a.ruta_canal, a.clave, a.huella_canal, a.pedido_en IS NOT NULL AS pedido,
                c.id_externo AS chat, m.id_externo AS mensaje, m.autor_externo AS autor, m.propio
         FROM archivos a JOIN mensajes m ON m.id = a.mensaje_id JOIN conversaciones c ON c.id = m.conversacion_id
         WHERE c.conexion_id = $1 AND a.estado = 'pendiente' AND a.proximo_en <= now() AND a.ruta_canal IS NOT NULL
           AND m.eliminado_en IS NULL AND coalesce(a.bytes, 0) <= $4
           AND (a.pedido_en IS NOT NULL) = $5
           AND ($5 OR (a.motivo IS NULL AND m.tipo IN ('imagen', 'audio', 'documento', 'sticker') AND a.bytes <= $2
                    AND m.enviado_en > now() - interval '30 days'
                    -- Una nota de voz, o lo que acaba de llegar, siempre. Lo demás, mientras quepa: la misma foto enviada a cien clientes
                    -- está una sola vez en el disco.
                    AND (m.tipo = 'audio' OR m.enviado_en > now() - interval '3 days'
                      OR (SELECT coalesce(sum(b), 0) FROM (SELECT max(bytes) AS b FROM archivos WHERE estado = 'disponible' GROUP BY sha256) x) < $3)))
         ORDER BY a.pedido_en DESC NULLS LAST, m.enviado_en DESC NULLS LAST LIMIT 1",
    )
    .bind(conexion)
    .bind(SOLO)
    .bind(TOPE)
    .bind(MAXIMO)
    .bind(pedidos)
    .fetch_optional(base)
    .await
}

const AVISO: &str = "SELECT pg_notify($2, m.empresa_id || ':' || m.conversacion_id) FROM a JOIN mensajes m ON m.id = a.mensaje_id";

pub async fn listo(base: &PgPool, id: i64, ruta: &str, bytes: i64) -> sqlx::Result<()> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "WITH a AS (UPDATE archivos SET estado = 'disponible', ruta = $3, bytes = $4, motivo = NULL WHERE id = $1 RETURNING mensaje_id)
         {AVISO}"
    )))
    .bind(id)
    .bind(CANAL_AVISOS)
    .bind(ruta)
    .bind(bytes)
    .execute(base)
    .await
    .map(|_| ())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Falla {
    /// Un corte: se repite, cada vez más espaciado.
    Pasajera,
    /// El canal ya no lo tiene. Si alguien lo pide, se le puede pedir al teléfono.
    Caducado,
    /// Se le pidió al teléfono y no contestó: suele estar en reposo o sin internet.
    SinTelefono,
    /// Ni el teléfono lo tiene.
    Perdido,
}

const CADUCADO: &str = "WhatsApp ya no lo guarda";
const SIN_TELEFONO: &str = "Es antiguo y solo lo tiene el teléfono, que no contestó. Abre WhatsApp en él y vuelve a pedirlo";

/// Lo que WhatsApp ya borró se le pide al teléfono sin que nadie lo pida, de uno en uno y solo si nadie espera otro:
/// sin oír un audio no se sabe qué pidió el cliente. Primero audios, luego fotos y documentos, de lo nuevo a lo viejo.
/// No reinicia los intentos: si el teléfono no contesta, cada vuelta espera más (hasta un día y medio).
pub async fn pedir_caducado(base: &PgPool, conexion: i64) -> sqlx::Result<bool> {
    let n = sqlx::query(
        "UPDATE archivos SET pedido_en = now() WHERE id = (
           SELECT a.id FROM archivos a JOIN mensajes m ON m.id = a.mensaje_id JOIN conversaciones c ON c.id = m.conversacion_id
           WHERE c.conexion_id = $1 AND a.estado = 'pendiente' AND a.pedido_en IS NULL AND a.ruta_canal IS NOT NULL
             AND a.motivo IN ($2, $3) AND a.proximo_en <= now() AND m.eliminado_en IS NULL
             AND m.tipo IN ('audio', 'imagen', 'documento', 'sticker') AND coalesce(a.bytes, 0) <= $4
             AND NOT EXISTS (SELECT 1 FROM archivos b WHERE b.estado = 'pendiente' AND b.pedido_en IS NOT NULL)
             AND (SELECT coalesce(sum(bytes), 0) FROM archivos WHERE estado = 'disponible') < $5
           ORDER BY m.tipo <> 'audio', m.tipo <> 'imagen', m.enviado_en DESC NULLS LAST LIMIT 1)",
    )
    .bind(conexion)
    .bind(CADUCADO)
    .bind(SIN_TELEFONO)
    .bind(SOLO)
    .bind(TOPE)
    .execute(base)
    .await?
    .rows_affected();
    Ok(n > 0)
}

pub async fn fallo(base: &PgPool, id: i64, que: Falla) -> sqlx::Result<()> {
    let (motivo, definitivo) = match que {
        Falla::Pasajera => (None, false),
        Falla::Caducado => (Some(CADUCADO), false),
        Falla::SinTelefono => (Some(SIN_TELEFONO), false),
        Falla::Perdido => (Some("Ya no está en WhatsApp ni en el teléfono"), true),
    };
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "WITH a AS (UPDATE archivos SET intentos = intentos + 1,
                proximo_en = now() + interval '30 seconds' * power(4, least(intentos, 6)),
                estado = CASE WHEN $4 THEN 'no_recuperable' ELSE estado END,
                motivo = coalesce($3::text, CASE WHEN intentos + 1 >= $5 THEN 'No se pudo descargar' END),
                pedido_en = CASE WHEN $3::text IS NULL AND intentos + 1 < $5 THEN pedido_en END
              WHERE id = $1 RETURNING mensaje_id)
         {AVISO}"
    )))
    .bind(id)
    .bind(CANAL_AVISOS)
    .bind(motivo)
    .bind(definitivo)
    .bind(INTENTOS)
    .execute(base)
    .await
    .map(|_| ())
}

/// ¿Algún mensaje lleva este archivo?
pub async fn en_uso(base: &PgPool, ruta: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM archivos WHERE ruta = $1)").bind(ruta).fetch_one(base).await
}

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Guardado {
    pub conversacion: i64,
    pub mime: Option<String>,
    pub nombre: Option<String>,
    /// `None` si todavía no está en esta PC.
    pub ruta: Option<String>,
}

/// `None` si no existe, si se eliminó o si esa persona no puede ver la conversación.
pub async fn ver(base: &PgPool, p: &Persona, mensaje: i64) -> sqlx::Result<Option<Guardado>> {
    let g: Option<Guardado> = sqlx::query_as(
        "SELECT m.conversacion_id AS conversacion, a.mime, a.nombre, CASE WHEN a.estado = 'disponible' THEN a.ruta END AS ruta
         FROM archivos a JOIN mensajes m ON m.id = a.mensaje_id
         WHERE m.empresa_id = $1 AND m.id = $2 AND m.eliminado_en IS NULL",
    )
    .bind(p.empresa)
    .bind(mensaje)
    .fetch_optional(base)
    .await?;
    match g {
        Some(g) if puede_ver(base, p, g.conversacion).await? => Ok(Some(g)),
        _ => Ok(None),
    }
}

/// Alguien lo quiere ya. `false` si no existe o no puede verlo.
pub async fn pedir(base: &PgPool, p: &Persona, mensaje: i64) -> sqlx::Result<bool> {
    if ver(base, p, mensaje).await?.is_none() {
        return Ok(false);
    }
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "WITH a AS (UPDATE archivos SET pedido_en = now(), proximo_en = now(), intentos = 0, estado = 'pendiente', motivo = NULL
                    WHERE mensaje_id = $1 AND estado <> 'disponible' RETURNING mensaje_id)
         {AVISO}"
    )))
    .bind(mensaje)
    .bind(CANAL_AVISOS)
    .execute(base)
    .await?;
    Ok(true)
}

/// La carpeta se borró o se cambió de PC: vuelve a quedar por descargar.
pub async fn falta(base: &PgPool, mensaje: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE archivos SET estado = 'pendiente', ruta = NULL WHERE mensaje_id = $1 AND estado = 'disponible'")
        .bind(mensaje)
        .execute(base)
        .await
        .map(|_| ())
}
