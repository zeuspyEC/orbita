//! Usuarios y sesiones de la interfaz (S-01).

use std::time::Duration;

use sqlx::{FromRow, PgPool};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rol {
    Dueno,
    Vendedor,
}

impl Rol {
    pub fn texto(self) -> &'static str {
        match self {
            Self::Dueno => "dueno",
            Self::Vendedor => "vendedor",
        }
    }

    /// Un rol que no se conoce no da ningún permiso.
    fn leer(t: &str) -> sqlx::Result<Self> {
        match t {
            "dueno" => Ok(Self::Dueno),
            "vendedor" => Ok(Self::Vendedor),
            otro => Err(sqlx::Error::Decode(format!("rol desconocido: {otro}").into())),
        }
    }
}

/// Quién pide. Toda consulta de la interfaz lo exige: así no se puede olvidar la empresa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Persona {
    pub empresa: i64,
    pub usuario: i64,
    pub nombre: String,
    pub rol: Rol,
}

#[derive(FromRow)]
struct Fila {
    empresa_id: i64,
    id: i64,
    nombre: String,
    rol: String,
}

/// Empresa, usuario y clave cifrada de un usuario activo de una empresa activa.
pub async fn clave_de(base: &PgPool, correo: &str) -> sqlx::Result<Option<(i64, i64, String)>> {
    sqlx::query_as(
        "SELECT u.empresa_id, u.id, u.clave_hash FROM usuarios u JOIN empresas e ON e.id = u.empresa_id
         WHERE lower(u.correo) = lower($1) AND u.activo AND e.activa",
    )
    .bind(correo)
    .fetch_optional(base)
    .await
}

pub async fn abrir(base: &PgPool, huella: &[u8], empresa: i64, usuario: i64, dura: Duration) -> sqlx::Result<()> {
    // De paso se limpian las vencidas, para que la tabla no crezca sin límite.
    sqlx::query("DELETE FROM sesiones WHERE vence_en <= now()").execute(base).await?;
    sqlx::query(
        "INSERT INTO sesiones (huella, empresa_id, usuario_id, vence_en)
         VALUES ($1, $2, $3, now() + make_interval(secs => $4))",
    )
    .bind(huella)
    .bind(empresa)
    .bind(usuario)
    .bind(dura.as_secs_f64())
    .execute(base)
    .await?;
    Ok(())
}

/// `None` si venció, se cerró, o el usuario o su empresa se desactivaron.
pub async fn persona(base: &PgPool, huella: &[u8]) -> sqlx::Result<Option<Persona>> {
    let fila: Option<Fila> = sqlx::query_as(
        "SELECT u.empresa_id, u.id, u.nombre, u.rol FROM sesiones s
         JOIN usuarios u ON u.empresa_id = s.empresa_id AND u.id = s.usuario_id
         JOIN empresas e ON e.id = u.empresa_id
         WHERE s.huella = $1 AND s.vence_en > now() AND u.activo AND e.activa",
    )
    .bind(huella)
    .fetch_optional(base)
    .await?;
    let Some(f) = fila else { return Ok(None) };
    Ok(Some(Persona { empresa: f.empresa_id, usuario: f.id, nombre: f.nombre, rol: Rol::leer(&f.rol)? }))
}

/// Quien manda en una empresa, para lo que se hace desde la consola de esta PC.
pub async fn dueno(base: &PgPool, empresa: i64) -> sqlx::Result<Option<Persona>> {
    let f: Option<(i64, String)> =
        sqlx::query_as("SELECT id, nombre FROM usuarios WHERE empresa_id = $1 AND rol = 'dueno' ORDER BY id LIMIT 1")
            .bind(empresa)
            .fetch_optional(base)
            .await?;
    Ok(f.map(|(usuario, nombre)| Persona { empresa, usuario, nombre, rol: Rol::Dueno }))
}

/// La clave guardada de una persona activa.
pub async fn clave_actual(base: &PgPool, empresa: i64, usuario: i64) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT clave_hash FROM usuarios WHERE empresa_id = $1 AND id = $2 AND activo")
        .bind(empresa)
        .bind(usuario)
        .fetch_optional(base)
        .await
}

