//! Grupos de clientes (listas) contra un PostgreSQL temporal: `bash pruebas.sh`. Solo datos inventados.

mod comun;

use orbita_datos::contactos::{Alias, conversacion_individual};
use orbita_datos::listas;
use orbita_datos::sesiones::{Persona, Rol};
use orbita_datos::sqlx::{self, PgPool};

fn quien(empresa: i64, usuario: i64, rol: Rol) -> Persona {
    Persona { empresa, usuario, rol, nombre: "Prueba".into() }
}

/// Empresa 1 con dueño y vendedor y tres clientes; empresa 2 con su dueño.
async fn preparar(nombre: &str) -> PgPool {
    let b = comun::base(nombre).await;
    comun::sql(
        &b,
        "INSERT INTO empresas (nombre) VALUES ('A'), ('B');
         INSERT INTO usuarios (empresa_id, nombre, correo, clave_hash, rol) VALUES
           (1, 'Dueño', 'a@prueba', 'x', 'dueno'), (1, 'Vende', 'v@prueba', 'x', 'vendedor'), (2, 'Otra', 'b@prueba', 'x', 'dueno');
         INSERT INTO conexiones (empresa_id, canal, nombre) VALUES (1, 'whatsapp', 'a')",
    )
    .await
    .unwrap();
    for (i, n) in ["999000001", "999000002", "999000003"].iter().enumerate() {
        let alias = [Alias { tipo: "telefono".into(), valor: (*n).into() }];
        conversacion_individual(&b, 1, 1, &format!("c{i}"), &alias, None).await.unwrap();
    }
    b
}

/// Lo que vale para cada conversación con el general dado.
async fn modos(b: &PgPool, general: &str) -> Vec<String> {
    sqlx::query_scalar("SELECT modo_chat(automatico, lista_id, $1) FROM conversaciones ORDER BY id").bind(general).fetch_all(b).await.unwrap()
}

#[tokio::test]
async fn el_chat_manda_sobre_el_grupo_y_el_grupo_sobre_lo_general() {
    let b = preparar("lis_orden").await;
    let dueno = quien(1, 1, Rol::Dueno);
    let ignorar = listas::guardar(&b, &dueno, None, "Familia", "ignorar").await.unwrap().unwrap();
    let responder = listas::guardar(&b, &dueno, None, " Clientes nuevos ", "responder").await.unwrap().unwrap();
    assert_eq!(listas::asignar(&b, &dueno, Some(ignorar), &[1]).await.unwrap(), Ok(1));
    assert_eq!(listas::asignar(&b, &dueno, Some(responder), &[2, 3]).await.unwrap(), Ok(2));
    // El chat 3 elige por su cuenta: apagado.
    comun::sql(&b, "UPDATE conversaciones SET automatico = false WHERE id = 3").await.unwrap();
    assert_eq!(modos(&b, "respondiendo").await, ["apagado", "respondiendo", "apagado"]);
    assert_eq!(modos(&b, "apagado").await, ["apagado", "respondiendo", "apagado"]);
    // «Solo avisar» es observar: anota qué diría y no manda nada.
    listas::guardar(&b, &dueno, Some(responder), "Clientes nuevos", "avisar").await.unwrap().unwrap();
    assert_eq!(modos(&b, "respondiendo").await, ["apagado", "observando", "apagado"]);
    // Sin grupo, vuelve a lo general; lo elegido en el chat se queda.
    assert!(listas::quitar(&b, &dueno, responder).await.unwrap());
    assert_eq!(modos(&b, "respondiendo").await, ["apagado", "respondiendo", "apagado"]);
    assert_eq!(listas::asignar(&b, &dueno, None, &[1]).await.unwrap(), Ok(1));
    assert_eq!(modos(&b, "observando").await, ["observando", "observando", "apagado"]);
    let nombres: Vec<String> = listas::listar(&b, 1).await.unwrap().into_iter().map(|l| l.nombre).collect();
    assert_eq!(nombres, ["Familia"]);
}

