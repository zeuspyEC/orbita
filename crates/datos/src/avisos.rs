//! Lo que le conviene ver al dueño, por prioridad. Se anota junto con la decisión; lo muestran la pantalla y la aplicación del teléfono.

use sqlx::{FromRow, PgConnection, PgPool};

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Aviso {
    pub id: i64,
    pub conversacion: i64,
    pub cliente: Option<String>,
    /// Para llamarlo desde el aviso.
    pub telefono: Option<String>,
    /// 3 urgente, 2 importante, 1 para cuando pueda.
    pub nivel: i16,
    pub texto: String,
    /// Lo último que escribió el cliente.
    pub dijo: Option<String>,
    /// Segundos desde 1970.
    pub creado: i64,
    pub visto: bool,
}

/// `para_ti`: Órbita no contestó y le toca a una persona.
pub(crate) async fn anotar(t: &mut PgConnection, empresa: i64, conversacion: i64, mensaje: i64, nivel: i16, texto: &str, para_ti: bool) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO avisos (empresa_id, conversacion_id, mensaje_id, nivel, texto, para_ti) VALUES ($1, $2, $3, $4, left($5, 300), $6) ON CONFLICT (mensaje_id, texto) DO NOTHING")
        .bind(empresa)
        .bind(conversacion)
        .bind(mensaje)
        .bind(nivel)
        .bind(texto)
        .bind(para_ti)
        .execute(t)
        .await
        .map(|_| ())
}

/// Fuera de una decisión: algo que Órbita entendió sola.
pub async fn avisar(base: &PgPool, empresa: i64, conversacion: i64, mensaje: i64, nivel: i16, texto: &str) -> sqlx::Result<()> {
    let mut t = base.acquire().await?;
    anotar(&mut t, empresa, conversacion, mensaje, nivel, texto, false).await
}

/// El último que hay. Si el teléfono recuerda uno mayor, la PC volvió a una copia anterior y hay que empezar de nuevo.
pub async fn ultimo(base: &PgPool, empresa: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT coalesce(max(id), 0) FROM avisos WHERE empresa_id = $1").bind(empresa).fetch_one(base).await
}

/// Los que vinieron después de `desde`, del más viejo al más nuevo. Si una persona ya escribió en ese chat, queda visto.
pub async fn desde(base: &PgPool, empresa: i64, desde: i64, limite: i64) -> sqlx::Result<Vec<Aviso>> {
    sqlx::query_as(
        "SELECT * FROM (SELECT a.id, a.conversacion_id AS conversacion, coalesce(k.nombre, c.nombre) AS cliente,
                (SELECT i.valor FROM identidades i WHERE i.empresa_id = a.empresa_id AND i.contacto_id = c.contacto_id AND i.canal = 'whatsapp' AND i.tipo = 'telefono' LIMIT 1) AS telefono, a.nivel, a.texto, left(m.texto, 160) AS dijo,
                extract(epoch FROM a.creado_en)::bigint AS creado,
                a.visto_en IS NOT NULL OR EXISTS (SELECT 1 FROM mensajes h WHERE h.conversacion_id = a.conversacion_id AND h.propio AND NOT h.automatico AND h.tipo <> 'aviso' AND h.recibido_en > a.creado_en) AS visto
           FROM avisos a JOIN conversaciones c ON c.id = a.conversacion_id LEFT JOIN contactos k ON k.id = c.contacto_id JOIN mensajes m ON m.id = a.mensaje_id
          WHERE a.empresa_id = $1 AND a.id > $2 AND NOT c.de_prueba ORDER BY a.id DESC LIMIT $3) x ORDER BY id",
    )
    .bind(empresa)
    .bind(desde)
    .bind(limite)
    .fetch_all(base)
    .await
}

pub async fn vistos(base: &PgPool, empresa: i64, conversacion: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE avisos SET visto_en = now() WHERE empresa_id = $1 AND conversacion_id = $2 AND visto_en IS NULL").bind(empresa).bind(conversacion).execute(base).await.map(|_| ())
}

/// Lo que falta ver de ese chat, lo más urgente primero.
pub async fn de_la_conversacion(base: &PgPool, empresa: i64, conversacion: i64) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT texto FROM avisos a WHERE empresa_id = $1 AND conversacion_id = $2 AND visto_en IS NULL AND nivel > 1
           AND NOT EXISTS (SELECT 1 FROM mensajes h WHERE h.conversacion_id = a.conversacion_id AND h.propio AND NOT h.automatico AND h.tipo <> 'aviso' AND h.recibido_en > a.creado_en)
         ORDER BY nivel DESC, id DESC LIMIT 3",
    )
    .bind(empresa)
    .bind(conversacion)
    .fetch_all(base)
    .await
}

/// Un video, unas fotos o una llamada: se le dijo que sí al cliente y le toca al dueño.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Prometido {
    pub aviso: i64,
    pub cliente: Option<String>,
    pub texto: String,
    /// Segundos desde 1970.
    pub creado: i64,
}

/// Los del último día que nadie ha cumplido. Para un video o unas fotos no basta con escribirle: tiene que mandarlos, o decirle algo de eso.
pub async fn sin_cumplir(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Prometido>> {
    sqlx::query_as(
        "SELECT a.id AS aviso, coalesce(k.nombre, c.nombre) AS cliente, a.texto, extract(epoch FROM a.creado_en)::bigint AS creado
         FROM avisos a JOIN conversaciones c ON c.id = a.conversacion_id LEFT JOIN contactos k ON k.id = c.contacto_id
         WHERE a.empresa_id = $1 AND NOT c.de_prueba AND k.ignorado IS NULL AND a.creado_en > now() - interval '1 day' AND (a.texto LIKE 'Quiere un video de %' OR a.texto LIKE 'Pide que lo llames%' OR a.texto LIKE 'Quiere fotos de cómo%' OR a.texto LIKE 'Quiere más fotos de %' OR a.texto LIKE 'Te llamó y no%')
           AND NOT EXISTS (SELECT 1 FROM mensajes h WHERE h.conversacion_id = a.conversacion_id AND h.propio AND NOT h.automatico AND h.tipo <> 'aviso' AND h.recibido_en > a.creado_en
                 AND (a.texto LIKE 'Pide%' OR a.texto LIKE 'Te llamó%' AND NOT (h.tipo = 'texto' AND en_blanco(h.texto))
                      OR a.texto LIKE 'Quiere un video%' AND (h.tipo = 'video' OR h.texto ILIKE '%video%') OR a.texto LIKE '%fotos de%' AND (h.tipo IN ('imagen', 'video') OR h.texto ILIKE '%foto%')))
         ORDER BY a.id LIMIT 20",
    )
    .bind(empresa)
    .fetch_all(base)
    .await
}
