//! De un lote de historial a conversaciones y mensajes de Órbita.

use orbita_datos::archivos::{self, Adjunto};
use orbita_datos::contactos::{self, Alias};
use orbita_datos::grupos;
use orbita_datos::mensajes::{self, Identidad, Nuevo, Origen};
use orbita_datos::sqlx::{self, PgPool};
use whatsapp_rust::download::Downloadable;
use whatsapp_rust::wacore::proto_helpers::MessageExt;
use whatsapp_rust::waproto::{codec, whatsapp as wa};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chat {
    pub id: String,
    pub grupo: bool,
    /// Todas las direcciones con las que se conoce a esa persona (teléfono y LID).
    pub alias: Vec<Alias>,
    pub nombre: Option<String>,
    pub mensajes: Vec<Nuevo>,
    pub adjuntos: Vec<(Nuevo, Adjunto)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Traducido {
    pub chats: Vec<Chat>,
    /// Estados, canales y listas de difusión: no son conversaciones con una persona.
    pub chats_omitidos: usize,
    /// Reacciones, avisos del protocolo y mensajes sin contenido o sin identificador.
    pub mensajes_omitidos: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Informe {
    pub chats: usize,
    pub chats_omitidos: usize,
    pub nuevos: u64,
    pub repetidos: u64,
    pub mensajes_omitidos: usize,
    /// Chats cuyo teléfono y LID apuntan a dos contactos ya creados: lo decide una persona.
    pub por_revisar: usize,
}

impl Informe {
    pub fn sumar(&mut self, o: &Self) {
        self.chats += o.chats;
        self.chats_omitidos += o.chats_omitidos;
        self.nuevos += o.nuevos;
        self.repetidos += o.repetidos;
        self.mensajes_omitidos += o.mensajes_omitidos;
        self.por_revisar += o.por_revisar;
    }
}

/// «123:4@lid» es la misma persona que «123@lid»: el 4 es su aparato.
pub(crate) fn sin_dispositivo(direccion: &str) -> String {
    match direccion.split_once('@') {
        Some((u, s)) => format!("{}@{s}", u.split(':').next().unwrap_or(u)),
        None => direccion.to_owned(),
    }
}

pub(crate) fn alias(direccion: &str) -> Option<Alias> {
    let tipo = match direccion.split_once('@')?.1 {
        "s.whatsapp.net" | "c.us" => "telefono",
        "lid" => "lid",
        _ => return None,
    };
    let usuario = direccion.split(['@', ':']).next().filter(|u| !u.is_empty())?;
    Some(Alias { tipo: tipo.into(), valor: usuario.into() })
}

/// Tipo común y texto visible. `None`: no es algo que se lea en la conversación.
pub(crate) fn contenido(m: &wa::Message) -> Option<(&'static str, Option<String>)> {
    let b = m.get_base_message();
    let texto = || m.get_caption().filter(|t| !t.is_empty()).map(str::to_owned);
    if let Some(t) = m.text_content() {
        return Some(("texto", Some(t.to_owned())));
    }
    if b.image_message.is_set() {
        return Some(("imagen", texto()));
    }
    if let Some(v) = b.video_message.as_option().or(b.ptv_message.as_option()) {
        return Some(("video", v.caption.clone().filter(|t| !t.is_empty())));
    }
    if b.audio_message.is_set() {
        return Some(("audio", None));
    }
    if let Some(d) = b.document_message.as_option() {
        return Some(("documento", texto().or_else(|| d.file_name.clone())));
    }
    if b.sticker_message.is_set() || b.lottie_sticker_message.is_set() {
        return Some(("sticker", None));
    }
    if b.location_message.is_set() || b.live_location_message.is_set() {
        return Some(("ubicacion", None));
    }
    if let Some(c) = b.contact_message.as_option() {
        return Some(("contacto", c.display_name.clone()));
    }
    if b.contacts_array_message.is_set() {
        return Some(("contacto", None));
    }
    if b.reaction_message.is_set() || b.protocol_message.is_set() || b.poll_update_message.is_set() || b.pin_in_chat_message.is_set() {
        return None;
    }
    // Lo que todavía no se sabe mostrar se guarda marcado, no se pierde. Un mensaje vacío no es contenido.
    // Se mide codificado: para la librería, un campo presente sin datos es igual a uno ausente.
    let mut sin_contexto = b.clone();
    sin_contexto.message_context_info = None.into();
    sin_contexto.sender_key_distribution_message = None.into();
    (codec::message_encoded_len(&sin_contexto) > 0).then_some(("no_soportado", None))
}

/// Lo necesario para bajar el archivo que lleva un mensaje. `None` si no lleva o si llegó incompleto.
pub(crate) fn adjunto(m: &wa::Message) -> Option<Adjunto> {
    fn de(d: &dyn Downloadable, mime: &Option<String>, nombre: Option<&String>, medida: (Option<u32>, Option<u32>)) -> Option<Adjunto> {
        let huella = |h: Option<&[u8]>| h.filter(|h| h.len() == 32).map(<[u8]>::to_vec);
        let lado = |n: Option<u32>| n.filter(|n| (1..=20_000).contains(n)).map(|n| n as i32);
        Some(Adjunto {
            mime: mime.clone(),
            nombre: nombre.cloned(),
            bytes: d.file_length().and_then(|b| i64::try_from(b).ok()),
            sha256: huella(d.file_sha256())?,
            ruta_canal: d.direct_path().filter(|r| !r.is_empty())?.to_owned(),
            clave: huella(d.media_key())?,
            huella_canal: huella(d.file_enc_sha256())?,
            medida: lado(medida.0).zip(lado(medida.1)),
        })
    }
    let b = m.get_base_message();
    if let Some(x) = b.image_message.as_option() {
        return de(x, &x.mimetype, None, (x.width, x.height));
    }
    if let Some(x) = b.video_message.as_option().or(b.ptv_message.as_option()) {
        return de(x, &x.mimetype, None, (x.width, x.height));
    }
    if let Some(x) = b.audio_message.as_option() {
        return de(x, &x.mimetype, None, (None, None));
    }
    if let Some(x) = b.document_message.as_option() {
        return de(x, &x.mimetype, x.file_name.as_ref(), (None, None));
    }
    let x = b.sticker_message.as_option()?;
    de(x, &x.mimetype, None, (x.width, x.height))
}

/// Una edición: a qué mensaje se refiere y cómo queda.
pub(crate) fn edicion(m: &wa::Message) -> Option<(&str, &wa::Message)> {
    let p = m.get_base_message().protocol_message.as_option()?;
    if p.r#type != Some(wa::message::protocol_message::Type::MESSAGE_EDIT) {
        return None;
    }
    Some((p.key.as_option()?.id.as_deref()?, p.edited_message.as_option()?))
}

fn mensaje(info: &wa::WebMessageInfo, grupo: bool) -> Option<Nuevo> {
    let clave = info.key.as_option()?;
    let propio = clave.from_me.unwrap_or(false);
    let mut id = clave.id.as_deref();
    let (tipo, texto) = match info.message.as_option() {
        // Del editado, el teléfono manda solo la última versión: ocupa el sitio del original.
        Some(m) if edicion(m).is_some() => {
            let (original, nuevo) = edicion(m)?;
            id = Some(original);
            contenido(nuevo)?
        }
        Some(m) => contenido(m)?,
        None if info.message_stub_type == Some(wa::web_message_info::StubType::REVOKE) => ("eliminado", None),
        None => return None,
    };
    let autor = clave.participant.as_ref().or(info.participant.as_ref());
    Some(Nuevo {
        identidad: Identidad::Externa(id.filter(|i| !i.is_empty())?.to_owned()),
        // Vacío en los propios: en vivo llega con autor y en el historial sin él, y es el mismo mensaje.
        autor: if grupo && !propio { autor.map(|a| sin_dispositivo(a)).unwrap_or_default() } else { String::new() },
        propio,
        tipo: tipo.into(),
        texto,
        enviado_en: info.message_timestamp.filter(|f| *f > 0).and_then(|f| i64::try_from(f).ok()),
    })
}

/// Por qué no se guarda cada mensaje omitido. Para comprobar que no se pierde nada que se lea.
pub fn omitidos(h: &wa::HistorySync) -> Vec<(String, String)> {
    let mut v = vec![];
    for c in &h.conversations {
        let grupo = c.id.ends_with("@g.us");
        for i in c.messages.iter().filter_map(|m| m.message.as_option()) {
            if mensaje(i, grupo).is_some() {
                continue;
            }
            let causa = match i.message.as_option().map(|m| m.get_base_message()) {
                None => match i.message_stub_type {
                    Some(t) => format!("aviso del sistema {t:?}"),
                    None => "sin contenido".into(),
                },
                Some(b) if b.reaction_message.is_set() => "reacción".into(),
                Some(b) if b.protocol_message.is_set() => {
                    format!("protocolo {:?}", b.protocol_message.as_option().and_then(|p| p.r#type))
                }
                Some(b) if b.poll_update_message.is_set() => "voto".into(),
                Some(b) if b.pin_in_chat_message.is_set() => "fijado".into(),
                Some(_) => "vacío".into(),
            };
            let id = i.key.as_option().and_then(|k| k.id.clone()).unwrap_or_default();
            v.push((format!("{}/{id}", c.id), causa));
        }
    }
    v
}

pub fn traducir(h: &wa::HistorySync) -> Traducido {
    let mut r = Traducido::default();
    for c in &h.conversations {
        let grupo = c.id.ends_with("@g.us");
        let mut conocidos: Vec<Alias> = vec![];
        if !grupo {
            let del_lote = h.phone_number_to_lid_mappings.iter().filter(|p| {
                p.pn_jid.as_deref() == Some(c.id.as_str()) || p.lid_jid.as_deref() == Some(c.id.as_str())
            });
            let direcciones = [Some(&c.id), c.pn_jid.as_ref(), c.lid_jid.as_ref()]
                .into_iter()
                .chain(del_lote.flat_map(|p| [p.pn_jid.as_ref(), p.lid_jid.as_ref()]))
                .flatten();
            for a in direcciones.filter_map(|d| alias(d)) {
                if !conocidos.contains(&a) {
                    conocidos.push(a);
                }
            }
            if alias(&c.id).is_none() {
                r.chats_omitidos += 1;
                continue;
            }
        }
        // Del más antiguo al más nuevo: así el orden de guardado desempata dos del mismo segundo.
        let mut crudos: Vec<_> = c.messages.iter().collect();
        crudos.sort_by_key(|m| m.msg_order_id);
        let total = crudos.len();
        let mut mensajes: Vec<Nuevo> = vec![];
        let mut adjuntos = vec![];
        for i in crudos.into_iter().filter_map(|m| m.message.as_option()) {
            let Some(n) = mensaje(i, grupo) else { continue };
            if let Some(a) = i.message.as_option().and_then(adjunto) {
                adjuntos.push((n.clone(), a));
            }
            let original = mensajes
                .iter_mut()
                .find(|o| (&o.identidad, &o.autor, o.propio) == (&n.identidad, &n.autor, n.propio));
            match original {
                // Vienen los dos: se queda la última versión, con la fecha del original.
                Some(o) if i.message.as_option().is_some_and(|m| edicion(m).is_some()) => o.texto = n.texto,
                _ => mensajes.push(n),
            }
        }
        r.mensajes_omitidos += total - mensajes.len();
        let nombre = c.name.clone().filter(|n| !n.trim().is_empty());
        r.chats.push(Chat { id: c.id.clone(), grupo, alias: conocidos, nombre, mensajes, adjuntos });
    }
    r
}

/// Guarda un lote en la base. Repetirlo no duplica chats, contactos ni mensajes.
pub async fn guardar(
    base: &PgPool,
    empresa: i64,
    conexion: i64,
    h: &wa::HistorySync,
    origen: Origen,
) -> sqlx::Result<Informe> {
    let t = traducir(h);
    let mut r = Informe {
        chats: t.chats.len(),
        chats_omitidos: t.chats_omitidos,
        mensajes_omitidos: t.mensajes_omitidos,
        ..Default::default()
    };
    for c in &t.chats {
        let conversacion = if c.grupo {
            mensajes::conversacion(base, empresa, conexion, &c.id, true).await?
        } else {
            let a = contactos::conversacion_individual(base, empresa, conexion, &c.id, &c.alias, c.nombre.as_deref()).await?;
            r.por_revisar += usize::from(a.por_revisar);
            a.conversacion
        };
        let g = mensajes::guardar(base, empresa, conversacion, origen, &c.mensajes).await?;
        let con: Vec<_> = c.adjuntos.iter().map(|(n, a)| (n, a.clone())).collect();
        archivos::anotar(base, empresa, conversacion, &con).await?;
        r.nuevos += g.nuevos;
        r.repetidos += g.repetidos;
    }
    let de_grupos: Vec<_> =
        t.chats.iter().filter(|c| c.grupo).filter_map(|c| Some((c.id.clone(), c.nombre.clone()?))).collect();
    grupos::nombrar(base, empresa, conexion, &de_grupos).await?;
    guardar_nombres(base, empresa, conexion, h).await?;
    Ok(r)
}

/// Nombres de perfil que trae el lote, para quienes ya son contactos.
pub async fn guardar_nombres(base: &PgPool, empresa: i64, conexion: i64, h: &wa::HistorySync) -> sqlx::Result<u64> {
    let perfiles: Vec<_> =
        h.pushnames.iter().filter_map(|p| Some((sin_dispositivo(p.id.as_deref()?), p.pushname.clone()?))).collect();
    grupos::perfiles(base, empresa, conexion, &perfiles).await?;
    let nombres: Vec<_> =
        h.pushnames.iter().filter_map(|p| Some((alias(p.id.as_deref()?)?, p.pushname.clone()?))).collect();
    if nombres.is_empty() {
        return Ok(0);
    }
    contactos::nombres_de_perfil(base, empresa, conexion, &nombres).await
}
