//! Contactos por identidad verificable. Nunca se une a dos personas por el nombre.

use sqlx::PgPool;

/// Una dirección de la persona en el canal: su teléfono, su LID…
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alias {
    pub tipo: String,
    pub valor: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Abierta {
    pub conversacion: i64,
    pub contacto: i64,
    /// Los alias pertenecían a dos contactos distintos. No se unen solos.
    pub por_revisar: bool,
}

/// Conversación de una persona en una conexión. Si la persona ya se conoce por cualquiera de sus
/// alias, es la misma conversación aunque el canal ahora use otra dirección.
pub async fn conversacion_individual(
    base: &PgPool,
    empresa: i64,
    conexion: i64,
    id_externo: &str,
    alias: &[Alias],
    nombre: Option<&str>,
) -> sqlx::Result<Abierta> {
    let mut t = base.begin().await?;
    // Uno a la vez por conexión: dos procesos no crean dos veces a la misma persona.
    let canal: String = sqlx::query_scalar("SELECT canal FROM conexiones WHERE empresa_id = $1 AND id = $2 FOR UPDATE")
        .bind(empresa)
        .bind(conexion)
        .fetch_one(&mut *t)
        .await?;
    let tipos: Vec<&str> = alias.iter().map(|a| a.tipo.as_str()).collect();
    let valores: Vec<&str> = alias.iter().map(|a| a.valor.as_str()).collect();
    let conocidos: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT i.contacto_id FROM identidades i
         JOIN unnest($3::text[], $4::text[]) AS a (tipo, valor) ON a.tipo = i.tipo AND a.valor = i.valor
         WHERE i.empresa_id = $1 AND i.canal = $2 AND i.ambito = '' ORDER BY 1",
    )
    .bind(empresa)
    .bind(&canal)
    .bind(&tipos)
    .bind(&valores)
    .fetch_all(&mut *t)
    .await?;

    // Con dos dueños posibles manda el de la dirección que usa el chat ahora (el primer alias).
    let contacto = match conocidos.as_slice() {
        [] => {
            sqlx::query_scalar("INSERT INTO contactos (empresa_id) VALUES ($1) RETURNING id")
                .bind(empresa)
                .fetch_one(&mut *t)
                .await?
        }
        [uno] => *uno,
        varios => sqlx::query_scalar(
            "SELECT contacto_id FROM identidades WHERE empresa_id = $1 AND canal = $2 AND ambito = ''
             AND tipo = $3 AND valor = $4",
        )
        .bind(empresa)
        .bind(&canal)
        .bind(tipos[0])
        .bind(valores[0])
        .fetch_optional(&mut *t)
        .await?
        .unwrap_or(varios[0]),
    };
    sqlx::query(
        "INSERT INTO identidades (empresa_id, contacto_id, canal, tipo, valor)
         SELECT $1, $2, $3, a.tipo, a.valor FROM unnest($4::text[], $5::text[]) AS a (tipo, valor)
         ON CONFLICT (empresa_id, canal, tipo, ambito, valor) DO NOTHING",
    )
    .bind(empresa)
    .bind(contacto)
    .bind(&canal)
    .bind(&tipos)
    .bind(&valores)
    .execute(&mut *t)
    .await?;
    // El nombre de la agenda no pisa uno puesto a mano.
    if let Some(nombre) = nombre.map(str::trim).filter(|n| !n.is_empty()) {
        sqlx::query(
            "UPDATE contactos SET nombre = $3, nombre_origen = 'agenda'
             WHERE empresa_id = $1 AND id = $2 AND nombre_origen IS DISTINCT FROM 'manual'",
        )
        .bind(empresa)
        .bind(contacto)
        .bind(nombre.replace('\0', ""))
        .execute(&mut *t)
        .await?;
    }

    let existente: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM conversaciones
         WHERE empresa_id = $1 AND conexion_id = $2 AND (id_externo = $3 OR (tipo = 'individual' AND contacto_id = $4))
         ORDER BY (id_externo = $3) DESC, id LIMIT 1",
    )
    .bind(empresa)
    .bind(conexion)
    .bind(id_externo)
    .bind(contacto)
    .fetch_optional(&mut *t)
    .await?;
    let conversacion = match existente {
        Some(c) => {
            sqlx::query("UPDATE conversaciones SET contacto_id = $3 WHERE empresa_id = $1 AND id = $2 AND contacto_id IS NULL")
                .bind(empresa)
                .bind(c)
                .bind(contacto)
                .execute(&mut *t)
                .await?;
            c
        }
        None => {
            sqlx::query_scalar(
                "INSERT INTO conversaciones (empresa_id, conexion_id, id_externo, tipo, contacto_id)
                 VALUES ($1, $2, $3, 'individual', $4) RETURNING id",
            )
            .bind(empresa)
            .bind(conexion)
            .bind(id_externo)
            .bind(contacto)
            .fetch_one(&mut *t)
            .await?
        }
    };
    t.commit().await?;
    Ok(Abierta { conversacion, contacto, por_revisar: conocidos.len() > 1 })
}

