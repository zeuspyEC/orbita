//! Lleva a WhatsApp lo que espera en la cola de salida, de uno en uno y con pausa.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use orbita_datos::conexiones::Estado;
use orbita_datos::envios::{self, Adjunto, CANAL_ENVIOS, Envio, Tropiezo};
use orbita_datos::flujos;
use orbita_datos::punto::{self, Punto};
use orbita_datos::sqlx::{self, PgPool, postgres::PgListener};
use tokio::sync::{broadcast, watch};
use tokio::time::{sleep, timeout};
use whatsapp_rust::download::MediaType;
use whatsapp_rust::upload::UploadOptions;
use whatsapp_rust::wacore::proto_helpers::MessageBuilderExt;
use whatsapp_rust::wacore_binary::Jid;
use whatsapp_rust::waproto::protobuf::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::{Client, MessageId, SendError, SendOptions, SendRequest};

/// Entre un mensaje y el siguiente.
const PAUSA: Duration = Duration::from_millis(1500);
/// Lo automático, entre un cliente y otro: siempre uno por uno. Eran 8 segundos; con veinte personas escribiendo a la vez en un en vivo, la última esperaba
/// varios minutos solo por estas pausas (24-dic).
const PAUSA_SOLO: Duration = Duration::from_secs(4);
/// Las fotos y los archivos de una misma respuesta: seguidos y en orden, como cuando se eligen varias y se mandan juntas.
const PAUSA_FOTOS: Duration = Duration::from_millis(250);
/// Antes de empezar a escribir el siguiente texto de la misma respuesta.
const PAUSA_JUNTOS: Duration = Duration::from_millis(700);
/// Lo que se espera con un envío automático en la mano antes de comprobarlo y mandarlo.
const REPASO: Duration = Duration::from_secs(3);
/// La cola avisa; esto es por si un aviso se pierde.
const RONDA: Duration = Duration::from_secs(5);
/// Menos que el plazo de la tarea: así nunca hay dos intentos a la vez.
const ESPERA: Duration = Duration::from_secs(25);
/// Lo que se da para subir un archivo, aparte.
const SUBIDA: Duration = Duration::from_secs(120);

/// Así empieza el motivo cuando WhatsApp frena el número por escribir a quien no contesta.
const LIMITADO: &str = "WhatsApp limitó";

