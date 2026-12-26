//! De qué se aprende: las conversaciones y cómo terminaron, qué frases consiguen respuesta y qué contestó una persona
//! donde Órbita no supo. Aquí solo se lee y se guarda; quien decide es el servidor. Nada de esto sale de la base.

use sqlx::{FromRow, PgPool};

use crate::sesiones::{Persona, Rol};
use crate::voz::DICHO;

/// Solo conversaciones con clientes: ni grupos, ni a quien se ignora, ni un chat donde nadie más escribe.
const DE_CLIENTE: &str = "c.tipo = 'individual' AND NOT EXISTS (SELECT 1 FROM contactos g WHERE g.id = c.contacto_id AND g.ignorado IS NOT NULL)
     AND EXISTS (SELECT 1 FROM mensajes q WHERE q.conversacion_id = c.id AND NOT q.propio AND q.tipo <> 'aviso')";

/// Un mensaje de una conversación, para repasarla entera.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Dicho {
    pub conversacion: i64,
    pub propio: bool,
    pub tipo: String,
    pub texto: Option<String>,
    /// Segundos desde 1970.
    pub fecha: i64,
}

/// Todo lo hablado en los últimos `dias`, conversación por conversación y en orden.
pub async fn charlas(base: &PgPool, empresa: i64, dias: i32) -> sqlx::Result<Vec<Dicho>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT c.id AS conversacion, m.propio, m.tipo, left({DICHO}, 1000) AS texto, extract(epoch FROM m.enviado_en)::bigint AS fecha
         FROM conversaciones c JOIN mensajes m ON m.conversacion_id = c.id LEFT JOIN archivos a ON a.mensaje_id = m.id
         WHERE c.empresa_id = $1 AND {DE_CLIENTE} AND m.tipo <> 'aviso' AND m.eliminado_en IS NULL
           AND m.enviado_en > now() - make_interval(days => $2)
         ORDER BY c.id, m.enviado_en, m.id"
    )))
    .bind(empresa)
    .bind(dias)
    .fetch_all(base)
    .await
}

/// Cada forma de decir algo: la frase, cuántas veces salió y cuántas contestaron dentro de un día. Solo las que ya
/// tuvieron su día: contar las de hace un rato castigaría a las nuevas.
pub async fn ganchos(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<(String, i64, i64)>> {
    sqlx::query_as(
        "SELECT x.gancho, count(*), count(*) FILTER (WHERE EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = x.conversacion_id
                AND NOT m.propio AND m.tipo <> 'aviso' AND m.recibido_en > x.en AND m.recibido_en < x.en + interval '1 day'))
         FROM (SELECT gancho, conversacion_id, creada_en AS en FROM decisiones WHERE empresa_id = $1 AND gancho IS NOT NULL AND resultado = 'enviada'
               UNION ALL
               SELECT gancho, conversacion_id, hecho_en FROM campana_destinos WHERE empresa_id = $1 AND gancho IS NOT NULL AND estado = 'enviado'
               UNION ALL
               SELECT gancho, conversacion_id, creado_en FROM toques WHERE empresa_id = $1 AND gancho IS NOT NULL AND enviado) x
         WHERE x.en BETWEEN now() - interval '180 days' AND now() - interval '1 day' GROUP BY 1",
    )
    .bind(empresa)
    .fetch_all(base)
    .await
}

/// Una línea de una charla: de cuál es, si es nuestra, qué tipo de mensaje, lo que dice (o lo que se oyó en el audio) y cuándo, en segundos desde 1970.
pub type DeUnaCharla = (i64, bool, String, Option<String>, i64);

/// Las charlas de estos días, una detrás de otra y cada una en orden. Para contar qué los mantiene conversando.
pub async fn charlas_enteras(base: &PgPool, empresa: i64, dias: i32) -> sqlx::Result<Vec<DeUnaCharla>> {
    sqlx::query_as(
        "SELECT c.id, m.propio, m.tipo, coalesce(m.texto, a.oido), floor(extract(epoch FROM coalesce(m.enviado_en, m.recibido_en)))::bigint
         FROM conversaciones c JOIN mensajes m ON m.conversacion_id = c.id LEFT JOIN archivos a ON a.mensaje_id = m.id
         -- Los que se fueron también cuentan: son los que más enseñan. Solo quedan fuera los que nunca fueron clientes.
         WHERE c.tipo = 'individual' AND NOT c.de_prueba AND c.empresa_id = $1 AND m.tipo NOT IN ('aviso', 'eliminado') AND m.reaccion IS NULL
           AND NOT EXISTS (SELECT 1 FROM contactos g WHERE g.id = c.contacto_id AND g.ignorado IN ('no_es_cliente', 'otro', 'problema', 'comision')) AND coalesce(m.enviado_en, m.recibido_en) > now() - make_interval(days => $2)
         ORDER BY c.id, coalesce(m.enviado_en, m.recibido_en), m.id",
    )
    .bind(empresa)
    .bind(dias)
    .fetch_all(base)
    .await
}

