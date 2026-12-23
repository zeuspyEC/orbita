//! Cómo se llaman los grupos y quienes escriben en ellos.

use sqlx::PgPool;

use crate::mensajes::CANAL_AVISOS;

fn separar(nombres: &[(String, String)]) -> (Vec<&str>, Vec<String>) {
    nombres.iter().map(|(d, n)| (d.as_str(), n.replace('\0', "").trim().to_owned())).unzip()
}

/// Pone el nombre a los grupos que ya están en la bandeja; los demás se ignoran. Cada par es dirección y nombre.
pub async fn nombrar(base: &PgPool, empresa: i64, conexion: i64, nombres: &[(String, String)]) -> sqlx::Result<u64> {
    let (direcciones, textos) = separar(nombres);
    let cambiados: Vec<i64> = sqlx::query_scalar(
        "UPDATE conversaciones c SET nombre = a.nombre FROM unnest($3::text[], $4::text[]) AS a (direccion, nombre)
         WHERE c.empresa_id = $1 AND c.conexion_id = $2 AND c.tipo = 'grupo' AND c.id_externo = a.direccion
           AND a.nombre <> '' AND c.nombre IS DISTINCT FROM a.nombre RETURNING c.id",
    )
    .bind(empresa)
    .bind(conexion)
    .bind(direcciones)
    .bind(textos)
    .fetch_all(base)
    .await?;
    for c in &cambiados {
        sqlx::query("SELECT pg_notify($1, $2)").bind(CANAL_AVISOS).bind(format!("{empresa}:{c}")).execute(base).await?;
    }
    Ok(cambiados.len() as u64)
}

/// Si hay algún grupo del que no se sabe el nombre.
pub async fn falta_alguno(base: &PgPool, conexion: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM conversaciones WHERE conexion_id = $1 AND tipo = 'grupo' AND nombre IS NULL)")
        .bind(conexion)
        .fetch_one(base)
        .await
}

/// El nombre que cada persona puso en su perfil. Solo de quienes escribieron en un grupo guardado: el teléfono entrega
/// también los de desconocidos, y esos no hacen falta.
pub async fn perfiles(base: &PgPool, empresa: i64, conexion: i64, nombres: &[(String, String)]) -> sqlx::Result<u64> {
    let (direcciones, textos) = separar(nombres);
    sqlx::query(
        "INSERT INTO perfiles (empresa_id, conexion_id, direccion, nombre)
         SELECT DISTINCT ON (a.direccion) $1, $2, a.direccion, a.nombre
         FROM unnest($3::text[], $4::text[]) WITH ORDINALITY AS a (direccion, nombre, orden)
         WHERE a.nombre <> '' AND a.direccion <> ''
           AND EXISTS (SELECT 1 FROM conversaciones c JOIN mensajes m ON m.conversacion_id = c.id
                       WHERE c.empresa_id = $1 AND c.conexion_id = $2 AND c.tipo = 'grupo' AND m.autor_externo = a.direccion)
         ORDER BY a.direccion, a.orden DESC
         ON CONFLICT (conexion_id, direccion) DO UPDATE SET nombre = excluded.nombre WHERE perfiles.nombre <> excluded.nombre",
    )
    .bind(empresa)
    .bind(conexion)
    .bind(direcciones)
    .bind(textos)
    .execute(base)
    .await
    .map(|r| r.rows_affected())
}
