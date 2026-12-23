//! Grupos de clientes, cada uno con su propio interruptor, y la prioridad de cada conversación. Se llaman «listas» para
//! no confundirlos con los grupos de WhatsApp. Lo elegido en un chat manda sobre su lista, y la lista sobre lo general.

use sqlx::{FromRow, PgPool};

use crate::envios;
use crate::sesiones::{Persona, Rol};

/// ignorar: Órbita no le escribe; avisar: solo anota lo que diría; responder: contesta sola; retomar: contesta y además
/// el dueño puede preparar un mensaje para los que se quedaron callados, que sale solo cuando él lo empieza.
pub const MODOS: [&str; 4] = ["ignorar", "avisar", "responder", "retomar"];
/// Listas por negocio: más no se pueden manejar a mano.
pub const MAXIMO: i64 = 50;
/// Días sin escribir para contar como dormido.
pub const DORMIDO: i32 = 7;

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Lista {
    pub id: i64,
    pub nombre: String,
    pub modo: String,
    pub miembros: i64,
    /// Llevan una semana o más sin escribir.
    pub dormidos: i64,
}

pub async fn listar(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Lista>> {
    sqlx::query_as(
        "SELECT l.id, l.nombre, l.modo, count(c.id) AS miembros,
                count(c.id) FILTER (WHERE c.ultimo_mensaje_en < now() - make_interval(days => $2)) AS dormidos
         FROM listas l LEFT JOIN conversaciones c ON c.lista_id = l.id
         WHERE l.empresa_id = $1 GROUP BY l.id ORDER BY lower(l.nombre), l.id",
    )
    .bind(empresa)
    .bind(DORMIDO)
    .fetch_all(base)
    .await
}

/// Crea una (sin `id`) o le cambia nombre y modo. Solo el dueño.
pub async fn guardar(base: &PgPool, p: &Persona, id: Option<i64>, nombre: &str, modo: &str) -> sqlx::Result<Result<i64, &'static str>> {
    let nombre = nombre.replace('\0', "");
    let nombre = nombre.trim();
    if p.rol != Rol::Dueno {
        return Ok(Err("Solo el dueño arma los grupos"));
    }
    if nombre.is_empty() || nombre.chars().count() > 60 {
        return Ok(Err("Ponle un nombre de hasta 60 letras"));
    }
    if !MODOS.contains(&modo) {
        return Ok(Err("Ese modo no existe"));
    }
    let mut t = base.begin().await?;
    let repetido: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM listas WHERE empresa_id = $1 AND lower(nombre) = lower($2) AND id IS DISTINCT FROM $3)",
    )
    .bind(p.empresa)
    .bind(nombre)
    .bind(id)
    .fetch_one(&mut *t)
    .await?;
    if repetido {
        return Ok(Err("Ya hay un grupo con ese nombre"));
    }
    let hecho: Option<i64> = match id {
        Some(id) => {
            sqlx::query_scalar("UPDATE listas SET nombre = $3, modo = $4 WHERE empresa_id = $1 AND id = $2 RETURNING id")
                .bind(p.empresa)
                .bind(id)
                .bind(nombre)
                .bind(modo)
                .fetch_optional(&mut *t)
                .await?
        }
        None => {
            let cuantas: i64 = sqlx::query_scalar("SELECT count(*) FROM listas WHERE empresa_id = $1").bind(p.empresa).fetch_one(&mut *t).await?;
            if cuantas >= MAXIMO {
                return Ok(Err("Ya son 50 grupos: junta o borra alguno"));
            }
            sqlx::query_scalar("INSERT INTO listas (empresa_id, nombre, modo) VALUES ($1, $2, $3) RETURNING id")
                .bind(p.empresa)
                .bind(nombre)
                .bind(modo)
                .fetch_optional(&mut *t)
                .await?
        }
    };
    let Some(hecho) = hecho else { return Ok(Err("Ese grupo ya no existe")) };
    if id.is_some() {
        // Cambió lo que vale para sus clientes: que las pantallas lo vean.
        avisar_miembros(&mut t, p.empresa, hecho).await?;
    }
    envios::anotar(&mut t, p.empresa, Some(p.usuario), "lista_guardada", "lista", hecho).await?;
    t.commit().await?;
    Ok(Ok(hecho))
}

async fn avisar_miembros(t: &mut sqlx::PgConnection, empresa: i64, lista: i64) -> sqlx::Result<()> {
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM conversaciones WHERE empresa_id = $1 AND lista_id = $2 LIMIT 500")
        .bind(empresa)
        .bind(lista)
        .fetch_all(&mut *t)
        .await?;
    for id in ids {
        envios::avisar(t, empresa, id).await?;
    }
    Ok(())
}

/// La borra; sus clientes vuelven a lo general (lo elegido en cada chat se queda). Solo el dueño.
pub async fn quitar(base: &PgPool, p: &Persona, id: i64) -> sqlx::Result<bool> {
    if p.rol != Rol::Dueno {
        return Ok(false);
    }
    let mut t = base.begin().await?;
    avisar_miembros(&mut t, p.empresa, id).await?;
    let n = sqlx::query("DELETE FROM listas WHERE empresa_id = $1 AND id = $2").bind(p.empresa).bind(id).execute(&mut *t).await?;
    if n.rows_affected() == 0 {
        return Ok(false);
    }
    envios::anotar(&mut t, p.empresa, Some(p.usuario), "lista_quitada", "lista", id).await?;
    t.commit().await?;
    Ok(true)
}

