//! Uso: leer NUESTRO_TELEFONO IMAGEN...   Dice qué se entendió de cada captura.
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    for f in &a[1..] {
        let t = std::time::Instant::now();
        let r = orbita_vista::leer(&std::fs::read(f).expect("imagen")).expect("leer");
        println!("== {f} · {} ms\n{:#?}", t.elapsed().as_millis(), orbita_vista::interpretar(&r, std::slice::from_ref(&a[0])));
    }
}
