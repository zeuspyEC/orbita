//! Los PDF que se mandan por WhatsApp: el catálogo general y la ficha de un vehículo. Los arma AutoPublicador con su
//! propio diseño (portada, índice y fichas; el general solo con carros y sin la hoja de fotos) y los sube a su servidor;
//! Órbita nunca dibuja uno (pedido del dueño, 21-dic). Se piden al catálogo conectado al momento de mandarlos, así salen
//! siempre los vigentes. Mientras AutoPublicador rehace el general, sirve el anterior si no promete nada que ya no sea.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use orbita_datos::catalogo::{self as vehiculos, Vehiculo};
use orbita_datos::envios::Archivo;
use orbita_datos::sqlx::PgPool;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{Carpetas, catalogo, red};

/// El general lleva todas las fotos principales: puede pesar.
const MAXIMO: u64 = 64 * 1024 * 1024;
/// Sale del teléfono del negocio, por su conexión.
const PLAZO: Duration = Duration::from_secs(240);
const LISTA: u64 = 1024 * 1024;

/// El catálogo general de AutoPublicador.
pub async fn general(base: &PgPool, c: &Carpetas, empresa: i64) -> Result<Archivo, String> {
    let r = traer(base, c, empresa, None, "Catalogo de vehiculos.pdf".into()).await;
    FALTA.store(r.is_err(), Ordering::Relaxed);
    r
}

/// La ficha de un vehículo, como sale en el catálogo de AutoPublicador.
pub async fn de_uno(base: &PgPool, c: &Carpetas, empresa: i64, v: &Vehiculo) -> Result<Archivo, String> {
    let placa = v.externo.as_deref().ok_or("Ese vehículo no viene de AutoPublicador")?;
    let nombre = format!("Ficha {}{}.pdf", v.nombre, v.anio.map(|a| format!(" {a}")).unwrap_or_default());
    traer(base, c, empresa, Some(placa), nombre).await
}

/// La dirección del PDF en lo que contestó `/catalogo/pdfs`: el general o la ficha de esa placa. Solo rutas del mismo servidor.
fn direccion_en(j: &Value, placa: Option<&str>) -> Option<String> {
    let x = match placa {
        None => j.get("general")?,
        Some(p) => j.get("fichas")?.get(p)?,
    };
    x.get("url")?.as_str().filter(|u| catalogo::ruta_valida(u)).map(str::to_owned)
}

/// Lo que ofrecía el general cuando se armó: cada placa a la venta, con su precio. Se guarda junto a su copia.
type Ofrecia = HashMap<String, Option<i64>>;

/// Los carros a la venta ahora. Las motos no salen en el general.
fn ofrece(lista: &[Vehiculo]) -> Ofrecia {
    lista.iter().filter(|v| !v.moto && v.estado == "disponible").filter_map(|v| Some((v.externo.clone()?, v.precio))).collect()
}

/// ¿Se puede mandar el general anterior? No, si enseña un carro que ya no se vende o que ahora cuesta más. Los nuevos no
/// salen en él y una rebaja es una buena noticia. `cambios` son las placas que AutoPublicador dice que cambiaron, y `no_sale`, las que
/// seguro no están en él. `antes` falta si venció antes de que se pudiera anotar qué ofrecía.
fn todavia_sirve(cambios: &[&str], antes: Option<&Ofrecia>, ahora: &Ofrecia, no_sale: impl Fn(&str) -> bool) -> bool {
    cambios.iter().filter(|p| !no_sale(p)).all(|p| match antes.map(|a| a.get(*p)) {
        // Sin saber qué decía de ese, no se manda: podría llevar un precio viejo.
        None => false,
        Some(None) => true,
        Some(Some(antes)) => match (antes, ahora.get(*p)) {
            (_, None) | (Some(_), Some(None)) => false,
            (None, Some(_)) => true,
            (Some(a), Some(Some(b))) => b <= a,
        },
    })
}

