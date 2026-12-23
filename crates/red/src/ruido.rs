//! Cómo se escribe de verdad en el teléfono: letras que suenan igual, tildes que faltan, dedos que se saltan una, abreviaturas. Con esto
//! cada frase bien escrita enseña también sus versiones mal escritas.

/// Números al azar que con la misma semilla salen siempre iguales (SplitMix64).
#[derive(Debug, Clone)]
pub struct Azar(u64);

impl Azar {
    pub fn nuevo(semilla: u64) -> Self {
        Azar(semilla.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03)
    }

    pub fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// De 0 a 1.
    pub fn uno(&mut self) -> f32 {
        (self.bits() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// De 0 a `n`, sin llegar.
    pub fn hasta(&mut self, n: usize) -> usize {
        (self.bits() % n.max(1) as u64) as usize
    }

    pub fn de<'a, T: ?Sized>(&mut self, v: &[&'a T]) -> &'a T {
        v[self.hasta(v.len())]
    }
}

const CORTAS: [(&str, &[&str]); 26] = [
    ("que", &["q", "ke", "k"]), ("por", &["x"]), ("para", &["pa", "xa", "pra"]), ("favor", &["fabor", "fa"]), ("esta", &["ta", "sta"]), ("tambien", &["tb", "tmb"]), ("porque", &["xq", "pq"]), ("de", &["d"]),
    ("bueno", &["bno", "weno"]), ("hola", &["ola", "holaa"]), ("buenas", &["wenas", "buens"]), ("cuanto", &["cuant", "kuanto", "qanto"]), ("quiero", &["kiero", "qiero"]), ("usted", &["ud", "ust"]), ("gracias", &["grax", "grcias"]),
    ("hacer", &["aser"]), ("hay", &["ay", "ai"]), ("carro", &["caro", "carr"]), ("tiene", &["tine", "tien"]), ("donde", &["dnd", "donde", "aonde"]), ("bien", &["bn"]), ("dias", &["dia"]), ("mucho", &["muxo"]), ("voy", &["boy"]),
    ("ver", &["ber"]), ("haga", &["aga"]),
];
const SUENAN: [(&str, &str); 13] =
    [("v", "b"), ("b", "v"), ("z", "s"), ("s", "z"), ("c", "s"), ("ll", "y"), ("y", "ll"), ("h", ""), ("qu", "k"), ("g", "j"), ("j", "g"), ("x", "s"), ("m", "n")];

/// La misma frase, como la escribiría alguien apurado. Texto en minúsculas y sin tildes.
pub fn descuidada(t: &str, a: &mut Azar) -> String {
    let mut p: Vec<String> = t.split_whitespace().map(str::to_owned).collect();
    for w in &mut p {
        if let Some((_, v)) = CORTAS.iter().find(|x| x.0 == w)
            && a.uno() < 0.25
        {
            *w = a.de(v).to_owned();
        } else if w.len() > 3 && w.is_ascii() && a.uno() < 0.16 {
            let j = 1 + a.hasta(w.len() - 1);
            match a.hasta(10) {
                0..=4 => {
                    let (de, por) = SUENAN[a.hasta(SUENAN.len())];
                    *w = w.replacen(de, por, 1);
                }
                5 | 6 => {
                    w.remove(j);
                }
                7 => {
                    let mut b: Vec<char> = w.chars().collect();
                    b.swap(j - 1, j);
                    *w = b.into_iter().collect();
                }
                8 => {
                    let c = w.as_bytes()[j - 1] as char;
                    w.insert(j, c);
                }
                _ => w.insert(j, *a.de(&[&'a', &'e', &'i', &'o', &'s', &'r', &'n'])),
            }
        }
    }
    if p.len() > 3 && a.uno() < 0.08 {
        let j = a.hasta(p.len() - 1);
        let sigue = p.remove(j + 1);
        p[j].push_str(&sigue);
    }
    if p.len() > 4 && a.uno() < 0.1 {
        p.remove(a.hasta(p.len()));
    }
    p.join(" ")
}