/// Mete conversaciones en una lista, o las saca con `None`. Solo el dueño. Devuelve cuántas cambiaron.
pub async fn asignar(base: &PgPool, p: &Persona, lista: Option<i64>, conversaciones: &[i64]) -> sqlx::Result<Result<u64, &'static str>> {
    if p.rol != Rol::Dueno {
        return Ok(Err("Solo el dueño arma los grupos"));
    }
    if conversaciones.is_empty() || conversaciones.len() > 1000 {
        return Ok(Err("Elige entre 1 y 1000 conversaciones"));
    }
    let mut t = base.begin().await?;
    if let Some(l) = lista {
        let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM listas WHERE empresa_id = $1 AND id = $2)")
            .bind(p.empresa)
            .bind(l)
            .fetch_one(&mut *t)
            .await?;
        if !existe {
            return Ok(Err("Ese grupo ya no existe"));
        }
    }
    let cambiadas: Vec<i64> = sqlx::query_scalar(
        "UPDATE conversaciones SET lista_id = $2 WHERE empresa_id = $1 AND id = ANY ($3) AND tipo = 'individual'
           AND lista_id IS DISTINCT FROM $2 RETURNING id",
    )
    .bind(p.empresa)
    .bind(lista)
    .bind(conversaciones)
    .fetch_all(&mut *t)
    .await?;
    for id in &cambiadas {
        // Si el nuevo grupo contesta, que mire otra vez su último mensaje.
        sqlx::query(
            "DELETE FROM decisiones WHERE resultado <> 'enviada' AND mensaje_id = (SELECT m.id FROM mensajes m
               WHERE m.conversacion_id = $1 AND m.tipo <> 'aviso' ORDER BY enviado_en DESC NULLS LAST, id DESC LIMIT 1)",
        )
        .bind(id)
        .execute(&mut *t)
        .await?;
        envios::anotar(&mut t, p.empresa, Some(p.usuario), if lista.is_some() { "lista_entra" } else { "lista_sale" }, "conversacion", *id).await?;
        envios::avisar(&mut t, p.empresa, *id).await?;
    }
    t.commit().await?;
    Ok(Ok(cambiadas.len() as u64))
}

/// Bandera de prioridad: 1 alta, 2 media, 3 baja, `None` sin bandera. Cualquiera que vea la conversación.
pub async fn prioridad(base: &PgPool, p: &Persona, conversacion: i64, nivel: Option<i16>) -> sqlx::Result<bool> {
    if nivel.is_some_and(|n| !(1..=3).contains(&n)) {
        return Ok(false);
    }
    let mut t = base.begin().await?;
    let n = sqlx::query(
        "UPDATE conversaciones SET prioridad = $3 WHERE empresa_id = $1 AND id = $2
           AND ($4 OR responsable_id IS NULL OR responsable_id = $5)",
    )
    .bind(p.empresa)
    .bind(conversacion)
    .bind(nivel)
    .bind(p.rol == Rol::Dueno)
    .bind(p.usuario)
    .execute(&mut *t)
    .await?;
    if n.rows_affected() == 0 {
        return Ok(false);
    }
    envios::anotar(&mut t, p.empresa, Some(p.usuario), "prioridad", "conversacion", conversacion).await?;
    envios::avisar(&mut t, p.empresa, conversacion).await?;
    t.commit().await?;
    Ok(true)
}

/// Los de una lista en modo «retomar» que llevan `dias` sin escribir y con los que se puede volver a hablar, agrupados por
/// el número por el que se habló: (conexión, conversaciones). Nunca los cerrados, descartados, ignorados ni apagados.
pub async fn dormidos(base: &PgPool, empresa: i64, lista: i64, dias: i32) -> sqlx::Result<Result<Vec<(i64, Vec<i64>)>, &'static str>> {
    let modo: Option<String> = sqlx::query_scalar("SELECT modo FROM listas WHERE empresa_id = $1 AND id = $2")
        .bind(empresa)
        .bind(lista)
        .fetch_optional(base)
        .await?;
    match modo.as_deref() {
        None => return Ok(Err("Ese grupo ya no existe")),
        Some("retomar") => {}
        Some(_) => return Ok(Err("Ese grupo no está para retomar: cámbialo a «Retomar» primero")),
    }
    let filas: Vec<(i64, Vec<i64>)> = sqlx::query_as(
        "SELECT c.conexion_id, array_agg(c.id ORDER BY c.ultimo_mensaje_en DESC)
         FROM conversaciones c JOIN conexiones x ON x.id = c.conexion_id AND x.canal = 'whatsapp'
         LEFT JOIN contactos k ON k.id = c.contacto_id
         WHERE c.empresa_id = $1 AND c.lista_id = $2 AND c.tipo = 'individual' AND c.automatico IS NOT FALSE
           AND k.ignorado IS NULL AND (k.etapa IS NULL OR k.etapa NOT IN ('vendido', 'descartado'))
           AND c.ultimo_mensaje_en < now() - make_interval(days => $3)
         GROUP BY c.conexion_id ORDER BY count(*) DESC",
    )
    .bind(empresa)
    .bind(lista)
    .bind(dias.clamp(1, 365))
    .fetch_all(base)
    .await?;
    Ok(Ok(filas))
}
