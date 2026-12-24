//! Lo que Órbita aprende sola de cada conversación, dónde falló y qué le falta saber. Aquí se lee y se guarda; quien decide es el
//! servidor (`cerebro.rs`). Nada de esto sale de la base.

use sqlx::{FromRow, PgConnection, PgPool};

use crate::envios;
use crate::voz::DICHO;

/// Lo que una persona ya contestó y el catálogo no trae.
#[derive(Debug, Clone, Default, PartialEq, Eq, FromRow)]
pub struct Saber {
    pub id: i64,
    /// Ninguno: vale para todos.
    pub vehiculo: Option<i64>,
    pub pregunta: String,
    pub respuesta: String,
    pub usos: i32,
}

pub async fn saberes(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Saber>> {
    sqlx::query_as("SELECT id, vehiculo_id AS vehiculo, pregunta, respuesta, usos FROM saberes WHERE empresa_id = $1 AND activo ORDER BY id DESC LIMIT 2000")
        .bind(empresa)
        .fetch_all(base)
        .await
}

/// Lo guarda. Lo que ya se sabía de esa misma pregunta y ese vehículo se reemplaza: manda lo último que dijo el dueño.
pub(crate) async fn aprender(t: &mut PgConnection, empresa: i64, vehiculo: Option<i64>, pregunta: &str, respuesta: &str, origen: &str) -> sqlx::Result<i64> {
    let (pregunta, respuesta): (String, String) = (pregunta.trim().chars().take(300).collect(), respuesta.trim().chars().take(500).collect());
    sqlx::query("UPDATE saberes SET activo = false WHERE empresa_id = $1 AND vehiculo_id IS NOT DISTINCT FROM $2 AND lower(pregunta) = lower($3) AND activo")
        .bind(empresa)
        .bind(vehiculo)
        .bind(&pregunta)
        .execute(&mut *t)
        .await?;
    sqlx::query_scalar("INSERT INTO saberes (empresa_id, vehiculo_id, pregunta, respuesta, origen) VALUES ($1, $2, $3, $4, $5) RETURNING id")
        .bind(empresa)
        .bind(vehiculo)
        .bind(pregunta)
        .bind(respuesta)
        .bind(origen)
        .fetch_one(&mut *t)
        .await
}

/// Lo guarda por su cuenta: lo dijo una persona del negocio en un chat, sin que nadie se lo preguntara antes.
pub async fn anotar_lo_dicho(base: &PgPool, empresa: i64, vehiculo: i64, pregunta: &str, respuesta: &str) -> sqlx::Result<i64> {
    let mut t = base.begin().await?;
    let id = aprender(&mut t, empresa, Some(vehiculo), pregunta, respuesta, "chat").await?;
    t.commit().await?;
    Ok(id)
}

/// Lo que una persona del negocio contestó a mano justo después de un mensaje del cliente.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct AMano {
    pub conversacion: i64,
    pub pregunta: String,
    pub respuesta: String,
    /// Cuándo preguntó, en segundos desde 1970.
    pub fecha: i64,
}

/// Lo contestado a mano en las últimas `horas`, de lo más viejo a lo más nuevo.
pub async fn contestado_a_mano(base: &PgPool, empresa: i64, horas: i32) -> sqlx::Result<Vec<AMano>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT m.conversacion_id AS conversacion, q.texto AS pregunta, {DICHO} AS respuesta, extract(epoch FROM q.enviado_en)::bigint AS fecha
         FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id AND c.tipo = 'individual' AND NOT c.de_prueba LEFT JOIN archivos a ON a.mensaje_id = m.id
         JOIN LATERAL (
           SELECT x.propio, x.enviado_en, coalesce(x.texto, CASE WHEN b.certeza >= 90 AND b.oido <> '' THEN b.oido END) AS texto
           FROM mensajes x LEFT JOIN archivos b ON b.mensaje_id = x.id
           WHERE x.conversacion_id = m.conversacion_id AND x.tipo <> 'aviso' AND (x.enviado_en, x.id) < (m.enviado_en, m.id)
           ORDER BY x.enviado_en DESC, x.id DESC LIMIT 1) q ON NOT q.propio AND q.texto IS NOT NULL AND q.enviado_en > m.enviado_en - interval '3 hours'
         WHERE m.empresa_id = $1 AND m.propio AND NOT m.automatico AND m.tipo IN ('texto', 'audio') AND m.enviado_en > now() - make_interval(hours => $2)
           AND {DICHO} IS NOT NULL AND length({DICHO}) BETWEEN 1 AND 120
         ORDER BY m.enviado_en, m.id LIMIT 1000"
    )))
    .bind(empresa)
    .bind(horas)
    .fetch_all(base)
    .await
}

