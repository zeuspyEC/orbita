//! Contraseñas, identificadores de sesión y freno a los intentos.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use sha2::{Digest, Sha256};

pub const CLAVE_MINIMA: usize = 10;
/// Evita que una contraseña enorme ocupe el procesador.
const CLAVE_MAXIMA: usize = 256;

pub fn cifrar(clave: &str) -> Result<String, String> {
    if clave.chars().count() < CLAVE_MINIMA || clave.len() > CLAVE_MAXIMA {
        return Err(format!("La contraseña debe tener entre {CLAVE_MINIMA} y {CLAVE_MAXIMA} caracteres"));
    }
    Argon2::default().hash_password(clave.as_bytes()).map(|h| h.to_string()).map_err(|e| e.to_string())
}

pub fn coincide(clave: &str, guardada: &str) -> bool {
    clave.len() <= CLAVE_MAXIMA
        && PasswordHash::new(guardada).is_ok_and(|h| Argon2::default().verify_password(clave.as_bytes(), &h).is_ok())
}

/// Identificador nuevo de sesión, en hexadecimal (256 bits al azar).
pub fn identificador() -> Result<String, getrandom::Error> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

pub fn huella(identificador: &str) -> Vec<u8> {
    Sha256::digest(identificador).to_vec()
}

/// Intentos de entrada por dirección, y por dirección y correo. En memoria: reiniciar lo borra.
#[derive(Default)]
pub struct Freno {
    intentos: Mutex<HashMap<(IpAddr, String), (u32, Instant)>>,
}

impl Freno {
    const VENTANA: Duration = Duration::from_secs(15 * 60);
    const POR_CORREO: u32 = 5;
    const POR_DIRECCION: u32 = 50;

    /// Cuenta el intento antes de comprobarlo: muchos a la vez no se cuelan.
    pub fn permite(&self, ip: IpAddr, correo: &str) -> bool {
        let mut m = self.intentos.lock().unwrap_or_else(|e| e.into_inner());
        m.retain(|_, (_, desde)| desde.elapsed() < Self::VENTANA);
        let mut suma = |clave: String| {
            let n = m.entry((ip, clave)).or_insert((0, Instant::now()));
            n.0 += 1;
            n.0
        };
        suma(String::new()) <= Self::POR_DIRECCION && suma(correo.to_lowercase()) <= Self::POR_CORREO
    }

    pub fn acerto(&self, ip: IpAddr, correo: &str) {
        let mut m = self.intentos.lock().unwrap_or_else(|e| e.into_inner());
        m.remove(&(ip, correo.to_lowercase()));
        if let Some(n) = m.get_mut(&(ip, String::new())) {
            n.0 = n.0.saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_clave_se_cifra_y_se_comprueba() {
        let c = cifrar("clave de prueba").unwrap();
        assert!(c.starts_with("$argon2id$"));
        assert_ne!(c, cifrar("clave de prueba").unwrap(), "cada una lleva su sal");
        assert!(coincide("clave de prueba", &c));
        assert!(!coincide("otra", &c) && !coincide("clave de prueba", "") && !coincide("", &c));
        assert!(cifrar("corta").is_err());
    }

    #[test]
    fn el_freno_cuenta_por_correo_y_no_afecta_a_otra_direccion() {
        let (f, a, b) = (Freno::default(), IpAddr::from([127, 0, 0, 1]), IpAddr::from([10, 0, 0, 1]));
        assert!((0..5).all(|_| f.permite(a, "x@prueba")));
        assert!(!f.permite(a, "X@PRUEBA"));
        assert!(f.permite(b, "x@prueba") && f.permite(a, "otro@prueba"));
        f.acerto(a, "x@prueba");
        assert!(f.permite(a, "x@prueba"));
    }
}
