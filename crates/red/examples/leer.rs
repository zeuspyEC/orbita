//! Lee de la entrada un mensaje por línea y escribe qué entiende la red de fábrica (o la del archivo que se le dé).
use std::io::BufRead;
fn main() {
    let red = std::env::args().nth(1).and_then(|a| orbita_red::Red::abrir(&std::fs::read(a).ok()?)).map_or_else(orbita_red::base, std::sync::Arc::new);
    for l in std::io::stdin().lock().lines().map_while(Result::ok) {
        let v = red.leer(&l);
        println!("{} | {l}", v.iter().take(3).map(|x| format!("{} {:.2}", x.0, x.1)).collect::<Vec<_>>().join(", "));
    }
}