pub async fn olvidar(base: &PgPool, empresa: i64, id: i64) -> sqlx::Result<bool> {
    let n = sqlx::query("UPDATE saberes SET activo = false WHERE empresa_id = $1 AND id = $2 AND activo").bind(empresa).bind(id).execute(base).await?;
    Ok(n.rows_affected() > 0)
}

pub async fn usado(base: &PgPool, id: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE saberes SET usos = usos + 1 WHERE id = $1").bind(id).execute(base).await.map(|_| ())
}

/// Lo que preguntó un cliente y no se sabe.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Pregunta {
    pub id: i64,
    pub conversacion: i64,
    pub mensaje: i64,
    pub cliente: Option<String>,
    pub vehiculo: Option<i64>,
    pub texto: String,
    /// Segundos desde 1970.
    pub creada: i64,
    pub avisada: bool,
}

pub(crate) async fn preguntar(t: &mut PgConnection, empresa: i64, conversacion: i64, mensaje: i64, vehiculo: Option<i64>, texto: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO preguntas (empresa_id, conversacion_id, mensaje_id, vehiculo_id, texto) VALUES ($1, $2, $3, $4, left($5, 300)) ON CONFLICT (mensaje_id) DO NOTHING",
    )
    .bind(empresa)
    .bind(conversacion)
    .bind(mensaje)
    .bind(vehiculo)
    .bind(texto)
    .execute(t)
    .await
    .map(|_| ())
}

pub async fn abiertas(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Pregunta>> {
    sqlx::query_as(
        "SELECT p.id, p.conversacion_id AS conversacion, p.mensaje_id AS mensaje, coalesce(k.nombre, c.nombre) AS cliente, p.vehiculo_id AS vehiculo, p.texto,
                extract(epoch FROM p.creada_en)::bigint AS creada, p.aviso IS NOT NULL AS avisada
         FROM preguntas p JOIN conversaciones c ON c.id = p.conversacion_id LEFT JOIN contactos k ON k.id = c.contacto_id
         WHERE p.empresa_id = $1 AND p.respondida_en IS NULL AND p.creada_en > now() - interval '15 days' ORDER BY p.id DESC LIMIT 100",
    )
    .bind(empresa)
    .fetch_all(base)
    .await
}

/// La cierra con lo que contestó una persona y, si `aprende`, lo recuerda. Devuelve la conversación, el mensaje y la pregunta.
pub async fn responder(base: &PgPool, empresa: i64, id: i64, respuesta: &str, aprende: bool, origen: &str) -> sqlx::Result<Option<(i64, i64, String)>> {
    let mut t = base.begin().await?;
    let fila: Option<(i64, i64, Option<i64>, String)> = sqlx::query_as(
        "UPDATE preguntas SET respondida_en = now(), respuesta = left($3, 500) WHERE empresa_id = $1 AND id = $2 AND respondida_en IS NULL
         RETURNING conversacion_id, mensaje_id, vehiculo_id, texto",
    )
    .bind(empresa)
    .bind(id)
    .bind(respuesta)
    .fetch_optional(&mut *t)
    .await?;
    let Some((conversacion, mensaje, vehiculo, texto)) = fila else { return Ok(None) };
    if aprende {
        aprender(&mut t, empresa, vehiculo, &texto, respuesta, origen).await?;
    }
    t.commit().await?;
    Ok(Some((conversacion, mensaje, texto)))
}

/// Ya no hace falta contestarla: ese carro no está.
pub async fn cerrar(base: &PgPool, empresa: i64, id: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE preguntas SET respondida_en = now() WHERE empresa_id = $1 AND id = $2 AND respondida_en IS NULL").bind(empresa).bind(id).execute(base).await.map(|_| ())
}

/// Lo que escribió o dijo en un audio una persona en ese chat después de la pregunta, hasta que el cliente volvió a hablar: su respuesta.
pub async fn contestada_en_el_chat(base: &PgPool, p: &Pregunta) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT string_agg({DICHO}, ' ' ORDER BY m.enviado_en, m.id) FROM mensajes m JOIN mensajes q ON q.id = $2 LEFT JOIN archivos a ON a.mensaje_id = m.id
         WHERE m.conversacion_id = $1 AND m.propio AND NOT m.automatico AND m.tipo IN ('texto', 'audio') AND m.enviado_en >= q.enviado_en AND m.enviado_en < q.enviado_en + interval '24 hours'
           AND NOT EXISTS (SELECT 1 FROM mensajes o WHERE o.conversacion_id = $1 AND NOT o.propio AND o.tipo <> 'aviso' AND o.enviado_en > q.enviado_en + interval '2 minutes' AND o.enviado_en < m.enviado_en)"
    )))
    .bind(p.conversacion)
    .bind(p.mensaje)
    .fetch_one(base)
    .await
}

