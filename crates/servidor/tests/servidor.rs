//! El servidor completo contra un PostgreSQL temporal: `bash pruebas.sh`. Solo datos inventados.

#[path = "../../datos/tests/comun/mod.rs"]
mod comun;
mod ayuda;

use std::net::SocketAddr;
use std::time::Duration;

use ayuda::*;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use orbita_datos::archivos;
use orbita_datos::respuestas;
use orbita_datos::vinculacion;
use orbita_datos::mensajes::{self, Identidad, Nuevo, Origen};
use orbita_datos::sqlx::{self, PgPool};
use orbita_servidor::{Carpetas, rutas};
use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::{self, Message, client::IntoClientRequest};
use tower::ServiceExt;

#[tokio::test]
async fn sin_sesion_no_se_ve_nada() {
    let b = preparar("srv_sin_sesion").await;
    let a = app(&b).await;
    for ruta in ["/api/yo", "/api/contadores", "/api/conversaciones", "/api/conversaciones/1/mensajes", "/api/vivo"] {
        for galleta in ["", "orbita=", "orbita=inventada", "otra=1"] {
            let (codigo, _) = pedir(&a, ruta, galleta).await;
            assert_eq!(codigo, StatusCode::UNAUTHORIZED, "{ruta} con «{galleta}»");
        }
    }
    let (codigo, v) = pedir(&a, "/api/salud", "").await;
    assert_eq!((codigo, v["version"].as_str()), (StatusCode::OK, Some(env!("CARGO_PKG_VERSION"))));
}

#[tokio::test]
async fn entrar_salir_y_vencer() {
    let b = preparar("srv_entrar").await;
    let a = app(&b).await;
    let (codigo, galleta, _) = intentar(&a, " A@PRUEBA ", CLAVE).await;
    assert_eq!(codigo, StatusCode::OK);
    let galleta = galleta.unwrap();
    assert!(galleta.contains("HttpOnly") && galleta.contains("SameSite=Strict"));
    let g = galleta.split(';').next().unwrap();
    assert_eq!(pedir(&a, "/api/yo", g).await.1, json!({ "nombre": "Dueño A", "rol": "dueno" }));

    // Lo guardado en la base no sirve para entrar.
    let guardada: Vec<u8> = sqlx::query_scalar("SELECT huella FROM sesiones").fetch_one(&b).await.unwrap();
    let hexa: String = guardada.iter().map(|x| format!("{x:02x}")).collect();
    assert_eq!(pedir(&a, "/api/yo", &format!("orbita={hexa}")).await.0, StatusCode::UNAUTHORIZED);

    let salir = Request::post("/api/salir").header(header::COOKIE, g).body(Body::empty()).unwrap();
    assert_eq!(a.clone().oneshot(salir).await.unwrap().status(), StatusCode::OK);
    assert_eq!(pedir(&a, "/api/yo", g).await.0, StatusCode::UNAUTHORIZED);

    for orden in [
        "UPDATE sesiones SET vence_en = now() - interval '1 second'",
        "UPDATE usuarios SET activo = false WHERE id = 1",
    ] {
        let g = entrar(&a, "a@prueba").await;
        assert_eq!(pedir(&a, "/api/yo", &g).await.0, StatusCode::OK);
        comun::sql(&b, orden).await.unwrap();
        assert_eq!(pedir(&a, "/api/yo", &g).await.0, StatusCode::UNAUTHORIZED, "{orden}");
    }
}

#[tokio::test]
async fn un_correo_inexistente_responde_igual_y_los_intentos_se_frenan() {
    let b = preparar("srv_freno").await;
    let a = app(&b).await;
    let malo = intentar(&a, "a@prueba", "equivocada").await;
    assert_eq!(malo.0, StatusCode::UNAUTHORIZED);
    assert_eq!(malo, intentar(&a, "nadie@prueba", "equivocada").await);
    for _ in 0..4 {
        intentar(&a, "a@prueba", "equivocada").await;
    }
    assert_eq!(intentar(&a, "a@prueba", CLAVE).await.0, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(intentar(&a, "v1@prueba", CLAVE).await.0, StatusCode::OK);
}

#[tokio::test]
async fn cada_quien_ve_solo_lo_suyo() {
    let b = preparar("srv_aislar").await;
    for c in 1..=4 {
        mensajes::guardar(&b, 1, c, Origen::Historial, &[m("x", Some(c))]).await.unwrap();
    }
    mensajes::guardar(&b, 2, 5, Origen::Historial, &[m("x", Some(5))]).await.unwrap();
    let a = app(&b).await;
    let casos: [(&str, &[i64]); 4] =
        [("a@prueba", &[1, 2, 3, 4]), ("v1@prueba", &[1, 2, 4]), ("v2@prueba", &[1, 3, 4]), ("b@prueba", &[5])];
    for (correo, visibles) in casos {
        let g = entrar(&a, correo).await;
        let mut vistas = vec![];
        for v in ["esperando", "atendiendo", "resueltas", "grupos"] {
            let (_, r) = pedir(&a, &format!("/api/conversaciones?vista={v}"), &g).await;
            vistas.extend(r["conversaciones"].as_array().unwrap().iter().map(|c| c["id"].as_i64().unwrap()));
        }
        vistas.sort_unstable();
        assert_eq!(vistas, visibles, "{correo}");
        for id in 1..=6 {
            let esperado = if visibles.contains(&id) { StatusCode::OK } else { StatusCode::NOT_FOUND };
            let (codigo, _) = pedir(&a, &format!("/api/conversaciones/{id}/mensajes"), &g).await;
            assert_eq!(codigo, esperado, "{correo} pide {id}");
        }
        let (_, n) = pedir(&a, "/api/contadores", &g).await;
        let suma: i64 = n.as_object().unwrap().iter().filter(|(k, _)| !["modo", "ayuda", "listos", "sinPdf"].contains(&k.as_str())).map(|(_, x)| x.as_i64().unwrap()).sum();
        assert_eq!(suma, visibles.len() as i64, "los contadores coinciden con la lista");
    }
}

async fn atender(a: &Router, g: &str, id: i64, accion: &str, desde: &str) -> (StatusCode, Value) {
    let r = Request::post(format!("/api/conversaciones/{id}/{accion}"))
        .header(header::COOKIE, g)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "desde": desde }).to_string()))
        .unwrap();
    let r = a.clone().oneshot(r).await.unwrap();
    let codigo = r.status();
    let cuerpo = to_bytes(r.into_body(), 1 << 20).await.unwrap();
    (codigo, serde_json::from_slice(&cuerpo).unwrap_or(Value::Null))
}

