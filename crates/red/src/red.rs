//! La red: cada rasgo aporta un vector, se suman, pasan por una capa y sale cuánto se parece a cada tema. Aprende corrigiéndose ejemplo
//! por ejemplo (descenso de gradiente con Adagrad). Sin librerías: son unas doscientas líneas y se leen de un tirón.

use crate::rasgos::{self, CASILLAS};
use crate::ruido::Azar;

#[derive(Debug, Clone, PartialEq)]
pub struct Ejemplo {
    pub texto: String,
    pub tema: String,
    /// Cuánto cuenta: lo que dijo un cliente de verdad pesa más que una frase escrita a mano.
    pub peso: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct Opciones {
    pub ancho: usize,
    pub vueltas: usize,
    pub paso: f32,
    /// Qué parte de los rasgos se esconde al azar mientras aprende, para que no se aferre a uno solo.
    pub esconde: f32,
    /// Cuánto se le perdona no estar segura: evita que crea saberlo todo.
    pub suaviza: f32,
    pub semilla: u64,
}

impl Default for Opciones {
    fn default() -> Self {
        Opciones { ancho: 48, vueltas: 14, paso: 0.12, esconde: 0.25, suaviza: 0.06, semilla: 7 }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Red {
    temas: Vec<String>,
    ancho: usize,
    /// Un vector por casilla.
    entra: Vec<f32>,
    /// Un vector por tema, y su sesgo.
    sale: Vec<f32>,
    sesgo: Vec<f32>,
    /// Con esto se corrige la certeza: mayor que uno la baja.
    temperatura: f32,
}

fn suave(z: &mut [f32]) {
    let m = z.iter().copied().fold(f32::MIN, f32::max);
    let mut s = 0.0;
    for x in z.iter_mut() {
        *x = (*x - m).exp();
        s += *x;
    }
    z.iter_mut().for_each(|x| *x /= s);
}

impl Red {
    pub fn temas(&self) -> &[String] {
        &self.temas
    }

    pub fn vacia(&self) -> bool {
        self.temas.is_empty()
    }

    fn mira(&self, casillas: &[u32], h: &mut [f32]) {
        h.fill(0.0);
        for c in casillas {
            let i = *c as usize * self.ancho;
            for (a, b) in h.iter_mut().zip(&self.entra[i..i + self.ancho]) {
                *a += b;
            }
        }
        let n = 1.0 / (casillas.len().max(1) as f32).sqrt();
        h.iter_mut().for_each(|x| *x = (*x * n).tanh());
    }

    fn puntos(&self, h: &[f32]) -> Vec<f32> {
        (0..self.temas.len()).map(|k| self.sesgo[k] + self.sale[k * self.ancho..(k + 1) * self.ancho].iter().zip(h).map(|(a, b)| a * b).sum::<f32>()).collect()
    }

    /// Los temas posibles, del más al menos probable, con su certeza (suman uno).
    pub fn leer(&self, texto: &str) -> Vec<(&str, f32)> {
        if self.vacia() {
            return vec![];
        }
        let mut h = vec![0.0; self.ancho];
        self.mira(&rasgos::de(texto), &mut h);
        let mut z = self.puntos(&h);
        z.iter_mut().for_each(|x| *x /= self.temperatura);
        suave(&mut z);
        let mut v: Vec<(&str, f32)> = self.temas.iter().map(String::as_str).zip(z).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v
    }

    /// Ajusta la certeza con ejemplos que no usó para aprender: que «90 %» acierte nueve de cada diez.
    pub fn calibrar(&mut self, v: &[Ejemplo]) {
        let mut h = vec![0.0; self.ancho];
        let vistos: Vec<(Vec<f32>, usize)> = v
            .iter()
            .filter_map(|e| {
                let k = self.temas.iter().position(|t| *t == e.tema)?;
                self.mira(&rasgos::de(&e.texto), &mut h);
                Some((self.puntos(&h), k))
            })
            .collect();
        let error = |t: f32| -> f32 {
            vistos.iter().map(|(z, k)| { let mut z: Vec<f32> = z.iter().map(|x| x / t).collect(); suave(&mut z); -z[*k].max(1e-6).ln() }).sum::<f32>()
        };
        if vistos.len() < 20 {
            return;
        }
        let mejor = (4..=40).map(|i| i as f32 / 8.0).min_by(|a, b| error(*a).total_cmp(&error(*b)));
        self.temperatura = mejor.unwrap_or(1.0);
    }

    /// Los pesos ocupan un byte cada uno: la red entera, menos de dos megas.
    pub fn guardar(&self) -> Vec<u8> {
        let mut d = b"ORBITARED1".to_vec();
        d.extend((self.ancho as u32).to_le_bytes());
        d.extend((self.temas.len() as u32).to_le_bytes());
        d.extend(self.temperatura.to_le_bytes());
        for t in &self.temas {
            d.push(t.len() as u8);
            d.extend(t.as_bytes());
        }
        for x in self.sale.iter().chain(&self.sesgo) {
            d.extend(x.to_le_bytes());
        }
        for f in self.entra.chunks(self.ancho) {
            let m = f.iter().fold(0.0f32, |a, x| a.max(x.abs()));
            d.extend(m.to_le_bytes());
            d.extend(f.iter().map(|x| if m > 0.0 { (x / m * 127.0).round() as i8 as u8 } else { 0 }));
        }
        d
    }

    /// `None`: el archivo no es de una red, o está cortado.
    pub fn abrir(d: &[u8]) -> Option<Red> {
        let mut d = d.strip_prefix(b"ORBITARED1")?;
        let mut toma = |n: usize| -> Option<&[u8]> {
            let (a, b) = d.split_at_checked(n)?;
            d = b;
            Some(a)
        };
        let n32 = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let (ancho, k) = (n32(toma(4)?) as usize, n32(toma(4)?) as usize);
        if !(1..=512).contains(&ancho) || !(1..=256).contains(&k) {
            return None;
        }
        let temperatura = f32::from_bits(n32(toma(4)?));
        let mut temas = vec![];
        for _ in 0..k {
            let l = toma(1)?[0] as usize;
            temas.push(String::from_utf8(toma(l)?.to_vec()).ok()?);
        }
        let mut lee = |n: usize| -> Option<Vec<f32>> { Some(toma(n * 4)?.chunks(4).map(|b| f32::from_bits(n32(b))).collect()) };
        let (sale, sesgo) = (lee(ancho * k)?, lee(k)?);
        let mut entra = Vec::with_capacity(CASILLAS * ancho);
        for _ in 0..CASILLAS {
            let m = f32::from_bits(n32(toma(4)?));
            entra.extend(toma(ancho)?.iter().map(|b| f32::from(*b as i8) / 127.0 * m));
        }
        let bien = temperatura.is_finite() && temperatura > 0.0 && sale.iter().chain(&sesgo).chain(&entra).all(|x| x.is_finite());
        bien.then_some(Red { temas, ancho, entra, sale, sesgo, temperatura })
    }
}

/// Aprende de los ejemplos. Con las mismas opciones y los mismos ejemplos sale siempre la misma red.
pub fn entrenar(ejemplos: &[Ejemplo], o: Opciones) -> Red {
    let mut temas: Vec<String> = ejemplos.iter().map(|e| e.tema.clone()).collect();
    temas.sort();
    temas.dedup();
    let (a, k) = (o.ancho, temas.len());
    let mut azar = Azar::nuevo(o.semilla);
    let mut chico = |n: usize, x: f32| -> Vec<f32> { (0..n).map(|_| (azar.uno() - 0.5) * x).collect() };
    let mut r = Red { ancho: a, entra: chico(CASILLAS * a, 0.12), sale: chico(k * a, 0.3), sesgo: vec![0.0; k], temperatura: 1.0, temas };
    let (mut ge, mut gs, mut gb) = (vec![0.01f32; CASILLAS * a], vec![0.01f32; k * a], vec![0.01f32; k]);
    let casos: Vec<(Vec<u32>, usize, f32)> =
        ejemplos.iter().map(|e| (rasgos::de(&e.texto), r.temas.iter().position(|t| *t == e.tema).expect("viene de los ejemplos"), e.peso)).collect();
    let mut orden: Vec<usize> = (0..casos.len()).collect();
    let (mut h, mut dh) = (vec![0.0f32; a], vec![0.0f32; a]);
    for vuelta in 0..o.vueltas {
        azar_revolver(&mut orden, &mut azar);
        // Pasos cada vez más cortos.
        let paso = o.paso * (1.0 - vuelta as f32 / (o.vueltas as f32 * 1.15));
        for i in &orden {
            let (todas, tema, peso) = &casos[*i];
            let c: Vec<u32> = todas.iter().copied().filter(|_| azar.uno() >= o.esconde).collect();
            if c.is_empty() {
                continue;
            }
            r.mira(&c, &mut h);
            let mut z = r.puntos(&h);
            suave(&mut z);
            dh.fill(0.0);
            for t in 0..k {
                let meta = if t == *tema { 1.0 - o.suaviza } else { o.suaviza / (k - 1).max(1) as f32 };
                let d = (z[t] - meta) * peso;
                let fila = t * a..(t + 1) * a;
                for ((w, g), (x, y)) in r.sale[fila.clone()].iter_mut().zip(&mut gs[fila]).zip(h.iter().zip(&mut dh)) {
                    *y += d * *w;
                    let q = d * x + 1e-5 * *w;
                    *g += q * q;
                    *w -= paso * q / g.sqrt();
                }
                gb[t] += d * d;
                r.sesgo[t] -= paso * d / gb[t].sqrt();
            }
            let n = 1.0 / (c.len() as f32).sqrt();
            for (y, x) in dh.iter_mut().zip(&h) {
                *y *= (1.0 - x * x) * n;
            }
            for c in &c {
                let i = *c as usize * a;
                for ((w, g), y) in r.entra[i..i + a].iter_mut().zip(&mut ge[i..i + a]).zip(&dh) {
                    *g += y * y;
                    *w -= paso * y / g.sqrt();
                }
            }
        }
    }
    r
}

fn azar_revolver(v: &mut [usize], a: &mut Azar) {
    for i in (1..v.len()).rev() {
        v.swap(i, a.hasta(i + 1));
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn e(t: &str, tema: &str) -> Ejemplo {
        Ejemplo { texto: t.into(), tema: tema.into(), peso: 1.0 }
    }

    #[test]
    fn aprende_y_reconoce_lo_mal_escrito() {
        let mut v = vec![];
        for t in ["dónde están ubicados", "la ubicación por favor", "en qué sector queda", "dónde queda el patio", "mándeme la dirección"] {
            v.push(e(t, "ubicacion"));
        }
        for t in ["cuánto cuesta", "qué precio tiene", "en cuánto está", "el precio por favor", "cuánto vale ese"] {
            v.push(e(t, "precio"));
        }
        let r = entrenar(&v, Opciones { vueltas: 40, ..Default::default() });
        for (t, es) in [("la uvicasion", "ubicacion"), ("q presio", "precio"), ("dnde qeda", "ubicacion"), ("cuanto bale", "precio")] {
            assert_eq!(r.leer(t)[0].0, es, "{t}: {:?}", r.leer(t));
        }
        // Se guarda y se abre sin perder lo aprendido; un archivo cortado no se usa.
        let d = r.guardar();
        let otra = Red::abrir(&d).unwrap();
        assert_eq!(otra.leer("la uvicasion")[0].0, "ubicacion");
        assert!(Red::abrir(&d[..d.len() - 3]).is_none() && Red::abrir(b"hola").is_none());
    }
}
