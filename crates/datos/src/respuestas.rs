//! Cómo responde el negocio a cada tema. Solo se proponen: quien atiende las lee, las cambia y decide.

use sqlx::{FromRow, PgConnection, PgPool};

use crate::sesiones::Persona;

pub const LARGO: usize = 1000;
/// Más que esto ya no ayuda a elegir, y se leen todas de una vez.
pub const MAXIMO: i64 = 500;

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Respuesta {
    pub id: i64,
    pub tema: String,
    pub texto: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Guardada {
    Hecha(Respuesta),
    NoExiste,
    NoValida(&'static str),
}

pub async fn listar(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Respuesta>> {
    sqlx::query_as("SELECT id, tema, texto FROM respuestas WHERE empresa_id = $1 ORDER BY tema, id")
        .bind(empresa)
        .fetch_all(base)
        .await
}

pub async fn de_temas(base: &PgPool, empresa: i64, temas: &[&str]) -> sqlx::Result<Vec<Respuesta>> {
    sqlx::query_as("SELECT id, tema, texto FROM respuestas WHERE empresa_id = $1 AND tema = ANY($2) ORDER BY id")
        .bind(empresa)
        .bind(temas)
        .fetch_all(base)
        .await
}

fn limpio(texto: &str) -> Result<String, &'static str> {
    let t = texto.replace('\0', "").trim().to_owned();
    match t.chars().count() {
        0 => Err("Escribe la respuesta"),
        n if n > LARGO => Err("La respuesta puede tener hasta 1000 letras"),
        _ => Ok(t),
    }
}

/// Qué se hizo y en qué tema, no lo que dice.
async fn anotar(t: &mut PgConnection, p: &Persona, accion: &str, id: i64, tema: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO auditoria (empresa_id, usuario_id, accion, entidad, entidad_id, detalle)
         VALUES ($1, $2, $3, 'respuesta', $4, jsonb_build_object('tema', $5::text))",
    )
    .bind(p.empresa)
    .bind(p.usuario)
    .bind(accion)
    .bind(id)
    .bind(tema)
    .execute(t)
    .await
    .map(|_| ())
}

/// Crea una respuesta, o cambia la `id`. El tema lo comprueba quien llama, que conoce la lista.
pub async fn guardar(base: &PgPool, p: &Persona, id: Option<i64>, tema: &str, texto: &str) -> sqlx::Result<Guardada> {
    let texto = match limpio(texto) {
        Ok(t) => t,
        Err(m) => return Ok(Guardada::NoValida(m)),
    };
    let mut t = base.begin().await?;
    if id.is_none() {
        // De una en una por empresa: dos a la vez no pasan del máximo.
        sqlx::query("SELECT 1 FROM empresas WHERE id = $1 FOR UPDATE").bind(p.empresa).execute(&mut *t).await?;
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM respuestas WHERE empresa_id = $1")
            .bind(p.empresa)
            .fetch_one(&mut *t)
            .await?;
        if n >= MAXIMO {
            return Ok(Guardada::NoValida("Ya hay 500 respuestas. Quita alguna antes de agregar otra"));
        }
    }
    let r: sqlx::Result<Option<Respuesta>> = match id {
        None => sqlx::query_as("INSERT INTO respuestas (empresa_id, tema, texto) VALUES ($1, $2, $3) RETURNING id, tema, texto"),
        Some(_) => sqlx::query_as(
            "UPDATE respuestas SET tema = $2, texto = $3 WHERE empresa_id = $1 AND id = $4 RETURNING id, tema, texto",
        ),
    }
    .bind(p.empresa)
    .bind(tema)
    .bind(&texto)
    .bind(id)
    .fetch_optional(&mut *t)
    .await;
    let r = match r {
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
            return Ok(Guardada::NoValida("Ya tienes esa misma respuesta en ese tema"));
        }
        r => r?,
    };
    let Some(r) = r else { return Ok(Guardada::NoExiste) };
    anotar(&mut t, p, if id.is_some() { "respuesta_cambiada" } else { "respuesta_creada" }, r.id, tema).await?;
    t.commit().await?;
    Ok(Guardada::Hecha(r))
}

pub async fn quitar(base: &PgPool, p: &Persona, id: i64) -> sqlx::Result<bool> {
    let mut t = base.begin().await?;
    let tema: Option<String> =
        sqlx::query_scalar("DELETE FROM respuestas WHERE empresa_id = $1 AND id = $2 RETURNING tema")
            .bind(p.empresa)
            .bind(id)
            .fetch_optional(&mut *t)
            .await?;
    let Some(tema) = tema else { return Ok(false) };
    anotar(&mut t, p, "respuesta_quitada", id, &tema).await?;
    t.commit().await?;
    Ok(true)
}

/// Agrega las que falten, todas o ninguna. Repetirlo no las duplica. Devuelve cuántas entraron.
pub async fn importar(base: &PgPool, empresa: i64, nuevas: &[(String, String)]) -> Result<u64, String> {
    let fallo = |e: sqlx::Error| e.to_string();
    let mut t = base.begin().await.map_err(fallo)?;
    let mut entraron = 0;
    for (tema, texto) in nuevas {
        let texto = limpio(texto).map_err(|m| format!("{tema}: {m}"))?;
        entraron += sqlx::query("INSERT INTO respuestas (empresa_id, tema, texto) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING")
            .bind(empresa)
            .bind(tema)
            .bind(texto)
            .execute(&mut *t)
            .await
            .map_err(fallo)?
            .rows_affected();
    }
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM respuestas WHERE empresa_id = $1")
        .bind(empresa)
        .fetch_one(&mut *t)
        .await
        .map_err(fallo)?;
    if n > MAXIMO {
        return Err(format!("Serían {n} respuestas y caben {MAXIMO}"));
    }
    t.commit().await.map_err(fallo)?;
    Ok(entraron)
}
