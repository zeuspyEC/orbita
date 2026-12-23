//! En qué punto va cada cliente, siempre con una sola marca: se ve en Órbita y es su etiqueta en WhatsApp Business. Cuál le toca lo
//! decide el servidor (`marcas.rs`); aquí se lee lo que hace falta y se deja pedida en el teléfono.

use sqlx::{FromRow, PgPool};

use crate::envios;
use crate::voz::DICHO;

/// Nombre y color (de los 20 de WhatsApp). WhatsApp admite 20 etiquetas propias: con las de ignorar y las del dueño caben justas.
pub const MARCAS: [(&str, i32); 8] = [
    ("Con cita", 3),
    ("Negociando", 4),
    ("Interesado", 2),
    ("Vende o cambia", 12),
    ("Atendido en el patio", 6),
    ("En seguimiento", 7),
    ("No contesta", 15),
    ("No le interesa", 16),
];

#[derive(Debug, Clone, Default, PartialEq, Eq, FromRow)]
pub struct Cliente {
    pub conversacion: i64,
    pub marca: Option<String>,
    pub ignorado: bool,
    pub etapa: Option<String>,
    pub interes: Option<i32>,
    pub cita: bool,
    /// Lo atendieron en el patio hace poco.
    pub patio: bool,
    /// Segundos desde lo último que escribió. `None`: nunca escribió.
    pub callado: Option<i64>,
    /// Lo último que escribió, del más nuevo al más viejo, uno por renglón.
    pub dijo: String,
}

pub async fn clientes(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Cliente>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT c.id AS conversacion, c.marca, k.ignorado IS NOT NULL AS ignorado, k.etapa, c.interes,
                EXISTS (SELECT 1 FROM citas z WHERE z.conversacion_id = c.id AND z.estado IN ('por_confirmar', 'confirmada') AND z.para > now()) AS cita, coalesce(c.patio_en > now() - interval '15 days', false) AS patio,
                (SELECT extract(epoch FROM now() - max(m.enviado_en))::bigint FROM mensajes m WHERE m.conversacion_id = c.id AND NOT m.propio AND m.tipo <> 'aviso') AS callado,
                coalesce((SELECT string_agg(x.t, E'\\n' ORDER BY x.id DESC) FROM (SELECT m.id, replace({DICHO}, E'\\n', ' ') AS t FROM mensajes m
                    LEFT JOIN archivos a ON a.mensaje_id = m.id WHERE m.conversacion_id = c.id AND NOT m.propio AND m.tipo <> 'aviso'
                    ORDER BY m.id DESC LIMIT 12) x WHERE x.t IS NOT NULL), '') AS dijo
         FROM conversaciones c JOIN conexiones x ON x.id = c.conexion_id AND x.canal = 'whatsapp' LEFT JOIN contactos k ON k.id = c.contacto_id
         WHERE c.empresa_id = $1 AND c.tipo = 'individual' AND NOT c.de_prueba AND c.ultimo_mensaje_en IS NOT NULL ORDER BY c.ultimo_mensaje_en DESC"
    )))
    .bind(empresa)
    .fetch_all(base)
    .await
}

/// Lo escrito en los chats de quienes no tienen un nombre puesto por alguien: (contacto, el que tiene, si es nuestro, texto), del más
/// nuevo al más viejo.
pub async fn sin_nombre(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<(i64, Option<String>, bool, String)>> {
    sqlx::query_as(
        "SELECT k.id, k.nombre, m.propio, m.texto FROM contactos k JOIN conversaciones c ON c.contacto_id = k.id AND c.tipo = 'individual' AND NOT c.de_prueba
         JOIN mensajes m ON m.conversacion_id = c.id AND m.tipo = 'texto' AND NOT m.automatico AND length(m.texto) <= 300
         WHERE k.empresa_id = $1 AND (k.nombre IS NULL OR k.nombre_origen = 'perfil') ORDER BY k.id, m.enviado_en DESC, m.id DESC",
    )
    .bind(empresa)
    .fetch_all(base)
    .await
}

/// El nombre que se usó en el chat. No toca el que escribió una persona ni el de la agenda.
pub async fn nombrar(base: &PgPool, empresa: i64, contacto: i64, nombre: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE contactos SET nombre = $3, nombre_origen = 'chat' WHERE empresa_id = $1 AND id = $2 AND (nombre IS NULL OR nombre_origen = 'perfil')")
        .bind(empresa)
        .bind(contacto)
        .bind(nombre)
        .execute(base)
        .await
        .map(|_| ())
}

/// Cambia la marca y pide el cambio en el teléfono: quita la que Órbita había puesto y pone la nueva. `None`: se queda sin marca.
pub async fn poner(base: &PgPool, empresa: i64, conversacion: i64, antes: Option<&str>, ahora: Option<&str>) -> sqlx::Result<()> {
    let mut t = base.begin().await?;
    let n = sqlx::query("UPDATE conversaciones SET marca = $3 WHERE empresa_id = $1 AND id = $2 AND marca IS NOT DISTINCT FROM $4")
        .bind(empresa)
        .bind(conversacion)
        .bind(ahora)
        .bind(antes)
        .execute(&mut *t)
        .await?;
    if n.rows_affected() == 0 {
        return Ok(());
    }
    for (accion, nombre) in [("quitar", antes), ("poner", ahora)] {
        let Some((nombre, color)) = nombre.and_then(|n| MARCAS.iter().find(|m| m.0 == n)) else { continue };
        sqlx::query(
            "INSERT INTO etiquetas_pedidos (empresa_id, conexion_id, accion, nombre, color, chat)
             SELECT empresa_id, conexion_id, $3, $4, $5, id_externo FROM conversaciones WHERE empresa_id = $1 AND id = $2",
        )
        .bind(empresa)
        .bind(conversacion)
        .bind(accion)
        .bind(nombre)
        .bind(color)
        .execute(&mut *t)
        .await?;
    }
    envios::avisar(&mut t, empresa, conversacion).await?;
    t.commit().await
}
