//! Mete la interfaz compilada (`interfaz/dist`) dentro del ejecutable.

use std::fmt::Write;
use std::path::Path;
use std::{env, fs};

fn recorrer(raiz: &Path, carpeta: &Path, tabla: &mut String) {
    let mut v: Vec<_> = fs::read_dir(carpeta).unwrap().map(|e| e.unwrap().path()).collect();
    v.sort();
    for p in v {
        if p.is_dir() {
            recorrer(raiz, &p, tabla);
        } else {
            let ruta = p.strip_prefix(raiz).unwrap().to_str().unwrap().replace('\\', "/");
            writeln!(tabla, "    ({:?}, include_bytes!({:?})),", format!("/{ruta}"), p.to_str().unwrap()).unwrap();
        }
    }
}

fn main() {
    let raiz = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../interfaz/dist");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", raiz.display());
    let mut tabla = String::from("&[\n");
    if raiz.is_dir() {
        recorrer(&raiz, &raiz, &mut tabla);
    } else {
        println!("cargo:warning=Sin interfaz: ejecuta «npm ci && npm run build» en interfaz");
    }
    tabla.push(']');
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("interfaz.rs"), tabla).unwrap();
}