#[tokio::test]
async fn solo_el_dueno_arma_grupos_y_cada_negocio_ve_los_suyos() {
    let b = preparar("lis_permisos").await;
    let (dueno, vende, otra) = (quien(1, 1, Rol::Dueno), quien(1, 2, Rol::Vendedor), quien(2, 3, Rol::Dueno));
    assert!(listas::guardar(&b, &vende, None, "Mía", "responder").await.unwrap().is_err());
    let id = listas::guardar(&b, &dueno, None, "Proveedores", "ignorar").await.unwrap().unwrap();
    assert_eq!(listas::guardar(&b, &dueno, None, "proveedores", "avisar").await.unwrap(), Err("Ya hay un grupo con ese nombre"));
    assert_eq!(listas::guardar(&b, &dueno, None, "  ", "avisar").await.unwrap(), Err("Ponle un nombre de hasta 60 letras"));
    assert_eq!(listas::guardar(&b, &dueno, None, "X", "todo").await.unwrap(), Err("Ese modo no existe"));
    assert!(listas::asignar(&b, &vende, Some(id), &[1]).await.unwrap().is_err());
    // Otro negocio no ve, no cambia ni usa ese grupo.
    assert!(listas::listar(&b, 2).await.unwrap().is_empty());
    assert_eq!(listas::guardar(&b, &otra, Some(id), "Robado", "responder").await.unwrap(), Err("Ese grupo ya no existe"));
    assert_eq!(listas::asignar(&b, &otra, Some(id), &[1]).await.unwrap(), Err("Ese grupo ya no existe"));
    assert!(!listas::quitar(&b, &otra, id).await.unwrap());
    assert_eq!(listas::asignar(&b, &otra, None, &[1]).await.unwrap(), Ok(0));
}

#[tokio::test]
async fn prioridad_y_retomar_solo_en_grupos_para_retomar() {
    let b = preparar("lis_prioridad").await;
    let (dueno, vende) = (quien(1, 1, Rol::Dueno), quien(1, 2, Rol::Vendedor));
    assert!(listas::prioridad(&b, &vende, 1, Some(1)).await.unwrap());
    assert!(!listas::prioridad(&b, &dueno, 1, Some(4)).await.unwrap());
    let p: Option<i16> = sqlx::query_scalar("SELECT prioridad FROM conversaciones WHERE id = 1").fetch_one(&b).await.unwrap();
    assert_eq!(p, Some(1));
    assert!(listas::prioridad(&b, &dueno, 1, None).await.unwrap());

    let avisar = listas::guardar(&b, &dueno, None, "Avisar", "avisar").await.unwrap().unwrap();
    assert!(listas::dormidos(&b, 1, avisar, 7).await.unwrap().is_err());
    let retomar = listas::guardar(&b, &dueno, None, "Retomar", "retomar").await.unwrap().unwrap();
    listas::asignar(&b, &dueno, Some(retomar), &[1, 2, 3]).await.unwrap().unwrap();
    comun::sql(
        &b,
        "UPDATE conversaciones SET ultimo_mensaje_en = now() - interval '10 days';
         UPDATE conversaciones SET ultimo_mensaje_en = now() WHERE id = 2;
         UPDATE contactos SET etapa = 'vendido' WHERE id = (SELECT contacto_id FROM conversaciones WHERE id = 3)",
    )
    .await
    .unwrap();
    // Solo el 1: el 2 escribió hoy y el 3 ya compró.
    assert_eq!(listas::dormidos(&b, 1, retomar, 7).await.unwrap(), Ok(vec![(1, vec![1])]));
    let l = listas::listar(&b, 1).await.unwrap().into_iter().find(|l| l.id == retomar).unwrap();
    assert_eq!((l.miembros, l.dormidos), (3, 2));
}
