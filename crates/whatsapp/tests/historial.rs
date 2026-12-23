//! Lotes armados con el formato real de WhatsApp y contenido inventado, guardados en un PostgreSQL
//! temporal: `bash pruebas.sh`. No demuestran qué entrega un teléfono: eso es W-03.

#[path = "../../datos/tests/comun/mod.rs"]
mod comun;

use orbita_datos::bandeja::{self, Filtro};
use orbita_datos::sesiones::{Persona, Rol};
use orbita_datos::mensajes::{Identidad, Origen};
use orbita_datos::sqlx::{self, PgPool};
use orbita_whatsapp::historial::{Informe, guardar, traducir};
use orbita_whatsapp::lotes::{self, Lotes};
use whatsapp_rust::waproto::{codec, whatsapp as wa};

const TEL: &str = "15550000001@s.whatsapp.net";
const LID: &str = "900000000000001@lid";

fn msj(id: &str, propio: bool, autor: Option<&str>, fecha: u64, m: wa::Message) -> wa::HistorySyncMsg {
    let mut clave = wa::MessageKey::default();
    clave.id = Some(id.into());
    clave.from_me = Some(propio);
    clave.participant = autor.map(Into::into);
    let mut info = wa::WebMessageInfo::default();
    info.key = clave.into();
    info.message = m.into();
    info.message_timestamp = Some(fecha);
    let mut h = wa::HistorySyncMsg::default();
    h.message = info.into();
    h.msg_order_id = Some(fecha);
    h
}

fn texto(t: &str) -> wa::Message {
    let mut m = wa::Message::default();
    m.conversation = Some(t.into());
    m
}

fn chat(id: &str, mensajes: Vec<wa::HistorySyncMsg>) -> wa::Conversation {
    let mut c = wa::Conversation::default();
    c.id = id.into();
    c.messages = mensajes;
    c
}

fn lote(chats: Vec<wa::Conversation>) -> wa::HistorySync {
    let mut h = wa::HistorySync::default();
    h.conversations = chats;
    h
}

fn ejemplo() -> wa::HistorySync {
    let mut imagen = wa::Message::default();
    let mut i = wa::message::ImageMessage::default();
    i.caption = Some("pie".into());
    imagen.image_message = i.into();
    let mut reaccion = wa::Message::default();
    reaccion.reaction_message = wa::message::ReactionMessage::default().into();
    let mut raro = wa::Message::default();
    raro.event_message = wa::message::EventMessage::default().into();
    let mut persona = chat(
        TEL,
        // WhatsApp manda del más nuevo al más antiguo.
        vec![
            msj("5", false, None, 500, raro),
            msj("4", false, None, 400, wa::Message::default()),
            msj("3", false, None, 300, reaccion),
            msj("2", true, None, 200, imagen),
            msj("1", false, None, 100, texto("hola")),
        ],
    );
    persona.name = Some("Ana Pruebas".into());
    persona.lid_jid = Some(LID.into());
    lote(vec![
        persona,
        chat("120000000000000001@g.us", vec![
            msj("1", false, Some("900000000000002@lid"), 100, texto("a")),
            msj("1", false, Some("900000000000003@lid"), 100, texto("b")),
            msj("9", true, Some(LID), 110, texto("yo")),
        ]),
        chat("status@broadcast", vec![msj("1", false, None, 100, texto("estado"))]),
    ])
}

async fn preparar(nombre: &str) -> PgPool {
    let b = comun::base(nombre).await;
    comun::sql(
        &b,
        "INSERT INTO empresas (nombre) VALUES ('A');
         INSERT INTO conexiones (empresa_id, canal, nombre) VALUES (1, 'whatsapp', 'a')",
    )
    .await
    .unwrap();
    b
}

async fn cuenta(b: &PgPool, consulta: &'static str) -> i64 {
    sqlx::query_scalar(consulta).fetch_one(b).await.unwrap()
}

