//! Lo que llega con la sesión abierta: mensajes, ediciones, eliminaciones y confirmaciones.
//!
//! Todo se puede repetir sin duplicar: WhatsApp vuelve a entregar lo que no se le confirmó.

use orbita_datos::archivos;
use orbita_datos::contactos::{self, Alias};
use orbita_datos::grupos;
use orbita_datos::mensajes::{self, Correccion, Entrega, Identidad, Nuevo, Origen, Referencia};
use orbita_datos::sqlx::{self, PgPool};
use whatsapp_rust::wacore::proto_helpers::MessageExt;
use whatsapp_rust::wacore::types::events::{InboundMessage, Receipt, UnavailableType};
use whatsapp_rust::wacore::types::message::{EditAttribute, MessageInfo, MessageSource};
use whatsapp_rust::wacore::types::presence::ReceiptType;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::historial::{adjunto, alias, contenido, edicion, sin_dispositivo};

/// A qué conversación pertenece.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destino {
    pub chat: String,
    pub grupo: bool,
    pub alias: Vec<Alias>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Novedad {
    Mensaje(Nuevo),
    Correccion(Referencia, Correccion),
}

/// `None`: estados, canales, listas de difusión. No son una conversación con una persona.
fn destino(s: &MessageSource) -> Option<Destino> {
    let chat = sin_dispositivo(&s.chat.to_string());
    if chat.ends_with("@g.us") {
        return Some(Destino { chat, grupo: true, alias: vec![] });
    }
    let mut v = vec![alias(&chat)?];
    // La otra dirección de la misma persona: de quien escribe, o de a quién le escribí.
    let otra = if s.is_from_me { &s.recipient_alt } else { &s.sender_alt };
    if let Some(a) = otra.as_ref().and_then(|j| alias(&j.to_string()))
        && !v.contains(&a)
    {
        v.push(a);
    }
    Some(Destino { chat, grupo: false, alias: v })
}

/// `None` si no es algo que se lea en la conversación.
pub fn traducir(m: &InboundMessage) -> Option<(Destino, Novedad)> {
    let s = &m.info.source;
    let d = destino(s)?;
    let autor = if d.grupo && !s.is_from_me { sin_dispositivo(&s.sender.to_string()) } else { String::new() };
    if let Some(p) = m.message.get_base_message().protocol_message.as_option() {
        use wa::message::protocol_message::Type;
        let que = match p.r#type {
            Some(Type::REVOKE) => Correccion::Eliminar,
            Some(Type::MESSAGE_EDIT) => {
                let nuevo = p.edited_message.as_option()?;
                let texto = nuevo.text_content().or_else(|| nuevo.get_caption())?;
                Correccion::Editar(texto.to_owned())
            }
            _ => return None,
        };
        let id = p.key.as_option()?.id.clone()?;
        // Cada quien corrige lo suyo; solo un administrador de grupo puede borrar lo de otro.
        let de_otro = d.grupo && m.info.edit == EditAttribute::AdminRevoke && que == Correccion::Eliminar;
        let r = Referencia { id, propio: s.is_from_me, autor: (!de_otro).then_some(autor) };
        return Some((d, Novedad::Correccion(r, que)));
    }
    let (tipo, texto) = contenido(&m.message)?;
    let n = Nuevo {
        identidad: Identidad::Externa(m.info.id.to_string()),
        autor,
        propio: s.is_from_me,
        tipo: tipo.into(),
        texto,
        enviado_en: Some(m.info.timestamp.as_secs()).filter(|f| *f > 0),
    };
    Some((d, Novedad::Mensaje(n)))
}

