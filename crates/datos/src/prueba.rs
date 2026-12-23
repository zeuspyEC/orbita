//! El chat de prueba del dueño: lo único a lo que se le puede mandar un ensayo.

use sqlx::PgPool;

use crate::envios::{self, Archivo};
use crate::sesiones::{Persona, Rol};

/// Marca este chat y desmarca el anterior. `false`: no existe o quien lo pide no es el dueño.
pub async fn marcar(base: &PgPool, p: &Persona, conversacion: i64, es: bool) -> sqlx::Result<bool> {
    if p.rol != Rol::Dueno {
        return Ok(false);
    }
    let mut t = base.begin().await?;
    sqlx::query("UPDATE conversaciones SET de_prueba = false WHERE empresa_id = $1 AND de_prueba").bind(p.empresa).execute(&mut *t).await?;
    let n = sqlx::query("UPDATE conversaciones SET de_prueba = $3 WHERE empresa_id = $1 AND id = $2 AND tipo = 'individual'")
        .bind(p.empresa)
        .bind(conversacion)
        .bind(es)
        .execute(&mut *t)
        .await?
        .rows_affected();
    if n == 0 {
        return Ok(false);
    }
    envios::anotar(&mut t, p.empresa, Some(p.usuario), if es { "chat_de_prueba" } else { "sin_chat_de_prueba" }, "conversacion", conversacion).await?;
    t.commit().await?;
    Ok(true)
}

/// Su número y a quién se le escribe.
pub async fn cual(base: &PgPool, empresa: i64) -> sqlx::Result<Option<(i64, Option<String>)>> {
    sqlx::query_as(
        "SELECT c.id, coalesce(k.nombre, c.nombre) FROM conversaciones c LEFT JOIN contactos k ON k.id = c.contacto_id
         WHERE c.empresa_id = $1 AND c.de_prueba",
    )
    .bind(empresa)
    .fetch_optional(base)
    .await
}

/// Deja en la cola de lo automático, con su mismo ritmo, lo que recibiría un cliente.
pub async fn mandar(base: &PgPool, p: &Persona, piezas: &[(String, Option<Archivo>)], ids: &[String]) -> sqlx::Result<Result<(), &'static str>> {
    if p.rol != Rol::Dueno {
        return Ok(Err("Solo el dueño puede probar en su teléfono"));
    }
    let mut t = base.begin().await?;
    let fila: Option<(i64, i64, bool, bool, bool)> = sqlx::query_as(
        "SELECT c.id, c.conexion_id, x.envia, coalesce(modo_chat(c.automatico, c.lista_id, f.modo) = 'respondiendo', false),
                EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = c.id AND m.propio AND m.estado_entrega = 'pendiente')
         FROM conversaciones c JOIN conexiones x ON x.id = c.conexion_id LEFT JOIN flujos f ON f.empresa_id = c.empresa_id
         WHERE c.empresa_id = $1 AND c.de_prueba FOR UPDATE OF c",
    )
    .bind(p.empresa)
    .fetch_optional(&mut *t)
    .await?;
    let Some((conversacion, conexion, envia, sola, ocupado)) = fila else { return Ok(Err("Primero marca cuál es tu chat de prueba")) };
    if !envia {
        return Ok(Err("Responder desde Órbita está apagado para este número"));
    }
    if !sola {
        return Ok(Err("Enciende las respuestas automáticas en tu chat de prueba"));
    }
    if ocupado {
        return Ok(Err("Todavía se está mandando la prueba anterior"));
    }
    for ((texto, archivo), id) in piezas.iter().zip(ids) {
        envios::poner(&mut t, p.empresa, conversacion, conexion, id, texto, None, archivo.as_ref()).await?;
    }
    envios::avisar(&mut t, p.empresa, conversacion).await?;
    t.commit().await?;
    Ok(Ok(()))
}