/// Pone otra clave y cierra todas las sesiones de esa persona salvo `deja`: quien supiera la vieja queda fuera.
/// Queda anotado en la auditoría, sin la clave.
pub async fn cambiar_clave(base: &PgPool, empresa: i64, usuario: i64, clave_hash: &str, deja: Option<&[u8]>) -> sqlx::Result<bool> {
    let mut t = base.begin().await?;
    let n = sqlx::query("UPDATE usuarios SET clave_hash = $3 WHERE empresa_id = $1 AND id = $2")
        .bind(empresa)
        .bind(usuario)
        .bind(clave_hash)
        .execute(&mut *t)
        .await?
        .rows_affected();
    if n == 0 {
        return Ok(false);
    }
    sqlx::query("DELETE FROM sesiones WHERE usuario_id = $1 AND huella IS DISTINCT FROM $2")
        .bind(usuario)
        .bind(deja)
        .execute(&mut *t)
        .await?;
    sqlx::query("INSERT INTO auditoria (empresa_id, usuario_id, accion, entidad, entidad_id) VALUES ($1, $2, 'cambiar_clave', 'usuario', $2)")
        .bind(empresa)
        .bind(usuario)
        .execute(&mut *t)
        .await?;
    t.commit().await?;
    Ok(true)
}

pub async fn cerrar(base: &PgPool, huella: &[u8]) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM sesiones WHERE huella = $1").bind(huella).execute(base).await.map(|_| ())
}

/// Crea una empresa con su primer dueño, o ninguna de las dos cosas.
pub async fn crear_empresa(
    base: &PgPool,
    empresa: &str,
    nombre: &str,
    correo: &str,
    clave_hash: &str,
) -> sqlx::Result<i64> {
    let mut t = base.begin().await?;
    let (id, _) = insertar_empresa(&mut t, empresa, nombre, correo, clave_hash).await?;
    t.commit().await?;
    Ok(id)
}

/// Si nadie tiene cuenta todavía.
pub async fn sin_estrenar(base: &PgPool) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT NOT EXISTS (SELECT 1 FROM empresas) AND NOT EXISTS (SELECT 1 FROM usuarios)").fetch_one(base).await
}

/// La primera cuenta de una instalación: empresa y dueño. `None` si ya hay alguna, aunque se pida dos veces a la vez.
pub async fn estrenar(
    base: &PgPool,
    empresa: &str,
    nombre: &str,
    correo: &str,
    clave_hash: &str,
) -> sqlx::Result<Option<(i64, i64)>> {
    let mut t = base.begin().await?;
    // Quien llegue segundo espera aquí y ya la encuentra creada.
    sqlx::query("LOCK TABLE empresas IN SHARE ROW EXCLUSIVE MODE").execute(&mut *t).await?;
    let libre: bool = sqlx::query_scalar("SELECT NOT EXISTS (SELECT 1 FROM empresas) AND NOT EXISTS (SELECT 1 FROM usuarios)")
        .fetch_one(&mut *t)
        .await?;
    if !libre {
        return Ok(None);
    }
    let quien = insertar_empresa(&mut t, empresa, nombre, correo, clave_hash).await?;
    t.commit().await?;
    Ok(Some(quien))
}

async fn insertar_empresa(
    t: &mut sqlx::PgConnection,
    empresa: &str,
    nombre: &str,
    correo: &str,
    clave_hash: &str,
) -> sqlx::Result<(i64, i64)> {
    let id: i64 = sqlx::query_scalar("INSERT INTO empresas (nombre) VALUES ($1) RETURNING id")
        .bind(empresa)
        .fetch_one(&mut *t)
        .await?;
    let usuario = sqlx::query_scalar(
        "INSERT INTO usuarios (empresa_id, nombre, correo, clave_hash, rol) VALUES ($1, $2, $3, $4, 'dueno') RETURNING id",
    )
        .bind(id)
        .bind(nombre)
        .bind(correo)
        .bind(clave_hash)
        .fetch_one(&mut *t)
        .await?;
    Ok((id, usuario))
}