#[test]
fn traduce_tipos_autores_y_orden() {
    let t = traducir(&ejemplo());
    assert_eq!((t.chats.len(), t.chats_omitidos, t.mensajes_omitidos), (2, 1, 2));
    let tipos: Vec<_> = t.chats[0].mensajes.iter().map(|m| (m.tipo.as_str(), m.texto.as_deref())).collect();
    assert_eq!(tipos, [("texto", Some("hola")), ("imagen", Some("pie")), ("no_soportado", None)]);
    assert_eq!(t.chats[0].alias.len(), 2);
    let autores: Vec<_> = t.chats[1].mensajes.iter().map(|m| m.autor.as_str()).collect();
    assert_eq!(autores, ["900000000000002@lid", "900000000000003@lid", ""]);
}

#[tokio::test]
async fn guardar_dos_veces_no_duplica() {
    let b = preparar("wa_repetir").await;
    let h = ejemplo();
    let primero = guardar(&b, 1, 1, &h, Origen::Historial).await.unwrap();
    assert_eq!(primero, Informe { chats: 2, chats_omitidos: 1, nuevos: 6, repetidos: 0, mensajes_omitidos: 2, por_revisar: 0 });
    let otra = guardar(&b, 1, 1, &h, Origen::PorPedido).await.unwrap();
    assert_eq!((otra.nuevos, otra.repetidos), (0, 6));
    assert_eq!(cuenta(&b, "SELECT count(*) FROM conversaciones").await, 2);
    assert_eq!(cuenta(&b, "SELECT count(*) FROM contactos WHERE nombre = 'Ana Pruebas'").await, 1);
    assert_eq!(cuenta(&b, "SELECT count(*) FROM identidades").await, 2);
}

#[tokio::test]
async fn la_misma_persona_por_telefono_o_por_lid_es_una_conversacion() {
    let b = preparar("wa_lid").await;
    guardar(&b, 1, 1, &ejemplo(), Origen::Historial).await.unwrap();
    comun::sql(&b, "UPDATE contactos SET nombre = 'Puesto a mano', nombre_origen = 'manual'").await.unwrap();
    // Ahora el mismo chat llega con el LID y un nombre distinto.
    let mut c = chat(LID, vec![msj("1", false, None, 100, texto("hola")), msj("6", false, None, 600, texto("sigo"))]);
    c.name = Some("Otro".into());
    let i = guardar(&b, 1, 1, &lote(vec![c]), Origen::EnVivo).await.unwrap();
    assert_eq!((i.nuevos, i.repetidos, i.por_revisar), (1, 1, 0));
    assert_eq!(cuenta(&b, "SELECT count(*) FROM conversaciones WHERE tipo = 'individual'").await, 1);
    assert_eq!(cuenta(&b, "SELECT count(*) FROM contactos WHERE nombre = 'Puesto a mano'").await, 1);
}

#[tokio::test]
async fn dos_contactos_que_resultan_ser_uno_no_se_unen_solos() {
    let b = preparar("wa_revisar").await;
    let sueltos = lote(vec![chat(TEL, vec![msj("1", false, None, 1, texto("a"))]), chat(LID, vec![msj("2", false, None, 2, texto("b"))])]);
    guardar(&b, 1, 1, &sueltos, Origen::Historial).await.unwrap();
    assert_eq!(cuenta(&b, "SELECT count(*) FROM contactos").await, 2);
    let i = guardar(&b, 1, 1, &ejemplo(), Origen::Historial).await.unwrap();
    assert_eq!(i.por_revisar, 1);
    assert_eq!(cuenta(&b, "SELECT count(*) FROM contactos").await, 2, "nada se borra ni se une sin una persona");
}

#[tokio::test]
async fn a_la_vez_no_se_crea_dos_veces_a_la_misma_persona() {
    let b = preparar("wa_a_la_vez").await;
    let tareas: Vec<_> = (0..6)
        .map(|_| {
            let b = b.clone();
            tokio::spawn(async move { guardar(&b, 1, 1, &ejemplo(), Origen::Historial).await.unwrap().nuevos })
        })
        .collect();
    let mut nuevos = 0;
    for t in tareas {
        nuevos += t.await.unwrap();
    }
    assert_eq!((nuevos, cuenta(&b, "SELECT count(*) FROM contactos").await), (6, 1));
}

