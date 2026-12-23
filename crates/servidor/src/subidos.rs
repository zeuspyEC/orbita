//! Archivos que una persona adjunta desde su PC. Se reconocen por lo que contienen, no por su nombre:
//! un «.jpg» que no es una foto sale como documento y nunca como algo que el teléfono intente abrir como foto.

use std::path::Path;

use orbita_datos::envios::Archivo;

use crate::pdf;

/// Lo que WhatsApp deja enviar sin quejarse en una sola subida.
pub const MAXIMO: usize = 16 << 20;

/// Tipo, y ancho y alto si es una foto.
pub fn reconocer(b: &[u8]) -> (&'static str, Option<(i32, i32)>) {
    if let Some((an, al, _)) = pdf::medida(b) {
        return ("image/jpeg", Some((an as i32, al as i32)));
    }
    if b.starts_with(b"\x89PNG\r\n\x1a\n") && b.len() > 24 {
        let n = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as i32;
        return ("image/png", Some((n(16), n(20))));
    }
    if b.starts_with(b"OggS") {
        // Una nota de voz de WhatsApp es Opus dentro de OGG: así se oye como nota y no como archivo.
        let opus = b.windows(8).take(200).any(|w| w == b"OpusHead");
        return (if opus { "audio/ogg; codecs=opus" } else { "audio/ogg" }, None);
    }
    if b.starts_with(b"ID3") || b.get(..2).is_some_and(|c| c[0] == 0xff && c[1] & 0xe0 == 0xe0) {
        return ("audio/mpeg", None);
    }
    if b.get(4..12).is_some_and(|t| t == b"ftypM4A ") {
        return ("audio/mp4", None);
    }
    if b.get(4..8).is_some_and(|t| t == b"ftyp") {
        return ("video/mp4", None);
    }
    if b.starts_with(b"%PDF-") {
        return ("application/pdf", None);
    }
    ("application/octet-stream", None)
}

/// Sin rutas ni caracteres raros, y con un largo que el teléfono muestre entero.
pub fn nombre_limpio(n: &str) -> String {
    let base = n.rsplit(['/', '\\']).next().unwrap_or("");
    let limpio: String = base.chars().filter(|c| !c.is_control() && !"<>:\"|?*".contains(*c)).take(120).collect();
    let limpio = limpio.trim().trim_start_matches('.').to_owned();
    if limpio.is_empty() { "archivo".into() } else { limpio }
}

/// Lo guarda por su huella y devuelve la huella, que es lo que luego se pide enviar.
pub fn guardar(carpeta: &Path, b: &[u8]) -> std::io::Result<String> {
    let (_, huella) = pdf::guardar(carpeta, b)?;
    Ok(huella.iter().map(|x| format!("{x:02x}")).collect())
}

/// El archivo ya subido, listo para la cola. `None` si la huella no es de uno guardado aquí.
pub fn para_enviar(carpeta: &Path, huella: &str, nombre: &str) -> Option<Archivo> {
    if huella.len() != 64 || !huella.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()) {
        return None;
    }
    let ruta = format!("{}/{huella}", &huella[..2]);
    let b = std::fs::read(carpeta.join(&ruta)).ok()?;
    let sha256: Vec<u8> = (0..32).map(|i| u8::from_str_radix(&huella[i * 2..i * 2 + 2], 16).unwrap_or(0)).collect();
    let (mime, medida) = reconocer(&b);
    Some(Archivo { ruta, mime, nombre: nombre_limpio(nombre), bytes: b.len() as i64, sha256, medida })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn reconoce_por_el_contenido() {
        assert_eq!(reconocer(b"%PDF-1.7 ...").0, "application/pdf");
        assert_eq!(reconocer(b"OggS\0\x02 ... OpusHead ...").0, "audio/ogg; codecs=opus");
        assert_eq!(reconocer(b"ID3\x04 ...").0, "audio/mpeg");
        assert_eq!(reconocer(b"\0\0\0\x20ftypM4A \0\0").0, "audio/mp4");
        assert_eq!(reconocer(b"\0\0\0\x20ftypisom\0\0").0, "video/mp4");
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend([0, 0, 3, 32, 0, 0, 2, 88, 8, 2]);
        assert_eq!(reconocer(&png), ("image/png", Some((800, 600))));
        assert_eq!(reconocer(b"MZ\x90\0 un programa").0, "application/octet-stream", "lo desconocido va como documento");
        assert_eq!(reconocer(b"\xff\xd8 no es jpeg de verdad").0, "application/octet-stream");
    }

    #[test]
    fn el_nombre_no_lleva_rutas_ni_raros() {
        assert_eq!(nombre_limpio(r"C:\Users\x\ficha técnica.pdf"), "ficha técnica.pdf");
        assert_eq!(nombre_limpio("../../secreto"), "secreto");
        assert_eq!(nombre_limpio("..."), "archivo");
        assert_eq!(nombre_limpio("a\u{0}b?.jpg"), "ab.jpg");
    }

    #[test]
    fn solo_se_envia_lo_que_se_subio_aqui() {
        let c = std::env::temp_dir().join(format!("orbita-subidos-{}", std::process::id()));
        let h = guardar(&c, b"%PDF-1.4 hola").unwrap();
        let a = para_enviar(&c, &h, "cotizacion.pdf").unwrap();
        assert_eq!((a.mime, a.nombre.as_str(), a.bytes), ("application/pdf", "cotizacion.pdf", 13));
        assert!(para_enviar(&c, &"0".repeat(64), "x").is_none(), "una huella que no está");
        assert!(para_enviar(&c, "../../windows/win.ini", "x").is_none());
        assert!(para_enviar(&c, &h.to_uppercase(), "x").is_none());
        std::fs::remove_dir_all(c).unwrap();
    }
}