/// La respuesta que el dueño dio en su chat citando el aviso de esa pregunta.
pub async fn contestada_por_el_dueno(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<(i64, String)>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT p.id, {DICHO} FROM preguntas p JOIN conversaciones c ON c.empresa_id = p.empresa_id AND c.de_prueba
         JOIN mensajes m ON m.conversacion_id = c.id AND NOT m.propio AND m.cita_a = p.aviso LEFT JOIN archivos a ON a.mensaje_id = m.id
         WHERE p.empresa_id = $1 AND p.respondida_en IS NULL AND p.aviso IS NOT NULL AND {DICHO} IS NOT NULL ORDER BY m.id"
    )))
    .bind(empresa)
    .fetch_all(base)
    .await
}

/// Le pregunta al dueño, en su propio chat, lo que nadie sabe contestar. Un mensaje por pregunta. `false`: no hay chat del dueño.
pub async fn avisar_al_dueno(base: &PgPool, empresa: i64, pregunta: i64, texto: &str, id_externo: &str) -> sqlx::Result<bool> {
    let mut t = base.begin().await?;
    let fila: Option<(i64, i64)> = sqlx::query_as(
        "SELECT c.id, c.conexion_id FROM conversaciones c JOIN conexiones x ON x.id = c.conexion_id
         WHERE c.empresa_id = $1 AND c.de_prueba AND x.envia AND x.estado = 'conectada' FOR UPDATE OF c",
    )
    .bind(empresa)
    .fetch_optional(&mut *t)
    .await?;
    let Some((conversacion, conexion)) = fila else { return Ok(false) };
    let n = sqlx::query("UPDATE preguntas SET aviso = $3 WHERE empresa_id = $1 AND id = $2 AND aviso IS NULL AND respondida_en IS NULL")
        .bind(empresa)
        .bind(pregunta)
        .bind(id_externo)
        .execute(&mut *t)
        .await?;
    if n.rows_affected() == 0 {
        return Ok(false);
    }
    envios::poner(&mut t, empresa, conversacion, conexion, id_externo, texto, None, None).await?;
    envios::avisar(&mut t, empresa, conversacion).await?;
    t.commit().await?;
    Ok(true)
}

/// Cómo escribe la gente: (lo que se lee, lo que quiere decir).
pub async fn palabras(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<(String, String)>> {
    sqlx::query_as("SELECT dicho, es FROM palabras WHERE empresa_id = $1 AND activa ORDER BY dicho LIMIT 2000").bind(empresa).fetch_all(base).await
}

/// `false`: ya se conocía, o el dueño la había quitado.
pub async fn aprender_palabra(base: &PgPool, empresa: i64, dicho: &str, es: &str, origen: &str) -> sqlx::Result<bool> {
    let n = sqlx::query("INSERT INTO palabras (empresa_id, dicho, es, origen) VALUES ($1, $2, $3, $4) ON CONFLICT (empresa_id, dicho) DO NOTHING")
        .bind(empresa)
        .bind(dicho)
        .bind(es)
        .bind(origen)
        .execute(base)
        .await?;
    Ok(n.rows_affected() > 0)
}

pub async fn olvidar_palabra(base: &PgPool, empresa: i64, dicho: &str) -> sqlx::Result<bool> {
    let n = sqlx::query("UPDATE palabras SET activa = false WHERE empresa_id = $1 AND dicho = $2 AND activa").bind(empresa).bind(dicho).execute(base).await?;
    Ok(n.rows_affected() > 0)
}

/// En cuántos mensajes, de cualquiera de los dos, sale esa palabra: una corriente no se toma por un vehículo mal escrito.
pub async fn que_tan_corriente(base: &PgPool, empresa: i64, palabra: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        r"SELECT count(*) FROM (SELECT 1 FROM mensajes WHERE empresa_id = $1 AND tipo = 'texto' AND texto ~* ('\m' || $2 || '\M') LIMIT 20) x",
    )
    .bind(empresa)
    .bind(palabra)
    .fetch_one(base)
    .await
}

/// Una tanda: lo que el cliente escribió seguido y lo que se le contestó.
#[derive(Debug, Clone, Default, PartialEq, Eq, FromRow)]
pub struct Tanda {
    pub conversacion: i64,
    /// El último mensaje del cliente en esa tanda.
    pub mensaje: i64,
    pub dijo: String,
    /// Lo que se contestó, un renglón por mensaje. Nada: sigue esperando.
    pub hizo: Option<String>,
    /// Contestó Órbita (y no una persona).
    pub solo: Option<bool>,
    /// Mensajes de texto seguidos que se le mandaron, y si iba con fotos o archivos.
    pub cuantos: i64,
    pub archivos: i64,
    /// Segundos que esperó.
    pub espero: Option<i64>,
    /// Una persona escribió después de Órbita, sin que el cliente hablara: completó o corrigió.
    pub completo: Option<String>,
    pub motivo: Option<String>,
    /// Segundos desde 1970.
    pub fecha: i64,
    /// Ya se le había contestado antes en esa conversación.
    pub seguia: bool,
}

