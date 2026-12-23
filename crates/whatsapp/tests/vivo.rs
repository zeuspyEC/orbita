//! Mensajes en vivo con el formato de la librería y contenido inventado: `bash pruebas.sh`.

#[path = "../../datos/tests/comun/mod.rs"]
mod comun;

use std::sync::Arc;

use orbita_datos::mensajes::Origen;
use orbita_datos::sqlx::{self, PgPool};
use orbita_whatsapp::{historial, vivo};
use whatsapp_rust::wacore::time;
use whatsapp_rust::wacore::types::events::{InboundMessage, Receipt, UnavailableType};
use whatsapp_rust::wacore::types::message::{EditAttribute, MessageInfo, MessageSource};
use whatsapp_rust::wacore::types::presence::ReceiptType;
use whatsapp_rust::waproto::whatsapp as wa;

const TEL: &str = "15550000001@s.whatsapp.net";
const LID: &str = "900000000000001@lid";
const GRUPO: &str = "15550000001-1600000000@g.us";

fn texto(t: &str) -> wa::Message {
    let mut m = wa::Message::default();
    m.conversation = Some(t.into());
    m
}

fn corrige(tipo: wa::message::protocol_message::Type, id: &str, nuevo: Option<&str>) -> wa::Message {
    let mut clave = wa::MessageKey::default();
    clave.id = Some(id.into());
    let mut p = wa::message::ProtocolMessage::default();
    p.r#type = Some(tipo);
    p.key = clave.into();
    if let Some(t) = nuevo {
        p.edited_message = texto(t).into();
    }
    let mut m = wa::Message::default();
    m.protocol_message = p.into();
    m
}

fn fuente(chat: &str, de: &str, otra: Option<&str>, propio: bool) -> MessageSource {
    let otra = otra.map(|o| o.parse().unwrap());
    let (recipient_alt, sender_alt) = if propio { (otra, None) } else { (None, otra) };
    MessageSource {
        chat: chat.parse().unwrap(),
        sender: de.parse().unwrap(),
        is_from_me: propio,
        is_group: chat.ends_with("@g.us"),
        recipient_alt,
        sender_alt,
        ..Default::default()
    }
}

fn llega(id: &str, s: MessageSource, m: wa::Message) -> InboundMessage {
    let i = MessageInfo {
        id: id.into(),
        source: s,
        timestamp: time::from_secs(1_700_000_000).unwrap(),
        push_name: "Ana Perfil".into(),
        ..Default::default()
    };
    InboundMessage::builder().message(Arc::new(m)).info(Arc::new(i)).build()
}

async fn preparar(nombre: &str) -> PgPool {
    let b = comun::base(nombre).await;
    comun::sql(
        &b,
        "INSERT INTO empresas (nombre) VALUES ('A'), ('B');
         INSERT INTO conexiones (empresa_id, canal, nombre) VALUES (1, 'whatsapp', 'a'), (2, 'whatsapp', 'b')",
    )
    .await
    .unwrap();
    b
}

type Fila = (String, bool, String, Option<String>, bool, bool, Option<String>);
async fn mensajes(b: &PgPool) -> Vec<Fila> {
    sqlx::query_as(
        "SELECT id_externo, propio, autor_externo, texto, editado_en IS NOT NULL, eliminado_en IS NOT NULL, estado_entrega
         FROM mensajes ORDER BY id",
    )
    .fetch_all(b)
    .await
    .unwrap()
}

async fn cuenta(b: &PgPool, tabla: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {tabla}"))).fetch_one(b).await.unwrap()
}

#[tokio::test]
async fn una_persona_es_una_sola_conversacion_aunque_cambie_de_direccion() {
    let b = preparar("vivo_persona").await;
    let lote = [
        llega("1", fuente(LID, "900000000000001:7@lid", Some(TEL), false), texto("hola")),
        llega("2", fuente(TEL, "15559999999@s.whatsapp.net", Some(LID), true), texto("respuesta")),
        llega("3", fuente(TEL, TEL, None, false), texto("gracias")),
    ];
    assert_eq!(vivo::guardar(&b, 1, 1, &lote).await.unwrap(), 3);
    assert_eq!(vivo::guardar(&b, 1, 1, &lote).await.unwrap(), 0, "WhatsApp puede entregarlos otra vez");
    assert_eq!((cuenta(&b, "conversaciones").await, cuenta(&b, "contactos").await), (1, 1));
    let nombre: (String, String) =
        sqlx::query_as("SELECT nombre, nombre_origen FROM contactos").fetch_one(&b).await.unwrap();
    assert_eq!(nombre, ("Ana Perfil".into(), "perfil".into()));
    // El de la agenda manda sobre el de perfil.
    comun::sql(&b, "UPDATE contactos SET nombre = 'Ana Agenda', nombre_origen = 'agenda'").await.unwrap();
    vivo::guardar(&b, 1, 1, &[llega("4", fuente(TEL, TEL, None, false), texto("x"))]).await.unwrap();
    let nombre: String = sqlx::query_scalar("SELECT nombre FROM contactos").fetch_one(&b).await.unwrap();
    assert_eq!(nombre, "Ana Agenda");
}