#[test]
fn el_lote_original_se_guarda_una_vez_y_se_vuelve_a_leer() {
    // Bloque zlib sin comprimir: mismo formato que manda el teléfono, sin añadir un compresor.
    let datos = codec::history_sync_to_vec(&ejemplo());
    let n = u16::try_from(datos.len()).unwrap();
    let (mut a, mut s) = (1u32, 0u32);
    for x in &datos {
        a = (a + u32::from(*x)) % 65_521;
        s = (s + a) % 65_521;
    }
    let mut z = vec![0x78, 0x01, 0x01];
    z.extend(n.to_le_bytes());
    z.extend((!n).to_le_bytes());
    z.extend(&datos);
    z.extend(((s << 16) | a).to_be_bytes());

    let carpeta = std::env::temp_dir().join(format!("orbita-lotes-{}", std::process::id()));
    let l = Lotes::abrir(carpeta.clone()).unwrap();
    let ruta = l.guardar(3, &z).unwrap();
    assert_eq!(l.guardar(3, &z).unwrap(), ruta);
    std::fs::write(carpeta.join("03-x.parcial"), b"a medias").unwrap();
    assert_eq!(l.listar().unwrap(), std::slice::from_ref(&ruta));
    assert_eq!(traducir(&lotes::leer(&ruta).unwrap()), traducir(&ejemplo()));
    std::fs::write(&ruta, &z[..z.len() / 2]).unwrap();
    assert!(lotes::leer(&ruta).is_err(), "un lote dañado se rechaza");
    std::fs::remove_dir_all(carpeta).unwrap();
}

#[test]
fn un_mensaje_editado_o_eliminado_no_se_pierde() {
    let edita = |id: &str, t: &str| {
        let mut clave = wa::MessageKey::default();
        clave.id = Some(id.into());
        let mut p = wa::message::ProtocolMessage::default();
        p.r#type = Some(wa::message::protocol_message::Type::MESSAGE_EDIT);
        p.key = clave.into();
        p.edited_message = texto(t).into();
        let mut m = wa::Message::default();
        m.protocol_message = p.into();
        m
    };
    let mut borrado = msj("d", false, None, 400, texto(""));
    let info = borrado.message.as_option_mut().unwrap();
    info.message = None.into();
    info.message_stub_type = Some(wa::web_message_info::StubType::REVOKE);
    let c = chat(TEL, vec![
        borrado,
        msj("e2", true, None, 300, edita("no vino", "así quedó")),
        msj("e1", true, None, 200, edita("1", "corregido")),
        msj("1", true, None, 100, texto("con error")),
    ]);
    let v = traducir(&lote(vec![c])).chats.remove(0).mensajes;
    let v: Vec<_> = v.iter().map(|m| (m.identidad.clone(), m.tipo.as_str(), m.texto.as_deref(), m.enviado_en)).collect();
    let id = |i: &str| Identidad::Externa(i.into());
    assert_eq!(v, [
        (id("1"), "texto", Some("corregido"), Some(100)),
        (id("no vino"), "texto", Some("así quedó"), Some(300)),
        (id("d"), "eliminado", None, Some(400)),
    ]);
}