/// Las tandas que terminaron después de `desde` y ya tuvieron un par de minutos para ser contestadas.
pub async fn tandas(base: &PgPool, empresa: i64, desde: i64, limite: i64) -> sqlx::Result<Vec<Tanda>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "WITH ultimos AS (
           SELECT m.id, m.conversacion_id, m.enviado_en, m.recibido_en FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id
             JOIN flujos f ON f.empresa_id = c.empresa_id LEFT JOIN contactos k ON k.id = c.contacto_id
           WHERE m.empresa_id = $1 AND m.id > $2 AND NOT m.propio AND m.tipo <> 'aviso' AND m.origen = 'en_vivo' AND m.eliminado_en IS NULL
             AND c.tipo = 'individual' AND NOT c.de_prueba AND k.ignorado IS NULL AND m.recibido_en < now() - interval '3 minutes'
             AND coalesce(modo_chat(c.automatico, c.lista_id, f.modo) = 'respondiendo', false)
             -- El último de su tanda: después habló el negocio, o nadie.
             AND NOT EXISTS (SELECT 1 FROM mensajes s WHERE s.conversacion_id = m.conversacion_id AND NOT s.propio AND s.tipo <> 'aviso' AND (s.enviado_en, s.id) > (m.enviado_en, m.id)
                 AND NOT EXISTS (SELECT 1 FROM mensajes n WHERE n.conversacion_id = m.conversacion_id AND n.propio AND n.tipo <> 'aviso' AND n.enviado_en > m.enviado_en AND n.enviado_en <= s.enviado_en))
           ORDER BY m.id LIMIT $3)
         SELECT u.conversacion_id AS conversacion, u.id AS mensaje, coalesce(d.dijo, '') AS dijo, r.hizo, r.solo, coalesce(r.cuantos, 0) AS cuantos, coalesce(r.archivos, 0) AS archivos,
                extract(epoch FROM r.primero - u.enviado_en)::bigint AS espero, p.completo, e.motivo, extract(epoch FROM u.enviado_en)::bigint AS fecha,
                EXISTS (SELECT 1 FROM mensajes q WHERE q.conversacion_id = u.conversacion_id AND q.propio AND q.tipo <> 'aviso' AND q.enviado_en < u.enviado_en) AS seguia
         FROM ultimos u
         -- Todo lo que escribió desde lo último que se le dijo.
         CROSS JOIN LATERAL (SELECT max(n.enviado_en) AS en FROM mensajes n WHERE n.conversacion_id = u.conversacion_id AND n.propio AND n.tipo <> 'aviso' AND n.enviado_en < u.enviado_en) antes
         CROSS JOIN LATERAL (SELECT string_agg({DICHO}, E'\\n' ORDER BY m.enviado_en, m.id) AS dijo FROM mensajes m LEFT JOIN archivos a ON a.mensaje_id = m.id
            WHERE m.conversacion_id = u.conversacion_id AND NOT m.propio AND m.tipo <> 'aviso' AND m.enviado_en > coalesce(antes.en, 'epoch') AND m.enviado_en > u.enviado_en - interval '30 minutes'
              AND (m.enviado_en, m.id) <= (u.enviado_en, u.id)) d
         CROSS JOIN LATERAL (SELECT min(m.enviado_en) AS en FROM mensajes m WHERE m.conversacion_id = u.conversacion_id AND NOT m.propio AND m.tipo <> 'aviso' AND (m.enviado_en, m.id) > (u.enviado_en, u.id)) sigue
         -- La primera respuesta y lo que salió con ella.
         LEFT JOIN LATERAL (SELECT string_agg(x.texto, E'\\n' ORDER BY x.enviado_en, x.id) FILTER (WHERE x.texto <> '') AS hizo, bool_and(x.automatico) AS solo,
                count(*) FILTER (WHERE x.tipo = 'texto') AS cuantos, count(*) FILTER (WHERE x.tipo <> 'texto') AS archivos, min(x.enviado_en) AS primero
            FROM (SELECT m.*, first_value(m.automatico) OVER (ORDER BY m.enviado_en, m.id) AS quien FROM mensajes m WHERE m.conversacion_id = u.conversacion_id AND m.propio AND m.tipo <> 'aviso'
                    AND m.enviado_en >= u.enviado_en AND m.enviado_en < coalesce(sigue.en, 'infinity')) x
            WHERE x.automatico = x.quien HAVING count(*) > 0) r ON true
         LEFT JOIN LATERAL (SELECT string_agg(m.texto, E'\\n' ORDER BY m.enviado_en, m.id) AS completo FROM mensajes m WHERE m.conversacion_id = u.conversacion_id AND m.propio AND NOT m.automatico
              AND m.tipo = 'texto' AND r.solo AND m.enviado_en > r.primero AND m.enviado_en < least(coalesce(sigue.en, 'infinity'), u.enviado_en + interval '30 minutes')) p ON true
         LEFT JOIN LATERAL (SELECT motivo FROM decisiones e WHERE e.mensaje_id = u.id AND e.resultado <> 'enviada' ORDER BY e.id DESC LIMIT 1) e ON true
         ORDER BY u.id"
    )))
    .bind(empresa)
    .bind(desde)
    .bind(limite)
    .fetch_all(base)
    .await
}