#[tokio::test]
async fn editar_y_borrar_solo_lo_propio() {
    use wa::message::protocol_message::Type::{MESSAGE_EDIT, REVOKE};
    let b = preparar("vivo_corregir").await;
    let ella = || fuente(TEL, TEL, None, false);
    let yo = || fuente(TEL, "15559999999@s.whatsapp.net", None, true);
    vivo::guardar(&b, 1, 1, &[llega("1", ella(), texto("ola")), llega("2", yo(), texto("mío"))]).await.unwrap();
    vivo::guardar(
        &b,
        1,
        1,
        &[
            llega("e1", ella(), corrige(MESSAGE_EDIT, "1", Some("hola"))),
            llega("e2", ella(), corrige(MESSAGE_EDIT, "2", Some("cambiado por otra persona"))),
            llega("e3", ella(), corrige(REVOKE, "2", None)),
            llega("e4", ella(), corrige(REVOKE, "no existe", None)),
        ],
    )
    .await
    .unwrap();
    let v = mensajes(&b).await;
    assert_eq!(v[0], ("1".into(), false, "".into(), Some("hola".into()), true, false, None));
    assert_eq!(v[1], ("2".into(), true, "".into(), Some("mío".into()), false, false, None));
    assert_eq!(v.len(), 2, "una corrección no es un mensaje");

    vivo::guardar(&b, 1, 1, &[llega("e5", ella(), corrige(REVOKE, "1", None))]).await.unwrap();
    // Una edición que llega tarde no resucita lo borrado.
    vivo::guardar(&b, 1, 1, &[llega("e6", ella(), corrige(MESSAGE_EDIT, "1", Some("tarde")))]).await.unwrap();
    let v = mensajes(&b).await;
    assert!(v[0].5 && v[0].3.as_deref() == Some("hola"));
}

#[tokio::test]
async fn en_un_grupo_el_autor_coincide_con_el_del_historial() {
    let b = preparar("vivo_grupo").await;
    let mut clave = wa::MessageKey::default();
    clave.id = Some("1".into());
    clave.participant = Some("900000000000001:3@lid".into());
    let mut info = wa::WebMessageInfo::default();
    info.key = clave.into();
    info.message = texto("hola").into();
    let mut h = wa::HistorySyncMsg::default();
    h.message = info.into();
    let mut c = wa::Conversation::default();
    c.id = GRUPO.into();
    c.messages = vec![h];
    let mut lote = wa::HistorySync::default();
    lote.conversations = vec![c];
    historial::guardar(&b, 1, 1, &lote, Origen::Historial).await.unwrap();

    let de = |u: &str| fuente(GRUPO, u, None, false);
    let n = vivo::guardar(&b, 1, 1, &[llega("1", de(LID), texto("hola"))]).await.unwrap();
    assert_eq!(n, 0, "es el mismo mensaje");

    use wa::message::protocol_message::Type::REVOKE;
    let otra = "900000000000002@lid";
    vivo::guardar(&b, 1, 1, &[llega("r1", de(otra), corrige(REVOKE, "1", None))]).await.unwrap();
    assert!(!mensajes(&b).await[0].5, "otra persona no puede borrarlo");
    let mut admin = llega("r2", de(otra), corrige(REVOKE, "1", None));
    Arc::make_mut(&mut admin.info).edit = EditAttribute::AdminRevoke;
    vivo::guardar(&b, 1, 1, &[admin]).await.unwrap();
    assert!(mensajes(&b).await[0].5, "un administrador sí");
}

#[tokio::test]
async fn el_recibo_avanza_y_nunca_retrocede() {
    let b = preparar("vivo_recibos").await;
    let yo = || fuente(LID, "900000000000009@lid", Some(TEL), true);
    vivo::guardar(&b, 1, 1, &[llega("1", yo(), texto("a")), llega("2", yo(), texto("b"))]).await.unwrap();
    let recibo = |ids: &[&str], tipo| {
        Receipt::builder()
            .source(fuente(LID, LID, None, false))
            .message_ids(ids.iter().map(|i| (*i).into()).collect())
            .timestamp(time::from_secs(1_700_000_100).unwrap())
            .r#type(tipo)
            .offline(false)
            .build()
    };
    for (ids, tipo, cambian) in [
        (&["1", "2"][..], ReceiptType::Delivered, 2),
        (&["1"], ReceiptType::Read, 1),
        (&["1"], ReceiptType::Delivered, 0),
        (&["1"], ReceiptType::Retry, 0),
        (&["no existe"], ReceiptType::Read, 0),
    ] {
        assert_eq!(vivo::anotar_recibo(&b, 1, 1, &recibo(ids, tipo)).await.unwrap(), cambian);
    }
    assert_eq!(vivo::anotar_recibo(&b, 2, 2, &recibo(&["2"], ReceiptType::Read)).await.unwrap(), 0, "otra empresa");
    let v = mensajes(&b).await;
    assert_eq!((v[0].6.as_deref(), v[1].6.as_deref()), (Some("leido"), Some("entregado")));
}

