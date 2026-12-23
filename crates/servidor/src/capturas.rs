//! De una captura de Messenger a una conversación por empezar: el dueño la sube y Órbita saca el nombre, el teléfono, el carro y qué
//! pidió (dueño, 22-dic: «con una captura basta»). La imagen se lee en esta PC y no se guarda.

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use orbita_datos::sesiones::Rol;
use orbita_datos::sqlx;
use orbita_intenciones::modelos;
use serde_json::{Value, json};

use crate::{Estado, Fallo, Yo, apertura, catalogo, flujos as motor, perfiles};

/// Los teléfonos de este negocio, con diez cifras: salen en todas las capturas y no son del cliente.
async fn nuestros(e: &Estado, empresa: i64) -> Result<Vec<String>, Fallo> {
    let v: Vec<Option<String>> = sqlx::query_scalar("SELECT cuenta FROM conexiones WHERE empresa_id = $1").bind(empresa).fetch_all(&e.0.base).await?;
    Ok(v.into_iter().flatten().flat_map(|c| orbita_vista::telefonos(c.split([':', '@']).next().unwrap_or_default())).collect())
}

/// Lo que se le pasa al que arma el primer mensaje: de dónde viene, por cuál y lo que escribió, entre comillas.
fn nota(c: &orbita_vista::Captura) -> String {
    let anuncio = c.anuncio.as_deref().filter(|a| modelos::modelo(a).is_some());
    let dijo: Vec<String> = c.dijo.iter().map(|d| format!("«{}»", d.replace(['«', '»'], ""))).collect();
    // De lo que se le contestó allá, lo que cambia el mensaje: «sí me llegaron más carritos».
    let dijimos = c.dijimos.iter().rev().find(|t| apertura::llegaron(t)).map(|t| format!("le dijiste «{}»", t.replace(['«', '»'], "")));
    let escribio = if dijo.is_empty() { "escribió preguntando".to_owned() } else { format!("escribió {}", dijo.join(" ")) };
    [c.origen.map(str::to_owned), anuncio.map(str::to_owned), Some(escribio), dijimos].into_iter().flatten().collect::<Vec<_>>().join(", ")
}

pub(crate) async fn leer(State(e): State<Estado>, yo: Yo, imagen: Bytes) -> Result<Json<Value>, Fallo> {
    if yo.persona.rol != Rol::Dueno {
        return Err(Fallo::NoExiste);
    }
    if imagen.is_empty() {
        return Err(Fallo::Invalido("La imagen está vacía"));
    }
    let empresa = yo.persona.empresa;
    let suyos = nuestros(&e, empresa).await?;
    // Leer ocupa el procesador un momento: aparte, para no frenar lo demás.
    let c = tokio::task::spawn_blocking(move || orbita_vista::leer(&imagen).map(|r| orbita_vista::interpretar(&r, &suyos))).await.map_err(|_| Fallo::Invalido("No se pudo leer la imagen"))?;
    let Ok(c) = c else { return Err(Fallo::Invalido("Esa imagen no se pudo leer. Prueba con la captura original")) };
    let v = motor::negocio(&e.0.base, empresa).await?.vehiculos;
    let dijo: Vec<&str> = c.dijo.iter().rev().map(String::as_str).chain(c.anuncio.as_deref()).collect();
    let suyo = catalogo::que_le_interesa(&dijo, None, &v);
    // «AC» no es un nombre: mejor no llamarlo así.
    let nombre = c.nombre.as_deref().filter(|n| perfiles::leer(n).is_some() || (n.chars().count() > 3 && n.chars().any(|c| c.is_lowercase())));
    Ok(Json(json!({
        "telefono": c.telefono, "otros": c.otros, "nombre": nombre, "contexto": nota(&c), "dijo": c.dijo,
        "vehiculos": suyo.iter().map(|x| catalogo::corto(x.0)).collect::<Vec<_>>(),
        "falta": c.telefono.is_none().then_some("No encontré su teléfono en la captura"),
    })))
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn la_nota_lleva_lo_que_escribio_entre_comillas() {
        let c = orbita_vista::Captura { origen: Some("por Marketplace"), anuncio: Some("VENDO HERMOSO SUZUKI FORSA 1995".into()), dijo: vec!["Hola".into(), "Donde esta uvicacion".into()], ..Default::default() };
        assert_eq!(super::nota(&c), "por Marketplace, VENDO HERMOSO SUZUKI FORSA 1995, escribió «Hola» «Donde esta uvicacion»");
        let c = orbita_vista::Captura { origen: Some("por Facebook"), anuncio: Some("FERIA DE VEHÍCULOS AL NORTE".into()), ..Default::default() };
        assert_eq!(super::nota(&c), "por Facebook, escribió preguntando", "una feria no dice cuál quiere");
        let c = orbita_vista::Captura { dijimos: vec!["Si me llegaron más carritos".into(), "Deme su número".into()], ..c };
        assert_eq!(super::nota(&c), "por Facebook, escribió preguntando, le dijiste «Si me llegaron más carritos»");
    }
}