#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct Modelo {
    pub pesos: String,
    pub acierto: f64,
    pub casos: i32,
    pub vigente: bool,
    /// Milisegundos desde 1970.
    pub fecha: i64,
}

/// Los últimos, del más nuevo al más viejo: así se ve si mejora.
pub async fn modelos(base: &PgPool, empresa: i64, clase: &str) -> sqlx::Result<Vec<Modelo>> {
    sqlx::query_as(
        "SELECT pesos, acierto, casos, vigente, (extract(epoch FROM creado_en) * 1000)::bigint AS fecha FROM modelos
         WHERE empresa_id = $1 AND clase = $2 ORDER BY id DESC LIMIT 60",
    )
    .bind(empresa)
    .bind(clase)
    .fetch_all(base)
    .await
}

pub async fn vigente(base: &PgPool, empresa: i64, clase: &str) -> sqlx::Result<Option<Modelo>> {
    sqlx::query_as(
        "SELECT pesos, acierto, casos, vigente, (extract(epoch FROM creado_en) * 1000)::bigint AS fecha FROM modelos
         WHERE empresa_id = $1 AND clase = $2 AND vigente",
    )
    .bind(empresa)
    .bind(clase)
    .fetch_optional(base)
    .await
}

/// Lo guarda siempre; pasa a mandar solo si `vigente`.
pub async fn guardar_modelo(base: &PgPool, empresa: i64, clase: &str, pesos: &str, acierto: f64, casos: i32, vigente: bool) -> sqlx::Result<()> {
    let mut t = base.begin().await?;
    if vigente {
        sqlx::query("UPDATE modelos SET vigente = false WHERE empresa_id = $1 AND clase = $2 AND vigente").bind(empresa).bind(clase).execute(&mut *t).await?;
    }
    sqlx::query("INSERT INTO modelos (empresa_id, clase, pesos, acierto, casos, vigente) VALUES ($1, $2, $3, $4, $5, $6)")
        .bind(empresa)
        .bind(clase)
        .bind(pesos)
        .bind(acierto)
        .bind(casos)
        .bind(vigente)
        .execute(&mut *t)
        .await?;
    t.commit().await
}

/// Conversaciones que cambiaron desde la última vez que se midieron, o que llevan un día sin repasarse, y hasta qué mensaje se van a leer.
pub async fn por_medir(base: &PgPool) -> sqlx::Result<Vec<(i64, i64, i64)>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT c.empresa_id, c.id, coalesce((SELECT max(m.id) FROM mensajes m WHERE m.conversacion_id = c.id), 0) FROM conversaciones c
         WHERE {DE_CLIENTE} AND c.ultimo_mensaje_en IS NOT NULL
           AND (c.interes_en IS NULL OR c.interes_en < c.ultimo_mensaje_en
                OR (c.interes_en < now() - interval '1 day' AND c.ultimo_mensaje_en > now() - interval '45 days'))
         ORDER BY c.interes_en NULLS FIRST, c.id LIMIT 25"
    )))
    .fetch_all(base)
    .await
}