pub async fn repasado(base: &PgPool, empresa: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT repasado FROM flujos WHERE empresa_id = $1").bind(empresa).fetch_optional(base).await.map(Option::unwrap_or_default)
}

pub async fn hasta(base: &PgPool, empresa: i64, mensaje: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE flujos SET repasado = greatest(repasado, $2) WHERE empresa_id = $1").bind(empresa).bind(mensaje).execute(base).await.map(|_| ())
}

/// Desde dónde empezar la primera vez: lo de los últimos días, no el historial entero.
pub async fn primero_reciente(base: &PgPool, empresa: i64, dias: i32) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT coalesce(min(id), 0) - 1 FROM mensajes WHERE empresa_id = $1 AND origen = 'en_vivo' AND recibido_en > now() - make_interval(days => $2)")
        .bind(empresa)
        .bind(dias)
        .fetch_one(base)
        .await
}

/// El mensaje anterior al primero que llegó desde ese momento (segundos desde 1970).
pub async fn primero_desde(base: &PgPool, empresa: i64, desde: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT coalesce(min(id), 9223372036854775807) - 1 FROM mensajes WHERE empresa_id = $1 AND origen = 'en_vivo' AND recibido_en >= to_timestamp($2)")
        .bind(empresa)
        .bind(desde as f64)
        .fetch_one(base)
        .await
}

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Fallo {
    pub id: i64,
    pub conversacion: i64,
    pub mensaje: i64,
    pub cliente: Option<String>,
    pub clase: String,
    pub dijo: Option<String>,
    pub hizo: Option<String>,
    /// Segundos desde 1970.
    pub creado: i64,
    pub como: Option<String>,
}

const LEER_FALLO: &str = "SELECT x.id, x.conversacion_id AS conversacion, x.mensaje_id AS mensaje, coalesce(k.nombre, c.nombre) AS cliente, x.clase, x.dijo, x.hizo,
        extract(epoch FROM x.creado_en)::bigint AS creado, x.como
     FROM fallos x JOIN conversaciones c ON c.id = x.conversacion_id LEFT JOIN contactos k ON k.id = c.contacto_id";

/// `false`: ya estaba anotado.
pub async fn anotar(base: &PgPool, empresa: i64, t: &Tanda, clase: &str) -> sqlx::Result<bool> {
    let n = sqlx::query(
        "INSERT INTO fallos (empresa_id, conversacion_id, mensaje_id, clase, dijo, hizo) VALUES ($1, $2, $3, $4, left($5, 600), left($6, 600)) ON CONFLICT (mensaje_id, clase) DO NOTHING",
    )
    .bind(empresa)
    .bind(t.conversacion)
    .bind(t.mensaje)
    .bind(clase)
    .bind(&t.dijo)
    .bind(t.completo.as_ref().or(t.hizo.as_ref()).or(t.motivo.as_ref()))
    .execute(base)
    .await?;
    Ok(n.rows_affected() > 0)
}

pub async fn sin_arreglar(base: &PgPool, empresa: i64, dias: i32) -> sqlx::Result<Vec<Fallo>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{LEER_FALLO} WHERE x.empresa_id = $1 AND x.arreglado_en IS NULL AND x.creado_en > now() - make_interval(days => $2) ORDER BY x.id DESC LIMIT 200")))
        .bind(empresa)
        .bind(dias)
        .fetch_all(base)
        .await
}

pub async fn arreglados(base: &PgPool, empresa: i64, dias: i32) -> sqlx::Result<Vec<Fallo>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{LEER_FALLO} WHERE x.empresa_id = $1 AND x.arreglado_en > now() - make_interval(days => $2) ORDER BY x.arreglado_en DESC LIMIT 100")))
        .bind(empresa)
        .bind(dias)
        .fetch_all(base)
        .await
}

