//! Cuánto cuesta entender un mensaje: `cuanto_cuesta FRASE`.
fn main() {
    let t = std::env::args().nth(1).unwrap_or_else(|| "hola, cuánto cuesta el corsa plomo y dónde están ubicados?".into());
    let v = orbita_intenciones::detectar(&t);
    let a = std::time::Instant::now();
    for _ in 0..200 {
        std::hint::black_box(orbita_intenciones::detectar(std::hint::black_box(&t)));
    }
    println!("{v:?} · {:?} por mensaje", a.elapsed() / 200);
}
