//! Entrar a WhatsApp desde la pantalla. La pantalla deja el pedido, el conector lo toma y publica el QR o el código.
//!
//! Cada pedido tiene su número de intento: uno viejo no puede escribir sobre el que lo reemplazó.

use sqlx::{FromRow, PgPool};

use crate::mensajes::CANAL_AVISOS;
use crate::sesiones::{Persona, Rol};

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Vinculacion {
    pub etapa: String,
    pub qr: Option<String>,
    pub codigo: Option<String>,
    /// Segundos que le quedan al QR y al código.
    pub qr_segundos: Option<i32>,
    pub codigo_segundos: Option<i32>,
    pub motivo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pedida {
    Hecha,
    NoExiste,
    NoCorresponde(&'static str),
}

/// Solo cifras, con el código del país.
fn limpiar(telefono: &str) -> Result<String, &'static str> {
    let t: String = telefono.chars().filter(|c| !matches!(c, ' ' | '-' | '+' | '(' | ')' | '.')).collect();
    if !(8..=15).contains(&t.len()) || !t.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Escribe el número completo, con el código del país");
    }
    // Ningún código de país empieza por cero: es un número escrito como se marca dentro del país.
    if t.starts_with('0') {
        return Err("Falta el código del país. En Ecuador, por ejemplo, 0991234567 se escribe 593991234567");
    }
    Ok(t)
}

/// Empieza de nuevo aunque hubiera otro intento a medias. Con `telefono` pide además un código.
pub async fn pedir(base: &PgPool, p: &Persona, conexion: i64, telefono: Option<&str>) -> sqlx::Result<Pedida> {
    let telefono = match telefono.map(limpiar).transpose() {
        Ok(t) => t,
        Err(m) => return Ok(Pedida::NoCorresponde(m)),
    };
    let mut t = base.begin().await?;
    let viva: Option<bool> = sqlx::query_scalar(
        "SELECT (estado = 'conectada' AND latido_en > now() - interval '45 seconds') IS TRUE FROM conexiones
         WHERE empresa_id = $1 AND id = $2 AND canal = 'whatsapp' FOR UPDATE",
    )
    .bind(p.empresa)
    .bind(conexion)
    .fetch_optional(&mut *t)
    .await?;
    match viva {
        None => return Ok(Pedida::NoExiste),
        _ if p.rol != Rol::Dueno => return Ok(Pedida::NoExiste),
        Some(true) => return Ok(Pedida::NoCorresponde("Ese WhatsApp ya está conectado")),
        Some(false) => {}
    }
    sqlx::query("DELETE FROM vinculaciones WHERE conexion_id = $1").bind(conexion).execute(&mut *t).await?;
    sqlx::query("INSERT INTO vinculaciones (conexion_id, empresa_id, telefono) VALUES ($1, $2, $3)")
        .bind(conexion)
        .bind(p.empresa)
        .bind(telefono)
        .execute(&mut *t)
        .await?;
    sqlx::query(
        "INSERT INTO auditoria (empresa_id, usuario_id, accion, entidad, entidad_id) VALUES ($1, $2, 'vincular', 'conexion', $3)",
    )
    .bind(p.empresa)
    .bind(p.usuario)
    .bind(conexion)
    .execute(&mut *t)
    .await?;
    t.commit().await?;
    Ok(Pedida::Hecha)
}

/// Solo el dueño: quien tenga el QR entra en su WhatsApp.
pub async fn ver(base: &PgPool, p: &Persona, conexion: i64) -> sqlx::Result<Option<Vinculacion>> {
    if p.rol != Rol::Dueno {
        return Ok(None);
    }
    sqlx::query_as(
        "SELECT etapa, CASE WHEN qr_vence > now() THEN qr END AS qr, CASE WHEN codigo_vence > now() THEN codigo END AS codigo,
                greatest(0, extract(epoch FROM qr_vence - now()))::int AS qr_segundos,
                greatest(0, extract(epoch FROM codigo_vence - now()))::int AS codigo_segundos, motivo
         FROM vinculaciones WHERE empresa_id = $1 AND conexion_id = $2",
    )
    .bind(p.empresa)
    .bind(conexion)
    .fetch_optional(base)
    .await
}

/// Quita el pedido; el conector se entera y deja de esperar.
pub async fn cancelar(base: &PgPool, p: &Persona, conexion: i64) -> sqlx::Result<()> {
    if p.rol == Rol::Dueno {
        sqlx::query("DELETE FROM vinculaciones WHERE empresa_id = $1 AND conexion_id = $2")
            .bind(p.empresa)
            .bind(conexion)
            .execute(base)
            .await?;
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Intento {
    pub intento: i64,
    pub telefono: Option<String>,
}

/// Lo llama el conector. Un pedido se toma una sola vez.
pub async fn tomar(base: &PgPool, conexion: i64) -> sqlx::Result<Option<Intento>> {
    sqlx::query_as(
        "UPDATE vinculaciones SET etapa = 'en_curso' WHERE conexion_id = $1 AND etapa = 'pedida' RETURNING intento, telefono",
    )
    .bind(conexion)
    .fetch_optional(base)
    .await
}

/// `false` si la persona lo canceló o pidió otro.
pub async fn sigue(base: &PgPool, intento: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM vinculaciones WHERE intento = $1 AND etapa = 'en_curso')")
        .bind(intento)
        .fetch_one(base)
        .await
}

pub enum Clave<'a> {
    Qr(&'a str),
    Codigo(&'a str),
}

pub async fn publicar(base: &PgPool, intento: i64, clave: Clave<'_>, segundos: u64) -> sqlx::Result<()> {
    let (orden, valor) = match clave {
        Clave::Qr(q) => (
            "UPDATE vinculaciones SET qr = $2, qr_vence = now() + $3 * interval '1 second' WHERE intento = $1 AND etapa = 'en_curso'",
            q,
        ),
        Clave::Codigo(c) => (
            "UPDATE vinculaciones SET codigo = $2, codigo_vence = now() + $3 * interval '1 second' WHERE intento = $1 AND etapa = 'en_curso'",
            c,
        ),
    };
    sqlx::query(orden).bind(intento).bind(valor).bind(segundos.min(3600) as i64).execute(base).await.map(|_| ())
}

/// `Err` lleva el motivo para la persona. Borra los códigos en los dos casos.
pub async fn terminar(base: &PgPool, intento: i64, resultado: Result<(), &str>) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE vinculaciones SET etapa = CASE WHEN $2::text IS NULL THEN 'vinculada' ELSE 'fallida' END, motivo = $2,
                qr = NULL, qr_vence = NULL, codigo = NULL, codigo_vence = NULL, telefono = NULL
         WHERE intento = $1 AND etapa = 'en_curso'",
    )
    .bind(intento)
    .bind(resultado.err())
    .execute(base)
    .await
    .map(|_| ())
}