/// Las que no pueden estar en un general hecho en `hecho`: las motos, y las que se agregaron después (24-dic: una moto recién subida dejó
/// al negocio sin catálogo, que se había armado dos minutos antes).
fn no_salen(lista: &[Vehiculo], agregado: &HashMap<String, String>, hecho: Option<&str>) -> HashSet<String> {
    let despues = |p: &String| agregado.get(p).zip(hecho).is_some_and(|(a, h)| a.len() == h.len() && a.ends_with('Z') && a.as_str() > h);
    lista.iter().filter_map(|v| v.externo.clone().map(|p| (p, v.moto))).filter(|(p, moto)| *moto || despues(p)).map(|x| x.0).collect()
}

/// La última vez que se buscó el catálogo general, no estaba. Se le dice al dueño: es lo que más piden.
pub(crate) static FALTA: AtomicBool = AtomicBool::new(false);

async fn traer(base: &PgPool, c: &Carpetas, empresa: i64, placa: Option<&str>, nombre: String) -> Result<Archivo, String> {
    let f = vehiculos::fuente(base, empresa).await.map_err(|e| e.to_string())?.ok_or("No hay un catálogo conectado")?;
    let clave = catalogo::clave_de(c, empresa)?;
    let carpeta = c.archivos.clone().ok_or("Falta la carpeta de archivos")?;
    let placa = placa.map(str::to_owned);
    tokio::task::spawn_blocking(move || {
        let anunciados = || -> Result<Value, String> {
            let r = red::leer(&format!("{}/catalogo/pdfs?anterior=1", f.direccion), Some(("X-Clave", &clave)), LISTA)?;
            if r.codigo != 200 {
                return Err(format!("AutoPublicador no dio sus PDF (error {})", r.codigo));
            }
            serde_json::from_slice(&r.cuerpo).map_err(|_| "AutoPublicador contestó algo que no se entiende".into())
        };
        let vigente = |j: &Value| j.pointer("/general/vigente").and_then(Value::as_bool).unwrap_or(true);
        let j = anunciados()?;
        let url = direccion_en(&j, placa.as_deref()).ok_or(match placa {
            None => "AutoPublicador todavía no tiene el catálogo en PDF al día: lo arma solo al abrir la app",
            Some(_) => "AutoPublicador todavía no tiene la ficha en PDF de ese vehículo",
        })?;
        // La dirección lleva el resumen de su contenido: si ya se trajo, es el mismo archivo.
        let copia = carpeta.join("catalogo").join(url.rsplit('/').next().unwrap_or("pdf"));
        let precios = copia.with_extension("precios");
        if placa.is_none() && !vigente(&j) {
            let cambios: Option<Vec<&str>> = j.pointer("/general/cambios").and_then(Value::as_array).and_then(|v| v.iter().map(Value::as_str).collect());
            let antes: Option<Ofrecia> = std::fs::read(&precios).ok().and_then(|b| serde_json::from_slice(&b).ok());
            let sirve = match cambios {
                Some(c) => {
                    let (lista, agregado) = catalogo::ahora_mismo(&f.direccion, &clave)?;
                    let fuera = no_salen(&lista, &agregado, j.pointer("/general/hecho").and_then(Value::as_str));
                    todavia_sirve(&c, antes.as_ref(), &ofrece(&lista), |p| fuera.contains(p))
                }
                None => false,
            };
            if !sirve {
                return Err("El catálogo en PDF tiene precios o vehículos que ya cambiaron: AutoPublicador lo rehace al abrir la app".into());
            }
        }
        let datos = match std::fs::read(&copia) {
            Ok(b) if b.starts_with(b"%PDF-") => b,
            _ => {
                let r = red::leer_en(&format!("{}{url}", f.direccion), None, MAXIMO, PLAZO)?;
                if r.codigo != 200 || !r.cuerpo.starts_with(b"%PDF-") {
                    return Err("No se pudo traer el PDF de AutoPublicador".into());
                }
                std::fs::create_dir_all(carpeta.join("catalogo")).map_err(|e| e.to_string())?;
                std::fs::write(&copia, &r.cuerpo).map_err(|e| e.to_string())?;
                r.cuerpo
            }
        };
        if placa.is_none() && vigente(&j) && !precios.is_file() {
            // Se anota lo que ofrece. Si al terminar de leer sigue siendo el vigente, esos son sus precios. Que falle no
            // impide mandarlo: solo no servirá cuando deje de ser el vigente.
            let anotado = catalogo::ahora_mismo(&f.direccion, &clave).and_then(|(lista, _)| {
                let otra = anunciados()?;
                if vigente(&otra) && direccion_en(&otra, None).as_deref() == Some(&*url) {
                    let b = serde_json::to_vec(&ofrece(&lista)).map_err(|e| e.to_string())?;
                    let parcial = precios.with_extension("parcial");
                    std::fs::write(&parcial, b).and_then(|()| std::fs::rename(parcial, &precios)).map_err(|e| e.to_string())?;
                }
                Ok(())
            });
            if let Err(m) = anotado {
                eprintln!("precios del catálogo en PDF: {m}");
            }
        }
        let (ruta, sha256) = guardar(&carpeta, &datos).map_err(|e| e.to_string())?;
        Ok(Archivo { ruta, mime: "application/pdf", nombre, bytes: datos.len() as i64, sha256, medida: None })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Con su huella por nombre, como los adjuntos que llegan.
pub fn guardar(carpeta: &Path, datos: &[u8]) -> std::io::Result<(String, Vec<u8>)> {
    let huella = Sha256::digest(datos).to_vec();
    let nombre: String = huella.iter().map(|b| format!("{b:02x}")).collect();
    let ruta = format!("{}/{nombre}", &nombre[..2]);
    if !carpeta.join(&ruta).metadata().is_ok_and(|m| m.len() == datos.len() as u64) {
        std::fs::create_dir_all(carpeta.join(&nombre[..2]))?;
        // Con nombre propio: dos tareas pueden guardar lo mismo a la vez.
        static VEZ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let vez = VEZ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let parcial = carpeta.join(format!("{ruta}.{}-{vez}.parcial", std::process::id()));
        std::fs::write(&parcial, datos)?;
        if let Err(e) = std::fs::rename(&parcial, carpeta.join(&ruta)) {
            let _ = std::fs::remove_file(&parcial);
            // La otra llegó primero y es el mismo contenido.
            if !carpeta.join(&ruta).metadata().is_ok_and(|m| m.len() == datos.len() as u64) {
                return Err(e);
            }
        }
    }
    Ok((ruta, huella))
}

/// Ancho, alto y colores de un JPEG. `None` si no lo es o no se puede poner en un PDF.
pub fn medida(b: &[u8]) -> Option<(u32, u32, u8)> {
    if b.get(..2)? != [0xff, 0xd8] {
        return None;
    }
    let mut i = 2;
    loop {
        while *b.get(i)? != 0xff {
            i += 1;
        }
        while *b.get(i)? == 0xff {
            i += 1;
        }
        let m = b[i];
        let largo = usize::from(u16::from_be_bytes([*b.get(i + 1)?, *b.get(i + 2)?]));
        if matches!(m, 0xc0..=0xcf) && !matches!(m, 0xc4 | 0xc8 | 0xcc) {
            let n = |k: usize| Some(u32::from(u16::from_be_bytes([*b.get(i + k)?, *b.get(i + k + 1)?])));
            let colores = *b.get(i + 8)?;
            let (alto, ancho) = (n(4)?, n(6)?);
            return (ancho > 0 && alto > 0 && matches!(colores, 1 | 3)).then_some((ancho, alto, colores));
        }
        if matches!(m, 0xd9 | 0xda) || largo < 2 {
            return None;
        }
        i += 1 + largo;
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Cabecera de un JPEG de 400 × 300 con un segmento antes.
    const JPEG: [u8; 22] =
        [0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 2, 0xff, 0xc2, 0, 17, 8, 1, 44, 1, 144, 3, 0, 0, 0xff, 0xd9];

    #[test]
    fn mide_un_jpeg_y_rechaza_lo_demas() {
        assert_eq!(medida(&JPEG), Some((400, 300, 3)));
        for corte in 0..18 {
            assert_eq!(medida(&JPEG[..corte]), None, "{corte}");
        }
        assert_eq!(medida(b"\x89PNG"), None);
        assert_eq!(medida(&[0xff, 0xd8, 0xff, 0xe0, 0, 0, 0, 0, 0, 0]), None, "un largo de cero no lo deja dando vueltas");
    }

    #[test]
    fn de_la_lista_toma_solo_una_direccion_del_mismo_catalogo() {
        let j = serde_json::json!({ "general": { "url": "/catalogo/pdf-0123456789ab.pdf" }, "fichas": { "PBA1234": { "url": "/fotos/PBA1234/ficha-0123456789ab.pdf" }, "X": { "url": "https://otro/x.pdf" } } });
        assert_eq!(direccion_en(&j, None).as_deref(), Some("/catalogo/pdf-0123456789ab.pdf"));
        assert_eq!(direccion_en(&j, Some("PBA1234")).as_deref(), Some("/fotos/PBA1234/ficha-0123456789ab.pdf"));
        assert_eq!(direccion_en(&j, Some("X")), None, "nunca fuera del catálogo conectado");
        assert_eq!(direccion_en(&j, Some("PBB9999")), None);
        assert_eq!(direccion_en(&serde_json::json!({ "general": null, "fichas": {} }), None), None);
    }

    #[test]
    fn el_general_anterior_sirve_si_no_promete_lo_que_ya_no_es() {
        let o = |v: &[(&str, Option<i64>)]| v.iter().map(|(p, n)| ((*p).to_owned(), *n)).collect::<Ofrecia>();
        let antes = o(&[("A", Some(9000)), ("B", Some(5000)), ("C", None)]);
        let sirve = |cambios: &[&str], ahora: &[(&str, Option<i64>)]| todavia_sirve(cambios, Some(&antes), &o(ahora), |_| false);
        assert!(sirve(&["A"], &[("A", Some(8500)), ("B", Some(5000))]), "una rebaja");
        assert!(sirve(&["N"], &[("A", Some(9000)), ("N", Some(1))]), "uno nuevo");
        assert!(sirve(&["M"], &[("A", Some(9000))]), "una moto o uno que no salía");
        assert!(sirve(&["C"], &[("C", Some(7000))]), "no decía precio");
        assert!(sirve(&[], &[]));
        assert!(!sirve(&["A"], &[("A", Some(9001))]), "subió");
        assert!(!sirve(&["A"], &[("A", None)]), "ya no se sabe cuánto cuesta");
        assert!(!sirve(&["A", "B"], &[("A", Some(8500))]), "B se vendió, se reservó o se quitó");
    }

    /// 24-dic: el general se armó, dos minutos después se subió una moto y ningún cliente podía recibirlo.
    #[test]
    fn una_moto_o_uno_recien_subido_no_dejan_sin_catalogo() {
        let v = |p: &str, moto| Vehiculo { externo: Some(p.into()), moto, estado: "disponible".into(), precio: Some(5000), ..Default::default() };
        let lista = [v("MOTO", true), v("NUEVO", false), v("VIEJO", false)];
        let agregado: HashMap<String, String> = [("MOTO", "2026-12-01T10:00:00.000Z"), ("NUEVO", "2026-12-24T12:22:35.622Z"), ("VIEJO", "2026-12-20T09:00:00.000Z")].iter().map(|(a, b)| ((*a).into(), (*b).into())).collect();
        let fuera = |hecho| no_salen(&lista, &agregado, hecho);
        let sirve = |cambios: &[&str], hecho| { let f = fuera(hecho); todavia_sirve(cambios, None, &ofrece(&lista), |p| f.contains(p)) };
        let hecho = Some("2026-12-24T12:20:17.262Z");
        assert!(sirve(&["MOTO"], hecho) && sirve(&["MOTO", "NUEVO"], hecho), "no salen en él");
        assert!(!sirve(&["VIEJO"], hecho) && !sirve(&["MOTO", "VIEJO"], hecho), "ese sí salía y no se sabe con qué precio");
        assert!(!sirve(&["OTRO"], hecho), "uno que se quitó");
        assert!(sirve(&["MOTO"], None) && !sirve(&["NUEVO"], None), "sin la hora, solo las motos");
        assert!(!sirve(&["NUEVO"], Some("ayer")), "una hora que no se entiende no cuenta");
    }
}
