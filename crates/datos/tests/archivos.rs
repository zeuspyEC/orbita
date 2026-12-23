//! Qué archivo se baja, cuándo y quién puede verlo: `bash pruebas.sh`. Solo datos inventados.

mod comun;

use orbita_datos::archivos::{self, Adjunto, Falla};
use orbita_datos::mensajes::{self, Identidad, Nuevo, Origen};
use orbita_datos::sesiones::{Persona, Rol};
use orbita_datos::sqlx::PgPool;

fn adjunto(bytes: i64) -> Adjunto {
    Adjunto {
        mime: Some("image/jpeg".into()),
        nombre: Some("a\0b.jpg".into()),
        bytes: Some(bytes),
        sha256: vec![1; 32],
        ruta_canal: "/v/inventada".into(),
        clave: vec![2; 32],
        huella_canal: vec![3; 32],
        medida: Some((800, 600)),
    }
}

/// Tres mensajes: una imagen de hoy, un video de hoy y una imagen de hace 60 días.
async fn preparar(nombre: &str) -> (PgPool, Persona) {
    let b = comun::base(nombre).await;
    comun::sql(
        &b,
        "INSERT INTO empresas (nombre) VALUES ('A'), ('B');
         INSERT INTO usuarios (empresa_id, nombre, correo, clave_hash, rol) VALUES
           (1, 'Dueño', 'a@prueba', 'x', 'dueno'), (1, 'Vende', 'v@prueba', 'x', 'vendedor'), (2, 'Otra', 'b@prueba', 'x', 'dueno');
         INSERT INTO conexiones (empresa_id, canal, nombre) VALUES (1, 'whatsapp', 'a');
         INSERT INTO conversaciones (empresa_id, conexion_id, id_externo, tipo, responsable_id) VALUES (1, 1, 'x@lid', 'individual', 1)",
    )
    .await
    .unwrap();
    let ahora = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64;
    let m = |id: &str, tipo: &str, dias: i64| Nuevo {
        identidad: Identidad::Externa(id.into()),
        autor: String::new(),
        propio: false,
        tipo: tipo.into(),
        texto: None,
        enviado_en: Some(ahora - dias * 86400),
    };
    let lote = [m("I", "imagen", 0), m("V", "video", 0), m("A", "imagen", 60)];
    mensajes::guardar(&b, 1, 1, Origen::EnVivo, &lote).await.unwrap();
    let con: Vec<_> = lote.iter().map(|n| (n, adjunto(1000))).collect();
    archivos::anotar(&b, 1, 1, &con).await.unwrap();
    archivos::anotar(&b, 1, 1, &con).await.unwrap();
    (b, Persona { empresa: 1, usuario: 1, rol: Rol::Dueno, nombre: "D".into() })
}

async fn toca(b: &PgPool) -> Option<String> {
    match archivos::siguiente(b, 1, true).await.unwrap() {
        Some(p) => Some(p.mensaje),
        None => archivos::siguiente(b, 1, false).await.unwrap().map(|p| p.mensaje),
    }
}

#[tokio::test]
async fn solo_baja_lo_reciente_y_ligero_y_lo_demas_si_se_pide() {
    let (b, p) = preparar("arch_orden").await;
    let ya = "UPDATE archivos SET proximo_en = now()";
    let i = archivos::siguiente(&b, 1, false).await.unwrap().unwrap();
    assert_eq!((i.mensaje.as_str(), i.pedido), ("I", false));
    archivos::listo(&b, i.id, "01/01", 900).await.unwrap();
    assert_eq!(toca(&b).await, None, "ni el video ni lo antiguo bajan solos");

    assert!(archivos::pedir(&b, &p, 3).await.unwrap());
    assert!(archivos::siguiente(&b, 1, false).await.unwrap().is_none());
    let a = archivos::siguiente(&b, 1, true).await.unwrap().unwrap();
    assert!(a.mensaje == "A" && a.pedido);
    archivos::fallo(&b, a.id, Falla::Pasajera).await.unwrap();
    assert_eq!(toca(&b).await, None, "tras un corte espera");
    comun::sql(&b, ya).await.unwrap();
    assert_eq!(toca(&b).await.as_deref(), Some("A"), "y sigue pedido");
    archivos::fallo(&b, a.id, Falla::Caducado).await.unwrap();
    comun::sql(&b, ya).await.unwrap();
    assert_eq!(toca(&b).await, None, "caducado no se repite solo");
    archivos::pedir(&b, &p, 3).await.unwrap();
    assert_eq!(toca(&b).await.as_deref(), Some("A"), "pero sí si alguien insiste");
    archivos::fallo(&b, a.id, Falla::Perdido).await.unwrap();
    comun::sql(&b, ya).await.unwrap();
    assert_eq!(toca(&b).await, None);

    // Uno que no para de fallar no se repite sin fin.
    archivos::pedir(&b, &p, 2).await.unwrap();
    for _ in 0..5 {
        let v = archivos::siguiente(&b, 1, true).await.unwrap().unwrap();
        assert_eq!(v.mensaje, "V");
        archivos::fallo(&b, v.id, Falla::Pasajera).await.unwrap();
        comun::sql(&b, ya).await.unwrap();
    }
    assert_eq!(toca(&b).await, None);
}

