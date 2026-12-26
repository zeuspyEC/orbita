//! Responder solo y escribir a varios, de punta a punta: escribe un cliente, se decide y sale por la cola. Contra un
//! PostgreSQL temporal y un canal fingido: `bash pruebas.sh`. Solo datos inventados.

#[path = "../../datos/tests/comun/mod.rs"]
mod comun;
mod ayuda;

use std::cell::RefCell;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use ayuda::*;
use orbita_datos::contactos::{Alias, conversacion_individual};
use orbita_datos::envios::{self, Envio, despachar};
use orbita_datos::flujos::pendientes;
use orbita_datos::mensajes::{self, Nuevo, Origen};
use orbita_datos::sqlx::{self, PgPool};
use orbita_datos::voz;
use orbita_servidor::{Carpetas, campanas, cerebro, flujos, promesas, seguimiento};
use serde_json::{Value, json};
use tower::ServiceExt;

struct Negocio {
    b: PgPool,
    a: Router,
    dueno: String,
    c: Carpetas,
}

/// Abierto a toda hora, con las reglas de partida y dos vehículos. Responder está encendido; lo automático, no.
async fn negocio(nombre: &str) -> Negocio {
    orbita_servidor::flujos::SIN_FIESTAS.store(true, std::sync::atomic::Ordering::Relaxed);
    let b = preparar(nombre).await;
    comun::sql(
        &b,
        "INSERT INTO vehiculos (empresa_id, nombre, anio, precio, estado, llego_en) VALUES
           (1, 'Marca Cometa', 2016, 8900, 'disponible', 'epoch'), (1, 'Marca Lucero', 2012, 4300, 'vendido', 'epoch')",
    )
    .await
    .unwrap();
    let a = app(&b).await;
    let dueno = entrar(&a, "a@prueba").await;
    let carpeta = carpeta_archivos();
    let n = Negocio { b, a, dueno, c: Carpetas { archivos: Some(carpeta.clone()), secretos: Some(carpeta.join("secretos")), voz: None } };
    assert_eq!(n.pon("conexiones/1/responder", json!({ "permitir": true })).await.0, StatusCode::OK);
    assert_eq!(n.pon("flujos/empezar", json!({})).await.0, StatusCode::OK);
    comun::sql(&n.b, "UPDATE conexiones SET estado = 'conectada', latido_en = 'infinity' WHERE id = 1").await.unwrap();
    // Su catálogo de AutoPublicador, que es quien arma los PDF.
    let dir = autopublicador().await;
    comun::sql(&n.b, format!("INSERT INTO catalogos (empresa_id, direccion) VALUES (1, '{dir}')")).await.unwrap();
    // Todas usan el mismo archivo: escribirlo otra vez con las demás en marcha lo deja vacío un instante, y la que lo lee justo ahí falla.
    static UNA: std::sync::Once = std::sync::Once::new();
    UNA.call_once(|| {
        let secretos = carpeta.join("secretos");
        std::fs::create_dir_all(&secretos).unwrap();
        std::fs::write(secretos.join("catalogo-1.clave"), CLAVE).unwrap();
    });
    n
}

