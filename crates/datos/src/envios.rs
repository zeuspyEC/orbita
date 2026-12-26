//! Única puerta de salida (W-07). Solo sale lo que una persona pidió enviar o lo que manda una regla que encendió.
//!
//! Cada mensaje lleva desde el principio el identificador con que viaja: repetirlo tras un corte no le
//! llega dos veces al cliente. Figura como enviado cuando el canal lo confirma, no antes.

use std::time::Duration;

use sqlx::{PgConnection, PgPool};

use crate::mensajes::CANAL_AVISOS;
use crate::sesiones::{Persona, Rol};
use crate::tareas::{self, Final, Tarea};
use crate::atencion;

/// Se pide al servidor que consulte el catálogo ahora mismo.
pub const CANAL_CATALOGO: &str = "orbita_catalogo";

/// Canal de PostgreSQL que despierta al conector. Lleva el número de la conexión.
pub const CANAL_ENVIOS: &str = "orbita_envios";
/// Lo que admite un mensaje de WhatsApp es más; esto evita pegar un documento entero sin querer.
pub const MAXIMO: usize = 4096;
/// Por conexión. Nadie escribe más rápido a mano.
const POR_MINUTO: i64 = 20;
/// Pasado este tiempo la charla pudo cambiar: no sale sin que la persona lo pida otra vez.
const CADUCA: &str = "10 minutes";
/// Lo automático va de uno en uno y despacio: puede haber fila.
const CADUCA_SOLO: &str = "30 minutes";
const INTENTOS: i32 = 3;
/// Lo que se espera la confirmación del canal antes de dar el intento por perdido.
const PLAZO: Duration = Duration::from_secs(240);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Respuesta {
    /// En la cola. Repetir el mismo pedido devuelve el mismo mensaje.
    EnCola(i64),
    /// No existe, o esa persona no la puede ver: no se distingue.
    NoExiste,
    NoCorresponde(&'static str),
}

/// Un archivo que ya está en la carpeta de adjuntos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Archivo {
    pub ruta: String,
    pub mime: &'static str,
    pub nombre: String,
    pub bytes: i64,
    pub sha256: Vec<u8>,
    /// Ancho y alto, si es una foto.
    pub medida: Option<(i32, i32)>,
}

/// Dos colas por número: lo automático va despacio y lo que alguien escribió no tiene que esperarlo.
fn tipo(conexion: i64, solo: bool) -> String {
    format!("{}:{conexion}", if solo { "enviar_solo" } else { "enviar" })
}

