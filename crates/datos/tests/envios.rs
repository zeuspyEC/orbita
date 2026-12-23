//! La única puerta de salida, contra un PostgreSQL temporal y un canal fingido: `bash pruebas.sh`. Solo datos inventados.

mod comun;

use std::cell::RefCell;

use orbita_datos::envios::{self, Envio, Respuesta, Tropiezo, despachar, reintentar, responder};
use orbita_datos::mensajes::{self, Entrega, Identidad, Nuevo, Origen, guardar};
use orbita_datos::sesiones::{Persona, Rol};
use orbita_datos::sqlx::{self, PgPool};

fn quien(empresa: i64, usuario: i64, rol: Rol) -> Persona {
    Persona { empresa, usuario, rol, nombre: "Prueba".into() }
}

fn del_cliente(id: &str) -> Nuevo {
    Nuevo {
        identidad: Identidad::Externa(id.into()),
        autor: String::new(),
        propio: false,
        tipo: "texto".into(),
        texto: Some("hola".into()),
        enviado_en: Some(1_700_000_000),
    }
}

/// Conversación 1: el cliente escribió. 2: nunca escribió. 3: grupo. 4: de otro vendedor. Responder, encendido.
async fn preparar(nombre: &str) -> PgPool {
    let b = comun::base(nombre).await;
    comun::sql(
        &b,
        "INSERT INTO empresas (nombre) VALUES ('A'), ('B');
         INSERT INTO usuarios (empresa_id, nombre, correo, clave_hash, rol) VALUES
           (1, 'Dueño', 'a@prueba', 'x', 'dueno'), (1, 'Vende', 'v@prueba', 'x', 'vendedor'), (2, 'Otra', 'b@prueba', 'x', 'dueno');
         INSERT INTO conexiones (empresa_id, canal, nombre) VALUES (1, 'whatsapp', 'a');
         INSERT INTO conversaciones (empresa_id, conexion_id, id_externo, tipo, estado, responsable_id) VALUES
           (1, 1, 'c1', 'individual', 'esperando', NULL), (1, 1, 'c2', 'individual', 'esperando', NULL),
           (1, 1, 'c3', 'grupo', 'esperando', NULL), (1, 1, 'c4', 'individual', 'atendiendo', 1)",
    )
    .await
    .unwrap();
    for c in [1, 3, 4] {
        guardar(&b, 1, c, Origen::Historial, &[del_cliente("x")]).await.unwrap();
    }
    b
}

async fn encender(b: &PgPool) {
    assert!(envios::permitir(b, &quien(1, 1, Rol::Dueno), 1, true).await.unwrap());
}

async fn entrega(b: &PgPool, m: i64) -> (String, Option<String>) {
    sqlx::query_as("SELECT estado_entrega, motivo_fallo FROM mensajes WHERE id = $1").bind(m).fetch_one(b).await.unwrap()
}

fn id(r: Respuesta) -> i64 {
    match r {
        Respuesta::EnCola(m) => m,
        o => panic!("{o:?}"),
    }
}

#[tokio::test]
async fn solo_sale_lo_permitido() {
    let b = preparar("env_permiso").await;
    let d = quien(1, 1, Rol::Dueno);
    let no = |r: sqlx::Result<Respuesta>| matches!(r.unwrap(), Respuesta::NoCorresponde(_));
    assert!(no(responder(&b, &d, 1, "A1", "hola", None).await), "apagado de fábrica");
    assert!(!envios::permitir(&b, &quien(1, 2, Rol::Vendedor), 1, true).await.unwrap(), "solo el dueño enciende");
    assert!(!envios::permitir(&b, &quien(2, 3, Rol::Dueno), 1, true).await.unwrap(), "ni otra empresa");
    encender(&b).await;
    assert!(no(responder(&b, &d, 2, "A1", "hola", None).await), "nunca escribió");
    assert!(no(responder(&b, &d, 3, "A1", "hola", None).await), "grupo");
    assert!(no(responder(&b, &d, 1, "A1", " \n ", None).await), "vacío");
    assert!(no(responder(&b, &d, 1, "A1", &"x".repeat(envios::MAXIMO + 1), None).await), "largo");
    assert_eq!(responder(&b, &quien(1, 2, Rol::Vendedor), 4, "A1", "hola", None).await.unwrap(), Respuesta::NoExiste);
    assert_eq!(responder(&b, &quien(2, 3, Rol::Dueno), 1, "A1", "hola", None).await.unwrap(), Respuesta::NoExiste);
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM tareas").fetch_one(&b).await.unwrap();
    assert_eq!(n, 0, "ningún rechazo deja algo en la cola");
    // El chat con el propio número: ahí nadie más escribe, y se puede usar para probar.
    comun::sql(&b, "UPDATE conexiones SET cuenta = '593990000000'; UPDATE conversaciones SET id_externo = '593990000000@s.whatsapp.net' WHERE id = 2")
        .await
        .unwrap();
    assert!(matches!(responder(&b, &d, 2, "A2", "prueba", None).await.unwrap(), Respuesta::EnCola(_)), "el chat propio sí");
}