/// `propuso`: segundos desde 1970 de cuando dijo que venía, si lo dijo. Avisa a las pantallas solo si cambió lo que se ve: entró o
/// salió de «Con ganas», se movió bastante o quiere otro vehículo. Si escribió algo después de `leido`, se vuelve a medir.
pub async fn medida(base: &PgPool, conversacion: i64, leido: i64, puntos: i32, por: &[String], propuso: Option<i64>, quiere: Option<&str>) -> sqlx::Result<()> {
    let mut t = base.begin().await?;
    let (empresa, antes, queria): (i64, Option<i32>, Option<String>) =
        sqlx::query_as("SELECT empresa_id, interes, quiere FROM conversaciones WHERE id = $1 FOR UPDATE").bind(conversacion).fetch_one(&mut *t).await?;
    sqlx::query(
        "UPDATE conversaciones SET interes = $2, interes_por = $3, 
                interes_en = CASE WHEN EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = $1 AND m.id > $6) THEN NULL ELSE greatest(now(), ultimo_mensaje_en) END,
                propuso_en = least(propuso_en, to_timestamp($4)), quiere = $5 WHERE id = $1",
    )
    .bind(conversacion)
    .bind(puntos)
    .bind(por)
    .bind(propuso.map(|p| p as f64))
    .bind(quiere)
    .bind(leido)
    .execute(&mut *t)
    .await?;
    if (antes.unwrap_or(0) >= 65) != (puntos >= 65) || antes.is_some_and(|a| (a - puntos).abs() >= 10) || queria.as_deref() != quiere {
        crate::envios::avisar(&mut t, empresa, conversacion).await?;
    }
    t.commit().await
}

/// Conversaciones que ya llegaron a una cita, por la pantalla o por lo que dijo el cliente, y desde cuándo.
pub async fn con_cita(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<(i64, i64)>> {
    sqlx::query_as(
        "SELECT c.id, extract(epoch FROM least(c.propuso_en, (SELECT min(z.creada_en) FROM citas z WHERE z.conversacion_id = c.id AND z.estado <> 'cancelada')))::bigint
         FROM conversaciones c WHERE c.empresa_id = $1
           AND (c.propuso_en IS NOT NULL OR EXISTS (SELECT 1 FROM citas z WHERE z.conversacion_id = c.id AND z.estado <> 'cancelada'))",
    )
    .bind(empresa)
    .fetch_all(base)
    .await
}

/// Lo que Órbita no supo contestar y lo que hizo una persona dentro de las 12 horas siguientes.
#[derive(Debug, Clone, FromRow)]
pub struct Contestada {
    pub mensaje: i64,
    pub conversacion: i64,
    pub frase: String,
    /// Los textos de esa respuesta, uno por renglón.
    pub respuesta: Option<String>,
    pub tipos: Vec<String>,
}

pub async fn contestadas(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Contestada>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT d.mensaje_id AS mensaje, d.conversacion_id AS conversacion, {DICHO} AS frase, r.respuesta, r.tipos
         FROM decisiones d JOIN mensajes m ON m.id = d.mensaje_id LEFT JOIN archivos a ON a.mensaje_id = m.id
         CROSS JOIN LATERAL (
           SELECT string_agg(h.texto, E'\\n' ORDER BY h.enviado_en, h.id) AS respuesta, array_agg(DISTINCT h.tipo) AS tipos
           FROM mensajes h WHERE h.conversacion_id = d.conversacion_id AND h.propio AND NOT h.automatico AND h.tipo <> 'aviso'
             AND h.enviado_en BETWEEN m.enviado_en AND m.enviado_en + interval '12 hours'
             -- Hasta que el cliente vuelva a hablar: lo de después contesta otra cosa.
             AND NOT EXISTS (SELECT 1 FROM mensajes o WHERE o.conversacion_id = d.conversacion_id AND NOT o.propio AND o.tipo <> 'aviso'
                             AND o.enviado_en > m.enviado_en AND o.enviado_en < h.enviado_en)) r
         WHERE d.empresa_id = $1 AND (d.resultado = 'omitida' AND d.motivo = 'No queda claro qué pide' OR d.resultado = 'enviada' AND d.texto ~ 'entendí bien') AND NOT m.propio
           AND {DICHO} IS NOT NULL AND length({DICHO}) BETWEEN 4 AND 200 AND r.tipos IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM sugerencias s WHERE s.mensaje_id = d.mensaje_id)
         ORDER BY d.id DESC LIMIT 50"
    )))
    .bind(empresa)
    .fetch_all(base)
    .await
}

pub async fn sugerir(base: &PgPool, empresa: i64, c: &Contestada, tema: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO sugerencias (empresa_id, conversacion_id, mensaje_id, frase, tema, respuesta) VALUES ($1, $2, $3, $4, $5, left($6, 300))
         ON CONFLICT (mensaje_id) DO NOTHING",
    )
    .bind(empresa)
    .bind(c.conversacion)
    .bind(c.mensaje)
    .bind(&c.frase)
    .bind(tema)
    .bind(&c.respuesta)
    .execute(base)
    .await
    .map(|_| ())
}

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Sugerencia {
    pub id: i64,
    pub conversacion: i64,
    pub frase: String,
    pub tema: String,
    pub respuesta: Option<String>,
}

