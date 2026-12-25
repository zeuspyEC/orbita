//! Las visitas: el día y la hora que propone el cliente, y qué pasó con ellas.

use sqlx::{FromRow, PgConnection, PgPool};

use crate::envios;
use crate::sesiones::{Persona, Rol};

pub const ESTADOS: [&str; 5] = ["por_confirmar", "confirmada", "cumplida", "no_vino", "cancelada"];

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Cita {
    pub id: i64,
    pub empresa: i64,
    pub conversacion: i64,
    pub cliente: Option<String>,
    pub vehiculo: Option<i64>,
    /// Segundos desde 1970.
    pub para: i64,
    pub estado: String,
    /// Dijo el día y no la hora: `para` es la hora en que se deja de recibir.
    pub sin_hora: bool,
    /// Los otros días en que tal vez venga.
    pub otros: Vec<i64>,
}

/// La visita que se anota.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Nueva {
    pub vehiculo: Option<i64>,
    pub para: i64,
    pub confirmada: bool,
    pub sin_hora: bool,
    pub otros: Vec<i64>,
}

/// Todas las visitas que faltan, de la más próxima a la más lejana.
pub async fn por_delante(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Cita>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{LEER} WHERE z.empresa_id = $1 AND z.estado IN ('por_confirmar', 'confirmada') AND z.para > now() AND NOT c.de_prueba ORDER BY z.para LIMIT 100"))).bind(empresa).fetch_all(base).await
}

/// El carro por el que viene, si quedó anotado al poner el día.
pub async fn vehiculo_de(base: &PgPool, conversacion: i64) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar("SELECT vehiculo_id FROM citas WHERE conversacion_id = $1 AND estado IN ('por_confirmar', 'confirmada') AND para > now() ORDER BY para LIMIT 1").bind(conversacion).fetch_optional(base).await.map(Option::flatten)
}

const LEER: &str = "SELECT z.id, z.empresa_id AS empresa, z.conversacion_id AS conversacion, k.nombre AS cliente, z.vehiculo_id AS vehiculo,
        extract(epoch FROM z.para)::bigint AS para, z.estado, z.sin_hora,
        ARRAY(SELECT extract(epoch FROM o)::bigint FROM unnest(z.otros) o ORDER BY o) AS otros
 FROM citas z JOIN conversaciones c ON c.id = z.conversacion_id LEFT JOIN contactos k ON k.id = c.contacto_id";

/// Anota la visita, o cambia la que ese cliente ya tenía por delante. Cambiar de hora pide confirmarla de nuevo.
pub(crate) async fn proponer(
    t: &mut PgConnection,
    empresa: i64,
    conversacion: i64,
    n: &Nueva,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO citas (empresa_id, conversacion_id, vehiculo_id, para, estado, sin_hora, otros)
         VALUES ($1, $2, $3, to_timestamp($4), CASE WHEN $5 THEN 'confirmada' ELSE 'por_confirmar' END, $6,
                 ARRAY(SELECT to_timestamp(o) FROM unnest($7::float8[]) o))
         ON CONFLICT (conversacion_id) WHERE estado IN ('por_confirmar', 'confirmada')
         DO UPDATE SET para = excluded.para, vehiculo_id = coalesce(excluded.vehiculo_id, citas.vehiculo_id), sin_hora = excluded.sin_hora, otros = excluded.otros,
           -- Quedaron de nuevo: se le recuerda otra vez, salvo que sea la misma.
           recordada_en = CASE WHEN citas.para = excluded.para THEN citas.recordada_en END, vispera_en = CASE WHEN citas.para = excluded.para THEN citas.vispera_en END,
           acordada_en = CASE WHEN citas.para = excluded.para AND citas.otros = excluded.otros THEN citas.acordada_en ELSE now() END,
           estado = CASE WHEN citas.para = excluded.para THEN citas.estado ELSE excluded.estado END",
    )
    .bind(empresa)
    .bind(conversacion)
    .bind(n.vehiculo)
    .bind(n.para as f64)
    .bind(n.confirmada)
    .bind(n.sin_hora)
    .bind(n.otros.iter().map(|x| *x as f64).collect::<Vec<_>>())
    .execute(t)
    .await
    .map(|_| ())
}

/// Las de los últimos 30 días y las que vienen, solo de las conversaciones que esa persona puede ver.
pub async fn listar(base: &PgPool, p: &Persona) -> sqlx::Result<Vec<Cita>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{LEER} WHERE z.empresa_id = $1 AND ($2 OR c.responsable_id IS NULL OR c.responsable_id = $3)
         AND z.para > now() - interval '30 days' ORDER BY z.para LIMIT 500"
    )))
    .bind(p.empresa)
    .bind(p.rol == Rol::Dueno)
    .bind(p.usuario)
    .fetch_all(base)
    .await
}

