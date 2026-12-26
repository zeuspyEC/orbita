//! Ponerse al día: lo que cada cliente necesita y solo una persona le puede dar. No se quita por verlo ni por el paso de los días.

use sqlx::{FromRow, PgPool};

use crate::voz::DICHO;

/// A quién se le muestra: ni el chat de prueba, ni los ignorados, ni los descartados.
const CUENTA: &str = "v.necesita <> '' AND v.atendido_en IS NULL AND NOT c.de_prueba AND k.ignorado IS NULL AND coalesce(k.etapa, '') <> 'descartado'";

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Pendiente {
    pub id: i64,
    pub conversacion: i64,
    pub cliente: Option<String>,
    pub telefono: Option<String>,
    pub necesita: String,
    pub mandar: bool,
    pub nivel: i16,
    /// Lo que escribió o dijo.
    pub dijo: Option<String>,
    /// Segundos desde 1970.
    pub desde: i64,
}

/// Un aviso sin revisar: falta ver si le toca a una persona y qué necesita el cliente.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct SinRevisar {
    pub id: i64,
    pub texto: String,
    pub para_ti: bool,
    pub dijo: Option<String>,
}

pub async fn sin_revisar(base: &PgPool) -> sqlx::Result<Vec<SinRevisar>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT v.id, v.texto, v.para_ti, {DICHO} AS dijo FROM avisos v JOIN mensajes m ON m.id = v.mensaje_id LEFT JOIN archivos a ON a.mensaje_id = m.id
         WHERE v.necesita IS NULL ORDER BY v.id LIMIT 200"
    )))
    .fetch_all(base)
    .await
}

pub async fn revisado(base: &PgPool, id: i64, necesita: &str, mandar: bool) -> sqlx::Result<()> {
    sqlx::query("UPDATE avisos SET necesita = left($2, 300), mandar = $3 WHERE id = $1").bind(id).bind(necesita).bind(mandar).execute(base).await.map(|_| ())
}

/// Lo que escribió un cliente y todavía no se miró, aunque a ese chat no le conteste Órbita. Los audios, cuando ya están escritos.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Escrito {
    pub empresa: i64,
    pub conversacion: i64,
    pub mensaje: i64,
    pub texto: String,
}

pub async fn sin_mirar(base: &PgPool) -> sqlx::Result<Vec<Escrito>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT m.empresa_id AS empresa, m.conversacion_id AS conversacion, m.id AS mensaje, {DICHO} AS texto
         FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id LEFT JOIN contactos k ON k.id = c.contacto_id LEFT JOIN archivos a ON a.mensaje_id = m.id
         WHERE NOT m.propio AND m.tipo IN ('texto', 'audio') AND m.enviado_en > now() - interval '45 days' AND m.recibido_en < now() - interval '30 seconds'
           AND c.tipo = 'individual' AND NOT c.de_prueba AND k.ignorado IS NULL AND coalesce({DICHO}, '') <> ''
           AND NOT EXISTS (SELECT 1 FROM lo_dicho d WHERE d.mensaje_id = m.id)
         ORDER BY m.enviado_en, m.id LIMIT 300"
    )))
    .fetch_all(base)
    .await
}

/// Queda mirado. Si pide algo que solo una persona puede mandar, entra en la lista; si ese mensaje ya tenía su aviso, no va dos veces.
pub async fn mirado(base: &PgPool, e: &Escrito, necesita: Option<(&str, bool)>) -> sqlx::Result<()> {
    let mut t = base.begin().await?;
    if let Some((que, mandar)) = necesita {
        sqlx::query(
            "INSERT INTO avisos (empresa_id, conversacion_id, mensaje_id, nivel, texto, necesita, mandar, creado_en)
             SELECT $1, $2, m.id, 2, $4, $4, $5, m.enviado_en FROM mensajes m
             WHERE m.id = $3 AND NOT EXISTS (SELECT 1 FROM avisos v WHERE v.mensaje_id = m.id AND v.necesita <> '' AND (v.mandar OR NOT $5))
             ON CONFLICT (mensaje_id, texto) DO NOTHING",
        )
        .bind(e.empresa)
        .bind(e.conversacion)
        .bind(e.mensaje)
        .bind(que)
        .bind(mandar)
        .execute(&mut *t)
        .await?;
    }
    sqlx::query("INSERT INTO lo_dicho (mensaje_id) VALUES ($1) ON CONFLICT DO NOTHING").bind(e.mensaje).execute(&mut *t).await?;
    t.commit().await
}

