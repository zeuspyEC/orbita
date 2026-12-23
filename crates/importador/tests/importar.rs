//! Importar contra un PostgreSQL real y temporal: `bash pruebas.sh`. Chats inventados.

#[path = "../../datos/tests/comun/mod.rs"]
mod comun;

use orbita_datos::mensajes::{Identidad, Nuevo, Origen, conversacion, guardar};
use orbita_datos::sqlx::{self, PgPool};
use orbita_importador::{Error, Informe, Opciones, importar};

const CHAT: &str = "19/12/26, 10:44 - Los mensajes están cifrados\n\
    19/12/26, 10:44 - Ana: hola\n19/12/26, 10:45 - Ana: ok\n19/12/26, 10:45 - Ana: ok\n\
    19/12/26, 10:46 - Yo: buenas\nsegunda línea";

async fn preparar(nombre: &str) -> (PgPool, Opciones) {
    let b = comun::base(nombre).await;
    comun::sql(
        &b,
        "INSERT INTO empresas (nombre) VALUES ('A');
         INSERT INTO conexiones (empresa_id, canal, nombre) VALUES (1, 'whatsapp', 'a')",
    )
    .await
    .unwrap();
    let c = conversacion(&b, 1, 1, "chat", false).await.unwrap();
    let o = Opciones { empresa: 1, conversacion: c, grupo: false, yo: Some("Yo".into()), desfase_minutos: -300, orden: None };
    (b, o)
}

#[tokio::test]
async fn importar_dos_veces_o_un_archivo_mas_largo_no_duplica() {
    let (b, o) = preparar("imp_repetir").await;
    let primero = importar(&b, CHAT, &o).await.unwrap();
    assert_eq!(primero, Informe { leidos: 5, nuevos: 5, repetidos: 0, ya_recibidos: 0 });
    assert_eq!(importar(&b, CHAT, &o).await.unwrap(), Informe { leidos: 5, nuevos: 0, repetidos: 5, ya_recibidos: 0 });
    let largo = format!("{CHAT}\n19/12/26, 11:00 - Ana: nuevo");
    assert_eq!(importar(&b, &largo, &o).await.unwrap().nuevos, 1);

    let filas: Vec<(String, bool, String, i64)> = sqlx::query_as(
        "SELECT tipo, propio, texto, extract(epoch FROM enviado_en)::bigint FROM mensajes ORDER BY enviado_en, id",
    )
    .fetch_all(&b)
    .await
    .unwrap();
    assert_eq!(filas.len(), 6);
    assert_eq!(filas[0].0, "aviso");
    // 10:46 con UTC-5 son las 15:46 UTC del 19 de diciembre de 2026.
    assert_eq!(filas[4], ("texto".into(), true, "buenas\nsegunda línea".into(), 1_797_695_160));
}

#[tokio::test]
async fn no_repite_lo_que_ya_llego_por_la_conexion() {
    let (b, o) = preparar("imp_recibidos").await;
    // Un solo «ok» ya recibido, con segundos: de los dos del archivo falta uno.
    let ok = Nuevo {
        identidad: Identidad::Externa("X1".into()),
        autor: String::new(),
        propio: false,
        tipo: "texto".into(),
        texto: Some("ok".into()),
        enviado_en: Some(1_797_695_100 + 37),
    };
    guardar(&b, 1, o.conversacion, Origen::Historial, &[ok]).await.unwrap();
    for (nuevos, repetidos) in [(4, 0), (0, 4)] {
        let i = importar(&b, CHAT, &o).await.unwrap();
        assert_eq!(i, Informe { leidos: 5, nuevos, repetidos, ya_recibidos: 1 });
    }
}

#[tokio::test]
async fn pregunta_en_vez_de_adivinar() {
    let (b, o) = preparar("imp_dudas").await;
    let otro = Opciones { yo: Some("Otro".into()), ..o.clone() };
    assert!(matches!(importar(&b, CHAT, &otro).await, Err(Error::NombreAusente(n)) if n == ["Ana", "Yo"]));
    let nadie = Opciones { yo: None, ..o.clone() };
    assert!(matches!(importar(&b, CHAT, &nadie).await, Err(Error::ParecenVarios(_))));
    assert!(matches!(importar(&b, "01/02/26, 10:00 - Yo: x", &o).await, Err(Error::Archivo(_))));
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM mensajes").fetch_one(&b).await.unwrap();
    assert_eq!(n, 0);
}