#[tokio::test]
async fn atender_cambia_estado_responsable_y_auditoria() {
    let b = preparar("srv_atender").await;
    let a = app(&b).await;
    let (d, v1, v2, otra) = (
        entrar(&a, "a@prueba").await,
        entrar(&a, "v1@prueba").await,
        entrar(&a, "v2@prueba").await,
        entrar(&a, "b@prueba").await,
    );
    assert_eq!(atender(&a, "", 1, "tomar", "esperando").await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(atender(&a, &otra, 1, "tomar", "esperando").await.0, StatusCode::NOT_FOUND);
    assert_eq!(atender(&a, &v1, 3, "resolver", "atendiendo").await.0, StatusCode::NOT_FOUND, "es del vendedor 2");
    assert_eq!(atender(&a, &v1, 1, "borrar", "esperando").await.0, StatusCode::NOT_FOUND);
    assert_eq!(atender(&a, &v1, 4, "tomar", "esperando").await.0, StatusCode::CONFLICT, "un grupo no se toma");

    // Dos a la vez: gana uno solo, y el otro deja de verla.
    let (x, y) = tokio::join!(atender(&a, &v1, 1, "tomar", "esperando"), atender(&a, &v2, 1, "tomar", "esperando"));
    let mut codigos = [x.0, y.0];
    codigos.sort();
    assert_eq!(codigos, [StatusCode::OK, StatusCode::NOT_FOUND]);
    let (gana, pierde) = if x.0 == StatusCode::OK { (&v1, &v2) } else { (&v2, &v1) };
    let (_, c) = pedir(&a, "/api/conversaciones/1", gana).await;
    assert_eq!((c["estado"].as_str(), c["mia"].as_bool()), (Some("atendiendo"), Some(true)));
    assert_eq!(pedir(&a, "/api/conversaciones/1", pierde).await.0, StatusCode::NOT_FOUND);

    // Pulsar dos veces, o con la pantalla atrasada, no cambia nada.
    assert_eq!(atender(&a, gana, 1, "tomar", "atendiendo").await.0, StatusCode::CONFLICT);
    assert_eq!(atender(&a, gana, 1, "resolver", "esperando").await.0, StatusCode::CONFLICT);

    let (_, c) = atender(&a, gana, 1, "resolver", "atendiendo").await;
    assert_eq!((c["estado"].as_str(), c["mia"].as_bool()), (Some("resuelta"), Some(true)));
    let (_, c) = atender(&a, &d, 1, "tomar", "resuelta").await;
    assert_eq!((c["estado"].as_str(), c["responsable"].as_str()), (Some("atendiendo"), Some("Dueño A")));
    let (_, c) = atender(&a, &d, 1, "devolver", "atendiendo").await;
    assert_eq!((c["estado"].as_str(), c["responsable"].as_str()), (Some("esperando"), None));

    let acciones: Vec<String> = sqlx::query_scalar("SELECT accion FROM auditoria ORDER BY id").fetch_all(&b).await.unwrap();
    assert_eq!(acciones, ["tomar", "resolver", "tomar", "devolver"], "solo queda lo que sí ocurrió");
}

#[tokio::test]
async fn si_el_cliente_vuelve_a_escribir_se_reabre() {
    let b = preparar("srv_reabrir").await;
    let a = app(&b).await;
    let v1 = entrar(&a, "v1@prueba").await;
    let estado = async || pedir(&a, "/api/conversaciones/2", &v1).await.1["estado"].as_str().unwrap().to_owned();
    let mut propio = m("propio", Some(1));
    propio.propio = true;
    atender(&a, &v1, 2, "resolver", "atendiendo").await;
    mensajes::guardar(&b, 1, 2, Origen::Historial, &[m("viejo", Some(1))]).await.unwrap();
    mensajes::guardar(&b, 1, 2, Origen::EnVivo, &[propio, m("viejo", Some(1))]).await.unwrap();
    assert_eq!(estado().await, "resuelta", "ni el historial, ni lo propio, ni lo repetido reabren");
    mensajes::guardar(&b, 1, 2, Origen::EnVivo, &[m("nuevo", Some(2))]).await.unwrap();
    assert_eq!(estado().await, "esperando");
    // Y quien la estaba atendiendo no la pierde porque el cliente siga escribiendo.
    atender(&a, &v1, 2, "tomar", "esperando").await;
    mensajes::guardar(&b, 1, 2, Origen::EnVivo, &[m("otro", Some(3))]).await.unwrap();
    assert_eq!(estado().await, "atendiendo");
}

#[tokio::test]
async fn buscar_respeta_empresa_y_permiso() {
    let b = preparar("srv_buscar").await;
    comun::sql(
        &b,
        "INSERT INTO contactos (empresa_id, nombre, nombre_origen)
         VALUES (1, 'José Ñandú', 'manual'), (1, 'JOSÉ ÁVILA', 'manual'), (2, 'Jose B', 'manual');
         INSERT INTO identidades (empresa_id, contacto_id, canal, tipo, valor) VALUES
           (1, 1, 'whatsapp', 'telefono', '999000001'), (1, 2, 'whatsapp', 'telefono', '999000002'),
           (2, 3, 'whatsapp', 'telefono', '999000003');
         UPDATE conversaciones SET contacto_id = id - 1 WHERE id IN (2, 3);
         UPDATE conversaciones SET contacto_id = 3 WHERE id = 5",
    )
    .await
    .unwrap();
    let a = app(&b).await;
    // «%» y «_» son texto normal, y una comilla no rompe la consulta.
    let casos: [(&str, &str, &[i64]); 9] = [
        ("a@prueba", "jose", &[2, 3]), ("v1@prueba", "jose", &[2]), ("v2@prueba", "JOS%C3%89", &[3]),
        ("b@prueba", "jose", &[5]), ("a@prueba", "nandu", &[2]), ("a@prueba", "999%20000-00", &[2, 3]),
        ("v1@prueba", "999000002", &[]), ("a@prueba", "%25", &[]), ("a@prueba", "'%20OR%201=1--", &[]),
    ];
    for (correo, texto, esperado) in casos {
        let g = entrar(&a, correo).await;
        let (codigo, r) = pedir(&a, &format!("/api/conversaciones?buscar={texto}"), &g).await;
        assert_eq!(codigo, StatusCode::OK, "{texto}");
        let mut ids: Vec<_> =
            r["conversaciones"].as_array().unwrap().iter().map(|c| c["id"].as_i64().unwrap()).collect();
        ids.sort_unstable();
        assert_eq!(ids, esperado, "{correo} busca {texto}");
    }
}

#[tokio::test]
async fn toda_respuesta_lleva_las_cabeceras_de_seguridad() {
    let b = preparar("srv_cabeceras").await;
    let a = app(&b).await;
    for ruta in ["/", "/api/yo", "/no-existe", "/../Cargo.toml"] {
        let r = a.clone().oneshot(Request::get(ruta).body(Body::empty()).unwrap()).await.unwrap();
        let h = r.headers();
        assert_eq!(h[header::CACHE_CONTROL], "no-store", "{ruta}");
        assert_eq!(h[header::X_FRAME_OPTIONS], "DENY");
        assert!(h[header::CONTENT_SECURITY_POLICY].to_str().unwrap().starts_with("default-src 'self'"));
        if ruta != "/" {
            assert!(r.status().is_client_error(), "{ruta}");
        }
    }
}

#[tokio::test]
async fn las_paginas_no_repiten_ni_se_saltan_nada() {
    let b = preparar("srv_paginas").await;
    // Fechas repetidas y ausentes a propósito: es donde falla una paginación descuidada.
    let lote: Vec<_> = (0..23).map(|i| m(&format!("m{i}"), (i % 5 != 0).then_some(1000 + i / 4))).collect();
    mensajes::guardar(&b, 1, 1, Origen::Historial, &lote).await.unwrap();
    comun::sql(
        &b,
        "INSERT INTO conversaciones (empresa_id, conexion_id, id_externo, tipo, estado, ultimo_mensaje_en)
         SELECT 1, 1, 'p' || n, 'individual', 'resuelta', CASE WHEN n % 4 > 0 THEN to_timestamp(n / 3) END
         FROM generate_series(1, 23) n",
    )
    .await
    .unwrap();
    let a = app(&b).await;
    let g = entrar(&a, "a@prueba").await;
    for (ruta, clave) in [
        ("/api/conversaciones/1/mensajes?cantidad=4", "mensajes"),
        ("/api/conversaciones?vista=resueltas&cantidad=4", "conversaciones"),
    ] {
        let (mut ids, mut cursor) = (vec![], String::new());
        for _ in 0..10 {
            let (codigo, r) = pedir(&a, &format!("{ruta}{cursor}"), &g).await;
            assert_eq!(codigo, StatusCode::OK);
            ids.extend(r[clave].as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()));
            match r["siguiente"].as_str() {
                Some(c) => cursor = format!("&cursor={c}"),
                None => break,
            }
        }
        let entero = pedir(&a, &ruta.replace("cantidad=4", "cantidad=200"), &g).await.1;
        let todos: Vec<_> = entero[clave].as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()).collect();
        assert_eq!((ids.len(), &ids), (23, &todos), "{clave}");
    }
    for malo in ["x", "1", "1:", ":", "99999999999999999999:1", "9000000000000000000:1"] {
        let (codigo, _) = pedir(&a, &format!("/api/conversaciones?cursor={malo}"), &g).await;
        assert_eq!(codigo, StatusCode::BAD_REQUEST, "{malo}");
    }
}

