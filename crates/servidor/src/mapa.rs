//! El punto del negocio en el mapa. Va con la dirección escrita, como lo haría una persona. Es un dato del dueño (la frase
//! «mapa»): sin él solo va la dirección.

use orbita_datos::envios::Archivo;
use orbita_datos::punto::{MIME, Punto};
use orbita_datos::sqlx::{self, PgPool};
use orbita_datos::flujos;

use crate::{Carpetas, frases, pdf};

/// Listo para la cola. `None`: el dueño no lo ha puesto.
pub(crate) async fn archivo(base: &PgPool, c: &Carpetas, empresa: i64, conversacion: i64) -> sqlx::Result<Option<Archivo>> {
    let suyas = orbita_datos::frases::listar(base, empresa).await?;
    let (Some(carpeta), Some(p)) = (&c.archivos, Punto::leer(frases::de("mapa", &suyas))) else { return Ok(None) };
    let (negocio, _) = flujos::quienes(base, empresa).await?;
    let (asesor, cuenta) = flujos::asesor(base, conversacion).await?.unwrap_or_default();
    let direccion = frases::de("direccion", &suyas).split("\n---").next().unwrap_or_default();
    let (nombre, direccion) = etiqueta(&negocio, &asesor, cuenta.as_deref(), direccion);
    let b = Punto { nombre, direccion, ..p }.escribir().into_bytes();
    match pdf::guardar(carpeta, &b) {
        Ok((ruta, sha256)) => Ok(Some(Archivo { ruta, mime: MIME, nombre: "Ubicación".into(), bytes: b.len() as i64, sha256, medida: None })),
        Err(e) => {
            eprintln!("mapa: no se pudo guardar el punto: {e}");
            Ok(None)
        }
    }
}

/// En el mapa se ve una línea resaltada, que se corta hacia las 30 letras, y debajo dos más chicas que caben enteras. Arriba va a
/// quién llamar («Ana Pérez - 0990000001») y abajo, el negocio y la dirección: así el contacto se lee completo aunque lo reenvíen.
fn etiqueta(negocio: &str, asesor: &str, cuenta: Option<&str>, direccion: &str) -> (String, String) {
    const CABEN: usize = 30;
    let numero: String = cuenta.unwrap_or_default().chars().take_while(char::is_ascii_digit).collect();
    // En Ecuador se marca con el cero; de otro país, con su código.
    let numero = match numero.strip_prefix("593") {
        Some(n) if n.len() == 9 => format!("0{n}"),
        _ if numero.len() >= 8 => format!("+{numero}"),
        _ => String::new(),
    };
    let unir = |v: &[&str]| v.iter().map(|t| t.trim()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" - ");
    let largo = |t: &str| t.chars().count();
    // Con un nombre largo va solo el de pila: el número tiene que verse.
    let pila = asesor.split_whitespace().next().unwrap_or_default();
    let arriba = [asesor, pila].into_iter().map(|a| unir(&[a, &numero])).find(|t| largo(t) <= CABEN).unwrap_or(numero);
    // «Estamos en la Avenida…» se dice; en la etiqueta va la dirección sola.
    let d = direccion.trim().trim_end_matches('.');
    let d = ["Estamos en la ", "Estamos en el ", "Estamos en "].iter().find_map(|p| d.strip_prefix(p)).unwrap_or(d);
    if arriba.is_empty() { (negocio.trim().to_owned(), d.to_owned()) } else { (arriba, unir(&[negocio, d])) }
}

#[cfg(test)]
#[test]
fn la_etiqueta_lleva_a_quien_llamar_y_cabe_entera() {
    let e = |n: &str, c| etiqueta("Autos", n, c, "Estamos en la Calle Inventada y Otra Calle.");
    let abajo = "Autos - Calle Inventada y Otra Calle".to_owned();
    assert_eq!(e("Ana Pérez", Some("593990000001")), ("Ana Pérez - 0990000001".into(), abajo.clone()));
    assert_eq!(e("Maximiliano Alejandro Pérez", Some("593990000001")), ("Maximiliano - 0990000001".into(), abajo.clone()));
    assert_eq!(e("", Some("51990000001:3")), ("+51990000001".into(), abajo));
    assert_eq!(e("", None), ("Autos".into(), "Calle Inventada y Otra Calle".into()));
}

/// Lo pone justo detrás de la dirección, si esta respuesta la dice.
pub(crate) fn acompanar(piezas: &mut Vec<(String, Option<Archivo>)>, direccion: &str, mapa: Archivo) {
    let pelada = |t: &str| t.trim().trim_end_matches('.').to_lowercase();
    let ultima = direccion.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or_default();
    if let Some(n) = piezas.iter().position(|p| p.1.is_none() && !ultima.is_empty() && pelada(&p.0).contains(&pelada(ultima))) {
        piezas.insert(n + 1, (String::new(), Some(mapa)));
    }
}