impl Negocio {
    async fn pon(&self, ruta: &str, cuerpo: Value) -> (StatusCode, Value) {
        enviar(&self.a, &format!("/api/{ruta}"), &self.dueno, cuerpo).await
    }
    async fn ve(&self, ruta: &str) -> Value {
        pedir(&self.a, &format!("/api/{ruta}"), &self.dueno).await.1
    }
    async fn modo(&self, modo: &str) {
        let mut a = self.ve("flujos").await["ajustes"].clone();
        for (k, v) in [("modo", json!(modo)), ("desde", json!(0)), ("hasta", json!(1440)), ("pausa", json!(0)), ("iniciativa_desde", json!(0)), ("iniciativa_hasta", json!(1440)),
            // Que no dependa de la hora en que corre la prueba.
            ("citas_desde", json!(0)), ("citas_hasta", json!(1440))] {
            a[k] = v;
        }
        let r = self.pon("flujos", a).await;
        assert_eq!(r.0, StatusCode::OK, "{}", r.1);
        // Como si llevara tiempo encendido.
        comun::sql(&self.b, "UPDATE flujos SET encendido_en = 'epoch', estrenado_en = 'epoch' WHERE modo = 'respondiendo'").await.unwrap();
    }
    async fn cliente(&self, n: u8) -> i64 {
        let telefono = format!("99900000000{n}");
        let alias = [Alias { tipo: "telefono".into(), valor: telefono.clone() }];
        conversacion_individual(&self.b, 1, 1, &format!("{telefono}@s.whatsapp.net"), &alias, Some("ana prueba")).await.unwrap().conversacion
    }
    /// Escribió hace un momento, y ya pasó la espera por si seguía.
    async fn escribe(&self, conversacion: i64, texto: &str) {
        self.mensaje(conversacion, texto, false).await;
    }
    async fn mensaje(&self, conversacion: i64, texto: &str, propio: bool) {
        // Segundos enteros, como los da WhatsApp. Sin «floor» se redondea y el mensaje queda en el futuro.
        let ahora: i64 = sqlx::query_scalar("SELECT floor(extract(epoch FROM now()))::bigint").fetch_one(&self.b).await.unwrap();
        let x = Nuevo { texto: Some(texto.into()), propio, ..m(&format!("{conversacion}{texto}"), Some(ahora)) };
        mensajes::guardar(&self.b, 1, conversacion, Origen::EnVivo, &[x]).await.unwrap();
        if !propio {
            comun::sql(&self.b, "UPDATE mensajes SET recibido_en = now() - interval '1 minute' WHERE NOT propio AND recibido_en > now() - interval '30 seconds'").await.unwrap();
        }
    }
    async fn ronda(&self) {
        flujos::ronda(&self.b, &self.c).await.unwrap();
    }
    /// Lo automático que sale, como lo haría el conector.
    async fn sale(&self) -> Vec<Envio> {
        let v = RefCell::new(vec![]);
        while despachar(&self.b, 1, true, async |e: Envio| {
            assert_eq!(envios::impide(&self.b, e.mensaje).await.unwrap(), None);
            v.borrow_mut().push(e);
            Ok(())
        })
        .await
        .unwrap()
        {}
        v.into_inner()
    }
    /// A quién le toca ahora un seguimiento, según la agenda que ve el dueño.
    async fn toca(&self) -> Vec<i64> {
        let ahora: i64 = sqlx::query_scalar("SELECT (extract(epoch FROM now()) * 1000)::bigint").fetch_one(&self.b).await.unwrap();
        let v = self.ve("seguimiento").await;
        v["sigue"].as_array().unwrap().iter().filter(|q| q["para"].as_i64().unwrap() <= ahora).map(|q| q["conversacion"].as_i64().unwrap()).collect()
    }
    async fn textos(&self) -> Vec<String> {
        // Una respuesta sale en varios mensajes seguidos: aquí cuenta como una, con sus textos juntos. Los archivos
        // que la acompañan se miran aparte.
        let mut r: Vec<(String, String)> = vec![];
        for e in self.sale().await {
            match r.last_mut() {
                Some((chat, t)) if *chat == e.chat => {
                    if !e.texto.is_empty() {
                        if !t.is_empty() {
                            t.push_str("\n\n");
                        }
                        t.push_str(&e.texto);
                    }
                }
                _ => r.push((e.chat, e.texto)),
            }
        }
        r.into_iter().map(|x| x.1).filter(|t| !t.is_empty()).collect()
    }
    /// Pasa el tiempo para todo lo que ya ocurrió. Lo enviado ya le llegó al teléfono.
    async fn pasan(&self, horas: i32) {
        comun::sql(&self.b, "UPDATE mensajes SET estado_entrega = 'entregado' WHERE estado_entrega = 'enviado'").await.unwrap();
        comun::sql(
            &self.b,
            format!(
                "UPDATE mensajes SET enviado_en = enviado_en - interval '{horas} hours', recibido_en = recibido_en - interval '{horas} hours';
                 UPDATE decisiones SET creada_en = creada_en - interval '{horas} hours';
                 UPDATE toques SET creado_en = creado_en - interval '{horas} hours';
                 UPDATE vehiculos SET llego_en = llego_en - interval '{horas} hours';
                 UPDATE conexiones SET iniciativa_en = now() - interval '1 minute';
                 UPDATE conversaciones SET ultimo_mensaje_en = ultimo_mensaje_en - interval '{horas} hours', ayuda_en = ayuda_en - interval '{horas} hours',
                   retomada_en = retomada_en - interval '{horas} hours'"
            ),
        )
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn nace_apagado_y_contesta_una_sola_vez() {
    let n = negocio("aut_una_vez").await;
    let c = n.cliente(1).await;
    n.escribe(c, "hola, cuánto cuesta el cometa?").await;
    n.ronda().await;
    assert_eq!(n.ve("contadores").await["modo"], "apagado");
    assert!(n.sale().await.is_empty(), "de fábrica no contesta a nadie");

    n.modo("observando").await;
    n.ronda().await;
    assert!(n.sale().await.is_empty(), "observar no envía");
    let hechas = n.ve("flujos").await["hechas"].clone();
    assert_eq!((&hechas[0]["resultado"], hechas.as_array().unwrap().len()), (&json!("observada"), 1));

    n.modo("respondiendo").await;
    n.escribe(c, "y el cometa sigue disponible?").await;
    // El reloj de WhatsApp va por delante del nuestro.
    comun::sql(&n.b, "UPDATE mensajes SET enviado_en = now() + interval '20 seconds' WHERE texto LIKE 'y el cometa%'").await.unwrap();
    for _ in 0..3 {
        n.ronda().await;
    }
    let v = n.textos().await;
    assert!(v.len() == 1 && v[0].contains("Marca Cometa 2016 · $8.900"), "{v:?}");
    let x = n.ve(&format!("conversaciones/{c}")).await;
    assert_eq!((&x["etapa"], &x["ayuda"], &x["estado"]), (&json!("interesado"), &Value::Null, &json!("esperando")));
    let l = n.ve(&format!("conversaciones/{c}/mensajes")).await;
    assert_eq!(l["mensajes"][0]["automatico"], true);
}

#[tokio::test]
async fn al_encender_no_toca_lo_que_ya_estaba() {
    let n = negocio("aut_encender").await;
    let (c, viejo) = (n.cliente(1).await, n.cliente(2).await);
    n.escribe(viejo, "cuánto cuesta el cometa?").await;
    n.mensaje(viejo, "está en ocho nueve, cuándo vienes?", true).await;
    n.pasan(50).await;
    n.escribe(c, "cuánto cuesta el cometa?").await;
    n.modo("apagado").await;
    let mut a = n.ve("flujos").await["ajustes"].clone();
    a["modo"] = json!("respondiendo");
    n.pon("flujos", a.clone()).await;
    for _ in 0..2 {
        seguimiento::ronda(&n.b, &n.c).await.unwrap();
    }
    assert!(n.sale().await.is_empty(), "ni lo recién llegado ni lo de hace días");
    // Guardar otra cosa no lo vuelve a encender.
    let cuando = || sqlx::query_scalar::<_, String>("SELECT encendido_en || ' ' || estrenado_en FROM flujos");
    let antes = cuando().fetch_one(&n.b).await.unwrap();
    n.pon("flujos", a).await;
    assert_eq!(cuando().fetch_one(&n.b).await.unwrap(), antes);
    // Pedírselo en su chat, sí.
    assert_eq!(n.pon(&format!("conversaciones/{c}/automatico"), json!({ "modo": "encendido" })).await.0, StatusCode::OK);
    n.ronda().await;
    assert_eq!(n.textos().await.len(), 1);
}

#[tokio::test]
async fn cada_cliente_puede_ir_por_su_cuenta() {
    let n = negocio("aut_por_chat").await;
    let (uno, dos) = (n.cliente(1).await, n.cliente(2).await);
    let encender = |c: i64, m: &'static str| (format!("conversaciones/{c}/automatico"), json!({ "modo": m }));
    let (r, j) = encender(uno, "encendido");
    assert_eq!(n.pon(&r, j).await.0, StatusCode::OK);
    // Con lo general apagado, solo al que se encendió. El horario de fábrica puede estar cerrado a esta hora.
    n.modo("apagado").await;
    for c in [uno, dos] {
        n.escribe(c, "me pasa el catálogo").await;
    }
    n.ronda().await;
    let v = n.sale().await;
    // El saludo, lo que dice, el catálogo y la pregunta: cada idea en su mensaje, y el PDF nunca solo.
    assert!(v.len() > 2 && v.iter().all(|e| e.chat.starts_with("999000000001")), "{v:?}");
    assert_eq!(v.iter().filter(|e| e.archivo.as_ref().is_some_and(|a| a.mime == "application/pdf")).count(), 1);
    assert!(v[0].archivo.is_none() && v.iter().filter(|e| e.archivo.is_none()).all(|e| e.texto.split_whitespace().count() <= 16), "{v:?}");

    // Con lo general encendido, a todos menos al que se apagó.
    n.modo("respondiendo").await;
    let (r, j) = encender(uno, "apagado");
    n.pon(&r, j).await;
    for c in [uno, dos] {
        n.escribe(c, "cuánto cuesta el cometa?").await;
    }
    n.ronda().await;
    let v = n.sale().await;
    assert!(!v.is_empty() && v.iter().all(|e| e.chat.starts_with("999000000002")), "{v:?}");
    let (r, _) = encender(uno, "");
    assert_eq!(n.pon(&r, json!({ "modo": "siempre" })).await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn si_no_sabe_calla_llama_y_sigue_cuando_se_lo_piden() {
    let n = negocio("aut_ayuda").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    n.escribe(c, "ustedes arreglan refrigeradoras a domicilio en Latacunga").await;
    n.ronda().await;
    assert!(n.sale().await.is_empty());
    assert!(n.ve(&format!("conversaciones/{c}")).await["ayuda"].is_string());
    assert_eq!(n.ve("contadores").await["ayuda"], 1);
    // Mientras espera a una persona no contesta nada más.
    n.escribe(c, "cuánto cuesta el cometa?").await;
    n.ronda().await;
    assert!(n.sale().await.is_empty());

    // Una persona pide que siga: mira otra vez lo último.
    comun::sql(&n.b, format!("DELETE FROM mensajes WHERE conversacion_id = {c} AND texto LIKE 'ustedes%'")).await.unwrap();
    assert_eq!(n.pon(&format!("conversaciones/{c}/automatico"), json!({ "modo": "general" })).await.0, StatusCode::OK);
    n.ronda().await;
    assert_eq!(n.textos().await.len(), 1);
    assert_eq!(n.ve("contadores").await["ayuda"], 0);
}

#[tokio::test]
async fn cuando_la_venta_madura_la_deja_en_manos_de_una_persona() {
    let n = negocio("aut_entrega").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    // Mientras falte la hora sigue ella; con día y hora, entrega.
    n.escribe(c, "puedo ir a verlo mañana?").await;
    n.ronda().await;
    assert!(n.textos().await[0].contains("A qué hora"));
    assert_eq!(n.ve(&format!("conversaciones/{c}")).await["entregada"], false);
    n.escribe(c, "a las 10 de la mañana").await;
    n.ronda().await;
    assert_eq!(n.textos().await.len(), 1, "contesta una última vez");
    let ver = || async { n.ve(&format!("conversaciones/{c}")).await };
    let x = ver().await;
    assert_eq!((&x["entregada"], &x["etapa"]), (&json!(true), &json!("negociando")));
    assert!(x["ayuda"].as_str().unwrap().starts_with("Quiere venir"));
    assert_eq!(n.ve("contadores").await["esperando"], 2, "sigue en «Te toca» aunque lo último lo dijo Órbita: {x}");

    n.mensaje(c, "te espero a las diez", true).await;
    let x = ver().await;
    assert_eq!((&x["ayuda"], &x["entregada"]), (&Value::Null, &json!(true)), "ya contestó una persona");
    n.escribe(c, "cuánto cuesta el cometa?").await;
    n.ronda().await;
    assert!(n.sale().await.is_empty(), "no se mete en una venta que ya lleva alguien");
}

#[tokio::test]
async fn no_pisa_a_una_persona_ni_sale_lo_que_se_apago() {
    let n = negocio("aut_pisa").await;
    n.modo("respondiendo").await;
    let impide = || async {
        let id: i64 = sqlx::query_scalar("SELECT max(id) FROM mensajes WHERE automatico").fetch_one(&n.b).await.unwrap();
        envios::impide(&n.b, id).await.unwrap().unwrap_or_default()
    };
    let (uno, dos, tres) = (n.cliente(1).await, n.cliente(2).await, n.cliente(3).await);
    n.escribe(uno, "cuánto cuesta el cometa?").await;
    n.ronda().await;
    assert_eq!(impide().await, "");
    n.mensaje(uno, "ya te paso los datos", true).await;
    assert!(impide().await.contains("contestaste tú"));

    n.escribe(dos, "cuánto cuesta el cometa?").await;
    n.ronda().await;
    n.pon(&format!("conversaciones/{dos}/automatico"), json!({ "modo": "apagado" })).await;
    assert!(impide().await.contains("se apagaron"));

    n.escribe(tres, "cuánto cuesta el cometa?").await;
    n.ronda().await;
    assert_eq!(n.pon(&format!("conversaciones/{tres}/ignorar"), json!({ "motivo": "problema" })).await.0, StatusCode::OK);
    assert!(impide().await.contains("ignoras"));
}

#[tokio::test]
async fn ignorar_aparta_sin_perder_nada() {
    let n = negocio("aut_ignorar").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    n.escribe(c, "hola").await;
    let antes = n.ve("contadores").await;
    let ruta = format!("conversaciones/{c}/ignorar");
    let otra = entrar(&n.a, "b@prueba").await;
    assert_eq!(enviar(&n.a, &format!("/api/{ruta}"), &otra, json!({ "motivo": "problema" })).await.0, StatusCode::NOT_FOUND);
    assert_eq!(n.pon(&ruta, json!({ "motivo": "problema" })).await.1["ignorado"], "problema");
    n.escribe(c, "cuánto cuesta el cometa?").await;
    n.ronda().await;
    assert!(n.sale().await.is_empty());
    let d = n.ve("contadores").await;
    assert_eq!((d["esperando"].as_i64(), d["ignoradas"].as_i64()), (antes["esperando"].as_i64().map(|x| x - 1), Some(1)));
    let hay = |x: Value| x["conversaciones"].as_array().unwrap().iter().any(|k| k["id"] == c);
    assert!(hay(n.ve("conversaciones?vista=ignoradas").await) && !hay(n.ve("conversaciones?vista=esperando").await));
    assert!(hay(n.ve("conversaciones?buscar=ana").await), "buscando se encuentra");
    assert_eq!(n.ve(&format!("conversaciones/{c}/mensajes")).await["mensajes"].as_array().unwrap().len(), 2, "se guarda lo que escriba");
    assert!(n.ve("campanas/candidatos").await.as_array().unwrap().is_empty());
    n.pon(&ruta, json!({ "motivo": null })).await;
    assert_eq!(n.ve("contadores").await["ignoradas"], 0);
}

#[tokio::test]
async fn hace_los_seguimientos_y_sabe_cuando_parar() {
    let n = negocio("aut_silencio").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    n.escribe(c, "cuánto cuesta el cometa?").await;
    n.ronda().await;
    assert_eq!(n.textos().await.len(), 1);
    let toca = || async {
        seguimiento::ronda(&n.b, &n.c).await.unwrap();
        n.textos().await
    };
    assert!(toca().await.is_empty(), "todavía es pronto");
    let mut dichos = vec![];
    for horas in [25, 49] {
        n.pasan(horas).await;
        let v = toca().await;
        assert_eq!(v.len(), 1, "a las {horas} horas");
        assert!(toca().await.is_empty(), "un toque por vez");
        dichos.extend(v);
    }
    dichos.sort();
    dichos.dedup();
    assert_eq!(dichos.len(), 2, "cada uno distinto");
    // Una tercera vez seguida, no: cansa (dueño, 24-dic).
    n.pasan(73).await;
    assert!(toca().await.is_empty());
    let etapa = || async { n.ve(&format!("conversaciones/{c}")).await["etapa"].clone() };
    assert_eq!(etapa().await, "sin_respuesta");
    n.escribe(c, "hola, disculpe la demora").await;
    assert!(toca().await.is_empty());
    assert_eq!(etapa().await, Value::Null, "volvió a escribir");
}

#[tokio::test]
async fn retoma_con_calma_lo_que_llevaba_una_persona() {
    let n = negocio("aut_retomar").await;
    n.modo("respondiendo").await;
    let (c, otro) = (n.cliente(1).await, n.cliente(2).await);
    n.escribe(c, "cuánto cuesta el cometa?").await;
    n.mensaje(c, "está en ocho nueve, cuándo vienes?", true).await;
    n.escribe(otro, "ya no me interesa, gracias").await;
    n.mensaje(otro, "entendido, un gusto", true).await;
    n.pasan(25).await;
    assert!(n.toca().await.is_empty(), "al día es pronto: la llevaba una persona");
    n.pasan(24).await;
    for _ in 0..2 {
        seguimiento::ronda(&n.b, &n.c).await.unwrap();
    }
    let v = n.sale().await;
    assert!(!v.is_empty() && v.iter().all(|e| e.chat.starts_with("999000000001")), "a quien dijo que no, no se le insiste: {v:?}");
    // Aparte del «¿qué tal?» del saludo, una sola pregunta.
    assert!(v.iter().filter(|e| e.texto.contains('?') && !e.texto.contains("estado")).count() == 1, "{v:?}");
}

#[tokio::test]
async fn no_insiste_a_quien_no_le_llega_el_mensaje_ni_cuando_whatsapp_limita() {
    let n = negocio("aut_llega").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    n.escribe(c, "cuánto cuesta el cometa?").await;
    n.ronda().await;
    n.textos().await;
    n.pasan(25).await;
    // Teléfono apagado o número bloqueado: un solo visto.
    comun::sql(&n.b, "UPDATE mensajes SET estado_entrega = 'enviado' WHERE propio").await.unwrap();
    assert!(n.toca().await.is_empty() && n.ve("seguimiento").await["detenidos"][0]["por"] == "No le están llegando los mensajes");
    comun::sql(&n.b, "UPDATE mensajes SET estado_entrega = 'leido' WHERE propio").await.unwrap();
    assert_eq!(n.toca().await, [c]);
    orbita_datos::flujos::frenar(&n.b, 1).await.unwrap();
    seguimiento::ronda(&n.b, &n.c).await.unwrap();
    assert!(n.textos().await.is_empty(), "limitado: no se gasta en quien no contesta");
    // A quien escribe se le contesta igual.
    n.escribe(c, "sigue disponible?").await;
    n.ronda().await;
    assert!(!n.textos().await.is_empty());
}

#[tokio::test]
async fn escribe_a_varios_despacio_y_se_puede_parar() {
    let n = negocio("aut_campana").await;
    let (viejo, ignorado) = (n.cliente(1).await, n.cliente(2).await);
    for c in [viejo, ignorado] {
        n.escribe(c, "me interesa el cometa").await;
        n.mensaje(c, "con gusto", true).await;
    }
    n.pasan(60).await;
    assert_eq!(n.ve("campanas/candidatos").await.as_array().unwrap().len(), 2);
    let cuerpo = json!({ "conexion": 1, "nombre": "Prueba", "texto": "Hola {nombre}, ¿sigues viendo {vehiculo}?", "catalogo": true, "sigue": true,
                         "porDia": 2, "clientes": [ignorado, viejo], "telefonos": "+999 000000003 Luis\n999000000004", "pais": "999" });
    for correo in ["v1@prueba", "b@prueba"] {
        let g = entrar(&n.a, correo).await;
        assert!(enviar(&n.a, "/api/campanas", &g, cuerpo.clone()).await.0.is_client_error(), "{correo}");
    }
    let (r, v) = n.pon("campanas", cuerpo).await;
    assert_eq!((r, &v[0]["total"], &v[0]["estado"]), (StatusCode::OK, &json!(4), &json!("pausada")));
    n.pon(&format!("conversaciones/{ignorado}/ignorar"), json!({ "motivo": "problema" })).await;
    n.modo("apagado").await;
    let ronda = || async {
        campanas::ronda(&n.b, &n.c).await.unwrap();
        n.sale().await
    };
    assert!(ronda().await.is_empty(), "nace en pausa");
    let ruta = format!("campanas/{}", v[0]["id"]);
    n.pon(&ruta, json!({ "enviar": true })).await;
    assert!(ronda().await.is_empty(), "el ignorado se salta");
    let v = ronda().await;
    assert_eq!(v.iter().map(|e| e.texto.as_str()).collect::<Vec<_>>(), ["Hola Ana, sigues viendo el Marca Cometa 2016?", ""]);
    assert!(ronda().await.is_empty(), "entre uno y otro pasan minutos");
    let luego = || comun::sql(&n.b, "UPDATE conexiones SET iniciativa_en = now()");
    luego().await.unwrap();

    // Pausada mientras se «escribía»: no sale.
    campanas::ronda(&n.b, &n.c).await.unwrap();
    n.pon(&ruta, json!({ "enviar": false })).await;
    let id: i64 = sqlx::query_scalar("SELECT min(id) FROM mensajes WHERE automatico AND estado_entrega = 'pendiente'").fetch_one(&n.b).await.unwrap();
    assert!(envios::impide(&n.b, id).await.unwrap().unwrap().contains("se pausó"));
    n.pon(&ruta, json!({ "enviar": true })).await;
    let v = n.sale().await;
    assert!(v[0].texto.starts_with("Hola Luis, sigues viendo un carrito?") && v[0].chat == "999000000003@s.whatsapp.net", "{v:?}");
    luego().await.unwrap();
    assert!(ronda().await.is_empty(), "dos al día, como mucho");
    let x = &n.ve("campanas").await[0];
    assert_eq!((&x["enviados"], &x["omitidos"], &x["estado"]), (&json!(2), &json!(1), &json!("enviando")));

    // Desde ahí Órbita sigue sola con quien conteste, aunque lo general esté apagado.
    comun::sql(&n.b, "UPDATE campana_destinos SET hecho_en = hecho_en - interval '5 minutes'").await.unwrap();
    n.escribe(viejo, "sí, cuánto cuesta el cometa?").await;
    assert_eq!(pendientes(&n.b).await.unwrap().len(), 1);
    assert_eq!(n.ve("campanas").await[0]["contestaron"], 1);

    // Lo que salió ayer en la tarde no le quita el turno al que falta esta mañana.
    let ayer = "UPDATE campana_destinos e SET hecho_en = (date_trunc('day', now() AT TIME ZONE 'UTC' + make_interval(mins => f.zona)) - interval '1 minute' - make_interval(mins => f.zona)) AT TIME ZONE 'UTC'
                FROM flujos f WHERE e.hecho_en IS NOT NULL";
    comun::sql(&n.b, ayer).await.unwrap();
    luego().await.unwrap();
    assert_eq!(ronda().await.first().map(|e| e.chat.clone()).as_deref(), Some("999000000004@s.whatsapp.net"));
}

#[tokio::test]
async fn un_hola_en_un_chat_que_ya_hablo_se_contesta_y_el_nombre_va_una_vez() {
    let n = negocio("aut_hola").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    n.escribe(c, "Buenas tardes").await;
    n.ronda().await;
    let v = n.textos().await;
    assert!(v.len() == 1 && v[0].contains(", le saluda "), "{v:?}");
    // Rato después vuelve a escribir: se le contesta, sin volver a presentarse.
    n.escribe(c, "Holi buenas noches").await;
    n.ronda().await;
    let v = n.textos().await;
    assert!(v.len() == 1 && !v[0].contains("le saluda") && v[0].ends_with('?') && !v[0].contains("la marca o hasta"), "{v:?}");
    // A las gracias, una cortesía; a las segundas, nada.
    n.escribe(c, "gracias").await;
    n.ronda().await;
    assert!(n.textos().await.join("\n").starts_with("Con gusto"));
    n.escribe(c, "muchas gracias").await;
    n.ronda().await;
    assert!(n.textos().await.is_empty());
}

#[tokio::test]
async fn probar_muestra_lo_que_le_llegaria_al_cliente() {
    let n = negocio("aut_probar").await;
    let (estado, r) = n.pon("flujos/ensayar", json!({ "texto": "Hola, sigue disponible el Cometa?", "primero": true })).await;
    assert_eq!(estado, StatusCode::OK, "{r}");
    let t = r["texto"].as_str().unwrap();
    // Sin marcas por llenar: con el saludo de la hora y quién atiende, como lo recibiría.
    assert!(!t.contains('{') && t.contains(", le saluda ") && t.contains("Marca Cometa"), "{t}");
    // Y no se envió ni se guardó nada.
    assert!(n.textos().await.is_empty());
}

#[tokio::test]
async fn un_cliente_de_principio_a_fin() {
    let n = negocio("aut_recorrido").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    let dice = async |t: &str| {
        n.escribe(c, t).await;
        n.ronda().await;
        n.textos().await
    };
    let ficha = || async { n.ve(&format!("conversaciones/{c}")).await };

    let v = dice("Buenas tardes").await;
    assert!(v.len() == 1 && v[0].contains("Qué carrito busca?") && v[0].contains(", le saluda "), "{v:?}");
    assert!(!v[0].contains('{'), "sin huecos: {v:?}");
    let v = dice("busco algo económico, tengo hasta nueve mil dólares").await;
    assert!(!v.is_empty(), "{}", n.ve("flujos").await["hechas"][0]);
    // Lo que le queda va con su foto con precio y su nombre de pie.
    assert!(v[0].contains("Marca Cometa 2016 · $8.900") && !v[0].contains("Por lo que buscas"), "{v:?}");
    // El Lucero ya no está: se dice «reservado» y se ofrece otro, nunca que se vendió.
    let v = dice("y el lucero sigue disponible?").await.join(" ");
    // El otro cuesta el doble: no es «parecido». Se pregunta qué busca.
    assert!(v.contains("reservado") && !v.contains("vend") && v.ends_with('?'), "{v}");
    // Se calla, y el seguimiento habla de lo que miraba.
    n.pasan(25).await;
    seguimiento::ronda(&n.b, &n.c).await.unwrap();
    let v = n.textos().await;
    assert!(v.len() == 1 && !v[0].contains("{vehiculo}") && !v[0].contains("Lucero"), "{v:?}");

    let v = dice("reciben mi moto en parte de pago?").await;
    assert!(v.len() == 1 && v[0].contains("Mándeme fotos"), "{v:?}");
    let x = ficha().await;
    assert!(x["entregada"] == true && x["ayuda"].as_str().unwrap().starts_with("Ofrece algo en parte de pago"), "{x}");
    assert!(dice("es una del 2019, cuánto me reconocen?").await.is_empty(), "el trato lo cierra una persona");

    // Ya nos compró y pregunta por otro: se le atiende como a cualquiera (dueño, 24-dic).
    comun::sql(&n.b, format!("UPDATE conversaciones SET entregada = false, ayuda = NULL WHERE id = {c}")).await.unwrap();
    comun::sql(&n.b, "UPDATE contactos SET etapa = 'vendido'").await.unwrap();
    assert!(!dice("cuánto cuesta el cometa?").await.is_empty());
}

#[tokio::test]
async fn contesta_a_lo_que_dice_un_audio_si_se_entendio_bien() {
    let n = negocio("aut_audio").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    let audio = async |cual: &str| {
        n.escribe(c, cual).await;
        sqlx::query_scalar::<_, i64>(
            "WITH m AS (UPDATE mensajes SET tipo = 'audio', texto = NULL WHERE conversacion_id = $1 AND texto = $2 RETURNING id)
             INSERT INTO archivos (empresa_id, mensaje_id, mime, bytes, ruta, estado) SELECT 1, id, 'audio/ogg', 9, $2, 'disponible' FROM m RETURNING id",
        )
        .bind(c)
        .bind(cual)
        .fetch_one(&n.b)
        .await
        .unwrap()
    };
    let a = audio("uno").await;
    voz::esperar(&n.b).await.unwrap();
    n.ronda().await;
    assert!(n.sale().await.is_empty() && n.ve(&format!("conversaciones/{c}")).await["ayuda"].is_null(), "espera a saber qué dice");
    assert_eq!(voz::siguiente(&n.b).await.unwrap().unwrap().id, a);
    voz::anotar(&n.b, a, Ok(("Buenas, ¿cuánto cuesta el Cometa?", voz::FIABLE))).await.unwrap();
    assert_eq!(voz::siguiente(&n.b).await.unwrap(), None);
    n.ronda().await;
    let v = n.textos().await;
    assert!(v.len() == 1 && v[0].contains("Marca Cometa 2016 · $8.900"), "{v:?}");
    let x = n.ve(&format!("conversaciones/{c}/mensajes")).await["mensajes"].as_array().unwrap().iter().find(|m| m["tipo"] == "audio").unwrap()["archivo"].clone();
    assert_eq!((&x["oido"], &x["claro"], &x["oyendo"]), (&json!("Buenas, ¿cuánto cuesta el Cometa?"), &json!(true), &json!(false)));

    // Con poca certeza no se adivina: la oye una persona.
    let a = audio("dos").await;
    voz::anotar(&n.b, a, Ok(("cuánto cuesta el cometa", voz::DUDOSO - 1))).await.unwrap();
    n.ronda().await;
    assert!(n.sale().await.is_empty());
    assert_eq!(n.ve(&format!("conversaciones/{c}")).await["ayuda"], "Mandó un audio que no se entiende bien");
    assert_eq!(voz::cuenta(&n.b, 1).await.unwrap(), (2, 0));
}

#[tokio::test]
async fn el_catalogo_en_pdf_se_ve_y_se_manda() {
    let n = negocio("aut_pdf").await;
    let baja = |g: String| async {
        let r = Request::get("/api/catalogo/pdf").header(header::COOKIE, g).body(Body::empty()).unwrap();
        let r = n.a.clone().oneshot(r).await.unwrap();
        (r.status(), to_bytes(r.into_body(), 1 << 24).await.unwrap())
    };
    assert_eq!(baja(String::new()).await.0, StatusCode::UNAUTHORIZED);
    let (codigo, pdf) = baja(n.dueno.clone()).await;
    assert!(codigo == StatusCode::OK && pdf.starts_with(b"%PDF-1.4 catalogo general de AutoPublicador"), "{codigo}");
    assert!(!pdf.windows(6).any(|x| x == b"Lucero"), "lo vendido no se le enseña a nadie");

    let c = n.cliente(1).await;
    n.escribe(c, "hola").await;
    let (r, _) = n.pon(&format!("conversaciones/{c}/mensajes"), json!({ "clave": "0123456789abcdef", "texto": "", "catalogo": true })).await;
    assert_eq!(r, StatusCode::OK);
    let salio = RefCell::new(None);
    despachar(&n.b, 1, false, async |e: Envio| {
        *salio.borrow_mut() = e.archivo;
        Ok(())
    })
    .await
    .unwrap();
    let a = salio.into_inner().unwrap();
    assert!(carpeta_archivos().join(&a.ruta).is_file() && a.mime == "application/pdf", "{a:?}");
}

/// Un catálogo de fuera que solo entrega fotos: cada una distinta, para saber cuál salió y en qué orden.
/// Cuando se enciende, la foto con precio ya no vale: el catálogo contesta 404, como cuando cambia el precio.
static VENCIDA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const CLAVE: &str = "clave-de-prueba-del-catalogo";
/// Lo último que se guardó en el AutoPublicador de prueba.
static GUARDADO: std::sync::Mutex<std::collections::BTreeMap<String, Value>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Un AutoPublicador de prueba: su lista de PDF (con clave), el catálogo general y la ficha de TST1.
async fn autopublicador() -> String {
    // Cabecera de un JPEG de 400 × 300; detrás, el nombre de la foto.
    const JPEG: [u8; 22] = [0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 2, 0xff, 0xc2, 0, 17, 8, 1, 44, 1, 144, 3, 0, 0, 0xff, 0xd9];
    let lista = |h: axum::http::HeaderMap| async move {
        if h.get("x-clave").and_then(|v| v.to_str().ok()) != Some(CLAVE) {
            return Err(StatusCode::UNAUTHORIZED);
        }
        Ok(axum::Json(json!({
            "general": { "url": "/catalogo/pdf-0123456789ab.pdf" },
            "fichas": { "TST1": { "url": "/fotos/TST1/ficha-ba9876543210.pdf" } },
        })))
    };
    // Uno vendido, con su casillero marcado, y dos a la venta. Al cambiar uno exige la edición que se leyó, como el de verdad.
    let unidad = |placa: &str, estado: &str| json!({ "placa": placa, "marca": "Marca", "modelo": "Faro", "anio": 2013, "precio": 6500, "estado": estado, "decirVendido": estado == "vendido", "edicion": 7, "contratoDelFuturo": { "x": [1] },
        "detalles": [{ "tipo": "golpe", "texto": "rayón en la puerta" }], "visita": "cita", "pruebaManejo": false, "soloContado": true, "vendidoEl": if estado == "vendido" { json!("2026-12-24T15:00:00.000Z") } else { Value::Null }, "apuntes": "no se tocan" });
    let unidades = move || json!([unidad("TST2", "vendido"), unidad("TST3", "disponible"), unidad("TST4", "disponible")]);
    let guarda = |axum::extract::Path(placa): axum::extract::Path<String>, h: axum::http::HeaderMap, axum::Json(u): axum::Json<Value>| async move {
        let es = |k: &str, v: &str| h.get(k).and_then(|x| x.to_str().ok()) == Some(v);
        if !es("x-clave", CLAVE) || !es("x-edicion-base", "7") || !["TST2", "TST3", "TST4"].contains(&placa.as_str()) {
            return Err(StatusCode::CONFLICT);
        }
        GUARDADO.lock().unwrap().insert(placa, u.clone());
        Ok(axum::Json(u))
    };
    let a = Router::new()
        .route("/catalogo", axum::routing::get(move || async move { axum::Json(json!({ "contrato": 15, "unidades": unidades(), "recienVendidos": ["TST2"], "minimos": { "TST3": 6123 } })) }))
        .route("/catalogo/{placa}", axum::routing::put(guarda))
        .route("/catalogo/pdfs", axum::routing::get(lista))
        .route("/catalogo/pdf-0123456789ab.pdf", axum::routing::get(|| async { &b"%PDF-1.4 catalogo general de AutoPublicador\n%%EOF\n"[..] }))
        .route("/fotos/{placa}/{f}", axum::routing::get(|| async { &b"%PDF-1.4 ficha de AutoPublicador\n%%EOF\n"[..] }))
        .route(
        "/fotos/{f}",
        axum::routing::get(|axum::extract::Path(f): axum::extract::Path<String>| async move {
            if f.starts_with("tarjeta") && VENCIDA.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(StatusCode::NOT_FOUND);
            }
            Ok([&JPEG[..], f.as_bytes()].concat())
        }),
        );
    let p = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dir = format!("http://{}", p.local_addr().unwrap());
    tokio::spawn(async { axum::serve(p, a).await });
    dir
}

#[tokio::test]
async fn de_un_vehiculo_manda_su_ficha_en_pdf_y_sus_fotos_y_si_pide_fotos_solo_las_fotos() {
    let n = negocio("aut_fotos").await;
    n.modo("respondiendo").await;
    comun::sql(
        &n.b,
        "UPDATE vehiculos SET externo = 'TST1', fotos = ARRAY['/fotos/a.jpg', '/fotos/b.jpg', '/fotos/c.jpg'],
           tarjeta = '/fotos/tarjeta.jpg' WHERE nombre = 'Marca Cometa'",
    )
    .await
    .unwrap();
    let leer = |e: &Envio| e.archivo.as_ref().map(|a| std::fs::read(carpeta_archivos().join(&a.ruta)).unwrap()).unwrap_or_default();
    let es = |b: &[u8], nombre: &str| b.ends_with(nombre.as_bytes());

    // En Catálogo se ve la foto con precio que va a recibir el cliente.
    let lista = n.ve("vehiculos").await;
    let cometa = lista["vehiculos"].as_array().into_iter().flatten().chain(lista.as_array().into_iter().flatten()).find(|v| v["nombre"] == "Marca Cometa").cloned().unwrap();
    let t = cometa["tarjeta"].as_str().expect("trae la foto con precio");
    assert_eq!(pedir(&n.a, t, &n.dueno).await.0, StatusCode::OK);

    // Pregunta por uno (pedido del dueño, 21-dic): el saludo y un mensaje corto, la foto con precio con la ficha de pie, las
    // demás fotos, la ficha técnica en PDF y la pregunta al final.
    let c = n.cliente(1).await;
    n.escribe(c, "hola, sigue disponible el cometa?").await;
    n.ronda().await;
    let todo = n.sale().await;
    assert_eq!(todo.len(), 7, "{todo:?}");
    assert!(todo[..2].iter().all(|e| e.archivo.is_none() && !e.texto.is_empty() && !e.texto.contains("$8.900")), "{:?}", &todo[..2]);
    assert!(todo[6].archivo.is_none() && todo[6].texto.ends_with('?'), "{:?}", todo[6]);
    let v = &todo[2..6];
    assert!(es(&leer(&v[0]), "tarjeta.jpg") && v[0].texto.contains("Marca Cometa 2016 · $8.900"), "{:?}", v[0]);
    assert!(es(&leer(&v[1]), "b.jpg") && es(&leer(&v[2]), "c.jpg") && v[1].texto.is_empty() && v[2].texto.is_empty());
    // La ficha es la de AutoPublicador, con su diseño: Órbita no dibuja PDF.
    assert!(leer(&v[3]).starts_with(b"%PDF-1.4 ficha de AutoPublicador") && v[3].texto.is_empty(), "{:?}", v[3]);
    assert_eq!(v[3].archivo.as_ref().unwrap().nombre, "Ficha Marca Cometa 2016.pdf");

    // Pide más fotos de las que ya tiene: se le dice que se le toman, y el dueño recibe el aviso. Se quedaba sin respuesta (24-dic).
    n.escribe(c, "me puedes mandar más fotitos?").await;
    n.ronda().await;
    let v = n.textos().await.join("\n");
    assert!(v.contains("fotitos"), "{v}");
    let avisado: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM avisos WHERE texto LIKE 'Quiere más fotos de el Marca Cometa 2016%')").fetch_one(&n.b).await.unwrap();
    assert!(avisado);

    // Otro que solo pide fotos: solo las fotos, sin el PDF, con un pie corto.
    let otro = n.cliente(2).await;
    n.escribe(otro, "tienes fotos del cometa?").await;
    n.ronda().await;
    let todo = n.sale().await;
    assert!(todo.last().unwrap().archivo.is_none() && todo.last().unwrap().texto.ends_with('?'), "la pregunta, después de las fotos: {todo:?}");
    let v: Vec<Envio> = todo.into_iter().filter(|e| e.archivo.is_some()).collect();
    assert_eq!(v.len(), 3, "{v:?}");
    assert!(v.iter().all(|e| e.archivo.as_ref().is_some_and(|a| a.mime == "image/jpeg")), "{v:?}");
    assert!(es(&leer(&v[0]), "tarjeta.jpg") && v[0].texto.contains("Marca Cometa 2016 · $8.900"), "{:?}", v[0].texto);

    // Sin foto con precio vigente, va la principal tal cual.
    comun::sql(&n.b, "UPDATE vehiculos SET tarjeta = NULL WHERE externo = 'TST1'").await.unwrap();
    let tercero = n.cliente(3).await;
    n.escribe(tercero, "fotos del cometa porfa").await;
    n.ronda().await;
    let v: Vec<Envio> = n.sale().await.into_iter().filter(|e| e.archivo.is_some()).collect();
    assert!(!v.is_empty() && es(&leer(&v[0]), "a.jpg"), "{v:?}");

    // La que ya se mandó y quedó en esta PC deja de valer en el catálogo: no se reusa, va la principal tal cual.
    comun::sql(&n.b, "UPDATE vehiculos SET tarjeta = '/fotos/tarjeta.jpg' WHERE externo = 'TST1'").await.unwrap();
    VENCIDA.store(true, std::sync::atomic::Ordering::SeqCst);
    let cuarto = n.cliente(4).await;
    n.escribe(cuarto, "me pasa fotos del cometa?").await;
    n.ronda().await;
    let v: Vec<Envio> = n.sale().await.into_iter().filter(|e| e.archivo.is_some()).collect();
    assert!(!v.is_empty() && es(&leer(&v[0]), "a.jpg") && v[0].texto.contains("$8.900"), "{v:?}");
}

#[tokio::test]
async fn con_la_direccion_va_el_mapa_y_una_persona_tambien_lo_puede_mandar() {
    let n = negocio("aut_mapa").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    // Sin el punto, no se inventa ninguno.
    let manda = async |clave: &str| n.pon(&format!("conversaciones/{c}/mensajes"), json!({ "clave": clave, "texto": "", "ubicacion": true })).await.0;
    n.escribe(c, "hola").await;
    assert_ne!(manda("0123456789abcde0").await, StatusCode::OK);
    assert_ne!(n.pon("frases", json!({ "clave": "mapa", "texto": "por la esquina" })).await.0, StatusCode::OK);
    for (clave, texto) in [("mapa", "-0.25, -78.5"), ("direccion", "Estamos en la Calle Inventada y Otra Calle.")] {
        assert_eq!(n.pon("frases", json!({ "clave": clave, "texto": texto })).await.0, StatusCode::OK);
    }
    n.ronda().await;
    n.sale().await;
    // Con el día puesto: la dirección va con la visita (dueño, 25-dic).
    n.escribe(c, "voy mañana, donde estan ubicados?").await;
    n.ronda().await;
    let v = n.sale().await;
    let i = v.iter().position(|e| e.texto.contains("Calle Inventada")).unwrap_or_else(|| panic!("{v:?}"));
    let a = v[i + 1].archivo.as_ref().expect("detrás de la dirección va el mapa");
    let p = orbita_datos::punto::Punto::abrir(&std::fs::read_to_string(carpeta_archivos().join(&a.ruta)).unwrap()).unwrap();
    assert!(a.mime == orbita_datos::punto::MIME && (p.latitud, p.longitud) == (-0.25, -78.5) && p.direccion.contains("Calle Inventada") && !p.direccion.contains("Estamos") && !p.nombre.is_empty(), "{p:?}");
    assert_eq!(v.iter().filter(|e| e.archivo.is_some()).count(), 1);
    assert!(v.iter().any(|e| e.texto.contains("qué hora")), "dijo el día y falta la hora: {v:?}");
    let ultimo = n.ve(&format!("conversaciones/{c}/mensajes")).await["mensajes"].as_array().unwrap().iter().filter(|m| m["tipo"] == "ubicacion").count();
    assert_eq!(ultimo, 1, "en la conversación se ve como ubicación");
    assert_eq!(manda("0123456789abcde1").await, StatusCode::OK);
}

#[tokio::test]
async fn a_quien_ya_tuvo_el_pdf_le_van_las_fotos_y_se_sabe_cual_toca() {
    let n = negocio("aut_todas").await;
    n.modo("respondiendo").await;
    comun::sql(
        &n.b,
        "UPDATE vehiculos SET fotos = ARRAY['/fotos/a.jpg'];
         INSERT INTO vehiculos (empresa_id, nombre, anio, precio, estado, llego_en, fotos, moto) VALUES
           (1, 'Marca Farol', 2010, 5100, 'disponible', 'epoch', ARRAY['/fotos/b.jpg'], false),
           (1, 'Marca Gaviota', 2005, 3100, 'disponible', 'epoch', ARRAY['/fotos/c.jpg'], false),
           (1, 'Marca Moto', 2020, 1100, 'disponible', 'epoch', ARRAY['/fotos/d.jpg'], true)",
    )
    .await
    .unwrap();
    let c = n.cliente(1).await;
    // La primera vez se alternan el PDF y las fotos: aquí, el PDF.
    let pares = async || sqlx::query_scalar::<_, i64>("SELECT nextval(pg_get_serial_sequence('mensajes', 'id'))").fetch_one(&n.b).await.unwrap() % 2 == 1;
    while !pares().await {}
    n.escribe(c, "me pasa el catálogo").await;
    n.ronda().await;
    let v = n.sale().await;
    assert_eq!(v.iter().filter(|e| e.archivo.as_ref().is_some_and(|a| a.mime == "application/pdf")).count(), 1, "la primera vez, el PDF: {v:?}");
    comun::sql(&n.b, "UPDATE decisiones SET creada_en = now() - interval '3 days'; UPDATE mensajes SET enviado_en = enviado_en - interval '3 days', recibido_en = recibido_en - interval '3 days'").await.unwrap();

    n.escribe(c, "me puede actualizar el catálogo").await;
    n.ronda().await;
    let v = n.sale().await;
    let fotos: Vec<&str> = v.iter().filter_map(|e| e.archivo.as_ref()).map(|a| a.nombre.as_str()).collect();
    assert_eq!(fotos, ["Marca Gaviota 2005.jpg", "Marca Farol 2010.jpg", "Marca Cometa 2016.jpg"], "del más barato al más caro, sin motos ni vendidos: {v:?}");
    assert!(v.last().unwrap().texto.ends_with('?') && v.iter().all(|e| !e.texto.contains(['¿', '¡'])), "{v:?}");

    // Contesta tocando una de las fotos: no dice cuál, pero se sabe.
    let gaviota = v.iter().find(|e| e.archivo.as_ref().is_some_and(|a| a.nombre.starts_with("Marca Gaviota"))).unwrap().id.clone();
    n.escribe(c, "este cuánto debe?").await;
    comun::sql(&n.b, format!("UPDATE mensajes SET cita_a = '{gaviota}' WHERE texto = 'este cuánto debe?'; UPDATE vehiculos SET matricula = 'Debe $77' WHERE nombre = 'Marca Gaviota'")).await.unwrap();
    n.ronda().await;
    let v = n.sale().await;
    // Solo el dato, citando su mensaje; la foto ya la tiene.
    assert!(v[0].texto == "Debe $77" && v[0].cita.is_some(), "{v:?}");

    // Devuelve la foto que se le mandó: es la misma huella, y se sabe cuál es sin que nadie la mire.
    let farol: Vec<u8> = sqlx::query_scalar("SELECT sha256 FROM archivos WHERE nombre = 'Marca Farol 2010.jpg' LIMIT 1").fetch_one(&n.b).await.unwrap();
    n.escribe(c, "foto").await;
    sqlx::query(
        "WITH m AS (UPDATE mensajes SET tipo = 'imagen', texto = NULL WHERE conversacion_id = $1 AND texto = 'foto' RETURNING id)
         INSERT INTO archivos (empresa_id, mensaje_id, mime, sha256, estado) SELECT 1, id, 'image/jpeg', $2, 'pendiente' FROM m",
    )
    .bind(c)
    .bind(&farol)
    .execute(&n.b)
    .await
    .unwrap();
    n.escribe(c, "este kiero").await;
    n.ronda().await;
    let v = n.sale().await;
    assert!(v.iter().any(|e| e.texto.contains("Farol")), "{v:?}");
}

#[tokio::test]
async fn quien_compro_en_otro_lado_no_se_molesta_mas_y_a_quien_nos_compro_se_le_ofrece_otro() {
    let n = negocio("aut_compro").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    n.escribe(c, "hola, tiene el cometa?").await;
    n.ronda().await;
    n.sale().await;
    n.escribe(c, "ya compré en otro lado, gracias").await;
    n.ronda().await;
    assert!(n.textos().await.join(" ").contains("Felicitaciones"), "se le felicita y se le pregunta cuál, una vez (dueño, 25-dic)");
    n.escribe(c, "ya compré un spark, gracias").await;
    n.ronda().await;
    assert!(n.sale().await.is_empty());
    assert_eq!(n.ve(&format!("conversaciones/{c}")).await["ignorado"], "no_responder", "compró en otro lado");
    // Pide que no le escriban más: queda en «No molestar», aunque además cuente que ya compró.
    let otro = n.cliente(2).await;
    n.escribe(otro, "ya compré uno, por favor ya no me escriban más").await;
    n.ronda().await;
    assert!(n.sale().await.is_empty());
    assert_eq!(n.ve(&format!("conversaciones/{otro}")).await["ignorado"], "no_responder");
    // Uno que nos compró a nosotros: es cliente del negocio.
    let nuestro = n.cliente(3).await;
    n.escribe(nuestro, "hola, tiene el cometa?").await;
    n.ronda().await;
    n.sale().await;
    comun::sql(&n.b, format!("UPDATE contactos SET etapa = 'vendido' WHERE id = (SELECT contacto_id FROM conversaciones WHERE id = {nuestro})")).await.unwrap();
    n.escribe(nuestro, "ya compré, gracias").await;
    n.ronda().await;
    n.sale().await;
    assert_eq!(n.ve(&format!("conversaciones/{nuestro}")).await["ignorado"], "ya_compro");
    n.pasan(60 * 24).await;
    // Meses después: a él sí se le puede escribir para ofrecerle otro; a los que compraron en otro lado, ni eligiéndolos.
    let v = n.ve("campanas/candidatos").await;
    let v: Vec<(i64, bool)> = v.as_array().unwrap().iter().map(|x| (x["id"].as_i64().unwrap(), x["nuestro"] == true)).collect();
    assert_eq!(v, [(nuestro, true)]);
    let cuerpo = json!({ "conexion": 1, "nombre": "Otro carro", "texto": "Hola, ¿cómo le va con el carrito? Si quiere cambiarlo, se lo recibo en parte de pago", "catalogo": false, "sigue": true, "porDia": 5, "clientes": [c, nuestro], "telefonos": "", "pais": "999" });
    let (r, v) = n.pon("campanas", cuerpo).await;
    assert_eq!(r, StatusCode::OK, "{v}");
    n.pon(&format!("campanas/{}", v[0]["id"]), json!({ "enviar": true })).await;
    let mut salio = vec![];
    for _ in 0..3 {
        campanas::ronda(&n.b, &n.c).await.unwrap();
        salio.extend(n.sale().await);
        comun::sql(&n.b, "UPDATE conexiones SET iniciativa_en = now()").await.unwrap();
    }
    let suyos = |e: &Envio| e.chat == salio[0].chat;
    assert!(!salio.is_empty() && salio.iter().all(suyos) && salio.iter().any(|e| e.texto.contains("parte de pago")), "{salio:?}");
    let x = n.ve(&format!("conversaciones/{nuestro}")).await;
    assert_eq!((&x["ignorado"], &x["etapa"]), (&Value::Null, &json!("vendido")), "sigue constando que nos compró");
    // Le interesa: se le atiende como a cualquiera.
    n.escribe(nuestro, "sí, qué precio tiene el cometa?").await;
    n.ronda().await;
    let d: Vec<(String, Option<String>)> = sqlx::query_as("SELECT resultado, motivo FROM decisiones WHERE conversacion_id = $1 ORDER BY id DESC LIMIT 3").bind(nuestro).fetch_all(&n.b).await.unwrap();
    assert!(!n.sale().await.is_empty(), "contesta: {d:?}");
}

/// Llevaba un mes callado, se le volvió a escribir y no contestó: recibió dos mensajes más en un día, y pidió que no le escribieran (24-dic).
#[tokio::test]
async fn a_quien_no_contesto_cuando_volvimos_a_escribirle_no_se_le_insiste() {
    let n = negocio("aut_no_insistir").await;
    n.modo("respondiendo").await;
    let (mudo, activo) = (n.cliente(1).await, n.cliente(2).await);
    for c in [mudo, activo] {
        n.escribe(c, "busco un farol, tiene?").await;
        n.ronda().await;
        n.sale().await;
    }
    n.pasan(30 * 24).await;
    let (r, v) = n.pon("campanas", json!({ "conexion": 1, "nombre": "Retomar", "texto": "Hola, ¿todavía buscas carrito?", "catalogo": false, "sigue": true, "porDia": 5, "clientes": [mudo, activo], "telefonos": "", "pais": "999" })).await;
    assert_eq!(r, StatusCode::OK, "{v}");
    n.pon(&format!("campanas/{}", v[0]["id"]), json!({ "enviar": true })).await;
    for _ in 0..2 {
        campanas::ronda(&n.b, &n.c).await.unwrap();
        n.sale().await;
        comun::sql(&n.b, "UPDATE conexiones SET iniciativa_en = now()").await.unwrap();
    }
    comun::sql(&n.b, "UPDATE campana_destinos SET hecho_en = now()").await.unwrap();
    let pasan = async |horas: i32| {
        n.pasan(horas).await;
        comun::sql(&n.b, format!("UPDATE campana_destinos SET hecho_en = hecho_en - interval '{horas} hours'")).await.unwrap();
    };
    // Uno contestó: con él se sigue como siempre. Al otro no se le insiste, ni a los dos días ni a la semana.
    n.escribe(activo, "sí, sigo buscando").await;
    n.ronda().await;
    n.sale().await;
    let le_escriben = async |c: i64| {
        seguimiento::ronda(&n.b, &n.c).await.unwrap();
        let v: i64 = sqlx::query_scalar("SELECT count(*) FROM toques WHERE enviado AND conversacion_id = $1").bind(c).fetch_one(&n.b).await.unwrap();
        n.sale().await;
        comun::sql(&n.b, "UPDATE conexiones SET iniciativa_en = now(); UPDATE mensajes SET estado_entrega = 'entregado' WHERE propio").await.unwrap();
        v
    };
    for horas in [50, 24, 96] {
        pasan(horas).await;
        le_escriben(activo).await;
        assert_eq!(le_escriben(mudo).await, 0, "a las {horas} horas más");
    }
    assert!(le_escriben(activo).await <= 2, "ni a quien contestó más de dos seguidos");
    // Ni aunque llegue lo que buscaba, hasta que pasen quince días.
    let llega = "INSERT INTO vehiculos (empresa_id, nombre, anio, precio, estado, llego_en) VALUES (1, 'Marca Farol', 2015, 3500, 'disponible', now())";
    comun::sql(&n.b, llega).await.unwrap();
    assert_eq!(le_escriben(mudo).await, 0, "todavía está descansando");
    pasan(24 * 10).await;
    comun::sql(&n.b, "UPDATE vehiculos SET llego_en = now() WHERE nombre = 'Marca Farol'").await.unwrap();
    for _ in 0..2 {
        le_escriben(mudo).await;
    }
    assert_eq!(le_escriben(mudo).await, 1, "llegó justo lo que buscaba, y ya descansó");
}

#[tokio::test]
async fn cada_cliente_tiene_su_marca_y_cambia_sola() {
    let n = negocio("aut_marcas").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    n.escribe(c, "tiene el cometa?").await;
    let marca = async || {
        orbita_servidor::marcas::ronda(&n.b).await.unwrap();
        n.ve(&format!("conversaciones/{c}")).await["marca"].clone()
    };
    assert_eq!(marca().await, "Interesado");
    n.ronda().await;
    n.sale().await;
    n.escribe(c, "cuánto sería lo último?").await;
    assert_eq!(marca().await, "Negociando");
    n.escribe(c, "ya compré, gracias").await;
    n.ronda().await;
    // Primero se le felicita y se le pregunta cuál (casos 25 y 26 del dueño); al contestar, se aparta.
    assert!(n.textos().await.join(" ").contains("Felicitaciones"));
    n.escribe(c, "ya compré en otro lado").await;
    n.ronda().await;
    assert_eq!(marca().await, Value::Null, "ya tiene la de «No responder»: compró en otro lado");
    // En el teléfono: poner, quitar la de antes y poner la nueva, y al final solo queda la del motivo.
    let v: Vec<(String, String)> = sqlx::query_as("SELECT accion, nombre FROM etiquetas_pedidos ORDER BY id").fetch_all(&n.b).await.unwrap();
    let v: Vec<String> = v.into_iter().map(|(a, b)| format!("{a} {b}")).collect();
    assert_eq!(v, ["poner Interesado", "quitar Interesado", "poner Negociando", "poner No responder", "quitar Negociando"]);
}

#[tokio::test]
async fn termina_lo_que_una_persona_anuncio_y_no_mando() {
    let n = negocio("aut_a_medias").await;
    n.modo("respondiendo").await;
    comun::sql(
        &n.b,
        "UPDATE flujos SET iniciativa_desde = 0, iniciativa_hasta = 1440, rescate = 10;
         UPDATE vehiculos SET fotos = ARRAY['/fotos/a.jpg'], estado = 'disponible';
         INSERT INTO vehiculos (empresa_id, nombre, anio, precio, estado, llego_en, fotos) VALUES (1, 'Marca Farol', 2010, 5100, 'disponible', 'epoch', ARRAY['/fotos/b.jpg'])",
    )
    .await
    .unwrap();
    for (clave, texto) in [("mapa", "-0.25, -78.5"), ("direccion", "Estamos en la Calle Inventada y Otra Calle.")] {
        assert_eq!(n.pon("frases", json!({ "clave": clave, "texto": texto })).await.0, StatusCode::OK);
    }
    let (c, otra) = (n.cliente(1).await, n.cliente(2).await);
    n.mensaje(c, "Muy buenas tardes estimada, me facilitaron su contacto para ayudarle con información de los carritos, también la ubicación del patio", true).await;
    n.mensaje(otra, "Buenas tardes, tengo una llamada perdida de su contacto", true).await;
    orbita_servidor::promesas::ronda(&n.b, &n.c).await.unwrap();
    assert!(n.sale().await.is_empty(), "primero se le da tiempo a la persona");
    n.pasan(1).await;
    orbita_servidor::promesas::ronda(&n.b, &n.c).await.unwrap();
    let v = n.sale().await;
    assert!(v.iter().all(|e| e.chat == v[0].chat), "a la otra no se le anunció nada: {v:?}");
    let en = |t: &str| v.iter().position(|e| e.texto.contains(t)).unwrap_or_else(|| panic!("falta «{t}»: {v:?}"));
    let mapa = v.iter().position(|e| e.archivo.as_ref().is_some_and(|a| a.mime == orbita_datos::punto::MIME)).unwrap();
    let foto = v.iter().position(|e| e.archivo.as_ref().is_some_and(|a| a.mime == "image/jpeg")).unwrap();
    assert!(en("Mi nombre es") < en("mi estimada") && en("Calle Inventada") < mapa && mapa < en("estos son los carritos") && en("estos son los carritos") < foto && foto < en("me visitaría"), "{v:?}");
    orbita_servidor::promesas::ronda(&n.b, &n.c).await.unwrap();
    assert!(n.sale().await.is_empty(), "una sola vez");
}

/// Lo que Órbita no puede dar se queda en la lista, pasen los días que pasen, hasta que una persona lo atiende. Y vale para los chats que ella no contesta (dueño, 25-dic).
#[tokio::test]
async fn ponerme_al_dia_dice_que_necesita_cada_uno_hasta_que_se_atiende() {
    let n = negocio("aut_ponerme_al_dia").await;
    let (papel, llamada, video) = (n.cliente(1).await, n.cliente(2).await, n.cliente(3).await);
    n.mensaje(papel, "necesito la copia de la matrícula por favor", false).await;
    n.mensaje(papel, "me envía la foto de la matrícula", false).await;
    n.mensaje(llamada, "me puede llamar?", false).await;
    n.mensaje(video, "me manda un video del carro por favor", false).await;
    let ver = async || {
        orbita_servidor::pendientes::ronda(&n.b).await.unwrap();
        let v = n.ve("pendientes").await;
        assert_eq!(n.ve("contadores").await["pendientes"], v.as_array().unwrap().len());
        v.as_array().unwrap().iter().map(|x| (x["conversacion"].as_i64().unwrap(), x["necesita"].clone())).collect::<Vec<_>>()
    };
    let todos = [(papel, json!(["Quiere la copia de la matrícula"])), (llamada, json!(["Quiere que lo llames"])), (video, json!(["Quiere un video del vehículo"]))];
    assert_eq!(ver().await, todos, "uno por cliente, sin repetir");
    // Verlo no lo quita, ni que pasen tres días.
    assert_eq!(n.pon(&format!("avisos/{papel}/vistos"), json!({})).await.0, StatusCode::OK);
    n.pasan(72).await;
    assert_eq!(ver().await, todos);
    // A quien pide un papel no le basta con que le escriban; a quien pide que lo llamen, sí.
    n.mensaje(papel, "Claro, ya se la busco", true).await;
    n.mensaje(llamada, "Ya le llamo", true).await;
    assert_eq!(ver().await, [todos[0].clone(), todos[2].clone()]);
    let ahora: i64 = sqlx::query_scalar("SELECT floor(extract(epoch FROM now()))::bigint").fetch_one(&n.b).await.unwrap();
    mensajes::guardar(&n.b, 1, papel, Origen::EnVivo, &[Nuevo { propio: true, tipo: "imagen".into(), texto: None, ..m("la-matricula", Some(ahora + 1)) }]).await.unwrap();
    assert_eq!(ver().await, [todos[2].clone()], "se la mandó: se quita sola");
    // Queda con qué lo atendió, para aprender de eso.
    let con: i64 = sqlx::query_scalar("SELECT count(*) FROM avisos WHERE atendido_en IS NOT NULL AND respuesta_id IS NOT NULL").fetch_one(&n.b).await.unwrap();
    assert_eq!(con, 3);
    let (r, v) = n.pon(&format!("pendientes/{video}/atendido"), json!({})).await;
    assert_eq!((r, v), (StatusCode::OK, json!([])));
    assert_eq!(n.pon(&format!("pendientes/{video}/atendido"), json!({})).await.0, StatusCode::NOT_FOUND);
    let g = entrar(&n.a, "v1@prueba").await;
    assert!(pedir(&n.a, "/api/pendientes", &g).await.0.is_client_error(), "solo el dueño");
}

/// Lo llamó, le escribió de cuál hablaron y en cuánto se lo deja, y colgó: Órbita manda la foto con sus datos, repite ese precio y pregunta el día (dueño, 25-dic).
#[tokio::test]
async fn despues_de_una_llamada_sigue_con_lo_que_hablo_el_dueno() {
    let n = negocio("aut_tras_llamada").await;
    n.modo("respondiendo").await;
    comun::sql(&n.b, "UPDATE flujos SET iniciativa_desde = 0, iniciativa_hasta = 1440, rescate = 10; UPDATE vehiculos SET fotos = ARRAY['/fotos/a.jpg'], estado = 'disponible', precio = 8900 WHERE nombre = 'Marca Cometa'").await.unwrap();
    let c = n.cliente(1).await;
    n.mensaje(c, "Como está amigo Juan Prueba, sobre el Cometa", true).await;
    n.mensaje(c, "Ahí le ofrezco los 8500 si puedo amigo", true).await;
    orbita_servidor::promesas::ronda(&n.b, &n.c).await.unwrap();
    assert!(n.sale().await.is_empty(), "puede seguir en la llamada");
    n.pasan(1).await;
    orbita_servidor::promesas::ronda(&n.b, &n.c).await.unwrap();
    let v = n.sale().await;
    let foto = v.iter().position(|e| e.archivo.as_ref().is_some_and(|a| a.mime == "image/jpeg")).unwrap_or_else(|| panic!("{v:?}"));
    let precio = v.iter().position(|e| e.texto.contains("8.500")).unwrap_or_else(|| panic!("{v:?}"));
    assert!(foto < precio && v.last().unwrap().texto.contains("ué día"), "{v:?}");
    orbita_servidor::promesas::ronda(&n.b, &n.c).await.unwrap();
    assert!(n.sale().await.is_empty(), "una sola vez");
    let de: Vec<(i64, String)> = sqlx::query_as("SELECT monto, de FROM rebajas").fetch_all(&n.b).await.unwrap();
    assert_eq!(de, [(8500, "persona".to_owned())]);
}

#[tokio::test]
async fn la_prueba_real_solo_llega_al_chat_de_prueba() {
    let n = negocio("aut_prueba").await;
    n.modo("respondiendo").await;
    let (cliente, mio) = (n.cliente(1).await, n.cliente(2).await);
    comun::sql(&n.b, "UPDATE vehiculos SET externo = 'TST1', fotos = ARRAY['/fotos/a.jpg'] WHERE nombre = 'Marca Cometa'").await.unwrap();
    let ensayo = json!({ "texto": "sigue disponible el cometa?", "primero": true, "mandar": true });
    assert_ne!(n.pon("flujos/ensayar", ensayo.clone()).await.0, StatusCode::OK, "sin chat de prueba no sale nada");
    assert!(n.sale().await.is_empty());
    assert_eq!(n.pon(&format!("conversaciones/{cliente}/prueba"), json!({ "es": true })).await.0, StatusCode::OK);
    assert_eq!(n.pon(&format!("conversaciones/{mio}/prueba"), json!({ "es": true })).await.0, StatusCode::OK);
    assert_eq!(n.ve(&format!("conversaciones/{cliente}")).await["dePrueba"], false, "solo hay uno");
    for _ in 0..2 {
        let (r, j) = n.pon("flujos/ensayar", ensayo.clone()).await;
        assert_eq!(r, StatusCode::OK, "{j}");
        assert_ne!(n.pon("flujos/ensayar", ensayo.clone()).await.0, StatusCode::OK, "no se mezclan dos pruebas");
        let v = n.sale().await;
        assert!(v.len() >= 3 && v.iter().any(|e| e.archivo.is_some()) && v.iter().all(|e| e.chat == v[0].chat), "{v:?}");
    }
    assert!(n.ve(&format!("conversaciones/{cliente}/mensajes")).await["mensajes"].as_array().unwrap().is_empty());
    assert_ne!(n.pon("flujos/ensayar", json!({ "texto": "jajaja", "primero": false, "mandar": true })).await.0, StatusCode::OK);
}

#[tokio::test]
async fn varios_clientes_a_la_vez_cada_uno_recibe_lo_suyo_en_orden_y_sin_repetir() {
    let n = negocio("aut_varios").await;
    n.modo("respondiendo").await;
    let (c1, c2, c3) = (n.cliente(1).await, n.cliente(2).await, n.cliente(3).await);
    for (c, t) in [(c1, "cuánto cuesta el cometa?"), (c2, "hola buenas"), (c3, "tienen el cometa?")] {
        n.escribe(c, t).await;
    }
    n.ronda().await;
    // Una segunda vuelta no decide otra vez lo mismo.
    n.ronda().await;
    let v = n.sale().await;
    let chats: Vec<&str> = v.iter().map(|e| e.chat.as_str()).collect();
    // Lo de un cliente sale junto, sin mezclarse con lo de otro.
    let mut vistos: Vec<&str> = chats.clone();
    vistos.dedup();
    let mut unicos = vistos.clone();
    unicos.sort();
    unicos.dedup();
    assert_eq!(vistos.len(), unicos.len(), "cada cliente en un solo tramo: {chats:?}");
    assert_eq!(unicos.len(), 3, "{chats:?}");
    let ids: std::collections::HashSet<&str> = v.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids.len(), v.len(), "ningún envío repetido");
    assert!(n.sale().await.is_empty(), "y no queda nada más");
}

/// Hace que ya haya pasado ese rato desde lo último que se escribió, sin que cambie nada más.
async fn minutos(n: &Negocio, cuantos: i32) {
    comun::sql(
        &n.b,
        format!(
            "UPDATE mensajes SET enviado_en = enviado_en - interval '{cuantos} minutes', recibido_en = recibido_en - interval '{cuantos} minutes';
             UPDATE decisiones SET creada_en = creada_en - interval '{cuantos} minutes';
             UPDATE conversaciones SET ayuda_en = ayuda_en - interval '{cuantos} minutes', retomada_en = retomada_en - interval '{cuantos} minutes',
               sostenida_en = sostenida_en - interval '{cuantos} minutes'"
        ),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn si_nadie_interviene_no_deja_al_cliente_esperando() {
    let n = negocio("aut_rescate").await;
    n.modo("respondiendo").await;
    let retoma = async || {
        flujos::retomar(&n.b, &n.c).await.unwrap();
        n.textos().await
    };
    let c = n.cliente(1).await;
    let ver = || async { n.ve(&format!("conversaciones/{c}")).await };
    n.escribe(c, "ustedes arreglan refrigeradoras a domicilio en Latacunga").await;
    n.ronda().await;
    assert!(n.textos().await.is_empty() && ver().await["ayuda"].is_string());
    assert!(retoma().await.is_empty(), "primero se espera a la persona");

    // Pasan once minutos y nadie contestó: sostiene la conversación, una vez, y el aviso sigue puesto.
    minutos(&n, 11).await;
    let v = retoma().await;
    assert!(v.len() == 1 && ver().await["ayuda"].is_string(), "{v:?}");
    minutos(&n, 11).await;
    assert!(retoma().await.is_empty(), "no insiste con lo mismo");

    // El cliente vuelve a escribir algo que Órbita sí sabe: lo contesta, sin tener que esperar otra vez a nadie.
    n.escribe(c, "cuánto cuesta el cometa?").await;
    n.ronda().await;
    let v = n.textos().await;
    assert!(v.len() == 1 && v[0].contains("$8.900"), "lo que sí sabe lo contesta enseguida (24-dic): {v:?}");
    n.escribe(c, "me pasa el catálogo").await;
    n.ronda().await;
    assert_eq!(n.textos().await.len(), 1, "ya la lleva Órbita otra vez");

    // A una persona no se le pisa; si se va y no vuelve, sí se contesta.
    let otro = n.cliente(2).await;
    let mut a = n.ve("flujos").await["ajustes"].clone();
    a["pausa"] = json!(60);
    n.pon("flujos", a).await;
    comun::sql(&n.b, "UPDATE flujos SET encendido_en = 'epoch'").await.unwrap();
    n.escribe(otro, "hola").await;
    n.mensaje(otro, "hola, qué carro buscas?", true).await;
    n.escribe(otro, "cuánto cuesta el cometa?").await;
    n.ronda().await;
    comun::sql(&n.b, format!("UPDATE mensajes SET recibido_en = now() - interval '15 seconds' WHERE conversacion_id = {otro}")).await.unwrap();
    assert!(retoma().await.is_empty(), "la persona puede estar por contestar");
    minutos(&n, 15).await;
    assert_eq!(retoma().await.len(), 1, "es un dato que Órbita sabe y nadie volvió");

    // Con lo automático apagado en ese chat, nunca.
    let tres = n.cliente(3).await;
    n.escribe(tres, "ustedes arreglan refrigeradoras a domicilio en Latacunga").await;
    n.ronda().await;
    n.pon(&format!("conversaciones/{tres}/automatico"), json!({ "modo": "apagado" })).await;
    minutos(&n, 30).await;
    assert!(retoma().await.is_empty());
}

/// «Tu Auto Ideal» es un nombre: al tratar de usted no se vuelve «Su Auto Ideal».
#[tokio::test]
async fn el_nombre_del_negocio_no_cambia_al_tratar_de_usted() {
    let n = negocio("aut_de_usted").await;
    n.modo("respondiendo").await;
    comun::sql(&n.b, "UPDATE empresas SET nombre = 'Tu Auto Ideal' WHERE id = 1").await.unwrap();
    let c = n.cliente(1).await;
    n.escribe(c, "hola buenas tardes").await;
    n.ronda().await;
    let v = n.textos().await.join("\n");
    assert!(v.contains("le saluda") && v.contains("Tu Auto Ideal") && !v.contains("Su Auto"), "{v}");
}

/// «¿Este auto es ex taxi?»: no se inventa. Se le pregunta al dueño en su chat, se le contesta al cliente y la próxima vez ya se sabe.
#[tokio::test]
async fn pregunta_al_dueno_lo_que_no_sabe_y_lo_recuerda() {
    let n = negocio("aut_cerebro").await;
    n.modo("respondiendo").await;
    let (mio, c, otro) = (n.cliente(1).await, n.cliente(2).await, n.cliente(3).await);
    n.pon(&format!("conversaciones/{mio}/prueba"), json!({ "es": true })).await;
    comun::sql(&n.b, "UPDATE conexiones SET estado = 'conectada', envia = true").await.unwrap();
    comun::sql(&n.b, "UPDATE flujos SET zona = zona").await.unwrap();
    n.escribe(c, "el cometa es ex taxi?").await;
    n.ronda().await;
    let v = n.textos().await.join("\n");
    assert!(v.contains("confirmo") && !v.contains("Sí"), "{v}");
    // Que alguien le prometa averiguarlo no es la respuesta: la pregunta sigue abierta y no se aprende nada.
    comun::sql(&n.b, "UPDATE mensajes SET recibido_en = recibido_en - interval '5 seconds', enviado_en = enviado_en - interval '5 seconds'").await.unwrap();
    n.mensaje(c, "Déjeme confirmarle bien ese dato y le aviso", true).await;
    cerebro::vuelta(&n.b, &n.c, 0).await.unwrap();
    let quedan: (i64, i64) = sqlx::query_as("SELECT (SELECT count(*) FROM preguntas WHERE respondida_en IS NULL), (SELECT count(*) FROM saberes)").fetch_one(&n.b).await.unwrap();
    assert_eq!(quedan, (1, 0));
    // De noche no se le pregunta: se fuerza una hora del día moviendo la zona del negocio.
    let hora: i32 = sqlx::query_scalar("SELECT extract(hour FROM now() AT TIME ZONE 'UTC')::int").fetch_one(&n.b).await.unwrap();
    comun::sql(&n.b, format!("UPDATE flujos SET zona = {}", (12 - hora) * 60)).await.unwrap();
    cerebro::vuelta(&n.b, &n.c, 0).await.unwrap();
    let fila: (String, String) = sqlx::query_as("SELECT m.texto, m.id_externo FROM mensajes m WHERE m.conversacion_id = $1 AND m.propio AND m.automatico ORDER BY m.id DESC LIMIT 1").bind(mio).fetch_one(&n.b).await.unwrap();
    assert!(fila.0.contains("ex taxi") && fila.0.contains("citando"), "{}", fila.0);
    // Contesta citando.
    n.escribe(mio, "no, es de uso particular").await;
    sqlx::query("UPDATE mensajes SET cita_a = $1 WHERE conversacion_id = $2 AND texto = 'no, es de uso particular'").bind(&fila.1).bind(mio).execute(&n.b).await.unwrap();
    cerebro::vuelta(&n.b, &n.c, 0).await.unwrap();
    let dicho: String = sqlx::query_scalar("SELECT texto FROM mensajes WHERE conversacion_id = $1 AND propio ORDER BY id DESC LIMIT 1").bind(c).fetch_one(&n.b).await.unwrap();
    assert!(dicho.contains("no, es de uso particular"), "{dicho}");
    n.sale().await;
    // El siguiente que lo pregunta ya no espera a nadie.
    n.escribe(otro, "ese cometa fue taxi?").await;
    n.ronda().await;
    let v = n.textos().await.join("\n");
    assert!(v.to_lowercase().contains("uso particular"), "{v}");
}

/// Un caso real (22-dic): el dueño dijo en un audio «ya le mando las fotos» y se le pasó; y en otro, «recién la vendí», con el catálogo
/// todavía diciendo que estaba.
#[tokio::test]
async fn cumple_lo_que_el_dueno_prometio_y_aprende_de_lo_que_dice() {
    let n = negocio("aut_promete").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    let pasan = async |s: i32| comun::sql(&n.b, format!("UPDATE mensajes SET recibido_en = recibido_en - interval '{s} seconds', enviado_en = enviado_en - interval '{s} seconds'")).await.unwrap();
    n.mensaje(c, "y el cometa amigo?", false).await;
    n.mensaje(c, "Sí lo tengo mi pana, ya le mando las fotos de ese", true).await;
    promesas::ronda(&n.b, &n.c).await.unwrap();
    assert!(n.sale().await.is_empty(), "las puede estar mandando él");
    pasan(14).await;
    promesas::ronda(&n.b, &n.c).await.unwrap();
    let v = n.textos().await.join("\n");
    assert!(v.contains("$8.900") && !v.contains("Dueño A"), "va lo de ese, sin presentarse: {v}");
    promesas::ronda(&n.b, &n.c).await.unwrap();
    assert!(n.sale().await.is_empty(), "una sola vez");

    // Dice que se vendió: no se ofrece más, y se le recuerda marcarlo.
    n.escribe(c, "me interesa el cometa").await;
    n.mensaje(c, "Mi panita, recién lo vendí", true).await;
    promesas::escuchar(&n.b).await.unwrap();
    let estado: (bool,) = sqlx::query_as("SELECT dicho_vendido_en IS NOT NULL FROM vehiculos WHERE nombre = 'Marca Cometa'").fetch_one(&n.b).await.unwrap();
    let avisos: Vec<(String,)> = sqlx::query_as("SELECT texto FROM avisos").fetch_all(&n.b).await.unwrap();
    assert!(estado.0 && avisos.iter().any(|a| a.0.contains("ya se vendió")), "{avisos:?}");
    let otro = n.cliente(2).await;
    n.escribe(otro, "todavía tiene el cometa?").await;
    n.ronda().await;
    let v = n.textos().await.join("\n");
    assert!(!v.contains("disponible") && !v.contains("todavía lo tengo"), "{v}");
}

/// Quien dejó su número en otra parte y el dueño lo registró: le puede escribir él primero, y lo que estaba preparado ya no sale (dueño, 25-dic).
#[tokio::test]
async fn el_dueno_escribe_primero_a_quien_registro() {
    let n = negocio("aut_primero_el").await;
    n.modo("respondiendo").await;
    let clave = |x: u8| format!("0123456789abcd{x:02}");
    // Un número cualquiera, que nadie registró: no.
    let ajeno = n.cliente(8).await;
    assert_ne!(n.pon(&format!("conversaciones/{ajeno}/mensajes"), json!({ "clave": clave(1), "texto": "Hola amigo" })).await.0, StatusCode::OK);
    let abrir = json!({ "telefono": "999000000007", "nombre": "Ana", "contexto": "por messenger", "texto": "Hola Ana", "vehiculos": [], "gancho": null, "sigue": true });
    let (r, k) = n.pon("campanas", json!({ "conexion": 1, "nombre": "Una", "texto": "Cada uno", "catalogo": false, "sigue": true, "porDia": 10, "clientes": [], "telefonos": "", "pais": "999", "aperturas": [abrir] })).await;
    assert_eq!(r, StatusCode::OK, "{k}");
    let c: i64 = sqlx::query_scalar("SELECT max(conversacion_id) FROM campana_destinos").fetch_one(&n.b).await.unwrap();
    let (r, v) = n.pon(&format!("conversaciones/{c}/mensajes"), json!({ "clave": clave(2), "texto": "Hola amigo, vi que tiene un carro para un cambio" })).await;
    assert_eq!(r, StatusCode::OK, "{v}");
    let v: Vec<String> = sqlx::query_scalar("SELECT texto FROM mensajes WHERE conversacion_id = $1").bind(c).fetch_all(&n.b).await.unwrap();
    assert_eq!(v, ["Hola amigo, vi que tiene un carro para un cambio"]);
    comun::sql(&n.b, "UPDATE mensajes SET estado_entrega = 'entregado'").await.unwrap();
    n.pon(&format!("campanas/{}", k[0]["id"]), json!({ "enviar": true })).await;
    campanas::ronda(&n.b, &n.c).await.unwrap();
    assert!(n.sale().await.is_empty(), "no se presenta dos veces");
}

#[tokio::test]
async fn abre_conversacion_con_lo_que_sabe_y_de_uno_en_uno() {
    let n = negocio("aut_apertura").await;
    n.modo("apagado").await;
    comun::sql(&n.b, "UPDATE vehiculos SET externo = 'TST1', fotos = ARRAY['/fotos/a.jpg', '/fotos/b.jpg', '/fotos/c.jpg', '/fotos/d.jpg', '/fotos/e.jpg'] WHERE nombre = 'Marca Cometa'").await.unwrap();
    let ya = n.cliente(1).await;
    n.escribe(ya, "hola").await;
    let filas = json!([
        { "telefono": "+999 000000005", "nombre": "Luis Pérez", "contexto": "por messenger, el cometa, es medio pesado" },
        { "telefono": "999000000006", "contexto": "" },
        { "telefono": "999000000006" },
        { "telefono": "999000000001", "contexto": "" },
        { "telefono": "12" }
    ]);
    let pedido = json!({ "conexion": 1, "pais": "999", "origen": "", "filas": filas });
    let (r, v) = n.pon("campanas/preparar", pedido.clone()).await;
    assert_eq!(r, StatusCode::OK, "{v}");
    let t = v[0]["texto"].as_str().unwrap();
    assert!(t.contains("Luis") && t.contains("por Messenger") && t.contains("el Marca Cometa 2016") && !t.contains("pesado") && !t.contains('{'), "{t}");
    assert!(v[0]["puntos"].as_i64().unwrap() >= 70, "{v}");
    assert!(v[1]["texto"].as_str().unwrap().contains('?') && v[1]["nombre"].is_null());
    assert_eq!(v[2]["impide"], "Está repetido más arriba");
    assert_eq!(v[3]["impide"], "Hablaron hace poco");
    assert_eq!(v[4]["impide"], "No parece un teléfono");
    assert!(n.sale().await.is_empty(), "preparar no envía nada");

    let abrir = |i: usize, tel: &str| json!({ "telefono": tel, "nombre": v[i]["nombre"].as_str().unwrap_or(""), "contexto": "por messenger", "texto": v[i]["texto"], "vehiculos": v[i]["vehiculos"], "gancho": v[i]["gancho"], "sigue": true });
    let cuerpo = json!({ "conexion": 1, "nombre": "Aperturas", "texto": "Cada uno con su mensaje", "catalogo": false, "sigue": true, "porDia": 10,
                         "clientes": [], "telefonos": "", "pais": "999", "aperturas": [abrir(0, "999000000005"), abrir(1, "999000000006")] });
    let (r, k) = n.pon("campanas", cuerpo).await;
    assert_eq!((r, &k[0]["total"], &k[0]["estado"], &k[0]["propia"]), (StatusCode::OK, &json!(2), &json!("pausada"), &json!(true)), "{k}");
    campanas::ronda(&n.b, &n.c).await.unwrap();
    assert!(n.sale().await.is_empty(), "nace en pausa: la empieza el dueño");
    n.pon(&format!("campanas/{}", k[0]["id"]), json!({ "enviar": true })).await;

    // Uno solo, aunque se insista: el segundo espera a que salga el primero y pasen unos minutos.
    for _ in 0..3 {
        campanas::ronda(&n.b, &n.c).await.unwrap();
    }
    let x = n.sale().await;
    assert!(x.iter().all(|e| e.chat == "999000000005@s.whatsapp.net"), "jamás a dos a la vez: {x:?}");
    let fotos = x.iter().filter(|e| e.archivo.as_ref().is_some_and(|a| a.mime == "image/jpeg")).count();
    assert_eq!((fotos, x.iter().filter(|e| e.archivo.as_ref().is_some_and(|a| a.mime == "application/pdf")).count()), (3, 1), "{x:?}");
    assert!(x[0].texto.contains("Luis") && x[0].archivo.is_none() && x.last().unwrap().texto.ends_with('?'), "{x:?}");
    campanas::ronda(&n.b, &n.c).await.unwrap();
    assert!(n.sale().await.is_empty(), "entre uno y otro pasan minutos");
    let espera: i64 = sqlx::query_scalar("SELECT extract(epoch FROM iniciativa_en - now())::bigint FROM conexiones WHERE id = 1").fetch_one(&n.b).await.unwrap();
    assert!((110..=245).contains(&espera), "{espera}");

    // Contesta «sí»: sigue Órbita, hacia la cita.
    let c: i64 = sqlx::query_scalar("SELECT conversacion_id FROM campana_destinos ORDER BY id LIMIT 1").fetch_one(&n.b).await.unwrap();
    n.escribe(c, "si").await;
    n.ronda().await;
    let r = n.textos().await;
    assert!(r.len() == 1 && r[0].contains('?'), "{r:?}");
}

#[tokio::test]
async fn si_casi_nadie_contesta_se_detiene_y_avisa() {
    let n = negocio("aut_freno").await;
    n.modo("apagado").await;
    let telefonos: String = (10..26).map(|i| format!("9990000000{i}\n")).collect();
    let (_, k) = n.pon("campanas", json!({ "conexion": 1, "nombre": "Prueba", "texto": "Hola, ¿sigues buscando carro?", "catalogo": false, "sigue": false, "porDia": 50,
                                      "clientes": [], "telefonos": telefonos, "pais": "999" })).await;
    let ruta = format!("campanas/{}", k[0]["id"]);
    n.pon(&ruta, json!({ "enviar": true })).await;
    comun::sql(&n.b, "UPDATE campana_destinos SET estado = 'enviado', hecho_en = now() - interval '2 days' WHERE id <= 12").await.unwrap();
    campanas::ronda(&n.b, &n.c).await.unwrap();
    assert!(n.sale().await.is_empty());
    let x = n.ve("campanas").await[0].clone();
    assert!(x["estado"] == "pausada" && x["freno"].as_str().unwrap().contains("0 de los últimos 12"), "{x}");
    // El dueño lo revisó y decide seguir: se vuelve a contar desde ahí.
    n.pon(&ruta, json!({ "enviar": true })).await;
    campanas::ronda(&n.b, &n.c).await.unwrap();
    assert_eq!(n.sale().await.len(), 1);
}

#[tokio::test]
async fn aunque_escriban_varios_a_la_vez_se_le_habla_a_uno_por_vez() {
    let n = negocio("aut_cola").await;
    n.modo("respondiendo").await;
    for i in 1..=4 {
        let c = n.cliente(i).await;
        n.escribe(c, "hola, cuánto cuesta el cometa?").await;
    }
    n.ronda().await;
    let chats: Vec<String> = n.sale().await.into_iter().map(|e| e.chat).collect();
    let mut seguidos = chats.clone();
    seguidos.dedup();
    assert_eq!(seguidos.len(), 4, "termina con uno antes de empezar con otro: {chats:?}");
    assert!(chats.len() > 4, "cada respuesta va en varios mensajes cortos");
}

#[tokio::test]
async fn la_cita_se_anota_se_confirma_y_se_recuerda() {
    let n = negocio("aut_cita").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    n.escribe(c, "puedo ir a ver el cometa mañana a las 10 de la mañana?").await;
    n.ronda().await;
    let v = n.textos().await;
    assert!(v.len() == 1 && v[0].contains("mañana a las 10:00") && v[0].contains("Le confirmo"), "{v:?}");
    let z = n.ve("citas").await[0].clone();
    assert_eq!((&z["estado"], &z["vehiculo"], &z["conversacion"]), (&json!("por_confirmar"), &json!("Marca Cometa 2016"), &json!(c)), "{z}");
    assert_eq!(n.ve(&format!("conversaciones/{c}")).await["cita"]["estado"], "por_confirmar");

    // El dueño la confirma con un toque y Órbita vuelve a encargarse.
    let ruta = format!("citas/{}", z["id"]);
    let g = entrar(&n.a, "b@prueba").await;
    assert_eq!(enviar(&n.a, &format!("/api/{ruta}"), &g, json!({ "estado": "confirmada", "avisar": true })).await.0, StatusCode::NOT_FOUND, "otra empresa no la ve");
    let (r, j) = n.pon(&ruta, json!({ "estado": "confirmada", "avisar": true })).await;
    assert_eq!(r, StatusCode::OK, "{j}");
    let v = n.textos().await;
    assert!(v.len() == 1 && v[0].contains("Le espero mañana a las 10:00") && v[0].contains("pregunte por"), "{v:?}");
    let x = n.ve(&format!("conversaciones/{c}")).await;
    assert_eq!((&x["entregada"], &x["ayuda"]), (&json!(false), &Value::Null));

    // Se la recuerda antes, una sola vez. A un minuto y no a dos horas: cerca de medianoche, dos horas ya son otro día.
    let recordar = async || {
        seguimiento::ronda(&n.b, &n.c).await.unwrap();
        n.textos().await
    };
    assert!(recordar().await.is_empty(), "falta mucho");
    comun::sql(&n.b, "UPDATE citas SET para = now() + interval '1 minute', acordada_en = now() - interval '1 day', vispera_en = now()").await.unwrap();
    let v = recordar().await;
    assert!(v.len() == 1 && v[0].contains("Todo en pie?") && v[0].contains("Cometa"), "{v:?}");
    assert!(recordar().await.is_empty());

    // Cambia de hora: es la misma cita y hay que volver a confirmarla.
    n.escribe(c, "mejor voy pasado mañana a las 11 am").await;
    n.ronda().await;
    let v = n.ve("citas").await;
    let que: Vec<(Option<String>, Option<String>)> = sqlx::query_as("SELECT motivo, texto FROM decisiones ORDER BY id DESC LIMIT 1").fetch_all(&n.b).await.unwrap();
    assert_eq!((v.as_array().unwrap().len(), &v[0]["estado"]), (1, &json!("por_confirmar")), "{v} {que:?}");
    n.textos().await;
    n.pon(&ruta, json!({ "estado": "cumplida", "avisar": false })).await;
    assert_eq!(n.ve("medicion/30").await["embudo"]["vinieron"], 1);
}

#[tokio::test]
async fn con_dos_dias_posibles_se_le_recuerda_cada_uno_y_si_no_se_sabe_se_le_pregunta() {
    let n = negocio("aut_dos_dias").await;
    n.modo("respondiendo").await;
    comun::sql(&n.b, "UPDATE flujos SET citas_solas = true").await.unwrap();
    let c = n.cliente(1).await;
    n.escribe(c, "mañana o pasado mañana puedo ir a ver el cometa").await;
    n.ronda().await;
    let v = n.textos().await;
    assert!(v.len() == 1 && v[0].contains("Sin problema") && !v[0].contains('?'), "{v:?}");
    let z = n.ve("citas").await[0].clone();
    assert_eq!((&z["estado"], &z["sinHora"], z["otros"].as_array().unwrap().len()), (&json!("confirmada"), &json!(true), 1), "{z}");

    let recordar = async || {
        seguimiento::ronda(&n.b, &n.c).await.unwrap();
        comun::sql(&n.b, "UPDATE conexiones SET iniciativa_en = now()").await.unwrap();
        n.textos().await
    };
    // Llega el primer día: a cualquier hora que corra la prueba, el recordatorio de ese día ya tocaba.
    comun::sql(&n.b, "UPDATE flujos SET iniciativa_desde = 0, iniciativa_hasta = 1440").await.unwrap();
    comun::sql(&n.b, "UPDATE citas SET para = date_trunc('day', now() AT TIME ZONE 'UTC') AT TIME ZONE 'UTC' + interval '1439 minutes', acordada_en = now() - interval '2 days', vispera_en = now()").await.unwrap();
    comun::sql(&n.b, "UPDATE citas SET sin_hora = true").await.unwrap();
    let toca_ya: bool = sqlx::query_scalar("SELECT extract(hour FROM now() AT TIME ZONE 'UTC') * 60 + extract(minute FROM now()) BETWEEN 31 AND 1435").fetch_one(&n.b).await.unwrap();
    if !toca_ya {
        // Alrededor de la medianoche universal no hay «ese día» que probar.
        return;
    }
    let v = recordar().await;
    assert!(v.len() == 1 && v[0].contains("e espero hoy o ") && v[0].contains("Qué día le queda mejor?"), "{v:?}");
    assert!(recordar().await.is_empty(), "una sola vez");
    // No vino: vale el otro día, y también se le recuerda.
    n.pasan(23).await;
    comun::sql(&n.b, "UPDATE citas SET para = now() - interval '1 minute', otros = ARRAY[date_trunc('day', now() AT TIME ZONE 'UTC') AT TIME ZONE 'UTC' + interval '1439 minutes']").await.unwrap();
    orbita_datos::citas::al_otro_dia(&n.b, 1).await.unwrap();
    comun::sql(&n.b, "UPDATE citas SET vispera_en = now()").await.unwrap();
    let v = recordar().await;
    assert!(v.len() == 1 && v[0].contains("Hoy tengo todo listo") && v[0].contains("A qué hora le queda bien?"), "{v:?}");
    // Tampoco se supo: se le pregunta una vez, con amabilidad.
    n.pasan(50).await;
    comun::sql(&n.b, "UPDATE citas SET para = now() - interval '40 hours'").await.unwrap();
    let v = recordar().await;
    assert!(v.len() == 1 && v[0].contains("disculpe que le escriba a esta hora") && v[0].contains("Pudo venir"), "{v:?}");
    assert!(recordar().await.is_empty());
    // No pudo: se vuelve a agendar. Otro cuenta que sí vino, y queda anotado.
    n.escribe(c, "no pude ir amigo, se me complicó").await;
    n.ronda().await;
    assert!(n.textos().await[0].contains("qué día le queda bien?"));
}

#[tokio::test]
async fn a_quien_se_atendio_en_el_patio_le_va_solo_lo_suyo() {
    let n = negocio("aut_patio").await;
    n.modo("respondiendo").await;
    comun::sql(&n.b, "UPDATE flujos SET iniciativa_desde = 0, iniciativa_hasta = 1440").await.unwrap();
    let (c, otro) = (n.cliente(1).await, n.cliente(2).await);
    n.mensaje(c, "Cómo está mi estimado, le saluda Ana del local", true).await;
    n.mensaje(c, "Ahí me avisa cuando venga para el Cometa", true).await;
    n.mensaje(otro, "Le atendí hoy en el patio", true).await;
    let pasa = async || {
        orbita_servidor::promesas::ronda(&n.b, &n.c).await.unwrap();
        n.textos().await
    };
    comun::sql(&n.b, "UPDATE mensajes SET enviado_en = enviado_en - interval '2 minutes', recibido_en = recibido_en - interval '2 minutes'").await.unwrap();
    // Uno lo marca con el botón; en el otro lo escribió en el chat y no dijo de cuál.
    assert_eq!(n.pon(&format!("conversaciones/{c}/patio"), json!({})).await.0, StatusCode::OK);
    let v = pasa().await;
    assert!(v.len() == 2 && v[0].contains("Un gusto saludarle hoy en el patio mi estimado") && v[0].contains("la información del Cometa"), "{v:?}");
    assert!(v[1].contains("cuál de los carritos que vio le gustó más?") && !v[1].contains("saludarle"), "{v:?}");
    assert!(pasa().await.is_empty(), "una sola vez");
    let z = n.ve("citas").await;
    assert!(z.as_array().unwrap().len() == 2 && z.as_array().unwrap().iter().all(|z| z["estado"] == "cumplida"), "{z}");
    assert!(z.as_array().unwrap().iter().any(|z| z["vehiculo"] == "Marca Cometa 2016"), "{z}");
}

#[tokio::test]
async fn reaccionar_es_atender() {
    let n = negocio("aut_reaccion").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    n.escribe(c, "el sábado voy a ver el cometa").await;
    let id: String = sqlx::query_scalar("SELECT id_externo FROM mensajes WHERE conversacion_id = $1 AND NOT propio").bind(c).fetch_one(&n.b).await.unwrap();
    orbita_datos::mensajes::reaccion(&n.b, c, &id, "🤝").await.unwrap();
    n.ronda().await;
    assert!(n.sale().await.is_empty(), "una persona ya le contestó con la reacción");
    // La quita: vuelve a estar por contestar.
    orbita_datos::mensajes::reaccion(&n.b, c, &id, "").await.unwrap();
    n.ronda().await;
    assert_eq!(n.textos().await.len(), 1);
}

#[tokio::test]
async fn mide_las_ganas_de_cada_cliente_y_cuantos_llegan_a_la_cita() {
    let n = negocio("aut_medir").await;
    n.modo("apagado").await;
    let (listo, curioso, callado) = (n.cliente(1).await, n.cliente(2).await, n.cliente(3).await);
    n.escribe(listo, "necesito un carro urgente para trabajar, ya tengo la plata").await;
    n.mensaje(listo, "tengo el cometa", true).await;
    n.escribe(listo, "voy mañana a las 10").await;
    n.escribe(curioso, "me pasa el catálogo").await;
    n.mensaje(curioso, "ahí te va", true).await;
    n.escribe(curioso, "solo preguntaba, más adelante le aviso").await;
    n.escribe(callado, "precio del cometa").await;
    n.mensaje(callado, "8.900", true).await;
    while orbita_servidor::aprender::medir_pendientes(&n.b).await.unwrap() > 0 {}
    let x = n.ve(&format!("conversaciones/{listo}")).await;
    assert!(x["interes"].as_i64().unwrap() >= 80 && x["interesPor"].to_string().contains("Le urge"), "{x}");
    let y = n.ve(&format!("conversaciones/{curioso}")).await;
    assert!(y["interes"].as_i64().unwrap() < 25);
    // En la lista se ve de cuál se viene hablando; de quien no dijo, nada.
    assert!(n.ve(&format!("conversaciones/{callado}")).await["quiere"].as_str().unwrap().contains("Cometa") && y["quiere"].is_null(), "{y}");
    let v = n.ve("conversaciones?vista=listos").await;
    assert_eq!(v["conversaciones"].as_array().unwrap().iter().map(|c| c["id"].as_i64().unwrap()).collect::<Vec<_>>(), [listo]);
    // Lo que llega con la hora atrasada, o mientras se mide, también cuenta.
    let toca = async || orbita_datos::aprender::por_medir(&n.b).await.unwrap().into_iter().find(|x| x.1 == listo);
    sqlx::query("UPDATE conversaciones SET interes_en = now() + interval '1 minute' WHERE id = $1").bind(listo).execute(&n.b).await.unwrap();
    assert_eq!(toca().await, None);
    n.mensaje(listo, "listo, el cometa entonces", true).await;
    let leido = toca().await.unwrap().2;
    n.mensaje(listo, "aquí te espero", true).await;
    orbita_datos::aprender::medida(&n.b, listo, leido, 90, &[], None, None).await.unwrap();
    assert!(toca().await.is_some_and(|x| x.2 > leido));
    while orbita_servidor::aprender::medir_pendientes(&n.b).await.unwrap() > 0 {}
    assert_eq!(toca().await, None);

    // La medida es sobre los que siguieron escribiendo: el que no contestó no cuenta.
    let m = n.ve("medicion/30").await;
    let e = &m["embudo"];
    assert_eq!((&e["siguieron"], &e["conCita"], &e["curiosos"], &m["meta"]), (&json!(2), &json!(1), &json!(1), &json!(83)), "{m}");
    let g = entrar(&n.a, "v1@prueba").await;
    assert!(pedir(&n.a, "/api/medicion/30", &g).await.0.is_client_error(), "solo la ve el dueño");
}

#[tokio::test]
async fn ponerse_al_dia_contesta_solo_a_los_elegidos_y_de_uno_en_uno() {
    let n = negocio("aut_al_dia").await;
    let (a, b, c, d) = (n.cliente(1).await, n.cliente(2).await, n.cliente(3).await, n.cliente(4).await);
    n.escribe(a, "cuánto cuesta el cometa?").await;
    n.escribe(b, "tienen el cometa?").await;
    n.escribe(c, "mañana voy a verlo").await;
    n.escribe(d, "precio del cometa").await;
    n.pasan(48).await;
    n.modo("respondiendo").await;
    comun::sql(&n.b, "UPDATE flujos SET encendido_en = now()").await.unwrap();
    n.ronda().await;
    seguimiento::ronda(&n.b, &n.c).await.unwrap();
    assert!(n.sale().await.is_empty(), "encender no contesta a los que ya esperaban");
    let v = n.ve("al-dia").await;
    let de = |id: i64| v.as_array().unwrap().iter().find(|x| x["conversacion"] == id).cloned().unwrap();
    assert!(de(a)["mensajes"].to_string().contains("Disculpe la demora") && de(a)["mensajes"].to_string().contains("Cometa"), "{v}");
    assert!(de(c)["impide"].is_string(), "un día que ya pasó lo ve una persona: {v}");
    assert!(n.sale().await.is_empty(), "ver no envía");
    // Elige a tres; el cuarto no se toca.
    let quiere: Vec<Value> = [c, a, b].iter().map(|i| json!([i, de(*i)["mensaje"]])).collect();
    assert_eq!(n.pon("al-dia", json!({ "contestar": quiere })).await.0, StatusCode::OK);
    let mut quienes = vec![];
    for _ in 0..4 {
        seguimiento::ronda(&n.b, &n.c).await.unwrap();
        seguimiento::ronda(&n.b, &n.c).await.unwrap();
        let mut v: Vec<String> = n.sale().await.into_iter().map(|e| e.chat).collect();
        v.dedup();
        assert!(v.len() <= 1, "una persona por turno: {v:?}");
        quienes.extend(v);
        comun::sql(&n.b, "UPDATE conexiones SET iniciativa_en = now() - interval '1 minute'").await.unwrap();
    }
    quienes.sort();
    assert_eq!(quienes, ["999000000001@s.whatsapp.net", "999000000002@s.whatsapp.net"]);
    let v = n.ve("al-dia").await;
    assert_eq!(v.as_array().unwrap().iter().map(|x| x["conversacion"].as_i64().unwrap()).filter(|x| [a, b].contains(x)).count(), 0, "{v}");
    // Si vuelve a escribir antes de su turno, ya no es lo que se aprobó.
    let m = v.as_array().unwrap().iter().find(|x| x["conversacion"] == d).unwrap()["mensaje"].clone();
    n.pon("al-dia", json!({ "contestar": [[d, m]] })).await;
    comun::sql(&n.b, format!("UPDATE conversaciones SET automatico = false WHERE id = {d}")).await.unwrap();
    n.escribe(d, "ya no, gracias").await;
    seguimiento::ronda(&n.b, &n.c).await.unwrap();
    assert!(n.sale().await.is_empty());
    let g = entrar(&n.a, "v1@prueba").await;
    assert!(pedir(&n.a, "/api/al-dia", &g).await.0.is_client_error());
}

#[tokio::test]
async fn ayuda_en_el_chat_que_una_persona_dejo_solo() {
    let n = negocio("aut_relevo").await;
    n.modo("respondiendo").await;
    comun::sql(&n.b, "UPDATE flujos SET pausa = 60").await.unwrap();
    comun::sql(&n.b, "INSERT INTO vehiculos (empresa_id, nombre, anio, precio, estado, llego_en) VALUES (1, 'Marca Trueno', 2015, 7000, 'disponible', 'epoch')").await.unwrap();
    let c = n.cliente(1).await;
    let pasan = async |m: i32| comun::sql(&n.b, format!("UPDATE mensajes SET recibido_en = recibido_en - interval '{m} minutes'")).await.unwrap();
    n.mensaje(c, "cuánto cuesta el cometa?", false).await;
    n.mensaje(c, "está en 8900 amigo", true).await;
    n.escribe(c, "y el trueno todavía lo tiene?").await;
    n.ronda().await;
    assert!(n.sale().await.is_empty(), "lo está atendiendo una persona");
    pasan(5).await;
    flujos::retomar(&n.b, &n.c).await.unwrap();
    let v = n.textos().await;
    assert!(v.len() == 1 && v[0].contains("Marca Trueno"), "{v:?}");
    // Una rebaja la sigue viendo quien lo atendía.
    n.mensaje(c, "ya le digo", true).await;
    n.escribe(c, "le doy 6000 por el trueno").await;
    n.ronda().await;
    pasan(5).await;
    flujos::retomar(&n.b, &n.c).await.unwrap();
    // Esa persona no volvió: Órbita contesta por ella. Sin mínimo anotado mantiene el precio (dueño, 25-dic).
    let v = n.textos().await;
    assert!(v.len() == 1 && v[0].contains("El precio es de $7.000") && !v[0].contains("6000"), "{v:?}");
}

#[tokio::test]
async fn sin_el_pdf_del_catalogo_ayuda_igual_y_avisa_al_dueno() {
    let n = negocio("aut_sin_pdf").await;
    n.modo("respondiendo").await;
    comun::sql(&n.b, "UPDATE catalogos SET direccion = 'http://127.0.0.1:9'").await.unwrap();
    let c = n.cliente(1).await;
    n.escribe(c, "hola, me pasa el catálogo?").await;
    n.ronda().await;
    let v = n.sale().await;
    assert!(v.iter().all(|e| e.archivo.is_none()) && v.iter().any(|e| e.texto.contains("tiene pensado")), "{v:?}");
    assert!(!v.iter().any(|e| e.texto.contains("e paso los carritos")), "no se promete lo que no llega: {v:?}");
    // Contesta y sigue atendido.
    n.escribe(c, "tengo hasta 9000").await;
    n.ronda().await;
    assert!(!n.sale().await.is_empty());
    // Quien pregunta por uno que ya no está se entera de eso, aunque no haya PDF ni fotos que mandarle.
    let otro = n.cliente(2).await;
    n.escribe(otro, "el lucero sigue disponible?").await;
    n.ronda().await;
    let v = n.textos().await.join(" ");
    assert!(v.contains("reservado") && v.contains("tiene pensado"), "{v}");
}

#[tokio::test]
async fn cuenta_cada_vez_que_piden_el_catalogo_y_no_hay() {
    let n = negocio("aut_faltas").await;
    let mut vistos = std::collections::HashSet::new();
    let (uno, dos, tres) = (n.cliente(1).await, n.cliente(2).await, n.cliente(3).await);
    // Con el PDF listo no falta nada.
    n.escribe(uno, "me pasa el catálogo?").await;
    orbita_servidor::faltas::ronda(&n.b, &n.c, &mut vistos).await.unwrap();
    let cuenta = async || n.ve("medicion/30").await["trabajo"]["sinCatalogo"].clone();
    assert_eq!(cuenta().await, json!({ "veces": 0, "clientes": 0 }));
    // Deja de haberlo. Cuenta aunque lo automático esté apagado; no quien habla de otra cosa ni quien insiste enseguida.
    comun::sql(&n.b, "UPDATE catalogos SET direccion = 'http://127.0.0.1:9'").await.unwrap();
    n.escribe(dos, "buenas, tiene catálogo?").await;
    n.escribe(tres, "dónde están ubicados?").await;
    orbita_servidor::faltas::ronda(&n.b, &n.c, &mut vistos).await.unwrap();
    n.escribe(dos, "me manda el catálogo por favor").await;
    orbita_servidor::faltas::ronda(&n.b, &n.c, &mut vistos).await.unwrap();
    assert_eq!(cuenta().await, json!({ "veces": 1, "clientes": 1 }));
    // Al otro rato, sí. Y al reiniciar no se cuenta dos veces lo mismo.
    comun::sql(&n.b, "UPDATE faltas_catalogo SET creada_en = now() - interval '2 hours'").await.unwrap();
    n.escribe(dos, "ya tiene el catálogo?").await;
    orbita_servidor::faltas::ronda(&n.b, &n.c, &mut vistos).await.unwrap();
    orbita_servidor::faltas::ronda(&n.b, &n.c, &mut vistos).await.unwrap();
    assert_eq!(cuenta().await, json!({ "veces": 2, "clientes": 1 }));
}

/// Mientras AutoPublicador rehace el general, se manda el anterior solo si no enseña nada vendido ni más barato que ahora.
#[tokio::test]
async fn mientras_se_rehace_el_catalogo_se_manda_el_anterior_si_sigue_siendo_cierto() {
    use std::sync::{Arc, Mutex};
    let n = negocio("aut_anterior").await;
    // Lo que contesta el catálogo: el general y los vehículos. La dirección es propia: la copia se guarda por su nombre.
    let archivo = format!("{:012x}", std::process::id());
    let url = format!("/catalogo/pdf-{archivo}.pdf");
    let carro = |p: &str, precio: i64, estado: &str| json!({ "placa": p, "marca": "Marca", "modelo": "Uno", "precio": precio, "estado": estado });
    let dice = Arc::new(Mutex::new((json!({ "url": url, "vigente": true }), vec![carro("TST0001", 9000, "disponible"), carro("TST0002", 5000, "disponible")])));
    let (d1, d2) = (dice.clone(), dice.clone());
    let a = Router::new()
        .route(
            "/catalogo/pdfs",
            axum::routing::get(move |q: axum::extract::RawQuery| async move {
                assert_eq!(q.0.as_deref(), Some("anterior=1"));
                axum::Json(json!({ "general": d1.lock().unwrap().0, "fichas": {} }))
            }),
        )
        .route("/catalogo", axum::routing::get(move || async move { axum::Json(json!({ "unidades": d2.lock().unwrap().1 })) }))
        .route(&url, axum::routing::get(|| async { &b"%PDF-1.4 general\n%%EOF\n"[..] }));
    let p = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    comun::sql(&n.b, format!("UPDATE catalogos SET direccion = 'http://{}'", p.local_addr().unwrap())).await.unwrap();
    tokio::spawn(async { axum::serve(p, a).await });
    let copia = carpeta_archivos().join("catalogo").join(format!("pdf-{archivo}.precios"));
    let _ = std::fs::remove_file(&copia);
    let sale = async || {
        let r = Request::get("/api/catalogo/pdf").header(header::COOKIE, &n.dueno).body(Body::empty()).unwrap();
        n.a.clone().oneshot(r).await.unwrap().status() == StatusCode::OK
    };
    let pon = |general: serde_json::Value, v: Vec<serde_json::Value>| *dice.lock().unwrap() = (general, v);
    let viejo = |cambios: &[&str]| json!({ "url": url, "vigente": false, "cambios": cambios });

    // Nunca se vio vigente: no se sabe qué precios lleva.
    pon(viejo(&["TST0001"]), vec![carro("TST0001", 8000, "disponible")]);
    assert!(!sale().await);
    pon(json!({ "url": url, "vigente": true }), vec![carro("TST0001", 9000, "disponible"), carro("TST0002", 5000, "disponible")]);
    assert!(sale().await && copia.is_file());
    let casos = [
        (true, "rebajado y uno nuevo", vec!["TST0001", "TST0003"], vec![carro("TST0001", 8500, "disponible"), carro("TST0002", 5000, "disponible"), carro("TST0003", 1, "disponible")]),
        (false, "subió", vec!["TST0001"], vec![carro("TST0001", 9500, "disponible"), carro("TST0002", 5000, "disponible")]),
        (false, "vendido", vec!["TST0002"], vec![carro("TST0001", 9000, "disponible"), carro("TST0002", 5000, "vendido")]),
        (false, "quitado", vec!["TST0002"], vec![carro("TST0001", 9000, "disponible")]),
    ];
    for (sirve, que, cambios, v) in casos {
        pon(viejo(&cambios), v);
        assert_eq!(sale().await, sirve, "{que}");
    }
    // Vencido y sin decir qué cambió: no se adivina.
    pon(json!({ "url": url, "vigente": false }), vec![carro("TST0001", 9000, "disponible"), carro("TST0002", 5000, "disponible")]);
    assert!(!sale().await);
}

#[tokio::test]
async fn el_nombre_del_negocio_con_basura_se_rechaza() {
    let n = negocio("aut_nombre").await;
    assert_eq!(n.pon("negocio", json!({ "negocio": "a\u{0}b", "asesor": null })).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(n.pon("negocio", json!({ "negocio": "Autos de prueba", "asesor": null })).await.0, StatusCode::OK);
}

#[tokio::test]
async fn aprende_frases_de_como_contesta_una_persona_y_las_aprueba_el_dueno() {
    let n = negocio("aut_aprende").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    n.escribe(c, "hola").await;
    n.ronda().await;
    n.textos().await;
    n.escribe(c, "y por cual redondel es").await;
    n.ronda().await;
    // Se le pregunta enseguida, y lo que conteste una persona enseña igual (24-dic).
    let v = n.textos().await.join("\n");
    assert!(v.contains("entendí bien"), "{v}");
    // La persona contesta con la ubicación.
    comun::sql(&n.b, format!("INSERT INTO mensajes (empresa_id, conversacion_id, id_externo, propio, origen, tipo, enviado_en) VALUES (1, {c}, 'u1', true, 'en_vivo', 'ubicacion', now())")).await.unwrap();
    orbita_servidor::aprender::proponer_casos(&n.b, 1).await.unwrap();
    let s = n.ve("medicion/30").await["sugerencias"][0].clone();
    assert_eq!((&s["frase"], &s["tema"]), (&json!("y por cual redondel es"), &json!("ubicacion")), "{s} {} {}", n.ve("flujos").await["hechas"], n.ve("casos").await["casos"]);
    assert_eq!(n.pon(&format!("sugerencias/{}", s["id"]), json!({ "aceptar": true })).await.0, StatusCode::OK);
    assert!(n.ve("casos").await["casos"].to_string().contains("por cual redondel"));
    assert!(n.ve("medicion/30").await["sugerencias"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn el_turno_es_uno_solo_para_seguimientos_y_aperturas() {
    let n = negocio("aut_turno").await;
    n.modo("respondiendo").await;
    let (normal, listo) = (n.cliente(1).await, n.cliente(2).await);
    for (c, t) in [(normal, "cuánto cuesta el cometa?"), (listo, "necesito el cometa urgente, ya tengo la plata, cuánto cuesta?")] {
        n.escribe(c, t).await;
    }
    n.ronda().await;
    n.sale().await;
    while orbita_servidor::aprender::medir_pendientes(&n.b).await.unwrap() > 0 {}
    let (_, k) = n.pon("campanas", json!({ "conexion": 1, "nombre": "Nuevos", "texto": "Hola, ¿sigues buscando carro?", "catalogo": false, "sigue": false, "porDia": 5,
                                      "clientes": [], "telefonos": "999000000031\n999000000032", "pais": "999" })).await;
    n.pon(&format!("campanas/{}", k[0]["id"]), json!({ "enviar": true })).await;
    n.pasan(25).await;

    let uno = async || {
        // Aunque se intente muchas veces seguidas, mientras no pase el turno no sale nadie más.
        for _ in 0..4 {
            seguimiento::ronda(&n.b, &n.c).await.unwrap();
        }
        let mut v: Vec<String> = n.sale().await.into_iter().map(|e| e.chat[..12].to_owned()).collect();
        v.dedup();
        comun::sql(&n.b, "UPDATE conexiones SET iniciativa_en = now()").await.unwrap();
        v
    };
    assert_eq!(uno().await, ["999000000002"], "primero, al que se le notan ganas");
    assert_eq!(uno().await, ["999000000001"]);
    assert_eq!(uno().await, ["999000000031"], "después de los clientes, las aperturas");
    assert_eq!(uno().await, ["999000000032"]);
    assert!(uno().await.is_empty());
}

#[tokio::test]
async fn el_dueno_ve_la_fila_y_decide() {
    let n = negocio("aut_fila").await;
    n.modo("respondiendo").await;
    let (a, b) = (n.cliente(1).await, n.cliente(2).await);
    for c in [a, b] {
        n.escribe(c, "cuánto cuesta el cometa?").await;
    }
    n.ronda().await;
    n.sale().await;
    n.pasan(20).await;
    let v = n.ve("seguimiento").await;
    assert_eq!((v["sigue"].as_array().unwrap().len(), &v["sigue"][0]["por"]), (2, &json!("Dejó de escribir")), "{v}");
    let (ra, rb) = (format!("seguimiento/{a}"), format!("seguimiento/{b}"));
    // Ver lo que diría no envía nada.
    let (r, t) = n.pon(&ra, json!({ "accion": "ver" })).await;
    assert!(r == StatusCode::OK && t["mensajes"][0].is_string() && n.sale().await.is_empty(), "{t}");
    // Adelantar a uno; el otro tiene que esperar su turno.
    assert_eq!(n.pon(&ra, json!({ "accion": "ya" })).await.0, StatusCode::OK);
    assert!(!n.sale().await.is_empty());
    let (r, t) = n.pon(&rb, json!({ "accion": "ya" })).await;
    assert!(r == StatusCode::CONFLICT && t.to_string().contains("uno por vez"), "{r} {t}");
    // Para mañana, y después para nunca (hasta que él escriba).
    n.pon(&rb, json!({ "accion": "luego" })).await;
    n.pasan(5).await;
    assert!(!n.toca().await.contains(&b));
    n.pon(&rb, json!({ "accion": "quitar" })).await;
    assert!(!n.ve("seguimiento").await["sigue"].to_string().contains(&format!("\"conversacion\":{b},")));
    n.escribe(b, "disculpe, y qué kilometraje tiene el cometa?").await;
    n.ronda().await;
    n.sale().await;
    assert!(n.ve("seguimiento").await["sigue"].to_string().contains(&format!("\"conversacion\":{b},")), "volvió a escribir");
    let g = entrar(&n.a, "v1@prueba").await;
    assert!(pedir(&n.a, "/api/seguimiento", &g).await.0.is_client_error());
}

#[tokio::test]
async fn a_quien_se_sigue_se_le_ensenan_los_nuevos_desde_dos_y_una_vez() {
    let n = negocio("aut_nuevos").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    n.escribe(c, "cuánto cuesta el cometa?").await;
    n.mensaje(c, "8900, cuándo vienes?", true).await;
    comun::sql(&n.b, format!("UPDATE conversaciones SET automatico = true, ayuda = NULL WHERE id = {c}")).await.unwrap();
    n.pasan(100).await;
    let llega = async |nombre: &str| {
        comun::sql(&n.b, format!("INSERT INTO vehiculos (empresa_id, nombre, anio, precio, estado, fotos) VALUES (1, '{nombre}', 2015, 7000, 'disponible', ARRAY['/fotos/a.jpg'])")).await.unwrap();
    };
    let hay = async || n.ve("seguimiento").await["sigue"].to_string().contains("\"novedades\"");
    llega("Marca Farol").await;
    assert!(!hay().await, "por uno solo no se le escribe");
    llega("Marca Gaviota").await;
    llega("Marca Ida").await;
    assert!(hay().await, "{}", n.ve("seguimiento").await);
    // Uno se vende antes de que salga: no se ofrece.
    comun::sql(&n.b, "UPDATE vehiculos SET estado = 'vendido' WHERE nombre = 'Marca Ida'").await.unwrap();
    comun::sql(&n.b, "UPDATE flujos SET iniciativa_desde = 0, iniciativa_hasta = 1440").await.unwrap();
    seguimiento::ronda(&n.b, &n.c).await.unwrap();
    let v = n.sale().await;
    let fotos: Vec<&str> = v.iter().filter(|e| e.archivo.is_some()).map(|e| e.texto.as_str()).collect();
    assert!(fotos.len() == 2 && fotos.iter().all(|t| !t.contains("Ida") && !t.contains("Cometa")) && v.last().unwrap().texto.ends_with('?'), "{v:?}");
    n.pasan(100).await;
    assert!(!hay().await, "los mismos no se le enseñan otra vez");
}

#[tokio::test]
async fn avisa_cuando_llega_lo_que_buscaba_y_una_sola_vez() {
    let n = negocio("aut_llego").await;
    n.modo("respondiendo").await;
    let (busca, otro) = (n.cliente(1).await, n.cliente(2).await);
    n.escribe(busca, "tiene algún trueno?").await;
    n.escribe(otro, "cuánto cuesta el cometa?").await;
    for c in [busca, otro] {
        n.mensaje(c, "ahorita no me queda", true).await;
    }
    comun::sql(&n.b, format!("UPDATE conversaciones SET automatico = true, ayuda = NULL WHERE id IN ({busca}, {otro})")).await.unwrap();
    n.pasan(30).await;
    comun::sql(&n.b, "INSERT INTO vehiculos (empresa_id, nombre, anio, precio, estado) VALUES (1, 'Marca Trueno', 2015, 7000, 'disponible')").await.unwrap();
    let v = n.ve("seguimiento").await;
    let suyo = v["sigue"].as_array().unwrap().iter().find(|q| q["conversacion"] == busca).cloned().unwrap_or_default();
    assert!(suyo["clase"] == "llego" && suyo["por"].as_str().unwrap().contains("Marca Trueno"), "{v}");
    assert!(!v["sigue"].as_array().unwrap().iter().any(|q| q["conversacion"] == otro && q["clase"] == "llego"), "{v}");
    seguimiento::ronda(&n.b, &n.c).await.unwrap();
    let t = n.textos().await;
    assert!(t.len() == 1 && t[0].contains("Marca Trueno"), "{t:?}");
    n.pasan(30).await;
    assert!(!n.ve("seguimiento").await["sigue"].to_string().contains("\"llego\""), "una vez por vehículo");
}


/// «¿Viene con aire?» … «No tiene, jefe», escrito a mano: ese dato de ese carro queda aprendido sin que nadie se lo pida, y el siguiente que
/// pregunta por el mismo ya tiene respuesta (chats reales del dueño, 23-dic).
#[tokio::test]
async fn aprende_los_datos_que_el_dueno_dice_a_mano() {
    let n = negocio("aut_dice").await;
    n.modo("respondiendo").await;
    let (c, otro, tercero) = (n.cliente(1).await, n.cliente(2).await, n.cliente(3).await);
    let pasan = async || comun::sql(&n.b, "UPDATE mensajes SET recibido_en = recibido_en - interval '20 seconds', enviado_en = enviado_en - interval '20 seconds'").await.unwrap();
    n.mensaje(c, "el cometa tiene aire acondicionado?", false).await;
    pasan().await;
    n.mensaje(c, "No tiene, jefe", true).await;
    // De otro no se sabe de cuál hablan.
    n.mensaje(otro, "tiene alarma?", false).await;
    pasan().await;
    n.mensaje(otro, "Sí, jefe", true).await;
    cerebro::vuelta(&n.b, &n.c, 0).await.unwrap();
    cerebro::vuelta(&n.b, &n.c, 0).await.unwrap();
    let v: Vec<(String, String)> = sqlx::query_as("SELECT pregunta, respuesta FROM saberes WHERE activo").fetch_all(&n.b).await.unwrap();
    assert_eq!(v, [("el cometa tiene aire acondicionado?".to_owned(), "No tiene".to_owned())], "una vez, y solo lo que se sabe de cuál es");
    n.escribe(tercero, "y el cometa viene con aire?").await;
    n.ronda().await;
    let v = n.textos().await.join("\n");
    assert!(v.contains("No tiene") && !v.contains("confirmo"), "{v}");
}

/// «Hoy no se atiende» (dueño, 23-dic): a quien tenía visita ese día se le avisa enseguida, con el motivo, y se le propone otro. La visita
/// deja de estar en la agenda; la nueva la pone él.
#[tokio::test]
async fn si_un_dia_se_cierra_se_avisa_a_quien_tenia_visita() {
    let n = negocio("aut_cerrado").await;
    n.modo("respondiendo").await;
    comun::sql(&n.b, "UPDATE flujos SET citas_solas = true, iniciativa_desde = 0, iniciativa_hasta = 1440").await.unwrap();
    let c = n.cliente(1).await;
    n.mensaje(c, "voy mañana", false).await;
    n.mensaje(c, "Perfecto, te espero mañana", true).await;
    comun::sql(&n.b, format!("INSERT INTO citas (empresa_id, conversacion_id, para, estado, sin_hora, acordada_en) VALUES (1, {c}, now() + interval '1 day', 'confirmada', true, now() - interval '1 hour')")).await.unwrap();
    comun::sql(&n.b, "UPDATE conexiones SET iniciativa_en = now() - interval '1 minute'").await.unwrap();
    orbita_servidor::seguimiento::ronda(&n.b, &n.c).await.unwrap();
    assert!(n.sale().await.is_empty(), "un día normal no hay nada que avisar");
    let zona: i32 = sqlx::query_scalar("SELECT zona FROM flujos").fetch_one(&n.b).await.unwrap();
    let manana: i64 = sqlx::query_scalar("SELECT (extract(epoch FROM now() + interval '1 day')::bigint + $1 * 60) / 86400").bind(i64::from(zona)).fetch_one(&n.b).await.unwrap();
    let e = orbita_datos::flujos::Especial { dia: manana as i32, atiende: false, motivo: Some("Hay un programa navideño".into()), ..Default::default() };
    orbita_datos::flujos::poner_especial(&n.b, 1, &e).await.unwrap();
    orbita_servidor::seguimiento::ronda(&n.b, &n.c).await.unwrap();
    let v = n.textos().await.join("\n");
    assert!(v.contains("il disculpas") && v.contains("programa navideño") && v.contains("espero"), "{v}");
    let estado: String = sqlx::query_scalar("SELECT estado FROM citas").fetch_one(&n.b).await.unwrap();
    assert_eq!(estado, "cancelada");
    comun::sql(&n.b, "UPDATE conexiones SET iniciativa_en = now() - interval '1 minute'").await.unwrap();
    orbita_servidor::seguimiento::ronda(&n.b, &n.c).await.unwrap();
    assert!(n.sale().await.is_empty(), "una sola vez");
}

/// «Hoy no se atiende» (dueño, 23-dic): lo dice en su propio chat, como lo diría a una persona. Se le confirma, y desde ahí nadie queda para ese día.
#[tokio::test]
async fn el_dueno_cierra_un_dia_y_da_por_vendido_un_carro_desde_su_chat() {
    let n = negocio("aut_ordenes").await;
    n.modo("respondiendo").await;
    let (mio, c) = (n.cliente(1).await, n.cliente(2).await);
    n.pon(&format!("conversaciones/{mio}/prueba"), json!({ "es": true })).await;
    comun::sql(&n.b, "UPDATE conexiones SET estado = 'conectada', envia = true").await.unwrap();
    n.escribe(mio, "Hoy no se va a atender porque se organizó una cena, mañana sí atendemos").await;
    n.ronda().await;
    assert!(n.sale().await.is_empty(), "no se le contesta como a un cliente");
    cerebro::vuelta(&n.b, &n.c, 0).await.unwrap();
    let v = n.textos().await.join("\n");
    assert!(v.contains("Listo, hoy no agendo a nadie") && v.contains("Se organizó una cena") && v.contains("Mañana sí atiendo"), "{v}");
    let dias: Vec<(bool, Option<String>)> = sqlx::query_as("SELECT atiende, motivo FROM dias_especiales ORDER BY dia").fetch_all(&n.b).await.unwrap();
    assert_eq!(dias, [(false, Some("Se organizó una cena.".into())), (true, None)]);
    cerebro::vuelta(&n.b, &n.c, 0).await.unwrap();
    assert!(n.sale().await.is_empty(), "se lee una sola vez");
    n.escribe(c, "puedo ir hoy a ver los carros?").await;
    n.ronda().await;
    let v = n.textos().await.join("\n");
    assert!(v.contains("hoy no atendemos") && v.contains("organizó una cena"), "{v}");

    // Lo mismo con un carro: deja de ofrecerse, y se dice que se vendió solo si lo pide.
    n.escribe(mio, "ya se vendió el cometa").await;
    n.ronda().await;
    cerebro::vuelta(&n.b, &n.c, 0).await.unwrap();
    let v = n.textos().await.join("\n");
    assert!(v.contains("Marca Cometa 2016 ya no lo ofrezco") && v.contains("di que se vendió"), "{v}");
    let otro = n.cliente(3).await;
    n.escribe(otro, "tiene el cometa?").await;
    n.ronda().await;
    let v = n.textos().await.join("\n");
    assert!(v.contains("reservado") && !v.contains("vendi"), "{v}");
    n.escribe(mio, "del cometa di que se vendió").await;
    cerebro::vuelta(&n.b, &n.c, 0).await.unwrap();
    n.sale().await;
    let ultimo = n.cliente(4).await;
    n.escribe(ultimo, "tiene el cometa?").await;
    n.ronda().await;
    let v = n.textos().await.join("\n");
    assert!(v.contains("ya se vendió"), "{v}");
}

/// Ya tiene visita puesta y se vende el que venía a ver: no se le dice, para que venga y se lleve otro. «Si se le dice, puede que ya no venga ni al patio» (dueño, 24-dic; cambia lo del
/// 23-dic). El dueño sí se entera, con el que más se le parece. El recordatorio no nombra el que se vendió. Y si es el cliente quien pregunta por ese carro, se le dice la verdad.
#[tokio::test]
async fn a_quien_ya_tiene_visita_no_se_le_dice_que_se_vendio() {
    let n = negocio("aut_negociado").await;
    let _ = con_cuenta(&n).await;
    comun::sql(&n.b, "UPDATE flujos SET citas_solas = true").await.unwrap();
    comun::sql(&n.b, "INSERT INTO vehiculos (empresa_id, nombre, anio, precio, estado, llego_en) VALUES (1, 'Marca Molino', 2015, 8500, 'disponible', 'epoch')").await.unwrap();
    let c = n.cliente(1).await;
    n.se_llama(c, "Ana Ejemplo").await;
    n.mensaje(c, "me interesan el cometa y el molino", false).await;
    n.mensaje(c, "Marca Cometa 2016 · $8.900. Marca Molino 2015 · $8.500. Te espero, pregunta por mí", true).await;
    comun::sql(&n.b, "UPDATE mensajes SET enviado_en = enviado_en - interval '1 hour', recibido_en = recibido_en - interval '1 hour', estado_entrega = CASE WHEN propio THEN 'entregado' END").await.unwrap();
    // Hablaron de dos: por cuál viene quedó anotado al poner el día.
    comun::sql(&n.b, format!("INSERT INTO citas (empresa_id, conversacion_id, vehiculo_id, para, estado, sin_hora, acordada_en) SELECT 1, {c}, id, now() + interval '30 hours', 'confirmada', true, now() - interval '1 hour' FROM vehiculos WHERE nombre = 'Marca Cometa'")).await.unwrap();
    comun::sql(&n.b, "UPDATE vehiculos SET estado = 'vendido', salio_en = now(), se_dice_vendido = true WHERE nombre = 'Marca Cometa'").await.unwrap();
    comun::sql(&n.b, "UPDATE conexiones SET iniciativa_en = now() - interval '1 minute'").await.unwrap();
    seguimiento::ronda(&n.b, &n.c).await.unwrap();
    let v = n.sale().await;
    assert!(v.is_empty(), "al cliente no se le dice: {v:?}");
    let v = n.vuelta().await;
    assert!(v.contains("Ana Ejemplo viene") && v.contains("Marca Cometa 2016, que ya no está") && v.contains("No le dije nada") && v.contains("Marca Molino 2015"), "{v}");
    assert!(n.vuelta().await.is_empty(), "una vez");
    let estado: String = sqlx::query_scalar("SELECT estado FROM citas").fetch_one(&n.b).await.unwrap();
    assert_eq!(estado, "confirmada", "la visita sigue en pie");
    // Habla de la visita: nada del carro. Pregunta por el carro: la verdad, y que venga igual.
    let v = n.dice(c, "y puedo ir con mi mecánico?").await;
    assert!(!v.is_empty() && !v.contains("vendi") && !v.contains("negociar"), "{v}");
    let v = n.dice(c, "y el cometa sigue disponible?").await;
    assert!(v.contains("ya se vendió") && v.contains("espero"), "{v}");
    // La mañana de la visita se le espera sin nombrarlo.
    comun::sql(&n.b, "UPDATE flujos SET iniciativa_desde = 0, iniciativa_hasta = 1440").await.unwrap();
    comun::sql(&n.b, "UPDATE citas SET para = date_trunc('day', now() AT TIME ZONE 'UTC') AT TIME ZONE 'UTC' + interval '1439 minutes', acordada_en = now() - interval '2 days', vispera_en = now()").await.unwrap();
    comun::sql(&n.b, "UPDATE conexiones SET iniciativa_en = now() - interval '1 minute'").await.unwrap();
    let toca_ya: bool = sqlx::query_scalar("SELECT extract(hour FROM now() AT TIME ZONE 'UTC') * 60 + extract(minute FROM now()) BETWEEN 31 AND 1435").fetch_one(&n.b).await.unwrap();
    if toca_ya {
        seguimiento::ronda(&n.b, &n.c).await.unwrap();
        let v = n.textos().await.join("\n");
        assert!(v.contains("oy tengo todo listo") && !v.contains("Cometa"), "{v}");
    }
}

/// Sin visita, pero preguntó algo de ese carro y nadie le ha contestado: a ese sí se le dice que ya no está.
#[tokio::test]
async fn a_quien_esperaba_un_dato_de_uno_que_se_vendio_se_le_avisa() {
    let n = negocio("aut_dato_vendido").await;
    n.modo("respondiendo").await;
    comun::sql(&n.b, "INSERT INTO vehiculos (empresa_id, nombre, anio, precio, estado, llego_en) VALUES (1, 'Marca Molino', 2015, 8500, 'disponible', 'epoch')").await.unwrap();
    let c = n.cliente(1).await;
    n.mensaje(c, "me interesa el cometa", false).await;
    n.mensaje(c, "Marca Cometa 2016 · $8.900", true).await;
    comun::sql(&n.b, "UPDATE mensajes SET enviado_en = enviado_en - interval '1 hour', recibido_en = recibido_en - interval '1 hour', estado_entrega = CASE WHEN propio THEN 'entregado' END").await.unwrap();
    comun::sql(&n.b, format!("INSERT INTO preguntas (empresa_id, conversacion_id, mensaje_id, vehiculo_id, texto) SELECT 1, {c}, (SELECT max(id) FROM mensajes), id, 'es ex taxi?' FROM vehiculos WHERE nombre = 'Marca Cometa'")).await.unwrap();
    comun::sql(&n.b, "UPDATE vehiculos SET estado = 'vendido', salio_en = now(), se_dice_vendido = true WHERE nombre = 'Marca Cometa'").await.unwrap();
    comun::sql(&n.b, "UPDATE conexiones SET iniciativa_en = now() - interval '1 minute'").await.unwrap();
    seguimiento::ronda(&n.b, &n.c).await.unwrap();
    let v = n.textos().await.join("\n");
    assert!(v.contains("lo acaban de negociar, ya se vendió"), "{v}");
}

/// El dueño le explicó por audio cómo está el carro (23-dic): la pregunta queda contestada, y Órbita no vuelve con «eso se lo confirmo».
#[tokio::test]
async fn si_el_dueno_contesta_por_audio_la_pregunta_se_cierra() {
    let n = negocio("aut_por_audio").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    let pasan = async |s: i32| comun::sql(&n.b, format!("UPDATE mensajes SET recibido_en = recibido_en - interval '{s} seconds', enviado_en = enviado_en - interval '{s} seconds'")).await.unwrap();
    let abiertas = async || sqlx::query_scalar::<_, i64>("SELECT count(*) FROM preguntas WHERE respondida_en IS NULL").fetch_one(&n.b).await.unwrap();
    for t in ["usted me dijo que el cometa tenía una fuga", "entonces cómo está el motor del cometa?"] {
        n.escribe(c, t).await;
        n.ronda().await;
        n.sale().await;
        pasan(200).await;
    }
    assert_eq!(abiertas().await, 2);
    cerebro::vuelta(&n.b, &n.c, 0).await.unwrap();
    assert_eq!(abiertas().await, 2, "nadie las ha contestado");
    n.mensaje(c, "por audio", true).await;
    comun::sql(
        &n.b,
        "WITH m AS (UPDATE mensajes SET tipo = 'audio', texto = NULL WHERE texto = 'por audio' RETURNING id)
         INSERT INTO archivos (empresa_id, mensaje_id, mime, bytes, ruta, estado, oido, certeza)
         SELECT 1, id, 'audio/ogg', 9, 'por audio', 'disponible', 'Verá, esa fuga ya se arregló y el motor está bien, venga y lo prueba con su mecánico el día que guste', 95 FROM m",
    )
    .await
    .unwrap();
    cerebro::vuelta(&n.b, &n.c, 0).await.unwrap();
    assert_eq!(abiertas().await, 0, "la de antes pregunta lo mismo");
    assert!(n.sale().await.is_empty(), "ya se lo dijo él");
    pasan(200).await;
    n.escribe(c, "y la caja cómo está?").await;
    n.ronda().await;
    let v = n.textos().await.join("\n");
    assert!(!v.contains("confirmo") && abiertas().await == 0, "{v}");
}

// ───────────── El dinero de una venta ─────────────

/// La cuenta y las reglas de la reserva, inventadas. El chat 9 es el del dueño.
async fn con_cuenta(n: &Negocio) -> i64 {
    n.modo("respondiendo").await;
    comun::sql(
        &n.b,
        "INSERT INTO frases (empresa_id, clave, texto) VALUES (1, 'cuenta_para_pagos', E'Banco Inventado\nCuenta de ahorros 1112223334\nTitular De Prueba'), (1, 'reserva_porcentaje', '10'), (1, 'reserva_minimo', '100'),
           (1, 'reserva_tope', '300'), (1, 'reserva_politica', 'El abono no se devuelve, pero te sirve para otro vehículo o como parte de pago'), (1, 'papeles_valor', '150')",
    )
    .await
    .unwrap();
    comun::sql(&n.b, "INSERT INTO vehiculos (empresa_id, nombre, anio, precio, estado, llego_en) VALUES (1, 'Marca Faro', 2015, 3500, 'disponible', 'epoch')").await.unwrap();
    let mio = n.cliente(9).await;
    n.pon(&format!("conversaciones/{mio}/prueba"), json!({ "es": true })).await;
    comun::sql(&n.b, "UPDATE conexiones SET estado = 'conectada', envia = true").await.unwrap();
    mio
}

impl Negocio {
    async fn se_llama(&self, conversacion: i64, nombre: &str) {
        comun::sql(&self.b, format!("UPDATE contactos SET nombre = '{nombre}' WHERE id = (SELECT contacto_id FROM conversaciones WHERE id = {conversacion})")).await.unwrap();
    }
    /// Manda una foto en la que se lee eso.
    async fn foto(&self, conversacion: i64, id: &str, letras: &str) {
        self.mensaje(conversacion, id, false).await;
        comun::sql(
            &self.b,
            format!(
                "WITH m AS (UPDATE mensajes SET tipo = 'imagen', texto = NULL WHERE conversacion_id = {conversacion} AND texto = '{id}' RETURNING id)
                 INSERT INTO archivos (empresa_id, mensaje_id, mime, bytes, ruta, estado, letras) SELECT 1, id, 'image/jpeg', 9, '{id}.jpg', 'disponible', '{letras}' FROM m"
            ),
        )
        .await
        .unwrap();
    }
    /// Escribe y se ve lo que se le contesta.
    async fn dice(&self, conversacion: i64, texto: &str) -> String {
        self.escribe(conversacion, texto).await;
        self.contesta().await
    }
    async fn contesta(&self) -> String {
        self.ronda().await;
        let v = self.textos().await.join("\n");
        comun::sql(&self.b, "UPDATE mensajes SET enviado_en = enviado_en - interval '3 minutes', recibido_en = recibido_en - interval '3 minutes'").await.unwrap();
        v
    }
    /// El dueño lo dice en su chat, y se ve lo que sale: lo que se le confirma a él y lo que se le avisa al cliente.
    async fn ordena(&self, mio: i64, texto: &str) -> String {
        self.escribe(mio, texto).await;
        self.ronda().await;
        assert!(self.sale().await.is_empty(), "no se le contesta como a un cliente: {texto}");
        self.vuelta().await
    }
    async fn vuelta(&self) -> String {
        cerebro::vuelta(&self.b, &self.c, 0).await.unwrap();
        let v = self.textos().await.join("\n");
        comun::sql(&self.b, "UPDATE mensajes SET enviado_en = enviado_en - interval '3 minutes', recibido_en = recibido_en - interval '3 minutes'").await.unwrap();
        v
    }
    /// Estado, centavos recibidos y cuántos comprobantes esperan, del más viejo al más nuevo.
    async fn tratos(&self) -> Vec<(String, i64, i64)> {
        sqlx::query_as(
            "SELECT t.estado, coalesce((SELECT sum(p.centavos) FROM trato_pagos p WHERE p.trato_id = t.id AND p.estado = 'recibido' AND p.concepto = 'vehiculo'), 0)::bigint,
                    (SELECT count(*) FROM trato_pagos p WHERE p.trato_id = t.id AND p.estado = 'por_verificar') FROM tratos t ORDER BY t.id",
        )
        .fetch_all(&self.b)
        .await
        .unwrap()
    }
    async fn el(&self, nombre: &str) -> Value {
        self.ve("vehiculos").await["vehiculos"].as_array().unwrap().iter().find(|v| v["nombre"] == nombre).unwrap().clone()
    }
}

fn comprobante(monto: &str, numero: &str) -> String {
    format!("Banco Inventado\nTransferencia exitosa\ns {monto}\nCuenta destino\n3334\nN. de comprobante\n{numero}\nComisión $0,41")
}

/// De la reserva a la entrega, como lo pidió el dueño el 23-dic: Órbita pasa la cuenta y registra; que el pago llegó lo dice él.
#[tokio::test]
async fn reserva_paga_y_se_lo_lleva_y_nada_se_confirma_sin_el_dueno() {
    let n = negocio("aut_trato").await;
    let mio = con_cuenta(&n).await;
    let (ana, beto) = (n.cliente(1).await, n.cliente(2).await);
    n.se_llama(ana, "Ana Ejemplo").await;
    n.se_llama(beto, "Beto Modelo").await;
    n.dice(ana, "me interesa el cometa").await;
    // Preguntar cómo es no aparta nada.
    let v = n.dice(ana, "con cuánto lo puedo reservar?").await;
    assert!(v.contains("Con $300") && v.contains("paso la cuenta") && n.tratos().await.is_empty(), "{v}");
    let v = n.dice(ana, "sí por favor").await;
    assert!(v.contains("Banco Inventado\nCuenta de ahorros 1112223334\nTitular De Prueba"), "la cuenta, tal cual: {v}");
    assert!(v.contains("$300") && v.contains("comprobante") && v.contains("abono no se devuelve"), "{v}");
    assert!(!v.contains("confirmado") && !v.contains("me llegaron"), "{v}");
    assert_eq!(n.tratos().await, [("reserva_pedida".to_owned(), 0, 0)]);
    // Para los demás está reservado; para Ana, no.
    assert_eq!(n.el("Marca Cometa").await["estado"], "reservado");
    let v = n.dice(beto, "tiene el cometa?").await;
    assert!(v.contains("reservado") && !v.contains("Sí, "), "{v}");
    let v = n.dice(beto, "quiero reservar el cometa").await;
    assert!(!v.contains("1112223334") && n.tratos().await.len() == 1, "ya es de otra persona: {v}");
    let v = n.dice(ana, "qué kilometraje tiene el cometa?").await;
    assert!(!v.contains("reservado"), "es el suyo: {v}");

    // La foto se guarda con su trato y espera al dueño.
    n.foto(ana, "pago1", &comprobante("300,00", "55667788")).await;
    let v = n.contesta().await;
    assert!(v.contains("ya lo registré") && v.contains("te confirmo") | v.contains("le confirmo") && !v.contains("me llegaron"), "{v}");
    assert_eq!(n.tratos().await, [("por_verificar".to_owned(), 0, 1)]);
    let v = n.vuelta().await;
    assert!(v.contains("Ana Ejemplo mandó un comprobante de $300 por Marca Cometa 2016") && v.contains("«Ana depositó los 300»"), "{v}");
    assert!(n.vuelta().await.is_empty(), "se le cuenta una vez");
    let v = n.dice(ana, "ya le llegó?").await;
    assert!(v.contains("revisando") && !v.contains("me llegaron"), "sin el dueño no se confirma nada: {v}");
    assert_eq!(n.tratos().await[0].0, "por_verificar");
    let v = n.ordena(mio, "Ana depositó los 300").await;
    assert!(v.contains("Listo, Ana Ejemplo, Marca Cometa 2016. Lleva $300. No me has dicho en cuánto quedaron") && v.contains("Ya me llegaron los $300"), "{v}");
    assert_eq!(n.tratos().await, [("pagado".to_owned(), 30_000, 0)]);
    let v = n.ordena(mio, "quedó en 1100 con papeles incluidos").await;
    assert!(v.contains("Precio $1.100 con papeles incluidos. Lleva $300 y le faltan $800"), "{v}");
    assert_eq!(n.tratos().await[0].0, "saldo_pendiente");

    // Con saldo no se lo lleva, lo pida él o lo diga el dueño.
    let v = n.dice(ana, "ya puedo retirar el carro?").await;
    assert!(v.contains("faltan $800"), "{v}");
    let v = n.ordena(mio, "ya le entregué el cometa a Ana").await;
    assert!(v.contains("No lo cambié: todavía debe $800") && n.tratos().await[0].0 == "saldo_pendiente", "{v}");
    let v = n.dice(ana, "le deposito 200 más").await;
    assert!(v.contains("los $200") && v.contains("1112223334") && v.contains("faltarían $600") && !v.contains("no se devuelve"), "la política ya se le dijo: {v}");

    // El efectivo se registra aparte y no pide comprobante.
    let v = n.ordena(mio, "Ana me dio 800 en efectivo").await;
    assert!(v.contains("Lleva $1.100 y no debe nada"), "{v}");
    let pagos: Vec<(Option<String>, i64, bool)> = sqlx::query_as("SELECT medio, centavos, mensaje_id IS NOT NULL FROM trato_pagos ORDER BY id").fetch_all(&n.b).await.unwrap();
    assert_eq!(pagos, [(Some("transferencia".into()), 30_000, true), (Some("efectivo".into()), 80_000, false)]);
    let v = n.ordena(mio, "listo, ahora sí le entregué el cometa a Ana").await;
    assert!(v.contains("quedó entregado a Ana Ejemplo"), "{v}");
    assert_eq!(n.el("Marca Cometa").await["estado"], "vendido");
    // Todo lo que pasó queda escrito, con quién lo movió.
    let h: Vec<(String, String, String)> = sqlx::query_as("SELECT antes, estado, quien FROM trato_movimientos WHERE antes <> estado ORDER BY id").fetch_all(&n.b).await.unwrap();
    let h: Vec<String> = h.iter().map(|x| format!("{}>{} {}", x.0, x.1, x.2)).collect();
    assert_eq!(
        h,
        [
            "consulta>reserva_pedida cliente", "reserva_pedida>por_verificar cliente", "por_verificar>pagado dueno", "pagado>saldo_pendiente orbita", "saldo_pendiente>pagado dueno", "pagado>papeles_pagados orbita",
            "papeles_pagados>entregado dueno",
        ]
    );
}

/// El caso del 23-dic, con datos inventados: ya había pagado antes de que Órbita supiera de tratos, una parte por transferencia y otra en efectivo.
#[tokio::test]
async fn un_pago_mixto_de_antes_se_registra_desde_el_chat_del_dueno() {
    let n = negocio("aut_trato_mixto").await;
    let mio = con_cuenta(&n).await;
    let (ana, otra) = (n.cliente(1).await, n.cliente(2).await);
    n.se_llama(ana, "Ana Ejemplo").await;
    n.se_llama(otra, "Ana Distinta").await;
    // Hace días mandó su comprobante, y estaba en ignorados porque «ya compró».
    n.foto(ana, "viejo", &comprobante("300,00", "11223344")).await;
    n.pasan(200).await;
    comun::sql(&n.b, format!("UPDATE contactos SET ignorado = 'ya_compro', ignorado_en = now() WHERE id = (SELECT contacto_id FROM conversaciones WHERE id = {ana})")).await.unwrap();
    let v = n.ordena(mio, "Ana depositó 300").await;
    assert!(v.contains("Con ese nombre tengo a") && v.contains("• Ana Ejemplo") && v.contains("• Ana Distinta") && n.tratos().await.is_empty(), "dos se llaman igual: {v}");
    let v = n.ordena(mio, "Ana Ejemplo quedó en 1100 con papeles incluidos por el cometa. Dio 300 en transferencia y 400 en efectivo, y ya firmó el contrato de la reserva").await;
    assert!(v.contains("Listo, Ana Ejemplo, Marca Cometa 2016. Precio $1.100 con papeles incluidos. Lleva $700 y le faltan $400. Tiene firmado el contrato de la reserva"), "{v}");
    assert!(!v.contains("me llegaron"), "eso fue hace días: al cliente no se le escribe");
    assert_eq!(n.tratos().await, [("saldo_pendiente".to_owned(), 70_000, 0)]);
    let pagos: Vec<(Option<String>, i64, bool)> = sqlx::query_as("SELECT medio, centavos, mensaje_id IS NOT NULL FROM trato_pagos ORDER BY id").fetch_all(&n.b).await.unwrap();
    assert_eq!(pagos, [(Some("transferencia".into()), 30_000, true), (Some("efectivo".into()), 40_000, false)], "cada pago por su lado: el de transferencia, con su comprobante");
    assert_eq!(n.el("Marca Cometa").await["estado"], "reservado");
    let v = n.ordena(mio, "ya le entregué el cometa a Ana Ejemplo").await;
    assert!(v.contains("todavía debe $400"), "{v}");
    // Vuelve a escribir y Órbita ya la atiende: se le dice el saldo exacto, sin hablar de reserva.
    let v = n.dice(ana, "cuánto me falta para llevarme el carro?").await;
    assert!(v.contains("faltan $400") && !v.contains("reserv"), "{v}");
    // Los papeles ya están en el precio: ni se suman, ni se cobran aparte, ni impiden entregarlo.
    let v = n.dice(ana, "y los papeles cuánto son?").await;
    assert!(v.contains("incluidos en el precio") && v.contains("faltan $400") && !v.contains("150") && !v.contains("550"), "{v}");
    let v = n.ordena(mio, "Ana Ejemplo ya pagó los papeles").await;
    assert!(v.contains("No lo cambié") && v.contains("no se cobran aparte"), "{v}");
    let v = n.ordena(mio, "a Ana Ejemplo le di los papeles en blanco").await;
    assert!(v.contains("anoté que le diste los papeles en blanco") && v.contains("le faltan $400") && n.tratos().await[0].0 == "saldo_pendiente", "la forma de entregarlos no cambia el cobro: {v}");
    let v = n.dice(ana, "ya puedo retirar el carro?").await;
    assert!(v.contains("faltan $400") && v.contains("con los papeles"), "{v}");
    // Todavía lo están arreglando: se le dice, y no se le invita a venir por él aunque complete el pago.
    let v = n.ordena(mio, "dile a Ana Ejemplo que el carro aún no está listo, lo están arreglando").await;
    assert!(v.contains("le digo que todavía lo están arreglando") && v.contains("Todavía no está listo") && v.contains("aviso por aquí"), "a él y a ella: {v}");
    let v = n.dice(ana, "ya mañana puedo retirar el carro?").await;
    assert!(v.contains("Sigue en arreglo") && v.contains("faltan $400") && !v.contains("se lo lleva"), "de otra forma, que ya se lo dijo: {v}");
    let v = n.ordena(mio, "ya está listo el carro de Ana Ejemplo").await;
    assert!(v.contains("ya le avisé a Ana Ejemplo") && v.contains("todavía debe $400") && v.contains("Ya está listo") && v.contains("Qué día viene"), "{v}");
    let v = n.ordena(mio, "Ana Ejemplo me dio los otros 400 en efectivo").await;
    assert!(v.contains("Lleva $1.100 y no debe nada. Fírmale el contrato de la compra total"), "{v}");
    let v = n.dice(ana, "entonces ya puedo retirar el carro?").await;
    assert!(v.contains("todo pagado") && v.contains("contrato de la compra") && v.contains("con los papeles"), "{v}");
    let v = n.ordena(mio, "Ana Ejemplo ya firmó el contrato de la compra total").await;
    assert!(v.contains("Tiene firmado el contrato de la compra total"), "{v}");
    let v = n.ordena(mio, "ahora sí le entregué el cometa a Ana Ejemplo").await;
    assert!(v.contains("quedó entregado a Ana Ejemplo") && n.el("Marca Cometa").await["estado"] == "vendido", "{v}");
    let de_papeles: i64 = sqlx::query_scalar("SELECT count(*) FROM trato_pagos WHERE concepto = 'papeles'").fetch_one(&n.b).await.unwrap();
    assert_eq!(de_papeles, 0);
}

/// Consultó cuánto debe una placa y manda la captura (un cliente real, 25-dic). No es un pago, y no se le pregunta de qué es.
#[tokio::test]
async fn la_consulta_de_una_placa_la_revisa_el_dueno() {
    const PAGINA: &str = "Consulta y paga las obligaciones vehiculares pendientes Informacion del vehiculo Placa PAB0123 Marca SUZUKI Modelo FORSA Ordenes de pago generadas $ 10.00 Por generar orden $ 500.16 Total $ 510.16";
    let n = negocio("aut_consulta_placa").await;
    con_cuenta(&n).await;
    let (ana, beto) = (n.cliente(1).await, n.cliente(2).await);
    // Con la placa escrita al pie y sin haber leído la foto, y solo por lo que dice la foto.
    for (quien, letras, pie) in [(ana, "", Some("PAB-0123")), (beto, PAGINA, None)] {
        n.dice(quien, "me interesa el cometa").await;
        n.foto(quien, &format!("placa{quien}"), letras).await;
        if let Some(t) = pie {
            n.escribe(quien, t).await;
        }
        let v = n.contesta().await;
        assert!(v.contains("revisar esos valores") && !v.contains("De qué es?") && !v.contains("registré"), "{v}");
    }
    assert!(n.tratos().await.is_empty(), "no se anota como pago");
}

#[tokio::test]
async fn una_foto_sin_trato_se_pregunta_y_la_de_uno_no_va_al_de_otro() {
    let n = negocio("aut_trato_foto").await;
    let mio = con_cuenta(&n).await;
    let (ana, beto) = (n.cliente(1).await, n.cliente(2).await);
    n.se_llama(ana, "Ana Ejemplo").await;
    n.se_llama(beto, "Beto Modelo").await;
    n.dice(ana, "me interesa el cometa").await;
    n.dice(ana, "quiero reservarlo").await;
    n.dice(beto, "me interesa el faro").await;
    n.foto(beto, "foto1", &comprobante("350,00", "99887766")).await;
    let v = n.contesta().await;
    assert!(v.contains("De qué es?") && !v.contains("registré"), "no se adivina: {v}");
    assert_eq!(n.tratos().await, [("reserva_pedida".to_owned(), 0, 0)], "no se le anota a Ana");
    let v = n.dice(beto, "es de la reserva del faro").await;
    assert!(v.contains("ya lo registré") && v.contains("no se devuelve"), "{v}");
    assert_eq!(n.tratos().await, [("reserva_pedida".to_owned(), 0, 0), ("por_verificar".to_owned(), 0, 1)]);

    // Rechazar lo devuelve a donde estaba, y el comprobante se conserva.
    n.vuelta().await;
    let v = n.ordena(mio, "el comprobante de Beto no sirve").await;
    assert!(v.contains("quedó como no válido") && v.contains("todavía no me aparece"), "{v}");
    assert_eq!(n.tratos().await[1], ("reserva_pedida".to_owned(), 0, 0));
    let estado: String = sqlx::query_scalar("SELECT estado FROM trato_pagos").fetch_one(&n.b).await.unwrap();
    assert_eq!(estado, "rechazado");

    // Mientras lo atiende una persona también se registra, sin contestarle nada.
    n.mensaje(ana, "ya le ayudo con eso", true).await;
    comun::sql(&n.b, "UPDATE flujos SET pausa = 120").await.unwrap();
    n.foto(ana, "foto2", &comprobante("300,00", "12344321")).await;
    assert!(n.contesta().await.is_empty());
    assert_eq!(n.tratos().await[0], ("por_verificar".to_owned(), 0, 1));

    // Se cae: el carro vuelve a ofrecerse y todo queda guardado.
    let v = n.ordena(mio, "cancela lo de Ana porque se arrepintió").await;
    assert!(v.contains("cancelé lo de Ana Ejemplo") && v.contains("vuelve a estar a la venta"), "{v}");
    assert_eq!((n.tratos().await[0].0.as_str(), n.el("Marca Cometa").await["estado"].as_str().unwrap()), ("cancelado", "disponible"));
    let (motivo, fotos): (Option<String>, i64) = sqlx::query_as("SELECT (SELECT motivo FROM tratos ORDER BY id LIMIT 1), (SELECT count(*) FROM trato_pagos WHERE mensaje_id IS NOT NULL)").fetch_one(&n.b).await.unwrap();
    assert_eq!((motivo.as_deref(), fotos), (Some("se arrepintió"), 2));
}

/// Dos clientes escriben en el mismo momento por el mismo carro: uno solo lo aparta.
#[tokio::test]
async fn dos_telefonos_a_la_vez_no_abren_dos_tratos_sobre_el_mismo() {
    let n = negocio("aut_trato_dos").await;
    con_cuenta(&n).await;
    let (a, b) = (n.cliente(1).await, n.cliente(2).await);
    for c in [a, b] {
        n.dice(c, "me interesa el cometa").await;
    }
    n.escribe(a, "quiero reservarlo ya").await;
    n.escribe(b, "quiero reservarlo ahora").await;
    tokio::join!(n.ronda(), n.ronda());
    n.ronda().await;
    let v = n.textos().await;
    assert_eq!(n.tratos().await.len(), 1);
    assert_eq!(v.iter().filter(|t| t.contains("1112223334")).count(), 1, "{v:?}");
    assert_eq!(v.iter().filter(|t| t.contains("reservado") || t.contains("reservar")).count(), 1, "{v:?}");
    // Y dentro de la base, aunque llegaran en el mismo instante.
    let faro: i64 = sqlx::query_scalar("SELECT id FROM vehiculos WHERE nombre = 'Marca Faro'").fetch_one(&n.b).await.unwrap();
    let nuevo = orbita_datos::tratos::Nuevo { vehiculo: Some(faro), nombre: "Marca Faro".into(), ..Default::default() };
    let (x, y) = tokio::join!(orbita_datos::tratos::abrir_del_dueno(&n.b, 1, a, &nuevo), orbita_datos::tratos::abrir_del_dueno(&n.b, 1, b, &nuevo));
    assert_eq!([x.unwrap(), y.unwrap()].iter().filter(|x| x.is_some()).count(), 1);
}

/// Los papeles van aparte: con ellos pendientes no se entrega.
#[tokio::test]
async fn sin_los_papeles_no_se_entrega() {
    let n = negocio("aut_trato_papeles").await;
    let mio = con_cuenta(&n).await;
    let ana = n.cliente(1).await;
    n.se_llama(ana, "Ana Ejemplo").await;
    let v = n.ordena(mio, "Ana Ejemplo quedó en 3400 por el faro y me dio 3400 en efectivo").await;
    assert!(v.contains("está pagado y faltan los papeles") && n.tratos().await[0].0 == "papeles_pendientes", "{v}");
    let v = n.ordena(mio, "ya se llevó el faro Ana").await;
    assert!(v.contains("No lo cambié: faltan los papeles"), "{v}");
    let v = n.dice(ana, "ya puedo retirar el carro?").await;
    assert!(v.contains("Faltan los papeles, son $150"), "{v}");
    let v = n.ordena(mio, "Ana ya pagó los papeles").await;
    assert!(v.contains("no debe nada"), "{v}");
    let v = n.ordena(mio, "Ana ya se llevó el faro").await;
    assert!(v.contains("quedó entregado a Ana Ejemplo"), "{v}");
    // Ya compró: no se le vuelve a preguntar si sigue buscando.
    let etapa: Option<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT etapa FROM contactos WHERE id = (SELECT contacto_id FROM conversaciones WHERE id = {ana})"))).fetch_one(&n.b).await.unwrap();
    assert_eq!(etapa.as_deref(), Some("vendido"));
}

/// «Se cayó la venta del faro»: vuelve a ofrecerse, también en AutoPublicador, y el casillero se desmarca. Lo demás de su ficha no se toca.
#[tokio::test]
async fn si_se_cae_la_venta_el_carro_vuelve_a_estar_disponible() {
    let n = negocio("aut_se_cayo").await;
    let mio = con_cuenta(&n).await;
    comun::sql(&n.b, "UPDATE vehiculos SET externo = 'TST2', estado = 'vendido', se_dice_vendido = true, salio_en = now() WHERE nombre = 'Marca Faro'").await.unwrap();
    let v = n.ordena(mio, "se cayó la venta del faro").await;
    assert!(v.contains("vuelve a estar a la venta, también en AutoPublicador"), "{v}");
    let u = GUARDADO.lock().unwrap()["TST2"].clone();
    assert_eq!((&u["estado"], &u["decirVendido"], &u["apuntes"], &u["precio"]), (&json!("disponible"), &json!(false), &json!("no se tocan"), &json!(6500)));
    let (estado, dice): (String, bool) = sqlx::query_as("SELECT estado, se_dice_vendido FROM vehiculos WHERE nombre = 'Marca Faro'").fetch_one(&n.b).await.unwrap();
    assert_eq!((estado.as_str(), dice), ("disponible", false));
    let c = n.cliente(1).await;
    let v = n.dice(c, "tiene el faro?").await;
    assert!(!v.contains("reservado") && !v.contains("vendi"), "{v}");
    // Si allá no se puede, lo dice y no lo ofrece a medias.
    comun::sql(&n.b, "UPDATE vehiculos SET externo = 'OTRA', estado = 'vendido', salio_en = now() WHERE nombre = 'Marca Faro'").await.unwrap();
    let v = n.ordena(mio, "el faro sigue disponible").await;
    assert!(v.contains("No pude cambiar") && n.el("Marca Faro").await["estado"] == "vendido", "{v}");
}

/// «Cuando nos hacen una reserva ya no se puede vender» (dueño, 24-dic): al dar por recibido el primer pago queda reservado también en
/// AutoPublicador, y al entregarlo, vendido. Pedir la cuenta todavía no cambia nada allá.
#[tokio::test]
async fn lo_reservado_y_lo_vendido_queda_igual_en_autopublicador() {
    let n = negocio("aut_alla").await;
    let mio = con_cuenta(&n).await;
    comun::sql(&n.b, "UPDATE vehiculos SET externo = 'TST3' WHERE nombre = 'Marca Cometa'; UPDATE vehiculos SET externo = 'TST4' WHERE nombre = 'Marca Faro'").await.unwrap();
    let alla = |placa: &str| GUARDADO.lock().unwrap().get(placa).cloned();
    let aqui = async |nombre: &str| -> (String, bool) { sqlx::query_as("SELECT estado, se_dice_vendido FROM vehiculos WHERE nombre = $1").bind(nombre).fetch_one(&n.b).await.unwrap() };
    let ana = n.cliente(1).await;
    n.se_llama(ana, "Ana Ejemplo").await;
    n.dice(ana, "me interesa el cometa").await;
    n.dice(ana, "quiero reservarlo, a qué cuenta le deposito?").await;
    assert_eq!(n.tratos().await[0].0, "reserva_pedida");
    assert!(alla("TST3").is_none(), "todavía no ha dado nada");
    let v = n.ordena(mio, "Ana depositó 300").await;
    assert!(v.contains("Lleva $300") && v.contains("En AutoPublicador también quedó como reservado"), "{v}");
    let u = alla("TST3").unwrap();
    assert_eq!((&u["estado"], &u["apuntes"], &u["precio"], &u["decirVendido"]), (&json!("reservado"), &json!("no se tocan"), &json!(6500), &json!(false)));
    // Lo que Órbita no conoce, o conoce y no le toca, vuelve como estaba.
    assert_eq!((&u["contratoDelFuturo"], &u["detalles"][0]["texto"], &u["visita"], &u["pruebaManejo"], &u["soloContado"]), (&json!({ "x": [1] }), &json!("rayón en la puerta"), &json!("cita"), &json!(false), &json!(true)));
    assert_eq!(aqui("Marca Cometa").await, ("reservado".to_owned(), false));
    // Una vez basta.
    let v = n.ordena(mio, "Ana quedó en 1100 con papeles incluidos y me dio 800 en efectivo").await;
    assert!(v.contains("no debe nada") && !v.contains("AutoPublicador"), "{v}");
    let v = n.ordena(mio, "ya le entregué el cometa a Ana").await;
    assert!(v.contains("quedó entregado") && v.contains("En AutoPublicador también quedó como vendido"), "{v}");
    assert_eq!((alla("TST3").unwrap()["estado"].clone(), aqui("Marca Cometa").await.0), (json!("vendido"), "vendido".to_owned()));

    // Sin trato, con solo decirlo. Y «di que se vendió» marca el casillero allá: si no, la próxima lectura lo borraba.
    let v = n.ordena(mio, "me reservaron el faro").await;
    assert!(v.contains("ya no lo ofrezco") && v.contains("también quedó como reservado"), "{v}");
    assert_eq!(alla("TST4").unwrap()["estado"], "reservado");
    let v = n.ordena(mio, "del faro di que se vendió").await;
    assert!(v.contains("ya puedo decir que se vendió") && v.contains("casillero de AutoPublicador también"), "{v}");
    let u = alla("TST4").unwrap();
    assert_eq!((&u["estado"], &u["decirVendido"]), (&json!("vendido"), &json!(true)));
    assert_eq!(aqui("Marca Faro").await, ("vendido".to_owned(), true));
    // Si allá no se puede, se lo dice.
    comun::sql(&n.b, "UPDATE vehiculos SET externo = 'OTRA', estado = 'disponible', se_dice_vendido = false, salio_en = NULL WHERE nombre = 'Marca Faro'").await.unwrap();
    let v = n.ordena(mio, "se vendió el faro").await;
    assert!(v.contains("ya no lo ofrezco") && v.contains("No pude cambiarlo en AutoPublicador"), "{v}");
}

/// Sin la cuenta puesta no se inventa nada: lo ve el dueño, como antes.
#[tokio::test]
async fn sin_la_cuenta_puesta_no_se_abre_ningun_trato() {
    let n = negocio("aut_trato_sin_cuenta").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    n.dice(c, "me interesa el cometa").await;
    let v = n.dice(c, "quiero reservarlo, a qué cuenta le deposito?").await;
    assert!(n.tratos().await.is_empty() && !v.contains('{'), "{v}");
    assert_eq!(n.el("Marca Cometa").await["estado"], "disponible");
}

/// Se le pidieron las fotos de su carro y las mandó en un álbum: se le agradecen, no se le pregunta qué quiere saber (un cliente, 23-dic).
#[tokio::test]
async fn las_fotos_de_lo_suyo_se_agradecen_aunque_lleguen_en_un_album() {
    let n = negocio("aut_album").await;
    con_cuenta(&n).await;
    let c = n.cliente(1).await;
    n.dice(c, "quiero vender mi carro").await;
    n.mensaje(c, "el álbum", false).await;
    comun::sql(&n.b, "UPDATE mensajes SET tipo = 'no_soportado', texto = NULL WHERE texto = 'el álbum'").await.unwrap();
    n.foto(c, "suya1", "").await;
    n.foto(c, "suya2", "").await;
    let v = n.contesta().await;
    assert!(v.contains("ya recibí las fotos") && !v.contains("De qué es?") && n.tratos().await.is_empty(), "{v}");
}

/// Se le acaba de escribir y no contesta: aunque llegue justo lo que buscaba, espera a mañana (un cliente, 23-dic). Y uno con una falla que
/// el dueño contó no se anuncia como si nada.
#[tokio::test]
async fn una_iniciativa_al_dia_y_nunca_uno_con_una_falla_conocida() {
    let n = negocio("aut_una_al_dia").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    n.dice(c, "busco un farol, tiene?").await;
    n.pasan(30).await;
    n.mensaje(c, "Todavía busca un carrito?", true).await;
    n.pasan(1).await;
    comun::sql(&n.b, "INSERT INTO vehiculos (empresa_id, nombre, anio, precio, estado, llego_en) VALUES (1, 'Marca Farol', 2015, 3500, 'disponible', now())").await.unwrap();
    seguimiento::ronda(&n.b, &n.c).await.unwrap();
    assert!(n.sale().await.is_empty(), "hace una hora ya se le escribió");
    n.pasan(20).await;
    comun::sql(&n.b, "INSERT INTO saberes (empresa_id, vehiculo_id, pregunta, respuesta, origen) SELECT 1, id, 'cómo está el motor?', 'Tiene soplado el empaque', 'dueno' FROM vehiculos WHERE nombre = 'Marca Farol'").await.unwrap();
    seguimiento::ronda(&n.b, &n.c).await.unwrap();
    let v = n.sale().await;
    assert!(!v.iter().any(|e| e.texto.contains("Farol")), "{v:?}");
    comun::sql(&n.b, "UPDATE saberes SET activo = false; UPDATE conexiones SET iniciativa_en = now() - interval '1 minute'; UPDATE mensajes SET estado_entrega = 'entregado' WHERE propio").await.unwrap();
    n.pasan(21).await;
    seguimiento::ronda(&n.b, &n.c).await.unwrap();
    let v = n.sale().await;
    assert!(v.iter().any(|e| e.texto.contains("Farol")), "{v:?}");
}

/// Cada cinco días, una nota de cómo atendió: queda escrita en la PC, con lo que falló, y se le cuenta al dueño en su chat, una vez (dueño, 23-dic).
#[tokio::test]
async fn cada_cinco_dias_se_mide_y_se_le_cuenta_al_dueno() {
    let n = negocio("aut_medicion").await;
    con_cuenta(&n).await;
    comun::sql(&n.b, "UPDATE flujos SET iniciativa_desde = 510, iniciativa_hasta = 1200, citas_desde = 510, citas_hasta = 1050").await.unwrap();
    let c = n.cliente(1).await;
    n.dice(c, "tiene el cometa?").await;
    n.dice(c, "qué kilometraje tiene?").await;
    n.vuelta().await;
    let zona: i32 = sqlx::query_scalar("SELECT zona FROM flujos").fetch_one(&n.b).await.unwrap();
    let hoy: i64 = sqlx::query_scalar("SELECT (extract(epoch FROM now() - interval '10 minutes')::bigint + $1 * 60) / 86400").bind(i64::from(zona)).fetch_one(&n.b).await.unwrap();
    let d = std::env::temp_dir().join(format!("orbita-medicion-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    // A las cuatro de la mañana ya está medido, y todavía no se le escribe.
    let a_las = |dia: i64, hora: i64| (dia * 1440 + hora * 60 - i64::from(zona)) * 60;
    assert_eq!(cerebro::medicion(&n.b, &d, 1, Some(hoy - 3), hoy, a_las(hoy + 1, 4)).await.unwrap(), (false, false), "todavía no van cinco días");
    assert_eq!(cerebro::medicion(&n.b, &d, 1, Some(hoy - 4), hoy, a_las(hoy + 1, 4)).await.unwrap(), (true, false));
    assert!(n.sale().await.is_empty());
    let entera: String = std::fs::read_dir(&d).unwrap().flatten().filter(|x| x.file_name().to_string_lossy().starts_with("medicion-")).map(|x| std::fs::read_to_string(x.path()).unwrap()).collect();
    assert!(entera.contains("Nota: ") && entera.contains("Contesta sola") && entera.contains("Clientes que escribieron: 1"), "{entera}");
    // Al abrir se lo cuenta, una vez; y no vuelve a medir hasta dentro de otros cinco.
    assert_eq!(cerebro::medicion(&n.b, &d, 1, Some(hoy - 4), hoy, a_las(hoy + 1, 9)).await.unwrap(), (false, true));
    let v = n.textos().await.join("\n");
    assert!(v.contains("Cómo me fue del") && v.contains("de 100") && v.contains("La meta es 83"), "{v}");
    assert_eq!(cerebro::medicion(&n.b, &d, 1, Some(hoy - 4), hoy, a_las(hoy + 1, 10)).await.unwrap(), (false, false));
    assert_eq!(cerebro::medicion(&n.b, &d, 1, Some(hoy - 4), hoy + 5, a_las(hoy + 6, 4)).await.unwrap(), (true, false));
    std::fs::remove_dir_all(&d).unwrap();
}

/// Órbita le dijo que sí al video y el dueño no lo mandó: se lo reclama en su chat, una vez (dueño, 23-dic).
#[tokio::test]
async fn si_el_dueno_no_manda_el_video_que_se_prometio_se_lo_reclama() {
    let n = negocio("aut_reclamo").await;
    let mio = con_cuenta(&n).await;
    // Al mediodía, sea la hora que sea de verdad.
    let hora: i32 = sqlx::query_scalar("SELECT extract(hour FROM now() AT TIME ZONE 'UTC')::int").fetch_one(&n.b).await.unwrap();
    comun::sql(&n.b, format!("UPDATE flujos SET zona = {}", (12 - hora) * 60)).await.unwrap();
    let (ana, beto) = (n.cliente(1).await, n.cliente(2).await);
    n.se_llama(ana, "Ana Ejemplo").await;
    n.se_llama(beto, "Beto Modelo").await;
    for c in [ana, beto] {
        n.dice(c, "me interesa el cometa").await;
        n.dice(c, "me puede mandar un video del cometa?").await;
    }
    let pedidos: i64 = sqlx::query_scalar("SELECT count(*) FROM avisos WHERE texto LIKE 'Quiere un video de %'").fetch_one(&n.b).await.unwrap();
    assert_eq!(pedidos, 2);
    n.vuelta().await;
    assert!(n.vuelta().await.is_empty(), "acaba de pedirlo");
    comun::sql(&n.b, "UPDATE avisos SET creado_en = creado_en - interval '25 minutes'; UPDATE mensajes SET recibido_en = recibido_en - interval '25 minutes', enviado_en = enviado_en - interval '25 minutes'").await.unwrap();
    // A Beto sí se lo mandó.
    n.mensaje(beto, "el video", true).await;
    comun::sql(&n.b, "UPDATE mensajes SET tipo = 'video', texto = NULL WHERE texto = 'el video'").await.unwrap();
    let v = n.vuelta().await;
    assert!(v.contains("Ana Ejemplo te pidió un video del Marca Cometa 2016 hace") && !v.contains("Beto"), "{v}");
    assert!(n.vuelta().await.is_empty(), "una vez");
    let chat: i64 = sqlx::query_scalar("SELECT conversacion_id FROM mensajes WHERE texto LIKE '%te pidió un video%'").fetch_one(&n.b).await.unwrap();
    assert_eq!(chat, mio, "en su chat, no en el del cliente");
}

// ───────────── Lo que enseñaron los simulacros y el cliente que se enfrió (24-dic) ─────────────

const HACE_RATO: &str = "UPDATE contactos SET ignorado_en = ignorado_en - interval '5 minutes'; UPDATE conversaciones SET ayuda_en = ayuda_en - interval '5 minutes';
    UPDATE mensajes SET enviado_en = enviado_en - interval '5 minutes', recibido_en = recibido_en - interval '5 minutes', estado_entrega = CASE WHEN propio THEN 'entregado' END";

/// «Cuando cuentes con el efectivo me escribes» … y escribe. Estaba apartado, y nadie le contestaba.
#[tokio::test]
async fn quien_vuelve_con_efectivo_despues_de_pedir_credito_si_recibe_respuesta() {
    let n = negocio("aut_vuelve").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    n.escribe(c, "dan crédito?").await;
    n.ronda().await;
    assert!(n.textos().await[0].contains("contado"));
    let apartado = async || sqlx::query_scalar::<_, Option<String>>("SELECT k.ignorado FROM contactos k JOIN conversaciones c ON c.contacto_id = k.id WHERE c.id = $1").bind(c).fetch_one(&n.b).await.unwrap();
    assert_eq!(apartado().await.as_deref(), Some("solo_credito"));
    comun::sql(&n.b, HACE_RATO).await.unwrap();
    n.escribe(c, "ok gracias").await;
    n.ronda().await;
    assert!(n.textos().await.is_empty() && apartado().await.is_some(), "agradece, y nada más");
    comun::sql(&n.b, HACE_RATO).await.unwrap();
    n.escribe(c, "tengo 9000 en efectivo").await;
    n.ronda().await;
    let v = n.sale().await.into_iter().map(|e| e.texto).collect::<Vec<_>>().join("\n");
    assert!(v.contains("Cometa"), "{v}");
    assert_eq!(apartado().await, None, "ya no está apartado");
}

/// Por una pregunta que no era para ella, el chat entero se quedaba esperando a una persona.
#[tokio::test]
async fn pedir_ayuda_por_un_mensaje_no_calla_los_siguientes() {
    let n = negocio("aut_sigue").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    n.escribe(c, "quiero hablar con una persona").await;
    n.ronda().await;
    assert!(n.textos().await.is_empty() && n.ve(&format!("conversaciones/{c}")).await["ayuda"].is_string(), "eso lo atiende una persona");
    n.ronda().await;
    assert!(n.textos().await.is_empty(), "ese mensaje la sigue esperando");
    comun::sql(&n.b, HACE_RATO).await.unwrap();
    n.escribe(c, "cuánto cuesta el cometa?").await;
    n.ronda().await;
    let v = n.textos().await;
    assert!(v.len() == 1 && v[0].contains("8.900"), "{v:?}");
}

/// Al no contestar una llamada, del teléfono del dueño salió un mensaje en blanco, y Órbita creyó que alguien atendía (23-dic).
#[tokio::test]
async fn un_mensaje_en_blanco_no_es_nadie_atendiendo() {
    let n = negocio("aut_blanco").await;
    n.modo("respondiendo").await;
    comun::sql(&n.b, "UPDATE flujos SET pausa = 10").await.unwrap();
    let c = n.cliente(1).await;
    n.escribe(c, "cuánto cuesta el cometa?").await;
    n.mensaje(c, "\u{200e} ", true).await;
    let casos = pendientes(&n.b).await.unwrap().len();
    assert_eq!(casos, 1, "sigue sin contestar");
    n.ronda().await;
    let que: Vec<(String, Option<String>)> = sqlx::query_as("SELECT resultado, motivo FROM decisiones").fetch_all(&n.b).await.unwrap();
    let hay: Vec<(bool, String, Option<String>, bool)> = sqlx::query_as("SELECT propio, tipo, texto, en_blanco(texto) FROM mensajes ORDER BY id").fetch_all(&n.b).await.unwrap();
    let v = n.textos().await;
    assert!(v.len() == 1 && v[0].contains("8.900"), "{v:?} {que:?} {hay:?}");
    // Si escribe algo de verdad, sí hay alguien.
    n.mensaje(c, "hola, ya te atiendo", true).await;
    n.escribe(c, "y qué año es?").await;
    n.ronda().await;
    assert!(n.textos().await.is_empty());
}

/// Llamó y nadie alcanzó a contestar: se le escribe enseguida, y si el dueño no le devuelve la llamada, se lo recuerda.
#[tokio::test]
async fn la_llamada_perdida_se_contesta_y_se_le_recuerda_al_dueno() {
    let n = negocio("aut_llamada").await;
    let _ = con_cuenta(&n).await;
    let hora: i32 = sqlx::query_scalar("SELECT extract(hour FROM now() AT TIME ZONE 'UTC')::int").fetch_one(&n.b).await.unwrap();
    comun::sql(&n.b, format!("UPDATE flujos SET zona = {}", (12 - hora) * 60)).await.unwrap();
    let ana = n.cliente(1).await;
    n.se_llama(ana, "Ana Ejemplo").await;
    n.dice(ana, "me interesa el cometa").await;
    let v = n.dice(ana, mensajes::LLAMADA_PERDIDA).await;
    assert!(v.contains("no alcancé a contestar"), "{v}");
    comun::sql(&n.b, "UPDATE avisos SET creado_en = creado_en - interval '25 minutes'; UPDATE mensajes SET recibido_en = recibido_en - interval '25 minutes', enviado_en = enviado_en - interval '25 minutes'").await.unwrap();
    let v = n.vuelta().await;
    assert!(v.contains("Ana Ejemplo te llamó hace") && v.contains("devuélvele la llamada"), "{v}");
    assert!(n.vuelta().await.is_empty(), "una vez");
}

/// Prometió fotos del interior y el dueño no las mandó: también se lo recuerda.
#[tokio::test]
async fn si_el_dueno_no_manda_las_fotos_que_se_prometieron_se_lo_reclama() {
    let n = negocio("aut_reclamo_fotos").await;
    let _ = con_cuenta(&n).await;
    let hora: i32 = sqlx::query_scalar("SELECT extract(hour FROM now() AT TIME ZONE 'UTC')::int").fetch_one(&n.b).await.unwrap();
    comun::sql(&n.b, format!("UPDATE flujos SET zona = {}", (12 - hora) * 60)).await.unwrap();
    let ana = n.cliente(1).await;
    n.se_llama(ana, "Ana Ejemplo").await;
    n.dice(ana, "me interesa el cometa").await;
    n.dice(ana, "me puede mandar una foto de cómo está por dentro el cometa?").await;
    comun::sql(&n.b, "UPDATE avisos SET creado_en = creado_en - interval '25 minutes'; UPDATE mensajes SET recibido_en = recibido_en - interval '25 minutes', enviado_en = enviado_en - interval '25 minutes'").await.unwrap();
    let v = n.vuelta().await;
    assert!(v.contains("Ana Ejemplo te pidió más fotos del Marca Cometa 2016 hace"), "{v}");
}

/// De madrugada cuenta con qué se terminó cada respuesta y si el cliente siguió; desde ahí cierra con lo que más los mantiene conversando en ese negocio.
#[tokio::test]
async fn cuenta_que_mantiene_conversando_y_lo_usa() {
    let n = negocio("aut_jugadas").await;
    n.modo("respondiendo").await;
    let c = n.cliente(1).await;
    let ahora: i64 = sqlx::query_scalar("SELECT floor(extract(epoch FROM now()))::bigint").fetch_one(&n.b).await.unwrap();
    // Aquí es al revés que de fábrica: invitarlos los calla, y preguntarles cuánto tienen los hace seguir.
    let mut v = vec![];
    for i in 0..70i64 {
        let t = ahora - 110 * 86_400 + i * 36 * 3600;
        let mut pon = |k: &str, propio: bool, texto: &str, seg: i64| v.push(Nuevo { texto: Some(texto.into()), propio, ..m(&format!("j{i}{k}"), Some(t + seg)) });
        pon("a", false, "precio del cometa", 0);
        if i % 2 == 0 {
            pon("b", true, "Ven a verlo mañana sin compromiso", 60);
        } else {
            pon("b", true, "¿Cuánto tienes pensado invertir?", 60);
            pon("c", false, "tengo hasta 9000", 120);
        }
    }
    mensajes::guardar(&n.b, 1, c, Origen::Historial, &v).await.unwrap();
    orbita_servidor::jugadas::estudiar(&n.b, 1, ahora).await.unwrap();
    let guardado: String = sqlx::query_scalar("SELECT pesos FROM modelos WHERE clase = 'jugadas' AND vigente").fetch_one(&n.b).await.unwrap();
    assert!(guardado.contains("#dinero 35 35") && guardado.contains("#invita 35 0"), "{guardado}");
    let otro = n.cliente(2).await;
    n.escribe(otro, "me interesa el cometa").await;
    n.ronda().await;
    let t = n.textos().await.join("\n");
    assert!(t.contains("invertir") || t.contains("presupuestando"), "{t}");
}

/// Lo que anota el catálogo (contrato 15) se guarda; el mínimo, que es privado, no sale por ninguna parte.
#[tokio::test]
async fn guarda_lo_que_anota_el_catalogo_y_no_muestra_el_minimo() {
    let n = negocio("aut_contrato_15").await;
    for _ in 0..2 {
        let r = n.pon("catalogo/leer", json!({})).await;
        assert_eq!(r.0, StatusCode::OK, "{}", r.1);
        assert!(!r.1.to_string().contains("6123"));
    }
    type Fila = (Option<Vec<String>>, Option<String>, Option<bool>, Option<bool>, Option<i64>, bool);
    let fila = async |placa: &str| -> Fila { sqlx::query_as("SELECT detalles, visita, prueba_manejo, solo_contado, minimo, vendido_en IS NOT NULL FROM vehiculos WHERE externo = $1").bind(placa).fetch_one(&n.b).await.unwrap() };
    let d = Some(vec!["golpe: rayón en la puerta".to_owned()]);
    assert_eq!(fila("TST3").await, (d.clone(), Some("cita".into()), Some(false), Some(true), Some(6123), false));
    assert_eq!(fila("TST2").await, (d, Some("cita".into()), Some(false), Some(true), None, true));
    let v = n.ve("vehiculos").await.to_string();
    assert!(v.contains("rayón en la puerta") && !v.contains("6123") && !v.contains("minimo"), "{v}");
    let r: Vec<String> = sqlx::query_scalar("SELECT unnest(recien_vendidos) FROM catalogos").fetch_all(&n.b).await.unwrap();
    assert_eq!(r, ["TST2"]);
}

/// Insiste en el último precio: ese chat espera al dueño diez minutos, y si nadie contesta le contesta Órbita (dueño, 25-dic).
#[tokio::test]
async fn la_pausa_por_el_ultimo_precio_espera_al_dueno_y_se_levanta_sola() {
    const DICE: &str = "Amigo, no le puedo dar esa respuesta. Tiene que venir al patio, los negocios son presenciales";
    let n = negocio("aut_pausa_precio").await;
    n.modo("respondiendo").await;
    assert_eq!(n.ve("flujos").await["ajustes"]["espera_precio"], 10, "de fábrica");
    let retoma = async || {
        flujos::retomar(&n.b, &n.c).await.unwrap();
        n.textos().await
    };
    let pasan = async |m: i32| comun::sql(&n.b, format!("UPDATE conversaciones SET pausa_precio_en = pausa_precio_en - interval '{m} minutes'")).await.unwrap();
    let insiste = async |c: i64| {
        n.mensaje(c, "El cometa está en $8.900", true).await;
        n.mensaje(c, "El precio final se habla en el patio", true).await;
        comun::sql(&n.b, format!("UPDATE mensajes SET automatico = true WHERE propio AND conversacion_id = {c}")).await.unwrap();
        n.escribe(c, "ya pero deme el último precio del cometa").await;
        n.ronda().await;
        assert!(n.textos().await.is_empty(), "calla");
    };
    let en_pausa = async |c: i64| n.ve(&format!("conversaciones/{c}")).await["pausaHasta"].is_number();

    // Nadie contesta: a los diez minutos, y no antes.
    let (a, b) = (n.cliente(1).await, n.cliente(2).await);
    insiste(a).await;
    assert!(en_pausa(a).await, "se ve en la lista");
    pasan(9).await;
    assert!(retoma().await.is_empty(), "todavía no");
    // Los demás siguen atendidos.
    n.escribe(b, "cuánto cuesta el cometa?").await;
    n.ronda().await;
    assert_eq!(n.textos().await.len(), 1, "la pausa es solo de ese chat");
    pasan(1).await;
    let v = retoma().await;
    assert!(v.len() == 1 && v[0] == DICE, "{v:?}");
    assert!(!en_pausa(a).await && retoma().await.is_empty(), "una sola vez");

    // Contestó el dueño: Órbita no se mete.
    let c = n.cliente(3).await;
    insiste(c).await;
    n.mensaje(c, "ya le llamo", true).await;
    pasan(30).await;
    assert!(retoma().await.iter().all(|t| t != DICE) && !en_pausa(c).await);

    // Mientras esperaba preguntó otra cosa: también se le contesta.
    let d = n.cliente(4).await;
    insiste(d).await;
    n.escribe(d, "y dónde están ubicados?").await;
    n.ronda().await;
    assert!(n.textos().await.is_empty(), "sigue en pausa");
    pasan(10).await;
    let v = retoma().await;
    assert!(v == [DICE] && n.ve(&format!("conversaciones/{d}")).await["ayuda"].is_string(), "no tiene puesta la dirección: que la conteste el dueño {v:?}");
    comun::sql(&n.b, "INSERT INTO frases (empresa_id, clave, texto) VALUES (1, 'direccion', 'Estamos en la Calle Inventada y Otra Calle.')").await.unwrap();
    let d = n.cliente(9).await;
    insiste(d).await;
    n.escribe(d, "voy mañana, dónde están ubicados?").await;
    n.ronda().await;
    pasan(10).await;
    let v = retoma().await;
    assert!(v.len() == 1 && v[0].starts_with(DICE) && v[0].contains("Calle Inventada"), "{v:?}");

    // 2. Insiste otra vez: una respuesta con otras palabras, y el aviso al dueño. Después ya no.
    n.escribe(a, "pero cuánto es lo último por el cometa").await;
    n.ronda().await;
    let v = n.textos().await;
    assert!(v.len() == 1 && v[0].contains("día") && !v[0].contains("presenciales") && !en_pausa(a).await, "{v:?}");
    n.escribe(a, "deme el último precio pues").await;
    n.ronda().await;
    let v = n.textos().await;
    assert!(v.is_empty() && !en_pausa(a).await && n.ve(&format!("conversaciones/{a}")).await["ayuda"].is_string(), "{v:?}");
    // 1. Terminada la pausa, el chat vuelve a la normalidad: otra pregunta se contesta como siempre.
    // Llega un rato después: `escribe` pone los mensajes en el pasado, para no esperar los segundos de cortesía.
    comun::sql(&n.b, "UPDATE conversaciones SET ayuda_en = ayuda_en - interval '5 minutes'").await.unwrap();
    n.escribe(a, "dónde queda el patio?").await;
    n.ronda().await;
    let (v, ficha) = (n.textos().await, n.ve(&format!("conversaciones/{a}")).await);
    assert_eq!(v.len(), 1, "se le contesta como siempre: {} {}", ficha["ayuda"], ficha["modo"]);
    // Ese chat se apagó mientras esperaba: tampoco se queda en pausa.
    let g = n.cliente(6).await;
    insiste(g).await;
    comun::sql(&n.b, format!("UPDATE conversaciones SET automatico = false WHERE id = {g}")).await.unwrap();
    pasan(10).await;
    assert!(retoma().await.is_empty() && !en_pausa(g).await);

    // 5. Se vendió mientras se esperaba: no se le dice que venga.
    let estado = async |e: &str| comun::sql(&n.b, format!("UPDATE vehiculos SET estado = '{e}' WHERE nombre = 'Marca Cometa'")).await.unwrap();
    let h = n.cliente(7).await;
    insiste(h).await;
    pasan(10).await;
    estado("vendido").await;
    assert!(retoma().await.iter().all(|t| !t.contains("presenciales")) && !en_pausa(h).await);
    estado("disponible").await;
    // Y si pasa cuando ya estaba por salir, se detiene: porque se vendió, o porque el dueño escribió desde su celular.
    let i = n.cliente(8).await;
    insiste(i).await;
    pasan(10).await;
    flujos::retomar(&n.b, &n.c).await.unwrap();
    let id: i64 = sqlx::query_scalar("SELECT id FROM mensajes WHERE conversacion_id = $1 AND texto = $2").bind(i).bind(DICE).fetch_one(&n.b).await.unwrap();
    let impide = async || envios::impide(&n.b, id).await.unwrap().unwrap_or_default();
    assert_eq!(impide().await, "");
    n.mensaje(i, "ya le llamo, un momento", true).await;
    assert!(impide().await.contains("contestaste tú"));
    comun::sql(&n.b, format!("UPDATE mensajes SET estado_entrega = 'fallido' WHERE id = {id}")).await.unwrap();
    comun::sql(&n.b, "DELETE FROM tareas").await.unwrap();

    // Se cambia en los ajustes, dentro de lo razonable.
    let mut x = n.ve("flujos").await["ajustes"].clone();
    x["espera_precio"] = json!(25);
    assert_eq!(n.pon("flujos", x.clone()).await.0, StatusCode::OK);
    let e = n.cliente(5).await;
    insiste(e).await;
    pasan(24).await;
    assert!(retoma().await.is_empty());
    pasan(1).await;
    assert_eq!(retoma().await, [DICE]);
    x["espera_precio"] = json!(1);
    assert!(n.pon("flujos", x).await.0.is_client_error());
}

/// La rebaja dada está en la base, no en la charla: volver días después no es otra rebaja; insistir en el momento, sí (dueño, 25-dic).
#[tokio::test]
async fn la_rebaja_se_recuerda_aunque_pasen_dias() {
    let n = negocio("aut_una_rebaja").await;
    n.modo("respondiendo").await;
    comun::sql(&n.b, "UPDATE vehiculos SET minimo = 8000 WHERE nombre = 'Marca Cometa'").await.unwrap();
    let (c, otro) = (n.cliente(1).await, n.cliente(2).await);
    let dice = async |c: i64, t: &str| {
        n.escribe(c, t).await;
        n.ronda().await;
        n.textos().await.join("|")
    };
    let v = dice(c, "me hace un descuento por el cometa?").await;
    assert!(v.contains("$8.700"), "{v}");
    // Pasan días y de esa charla ya no queda nada a la vista.
    comun::sql(&n.b, "UPDATE mensajes SET eliminado_en = now(), enviado_en = enviado_en - interval '20 days', recibido_en = recibido_en - interval '20 days'").await.unwrap();
    for t in ["hola, y el cometa cuánto cuesta?", "me hace un descuento por el cometa, amigo?"] {
        let v = dice(c, t).await;
        assert!(v.contains("$8.700") && !v.contains("$8.500") && !v.contains("$8.900"), "{t}: {v}");
    }
    // Doscientos mensajes después, lo mismo.
    comun::sql(
        &n.b,
        format!("INSERT INTO mensajes (empresa_id, conversacion_id, id_externo, propio, origen, tipo, texto, enviado_en, recibido_en) SELECT 1, {c}, 'viejo' || g, g % 2 = 0, 'historial', 'texto', 'hablando de otra cosa ' || g, now() - g * interval '1 hour', now() - g * interval '1 hour' FROM generate_series(3, 202) g"),
    )
    .await
    .unwrap();
    comun::sql(&n.b, "UPDATE mensajes SET enviado_en = enviado_en - interval '3 days', recibido_en = recibido_en - interval '3 days'").await.unwrap();
    let v = dice(c, "oiga y el cometa, me hace un descuento?").await;
    assert!(v.contains("$8.700") && !v.contains("$8.500"), "{v}");
    let hay: i64 = sqlx::query_scalar("SELECT count(*) FROM rebajas").fetch_one(&n.b).await.unwrap();
    assert_eq!(hay, 1);
    // Insiste ahí mismo: un paso más, y queda anotado con el precio, el descuento y el mensaje que lo motivó.
    let v = dice(c, "bájele un poquito más pues").await;
    assert!(v.contains("$8.500"), "{v}");
    let pasos: Vec<(i64, i64, i64, bool)> = sqlx::query_as("SELECT precio, descuento, monto, mensaje_id IS NOT NULL FROM rebaja_pasos ORDER BY id").fetch_all(&n.b).await.unwrap();
    assert_eq!(pasos, [(8900, 200, 8700, true), (8900, 400, 8500, true)]);
    // A otro cliente se le rebaja lo suyo.
    let v = dice(otro, "me hace un descuento por el cometa?").await;
    assert!(v.contains("$8.700"), "{v}");
}

/// Lo que escribió una persona también es una rebaja dada: Órbita no baja otra vez.
#[tokio::test]
async fn la_rebaja_que_escribio_una_persona_tambien_cuenta() {
    let n = negocio("aut_rebaja_persona").await;
    n.modo("respondiendo").await;
    comun::sql(&n.b, "UPDATE vehiculos SET minimo = 7000 WHERE nombre = 'Marca Cometa'").await.unwrap();
    let c = n.cliente(1).await;
    n.escribe(c, "cuánto cuesta el cometa?").await;
    n.mensaje(c, "el Marca Cometa se lo dejo en 8600 mi amigo", true).await;
    comun::sql(&n.b, "UPDATE mensajes SET enviado_en = enviado_en - interval '3 days', recibido_en = recibido_en - interval '3 days'").await.unwrap();
    n.escribe(c, "me hace un descuento por el cometa?").await;
    n.ronda().await;
    let v = n.textos().await.join("|");
    assert!(v.contains("$8.600") && !v.contains("$8.700") && !v.contains("$8.400"), "{v}");
    let hay: Vec<(i64, String)> = sqlx::query_as("SELECT monto, de FROM rebajas").fetch_all(&n.b).await.unwrap();
    assert_eq!(hay, [(8600, "persona".to_owned())]);
}

/// Se vende entre que se preparó la respuesta y que sale: no se ofrece, se le dice que se confirma y el dueño lo sabe (dueño, 25-dic).
#[tokio::test]
async fn si_se_vende_justo_antes_de_enviarlo_no_se_ofrece() {
    let n = negocio("aut_vendido_al_enviar").await;
    n.modo("respondiendo").await;
    // Es de su AutoPublicador, que ahora mismo dice que ese se acaba de vender.
    comun::sql(&n.b, "UPDATE vehiculos SET externo = 'TST2' WHERE nombre = 'Marca Cometa'; UPDATE catalogos SET leido_en = now(), comprobado_en = now()").await.unwrap();
    let c = n.cliente(1).await;
    n.escribe(c, "cuánto cuesta el cometa?").await;
    n.ronda().await;
    type Fila = (i64, Option<Vec<i64>>, Option<String>);
    let en_cola: Vec<Fila> = sqlx::query_as("SELECT id, ofrece, si_cae FROM mensajes WHERE propio AND estado_entrega = 'pendiente' ORDER BY id").fetch_all(&n.b).await.unwrap();
    let que = en_cola.iter().find(|m| m.1.is_some()).expect("el que lo ofrece").clone();
    assert!(que.2.as_deref().is_some_and(|t| t.contains("confirm")), "{que:?}");
    // El servidor vigila el catálogo; el conector pide confirmar.
    let vigila = tokio::spawn(orbita_servidor::catalogo::mantener(n.b.clone(), n.c.clone()));
    let motivo = envios::antes_de_mandar(&n.b, que.0).await.unwrap().unwrap_or_default();
    vigila.abort();
    assert!(motivo.contains("no es seguro"), "{motivo}");
    let v: Vec<(String, String)> = sqlx::query_as("SELECT coalesce(texto, ''), estado_entrega FROM mensajes WHERE propio AND estado_entrega = 'pendiente' AND ofrece IS NULL ORDER BY id").fetch_all(&n.b).await.unwrap();
    assert!(v.iter().any(|m| m.0.contains("confirm")), "no se queda sin respuesta: {v:?}");
    let otros: i64 = sqlx::query_scalar("SELECT count(*) FROM mensajes WHERE estado_entrega = 'pendiente' AND ofrece IS NOT NULL AND id <> $1").bind(que.0).fetch_one(&n.b).await.unwrap();
    assert_eq!(otros, 0, "ni sus fotos");
    assert!(n.ve(&format!("conversaciones/{c}")).await["ayuda"].as_str().is_some_and(|a| a.contains("sigue disponible")));

    // El catálogo no contesta hace rato: tampoco se afirma que está.
    comun::sql(&n.b, format!("UPDATE vehiculos SET estado = 'disponible', dicho_vendido_en = NULL WHERE id = {}; UPDATE catalogos SET recien_vendidos = '{{}}', leido_en = now() - interval '1 hour', comprobado_en = now() - interval '1 hour'; UPDATE flujos SET comprobacion = 1", que.1.as_ref().unwrap()[0])).await.unwrap();
    assert!(envios::antes_de_mandar(&n.b, que.0).await.unwrap().is_some());
    // Y si acaba de decir que está, sale.
    comun::sql(&n.b, "UPDATE catalogos SET comprobado_en = now() + interval '1 minute'").await.unwrap();
    assert_eq!(envios::antes_de_mandar(&n.b, que.0).await.unwrap(), None);
}

/// La pausa se cumple de noche: se contesta de noche, con el horario. Y se puede apagar (dueño, 25-dic).
#[tokio::test]
async fn de_noche_tambien_se_contesta_y_se_puede_apagar() {
    let n = negocio("aut_de_noche").await;
    n.modo("respondiendo").await;
    let a = n.ve("flujos").await["ajustes"].clone();
    assert!(a["fuera_horario"] == true && a["comprobacion"] == 5 && a["respaldo_noche"].as_str().unwrap().contains("{horario}"), "de fábrica: {a}");
    // Un horario de atención que no incluye este momento.
    let minuto: i32 = sqlx::query_scalar("SELECT (extract(epoch FROM now())::bigint / 60 % 1440)::int").fetch_one(&n.b).await.unwrap();
    let (abre, cierra) = if minuto < 720 { (minuto + 120, minuto + 180) } else { (minuto - 180, minuto - 120) };
    comun::sql(&n.b, format!("UPDATE flujos SET citas_desde = {abre}, citas_hasta = {cierra}")).await.unwrap();
    let c = n.cliente(1).await;
    n.escribe(c, "cuánto cuesta el cometa?").await;
    n.ronda().await;
    assert!(n.textos().await.join("|").contains("8.900"));
    // La espera por el último precio se cumple a esta hora.
    let d = n.cliente(2).await;
    n.mensaje(d, "El cometa está en $8.900", true).await;
    n.mensaje(d, "El precio final se habla en el patio", true).await;
    comun::sql(&n.b, format!("UPDATE mensajes SET automatico = true WHERE propio AND conversacion_id = {d}")).await.unwrap();
    n.escribe(d, "ya pero deme el último precio del cometa").await;
    n.ronda().await;
    comun::sql(&n.b, "UPDATE conversaciones SET pausa_precio_en = pausa_precio_en - interval '10 minutes'").await.unwrap();
    flujos::retomar(&n.b, &n.c).await.unwrap();
    let v = n.textos().await.join("|");
    assert!(v.contains("presenciales") && v.contains("Atendemos") && !v.contains("{horario}"), "{v}");
    // Apagada: fuera de horario no contesta.
    let mut x = n.ve("flujos").await["ajustes"].clone();
    x["fuera_horario"] = json!(false);
    assert_eq!(n.pon("flujos", x.clone()).await.0, StatusCode::OK);
    let e = n.cliente(3).await;
    n.escribe(e, "cuánto cuesta el cometa?").await;
    n.ronda().await;
    assert!(!n.textos().await.join("|").contains("8.900"));
    for (k, v) in [("comprobacion", json!(0)), ("respaldo_precio", json!("  ")), ("respaldo_noche", json!(""))] {
        let mut y = x.clone();
        y[k] = v;
        assert!(n.pon("flujos", y).await.0.is_client_error(), "{k}");
    }
}