/// `id` es el identificador con que viajará: el mismo pedido debe traer el mismo.
pub async fn responder(
    base: &PgPool,
    p: &Persona,
    conversacion: i64,
    id: &str,
    texto: &str,
    archivo: Option<&Archivo>,
) -> sqlx::Result<Respuesta> {
    let texto = texto.trim();
    if (texto.is_empty() && archivo.is_none()) || texto.contains('\0') {
        return Ok(Respuesta::NoCorresponde("Escribe un mensaje"));
    }
    if texto.chars().count() > MAXIMO {
        return Ok(Respuesta::NoCorresponde("El mensaje es demasiado largo"));
    }
    let mut t = base.begin().await?;
    let fila: Option<(String, String, Option<i64>, i64, bool, bool)> = sqlx::query_as(
        "SELECT c.tipo, c.estado, c.responsable_id, c.conexion_id, x.envia AND x.canal = 'whatsapp',
                EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = c.id AND NOT m.propio AND m.tipo <> 'aviso')
                -- El chat con uno mismo: ahí todo es propio, y escribirse no molesta a nadie.
                OR coalesce(c.id_externo = x.cuenta || '@s.whatsapp.net', false)
                OR EXISTS (SELECT 1 FROM identidades i WHERE i.empresa_id = c.empresa_id AND i.contacto_id = c.contacto_id
                           AND i.canal = 'whatsapp' AND i.tipo = 'telefono' AND i.valor = x.cuenta)
                -- Lo registró el dueño en «Iniciar conversaciones»: puede escribirle él primero, con sus palabras (dueño, 25-dic).
                OR ($3 AND EXISTS (SELECT 1 FROM campana_destinos d WHERE d.empresa_id = c.empresa_id AND d.conversacion_id = c.id))
         FROM conversaciones c JOIN conexiones x ON x.empresa_id = c.empresa_id AND x.id = c.conexion_id
         WHERE c.empresa_id = $1 AND c.id = $2 FOR UPDATE OF c",
    )
    .bind(p.empresa)
    .bind(conversacion)
    .bind(p.rol == Rol::Dueno)
    .fetch_optional(&mut *t)
    .await?;
    let Some((clase, estado, responsable, conexion, envia, escribio)) = fila else { return Ok(Respuesta::NoExiste) };
    if p.rol != Rol::Dueno && responsable.is_some_and(|r| r != p.usuario) {
        return Ok(Respuesta::NoExiste);
    }
    let repetido: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM mensajes WHERE conversacion_id = $1 AND id_externo = $2 AND propio AND autor_externo = ''",
    )
    .bind(conversacion)
    .bind(id)
    .fetch_optional(&mut *t)
    .await?;
    if let Some(m) = repetido {
        return Ok(Respuesta::EnCola(m));
    }
    let impide = if clase != "individual" {
        Some("Desde aquí todavía no se responde en grupos")
    } else if !envia {
        Some("Responder desde Órbita está apagado para este número")
    } else if !escribio {
        Some("Este cliente todavía no te ha escrito")
    } else if escritos_ahora(&mut t, p.empresa, conexion).await? >= POR_MINUTO {
        Some("Van muchos mensajes seguidos. Espera un minuto")
    } else {
        None
    };
    if let Some(m) = impide {
        return Ok(Respuesta::NoCorresponde(m));
    }

    let mensaje = poner(&mut t, p.empresa, conversacion, conexion, id, texto, Some(p.usuario), archivo).await?;
    // Lo que Órbita le tenía preparado ya no sale: serían dos presentaciones.
    sqlx::query("UPDATE campana_destinos SET estado = 'omitido', motivo = 'Le escribiste tú', hecho_en = now() WHERE conversacion_id = $1 AND estado = 'espera'")
        .bind(conversacion)
        .execute(&mut *t)
        .await?;
    // Quien contesta la está atendiendo.
    if estado != "atendiendo" {
        sqlx::query("UPDATE conversaciones SET estado = 'atendiendo', responsable_id = $2 WHERE id = $1")
            .bind(conversacion)
            .bind(p.usuario)
            .execute(&mut *t)
            .await?;
        atencion::anotar(&mut t, p.empresa, Some(p.usuario), conversacion, "tomar", &estado, responsable).await?;
    }
    avisar(&mut t, p.empresa, conversacion).await?;
    t.commit().await?;
    Ok(Respuesta::EnCola(mensaje))
}

/// Lo escribe y lo deja en la cola. Sin `usuario` es automático. Quien llama ya comprobó que puede salir.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn poner(
    t: &mut PgConnection,
    empresa: i64,
    conversacion: i64,
    conexion: i64,
    id: &str,
    texto: &str,
    usuario: Option<i64>,
    archivo: Option<&Archivo>,
) -> sqlx::Result<i64> {
    let clase = archivo.map_or("texto", |a| match a.mime.split('/').next() {
        _ if a.mime == crate::punto::MIME => "ubicacion",
        Some("image") => "imagen",
        Some("audio") => "audio",
        Some("video") => "video",
        _ => "documento",
    });
    // Si el reloj de esta PC va algo atrasado, la respuesta quedaría antes que la pregunta.
    let mensaje: i64 = sqlx::query_scalar(
        "INSERT INTO mensajes (empresa_id, conversacion_id, id_externo, propio, origen, tipo, texto, enviado_en,
                               estado_entrega, enviado_por, automatico)
         VALUES ($1, $2, $3, true, 'en_vivo', $4, nullif($5, ''),
                 greatest(now(), (SELECT max(enviado_en) FROM mensajes WHERE conversacion_id = $2 AND enviado_en < now() + interval '1 hour')), 'pendiente', $6, $6 IS NULL) RETURNING id",
    )
    .bind(empresa)
    .bind(conversacion)
    .bind(id)
    .bind(clase)
    .bind(texto)
    .bind(usuario)
    .fetch_one(&mut *t)
    .await?;
    if let Some(a) = archivo {
        sqlx::query(
            "INSERT INTO archivos (empresa_id, mensaje_id, mime, nombre, bytes, sha256, ruta, estado, ancho, alto)
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'disponible', $8, $9)",
        )
        .bind(empresa)
        .bind(mensaje)
        .bind(a.mime)
        .bind(&a.nombre)
        .bind(a.bytes)
        .bind(&a.sha256)
        .bind(&a.ruta)
        .bind(a.medida.map(|m| m.0))
        .bind(a.medida.map(|m| m.1))
        .execute(&mut *t)
        .await?;
    }
    tareas::encolar(&mut *t, empresa, &tipo(conexion, usuario.is_none()), &mensaje.to_string(), 0, INTENTOS).await?;
    sqlx::query("UPDATE conversaciones SET ultimo_mensaje_en = greatest(ultimo_mensaje_en, now()) WHERE id = $1")
        .bind(conversacion)
        .execute(&mut *t)
        .await?;
    let accion = if usuario.is_some() { "responder" } else { "responder_solo" };
    anotar(t, empresa, usuario, accion, "mensaje", mensaje).await?;
    despertar(t, conexion).await?;
    Ok(mensaje)
}