pub async fn sugerencias(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Sugerencia>> {
    sqlx::query_as(
        "SELECT id, conversacion_id AS conversacion, frase, tema, respuesta FROM sugerencias
         WHERE empresa_id = $1 AND estado = 'nueva' ORDER BY id DESC LIMIT 50",
    )
    .bind(empresa)
    .fetch_all(base)
    .await
}

/// Devuelve la frase y el tema si estaba por revisar. Quien llama la agrega a la base de casos.
pub async fn resolver(base: &PgPool, p: &Persona, id: i64, aceptar: bool) -> sqlx::Result<Option<(String, String)>> {
    if p.rol != Rol::Dueno {
        return Ok(None);
    }
    sqlx::query_as("UPDATE sugerencias SET estado = $3 WHERE empresa_id = $1 AND id = $2 AND estado = 'nueva' RETURNING frase, tema")
        .bind(p.empresa)
        .bind(id)
        .bind(if aceptar { "aceptada" } else { "descartada" })
        .fetch_optional(base)
        .await
}

/// Cómo va el negocio hacia la cita. La medida es sobre los clientes que siguieron escribiendo después de que se les
/// contestó, no sobre todos a los que se les habló.
#[derive(Debug, Clone, Default, PartialEq, FromRow)]
pub struct Embudo {
    pub hablados: i64,
    pub siguieron: i64,
    pub con_cita: i64,
    /// Con interés y movimiento reciente: solo falta el día.
    pub falta_fecha: i64,
    pub curiosos: i64,
    pub vinieron: i64,
    pub no_vinieron: i64,
}

pub async fn embudo(base: &PgPool, empresa: i64, dias: i32) -> sqlx::Result<Embudo> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "WITH v AS (
           SELECT c.id, c.interes, (SELECT max(m.enviado_en) FROM mensajes m WHERE m.conversacion_id = c.id AND NOT m.propio AND m.tipo <> 'aviso') AS ultima,
                  EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = c.id AND NOT m.propio AND m.tipo <> 'aviso'
                          AND EXISTS (SELECT 1 FROM mensajes p WHERE p.conversacion_id = c.id AND p.propio AND p.tipo <> 'aviso'
                                      AND (p.enviado_en, p.id) < (m.enviado_en, m.id))) AS siguio,
                  c.propuso_en IS NOT NULL OR EXISTS (SELECT 1 FROM citas z WHERE z.conversacion_id = c.id AND z.estado <> 'cancelada') AS cita,
                  EXISTS (SELECT 1 FROM citas z WHERE z.conversacion_id = c.id AND z.estado = 'cumplida') AS vino,
                  EXISTS (SELECT 1 FROM citas z WHERE z.conversacion_id = c.id AND z.estado = 'no_vino') AS falto
           FROM conversaciones c WHERE c.empresa_id = $1 AND {DE_CLIENTE} AND c.ultimo_mensaje_en > now() - make_interval(days => $2)
             AND EXISTS (SELECT 1 FROM mensajes p WHERE p.conversacion_id = c.id AND p.propio AND p.tipo <> 'aviso'))
         SELECT count(*) AS hablados, count(*) FILTER (WHERE siguio) AS siguieron, count(*) FILTER (WHERE siguio AND cita) AS con_cita,
                count(*) FILTER (WHERE siguio AND NOT cita AND ultima > now() - interval '7 days' AND coalesce(interes, 0) >= 35) AS falta_fecha,
                count(*) FILTER (WHERE siguio AND NOT cita AND NOT (ultima > now() - interval '7 days' AND coalesce(interes, 0) >= 35)) AS curiosos,
                count(*) FILTER (WHERE vino) AS vinieron, count(*) FILTER (WHERE falto) AS no_vinieron
         FROM v"
    )))
    .bind(empresa)
    .bind(dias)
    .fetch_one(base)
    .await
}

/// Cuánto se tarda en contestar, en segundos: `solo` es Órbita; si no, una persona.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct Tiempos {
    pub solo: bool,
    pub veces: i64,
    pub mitad: f64,
    pub casi_todos: f64,
}

