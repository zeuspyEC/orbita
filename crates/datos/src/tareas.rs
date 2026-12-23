//! Cola de tareas (S-04). El estado vive en la base: un corte no pierde ni repite trabajo.

use std::time::Duration;

use sqlx::postgres::types::PgInterval;
use sqlx::{PgExecutor, PgPool, Row};

#[derive(Debug, Clone, PartialEq)]
pub struct Tarea {
    pub id: i64,
    pub empresa_id: i64,
    pub tipo: String,
    pub clave: String,
    /// Número de intento, contando el actual. Identifica a quien la tomó.
    pub intento: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Final {
    Completada,
    Parcial(String),
    RequiereIntervencion(String),
    Fallida(String),
}

fn intervalo(d: Duration) -> PgInterval {
    PgInterval { months: 0, days: 0, microseconds: i64::try_from(d.as_micros()).unwrap_or(i64::MAX) }
}

/// Encola una operación. Devuelve `false` si esa clave ya existía: nunca se repite.
pub async fn encolar(
    base: impl PgExecutor<'_>,
    empresa: i64,
    tipo: &str,
    clave: &str,
    prioridad: i16,
    max_intentos: i32,
) -> sqlx::Result<bool> {
    let r = sqlx::query(
        "INSERT INTO tareas (empresa_id, tipo, clave, prioridad, max_intentos)
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT (empresa_id, tipo, clave) DO NOTHING",
    )
    .bind(empresa)
    .bind(tipo)
    .bind(clave)
    .bind(prioridad)
    .bind(max_intentos)
    .execute(base)
    .await?;
    Ok(r.rows_affected() == 1)
}

/// Toma la siguiente tarea de un tipo y la reserva durante `plazo`. Dos procesos nunca toman la misma.
pub async fn tomar(base: &PgPool, tipo: &str, plazo: Duration) -> sqlx::Result<Option<Tarea>> {
    let fila = sqlx::query(
        "UPDATE tareas SET estado = 'en_ejecucion', intentos = intentos + 1, vence_en = now() + $2, motivo = NULL
         WHERE id = (SELECT id FROM tareas
                     WHERE estado = 'pendiente' AND tipo = $1 AND disponible_en <= now()
                     ORDER BY prioridad DESC, disponible_en, id
                     LIMIT 1 FOR UPDATE SKIP LOCKED)
         RETURNING id, empresa_id, tipo, clave, intentos",
    )
    .bind(tipo)
    .bind(intervalo(plazo))
    .fetch_optional(base)
    .await?;
    Ok(fila.map(|f| Tarea {
        id: f.get("id"),
        empresa_id: f.get("empresa_id"),
        tipo: f.get("tipo"),
        clave: f.get("clave"),
        intento: f.get("intentos"),
    }))
}

/// Cierra la tarea. Devuelve `false` si ya no era suya (se le venció el plazo o la cancelaron).
pub async fn terminar(base: &PgPool, tarea: &Tarea, fin: &Final) -> sqlx::Result<bool> {
    let (estado, motivo) = match fin {
        Final::Completada => ("completada", None),
        Final::Parcial(m) => ("completada_parcial", Some(m)),
        Final::RequiereIntervencion(m) => ("requiere_intervencion", Some(m)),
        Final::Fallida(m) => ("fallida", Some(m)),
    };
    let r = sqlx::query(
        "UPDATE tareas SET estado = $3, motivo = $4, vence_en = NULL,
                terminada_en = CASE WHEN $3 = 'requiere_intervencion' THEN NULL ELSE now() END
         WHERE id = $1 AND intentos = $2 AND estado = 'en_ejecucion'",
    )
    .bind(tarea.id)
    .bind(tarea.intento)
    .bind(estado)
    .bind(motivo)
    .execute(base)
    .await?;
    Ok(r.rows_affected() == 1)
}

/// La suelta para otro intento. Devuelve `false` si ya no le quedan o ya no era suya.
pub async fn devolver(base: &PgPool, tarea: &Tarea, motivo: &str, espera: Duration) -> sqlx::Result<bool> {
    let r = sqlx::query(
        "UPDATE tareas SET estado = 'pendiente', vence_en = NULL, motivo = $3, disponible_en = now() + $4
         WHERE id = $1 AND intentos = $2 AND estado = 'en_ejecucion' AND intentos < max_intentos",
    )
    .bind(tarea.id)
    .bind(tarea.intento)
    .bind(motivo)
    .bind(intervalo(espera))
    .execute(base)
    .await?;
    Ok(r.rows_affected() == 1)
}

/// Cancela lo que aún no terminó.
pub async fn cancelar(base: &PgPool, empresa: i64, id: i64) -> sqlx::Result<bool> {
    let r = sqlx::query(
        "UPDATE tareas SET estado = 'cancelada', vence_en = NULL, terminada_en = now()
         WHERE id = $1 AND empresa_id = $2
           AND estado IN ('pendiente', 'en_ejecucion', 'en_espera', 'requiere_intervencion')",
    )
    .bind(id)
    .bind(empresa)
    .execute(base)
    .await?;
    Ok(r.rows_affected() == 1)
}

/// Recoge las tareas cuyo proceso murió: vuelven a la cola si les quedan intentos y, si no, piden ayuda.
pub async fn recuperar_vencidas(base: &PgPool) -> sqlx::Result<u64> {
    let r = sqlx::query(
        "UPDATE tareas SET vence_en = NULL,
                estado = CASE WHEN intentos < max_intentos THEN 'pendiente' ELSE 'requiere_intervencion' END,
                motivo = 'Se agotó el tiempo del intento ' || intentos || ' sin respuesta del proceso'
         WHERE estado = 'en_ejecucion' AND vence_en < now()",
    )
    .execute(base)
    .await?;
    Ok(r.rows_affected())
}
