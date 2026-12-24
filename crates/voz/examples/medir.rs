//! Cuánto tarda y qué entiende: medir CARPETA_MODELO LISTA SALIDA [SEGUNDOS]
//! SEGUNDOS: de cuánto son los trozos en que se parte una nota larga. Sin decirlo, lo de siempre.
//! LISTA: un audio por línea (OGG con Opus, o WAV de 16 kHz). SALIDA: segundos, tardanza, certeza y texto, por tabulador.

use std::fmt::Write;
use std::time::Instant;

use orbita_voz::{Oyente, decodificar};

fn leer(ruta: &str) -> Result<Vec<f32>, orbita_voz::Falla> {
    let d = std::fs::read(ruta)?;
    if d.starts_with(b"RIFF") {
        let i = d.windows(4).position(|x| x == b"data").ok_or("WAV sin datos")? + 8;
        let flotante = d[20] == 3;
        return Ok(if flotante {
            d[i..].as_chunks::<4>().0.iter().map(|x| f32::from_le_bytes(*x)).collect()
        } else {
            d[i..].as_chunks::<2>().0.iter().map(|x| f32::from(i16::from_le_bytes(*x)) / 32768.0).collect()
        });
    }
    decodificar(&d)
}

fn main() -> Result<(), orbita_voz::Falla> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (a, trozo) = match a.as_slice() {
        [a @ .., n] if a.len() == 3 => (a, Some((n.parse::<f32>()? * 16_000.0) as usize)),
        a => (a, None),
    };
    let [modelo, lista, salida] = a else { return Err("medir CARPETA_MODELO LISTA SALIDA [SEGUNDOS]".into()) };
    let t = Instant::now();
    let oyente = Oyente::abrir(modelo.as_ref())?;
    println!("abrir: {:.1} s", t.elapsed().as_secs_f32());
    let (mut s, mut audio, mut tardo) = (String::new(), 0.0, 0.0);
    for x in std::fs::read_to_string(lista)?.lines() {
        let t = Instant::now();
        let v = match leer(x) {
            Ok(v) => v,
            Err(e) => {
                writeln!(s, "0\t0\t0\t")?;
                eprintln!("{x}: {e}");
                continue;
            }
        };
        let r = trozo.map_or_else(|| oyente.escuchar(&v), |n| oyente.escuchar_en(&v, n))?;
        let (d, seg) = (v.len() as f32 / 16000.0, t.elapsed().as_secs_f32());
        audio += d;
        tardo += seg;
        writeln!(s, "{d:.1}\t{seg:.2}\t{:.3}\t{}", r.certeza, r.texto)?;
        std::fs::write(salida, &s)?;
    }
    println!("{audio:.0} s de audio en {tardo:.0} s: {:.1} veces más rápido que escucharlo", audio / tardo);
    Ok(())
}