pub async fn arreglar(base: &PgPool, id: i64, como: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE fallos SET arreglado_en = now(), como = left($2, 300) WHERE id = $1 AND arreglado_en IS NULL").bind(id).bind(como).execute(base).await.map(|_| ())
}

/// Si el cliente sigue esperando desde ese mensaje, que Órbita lo vuelva a mirar con lo que ahora sabe. `false`: ya se le contestó, pasó
/// mucho rato o ese chat no lo lleva ella.
pub async fn reintentar(base: &PgPool, conversacion: i64, mensaje: i64, horas: i32) -> sqlx::Result<bool> {
    let mut t = base.begin().await?;
    let espera: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM conversaciones c JOIN flujos f ON f.empresa_id = c.empresa_id JOIN mensajes m ON m.id = $2 AND m.conversacion_id = c.id
           WHERE c.id = $1 AND coalesce(modo_chat(c.automatico, c.lista_id, f.modo) = 'respondiendo', false) AND m.enviado_en > now() - make_interval(hours => $3)
             AND NOT EXISTS (SELECT 1 FROM mensajes s WHERE s.conversacion_id = c.id AND s.tipo <> 'aviso' AND (s.enviado_en, s.id) > (m.enviado_en, m.id))
             AND NOT EXISTS (SELECT 1 FROM decisiones d WHERE d.mensaje_id = m.id AND d.resultado = 'enviada'))",
    )
    .bind(conversacion)
    .bind(mensaje)
    .bind(horas)
    .fetch_one(&mut *t)
    .await?;
    if !espera {
        return Ok(false);
    }
    sqlx::query("UPDATE conversaciones SET ayuda = NULL, entregada = false, retomada_en = now() WHERE id = $1").bind(conversacion).execute(&mut *t).await?;
    sqlx::query("DELETE FROM decisiones WHERE mensaje_id = $1 AND resultado <> 'enviada'").bind(mensaje).execute(&mut *t).await?;
    t.commit().await?;
    Ok(true)
}

/// El día en números: mensajes de clientes, tandas contestadas por Órbita, por una persona y sin contestar.
#[derive(Debug, Clone, Default, PartialEq, Eq, FromRow)]
pub struct Dia {
    pub escribieron: i64,
    pub contesto_orbita: i64,
    pub contesto_persona: i64,
    pub citas: i64,
    pub enviados: i64,
    pub fallidos: i64,
}

pub async fn dia(base: &PgPool, empresa: i64, horas: i32) -> sqlx::Result<Dia> {
    sqlx::query_as(
        "SELECT (SELECT count(DISTINCT m.conversacion_id) FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id WHERE m.empresa_id = $1 AND NOT m.propio AND m.tipo <> 'aviso' AND NOT c.de_prueba
                   AND c.tipo = 'individual' AND m.enviado_en > now() - make_interval(hours => $2)) AS escribieron,
                (SELECT count(*) FROM decisiones d WHERE d.empresa_id = $1 AND d.resultado = 'enviada' AND d.creada_en > now() - make_interval(hours => $2)) AS contesto_orbita,
                (SELECT count(DISTINCT m.conversacion_id) FROM mensajes m WHERE m.empresa_id = $1 AND m.propio AND NOT m.automatico AND m.tipo <> 'aviso' AND m.enviado_en > now() - make_interval(hours => $2)) AS contesto_persona,
                (SELECT count(*) FROM citas z WHERE z.empresa_id = $1 AND z.estado <> 'cancelada' AND z.creada_en > now() - make_interval(hours => $2)) AS citas,
                (SELECT count(*) FROM campana_destinos d WHERE d.empresa_id = $1 AND d.estado = 'enviado' AND d.hecho_en > now() - make_interval(hours => $2)) AS enviados,
                (SELECT count(*) FROM mensajes m WHERE m.empresa_id = $1 AND m.propio AND m.estado_entrega = 'fallido' AND m.recibido_en > now() - make_interval(hours => $2)) AS fallidos",
    )
    .bind(empresa)
    .bind(horas)
    .fetch_one(base)
    .await
}

/// Lo que una persona del negocio le escribió después de su pregunta. `None`: algo sin texto, como un audio que no se entendió.
pub async fn dicho_despues(base: &PgPool, conversacion: i64, pregunta: i64) -> sqlx::Result<Vec<Option<String>>> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT {DICHO} FROM mensajes m LEFT JOIN archivos a ON a.mensaje_id = m.id
         WHERE m.conversacion_id = $1 AND m.propio AND NOT m.automatico AND m.tipo <> 'aviso' AND m.enviado_en > (SELECT enviado_en FROM mensajes WHERE id = $2) ORDER BY m.id"
    )))
    .bind(conversacion)
    .bind(pregunta)
    .fetch_all(base)
    .await
}