/// El conector se apagó con intentos a medias: nadie los va a terminar.
pub async fn abandonar(base: &PgPool) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE vinculaciones SET etapa = 'fallida', motivo = 'Órbita se reinició a medio camino. Empieza otra vez',
                qr = NULL, qr_vence = NULL, codigo = NULL, codigo_vence = NULL, telefono = NULL WHERE etapa = 'en_curso'",
    )
    .execute(base)
    .await
    .map(|_| ())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cuenta {
    Suya,
    /// Esta conexión ya es de otro número: mezclaría los clientes de los dos.
    OtroNumero,
    /// Otra conexión de la empresa ya usa ese número: cada cliente saldría dos veces.
    YaEnOtra,
}

/// Ata la conexión a su número la primera vez y lo comprueba las siguientes.
pub async fn comprobar_cuenta(base: &PgPool, conexion: i64, numero: &str) -> sqlx::Result<Cuenta> {
    let r: sqlx::Result<Option<String>> =
        sqlx::query_scalar("UPDATE conexiones SET cuenta = coalesce(cuenta, $2) WHERE id = $1 RETURNING cuenta")
            .bind(conexion)
            .bind(numero)
            .fetch_optional(base)
            .await;
    match r {
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Ok(Cuenta::YaEnOtra),
        Err(e) => Err(e),
        Ok(c) if c.as_deref() == Some(numero) => Ok(Cuenta::Suya),
        Ok(_) => Ok(Cuenta::OtroNumero),
    }
}

pub async fn crear_conexion(base: &PgPool, p: &Persona, nombre: &str) -> sqlx::Result<Result<i64, &'static str>> {
    let nombre = nombre.replace('\0', "");
    let nombre = nombre.trim();
    if nombre.is_empty() || nombre.chars().count() > 60 {
        return Ok(Err("Ponle un nombre de hasta 60 letras"));
    }
    let mut t = base.begin().await?;
    sqlx::query("SELECT 1 FROM empresas WHERE id = $1 FOR UPDATE").bind(p.empresa).execute(&mut *t).await?;
    let n: i64 =
        sqlx::query_scalar("SELECT count(*) FROM conexiones WHERE empresa_id = $1").bind(p.empresa).fetch_one(&mut *t).await?;
    if n >= 20 {
        return Ok(Err("Ya hay 20 números"));
    }
    let id = sqlx::query_scalar(
        "INSERT INTO conexiones (empresa_id, canal, nombre, motivo) VALUES ($1, 'whatsapp', $2, 'Falta entrar con el teléfono') RETURNING id",
    )
    .bind(p.empresa)
    .bind(nombre)
    .fetch_one(&mut *t)
    .await?;
    sqlx::query("SELECT pg_notify($1, $2)").bind(CANAL_AVISOS).bind(format!("{}:conexion", p.empresa)).execute(&mut *t).await?;
    t.commit().await?;
    Ok(Ok(id))
}

/// Solo si nunca se llegó a usar: una con conversaciones no se quita desde aquí.
pub async fn quitar_conexion(base: &PgPool, p: &Persona, conexion: i64) -> sqlx::Result<bool> {
    let n = sqlx::query(
        "WITH q AS (DELETE FROM conexiones x WHERE empresa_id = $1 AND id = $2 AND cuenta IS NULL
                    AND NOT EXISTS (SELECT 1 FROM conversaciones c WHERE c.conexion_id = x.id) RETURNING empresa_id)
         SELECT pg_notify($3, empresa_id || ':conexion') FROM q",
    )
    .bind(p.empresa)
    .bind(conexion)
    .bind(CANAL_AVISOS)
    .execute(base)
    .await?;
    Ok(n.rows_affected() == 1)
}

#[cfg(test)]
mod pruebas {
    use super::limpiar;

    #[test]
    fn el_telefono_exige_el_codigo_del_pais() {
        assert_eq!(limpiar("+593 99-123 (4567)").unwrap(), "593991234567");
        assert!(limpiar("0991234567").unwrap_err().contains("código del país"));
        for malo in ["", "123", "59399123456789012", "5939912a4567", "５９３９９１２３４５６７"] {
            assert!(limpiar(malo).is_err(), "{malo}");
        }
    }
}
