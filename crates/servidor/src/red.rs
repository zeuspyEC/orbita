//! Pedidos a servicios de fuera. Bloquean: se llaman desde `spawn_blocking`.

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use sha2::{Digest, Sha256};

// El otro proveedor exige más herramientas para compilar. Es el mismo que ya usa la conexión con WhatsApp.
#[allow(deprecated)]
static AGENTE: LazyLock<ureq::Agent> = LazyLock::new(|| {
    let cifrado = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .tls_config(cifrado)
        // El código se mira aquí, y una redirección podría llevarse la clave a otro sitio.
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .into()
});

pub struct Respuesta {
    pub codigo: u16,
    pub cuerpo: Vec<u8>,
}

/// Lee `url` entera, hasta `maximo` bytes.
pub fn leer(url: &str, cabecera: Option<(&str, &str)>, maximo: u64) -> Result<Respuesta, String> {
    leer_en(url, cabecera, maximo, Duration::from_secs(30))
}

/// Como [`leer`], con otro plazo: un archivo de varios megas que sale de un teléfono no llega en medio minuto.
pub fn leer_en(url: &str, cabecera: Option<(&str, &str)>, maximo: u64, plazo: Duration) -> Result<Respuesta, String> {
    let mut p = AGENTE.get(url).config().timeout_global(Some(plazo)).build();
    if let Some((k, v)) = cabecera {
        p = p.header(k, v);
    }
    // El error no lleva la dirección: puede tener datos que no deben quedar en un registro.
    let mut r = p.call().map_err(|e| match e {
        ureq::Error::Timeout(_) => "Tardó demasiado en contestar",
        ureq::Error::HostNotFound => "No se encuentra esa dirección",
        ureq::Error::Tls(_) | ureq::Error::Rustls(_) => "Su certificado de seguridad no es válido",
        _ => "No se pudo conectar",
    })?;
    let cuerpo =
        r.body_mut().with_config().limit(maximo).read_to_vec().map_err(|_| "La respuesta llegó incompleta o es demasiado grande")?;
    Ok(Respuesta { codigo: r.status().as_u16(), cuerpo })
}

/// Cambia algo en un servicio de fuera: manda `cuerpo` y devuelve lo que contesta.
pub fn poner(url: &str, cabeceras: &[(&str, &str)], cuerpo: &serde_json::Value, maximo: u64) -> Result<Respuesta, String> {
    let mut p = AGENTE.put(url).config().timeout_global(Some(Duration::from_secs(30))).build().header("Content-Type", "application/json");
    for (k, v) in cabeceras {
        p = p.header(*k, *v);
    }
    let mut r = p.send(cuerpo.to_string()).map_err(|_| "No se pudo conectar")?;
    let cuerpo = r.body_mut().with_config().limit(maximo).read_to_vec().map_err(|_| "La respuesta llegó incompleta")?;
    Ok(Respuesta { codigo: r.status().as_u16(), cuerpo })
}

/// Para archivos grandes: siguen a otra dirección si se lo piden, y solo se rinden si deja de llegar nada.
#[allow(deprecated)]
static LARGO: LazyLock<ureq::Agent> = LazyLock::new(|| {
    let cifrado = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .tls_config(cifrado)
        .http_status_as_error(false)
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .build()
        .into()
});

/// Baja un archivo público, siguiendo donde se quedó. Solo aparece con su nombre si su huella es la esperada.
pub fn bajar(url: &str, destino: &Path, bytes: u64, sha256: &str, mut va: impl FnMut(u64)) -> Result<(), String> {
    let disco = |e: std::io::Error| format!("No se pudo guardar: {e}");
    let medias = destino.with_extension("a-medias");
    let mut f = File::options().create(true).append(true).open(&medias).map_err(disco)?;
    let mut hay = f.metadata().map_err(disco)?.len();
    if hay > bytes {
        f.set_len(0).map_err(disco)?;
        hay = 0;
    }
    if hay < bytes {
        let mut p = LARGO.get(url);
        if hay > 0 {
            p = p.header("Range", format!("bytes={hay}-"));
        }
        let mut r = p.call().map_err(|_| "No se pudo conectar para descargar. Revisa tu internet y vuelve a intentarlo".to_owned())?;
        match (r.status().as_u16(), hay) {
            (206, _) | (200, 0) => {}
            // No sabe seguir a medias: se empieza de nuevo.
            (200, _) => {
                f.set_len(0).map_err(disco)?;
                hay = 0;
            }
            (c, _) => return Err(format!("El sitio de la descarga contestó {c}")),
        }
        let mut cuerpo = r.body_mut().with_config().limit(bytes - hay).reader();
        let mut b = vec![0; 1 << 16];
        loop {
            let n = cuerpo.read(&mut b).map_err(|_| "La descarga se cortó. Vuelve a intentarlo: sigue donde se quedó".to_owned())?;
            if n == 0 {
                break;
            }
            f.write_all(&b[..n]).map_err(disco)?;
            hay += n as u64;
            va(hay);
        }
        f.sync_all().map_err(disco)?;
    }
    drop(f);
    if hay < bytes {
        return Err("La descarga se cortó. Vuelve a intentarlo: sigue donde se quedó".into());
    }
    let mut h = Sha256::new();
    std::io::copy(&mut File::open(&medias).map_err(disco)?, &mut Suma(&mut h)).map_err(disco)?;
    if h.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>() != sha256 {
        let _ = std::fs::remove_file(&medias);
        return Err("Lo descargado no es lo esperado y se descartó. Vuelve a intentarlo".into());
    }
    std::fs::rename(&medias, destino).map_err(disco)
}

struct Suma<'a>(&'a mut Sha256);
impl Write for Suma<'_> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.update(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn solo_vale_si_la_huella_es_la_esperada() {
        let d = std::env::temp_dir().join(format!("orbita-bajar-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (f, medias) = (d.join("modelo.bin"), d.join("modelo.a-medias"));
        // Ya está entera: no hace falta red. `.invalid` no existe nunca.
        let bajar = |sha: &str| bajar("https://nada.invalid/x", &f, 3, sha, |_| {});
        std::fs::write(&medias, "abc").unwrap();
        assert!(bajar(&"0".repeat(64)).unwrap_err().contains("no es lo esperado"));
        assert!(!f.exists() && !medias.exists(), "lo dañado no se queda");
        std::fs::write(&medias, "abc").unwrap();
        bajar("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"abc");
        // A medias y sin internet: se conserva lo bajado.
        std::fs::write(&medias, "ab").unwrap();
        assert!(bajar("x").is_err() && std::fs::read(&medias).unwrap() == b"ab");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