/// Se le atendió en el patio: queda como una visita cumplida (la que tenía por delante, si era por estos días) y al otro día se le
/// pregunta qué le pareció. `None`: no existe o no la puede ver. Sin `p`, lo escribió el dueño en el chat.
pub async fn en_el_patio(base: &PgPool, p: Option<&Persona>, empresa: i64, conversacion: i64, vehiculo: Option<i64>) -> sqlx::Result<bool> {
    let mut t = base.begin().await?;
    let n = sqlx::query(
        "UPDATE conversaciones SET patio_en = now(), ayuda = NULL, entregada = false, retomada_en = now()
         WHERE empresa_id = $1 AND id = $2 AND tipo = 'individual' AND ($3 OR responsable_id IS NULL OR responsable_id = $4)",
    )
    .bind(empresa)
    .bind(conversacion)
    .bind(p.is_none_or(|p| p.rol == Rol::Dueno))
    .bind(p.map(|p| p.usuario))
    .execute(&mut *t)
    .await?;
    if n.rows_affected() == 0 {
        return Ok(false);
    }
    let tenia = sqlx::query(
        "UPDATE citas SET estado = 'cumplida', para = now(), otros = '{}', vehiculo_id = coalesce($2, vehiculo_id)
         WHERE conversacion_id = $1 AND (estado IN ('por_confirmar', 'confirmada') OR (estado = 'cumplida' AND para > now() - interval '12 hours'))",
    )
    .bind(conversacion)
    .bind(vehiculo)
    .execute(&mut *t)
    .await?;
    if tenia.rows_affected() == 0 {
        sqlx::query("INSERT INTO citas (empresa_id, conversacion_id, vehiculo_id, para, estado) VALUES ($1, $2, $3, now(), 'cumplida')")
            .bind(empresa)
            .bind(conversacion)
            .bind(vehiculo)
            .execute(&mut *t)
            .await?;
    }
    envios::anotar(&mut t, empresa, p.map(|p| p.usuario), "atendido_en_patio", "conversacion", conversacion).await?;
    envios::avisar(&mut t, empresa, conversacion).await?;
    t.commit().await?;
    Ok(true)
}

/// Se marcó que vino, y todavía no se le escribió nada desde entonces.
pub async fn recien_atendido(base: &PgPool, conversacion: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT patio_en > now() - interval '6 hours' AND NOT EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = c.id AND m.automatico AND m.recibido_en > c.patio_en)
         FROM conversaciones c WHERE id = $1 AND patio_en IS NOT NULL",
    )
    .bind(conversacion)
    .fetch_optional(base)
    .await
    .map(|x| x.unwrap_or(false))
}

/// Pasó el primer día y no vino, pero había dicho otro: la visita pasa a ese día y se le vuelve a recordar.
pub async fn al_otro_dia(base: &PgPool, empresa: i64) -> sqlx::Result<u64> {
    sqlx::query(
        "UPDATE citas z SET recordada_en = NULL, vispera_en = NULL, para = (SELECT min(o) FROM unnest(z.otros) o WHERE o > now()),
           otros = ARRAY(SELECT o FROM unnest(z.otros) o WHERE o > (SELECT min(p) FROM unnest(z.otros) p WHERE p > now()) ORDER BY o)
         WHERE z.empresa_id = $1 AND z.estado IN ('por_confirmar', 'confirmada') AND z.para < now() AND EXISTS (SELECT 1 FROM unnest(z.otros) o WHERE o > now())",
    )
    .bind(empresa)
    .execute(base)
    .await
    .map(|r| r.rows_affected())
}

/// La que tiene por delante ese cliente.
pub async fn vigente(base: &PgPool, conversacion: i64) -> sqlx::Result<Option<Cita>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{LEER} WHERE z.conversacion_id = $1 AND z.estado IN ('por_confirmar', 'confirmada') AND z.para > now() - interval '3 hours'"
    )))
    .bind(conversacion)
    .fetch_optional(base)
    .await
}

