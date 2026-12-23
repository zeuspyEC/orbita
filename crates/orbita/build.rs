//! Pone el icono dentro del programa. El formato de recursos de Windows es sencillo y así no hace falta otra herramienta.

use std::{env, fs, path::Path};

const ICONO: u16 = 3;
const GRUPO: u16 = 14;

fn recurso(salida: &mut Vec<u8>, tipo: u16, numero: u16, idioma: u16, datos: &[u8]) {
    salida.extend((datos.len() as u32).to_le_bytes());
    salida.extend(32u32.to_le_bytes());
    for n in [0xffff, tipo, 0xffff, numero, 0, 0, 0x1010, idioma] {
        salida.extend(n.to_le_bytes());
    }
    salida.extend([0; 8]);
    salida.extend(datos);
    salida.resize(salida.len().next_multiple_of(4), 0);
}

fn main() {
    println!("cargo:rerun-if-changed=icono.ico");
    if env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let ico = fs::read("icono.ico").expect("icono.ico");
    let cuantos = u16::from_le_bytes([ico[4], ico[5]]);
    let mut salida = vec![];
    recurso(&mut salida, 0, 0, 0, &[]);
    let mut grupo = ico[..6].to_vec();
    for i in 0..cuantos {
        let e = &ico[6 + 16 * i as usize..][..16];
        let n = |de: usize| u32::from_le_bytes(e[de..de + 4].try_into().unwrap()) as usize;
        recurso(&mut salida, ICONO, i + 1, 0x0409, &ico[n(12)..][..n(8)]);
        grupo.extend(&e[..12]);
        grupo.extend((i + 1).to_le_bytes());
    }
    recurso(&mut salida, GRUPO, 1, 0x0409, &grupo);
    let donde = Path::new(&env::var("OUT_DIR").unwrap()).join("orbita.res");
    fs::write(&donde, salida).unwrap();
    println!("cargo:rustc-link-arg-bins={}", donde.display());
}