/// La conversación que ya existe con esa dirección o con cualquiera de sus alias. No crea nada.
pub async fn conversacion_de(
    base: &PgPool,
    empresa: i64,
    conexion: i64,
    id_externo: &str,
    alias: &[Alias],
) -> sqlx::Result<Option<i64>> {
    let tipos: Vec<&str> = alias.iter().map(|a| a.tipo.as_str()).collect();
    let valores: Vec<&str> = alias.iter().map(|a| a.valor.as_str()).collect();
    sqlx::query_scalar(
        "SELECT c.id FROM conversaciones c
         WHERE c.empresa_id = $1 AND c.conexion_id = $2 AND (c.id_externo = $3 OR (c.tipo = 'individual'
           AND c.contacto_id IN (SELECT i.contacto_id FROM identidades i
                                 JOIN conexiones x ON x.id = $2 AND x.canal = i.canal
                                 JOIN unnest($4::text[], $5::text[]) AS a (tipo, valor)
                                   ON a.tipo = i.tipo AND a.valor = i.valor
                                 WHERE i.empresa_id = $1 AND i.ambito = '')))
         ORDER BY (c.id_externo = $3) DESC, c.id LIMIT 1",
    )
    .bind(empresa)
    .bind(conexion)
    .bind(id_externo)
    .bind(tipos)
    .bind(valores)
    .fetch_optional(base)
    .await
}

/// Nombres que cada persona puso en su perfil. Solo rellenan o renuevan un nombre de perfil:
/// no pisan el de la agenda ni uno puesto a mano. Quien no es contacto se ignora.
pub async fn nombres_de_perfil(
    base: &PgPool,
    empresa: i64,
    conexion: i64,
    nombres: &[(Alias, String)],
) -> sqlx::Result<u64> {
    let tipos: Vec<&str> = nombres.iter().map(|n| n.0.tipo.as_str()).collect();
    let valores: Vec<&str> = nombres.iter().map(|n| n.0.valor.as_str()).collect();
    let textos: Vec<String> = nombres.iter().map(|n| n.1.replace('\0', "").trim().to_owned()).collect();
    sqlx::query(
        "UPDATE contactos k SET nombre = a.nombre, nombre_origen = 'perfil'
         FROM unnest($3::text[], $4::text[], $5::text[]) AS a (tipo, valor, nombre)
         JOIN identidades i ON i.empresa_id = $1 AND i.ambito = '' AND i.tipo = a.tipo AND i.valor = a.valor
         JOIN conexiones x ON x.id = $2 AND x.canal = i.canal
         WHERE k.empresa_id = $1 AND k.id = i.contacto_id AND a.nombre <> ''
           AND (k.nombre IS NULL OR (k.nombre_origen = 'perfil' AND k.nombre <> a.nombre))",
    )
    .bind(empresa)
    .bind(conexion)
    .bind(tipos)
    .bind(valores)
    .bind(textos)
    .execute(base)
    .await
    .map(|r| r.rows_affected())
}