#[tokio::test]
async fn solo_lo_ve_quien_ve_la_conversacion() {
    let (b, p) = preparar("arch_permisos").await;
    let g = archivos::ver(&b, &p, 1).await.unwrap().unwrap();
    assert_eq!((g.nombre.as_deref(), g.ruta), (Some("ab.jpg"), None));
    for q in [
        Persona { empresa: 1, usuario: 2, rol: Rol::Vendedor, nombre: "V".into() },
        Persona { empresa: 2, usuario: 3, rol: Rol::Dueno, nombre: "O".into() },
    ] {
        assert_eq!(archivos::ver(&b, &q, 1).await.unwrap(), None);
        assert!(!archivos::pedir(&b, &q, 1).await.unwrap());
    }
    let i = archivos::siguiente(&b, 1, false).await.unwrap().unwrap();
    archivos::listo(&b, i.id, "01/01", 900).await.unwrap();
    assert!(archivos::ver(&b, &p, 1).await.unwrap().unwrap().ruta.is_some());
    archivos::falta(&b, 1).await.unwrap();
    assert_eq!(archivos::ver(&b, &p, 1).await.unwrap().unwrap().ruta, None);
    comun::sql(&b, "UPDATE mensajes SET eliminado_en = now() WHERE id = 1").await.unwrap();
    assert_eq!(archivos::ver(&b, &p, 1).await.unwrap(), None, "lo eliminado no se muestra");
    assert_eq!(toca(&b).await, None, "ni se baja");
}

#[tokio::test]
async fn lo_que_whatsapp_borro_se_le_pide_al_telefono_de_uno_en_uno() {
    let (b, p) = preparar("arch_caducado").await;
    let ya = "UPDATE archivos SET proximo_en = now()";
    // Las dos imágenes caducaron. El video no: nunca se intentó.
    let i = archivos::siguiente(&b, 1, false).await.unwrap().unwrap();
    assert_eq!(i.mensaje, "I");
    archivos::fallo(&b, i.id, Falla::Caducado).await.unwrap();
    comun::sql(&b, ya).await.unwrap();
    comun::sql(&b, "UPDATE archivos SET motivo = 'WhatsApp ya no lo guarda', proximo_en = now() WHERE mensaje_id = 3").await.unwrap();
    assert_eq!(toca(&b).await, None, "solo, nada");
    assert!(archivos::pedir_caducado(&b, 1).await.unwrap());
    assert!(!archivos::pedir_caducado(&b, 1).await.unwrap(), "de uno en uno");
    let x = archivos::siguiente(&b, 1, true).await.unwrap().unwrap();
    assert!(x.pedido && x.mensaje == "I", "lo más nuevo primero: {}", x.mensaje);
    // El teléfono no contesta: queda para más tarde y no se repite enseguida.
    archivos::fallo(&b, x.id, Falla::SinTelefono).await.unwrap();
    assert!(archivos::pedir_caducado(&b, 1).await.unwrap(), "le toca al otro");
    let y = archivos::siguiente(&b, 1, true).await.unwrap().unwrap();
    assert_eq!(y.mensaje, "A");
    archivos::listo(&b, y.id, "02/02", 900).await.unwrap();
    assert!(!archivos::pedir_caducado(&b, 1).await.unwrap(), "el que falló espera su turno");
    // Si alguien pide uno, va primero y el automático espera.
    comun::sql(&b, ya).await.unwrap();
    archivos::pedir(&b, &p, 2).await.unwrap();
    assert!(!archivos::pedir_caducado(&b, 1).await.unwrap());
}