#[tokio::test]
async fn un_mensaje_sale_una_vez_con_su_identificador() {
    let b = preparar("env_una_vez").await;
    encender(&b).await;
    let d = quien(1, 1, Rol::Dueno);
    // Doble pulsación y pedido repetido tras un corte, a la vez.
    let (x, y, z) =
        tokio::join!(responder(&b, &d, 1, "A1", " hola ", None), responder(&b, &d, 1, "A1", "hola", None), responder(&b, &d, 1, "A1", "hola", None));
    let m = id(x.unwrap());
    assert_eq!((id(y.unwrap()), id(z.unwrap())), (m, m));
    let estado: (String, Option<i64>) =
        sqlx::query_as("SELECT estado, responsable_id FROM conversaciones WHERE id = 1").fetch_one(&b).await.unwrap();
    assert_eq!(estado, ("atendiendo".into(), Some(1)), "quien contesta la atiende");

    let salio = RefCell::new(vec![]);
    while despachar(&b, 1, false, async |e: Envio| {
        salio.borrow_mut().push(e);
        Ok(())
    })
    .await
    .unwrap()
    {}
    assert_eq!(*salio.borrow(), [Envio { mensaje: m, chat: "c1".into(), id: "A1".into(), texto: "hola".into(), archivo: None, cita: None }]);
    assert_eq!(entrega(&b, m).await, ("enviado".into(), None));
    let acciones: Vec<String> = sqlx::query_scalar("SELECT accion FROM auditoria ORDER BY id").fetch_all(&b).await.unwrap();
    assert_eq!(acciones, ["permitir_responder", "responder", "tomar"]);
}

#[tokio::test]
async fn un_rechazo_se_dice_y_un_tropiezo_se_repite_tres_veces() {
    let b = preparar("env_tropiezos").await;
    encender(&b).await;
    let d = quien(1, 1, Rol::Dueno);
    let m = id(responder(&b, &d, 1, "A1", "uno", None).await.unwrap());
    despachar(&b, 1, false, async |_| Err(Tropiezo::Rechazado("no quiso".into()))).await.unwrap();
    assert_eq!(entrega(&b, m).await, ("fallido".into(), Some("no quiso".into())));
    assert!(!despachar(&b, 1, false, async |_| Ok(())).await.unwrap(), "no se repite solo");

    // La persona lo pide de nuevo, dos veces seguidas.
    reintentar(&b, &d, m).await.unwrap();
    reintentar(&b, &d, m).await.unwrap();
    for n in 1..=3 {
        assert_eq!(entrega(&b, m).await.0, "pendiente", "intento {n}");
        comun::sql(&b, "UPDATE tareas SET disponible_en = now()").await.unwrap();
        let v = despachar(&b, 1, false, async |e: Envio| {
            assert_eq!(e.id, "A1", "siempre el mismo identificador");
            Err(Tropiezo::Pasajero("sin respuesta".into()))
        });
        assert!(v.await.unwrap());
    }
    assert_eq!(entrega(&b, m).await, ("fallido".into(), Some("sin respuesta".into())));
    assert_eq!(reintentar(&b, &quien(2, 3, Rol::Dueno), m).await.unwrap(), Respuesta::NoExiste);
}