#[tokio::test]
async fn lo_que_no_es_una_conversacion_se_omite() {
    let b = preparar("vivo_omitir").await;
    let mut reaccion = wa::Message::default();
    reaccion.reaction_message = wa::message::ReactionMessage::default().into();
    let lote = [
        llega("1", fuente("status@broadcast", TEL, None, false), texto("estado")),
        llega("2", fuente("120363000000000001@newsletter", TEL, None, false), texto("canal")),
        llega("3", fuente(TEL, TEL, None, false), reaccion),
    ];
    assert_eq!(vivo::guardar(&b, 1, 1, &lote).await.unwrap(), 0);
    assert_eq!(cuenta(&b, "conversaciones").await, 0);
}

#[tokio::test]
async fn la_reaccion_del_negocio_queda_en_el_mensaje_y_los_temporales_se_notan() {
    let b = preparar("vivo_reaccion").await;
    let reacciona = |emoji: &str| {
        let mut r = wa::message::ReactionMessage::default();
        r.text = Some(emoji.into());
        let mut k = wa::MessageKey::default();
        k.id = Some("1".into());
        r.key = k.into();
        let mut m = wa::Message::default();
        m.reaction_message = r.into();
        m
    };
    let mut temporal = wa::Message::default();
    let mut x = wa::message::ExtendedTextMessage::default();
    x.text = Some("hola".into());
    let mut c = wa::ContextInfo::default();
    c.expiration = Some(604_800);
    x.context_info = c.into();
    temporal.extended_text_message = x.into();
    assert_eq!(vivo::guardar(&b, 1, 1, &[llega("1", fuente(TEL, TEL, None, false), temporal)]).await.unwrap(), 1);
    assert_eq!(vivo::guardar(&b, 1, 1, &[llega("2", fuente(TEL, TEL, None, true), reacciona("🤝"))]).await.unwrap(), 0);
    let v: (Option<String>, Option<i32>) =
        sqlx::query_as("SELECT m.reaccion, c.temporal_s FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id").fetch_one(&b).await.unwrap();
    assert_eq!(v, (Some("🤝".into()), Some(604_800)));
    // La del propio cliente no es una respuesta nuestra.
    vivo::guardar(&b, 1, 1, &[llega("3", fuente(TEL, TEL, None, true), reacciona("")), llega("4", fuente(TEL, TEL, None, false), reacciona("👍"))]).await.unwrap();
    let r: Option<String> = sqlx::query_scalar("SELECT reaccion FROM mensajes").fetch_one(&b).await.unwrap();
    assert_eq!(r, None);
}

#[tokio::test]
async fn una_edicion_sin_su_original_se_guarda_como_mensaje() {
    use wa::message::protocol_message::Type::MESSAGE_EDIT;
    let b = preparar("vivo_edicion_suelta").await;
    let e = [llega("e1", fuente(TEL, TEL, None, false), corrige(MESSAGE_EDIT, "1", Some("así quedó")))];
    assert_eq!(vivo::guardar(&b, 1, 1, &e).await.unwrap(), 1);
    assert_eq!(vivo::guardar(&b, 1, 1, &e).await.unwrap(), 0);
    let v = mensajes(&b).await;
    assert_eq!((v.len(), v[0].0.as_str(), v[0].3.as_deref()), (1, "1", Some("así quedó")));
}

#[tokio::test]
async fn lo_que_no_se_pudo_leer_queda_anotado_en_su_conversacion() {
    let b = preparar("vivo_ilegible").await;
    let m = |chat, id| llega(id, fuente(chat, TEL, None, false), texto("el contenido"));
    let oculto = async |x: &InboundMessage, que| vivo::guardar_ilegible(&b, 1, 1, &x.info, que).await.unwrap();
    assert!(oculto(&m(TEL, "1"), UnavailableType::Unknown).await);
    assert!(oculto(&m(TEL, "2"), UnavailableType::ViewOnce).await);
    assert!(!oculto(&m("status@broadcast", "3"), UnavailableType::Unknown).await, "un estado no es una conversación");
    let tipos = async || {
        sqlx::query_scalar::<_, String>("SELECT tipo FROM mensajes ORDER BY id_externo").fetch_all(&b).await.unwrap()
    };
    assert_eq!(tipos().await, ["sin_descifrar", "una_vez"]);
    // El cliente lo volvió a mandar a pedido de la librería, con el mismo identificador.
    assert_eq!(vivo::guardar(&b, 1, 1, &[m(TEL, "1")]).await.unwrap(), 1);
    assert_eq!(tipos().await, ["texto", "una_vez"]);
}
