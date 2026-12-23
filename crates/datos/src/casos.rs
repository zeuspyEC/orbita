//! Base de casos: frases reales de clientes y el tema que piden (migración 0015). Enseña al motor las formas de decir
//! algo que sus reglas no reconocen. Se lee entera en cada ronda: es corta y cambia poco.

use sqlx::{FromRow, PgPool};

/// Más que esto ya no ayuda a reconocer y alarga cada ronda.
pub const MAXIMO: i64 = 3000;
pub const LARGO: usize = 300;
pub const ORIGENES: [&str; 3] = ["chat", "dueno", "prueba"];

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Caso {
    pub id: i64,
    pub frase: String,
    pub tema: String,
    pub origen: String,
    pub usos: i32,
}

pub async fn listar(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Caso>> {
    sqlx::query_as("SELECT id, frase, tema, origen, usos FROM casos WHERE empresa_id = $1 ORDER BY tema, id LIMIT $2")
        .bind(empresa)
        .bind(MAXIMO)
        .fetch_all(base)
        .await
}

/// La frase como se guarda: sin espacios de más ni caracteres nulos. `None` si queda vacía o es demasiado larga.
pub fn limpia(frase: &str) -> Option<String> {
    let f = frase.replace('\0', "").split_whitespace().collect::<Vec<_>>().join(" ");
    (!f.is_empty() && f.chars().count() <= LARGO).then_some(f)
}

/// Guarda varios de una vez. Una frase que ya estaba cambia de tema y de origen. Devuelve cuántos guardó; los que no
/// valen (vacíos, origen desconocido) se saltan. El tema lo comprueba quien llama, que conoce la lista.
pub async fn guardar(base: &PgPool, empresa: i64, casos: &[Caso]) -> sqlx::Result<u64> {
    let mut t = base.begin().await?;
    sqlx::query("SELECT 1 FROM empresas WHERE id = $1 FOR UPDATE").bind(empresa).execute(&mut *t).await?;
    let mut hay: i64 = sqlx::query_scalar("SELECT count(*) FROM casos WHERE empresa_id = $1").bind(empresa).fetch_one(&mut *t).await?;
    let mut n = 0;
    for c in casos {
        let Some(frase) = limpia(&c.frase) else { continue };
        if !ORIGENES.contains(&c.origen.as_str()) {
            continue;
        }
        if hay >= MAXIMO {
            // Lleno: solo se cambian las que ya están.
            let cambio = sqlx::query("UPDATE casos SET tema = $3, origen = $4 WHERE empresa_id = $1 AND frase = $2")
                .bind(empresa)
                .bind(&frase)
                .bind(&c.tema)
                .bind(&c.origen)
                .execute(&mut *t)
                .await?;
            n += cambio.rows_affected();
            continue;
        }
        let nuevo: bool = sqlx::query_scalar(
            "INSERT INTO casos (empresa_id, frase, tema, origen) VALUES ($1, $2, $3, $4)
             ON CONFLICT (empresa_id, frase) DO UPDATE SET tema = EXCLUDED.tema, origen = EXCLUDED.origen
             RETURNING (xmax = 0)",
        )
        .bind(empresa)
        .bind(&frase)
        .bind(&c.tema)
        .bind(&c.origen)
        .fetch_one(&mut *t)
        .await?;
        hay += i64::from(nuevo);
        n += 1;
    }
    t.commit().await?;
    Ok(n)
}

pub async fn borrar(base: &PgPool, empresa: i64, id: i64) -> sqlx::Result<bool> {
    let r = sqlx::query("DELETE FROM casos WHERE empresa_id = $1 AND id = $2").bind(empresa).bind(id).execute(base).await?;
    Ok(r.rows_affected() > 0)
}

/// Anota que el motor contestó gracias a este caso: los que nunca se usan se pueden revisar.
pub async fn usado(base: &PgPool, empresa: i64, id: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE casos SET usos = usos + 1, usado_en = now() WHERE empresa_id = $1 AND id = $2")
        .bind(empresa)
        .bind(id)
        .execute(base)
        .await
        .map(|_| ())
}

/// Lo que el motor no supo contestar y pasó a una persona, con lo que dijo el cliente: de aquí salen los casos nuevos.
#[derive(Debug, Clone, FromRow)]
pub struct PorResolver {
    pub conversacion_id: i64,
    pub texto: Option<String>,
    pub motivo: Option<String>,
}

pub async fn por_resolver(base: &PgPool, empresa: i64, limite: i64) -> sqlx::Result<Vec<PorResolver>> {
    sqlx::query_as(
        "SELECT d.conversacion_id, m.texto, d.motivo FROM decisiones d
         JOIN mensajes m ON m.empresa_id = d.empresa_id AND m.id = d.mensaje_id
         WHERE d.empresa_id = $1 AND d.resultado <> 'enviada' AND NOT m.propio AND m.texto IS NOT NULL
           AND d.motivo IS NOT NULL AND d.motivo NOT IN ('Ya está contestado', 'Solo saluda o agradece', 'Fuera del horario')
         ORDER BY d.id DESC LIMIT $2",
    )
    .bind(empresa)
    .bind(limite)
    .fetch_all(base)
    .await
}