type Vivo = tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>;

async fn abrir_vivo(d: SocketAddr, galleta: &str, origen: Option<&str>) -> Result<Vivo, Box<tungstenite::Error>> {
    let mut r = format!("ws://{d}/api/vivo").into_client_request()?;
    r.headers_mut().insert(header::COOKIE, galleta.parse().unwrap());
    if let Some(o) = origen {
        r.headers_mut().insert(header::ORIGIN, o.parse().unwrap());
    }
    let s = tokio::net::TcpStream::connect(d).await.unwrap();
    Ok(tokio_tungstenite::client_async(r, s).await?.0)
}

/// Siguiente aviso, sin contar las señales de vida. `None` si se cerró.
async fn aviso(v: &mut Vivo) -> Option<Value> {
    loop {
        let m = tokio::time::timeout(Duration::from_secs(10), v.next()).await.expect("no llegó ningún aviso");
        match m? {
            Ok(Message::Text(t)) => return Some(serde_json::from_str(&t).unwrap()),
            Ok(Message::Close(_)) | Err(_) => return None,
            _ => {}
        }
    }
}

#[tokio::test]
async fn el_tiempo_real_respeta_empresa_permiso_y_sesion() {
    let b = preparar("srv_vivo").await;
    let a = app(&b).await;
    let puerto = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let d = puerto.local_addr().unwrap();
    let servicio = a.clone();
    tokio::spawn(async move { axum::serve(puerto, servicio).await.unwrap() });

    assert!(abrir_vivo(d, "orbita=inventada", None).await.is_err());
    let (g1, gb) = (entrar(&a, "v1@prueba").await, entrar(&a, "b@prueba").await);
    assert!(abrir_vivo(d, &g1, Some("https://otra.prueba")).await.is_err(), "otra página no entra");
    let mut v1 = abrir_vivo(d, &g1, Some(&format!("http://{d}"))).await.unwrap();
    let mut vb = abrir_vivo(d, &gb, None).await.unwrap();

    // 3 es de otro vendedor y 5 de otra empresa: el primer aviso que ve cada uno es el suyo.
    let guardar = |empresa, conv, id: &'static str| {
        let b = b.clone();
        async move { mensajes::guardar(&b, empresa, conv, Origen::EnVivo, &[m(id, Some(1))]).await.unwrap() }
    };
    guardar(1, 3, "a").await;
    guardar(2, 5, "b").await;
    guardar(1, 2, "c").await;
    assert_eq!(aviso(&mut v1).await, Some(json!({ "tipo": "cambio", "conversacion": 2 })));
    assert_eq!(aviso(&mut vb).await, Some(json!({ "tipo": "cambio", "conversacion": 5 })));

    // Repetir lo mismo no avisa: el siguiente aviso es el del mensaje nuevo.
    guardar(1, 2, "c").await;
    guardar(1, 1, "d").await;
    assert_eq!(aviso(&mut v1).await, Some(json!({ "tipo": "cambio", "conversacion": 1 })));

    // Otra persona toma la 1: a quien deja de verla se le pide recargar, sin decirle cuál.
    let g2 = entrar(&a, "v2@prueba").await;
    assert_eq!(atender(&a, &g2, 1, "tomar", "esperando").await.0, StatusCode::OK);
    assert_eq!(aviso(&mut v1).await, Some(json!({ "tipo": "recargar" })));

    // Con la sesión vencida, el siguiente cambio cierra la conexión en vez de entregarse.
    comun::sql(&b, "UPDATE sesiones SET vence_en = now() - interval '1 second' WHERE usuario_id = 2").await.unwrap();
    guardar(1, 2, "e").await;
    assert_eq!(aviso(&mut v1).await, None);
    guardar(2, 5, "f").await;
    assert_eq!(aviso(&mut vb).await, Some(json!({ "tipo": "cambio", "conversacion": 5 })), "los demás siguen");
}

