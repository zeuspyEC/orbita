//! Lee de la entrada un mensaje por línea (en JSON con `\n` ya convertido a espacio) y escribe sus intenciones.
//! Sirve para comparar dos versiones de las reglas sin copiar mensajes a ningún archivo.

use std::io::{BufRead, stdin};

fn main() {
    for linea in stdin().lock().lines() {
        let linea = linea.expect("texto en UTF-8");
        let mut v: Vec<_> = orbita_intenciones::detectar(&linea).iter().map(|i| i.texto()).collect();
        v.sort_unstable();
        println!("{}", v.join(","));
    }
}