/// `None`: no existe, no la puede ver o el estado no corresponde.
pub async fn mover(base: &PgPool, p: &Persona, id: i64, estado: &str) -> sqlx::Result<Option<Cita>> {
    if !ESTADOS.contains(&estado) {
        return Ok(None);
    }
    let mut t = base.begin().await?;
    let conversacion: Option<i64> = sqlx::query_scalar(
        "UPDATE citas z SET estado = $3 FROM conversaciones c
         WHERE z.empresa_id = $1 AND z.id = $2 AND c.id = z.conversacion_id AND ($4 OR c.responsable_id IS NULL OR c.responsable_id = $5)
           -- Una visita vieja no vuelve a estar por delante si ya hay otra.
           AND ($3 NOT IN ('por_confirmar', 'confirmada') OR NOT EXISTS (SELECT 1 FROM citas y WHERE y.conversacion_id = z.conversacion_id
                AND y.id <> z.id AND y.estado IN ('por_confirmar', 'confirmada')))
         RETURNING z.conversacion_id",
    )
    .bind(p.empresa)
    .bind(id)
    .bind(estado)
    .bind(p.rol == Rol::Dueno)
    .bind(p.usuario)
    .fetch_optional(&mut *t)
    .await?;
    let Some(conversacion) = conversacion else { return Ok(None) };
    envios::anotar(&mut t, p.empresa, Some(p.usuario), &format!("cita_{estado}"), "cita", id).await?;
    envios::avisar(&mut t, p.empresa, conversacion).await?;
    let cita = sqlx::query_as(sqlx::AssertSqlSafe(format!("{LEER} WHERE z.id = $1"))).bind(id).fetch_one(&mut *t).await?;
    t.commit().await?;
    Ok(Some(cita))
}

/// Le escribe al cliente sobre su visita, un mensaje por idea (identificador y texto). Donde Órbita contesta sola, lo dice ella y sigue encargándose; donde no, sale a
/// nombre de quien lo pidió.
pub async fn avisar(base: &PgPool, p: &Persona, z: &Cita, mensajes: &[(String, String)]) -> sqlx::Result<Result<(), &'static str>> {
    let mut t = base.begin().await?;
    let fila: Option<(i64, bool, bool)> = sqlx::query_as(
        "SELECT c.conexion_id, x.envia, coalesce(modo_chat(c.automatico, c.lista_id, f.modo) = 'respondiendo', false)
         FROM conversaciones c JOIN conexiones x ON x.id = c.conexion_id LEFT JOIN flujos f ON f.empresa_id = c.empresa_id
         WHERE c.empresa_id = $1 AND c.id = $2 FOR UPDATE OF c",
    )
    .bind(z.empresa)
    .bind(z.conversacion)
    .fetch_optional(&mut *t)
    .await?;
    let Some((conexion, envia, sola)) = fila else { return Ok(Err("Esa conversación no existe")) };
    if !envia {
        return Ok(Err("Responder desde Órbita está apagado para este número"));
    }
    let ids: Vec<&str> = mensajes.iter().map(|m| m.0.as_str()).collect();
    let repetido: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mensajes WHERE conversacion_id = $1 AND id_externo = ANY($2))")
        .bind(z.conversacion)
        .bind(ids)
        .fetch_one(&mut *t)
        .await?;
    if !repetido {
        for (id, texto) in mensajes {
            envios::poner(&mut t, z.empresa, z.conversacion, conexion, id, texto, (!sola).then_some(p.usuario), None).await?;
        }
    }
    if sola {
        sqlx::query("UPDATE conversaciones SET ayuda = NULL, entregada = false, retomada_en = now() WHERE id = $1").bind(z.conversacion).execute(&mut *t).await?;
    }
    envios::avisar(&mut t, z.empresa, z.conversacion).await?;
    t.commit().await?;
    Ok(Ok(()))
}

/// La anota una persona. `None`: no existe o no la puede ver.
pub async fn anotar(base: &PgPool, p: &Persona, conversacion: i64, n: &Nueva) -> sqlx::Result<Option<Cita>> {
    if !crate::bandeja::puede_ver(base, p, conversacion).await? {
        return Ok(None);
    }
    let mut t = base.begin().await?;
    proponer(&mut t, p.empresa, conversacion, n).await?;
    envios::anotar(&mut t, p.empresa, Some(p.usuario), "cita_anotada", "conversacion", conversacion).await?;
    envios::avisar(&mut t, p.empresa, conversacion).await?;
    t.commit().await?;
    vigente(base, conversacion).await
}

/// A quién se espera entre esos dos instantes (segundos desde 1970).
pub async fn esperados(base: &PgPool, empresa: i64, desde: i64, hasta: i64) -> sqlx::Result<Vec<Option<String>>> {
    sqlx::query_scalar(
        "SELECT k.nombre FROM citas z JOIN conversaciones c ON c.id = z.conversacion_id LEFT JOIN contactos k ON k.id = c.contacto_id
         WHERE z.empresa_id = $1 AND z.estado IN ('por_confirmar', 'confirmada') AND z.para > now() AND z.para >= to_timestamp($2) AND z.para < to_timestamp($3) ORDER BY z.para",
    )
    .bind(empresa)
    .bind(desde as f64)
    .bind(hasta as f64)
    .fetch_all(base)
    .await
}