#[tokio::test]
async fn el_estado_de_la_conexion_avisa_y_nota_un_conector_caido() {
    use orbita_datos::conexiones::{Estado, latir};
    let b = preparar("srv_conexion").await;
    let a = app(&b).await;
    let puerto = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let d = puerto.local_addr().unwrap();
    let servicio = a.clone();
    tokio::spawn(async move { axum::serve(puerto, servicio).await.unwrap() });
    let (ga, gb) = (entrar(&a, "a@prueba").await, entrar(&a, "b@prueba").await);
    assert_eq!(pedir(&a, "/api/conexiones", "").await.0, StatusCode::UNAUTHORIZED);
    let mut va = abrir_vivo(d, &ga, None).await.unwrap();
    let mut vb = abrir_vivo(d, &gb, None).await.unwrap();

    latir(&b, 1, Estado::Conectada, None).await.unwrap();
    assert_eq!(aviso(&mut va).await, Some(json!({ "tipo": "conexion" })));
    let estado = async |g: &str| pedir(&a, "/api/conexiones", g).await.1["conexiones"].clone();
    let va_a = estado(&ga).await;
    assert_eq!((va_a.as_array().unwrap().len(), &va_a[0]["estado"]), (1, &json!("conectada")));
    assert_eq!(estado(&gb).await[0]["nombre"], "b", "cada empresa ve solo lo suyo");

    // Un latido más no es una novedad: el siguiente aviso es el del mensaje.
    latir(&b, 1, Estado::Conectada, None).await.unwrap();
    mensajes::guardar(&b, 1, 1, Origen::EnVivo, &[m("x", Some(1))]).await.unwrap();
    assert_eq!(aviso(&mut va).await, Some(json!({ "tipo": "cambio", "conversacion": 1 })));

    // Se cayó sin despedirse: la base aún dice «conectada», pero no se le cree.
    comun::sql(&b, "UPDATE conexiones SET latido_en = now() - interval '1 minute' WHERE id = 1").await.unwrap();
    let caida = estado(&ga).await;
    assert_eq!((&caida[0]["estado"], &caida[0]["motivo"]), (&json!("desconectada"), &json!("El conector no da señales")));
    // Al volver, avisa aunque el estado escrito sea el mismo.
    latir(&b, 1, Estado::Conectada, None).await.unwrap();
    assert_eq!(aviso(&mut va).await, Some(json!({ "tipo": "conexion" })));
    mensajes::guardar(&b, 2, 5, Origen::EnVivo, &[m("y", Some(1))]).await.unwrap();
    let primero = aviso(&mut vb).await;
    assert_eq!(primero, Some(json!({ "tipo": "cambio", "conversacion": 5 })), "lo de la otra empresa no le llegó");
}

#[tokio::test]
async fn dice_que_pide_el_cliente_desde_la_ultima_respuesta() {
    let b = preparar("srv_pide").await;
    let a = app(&b).await;
    let g = entrar(&a, "a@prueba").await;
    let msj = |id: &str, propio, tipo: &str, texto: &str, en| Nuevo {
        identidad: Identidad::Externa(id.into()),
        autor: String::new(),
        propio,
        tipo: tipo.into(),
        texto: (!texto.is_empty()).then(|| texto.into()),
        enviado_en: Some(en),
    };
    let pide = async || pedir(&a, "/api/conversaciones/1/mensajes", &g).await.1["pide"].clone();
    assert_eq!(pide().await, Value::Null, "sin mensajes");
    let v = [
        msj("1", false, "texto", "tienen fotos?", 10),
        msj("2", true, "texto", "Sí, claro", 20),
        msj("3", false, "texto", "cuánto", 30),
        msj("4", false, "texto", "cuesta?", 31),
        msj("5", false, "audio", "", 32),
        msj("6", false, "texto", "tengo 3 mil", 33),
    ];
    mensajes::guardar(&b, 1, 1, Origen::EnVivo, &v).await.unwrap();
    let r = pide().await;
    assert_eq!(r["intenciones"], json!(["presupuesto", "precio"]), "lo ya contestado (fotos) no cuenta");
    assert_eq!((&r["presupuesto"], &r["audios"]), (&json!({ "min": null, "max": 3000 }), &json!(1)));
    mensajes::guardar(&b, 1, 1, Origen::EnVivo, &[msj("7", true, "texto", "Cuesta 2900", 40)]).await.unwrap();
    assert_eq!(pide().await, Value::Null, "ya se le respondió");
}