#[tokio::test]
async fn si_el_programa_se_corta_se_repite_y_no_queda_pendiente_para_siempre() {
    let b = preparar("env_corte").await;
    encender(&b).await;
    let m = id(responder(&b, &quien(1, 1, Rol::Dueno), 1, "A1", "uno", None).await.unwrap());
    for n in 1..=3 {
        // El proceso muere con el mensaje tomado y sin respuesta.
        let tomado = tokio::sync::Notify::new();
        let aviso = &tomado;
        tokio::select! {
            _ = despachar(&b, 1, false, async |_| {
                aviso.notify_one();
                std::future::pending().await
            }) => panic!("intento {n}: no había nada que tomar"),
            () = aviso.notified() => {}
        }
        assert!(!despachar(&b, 1, false, async |_| Ok(())).await.unwrap(), "mientras dura el plazo nadie más lo toma");
        comun::sql(&b, "UPDATE tareas SET vence_en = now() - interval '1 second'").await.unwrap();
    }
    assert!(!despachar(&b, 1, false, async |_| Ok(())).await.unwrap());
    assert_eq!(entrega(&b, m).await.0, "fallido");
}

#[tokio::test]
async fn lo_viejo_y_lo_apagado_no_salen() {
    let b = preparar("env_viejo").await;
    encender(&b).await;
    let d = quien(1, 1, Rol::Dueno);
    let m = id(responder(&b, &d, 1, "A1", "uno", None).await.unwrap());
    comun::sql(&b, "UPDATE mensajes SET enviado_en = now() - interval '11 minutes' WHERE enviado_por IS NOT NULL").await.unwrap();
    let nunca = async |_| panic!("no debía salir");
    despachar(&b, 1, false, nunca).await.unwrap();
    assert_eq!(entrega(&b, m).await.0, "fallido");

    let m = id(responder(&b, &d, 1, "A2", "dos", None).await.unwrap());
    envios::permitir(&b, &d, 1, false).await.unwrap();
    despachar(&b, 1, false, nunca).await.unwrap();
    assert_eq!(entrega(&b, m).await.0, "fallido");

    // Se entregó, pero la respuesta se perdió: no sale otra vez.
    encender(&b).await;
    let m = id(responder(&b, &d, 1, "A3", "tres", None).await.unwrap());
    mensajes::anotar_entrega(&b, 1, 1, &["A3".into()], Entrega::Leido).await.unwrap();
    despachar(&b, 1, false, nunca).await.unwrap();
    assert_eq!(entrega(&b, m).await.0, "leido");
}

#[tokio::test]
async fn hay_un_tope_por_minuto() {
    let b = preparar("env_tope").await;
    encender(&b).await;
    let d = quien(1, 1, Rol::Dueno);
    for n in 0..20 {
        id(responder(&b, &d, 1, &format!("A{n}"), "x", None).await.unwrap());
    }
    assert!(matches!(responder(&b, &d, 1, "B", "x", None).await.unwrap(), Respuesta::NoCorresponde(_)));
    assert!(matches!(responder(&b, &d, 4, "B", "x", None).await.unwrap(), Respuesta::NoCorresponde(_)), "es por número, no por chat");
}

#[tokio::test]
async fn lo_ilegible_ocupa_su_lugar_hasta_que_llega_el_contenido() {
    let b = preparar("env_ilegible").await;
    let oculto = Nuevo { tipo: mensajes::SIN_DESCIFRAR.into(), texto: None, ..del_cliente("i") };
    assert_eq!(guardar(&b, 1, 1, Origen::EnVivo, std::slice::from_ref(&oculto)).await.unwrap().nuevos, 1);
    assert_eq!(guardar(&b, 1, 1, Origen::EnVivo, &[del_cliente("i")]).await.unwrap().nuevos, 1);
    assert_eq!(guardar(&b, 1, 1, Origen::EnVivo, &[oculto]).await.unwrap().nuevos, 0, "no vuelve a taparlo");
    let v: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT tipo, texto FROM mensajes WHERE id_externo = 'i'").fetch_all(&b).await.unwrap();
    assert_eq!(v, [("texto".into(), Some("hola".into()))]);
}