/// Le contesta al cliente lo que el dueño acaba de responder, citando su pregunta. `false`: ese chat ya no lo lleva Órbita.
pub async fn mandar_dato(base: &PgPool, empresa: i64, conversacion: i64, pregunta: i64, texto: &str, id_externo: &str) -> sqlx::Result<bool> {
    let mut t = base.begin().await?;
    let fila: Option<(i64, String)> = sqlx::query_as(
        "SELECT c.conexion_id, m.id_externo FROM conversaciones c JOIN flujos f ON f.empresa_id = c.empresa_id JOIN conexiones x ON x.id = c.conexion_id JOIN mensajes m ON m.id = $3
         WHERE c.empresa_id = $1 AND c.id = $2 AND x.envia AND coalesce(modo_chat(c.automatico, c.lista_id, f.modo) = 'respondiendo', false) FOR UPDATE OF c",
    )
    .bind(empresa)
    .bind(conversacion)
    .bind(pregunta)
    .fetch_optional(&mut *t)
    .await?;
    let Some((conexion, citado)) = fila else { return Ok(false) };
    let id = envios::poner(&mut t, empresa, conversacion, conexion, id_externo, texto, None, None).await?;
    sqlx::query("UPDATE mensajes SET cita_a = $2 WHERE id = $1").bind(id).bind(citado).execute(&mut *t).await?;
    envios::avisar(&mut t, empresa, conversacion).await?;
    t.commit().await?;
    Ok(true)
}

/// Le escribe algo una sola vez, reconocible por `id_externo`. `false`: ya se le dijo, o ese chat no lo lleva Órbita.
pub async fn mandar_una_vez(base: &PgPool, empresa: i64, conversacion: i64, texto: &str, id_externo: &str) -> sqlx::Result<bool> {
    let mut t = base.begin().await?;
    let conexion: Option<i64> = sqlx::query_scalar(
        "SELECT c.conexion_id FROM conversaciones c JOIN flujos f ON f.empresa_id = c.empresa_id JOIN conexiones x ON x.id = c.conexion_id
         WHERE c.empresa_id = $1 AND c.id = $2 AND c.tipo = 'individual' AND x.envia AND coalesce(modo_chat(c.automatico, c.lista_id, f.modo) = 'respondiendo', false)
           AND NOT EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = c.id AND m.id_externo = $3) FOR UPDATE OF c",
    )
    .bind(empresa)
    .bind(conversacion)
    .bind(id_externo)
    .fetch_optional(&mut *t)
    .await?;
    let Some(conexion) = conexion else { return Ok(false) };
    envios::poner(&mut t, empresa, conversacion, conexion, id_externo, texto, None, None).await?;
    envios::avisar(&mut t, empresa, conversacion).await?;
    t.commit().await?;
    Ok(true)
}

/// En qué va su ficha y hace cuántos días escribió por última vez.
pub async fn etapa(base: &PgPool, empresa: i64, conversacion: i64) -> sqlx::Result<Option<(Option<String>, Option<i64>)>> {
    sqlx::query_as(
        "SELECT k.etapa, (SELECT extract(epoch FROM now() - max(m.enviado_en))::bigint / 86400 FROM mensajes m WHERE m.conversacion_id = c.id AND NOT m.propio AND m.tipo <> 'aviso')
         FROM conversaciones c LEFT JOIN contactos k ON k.id = c.contacto_id WHERE c.empresa_id = $1 AND c.id = $2",
    )
    .bind(empresa)
    .bind(conversacion)
    .fetch_optional(base)
    .await
}

/// Clientes que escribieron y no recibieron nada porque Órbita no supo: (conversación, mensaje, segundos que espera). Solo los que no se
/// han vuelto a mirar después de `desde` (segundos desde 1970).
pub async fn sin_contestar(base: &PgPool, empresa: i64, desde: i64, horas: i32) -> sqlx::Result<Vec<(i64, i64, i64)>> {
    sqlx::query_as(
        "SELECT c.id, u.id, extract(epoch FROM now() - u.enviado_en)::bigint FROM conversaciones c JOIN flujos f ON f.empresa_id = c.empresa_id JOIN conexiones x ON x.id = c.conexion_id LEFT JOIN contactos k ON k.id = c.contacto_id
         CROSS JOIN LATERAL (SELECT id, propio, enviado_en, reaccion FROM mensajes m WHERE m.conversacion_id = c.id AND m.tipo <> 'aviso' ORDER BY enviado_en DESC NULLS LAST, id DESC LIMIT 1) u
         JOIN decisiones d ON d.mensaje_id = u.id AND d.resultado = 'omitida'
         WHERE c.empresa_id = $1 AND c.tipo = 'individual' AND NOT c.de_prueba AND x.canal = 'whatsapp' AND k.ignorado IS NULL AND NOT u.propio AND u.reaccion IS NULL
           AND coalesce(modo_chat(c.automatico, c.lista_id, f.modo) = 'respondiendo', false)
           AND u.enviado_en BETWEEN now() - make_interval(hours => $3) AND now() - interval '5 minutes'
           AND coalesce(extract(epoch FROM c.retomada_en), 0) < $2
           AND d.motivo ~ '^(No queda claro|No sonaba natural|Pregunta algo sin regla|No hay una respuesta|Lo está atendiendo|El catálogo|Preguntó|Mandó un)'
         ORDER BY u.id LIMIT 20",
    )
    .bind(empresa)
    .bind(desde as f64)
    .bind(horas)
    .fetch_all(base)
    .await
}