/// Solo lo que escriben las personas: una tanda de fotos de Órbita no puede impedirle al dueño contestar.
async fn escritos_ahora(t: &mut PgConnection, empresa: i64, conexion: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT count(*) FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id
         WHERE m.empresa_id = $1 AND c.conexion_id = $2 AND m.enviado_por IS NOT NULL
           AND m.recibido_en > now() - interval '1 minute'",
    )
    .bind(empresa)
    .bind(conexion)
    .fetch_one(t)
    .await
}

/// Vuelve a poner en la cola uno que no salió. Conserva su identificador.
pub async fn reintentar(base: &PgPool, p: &Persona, mensaje: i64) -> sqlx::Result<Respuesta> {
    let mut t = base.begin().await?;
    let fila: Option<(i64, i64, bool)> = sqlx::query_as(
        "SELECT c.id, c.conexion_id, x.envia
         FROM mensajes m JOIN conversaciones c ON c.empresa_id = m.empresa_id AND c.id = m.conversacion_id
         JOIN conexiones x ON x.empresa_id = c.empresa_id AND x.id = c.conexion_id
         WHERE m.empresa_id = $1 AND m.id = $2 AND (m.enviado_por IS NOT NULL OR m.automatico)
           AND ($3 OR c.responsable_id IS NULL OR c.responsable_id = $4) FOR UPDATE OF c, m",
    )
    .bind(p.empresa)
    .bind(mensaje)
    .bind(p.rol == Rol::Dueno)
    .bind(p.usuario)
    .fetch_optional(&mut *t)
    .await?;
    let Some((conversacion, conexion, envia)) = fila else { return Ok(Respuesta::NoExiste) };
    if !envia {
        return Ok(Respuesta::NoCorresponde("Responder desde Órbita está apagado para este número"));
    }
    let r = sqlx::query(
        "UPDATE mensajes SET estado_entrega = 'pendiente', motivo_fallo = NULL, enviado_en = now()
         WHERE id = $1 AND estado_entrega = 'fallido'",
    )
    .bind(mensaje)
    .execute(&mut *t)
    .await?;
    // Dos pulsaciones seguidas: la segunda ya lo encuentra en la cola.
    if r.rows_affected() == 1 {
        sqlx::query(
            "UPDATE tareas SET tipo = $2, estado = 'pendiente', motivo = NULL, terminada_en = NULL, vence_en = NULL,
                    disponible_en = now(), max_intentos = intentos + $4
             WHERE empresa_id = $1 AND tipo IN ($2, $5) AND clave = $3",
        )
        .bind(p.empresa)
        .bind(tipo(conexion, false))
        .bind(mensaje.to_string())
        .bind(INTENTOS)
        .bind(tipo(conexion, true))
        .execute(&mut *t)
        .await?;
        sqlx::query("UPDATE conversaciones SET ultimo_mensaje_en = greatest(ultimo_mensaje_en, now()) WHERE id = $1")
            .bind(conversacion)
            .execute(&mut *t)
            .await?;
        anotar(&mut t, p.empresa, Some(p.usuario), "reintentar", "mensaje", mensaje).await?;
        avisar(&mut t, p.empresa, conversacion).await?;
        despertar(&mut t, conexion).await?;
    }
    t.commit().await?;
    Ok(Respuesta::EnCola(mensaje))
}

