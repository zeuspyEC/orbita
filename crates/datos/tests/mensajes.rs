//! Guardar mensajes contra un PostgreSQL real y temporal: `bash pruebas.sh`. Solo datos sintéticos.

mod comun;

use orbita_datos::mensajes::{Guardados, Identidad, Nuevo, Origen, conversacion, guardar};
use orbita_datos::sqlx::{self, PgPool};

fn m(id: &str, texto: &str, fecha: Option<i64>) -> Nuevo {
    Nuevo {
        identidad: Identidad::Externa(id.into()),
        autor: String::new(),
        propio: false,
        tipo: "texto".into(),
        texto: Some(texto.into()),
        enviado_en: fecha,
    }
}

async fn preparar(nombre: &str) -> PgPool {
    let b = comun::base(nombre).await;
    comun::sql(
        &b,
        "INSERT INTO empresas (nombre) VALUES ('A'), ('B');
         INSERT INTO conexiones (empresa_id, canal, nombre) VALUES (1, 'whatsapp', 'a')",
    )
    .await
    .unwrap();
    b
}

async fn ultima(b: &PgPool) -> Option<i64> {
    sqlx::query_scalar("SELECT extract(epoch FROM ultimo_mensaje_en)::bigint FROM conversaciones WHERE id = 1")
        .fetch_one(b)
        .await
        .unwrap()
}

#[tokio::test]
async fn repetir_un_lote_no_duplica_y_el_orden_es_el_original() {
    let b = preparar("msj_repetir").await;
    let c = conversacion(&b, 1, 1, "chat", false).await.unwrap();
    assert_eq!(conversacion(&b, 1, 1, "chat", false).await.unwrap(), c);

    let reciente = [m("r", "reciente", Some(2_000))];
    guardar(&b, 1, c, Origen::EnVivo, &reciente).await.unwrap();
    // Llega desordenado, con una fecha repetida, una ausente, un nulo y un repetido dentro del lote.
    let lote = [m("b", "b", Some(500)), m("a", "a\0", Some(100)), m("c", "c", Some(500)), m("s", "s", None), m("a", "a", Some(100))];
    assert_eq!(guardar(&b, 1, c, Origen::Historial, &lote).await.unwrap(), Guardados { nuevos: 4, repetidos: 1 });
    assert_eq!(guardar(&b, 1, c, Origen::PorPedido, &lote).await.unwrap(), Guardados { nuevos: 0, repetidos: 5 });
    assert_eq!(guardar(&b, 1, c, Origen::Historial, &[]).await.unwrap(), Guardados::default());

    let textos: Vec<String> =
        sqlx::query_scalar("SELECT texto FROM mensajes WHERE conversacion_id = $1 ORDER BY enviado_en NULLS FIRST, id")
            .bind(c)
            .fetch_all(&b)
            .await
            .unwrap();
    assert_eq!(textos, ["s", "a", "b", "c", "reciente"]);
    assert_eq!(ultima(&b).await, Some(2_000), "el historial no hace retroceder la bandeja");
}

#[tokio::test]
async fn sin_identificador_decide_la_huella() {
    let b = preparar("msj_huella").await;
    let c = conversacion(&b, 1, 1, "chat", false).await.unwrap();
    let h = |n: u8| Nuevo { identidad: Identidad::Huella(vec![n; 32]), ..m("", "ok", Some(10)) };
    assert_eq!(guardar(&b, 1, c, Origen::Importado, &[h(1), h(2)]).await.unwrap().nuevos, 2);
    assert_eq!(guardar(&b, 1, c, Origen::Importado, &[h(1), h(2), h(3)]).await.unwrap(), Guardados { nuevos: 1, repetidos: 2 });
}

#[tokio::test]
async fn otra_empresa_no_entra_y_un_lote_malo_no_deja_restos() {
    let b = preparar("msj_empresa").await;
    let c = conversacion(&b, 1, 1, "chat", false).await.unwrap();
    assert!(conversacion(&b, 2, 1, "chat", false).await.is_err());
    assert!(conversacion(&b, 2, 1, "otro", false).await.is_err());
    assert!(guardar(&b, 2, c, Origen::EnVivo, &[m("x", "x", None)]).await.is_err());
    // El segundo mensaje no es válido: el primero tampoco queda.
    assert!(guardar(&b, 1, c, Origen::EnVivo, &[m("x", "x", Some(1)), m("", "y", Some(2))]).await.is_err());
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM mensajes").fetch_one(&b).await.unwrap();
    assert_eq!((n, ultima(&b).await), (0, None));
}

#[tokio::test]
async fn lotes_solapados_a_la_vez_no_chocan() {
    let b = preparar("msj_a_la_vez").await;
    let tareas: Vec<_> = (0..8)
        .map(|n| {
            let b = b.clone();
            tokio::spawn(async move {
                let c = conversacion(&b, 1, 1, "chat", false).await.unwrap();
                let mut lote: Vec<_> = (0..500).map(|i| m(&format!("id-{i}"), "x", Some(i))).collect();
                // Unos en un orden y otros en el contrario: es lo que provocaría un bloqueo mutuo.
                if n % 2 == 1 {
                    lote.reverse();
                }
                guardar(&b, 1, c, Origen::Historial, &lote).await.unwrap().nuevos
            })
        })
        .collect();
    let mut nuevos = 0;
    for t in tareas {
        nuevos += t.await.unwrap();
    }
    assert_eq!(nuevos, 500);
}
