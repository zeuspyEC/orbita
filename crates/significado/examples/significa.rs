//! Lee de la entrada un mensaje por línea y escribe, en JSON, sus piezas y la certeza de cada tema en el orden de `temas.txt`.
//!   significa CARPETA_DEL_MODELO
use std::io::BufRead;
fn main() -> Result<(), orbita_significado::Falla> {
    let l = orbita_significado::Lector::abrir(std::env::args().nth(1).ok_or("Falta la carpeta del modelo")?.as_ref())?;
    for t in std::io::stdin().lock().lines() {
        let t = t?;
        let v = l.leer(&t)?;
        let p: Vec<String> = l.temas().iter().map(|x| v.iter().find(|y| y.0 == x).map_or(0.0, |y| y.1).to_string()).collect();
        println!("{{\"piezas\":{:?},\"certezas\":[{}]}}", l.piezas(&t), p.join(","));
    }
    Ok(())
}