/// Enciende o apaga responder por un número. Al apagar, lo que aún no salió ya no sale.
pub async fn permitir(base: &PgPool, p: &Persona, conexion: i64, si: bool) -> sqlx::Result<bool> {
    if p.rol != Rol::Dueno {
        return Ok(false);
    }
    let mut t = base.begin().await?;
    let r = sqlx::query("UPDATE conexiones SET envia = $3 WHERE empresa_id = $1 AND id = $2 AND canal = 'whatsapp'")
        .bind(p.empresa)
        .bind(conexion)
        .bind(si)
        .execute(&mut *t)
        .await?;
    if r.rows_affected() == 0 {
        return Ok(false);
    }
    let accion = if si { "permitir_responder" } else { "impedir_responder" };
    anotar(&mut t, p.empresa, Some(p.usuario), accion, "conexion", conexion).await?;
    sqlx::query("SELECT pg_notify($1, $2 || ':conexion')")
        .bind(CANAL_AVISOS)
        .bind(p.empresa.to_string())
        .execute(&mut *t)
        .await?;
    despertar(&mut t, conexion).await?;
    t.commit().await?;
    Ok(true)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envio {
    pub mensaje: i64,
    pub chat: String,
    pub id: String,
    pub texto: String,
    pub archivo: Option<Adjunto>,
    /// El mensaje del cliente al que contesta: su identificador y lo que decía.
    pub cita: Option<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adjunto {
    /// Dentro de la carpeta de adjuntos.
    pub ruta: String,
    pub mime: String,
    pub nombre: String,
    pub medida: Option<(i32, i32)>,
}

/// Por qué no salió un intento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tropiezo {
    /// El canal lo rechazó: repetir daría lo mismo.
    Rechazado(String),
    /// Puede salir en otro intento.
    Pasajero(String),
}

/// Saca el siguiente de la cola y lo entrega a `emitir`, que debe esperar la confirmación del canal.
/// `solo`: de la cola de lo automático. `false` si no había nada por hacer.
pub async fn despachar<F>(base: &PgPool, conexion: i64, solo: bool, emitir: impl FnOnce(Envio) -> F) -> sqlx::Result<bool>
where
    F: Future<Output = Result<(), Tropiezo>>,
{
    tareas::recuperar_vencidas(base).await?;
    rendirse(base, conexion, solo).await?;
    let Some(tarea) = tareas::tomar(base, &tipo(conexion, solo), PLAZO).await? else { return Ok(false) };
    let mensaje: i64 = tarea.clave.parse().map_err(|_| sqlx::Error::Protocol("clave de envío no válida".into()))?;
    type Fila = (String, String, String, bool, bool, Option<String>, Option<String>, Option<String>, Option<i32>, Option<i32>);
    let fila: Option<Fila> = sqlx::query_as(
        "SELECT c.id_externo, m.id_externo, coalesce(m.texto, ''), x.envia, m.enviado_en < now() - $3::interval,
                a.ruta, a.mime, a.nombre, a.ancho, a.alto
         FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id JOIN conexiones x ON x.id = c.conexion_id
              LEFT JOIN archivos a ON a.mensaje_id = m.id
         WHERE m.empresa_id = $1 AND m.id = $2 AND m.estado_entrega = 'pendiente' AND m.eliminado_en IS NULL",
    )
    .bind(tarea.empresa_id)
    .bind(mensaje)
    .bind(if solo { CADUCA_SOLO } else { CADUCA })
    .fetch_optional(base)
    .await?;
    let Some((chat, id, texto, envia, viejo, ruta, mime, nombre, ancho, alto)) = fila else {
        // La confirmación llegó tarde, pero llegó: ya está enviado.
        tareas::terminar(base, &tarea, &Final::Completada).await?;
        return Ok(true);
    };
    if !envia || viejo {
        let m = if viejo { "Pasó demasiado tiempo sin poder enviarlo" } else { "Se apagó responder desde Órbita" };
        fallar(base, &tarea, mensaje, m).await?;
        return Ok(true);
    }
    let archivo = ruta.map(|ruta| Adjunto {
        ruta,
        mime: mime.unwrap_or_default(),
        nombre: nombre.unwrap_or_default(),
        medida: ancho.zip(alto),
    });
    let cita: Option<(String, String)> = sqlx::query_as(
        "SELECT q.id_externo, coalesce(q.texto, '') FROM mensajes m JOIN mensajes q ON q.conversacion_id = m.conversacion_id AND q.id_externo = m.cita_a AND NOT q.propio
         WHERE m.id = $1 LIMIT 1",
    )
    .bind(mensaje)
    .fetch_optional(base)
    .await?;
    match emitir(Envio { mensaje, chat, id, texto, archivo, cita }).await {
        Ok(()) => confirmar(base, &tarea, mensaje).await?,
        Err(Tropiezo::Rechazado(m)) => fallar(base, &tarea, mensaje, &m).await?,
        Err(Tropiezo::Pasajero(m)) => {
            if !tareas::devolver(base, &tarea, &m, Duration::from_secs(5)).await? {
                fallar(base, &tarea, mensaje, &m).await?;
            }
        }
    }
    Ok(true)
}

/// Mientras se «escribía» uno automático pudo pasar algo. Lo que impide mandarlo ahora, si hay algo.
pub async fn impide(base: &PgPool, mensaje: i64) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar(
        "SELECT CASE
           WHEN k.estado = 'pausada' THEN 'No salió: se pausó el envío a varios'
           WHEN EXISTS (SELECT 1 FROM contactos o WHERE o.id = c.contacto_id AND o.ignorado IS NOT NULL
                        -- Lo que Órbita le dijo justo antes de apartarlo sí sale: si no, se quedaba sin saber que no hay crédito.
                        AND NOT (o.ignorado = 'solo_credito' AND o.ignorado_en BETWEEN m.recibido_en AND m.recibido_en + interval '1 minute')) THEN 'No salió: ignoras a este cliente'
           WHEN NOT x.envia OR (k.id IS NULL AND NOT coalesce(modo_chat(c.automatico, c.lista_id, f.modo) = 'respondiendo', false)) THEN 'No salió: se apagaron las respuestas automáticas'
           WHEN EXISTS (SELECT 1 FROM mensajes p WHERE p.conversacion_id = c.id AND p.propio AND NOT p.automatico
                        AND p.tipo <> 'aviso' AND NOT (p.tipo = 'texto' AND en_blanco(p.texto)) AND p.recibido_en > m.recibido_en) THEN 'No salió: contestaste tú antes'
         END FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id JOIN conexiones x ON x.id = c.conexion_id
         LEFT JOIN flujos f ON f.empresa_id = c.empresa_id
         LEFT JOIN campana_destinos d ON d.conversacion_id = c.id AND m.id = ANY (d.mensajes) LEFT JOIN campanas k ON k.id = d.campana_id
         WHERE m.id = $1",
    )
    .bind(mensaje)
    .fetch_one(base)
    .await
}