pub async fn tiempos(base: &PgPool, empresa: i64, dias: i32) -> sqlx::Result<Vec<Tiempos>> {
    sqlx::query_as(
        "WITH m AS (SELECT m.propio, m.enviado_en AS en, lead(m.propio) OVER w AS sigue, lead(m.automatico) OVER w AS solo, lead(m.enviado_en) OVER w AS cuando
           FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id
           WHERE m.empresa_id = $1 AND c.tipo = 'individual' AND m.tipo <> 'aviso' AND m.enviado_en > now() - make_interval(days => $2)
           WINDOW w AS (PARTITION BY m.conversacion_id ORDER BY m.enviado_en, m.id))
         SELECT solo, count(*) AS veces, percentile_cont(0.5) WITHIN GROUP (ORDER BY extract(epoch FROM cuando - en)::float8) AS mitad,
                percentile_cont(0.9) WITHIN GROUP (ORDER BY extract(epoch FROM cuando - en)::float8) AS casi_todos
         FROM m WHERE NOT propio AND sigue GROUP BY solo ORDER BY solo",
    )
    .bind(empresa)
    .bind(dias)
    .fetch_all(base)
    .await
}

#[derive(Debug, Clone, Default, PartialEq, FromRow)]
pub struct Trabajo {
    pub contestadas: i64,
    pub calladas: i64,
    /// Lo que no salió por no sonar natural.
    pub frenadas: i64,
    pub retomadas: i64,
    pub naturalidad: Option<f64>,
    /// Mensajes de los últimos 30 días a los que nadie respondió: WhatsApp los cuenta.
    pub sin_respuesta: i64,
    pub enviados: i64,
}

pub async fn trabajo(base: &PgPool, empresa: i64, dias: i32) -> sqlx::Result<Trabajo> {
    sqlx::query_as(
        "SELECT count(*) FILTER (WHERE resultado = 'enviada') AS contestadas, count(*) FILTER (WHERE resultado = 'omitida') AS calladas,
                count(*) FILTER (WHERE motivo LIKE 'No sonaba natural%') AS frenadas, count(*) FILTER (WHERE rescate AND resultado = 'enviada') AS retomadas,
                avg(puntos) FILTER (WHERE resultado = 'enviada')::float8 AS naturalidad,
                (SELECT count(*) FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id WHERE m.empresa_id = $1 AND c.tipo = 'individual' AND m.propio
                   AND m.tipo <> 'aviso' AND m.enviado_en > now() - interval '30 days' AND NOT EXISTS (SELECT 1 FROM mensajes r
                     WHERE r.conversacion_id = m.conversacion_id AND NOT r.propio AND r.tipo <> 'aviso' AND r.enviado_en > m.enviado_en)) AS sin_respuesta,
                (SELECT count(*) FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id WHERE m.empresa_id = $1 AND c.tipo = 'individual' AND m.propio
                   AND m.tipo <> 'aviso' AND m.enviado_en > now() - interval '30 days') AS enviados
         FROM decisiones WHERE empresa_id = $1 AND creada_en > now() - make_interval(days => $2)",
    )
    .bind(empresa)
    .bind(dias)
    .fetch_one(base)
    .await
}

/// Una línea para estudiar: charla, si es nuestra, si la escribió Órbita sola, si salió de su pantalla, lo que dice y cuándo, en segundos desde 1970.
pub type ParaEstudiar = (i64, bool, bool, bool, String, i64);

/// Lo dicho en las charlas con clientes. De los audios, solo los que se oyeron bien; de lo nuestro, solo lo que llegó a salir.
pub async fn para_estudiar(base: &PgPool) -> sqlx::Result<Vec<ParaEstudiar>> {
    sqlx::query_as(
        "SELECT c.id, m.propio, m.automatico, m.enviado_por IS NOT NULL, coalesce(nullif(m.texto, ''), a.oido), floor(extract(epoch FROM coalesce(m.enviado_en, m.recibido_en)))::bigint
         FROM conversaciones c JOIN mensajes m ON m.conversacion_id = c.id LEFT JOIN archivos a ON a.mensaje_id = m.id
         WHERE c.tipo = 'individual' AND NOT c.de_prueba AND m.tipo IN ('texto', 'audio') AND m.reaccion IS NULL AND m.eliminado_en IS NULL AND m.motivo_fallo IS NULL
           AND (m.tipo = 'texto' OR a.certeza >= 80) AND coalesce(nullif(m.texto, ''), a.oido) IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM contactos g WHERE g.id = c.contacto_id AND g.ignorado IN ('no_es_cliente', 'otro', 'problema', 'comision'))
         ORDER BY c.id, coalesce(m.enviado_en, m.recibido_en), m.id",
    )
    .fetch_all(base)
    .await
}
