//! Los modelos traen los pesos con 8 bits. Un procesador sin VNNI los suma de dos en dos en 16 bits y se desborda: el
//! resultado no tiene sentido. Con 7 bits cabe siempre. Se divide cada peso entre dos y se duplica su escala, en memoria.

use std::collections::HashSet;
use std::ops::Range;

/// Los campos de un mensaje de Protocol Buffers: número y dónde está su contenido.
fn campos(d: &[u8], r: Range<usize>) -> Option<Vec<(u64, Range<usize>)>> {
    let numero = |i: &mut usize| {
        let (mut v, mut s) = (0u64, 0);
        loop {
            let b = *d.get(*i)?;
            *i += 1;
            v |= u64::from(b & 127).checked_shl(s)?;
            s += 7;
            if b < 128 {
                return Some(v);
            }
        }
    };
    let (mut i, mut v) = (r.start, vec![]);
    while i < r.end {
        let clave = numero(&mut i)?;
        let desde = i;
        let hasta = match clave & 7 {
            0 => {
                numero(&mut i)?;
                i
            }
            1 => i + 8,
            5 => i + 4,
            2 => {
                let n = usize::try_from(numero(&mut i)?).ok()?;
                let fin = i.checked_add(n)?;
                v.push((clave >> 3, i..fin));
                if fin > r.end {
                    return None;
                }
                i = fin;
                continue;
            }
            _ => return None,
        };
        if hasta > r.end {
            return None;
        }
        v.push((clave >> 3, desde..hasta));
        i = hasta;
    }
    Some(v)
}

/// Cuántos pesos se cambiaron. `None` si no se entiende el archivo; entonces queda como estaba.
pub fn pasar(d: &mut [u8]) -> Option<usize> {
    let texto = |r: &Range<usize>, d: &[u8]| String::from_utf8_lossy(&d[r.clone()]).into_owned();
    let modelo = campos(d, 0..d.len())?;
    let mut grafos = vec![modelo.iter().find(|c| c.0 == 7)?.1.clone()];
    let (mut pesos, mut piezas) = (HashSet::new(), vec![]);
    while let Some(g) = grafos.pop() {
        for (n, r) in campos(d, g)? {
            let c = if n == 1 || n == 5 { campos(d, r)? } else { continue };
            if n == 1 {
                let tipo = c.iter().find(|c| c.0 == 4).map(|c| texto(&c.1, d));
                if matches!(tipo.as_deref(), Some("MatMulInteger" | "ConvInteger"))
                    && let Some(w) = c.iter().filter(|c| c.0 == 1).nth(1)
                {
                    pesos.insert(texto(&w.1, d));
                }
                // Un «si» lleva dentro otros grafos.
                if tipo.as_deref() == Some("If") {
                    for (_, a) in c.iter().filter(|c| c.0 == 5) {
                        grafos.extend(campos(d, a.clone())?.into_iter().filter(|c| c.0 == 6).map(|c| c.1));
                    }
                }
                continue;
            }
            let nombre = texto(&c.iter().find(|c| c.0 == 8)?.1, d);
            let tipo = c.iter().find(|c| c.0 == 2).map(|c| d[c.1.start]);
            // raw_data, o float_data en las escalas sueltas.
            let datos = c.iter().find(|c| c.0 == 9).or_else(|| c.iter().find(|c| c.0 == 4)).map(|c| c.1.clone());
            piezas.push((nombre, tipo, datos));
        }
    }
    let (mut cambios, mut hechos) = (vec![], 0);
    for (nombre, tipo, datos) in &piezas {
        // 3 es «entero de 8 bits con signo»; los que no llevan signo no se desbordan.
        let (Some(3), Some(datos), Some(raiz)) = (tipo, datos, nombre.strip_suffix("_quantized")) else { continue };
        if !pesos.contains(nombre) {
            continue;
        }
        let escala = piezas.iter().find(|p| p.0.strip_suffix("_scale") == Some(raiz))?.2.clone()?;
        cambios.push((datos.clone(), escala));
        hechos += 1;
    }
    for (datos, escala) in cambios {
        for b in &mut d[datos] {
            *b = (f32::from(*b as i8) / 2.0).round() as i8 as u8;
        }
        for e in d[escala].as_chunks_mut::<4>().0 {
            *e = (f32::from_le_bytes(*e) * 2.0).to_le_bytes();
        }
    }
    Some(hechos)
}