/// Qué vehículos ofrece ese mensaje: se confirman al mandarlo.
pub(crate) async fn ofrece(t: &mut PgConnection, mensaje: i64, que: Option<&(Vec<i64>, String)>) -> sqlx::Result<()> {
    let Some((vehiculos, si_cae)) = que.filter(|q| !q.0.is_empty()) else { return Ok(()) };
    sqlx::query("UPDATE mensajes SET ofrece = $2, si_cae = nullif($3, '') WHERE id = $1").bind(mensaje).bind(vehiculos).bind(si_cae).execute(t).await.map(|_| ())
}

/// Lo último que se mira antes de mandar algo automático: que el catálogo siga diciendo que ese vehículo está disponible, y que nada lo impida.
/// Devuelve por qué no sale. Si es por el vehículo, en su lugar queda en la cola «déjeme confirmarle» y el dueño recibe el aviso: nadie se queda sin respuesta.
pub async fn antes_de_mandar(base: &PgPool, mensaje: i64) -> sqlx::Result<Option<String>> {
    let caidos = que_ya_no_estan(base, mensaje).await?;
    // Va después: mientras se confirmaba pudo contestar el dueño.
    if let Some(m) = impide(base, mensaje).await? {
        return Ok(Some(m));
    }
    if caidos.is_empty() {
        return Ok(None);
    }
    en_su_lugar(base, mensaje, &caidos).await?;
    Ok(Some(format!("No salió: no es seguro que siga disponible ({})", caidos.iter().map(|c| c.1.as_str()).collect::<Vec<_>>().join(", "))))
}

/// Cuánto vale lo último que dijo el catálogo cuando ahora no contesta. Pasado eso, ya no se afirma que un vehículo está.
const CREIBLE: &str = "10 minutes";