#[tokio::test]
async fn anota_el_archivo_tambien_en_mensajes_que_ya_estaban() {
    let b = preparar("wa_adjuntos").await;
    let foto = |completa: bool| {
        let mut i = wa::message::ImageMessage::default();
        i.mimetype = Some("image/jpeg".into());
        if completa {
            i.direct_path = Some("/v/inventada".into());
            i.media_key = Some(vec![1; 32]);
            i.file_sha256 = Some(vec![2; 32]);
            i.file_enc_sha256 = Some(vec![3; 32]);
            i.file_length = Some(500);
            (i.width, i.height) = (Some(800), Some(600));
        }
        let mut m = wa::Message::default();
        m.image_message = i.into();
        lote(vec![chat(TEL, vec![msj("1", false, None, 100, m)])])
    };
    // Sin la clave no hay forma de bajarla: el mensaje se guarda igual.
    guardar(&b, 1, 1, &foto(false), Origen::Historial).await.unwrap();
    assert_eq!(cuenta(&b, "SELECT count(*) FROM archivos").await, 0);
    for _ in 0..2 {
        guardar(&b, 1, 1, &foto(true), Origen::Historial).await.unwrap();
    }
    assert_eq!(cuenta(&b, "SELECT count(*) FROM archivos WHERE bytes = 500 AND mime = 'image/jpeg' AND (ancho, alto) = (800, 600)").await, 1);
}

#[tokio::test]
async fn los_grupos_y_quienes_escriben_en_ellos_tienen_nombre() {
    let b = preparar("wa_nombres").await;
    let texto = |t: &str| {
        let mut m = wa::Message::default();
        m.conversation = Some(t.into());
        m
    };
    let (g, uno, otro) = ("120000000000000009@g.us", "111111111111111@lid", "222222222222222@lid");
    let mut grupo = chat(g, vec![msj("1", false, Some("111111111111111:3@lid"), 100, texto("a")), msj("2", false, Some(otro), 101, texto("b"))]);
    grupo.name = Some(" Proveedores ".into());
    let mut h = lote(vec![grupo, chat("333333333333333@lid", vec![msj("3", false, None, 100, texto("c"))])]);
    let perfil = |id: &str, n: &str| {
        let mut p = wa::Pushname::default();
        (p.id, p.pushname) = (Some(id.into()), Some(n.into()));
        p
    };
    // El segundo es además un contacto con nombre de agenda: manda ese. El cuarto no escribió en ningún grupo.
    h.pushnames = vec![perfil(uno, "Ana"), perfil(otro, "Perfil"), perfil("333333333333333@lid", "Directo"), perfil("444444444444444@lid", "Ajeno")];
    let mut agenda = chat(otro, vec![msj("4", false, None, 100, texto("d"))]);
    agenda.name = Some("De la agenda".into());
    h.conversations.push(agenda);
    for _ in 0..2 {
        guardar(&b, 1, 1, &h, Origen::Historial).await.unwrap();
    }
    assert_eq!(cuenta(&b, "SELECT count(*) FROM conversaciones WHERE nombre = 'Proveedores' AND tipo = 'grupo'").await, 1);
    assert_eq!(cuenta(&b, "SELECT count(*) FROM perfiles").await, 2, "de desconocidos no se guarda nada");
    assert!(!orbita_datos::grupos::falta_alguno(&b, 1).await.unwrap());
    let dueno = Persona { empresa: 1, usuario: 1, nombre: String::new(), rol: Rol::Dueno };
    let c = bandeja::conversaciones(&b, &dueno, 0, Filtro::Buscar("proveed"), None, 9).await.unwrap();
    assert_eq!(c[0].nombre.as_deref(), Some("Proveedores"), "se encuentra por su nombre");
    let m = bandeja::mensajes(&b, &dueno, c[0].id, None, 9).await.unwrap().unwrap();
    let nombres: Vec<_> = m.iter().map(|m| m.autor_nombre.as_deref()).collect();
    assert_eq!(nombres, [Some("De la agenda"), Some("Ana")]);
    // Cambió el nombre; uno vacío no lo quita.
    let cambio = |n: &str| [(g.to_owned(), n.to_owned())];
    assert_eq!(orbita_datos::grupos::nombrar(&b, 1, 1, &cambio("Otro")).await.unwrap(), 1);
    assert_eq!(orbita_datos::grupos::nombrar(&b, 1, 1, &cambio("  ")).await.unwrap(), 0);
    assert_eq!(orbita_datos::grupos::nombrar(&b, 2, 1, &cambio("De otra empresa")).await.unwrap(), 0);
}
