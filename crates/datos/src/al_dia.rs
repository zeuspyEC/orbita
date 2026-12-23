//! Los clientes que ya esperaban respuesta cuando se encendió Órbita. No se les contesta solos: el dueño ve qué se les diría,
//! elige, y salen de uno en uno con el mismo turno que todo lo demás.

use sqlx::{FromRow, PgPool};

use crate::flujos::{Caso, DATOS, DE_QUIEN};
use crate::seguimiento::gastar_turno;
use crate::sesiones::{Persona, Rol};

#[derive(Debug, Clone, FromRow)]
pub struct Atrasado {
    #[sqlx(flatten)]
    pub caso: Caso,
    pub conexion: i64,
    pub cliente: Option<String>,
    pub telefono: Option<String>,
    /// Segundos desde 1970 de lo último que escribió.
    pub escribio_en: i64,
    pub en_fila: bool,
    pub motivo: Option<String>,
}

/// Escribió él el último, no se le contestó y nadie lo dio por cerrado. De los últimos 30 días.
const ESPERA: &str = "c.tipo = 'individual' AND x.canal = 'whatsapp' AND k.ignorado IS NULL AND NOT u.propio AND c.estado <> 'resuelta'
     AND coalesce(k.etapa, '') NOT IN ('vendido', 'descartado') AND u.enviado_en > now() - interval '30 days'
     AND NOT EXISTS (SELECT 1 FROM decisiones d WHERE d.mensaje_id = u.id AND d.resultado = 'enviada')";

fn leer(condicion: &str) -> String {
    format!(
        "SELECT c.empresa_id, c.id AS conversacion_id, u.id AS mensaje_id,
                EXISTS (SELECT 1 FROM decisiones d WHERE d.mensaje_id = u.id) AS rescate, {DATOS}, c.conexion_id AS conexion, k.nombre AS cliente,
                (SELECT i.valor FROM identidades i WHERE i.contacto_id = c.contacto_id AND i.tipo = 'telefono' LIMIT 1) AS telefono,
                extract(epoch FROM u.enviado_en)::bigint AS escribio_en,
                c.al_dia_en IS NOT NULL AND c.al_dia_mensaje = u.id AS en_fila, c.al_dia_motivo AS motivo
         {DE_QUIEN} WHERE {ESPERA} AND {condicion}"
    )
}

/// Del que lleva menos esperando al que lleva más: a ese todavía se llega a tiempo.
pub async fn listar(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Atrasado>> {
    sqlx::query_as(sqlx::AssertSqlSafe(leer("c.empresa_id = $1 ORDER BY u.enviado_en DESC LIMIT 200"))).bind(empresa).fetch_all(base).await
}

/// El siguiente de la fila en ese número.
pub async fn siguiente(base: &PgPool, conexion: i64) -> sqlx::Result<Option<Atrasado>> {
    sqlx::query_as(sqlx::AssertSqlSafe(leer(
        "c.conexion_id = $1 AND c.al_dia_en IS NOT NULL AND c.al_dia_mensaje = u.id ORDER BY u.enviado_en DESC LIMIT 1",
    )))
    .bind(conexion)
    .fetch_optional(base)
    .await
}

/// Pone en la fila los elegidos (conversación y último mensaje que vio el dueño) o los saca. Cuántos cambiaron.
pub async fn elegir(base: &PgPool, p: &Persona, elegidos: &[(i64, i64)], entra: bool) -> sqlx::Result<u64> {
    if p.rol != Rol::Dueno {
        return Ok(0);
    }
    let (conversaciones, mensajes): (Vec<i64>, Vec<i64>) = elegidos.iter().copied().unzip();
    let mut t = base.begin().await?;
    let n = sqlx::query(
        "UPDATE conversaciones c SET al_dia_en = CASE WHEN $4 THEN now() END, al_dia_mensaje = CASE WHEN $4 THEN e.mensaje END, al_dia_motivo = NULL
         FROM unnest($2::bigint[], $3::bigint[]) AS e (conversacion, mensaje)
         WHERE c.empresa_id = $1 AND c.id = e.conversacion AND EXISTS (SELECT 1 FROM mensajes m WHERE m.id = e.mensaje AND m.conversacion_id = c.id)",
    )
    .bind(p.empresa)
    .bind(conversaciones)
    .bind(mensajes)
    .bind(entra)
    .execute(&mut *t)
    .await?
    .rows_affected();
    crate::envios::anotar(&mut t, p.empresa, Some(p.usuario), if entra { "al_dia_empezar" } else { "al_dia_quitar" }, "empresa", p.empresa).await?;
    t.commit().await?;
    Ok(n)
}

/// Saca de la fila a todos: parar vale para el siguiente, no para lo que ya salió.
pub async fn parar(base: &PgPool, p: &Persona) -> sqlx::Result<()> {
    if p.rol != Rol::Dueno {
        return Ok(());
    }
    sqlx::query("UPDATE conversaciones SET al_dia_en = NULL WHERE empresa_id = $1 AND al_dia_en IS NOT NULL").bind(p.empresa).execute(base).await.map(|_| ())
}

/// Le toca: sale de la fila y Órbita queda a cargo de ese chat, para que también conteste lo que siga. `false`: ya no está.
pub async fn tomar(base: &PgPool, conversacion: i64) -> sqlx::Result<bool> {
    let n = sqlx::query(
        "UPDATE conversaciones SET al_dia_en = NULL, automatico = true, ayuda = NULL, entregada = false, retomada_en = now()
         WHERE id = $1 AND al_dia_en IS NOT NULL",
    )
    .bind(conversacion)
    .execute(base)
    .await?;
    Ok(n.rows_affected() == 1)
}

/// Terminó con él. Si se le escribió, se gasta el turno del número; si no, queda por qué.
pub async fn hecho(base: &PgPool, conexion: i64, conversacion: i64, motivo: Option<&str>) -> sqlx::Result<()> {
    let mut t = base.begin().await?;
    sqlx::query("UPDATE conversaciones SET al_dia_motivo = $2 WHERE id = $1").bind(conversacion).bind(motivo).execute(&mut *t).await?;
    if motivo.is_none() {
        gastar_turno(&mut t, conexion).await?;
    }
    t.commit().await
}