/// De los que ofrece ese mensaje, los que no se puede asegurar que sigan: `(vehículo, nombre)`.
async fn que_ya_no_estan(base: &PgPool, mensaje: i64) -> sqlx::Result<Vec<(i64, String)>> {
    let dato: Option<(i64, i64, Vec<i64>, i32, bool, f64)> = sqlx::query_as(
        "SELECT m.empresa_id, m.conversacion_id, m.ofrece, coalesce(f.comprobacion, 5), k.id IS NOT NULL, extract(epoch FROM clock_timestamp())::float8 FROM mensajes m
         LEFT JOIN flujos f ON f.empresa_id = m.empresa_id LEFT JOIN catalogos k ON k.empresa_id = m.empresa_id WHERE m.id = $1 AND m.ofrece IS NOT NULL",
    )
    .bind(mensaje)
    .fetch_optional(base)
    .await?;
    let Some((empresa, conversacion, ids, segundos, conectado, desde)) = dato else { return Ok(vec![]) };
    if conectado {
        // El servidor lo consulta en este momento; aquí se espera a que lo diga.
        sqlx::query("SELECT pg_notify($1, $2)").bind(CANAL_CATALOGO).bind(empresa.to_string()).execute(base).await?;
        let limite = std::time::Instant::now() + Duration::from_secs(segundos.max(1) as u64);
        while std::time::Instant::now() < limite {
            let ya: Option<Option<bool>> =
                sqlx::query_scalar("SELECT extract(epoch FROM comprobado_en)::float8 >= $2 FROM catalogos WHERE empresa_id = $1").bind(empresa).bind(desde).fetch_optional(base).await?;
            if ya.flatten() == Some(true) {
                break;
            }
            sqlx::query("SELECT pg_sleep(0.1)").execute(base).await?;
        }
    }
    crate::catalogo::no_seguros(base, empresa, conversacion, &ids, CREIBLE).await
}

/// Ni ese mensaje ni los que venían detrás hablando del mismo vehículo: va uno solo que dice que se confirma.
async fn en_su_lugar(base: &PgPool, mensaje: i64, caidos: &[(i64, String)]) -> sqlx::Result<()> {
    let ids: Vec<i64> = caidos.iter().map(|c| c.0).collect();
    let nombres = caidos.iter().map(|c| c.1.as_str()).collect::<Vec<_>>().join(", ");
    let mut t = base.begin().await?;
    let (empresa, conversacion, conexion, si_cae): (i64, i64, i64, Option<String>) = sqlx::query_as(
        "SELECT m.empresa_id, m.conversacion_id, c.conexion_id, m.si_cae FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id WHERE m.id = $1 FOR UPDATE OF c",
    )
    .bind(mensaje)
    .fetch_one(&mut *t)
    .await?;
    let motivo = format!("No salió: no es seguro que siga disponible ({nombres})");
    let otros: Vec<i64> = sqlx::query_scalar(
        "UPDATE mensajes SET estado_entrega = 'fallido', motivo_fallo = $4 WHERE conversacion_id = $1 AND id > $2 AND automatico AND estado_entrega = 'pendiente' AND ofrece && $3 RETURNING id",
    )
    .bind(conversacion)
    .bind(mensaje)
    .bind(&ids)
    .bind(&motivo)
    .fetch_all(&mut *t)
    .await?;
    let claves: Vec<String> = otros.iter().map(ToString::to_string).collect();
    sqlx::query("UPDATE tareas SET estado = 'fallida', terminada_en = now() WHERE tipo = $1 AND clave = ANY ($2)").bind(tipo(conexion, true)).bind(&claves).execute(&mut *t).await?;
    let que = format!("Confírmale si sigue disponible: {nombres}. Iba a ofrecérselo y el catálogo ya no lo asegura");
    // Si se cortó justo después de ponerlo y se vuelve a intentar, ya está: no va dos veces.
    let id = format!("3EB0{mensaje:016X}CA");
    let ya: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mensajes WHERE conversacion_id = $1 AND id_externo = $2)").bind(conversacion).bind(&id).fetch_one(&mut *t).await?;
    if let Some(texto) = si_cae.filter(|_| !ya) {
        poner(&mut t, empresa, conversacion, conexion, &id, &texto, None, None).await?;
    }
    sqlx::query("UPDATE conversaciones SET ayuda = $2, ayuda_en = now() WHERE id = $1").bind(conversacion).bind(&que).execute(&mut *t).await?;
    let suyo: Option<i64> = sqlx::query_scalar("SELECT id FROM mensajes WHERE conversacion_id = $1 AND NOT propio AND tipo <> 'aviso' ORDER BY enviado_en DESC NULLS LAST, id DESC LIMIT 1")
        .bind(conversacion)
        .fetch_optional(&mut *t)
        .await?;
    if let Some(m) = suyo {
        crate::avisos::anotar(&mut t, empresa, conversacion, m, 3, &que, true).await?;
    }
    avisar(&mut t, empresa, conversacion).await?;
    t.commit().await
}