/// Los mensajes temporales de ese chat, si este mensaje lo dice: alguien los cambió, o viene marcado para borrarse.
fn temporal(m: &wa::Message) -> Option<i32> {
    let b = m.get_base_message();
    if let Some(p) = b.protocol_message.as_option() {
        return (p.r#type == Some(wa::message::protocol_message::Type::EPHEMERAL_SETTING)).then(|| p.ephemeral_expiration.unwrap_or(0) as i32);
    }
    let de = |c: Option<&wa::ContextInfo>| c.and_then(|c| c.expiration).filter(|s| *s > 0).map(|s| s as i32);
    de(b.extended_text_message.as_option().and_then(|x| x.context_info.as_option()))
        .or_else(|| de(b.audio_message.as_option().and_then(|x| x.context_info.as_option())))
        .or_else(|| de(b.image_message.as_option().and_then(|x| x.context_info.as_option())))
}

/// A qué mensaje contesta, si el cliente tocó uno para responderle.
fn citado(m: &wa::Message) -> Option<&str> {
    let b = m.get_base_message();
    fn de(c: Option<&wa::ContextInfo>) -> Option<&str> {
        c?.stanza_id.as_deref().filter(|t| !t.is_empty())
    }
    de(b.extended_text_message.as_option().and_then(|x| x.context_info.as_option()))
        .or_else(|| de(b.audio_message.as_option().and_then(|x| x.context_info.as_option())))
        .or_else(|| de(b.image_message.as_option().and_then(|x| x.context_info.as_option())))
        .or_else(|| de(b.sticker_message.as_option().and_then(|x| x.context_info.as_option())))
}

/// Guarda en orden. Si falla a mitad, se puede repetir entero.
pub async fn guardar(base: &PgPool, empresa: i64, conexion: i64, lote: &[InboundMessage]) -> sqlx::Result<u64> {
    let mut nuevos = 0;
    for m in lote {
        let temporal = (!m.info.source.is_from_me).then(|| temporal(&m.message)).flatten();
        if let (Some(s), Some(d)) = (temporal, destino(&m.info.source).filter(|d| !d.grupo))
            && let Some(c) = contactos::conversacion_de(base, empresa, conexion, &d.chat, &d.alias).await?
        {
            orbita_datos::temporales::anotar(base, c, s).await?;
        }
        if let Some(r) = m.message.get_base_message().reaction_message.as_option()
            && m.info.source.is_from_me
            && let (Some(a), Some(d)) = (r.key.as_option().and_then(|k| k.id.as_deref()), destino(&m.info.source).filter(|d| !d.grupo))
            && let Some(c) = contactos::conversacion_de(base, empresa, conexion, &d.chat, &d.alias).await?
        {
            mensajes::reaccion(base, c, a, r.text.as_deref().unwrap_or_default()).await?;
        }
        let Some((d, novedad)) = traducir(m) else { continue };
        match novedad {
            Novedad::Mensaje(n) => {
                let c = if d.grupo {
                    mensajes::conversacion(base, empresa, conexion, &d.chat, true).await?
                } else {
                    let a = contactos::conversacion_individual(base, empresa, conexion, &d.chat, &d.alias, None).await?;
                    let nombre = m.info.push_name.as_str();
                    if !n.propio && !nombre.is_empty() {
                        let par = (d.alias[0].clone(), nombre.to_owned());
                        contactos::nombres_de_perfil(base, empresa, conexion, &[par]).await?;
                    }
                    a.conversacion
                };
                nuevos += mensajes::guardar(base, empresa, c, Origen::EnVivo, std::slice::from_ref(&n)).await?.nuevos;
                if let (false, Some(q)) = (n.propio, citado(&m.message)) {
                    mensajes::cita(base, c, &m.info.id, q).await?;
                }
                if let (Some(s), false) = (temporal, d.grupo) {
                    orbita_datos::temporales::anotar(base, c, s).await?;
                }
                if d.grupo && !n.propio && !m.info.push_name.is_empty() {
                    let quien = [(n.autor.clone(), m.info.push_name.to_string())];
                    grupos::perfiles(base, empresa, conexion, &quien).await?;
                }
                if let Some(a) = adjunto(&m.message) {
                    archivos::anotar(base, empresa, c, &[(&n, a)]).await?;
                }
            }
            Novedad::Correccion(r, que) => {
                let previa = contactos::conversacion_de(base, empresa, conexion, &d.chat, &d.alias).await?;
                if let Some(c) = previa
                    && mensajes::existe(base, c, &r.id).await?
                {
                    mensajes::corregir(base, empresa, c, &r, &que).await?;
                } else if let Some((tipo, texto)) = edicion(&m.message).and_then(|(_, nuevo)| contenido(nuevo)) {
                    // El original no llegó: perder también la corrección sería perder el mensaje.
                    let c = if d.grupo {
                        mensajes::conversacion(base, empresa, conexion, &d.chat, true).await?
                    } else {
                        contactos::conversacion_individual(base, empresa, conexion, &d.chat, &d.alias, None).await?.conversacion
                    };
                    let n = Nuevo {
                        identidad: Identidad::Externa(r.id),
                        autor: r.autor.unwrap_or_default(),
                        propio: r.propio,
                        tipo: tipo.into(),
                        texto,
                        enviado_en: Some(m.info.timestamp.as_secs()).filter(|f| *f > 0),
                    };
                    nuevos += mensajes::guardar(base, empresa, c, Origen::EnVivo, &[n]).await?.nuevos;
                }
            }
        }
    }
    Ok(nuevos)
}

/// Deja constancia de un mensaje que llegó y no se pudo leer. `false` si no es de una conversación (un estado).
pub async fn guardar_ilegible(
    base: &PgPool,
    empresa: i64,
    conexion: i64,
    info: &MessageInfo,
    que: UnavailableType,
) -> sqlx::Result<bool> {
    let s = &info.source;
    let Some(d) = destino(s) else { return Ok(false) };
    let c = if d.grupo {
        mensajes::conversacion(base, empresa, conexion, &d.chat, true).await?
    } else {
        contactos::conversacion_individual(base, empresa, conexion, &d.chat, &d.alias, None).await?.conversacion
    };
    let n = Nuevo {
        identidad: Identidad::Externa(info.id.to_string()),
        autor: if d.grupo && !s.is_from_me { sin_dispositivo(&s.sender.to_string()) } else { String::new() },
        propio: s.is_from_me,
        tipo: if que == UnavailableType::ViewOnce { mensajes::UNA_VEZ } else { mensajes::SIN_DESCIFRAR }.into(),
        texto: None,
        enviado_en: Some(info.timestamp.as_secs()).filter(|f| *f > 0),
    };
    mensajes::guardar(base, empresa, c, Origen::EnVivo, &[n]).await?;
    Ok(true)
}

/// Llamó y nadie alcanzó a contestar: queda en su conversación, como algo que él dijo. Si nunca ha escrito, no: WhatsApp no deja escribirle a quien no lo ha hecho.
/// `false`: no es de una conversación que ya exista.
pub async fn guardar_llamada(base: &PgPool, empresa: i64, conexion: i64, de: &str, llamada: &str, segundos: i64) -> sqlx::Result<bool> {
    let chat = sin_dispositivo(de);
    let Some(a) = alias(&chat) else { return Ok(false) };
    let Some(c) = contactos::conversacion_de(base, empresa, conexion, &chat, &[a]).await? else { return Ok(false) };
    let n = Nuevo {
        // El identificador de la llamada: si el aviso se repite, no se anota dos veces.
        identidad: Identidad::Externa(format!("llamada:{llamada}")),
        autor: String::new(),
        propio: false,
        tipo: "texto".into(),
        texto: Some(mensajes::LLAMADA_PERDIDA.into()),
        enviado_en: Some(segundos).filter(|f| *f > 0),
    };
    mensajes::guardar(base, empresa, c, Origen::EnVivo, &[n]).await?;
    Ok(true)
}

/// «Entregado» y «leído» de lo que escribimos en un chat individual.
pub async fn anotar_recibo(base: &PgPool, empresa: i64, conexion: i64, r: &Receipt) -> sqlx::Result<u64> {
    let entrega = match r.r#type {
        ReceiptType::Sent => Entrega::Enviado,
        ReceiptType::Delivered => Entrega::Entregado,
        ReceiptType::Read | ReceiptType::Played => Entrega::Leido,
        _ => return Ok(0),
    };
    let Some(d) = destino(&r.source).filter(|d| !d.grupo) else { return Ok(0) };
    let Some(c) = contactos::conversacion_de(base, empresa, conexion, &d.chat, &d.alias).await? else {
        return Ok(0);
    };
    let ids: Vec<String> = r.message_ids.iter().map(|i| i.to_string()).collect();
    mensajes::anotar_entrega(base, empresa, c, &ids, entrega).await
}