/// A quien solo buscaba crédito se le vuelve a escribir a las semanas: puede que ya tenga el dinero (dueño, 22-dic). De a uno.
pub async fn regresa_de_credito(base: &PgPool, empresa: i64, dias: i32) -> sqlx::Result<Option<i64>> {
    let mut t = base.begin().await?;
    let id: Option<i64> = sqlx::query_scalar(
        "UPDATE contactos SET ignorado = NULL, etapa = 'interesado', ficha_version = ficha_version + 1 WHERE id = (SELECT id FROM contactos WHERE empresa_id = $1 AND ignorado = 'solo_credito'
           AND ignorado_en < now() - make_interval(days => $2) ORDER BY ignorado_en LIMIT 1) RETURNING id",
    )
    .bind(empresa)
    .bind(dias)
    .fetch_optional(&mut *t)
    .await?;
    if let Some(id) = id {
        sqlx::query("UPDATE conversaciones SET seguir_desde = now(), ayuda = NULL, entregada = false WHERE empresa_id = $1 AND contacto_id = $2").bind(empresa).bind(id).execute(&mut *t).await?;
    }
    t.commit().await?;
    Ok(id)
}

/// Le escribe al dueño en su propio chat, una sola vez por cada `id_externo`. `false`: ya se le dijo, o no hay chat suyo.
pub async fn decir_al_dueno(base: &PgPool, empresa: i64, texto: &str, id_externo: &str) -> sqlx::Result<bool> {
    let mut t = base.begin().await?;
    let fila: Option<(i64, i64)> = sqlx::query_as(
        "SELECT c.id, c.conexion_id FROM conversaciones c JOIN conexiones x ON x.id = c.conexion_id
         WHERE c.empresa_id = $1 AND c.de_prueba AND x.envia AND x.estado = 'conectada' AND NOT EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = c.id AND m.id_externo = $2) FOR UPDATE OF c",
    )
    .bind(empresa)
    .bind(id_externo)
    .fetch_optional(&mut *t)
    .await?;
    let Some((conversacion, conexion)) = fila else { return Ok(false) };
    envios::poner(&mut t, empresa, conversacion, conexion, id_externo, texto, None, None).await?;
    envios::avisar(&mut t, empresa, conversacion).await?;
    t.commit().await?;
    Ok(true)
}

/// Visitas de ese día, que empieza en `desde`: las que se acordaron, y de las que eran para ese día, cuántas se cumplieron y cuántas no.
pub async fn citas_del_dia(base: &PgPool, empresa: i64, desde: i64) -> sqlx::Result<(i64, i64, i64)> {
    sqlx::query_as(
        "SELECT count(*) FILTER (WHERE creada_en >= to_timestamp($2) AND creada_en < to_timestamp($2) + interval '1 day' AND estado <> 'cancelada'),
                count(*) FILTER (WHERE para >= to_timestamp($2) AND para < to_timestamp($2) + interval '1 day' AND estado = 'cumplida'),
                count(*) FILTER (WHERE para >= to_timestamp($2) AND para < to_timestamp($2) + interval '1 day' AND estado = 'no_vino') FROM citas WHERE empresa_id = $1",
    )
    .bind(empresa)
    .bind(desde as f64)
    .fetch_one(base)
    .await
}

/// Lo que han escrito los clientes, para que la red aprenda. Todo se queda en esta PC.
pub async fn escritos(base: &PgPool, empresa: i64, limite: i64) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT DISTINCT ON (lower(t)) t FROM (SELECT left({DICHO}, 300) AS t FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id LEFT JOIN archivos a ON a.mensaje_id = m.id
           WHERE m.empresa_id = $1 AND NOT m.propio AND c.tipo = 'individual' AND NOT c.de_prueba AND m.tipo IN ('texto', 'audio') ORDER BY m.id DESC LIMIT $2) x WHERE length(t) BETWEEN 2 AND 300"
    )))
    .bind(empresa)
    .bind(limite)
    .fetch_all(base)
    .await
}