/// Quita lo que ya se atendió. Si había que mandarle algo, cuando una persona se lo manda; si no, cuando una persona le escribe. Lo que Órbita no entendió
/// también se quita si después el cliente lo aclaró y ella le contestó.
pub async fn quitar_atendidos(base: &PgPool, empresa: Option<i64>) -> sqlx::Result<u64> {
    let n = sqlx::query(
        "UPDATE avisos v SET atendido_en = now(), respuesta_id = x.con
         FROM (SELECT w.id,
                 (SELECT h.id FROM mensajes h WHERE h.conversacion_id = w.conversacion_id AND h.propio AND NOT h.automatico AND h.tipo <> 'aviso'
                    AND (h.enviado_en, h.id) > (m.enviado_en, m.id) AND (NOT w.mandar OR h.tipo IN ('imagen', 'video', 'documento'))
                    ORDER BY h.enviado_en, h.id LIMIT 1) AS con,
                 w.para_ti AND NOT w.mandar
                   AND w.texto LIKE ANY (ARRAY['No queda claro%', 'Mandó un audio%', 'Hoy ya se le dijo%', 'No sonaba natural%', 'Pregunta algo sin regla%'])
                   AND EXISTS (SELECT 1 FROM decisiones d JOIN mensajes s ON s.id = d.mensaje_id
                               WHERE d.conversacion_id = w.conversacion_id AND d.resultado = 'enviada' AND (s.enviado_en, s.id) > (m.enviado_en, m.id)) AS sola
               FROM avisos w JOIN mensajes m ON m.id = w.mensaje_id
               WHERE w.necesita <> '' AND w.atendido_en IS NULL AND ($1::bigint IS NULL OR w.empresa_id = $1)) x
         WHERE x.id = v.id AND (x.con IS NOT NULL OR x.sola)",
    )
    .bind(empresa)
    .execute(base)
    .await?;
    Ok(n.rows_affected())
}

/// Del más urgente al menos y, entre iguales, el que más lleva esperando.
pub async fn listar(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Pendiente>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT v.id, v.conversacion_id AS conversacion, coalesce(k.nombre, c.nombre) AS cliente,
                (SELECT i.valor FROM identidades i WHERE i.contacto_id = c.contacto_id AND i.tipo = 'telefono' LIMIT 1) AS telefono,
                v.necesita, v.mandar, v.nivel, left({DICHO}, 400) AS dijo, extract(epoch FROM coalesce(m.enviado_en, v.creado_en))::bigint AS desde
         FROM avisos v JOIN conversaciones c ON c.id = v.conversacion_id LEFT JOIN contactos k ON k.id = c.contacto_id
              JOIN mensajes m ON m.id = v.mensaje_id LEFT JOIN archivos a ON a.mensaje_id = m.id
         WHERE v.empresa_id = $1 AND {CUENTA} ORDER BY v.nivel DESC, m.enviado_en, v.id LIMIT 500"
    )))
    .bind(empresa)
    .fetch_all(base)
    .await
}

/// Cuántos clientes esperan algo de una persona.
pub async fn cuantos(base: &PgPool, empresa: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(DISTINCT v.conversacion_id) FROM avisos v JOIN conversaciones c ON c.id = v.conversacion_id LEFT JOIN contactos k ON k.id = c.contacto_id
         WHERE v.empresa_id = $1 AND {CUENTA}"
    )))
    .bind(empresa)
    .fetch_one(base)
    .await
}

/// «Ya lo atendí»: por teléfono, en el patio o desde otro número. Todo lo de ese cliente.
pub async fn atendido(base: &PgPool, empresa: i64, conversacion: i64) -> sqlx::Result<u64> {
    let n = sqlx::query(
        "UPDATE avisos SET atendido_en = now(), visto_en = coalesce(visto_en, now())
         WHERE empresa_id = $1 AND conversacion_id = $2 AND necesita <> '' AND atendido_en IS NULL",
    )
    .bind(empresa)
    .bind(conversacion)
    .execute(base)
    .await?;
    Ok(n.rows_affected())
}