async fn confirmar(base: &PgPool, tarea: &Tarea, mensaje: i64) -> sqlx::Result<()> {
    tareas::terminar(base, tarea, &Final::Completada).await?;
    cambiar(base, mensaje, "enviado", None).await
}

async fn fallar(base: &PgPool, tarea: &Tarea, mensaje: i64, motivo: &str) -> sqlx::Result<()> {
    // Si ya no era suya, quien la tiene ahora decidirá.
    if tareas::terminar(base, tarea, &Final::Fallida(motivo.into())).await? {
        cambiar(base, mensaje, "fallido", Some(motivo)).await?;
    }
    Ok(())
}

/// Solo desde «pendiente»: un «entregado» pudo llegar antes que esta respuesta.
async fn cambiar(base: &PgPool, mensaje: i64, estado: &str, motivo: Option<&str>) -> sqlx::Result<()> {
    sqlx::query(
        "WITH m AS (UPDATE mensajes SET estado_entrega = $2, motivo_fallo = $3
                    WHERE id = $1 AND estado_entrega = 'pendiente' RETURNING empresa_id, conversacion_id)
         SELECT pg_notify($4, empresa_id || ':' || conversacion_id) FROM m",
    )
    .bind(mensaje)
    .bind(estado)
    .bind(motivo)
    .bind(CANAL_AVISOS)
    .execute(base)
    .await
    .map(|_| ())
}

/// Los que agotaron sus intentos porque el programa se cortó: no pueden quedar «pendientes» para siempre.
async fn rendirse(base: &PgPool, conexion: i64, solo: bool) -> sqlx::Result<()> {
    sqlx::query(
        "WITH t AS (UPDATE tareas SET estado = 'fallida', terminada_en = now()
                    WHERE tipo = $1 AND estado = 'requiere_intervencion' RETURNING clave::bigint AS mensaje),
              m AS (UPDATE mensajes SET estado_entrega = 'fallido', motivo_fallo = 'Órbita se cortó mientras lo enviaba'
                    FROM t WHERE id = t.mensaje AND estado_entrega = 'pendiente' RETURNING empresa_id, conversacion_id)
         SELECT pg_notify($2, empresa_id || ':' || conversacion_id) FROM m",
    )
    .bind(tipo(conexion, solo))
    .bind(CANAL_AVISOS)
    .execute(base)
    .await
    .map(|_| ())
}

pub(crate) async fn avisar(t: &mut PgConnection, empresa: i64, conversacion: i64) -> sqlx::Result<()> {
    sqlx::query("SELECT pg_notify($1, $2)")
        .bind(CANAL_AVISOS)
        .bind(format!("{empresa}:{conversacion}"))
        .execute(t)
        .await
        .map(|_| ())
}

async fn despertar(t: &mut PgConnection, conexion: i64) -> sqlx::Result<()> {
    sqlx::query("SELECT pg_notify($1, $2)")
        .bind(CANAL_ENVIOS)
        .bind(conexion.to_string())
        .execute(t)
        .await
        .map(|_| ())
}

/// Quién hizo qué, sin el texto.
pub(crate) async fn anotar(
    t: &mut PgConnection,
    empresa: i64,
    usuario: Option<i64>,
    accion: &str,
    entidad: &str,
    id: i64,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO auditoria (empresa_id, usuario_id, accion, entidad, entidad_id) VALUES ($1, $2, $3, $4, $5)")
        .bind(empresa)
        .bind(usuario)
        .bind(accion)
        .bind(entidad)
        .bind(id)
        .execute(t)
        .await
        .map(|_| ())
}
