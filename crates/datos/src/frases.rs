//! Lo que Órbita dice por iniciativa propia, con las palabras del dueño. Lo que no cambió sale con el texto de fábrica.

use sqlx::PgPool;

use crate::envios;
use crate::sesiones::{Persona, Rol};

/// Clave y texto de las que el dueño cambió.
pub async fn listar(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<(String, String)>> {
    sqlx::query_as("SELECT clave, texto FROM frases WHERE empresa_id = $1 ORDER BY clave").bind(empresa).fetch_all(base).await
}

/// Vacío: vuelve a la de fábrica. La clave la comprueba quien llama.
pub async fn guardar(base: &PgPool, p: &Persona, clave: &str, texto: &str) -> sqlx::Result<Result<(), &'static str>> {
    let texto = texto.replace('\0', "").trim().to_owned();
    if p.rol != Rol::Dueno {
        return Ok(Err("Solo el dueño puede cambiarlo"));
    }
    if texto.chars().count() > 1500 {
        return Ok(Err("La frase puede tener hasta 1500 letras"));
    }
    let mut t = base.begin().await?;
    if texto.is_empty() {
        sqlx::query("DELETE FROM frases WHERE empresa_id = $1 AND clave = $2").bind(p.empresa).bind(clave).execute(&mut *t).await?;
    } else {
        sqlx::query(
            "INSERT INTO frases (empresa_id, clave, texto) VALUES ($1, $2, $3) ON CONFLICT (empresa_id, clave) DO UPDATE SET texto = $3",
        )
        .bind(p.empresa)
        .bind(clave)
        .bind(&texto)
        .execute(&mut *t)
        .await?;
    }
    envios::anotar(&mut t, p.empresa, Some(p.usuario), "frase_guardada", "empresa", p.empresa).await?;
    t.commit().await?;
    Ok(Ok(()))
}
