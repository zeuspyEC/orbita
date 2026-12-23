//! Escucha notas de voz: lee de la entrada la ruta de una por línea y contesta, en otra, lo que dice.
//!   orbita-voz CARPETA_DEL_MODELO
//! Cuando está listo dice «listo». Por cada ruta contesta «certeza TABULADOR texto», con la certeza de 0 a 100, o «no TABULADOR motivo». Termina al cerrarse la entrada.

use std::io::{BufRead, Write};

use orbita_voz::{Falla, Oyente, decodificar};

/// Lo que llega a ocupar, con margen.
const MEMORIA: usize = 1_500_000_000;

fn main() -> Result<(), Falla> {
    // Sin memoria de sobra no se empieza: quedarse a medias podría tumbar lo demás, y WhatsApp va primero.
    let mut prueba: Vec<u8> = vec![];
    prueba.try_reserve_exact(MEMORIA).map_err(|_| "No hay memoria libre suficiente para escuchar")?;
    drop(std::hint::black_box(prueba));
    let modelo = std::env::args_os().nth(1).ok_or("Uso: orbita-voz CARPETA_DEL_MODELO")?;
    let oyente = Oyente::abrir(modelo.as_ref())?;
    let mut salida = std::io::stdout().lock();
    writeln!(salida, "listo")?;
    salida.flush()?;
    for ruta in std::io::stdin().lock().lines() {
        let r = std::fs::read(ruta?).map_err(Falla::from).and_then(|d| oyente.escuchar(&decodificar(&d)?));
        match r {
            Ok(o) => writeln!(salida, "{:.0}\t{}", o.certeza * 100.0, o.texto.replace(['\t', '\n', '\r'], " "))?,
            Err(e) => writeln!(salida, "no\t{}", e.to_string().replace(['\t', '\n', '\r'], " "))?,
        }
        salida.flush()?;
    }
    Ok(())
}
