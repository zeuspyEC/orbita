//! Un punto en el mapa, como se guarda para enviarlo: se manda como ubicación y no como documento.

/// Tipo del archivo que lo guarda.
pub const MIME: &str = "application/x-ubicacion";

#[derive(Debug, Clone, PartialEq)]
pub struct Punto {
    pub latitud: f64,
    pub longitud: f64,
    /// Cómo se llama el sitio y su dirección: se ven debajo del mapa.
    pub nombre: String,
    pub direccion: String,
}

impl Punto {
    /// «-0.18, -78.48», o un enlace de Google Maps que lleve las coordenadas. `None`: no se entiende o no existe.
    pub fn leer(t: &str) -> Option<Self> {
        // El sitio marcado (`!3d…!4d…`) manda sobre el centro de la pantalla (`@…`).
        let par = if let Some((a, resto)) = t.split_once("!3d").and_then(|(_, r)| r.split_once("!4d")) {
            (numero(a)?, numero(resto)?)
        } else {
            let desde = ["@", "query=", "q=", "ll="].iter().find_map(|m| t.split_once(m).map(|x| x.1)).unwrap_or(t);
            let desde = desde.replace("%2C", ",");
            let (a, b) = desde.split_once(',')?;
            (numero(a)?, numero(b)?)
        };
        let vale = par.0.abs() <= 90.0 && par.1.abs() <= 180.0 && par != (0.0, 0.0);
        vale.then(|| Self { latitud: par.0, longitud: par.1, nombre: String::new(), direccion: String::new() })
    }

    pub fn escribir(&self) -> String {
        let linea = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
        format!("{},{}\n{}\n{}", self.latitud, self.longitud, linea(&self.nombre), linea(&self.direccion))
    }

    /// Lo que dejó [`Punto::escribir`].
    pub fn abrir(t: &str) -> Option<Self> {
        let mut l = t.lines();
        let p = Self::leer(l.next()?)?;
        Some(Self { nombre: l.next().unwrap_or_default().into(), direccion: l.next().unwrap_or_default().into(), ..p })
    }

    pub fn enlace(&self) -> String {
        format!("https://www.google.com/maps/search/?api=1&query={},{}", self.latitud, self.longitud)
    }
}

/// El número con que empieza un texto.
fn numero(t: &str) -> Option<f64> {
    let t = t.trim_start();
    let fin = t.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(t.len());
    t[..fin].parse().ok()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_coordenadas_y_enlaces_y_rechaza_lo_demas() {
        for t in [
            "-0.25, -78.5",
            " -0.25,-78.5 ",
            "https://www.google.com/maps/@-0.25,-78.5,17z",
            "https://www.google.com/maps/place/X/@-0.9,-78.9,17z/data=!3m1!8m2!3d-0.25!4d-78.5?entry=ttu",
            "https://maps.google.com/?q=-0.25,-78.5",
            "https://www.google.com/maps/search/?api=1&query=-0.25%2C-78.5",
        ] {
            let p = Punto::leer(t).unwrap_or_else(|| panic!("{t}"));
            assert_eq!((p.latitud, p.longitud), (-0.25, -78.5), "{t}");
        }
        for t in ["", "calle inventada 123", "0,0", "95, -78", "https://maps.app.goo.gl/abc", "1", ","] {
            assert_eq!(Punto::leer(t), None, "{t}");
        }
        let p = Punto { nombre: "El\npatio".into(), direccion: "Calle inventada".into(), ..Punto::leer("-0.25,-78.5").unwrap() };
        assert_eq!(Punto::abrir(&p.escribir()), Some(Punto { nombre: "El patio".into(), ..p }));
    }
}