#[tokio::test]
async fn responder_exige_sesion_permiso_y_no_repite() {
    let b = preparar("srv_responder").await;
    mensajes::guardar(&b, 1, 1, Origen::EnVivo, &[m("x", Some(10))]).await.unwrap();
    let a = app(&b).await;
    let (d, v, otra) = (entrar(&a, "a@prueba").await, entrar(&a, "v1@prueba").await, entrar(&a, "b@prueba").await);
    let escrito = |clave: &str| json!({ "clave": clave, "texto": "Sí, sigue disponible" });
    let (uno, permiso) = ("/api/conversaciones/1/mensajes", "/api/conexiones/1/responder");
    let clave = "0123456789abcdef";
    assert_eq!(enviar(&a, uno, "", escrito(clave)).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(enviar(&a, uno, &d, escrito(clave)).await.0, StatusCode::BAD_REQUEST, "apagado de fábrica");
    for g in [&v, &otra] {
        assert_eq!(enviar(&a, permiso, g, json!({ "permitir": true })).await.0, StatusCode::NOT_FOUND);
    }
    assert_eq!(enviar(&a, permiso, &d, json!({ "permitir": true })).await.0, StatusCode::OK);
    assert_eq!(enviar(&a, uno, &otra, escrito(clave)).await.0, StatusCode::NOT_FOUND);
    assert_eq!(enviar(&a, uno, &d, escrito("corta")).await.0, StatusCode::BAD_REQUEST);
    let (codigo, r) = enviar(&a, uno, &d, escrito(clave)).await;
    assert_eq!(codigo, StatusCode::OK);
    assert_eq!(enviar(&a, uno, &d, escrito(clave)).await, (StatusCode::OK, r.clone()), "el mismo pedido, el mismo mensaje");

    let (_, c) = pedir(&a, "/api/conversaciones/1", &d).await;
    assert_eq!((&c["estado"], &c["mia"], &c["envia"]), (&json!("atendiendo"), &json!(true), &json!(true)));
    let (_, l) = pedir(&a, uno, &d).await;
    assert_eq!((l["mensajes"].as_array().unwrap().len(), &l["mensajes"][0]["entrega"]), (2, &json!("pendiente")));
    assert_eq!(l["pide"], Value::Null);
    let externo: String = sqlx::query_scalar("SELECT id_externo FROM mensajes WHERE enviado_por = 1").fetch_one(&b).await.unwrap();
    assert!(externo.len() == 22 && externo.starts_with("3EB0"), "{externo}");
    let otra_vez = format!("/api/mensajes/{}/reintentar", r["id"]);
    assert_eq!(enviar(&a, &otra_vez, &v, json!({})).await.0, StatusCode::NOT_FOUND, "ahora es del dueño");
}

#[tokio::test]
async fn propone_las_respuestas_del_negocio_sin_enviar_nada() {
    let b = preparar("srv_propone").await;
    let a = app(&b).await;
    let (d, v, otra) = (entrar(&a, "a@prueba").await, entrar(&a, "v1@prueba").await, entrar(&a, "b@prueba").await);
    let r = "/api/respuestas";
    let nueva = |tema: &str, texto: &str| json!({ "id": null, "tema": tema, "texto": texto });
    assert_eq!(enviar(&a, r, "", nueva("precio", "x")).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(enviar(&a, r, &v, nueva("precio", "x")).await.0, StatusCode::NOT_FOUND, "solo el dueño las cambia");
    for (tema, texto) in [("otro", "x"), ("precio", " \n "), ("precio", &*"x".repeat(1001))] {
        assert_eq!(enviar(&a, r, &d, nueva(tema, texto)).await.0, StatusCode::BAD_REQUEST, "{tema}");
    }
    let (codigo, uno) = enviar(&a, r, &d, nueva("precio", " Cuesta 2900 ")).await;
    assert_eq!((codigo, &uno["texto"]), (StatusCode::OK, &json!("Cuesta 2900")));
    assert_eq!(enviar(&a, r, &d, nueva("precio", "Cuesta 2900")).await.0, StatusCode::BAD_REQUEST, "repetida");
    enviar(&a, r, &d, nueva("fotos", "Se las mando")).await;
    enviar(&a, r, &otra, nueva("precio", "De la otra empresa")).await;
    assert_eq!(pedir(&a, r, &v).await.1["respuestas"].as_array().unwrap().len(), 2, "un vendedor las lee");

    let ruta = "/api/conversaciones/1/mensajes";
    let llega = async |id: &str, tipo: &str, texto: Option<&str>, en| {
        let n = Nuevo { identidad: Identidad::Externa(id.into()), tipo: tipo.into(), texto: texto.map(Into::into), ..m(id, Some(en)) };
        mensajes::guardar(&b, 1, 1, Origen::EnVivo, &[n]).await.unwrap();
    };
    let propuestas = async || pedir(&a, ruta, &d).await.1["pide"]["propuestas"].clone();
    llega("p1", "texto", Some("Hola, cuál es el precio? me manda fotos"), 10).await;
    assert_eq!(propuestas().await, json!(["Cuesta 2900 Se las mando"]));
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM mensajes WHERE propio").fetch_one(&b).await.unwrap();
    assert_eq!(n, 0, "proponer no escribe ni envía");

    // Cambiar y quitar: ni con el identificador de otra empresa.
    let cambio = json!({ "id": uno["id"], "tema": "precio", "texto": "Cuesta 2800" });
    assert_eq!(enviar(&a, r, &otra, cambio.clone()).await.0, StatusCode::NOT_FOUND);
    assert_eq!(enviar(&a, r, &d, cambio).await.0, StatusCode::OK);
    assert_eq!(propuestas().await, json!(["Cuesta 2800 Se las mando"]));
    let quitar = format!("{r}/{}/quitar", uno["id"]);
    for g in [&otra, &v] {
        assert_eq!(enviar(&a, &quitar, g, json!({})).await.0, StatusCode::NOT_FOUND);
    }
    assert_eq!(enviar(&a, &quitar, &d, json!({})).await.0, StatusCode::OK);
    assert_eq!(enviar(&a, &quitar, &d, json!({})).await.0, StatusCode::NOT_FOUND, "ya no está");
    assert_eq!(propuestas().await, json!(["Se las mando"]));

    llega("p2", "audio", None, 20).await;
    assert_eq!(propuestas().await, json!([]), "con un audio sin escuchar no se sabe qué pidió");
    let anotado: Vec<String> =
        sqlx::query_scalar("SELECT detalle::text FROM auditoria WHERE entidad = 'respuesta'").fetch_all(&b).await.unwrap();
    assert!(anotado.len() == 5 && anotado.iter().all(|t| !t.contains("Cuesta")), "{anotado:?}");
}

/// Lo que pide la aplicación del teléfono: de quién es, a qué número llamarlo y solo lo del dueño.
#[tokio::test]
async fn los_avisos_del_telefono() {
    let b = preparar("srv_avisos").await;
    let a = app(&b).await;
    let (dueno, vende) = (entrar(&a, "a@prueba").await, entrar(&a, "v1@prueba").await);
    mensajes::guardar(&b, 1, 1, Origen::EnVivo, &[m("ultimo precio?", Some(1))]).await.unwrap();
    comun::sql(
        &b,
        "INSERT INTO contactos (empresa_id, nombre, nombre_origen) VALUES (1, 'Cliente Inventado', 'manual');
         INSERT INTO identidades (empresa_id, contacto_id, canal, ambito, tipo, valor) SELECT 1, max(id), 'whatsapp', '', 'telefono', '593990000001' FROM contactos;
         UPDATE conversaciones SET contacto_id = (SELECT max(id) FROM contactos) WHERE id = 1;
         INSERT INTO avisos (empresa_id, conversacion_id, mensaje_id, nivel, texto) SELECT 1, 1, max(id), 3, 'Quiere negociar' FROM mensajes",
    )
    .await
    .unwrap();
    let (codigo, v) = pedir(&a, "/api/avisos?desde=0", &dueno).await;
    assert_eq!((codigo, v[0]["telefono"].as_str(), v[0]["cliente"].as_str(), v[0]["visto"].as_bool()), (StatusCode::OK, Some("593990000001"), Some("Cliente Inventado"), Some(false)), "{v}");
    let id = v[0]["id"].as_i64().unwrap();
    assert_eq!(pedir(&a, &format!("/api/avisos?desde={id}"), &dueno).await.1, json!([]), "ya lo tiene");
    assert_eq!(pedir(&a, "/api/avisos?desde=900", &dueno).await.1.as_array().unwrap().len(), 1, "la PC volvió a una copia anterior: se empieza de nuevo");
    assert_eq!(pedir(&a, "/api/avisos?desde=0", &vende).await, (StatusCode::OK, json!([])), "no son para un vendedor");
    assert_eq!(pedir(&a, "/api/avisos?desde=0", "").await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(pedir(&a, "/api/aplicacion", &dueno).await.1, json!({ "version": null }));
    assert_eq!(pedir(&a, "/api/aplicacion/Orbita.apk", &dueno).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn importar_respuestas_no_duplica_y_es_todo_o_nada() {
    let b = preparar("srv_importa_resp").await;
    let v = |n: usize| (0..n).map(|i| ("precio".to_owned(), format!("R{i}"))).collect::<Vec<_>>();
    assert_eq!(respuestas::importar(&b, 1, &v(3)).await.unwrap(), 3);
    assert_eq!(respuestas::importar(&b, 1, &v(4)).await.unwrap(), 1, "solo la que faltaba");
    assert!(respuestas::importar(&b, 1, &v(501)).await.is_err());
    let mut mala = v(6);
    mala.push(("fotos".into(), " ".into()));
    assert!(respuestas::importar(&b, 1, &mala).await.is_err());
    assert_eq!(respuestas::listar(&b, 1).await.unwrap().len(), 4, "un fallo no deja nada a medias");
}

#[tokio::test]
async fn el_qr_solo_lo_ve_el_dueno_de_ese_numero() {
    let b = preparar("srv_qr").await;
    let a = app(&b).await;
    let (d, v, otra) = (entrar(&a, "a@prueba").await, entrar(&a, "v1@prueba").await, entrar(&a, "b@prueba").await);
    let r = "/api/conexiones/1/vincular";
    let qr = json!({ "telefono": null });
    for (g, codigo) in [("", StatusCode::UNAUTHORIZED), (&*v, StatusCode::NOT_FOUND), (&*otra, StatusCode::NOT_FOUND)] {
        assert_eq!(enviar(&a, r, g, qr.clone()).await.0, codigo);
        assert_eq!(enviar(&a, "/api/conexiones/1/quitar", g, json!({})).await.0, codigo);
    }
    assert_eq!(enviar(&a, "/api/conexiones", &v, json!({ "nombre": "x" })).await.0, StatusCode::NOT_FOUND);
    assert_eq!(enviar(&a, r, &d, qr).await.0, StatusCode::OK);
    let i = vinculacion::tomar(&b, 1).await.unwrap().unwrap().intento;
    vinculacion::publicar(&b, i, vinculacion::Clave::Qr("inventado"), 20).await.unwrap();
    for g in [&v, &otra] {
        assert_eq!(pedir(&a, r, g).await.1["vinculacion"], Value::Null);
    }
    let (_, visto) = pedir(&a, r, &d).await;
    let q = &visto["vinculacion"]["qr"];
    assert_eq!(q["lado"], json!(21));
    // La esquina de todo QR: siete cuadros negros seguidos, y uno solo a cada lado en la fila siguiente.
    let trazo = q["trazo"].as_str().unwrap();
    assert!(trazo.starts_with("M0 0h7v1h-7z") && trazo.contains("M0 1h1v1h-1z") && trazo.contains("M6 1h1v1h-1z"), "{trazo}");
    assert!(!visto.to_string().contains("inventado"), "el texto del QR no sale de otra forma");
}

#[tokio::test]
async fn los_archivos_exigen_permiso_y_no_ejecutan_nada() {
    let b = preparar("srv_archivos").await;
    let a = app(&b).await;
    let (d, otra) = (entrar(&a, "a@prueba").await, entrar(&a, "b@prueba").await);
    let m: i64 = sqlx::query_scalar(
        "INSERT INTO mensajes (empresa_id, conversacion_id, origen, id_externo, tipo, propio)
         SELECT 1, min(id), 'historial', 'ARCH', 'documento', false FROM conversaciones WHERE empresa_id = 1 RETURNING id",
    )
    .fetch_one(&b)
    .await
    .unwrap();
    sqlx::query("INSERT INTO archivos (empresa_id, mensaje_id, mime, nombre) VALUES (1, $1, 'image/svg+xml', $2)")
        .bind(m)
        .bind("ñ\".svg")
        .execute(&b)
        .await
        .unwrap();
    let r = format!("/api/mensajes/{m}/archivo");
    let bajar = format!("/api/mensajes/{m}/descargar");
    assert_eq!(pedir(&a, &r, &d).await.0, StatusCode::NOT_FOUND, "todavía no está en la PC");
    assert_eq!(enviar(&a, &bajar, &otra, json!({})).await.0, StatusCode::NOT_FOUND);
    assert_eq!(enviar(&a, &bajar, &d, json!({})).await.0, StatusCode::OK);

    std::fs::create_dir_all(carpeta_archivos().join("ab")).unwrap();
    std::fs::write(carpeta_archivos().join("ab/abc"), b"0123456789").unwrap();
    let id: i64 = sqlx::query_scalar("SELECT id FROM archivos").fetch_one(&b).await.unwrap();
    archivos::listo(&b, id, "ab/abc", 10).await.unwrap();
    let ver = async |galleta: &str, tramo: Option<&str>| {
        let mut p = Request::get(&r).header("cookie", galleta);
        if let Some(t) = tramo {
            p = p.header("range", t);
        }
        a.clone().oneshot(p.body(Body::empty()).unwrap()).await.unwrap()
    };
    let cabecera = |x: &axum::response::Response, n: &str| x.headers()[n].to_str().unwrap().to_owned();
    assert_eq!(ver("", None).await.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(ver(&otra, None).await.status(), StatusCode::NOT_FOUND);
    let x = ver(&d, None).await;
    assert_eq!(x.status(), StatusCode::OK);
    assert_eq!(cabecera(&x, "content-type"), "application/octet-stream");
    assert_eq!(cabecera(&x, "content-disposition"), "attachment; filename*=UTF-8''%C3%B1%22.svg");
    assert_eq!(cabecera(&x, "x-content-type-options"), "nosniff");
    let x = ver(&d, Some("bytes=2-4")).await;
    assert_eq!((x.status(), cabecera(&x, "content-range")), (StatusCode::PARTIAL_CONTENT, "bytes 2-4/10".into()));
    assert_eq!(&axum::body::to_bytes(x.into_body(), 99).await.unwrap()[..], b"234");

    // Si la carpeta se pierde, vuelve a quedar por descargar en vez de mostrarse rota para siempre.
    std::fs::remove_dir_all(carpeta_archivos()).unwrap();
    assert_eq!(ver(&d, None).await.status(), StatusCode::NOT_FOUND);
    let estado: String = sqlx::query_scalar("SELECT estado FROM archivos").fetch_one(&b).await.unwrap();
    assert_eq!(estado, "pendiente");
}

#[tokio::test]
async fn la_primera_cuenta_se_crea_una_sola_vez_y_solo_en_esta_pc() {
    let b = comun::base("srv_estreno").await;
    let a = app(&b).await;
    let pide = async |a: &Router, host: &str, cuerpo: Option<Value>| {
        let r = Request::builder().uri("/api/estreno").header(header::HOST, host).header(header::CONTENT_TYPE, "application/json");
        let r = match cuerpo {
            Some(c) => r.method("POST").body(Body::from(c.to_string())),
            None => r.body(Body::empty()),
        };
        let r = a.clone().oneshot(r.unwrap()).await.unwrap();
        let galleta = r.headers().get(header::SET_COOKIE).map(|v| v.to_str().unwrap().split(';').next().unwrap().to_owned());
        let codigo = r.status();
        let c = to_bytes(r.into_body(), 1 << 20).await.unwrap();
        (codigo, galleta, serde_json::from_slice::<Value>(&c).unwrap())
    };
    let datos = |correo: &str, clave: &str| json!({ "empresa": " Mi negocio ", "nombre": "Yo", "correo": correo, "clave": clave });
    let aqui = "127.0.0.1:18100";
    assert_eq!(pide(&a, aqui, None).await.2["estreno"], true);

    // Ni una página ajena que apunte aquí, ni una instalación publicada en internet.
    let publica = rutas(b.clone(), Carpetas::default(), true).await.unwrap();
    for (a, host) in [(&a, "malo.ejemplo:18100"), (&a, ""), (&publica, aqui)] {
        assert_eq!(pide(a, host, None).await.2["estreno"], false, "{host}");
        assert_eq!(pide(a, host, Some(datos("x@x", CLAVE))).await.0, StatusCode::NOT_FOUND, "{host}");
    }
    for malo in [datos("sin arroba", CLAVE), datos("@", CLAVE), datos("a@b", "corta"), json!({ "empresa": " ", "nombre": "Yo", "correo": "a@b", "clave": CLAVE })] {
        assert_eq!(pide(&a, aqui, Some(malo)).await.0, StatusCode::BAD_REQUEST);
    }
    assert!(sesiones_vacias(&b).await, "nada a medias");

    // Dos a la vez: gana una sola.
    let (x, y) = tokio::join!(pide(&a, aqui, Some(datos("a@b", CLAVE))), pide(&a, aqui, Some(datos("c@d", CLAVE))));
    let bien: Vec<_> = [x, y].into_iter().filter(|r| r.0 == StatusCode::OK).collect();
    assert_eq!(bien.len(), 1);
    let g = bien[0].1.clone().unwrap();
    assert_eq!(pedir(&a, "/api/yo", &g).await.1, json!({ "nombre": "Yo", "rol": "dueno" }));
    assert_eq!(pide(&a, aqui, None).await.2["estreno"], false);
    assert_eq!(pide(&a, aqui, Some(datos("e@f", CLAVE))).await.0, StatusCode::NOT_FOUND);
    let cuantas: (i64, i64) =
        sqlx::query_as("SELECT (SELECT count(*) FROM empresas), (SELECT count(*) FROM usuarios)").fetch_one(&b).await.unwrap();
    assert_eq!(cuantas, (1, 1));
}

async fn sesiones_vacias(b: &PgPool) -> bool {
    orbita_datos::sesiones::sin_estrenar(b).await.unwrap()
}

/// Un catálogo de mentira en esta PC. Contesta lo que haya en `que`, y anota las claves que recibe con las fotos.
async fn catalogo_de_fuera() -> (String, std::sync::Arc<std::sync::Mutex<(u16, Value, Vec<String>)>>) {
    use axum::extract::State;
    use axum::http::HeaderMap;
    use axum::response::IntoResponse;
    use axum::routing::get;
    type Que = std::sync::Arc<std::sync::Mutex<(u16, Value, Vec<String>)>>;
    let que: Que = Default::default();
    let clave = |h: &HeaderMap| h.get("x-clave").map(|v| v.to_str().unwrap().to_owned());
    let a = Router::new()
        .route(
            "/catalogo",
            get(move |State(q): State<Que>, h: HeaderMap| async move {
                if clave(&h).as_deref() != Some("secreta") {
                    return StatusCode::UNAUTHORIZED.into_response();
                }
                let q = q.lock().unwrap();
                (StatusCode::from_u16(q.0).unwrap(), q.1.to_string()).into_response()
            }),
        )
        .route(
            "/fotos/{f}",
            get(move |State(q): State<Que>, axum::extract::Path(f): axum::extract::Path<String>, h: HeaderMap| async move {
                q.lock().unwrap().2.push(clave(&h).unwrap_or_default());
                if f == "buena.jpg" { b"\xff\xd8\xff una foto".to_vec() } else { b"<script>malo()</script>".to_vec() }
            }),
        )
        .with_state(que.clone());
    let p = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dir = format!("http://{}", p.local_addr().unwrap());
    tokio::spawn(async { axum::serve(p, a).await });
    (dir, que)
}

#[tokio::test]
async fn el_catalogo_de_fuera_se_lee_sin_perder_ni_filtrar_nada() {
    let b = preparar("srv_catalogo").await;
    let a = app(&b).await;
    let (dueno, vende, otra) = (entrar(&a, "a@prueba").await, entrar(&a, "v1@prueba").await, entrar(&a, "b@prueba").await);
    let (dir, que) = catalogo_de_fuera().await;
    let unidades = json!({
        "unidades": [
            { "placa": "TST0001", "marca": "Kia", "modelo": "Rio", "anio": 2018, "precio": 12900, "estado": "disponible" },
            { "placa": "TST0002", "marca": "Chevrolet", "modelo": "Aveo", "precio": 6800, "estado": "disponible" },
        ],
        "fotos": { "TST0001": [{ "url": "/fotos/buena.jpg" }, { "url": "/fotos/mala.jpg" }] },
    });
    *que.lock().unwrap() = (200, unidades.clone(), vec![]);
    let con = |clave: &str| json!({ "direccion": dir, "clave": clave });

    // Con la clave equivocada, o sin permiso, no queda nada guardado.
    let (c, v) = enviar(&a, "/api/catalogo/conectar", &dueno, con("otra")).await;
    assert_eq!((c, v["error"].as_str()), (StatusCode::BAD_GATEWAY, Some("La clave no es correcta")));
    assert_eq!(enviar(&a, "/api/catalogo/conectar", &vende, con("secreta")).await.0, StatusCode::NOT_FOUND);
    let (c, _) = enviar(&a, "/api/catalogo/conectar", &dueno, json!({ "direccion": "http://catalogo.invalid", "clave": "x" })).await;
    assert_eq!(c, StatusCode::BAD_REQUEST, "sin cifrar no");
    assert_eq!(pedir(&a, "/api/vehiculos", &dueno).await.1, json!({ "vehiculos": [], "fuente": null }));

    let (c, v) = enviar(&a, "/api/catalogo/conectar", &dueno, con("secreta")).await;
    assert_eq!((c, v["vehiculos"].as_array().unwrap().len()), (StatusCode::OK, 2));
    assert!(!v.to_string().contains("secreta"), "la clave no vuelve a la pantalla");
    let en_la_base: i64 = sqlx::query_scalar("SELECT count(*) FROM catalogos WHERE catalogos::text LIKE '%secreta%'").fetch_one(&b).await.unwrap();
    assert_eq!(en_la_base, 0);
    assert_eq!(pedir(&a, "/api/vehiculos", &vende).await.1["vehiculos"].as_array().unwrap().len(), 2, "quien vende lo consulta");
    assert_eq!(pedir(&a, "/api/vehiculos", &otra).await.1["vehiculos"], json!([]), "otra empresa no");

    // Las fotos se entregan solo si lo son, y la clave no sale con ellas.
    let (_, v) = pedir(&a, "/api/vehiculos", &dueno).await;
    let rio = v["vehiculos"].as_array().unwrap().iter().find(|x| x["nombre"] == "Kia Rio").unwrap().clone();
    let (buena, mala) = (rio["fotos"][0].as_str().unwrap(), rio["fotos"][1].as_str().unwrap());
    for (ruta, g, espera) in [(buena, &vende, StatusCode::OK), (mala, &dueno, StatusCode::NOT_FOUND), (buena, &otra, StatusCode::NOT_FOUND), (buena, &String::new(), StatusCode::UNAUTHORIZED)] {
        assert_eq!(pedir(&a, ruta, g).await.0, espera, "{ruta}");
    }
    assert!(que.lock().unwrap().2.iter().all(String::is_empty), "una foto no necesita la clave");

    // El cliente lo nombra: aparece en su conversación, con los datos del catálogo.
    mensajes::guardar(&b, 1, 1, Origen::EnVivo, &[Nuevo { texto: Some("Buenas, sigue el kia rio?".into()), ..m("K1", Some(1)) }]).await.unwrap();
    let (_, v) = pedir(&a, "/api/conversaciones/1/mensajes", &dueno).await;
    assert_eq!((v["vehiculos"][0]["ficha"].as_str(), v["vehiculos"][0]["por"].as_str()), (Some("Kia Rio 2018 · $12.900"), Some("nombrado")));

    // Lo de fuera no se cambia desde aquí; lo propio sí.
    let id = rio["id"].as_i64().unwrap();
    let propio = json!({ "id": null, "nombre": "Moto propia", "anio": null, "precio": 900, "kilometraje": "", "color": null, "transmision": null, "combustible": null, "detalle": null, "estado": "disponible" });
    let mut ajeno = propio.clone();
    ajeno["id"] = json!(id);
    assert_eq!(enviar(&a, "/api/vehiculos", &dueno, ajeno).await.0, StatusCode::NOT_FOUND);
    assert_eq!(enviar(&a, &format!("/api/vehiculos/{id}/quitar"), &dueno, json!({})).await.0, StatusCode::NOT_FOUND);
    assert_eq!(enviar(&a, "/api/vehiculos", &vende, propio.clone()).await.0, StatusCode::NOT_FOUND);
    assert_eq!(enviar(&a, "/api/vehiculos", &dueno, propio).await.0, StatusCode::OK);

    // Si falla o llega vacío, se conserva lo que había y se dice.
    for (codigo, cuerpo, dice) in [(530, json!({}), "apagado"), (200, json!({ "unidades": [] }), "vacío"), (200, json!("x"), "no es un catálogo")] {
        que.lock().unwrap().0 = codigo;
        que.lock().unwrap().1 = cuerpo;
        let (c, v) = enviar(&a, "/api/catalogo/leer", &dueno, json!({})).await;
        assert_eq!(c, StatusCode::BAD_GATEWAY);
        assert!(v["error"].as_str().unwrap().contains(dice), "{v}");
        let (_, v) = pedir(&a, "/api/vehiculos", &dueno).await;
        assert_eq!(v["vehiculos"].as_array().unwrap().len(), 3);
        assert!(v["fuente"]["motivo"].as_str().unwrap().contains(dice));
    }

    // Uno cambia y otro ya no está: se corrige y se retira, sin borrar ni repetir.
    let menos = json!({ "unidades": [{ "placa": "TST0001", "marca": "Kia", "modelo": "Rio", "anio": 2018, "precio": 11900, "estado": "reservado" }] });
    *que.lock().unwrap() = (200, menos, vec![]);
    let (_, v) = enviar(&a, "/api/catalogo/leer", &dueno, json!({})).await;
    assert_eq!((v["vehiculos"].as_array().unwrap().len(), &v["fuente"]["motivo"]), (2, &Value::Null));
    let filas: Vec<(String, i64)> = sqlx::query_as("SELECT estado, precio FROM vehiculos WHERE externo IS NOT NULL ORDER BY externo").fetch_all(&b).await.unwrap();
    assert_eq!(filas, [("reservado".into(), 11900), ("retirado".into(), 6800)]);

    // «De este se puede decir que se vendió» viene del catálogo. Si no lo trae, queda como estaba; si vuelve a estar a la venta, se borra.
    let rio = async |estado: &str, casillero: Option<bool>| {
        let mut u = json!({ "placa": "TST0001", "marca": "Kia", "modelo": "Rio", "anio": 2018, "precio": 11900, "estado": estado });
        if let Some(x) = casillero {
            u["decirVendido"] = json!(x);
        }
        *que.lock().unwrap() = (200, json!({ "unidades": [u] }), vec![]);
        let (_, v) = enviar(&a, "/api/catalogo/leer", &dueno, json!({})).await;
        let dice = v["vehiculos"].as_array().unwrap().iter().find(|x| x["nombre"] == "Kia Rio").unwrap()["diceVendido"].clone();
        let salio: bool = sqlx::query_scalar("SELECT salio_en IS NOT NULL FROM vehiculos WHERE externo = 'TST0001'").fetch_one(&b).await.unwrap();
        (dice == json!(true), salio)
    };
    assert_eq!(rio("reservado", Some(true)).await, (false, true), "reservado no es vendido");
    assert_eq!(rio("vendido", Some(false)).await, (false, true), "de fábrica se dice reservado");
    assert_eq!(rio("vendido", Some(true)).await, (true, true));
    assert_eq!(rio("vendido", None).await, (true, true), "su catálogo todavía no trae el casillero");
    assert_eq!(rio("disponible", None).await, (false, false));
    assert_eq!(rio("vendido", None).await, (false, true), "volver a venderlo no hereda lo de antes");

    let (_, v) = enviar(&a, "/api/catalogo/desconectar", &dueno, json!({})).await;
    assert_eq!((v["vehiculos"].as_array().unwrap().len(), &v["fuente"]), (1, &Value::Null), "lo propio se queda");
    assert!(!carpeta_archivos().join("secretos/catalogo-1.clave").exists(), "la clave se olvida");
}