/// Identificador del mensaje y, si WhatsApp lo rechazó, su código.
pub type Confirmacion = (String, Option<String>);
type Conexion = (Estado, Option<&'static str>);

pub async fn atender(
    base: PgPool,
    conexion: i64,
    cliente: Arc<Client>,
    estado: watch::Receiver<Conexion>,
    confirmaciones: broadcast::Sender<Confirmacion>,
    carpeta: Option<PathBuf>,
) {
    // Lo automático aparte: su ritmo no retrasa lo que alguien acaba de escribir.
    let solo = |solo: bool| {
        let (base, cliente, mut estado) = (base.clone(), cliente.clone(), estado.clone());
        let (confirmaciones, carpeta) = (confirmaciones.clone(), carpeta.clone());
        async move {
            loop {
                if let Err(e) = ciclo(&base, conexion, &cliente, &mut estado, &confirmaciones, carpeta.as_deref(), solo).await {
                    eprintln!("la cola de envíos se detuvo y vuelve a empezar: {e}");
                    sleep(RONDA).await;
                }
            }
        }
    };
    tokio::join!(solo(false), solo(true));
}

async fn ciclo(
    base: &PgPool,
    conexion: i64,
    cliente: &Client,
    estado: &mut watch::Receiver<Conexion>,
    confirmaciones: &broadcast::Sender<Confirmacion>,
    carpeta: Option<&Path>,
    solo: bool,
) -> sqlx::Result<()> {
    let mut oyente = PgListener::connect_with(base).await?;
    oyente.listen(CANAL_ENVIOS).await?;
    // A qué chat fue lo último automático y cuándo: decide cuánto esperar antes del siguiente.
    let mut ultimo: Option<(String, Instant)> = None;
    loop {
        // Sin conexión no se toma nada: los intentos se gastarían en vano.
        if estado.wait_for(|e| e.0 == Estado::Conectada).await.is_err() {
            std::future::pending::<()>().await;
        }
        let antes = ultimo.clone();
        let mut fue = None;
        let emitir = async |e: Envio| {
            if solo {
                sigue_en_pie(base, &e, espera(antes.as_ref(), &e.chat, e.archivo.is_some()), e.archivo.is_some()).await?;
                // Un texto se escribe: el cliente ve «escribiendo…» el rato que le tomaría a una persona, y justo antes de
                // mandarlo se vuelve a mirar que no haya escrito él ni contestado alguien del negocio.
                if e.archivo.is_none()
                    && let Ok(chat) = e.chat.parse::<Jid>()
                {
                    let estado = cliente.chatstate();
                    if let Err(f) = estado.send_composing(&chat).await {
                        eprintln!("escribiendo: no se pudo mostrar: {f}");
                    }
                    let listo = sigue_en_pie(base, &e, tecleo(&e.texto, &e.id), true).await;
                    if listo.is_err() {
                        let _ = estado.send_paused(&chat).await;
                    }
                    listo?;
                }
                fue = Some((e.chat.clone(), Instant::now()));
            }
            crate::temporales::antes_de_abrir(base, cliente, e.mensaje, &e.chat).await;
            let r = enviar(cliente, confirmaciones, carpeta, e).await;
            // WhatsApp limitó el número: se deja de escribir por iniciativa propia hasta mañana. A quien escribe se le contesta.
            if matches!(&r, Err(Tropiezo::Rechazado(m)) if m.starts_with(LIMITADO))
                && let Err(f) = flujos::frenar(base, conexion).await
            {
                eprintln!("no se pudo frenar la iniciativa propia: {f}");
            }
            r
        };
        if envios::despachar(base, conexion, solo, emitir).await? {
            if fue.is_some() {
                ultimo = fue;
            }
            if !solo {
                sleep(PAUSA).await;
            }
        } else if let Ok(r) = timeout(RONDA, oyente.try_recv()).await {
            r?;
        }
    }
}

/// Lo que falta esperar antes de mandar algo automático a `chat`. Lo que sigue en la misma conversación va enseguida;
/// otra conversación espera su turno, y lo primero deja un momento por si el cliente sigue escribiendo.
fn espera(ultimo: Option<&(String, Instant)>, chat: &str, archivo: bool) -> Duration {
    match ultimo {
        Some((c, t)) if c == chat => (if archivo { PAUSA_FOTOS } else { PAUSA_JUNTOS }).saturating_sub(t.elapsed()),
        Some((_, t)) => PAUSA_SOLO.saturating_sub(t.elapsed()).max(REPASO),
        None => REPASO,
    }
}

/// Lo que tardaría una persona en escribir `texto` en el teléfono: unos 45 ms por letra, entre 1,2 y 7 segundos. Nadie
/// escribe siempre a la misma velocidad: cada mensaje va hasta un 25 % más rápido o más lento, según su identificador.
fn tecleo(texto: &str, id: &str) -> Duration {
    let ritmo = 75 + id.bytes().fold(7u64, |a, b| a.wrapping_mul(31).wrapping_add(b.into())) % 51;
    Duration::from_millis((texto.chars().count() as u64 * 45 * ritmo / 100).clamp(1200, 7000))
}

/// Deja un momento por si el cliente sigue o contesta una persona, y lo comprueba justo antes de mandar. La `ultima` vez confirma además con el
/// catálogo que lo que se ofrece siga disponible.
async fn sigue_en_pie(base: &PgPool, e: &Envio, espera: Duration, ultima: bool) -> Result<(), Tropiezo> {
    sleep(espera).await;
    let m = if ultima { envios::antes_de_mandar(base, e.mensaje).await } else { envios::impide(base, e.mensaje).await };
    match m {
        Ok(None) => Ok(()),
        Ok(Some(m)) => Err(Tropiezo::Rechazado(m)),
        // Ante la duda no se manda.
        Err(f) => {
            eprintln!("no se pudo comprobar un envío: {f}");
            Err(Tropiezo::Pasajero("La base no contestó".into()))
        }
    }
}

async fn enviar(
    cliente: &Client,
    confirmaciones: &broadcast::Sender<Confirmacion>,
    carpeta: Option<&Path>,
    e: Envio,
) -> Result<(), Tropiezo> {
    let rechazo = |m: &str| Tropiezo::Rechazado(m.into());
    let chat: Jid = e.chat.parse().map_err(|_| rechazo("La dirección del cliente no es válida"))?;
    let id = MessageId::new(&*e.id).map_err(|_| rechazo("El identificador no es válido"))?;
    let mensaje = match e.archivo {
        None => match &e.cita {
            Some((q, decia)) => citando(e.texto, &e.chat, q, decia),
            None => wa::Message::text(e.texto),
        },
        Some(a) => {
            let ruta = carpeta.ok_or_else(|| rechazo("Falta la carpeta de archivos"))?.join(&a.ruta);
            let datos = std::fs::read(ruta).map_err(|_| rechazo("El archivo ya no está en esta PC"))?;
            if a.mime == punto::MIME {
                ubicacion(&datos).ok_or_else(|| rechazo("El punto del mapa no se entiende"))?
            } else {
            timeout(SUBIDA, con_archivo(cliente, datos, &a, e.texto))
                .await
                .unwrap_or_else(|_| Err(Tropiezo::Pasajero("WhatsApp tardó demasiado en recibir el archivo".into())))?
            }
        }
    };
    // Antes de enviar: la confirmación puede llegar enseguida.
    let mut oido = confirmaciones.subscribe();
    let pedido = SendRequest::new(&chat, mensaje).with_options(SendOptions::default().with_message_id(id));
    match timeout(ESPERA, async {
        cliente.send(pedido).await.map_err(|f| tropiezo(&f))?;
        loop {
            match oido.recv().await {
                Ok((id, error)) if id == e.id => return respuesta(error.as_deref()),
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => return Err(Tropiezo::Pasajero("Se cerró la conexión".into())),
            }
        }
    })
    .await
    {
        Ok(r) => r,
        Err(_) => Err(Tropiezo::Pasajero("WhatsApp no confirmó que lo recibió".into())),
    }
}

/// Un texto que contesta a un mensaje en concreto del cliente, que se ve encima.
fn citando(texto: String, chat: &str, id: &str, decia: &str) -> wa::Message {
    let mut c = wa::ContextInfo::default();
    c.stanza_id = Some(id.to_owned());
    c.participant = Some(chat.to_owned());
    c.quoted_message = MessageField::some(wa::Message::text(decia.to_owned()));
    let mut x = wa::message::ExtendedTextMessage::default();
    x.text = Some(texto);
    x.context_info = MessageField::some(c);
    let mut m = wa::Message::default();
    m.extended_text_message = MessageField::some(x);
    m
}

/// Un punto en el mapa, como el que se comparte desde el teléfono. No hay archivo que subir.
fn ubicacion(datos: &[u8]) -> Option<wa::Message> {
    let p = Punto::abrir(std::str::from_utf8(datos).ok()?)?;
    let mut l = wa::message::LocationMessage::default();
    l.degrees_latitude = Some(p.latitud);
    l.degrees_longitude = Some(p.longitud);
    l.name = Some(p.nombre).filter(|t| !t.is_empty());
    l.address = Some(p.direccion).filter(|t| !t.is_empty());
    let mut m = wa::Message::default();
    m.location_message = MessageField::some(l);
    Some(m)
}

/// Lo sube cifrado y arma el mensaje que lo señala.
async fn con_archivo(cliente: &Client, datos: Vec<u8>, a: &Adjunto, texto: String) -> Result<wa::Message, Tropiezo> {
    let foto = a.mime.starts_with("image/");
    let audio = a.mime.starts_with("audio/");
    let nota = a.mime.contains("opus");
    let segundos = if nota { duracion_ogg(&datos) } else { None };
    let video = a.mime.starts_with("video/");
    let clase = if foto {
        MediaType::Image
    } else if audio {
        MediaType::Audio
    } else if video {
        MediaType::Video
    } else {
        MediaType::Document
    };
    let s = cliente.upload(datos, clase, UploadOptions::default()).await.map_err(|f| {
        eprintln!("no se pudo subir un archivo: {f}");
        Tropiezo::Pasajero("No se pudo subir el archivo a WhatsApp".into())
    })?;
    let texto = Some(texto).filter(|t| !t.is_empty());
    let mut m = wa::Message::default();
    if foto {
        let mut i = wa::message::ImageMessage::default();
        i.url = Some(s.url);
        i.direct_path = Some(s.direct_path);
        i.media_key = Some(s.media_key.to_vec());
        i.file_enc_sha256 = Some(s.file_enc_sha256.to_vec());
        i.file_sha256 = Some(s.file_sha256.to_vec());
        i.file_length = Some(s.file_length);
        i.media_key_timestamp = Some(s.media_key_timestamp);
        i.mimetype = Some(a.mime.clone());
        i.caption = texto;
        i.width = a.medida.map(|m| m.0.unsigned_abs());
        i.height = a.medida.map(|m| m.1.unsigned_abs());
        m.image_message = MessageField::some(i);
    } else if video {
        let mut v = wa::message::VideoMessage::default();
        v.url = Some(s.url);
        v.direct_path = Some(s.direct_path);
        v.media_key = Some(s.media_key.to_vec());
        v.file_enc_sha256 = Some(s.file_enc_sha256.to_vec());
        v.file_sha256 = Some(s.file_sha256.to_vec());
        v.file_length = Some(s.file_length);
        v.media_key_timestamp = Some(s.media_key_timestamp);
        v.mimetype = Some(a.mime.clone());
        v.caption = texto;
        m.video_message = MessageField::some(v);
    } else if audio {
        // WhatsApp no pone texto a un audio: el servidor ya no deja pedirlo.
        let mut d = wa::message::AudioMessage::default();
        d.url = Some(s.url);
        d.direct_path = Some(s.direct_path);
        d.media_key = Some(s.media_key.to_vec());
        d.file_enc_sha256 = Some(s.file_enc_sha256.to_vec());
        d.file_sha256 = Some(s.file_sha256.to_vec());
        d.file_length = Some(s.file_length);
        d.media_key_timestamp = Some(s.media_key_timestamp);
        d.mimetype = Some(a.mime.clone());
        d.ptt = Some(nota);
        d.seconds = segundos;
        m.audio_message = MessageField::some(d);
    } else {
        let mut d = wa::message::DocumentMessage::default();
        d.url = Some(s.url);
        d.direct_path = Some(s.direct_path);
        d.media_key = Some(s.media_key.to_vec());
        d.file_enc_sha256 = Some(s.file_enc_sha256.to_vec());
        d.file_sha256 = Some(s.file_sha256.to_vec());
        d.file_length = Some(s.file_length);
        d.media_key_timestamp = Some(s.media_key_timestamp);
        d.mimetype = Some(a.mime.clone());
        d.title = Some(a.nombre.clone());
        d.file_name = Some(a.nombre.clone());
        d.caption = texto;
        m.document_message = MessageField::some(d);
    }
    Ok(m)
}

/// Segundos de un OGG: la última página dice cuántas muestras van, a 48 000 por segundo en Opus.
fn duracion_ogg(b: &[u8]) -> Option<u32> {
    let i = b.windows(4).rposition(|w| w == b"OggS")?;
    let g = u64::from_le_bytes(b.get(i + 6..i + 14)?.try_into().ok()?);
    (g != u64::MAX).then(|| (g / 48_000).max(1) as u32)
}

fn tropiezo(f: &SendError) -> Tropiezo {
    eprintln!("no se pudo enviar: {f}");
    match f {
        SendError::MessageRef(_) | SendError::InvalidRequest(_) | SendError::RecipientNoLid(_) => {
            Tropiezo::Rechazado("WhatsApp no encuentra a este cliente".into())
        }
        _ => Tropiezo::Pasajero("No se pudo entregar a WhatsApp".into()),
    }
}

/// Códigos con que WhatsApp rechaza un mensaje.
fn respuesta(error: Option<&str>) -> Result<(), Tropiezo> {
    match error {
        None => Ok(()),
        Some(c) if c.starts_with('5') => Err(Tropiezo::Pasajero(format!("WhatsApp no está disponible (código {c})"))),
        Some("463") => Err(Tropiezo::Rechazado(format!("{LIMITADO} los mensajes de este número. Responde desde el teléfono"))),
        Some(c) => Err(Tropiezo::Rechazado(format!("WhatsApp lo rechazó (código {c})"))),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn solo_se_repite_lo_que_puede_salir() {
        assert_eq!(respuesta(None), Ok(()));
        assert!(matches!(respuesta(Some("503")), Err(Tropiezo::Pasajero(_))));
        for c in ["463", "479", "400", "404"] {
            assert!(matches!(respuesta(Some(c)), Err(Tropiezo::Rechazado(_))), "{c}");
        }
    }
}

#[cfg(test)]
mod mapa {
    use super::*;

    #[test]
    fn contesta_a_un_mensaje_en_concreto() {
        let m = citando("Sí, todavía lo tengo".into(), "1@lid", "ABC", "tiene el corsa?");
        let x = m.extended_text_message.as_option().unwrap();
        let c = x.context_info.as_option().unwrap();
        assert_eq!((x.text.as_deref(), c.stanza_id.as_deref(), c.participant.as_deref()), (Some("Sí, todavía lo tengo"), Some("ABC"), Some("1@lid")));
    }

    #[test]
    fn el_punto_sale_como_ubicacion_con_su_nombre() {
        let m = ubicacion(b"-0.25,-78.5\nEl patio\nCalle inventada").unwrap();
        let l = m.location_message.as_option().unwrap();
        assert_eq!((l.degrees_latitude, l.degrees_longitude), (Some(-0.25), Some(-78.5)));
        assert_eq!((l.name.as_deref(), l.address.as_deref()), (Some("El patio"), Some("Calle inventada")));
        assert!(ubicacion(b"basura").is_none() && ubicacion(&[0xff, 0xfe]).is_none());
    }
}

#[cfg(test)]
mod ritmo {
    use super::*;

    #[test]
    fn lo_de_un_cliente_va_junto_y_entre_clientes_se_espera() {
        assert_eq!(espera(None, "a", false), REPASO, "lo primero deja un momento por si el cliente sigue");
        let recien = ("a".to_owned(), Instant::now());
        assert!(espera(Some(&recien), "a", true) <= PAUSA_FOTOS, "las fotos, seguidas");
        assert!(espera(Some(&recien), "a", false) <= PAUSA_JUNTOS);
        let otro = espera(Some(&recien), "b", false);
        assert!(otro > PAUSA_SOLO - Duration::from_secs(1) && otro <= PAUSA_SOLO, "otro cliente espera su turno: {otro:?}");
        let hace_rato = ("a".to_owned(), Instant::now() - PAUSA_SOLO * 2);
        assert_eq!(espera(Some(&hace_rato), "b", true), REPASO, "si ya pasó el turno, solo el momento de siempre");
    }

    #[test]
    fn escribe_a_ritmo_de_persona() {
        assert_eq!(tecleo("ok", "x"), Duration::from_millis(1200), "lo corto, lo mínimo");
        assert_eq!(tecleo(&"a".repeat(1000), "x"), Duration::from_secs(7), "lo largo no hace esperar de más");
        let t: Vec<Duration> = (0..40).map(|n| tecleo(&"a".repeat(60), &format!("3EB0{n}"))).collect();
        assert!(t.iter().all(|d| (Duration::from_millis(2000)..=Duration::from_millis(3400)).contains(d)), "{t:?}");
        assert!(t.iter().collect::<std::collections::HashSet<_>>().len() > 10, "no siempre tarda lo mismo");
        assert_eq!(tecleo("lo mismo", "a"), tecleo("lo mismo", "a"), "un reintento no cambia de ritmo");
    }
}
