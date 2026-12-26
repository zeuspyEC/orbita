//! Entiende qué pide un mensaje por lo que significa y no por cómo está escrito. Es un modelo de significado ajustado en Colab con los chats del negocio
//! (`entrenamiento/entender.ipynb`): por eso vive en una carpeta de cada PC y nunca en el repositorio. Sin él, Órbita lee como siempre.
//!
//! La carpeta tiene `entender.onnx`, `piezas.txt` (cada pedazo de palabra y su puntaje; el renglón es su número) y `temas.txt`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, PoisonError, RwLock};

use rten::{Model, ModelOptions};
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, Tensor};
use unicode_normalization::UnicodeNormalization;

pub type Falla = Box<dyn std::error::Error + Send + Sync>;

/// El que se usa. `None`: en esta PC no hay modelo, y se lee solo con las redes de siempre.
static EN_USO: RwLock<Option<Arc<Lector>>> = RwLock::new(None);

pub fn en_uso() -> Option<Arc<Lector>> {
    EN_USO.read().unwrap_or_else(PoisonError::into_inner).clone()
}

pub fn usar(l: Option<Arc<Lector>>) {
    *EN_USO.write().unwrap_or_else(PoisonError::into_inner) = l;
}

/// Los mismos límites con que estudió.
const LARGO: usize = 64;
const EMPIEZA: i32 = 0;
const TERMINA: i32 = 2;
const DESCONOCIDA: i32 = 3;

/// Parte las palabras en los pedazos que conoce el modelo, por el camino más probable.
struct Piezas {
    cada: HashMap<String, (i32, f32)>,
    /// Letras de la más larga.
    larga: usize,
    /// Lo que cuesta una letra que no está.
    nunca: f32,
}

impl Piezas {
    fn leer(t: &str) -> Result<Self, Falla> {
        let mut cada = HashMap::new();
        for (n, l) in t.lines().enumerate() {
            let (p, x) = l.rsplit_once('\t').ok_or("piezas.txt no es válido")?;
            cada.insert(p.to_owned(), (i32::try_from(n)?, x.parse::<f32>()?));
        }
        let larga = cada.keys().map(|p| p.chars().count()).max().ok_or("piezas.txt está vacío")?;
        let nunca = cada.values().map(|x| x.1).fold(0.0, f32::min) - 10.0;
        Ok(Self { cada, larga, nunca })
    }

    fn palabra(&self, p: &str, sale: &mut Vec<i32>) {
        // Dónde empieza cada letra, y dónde termina la última.
        let i: Vec<usize> = p.char_indices().map(|x| x.0).chain([p.len()]).collect();
        let n = i.len() - 1;
        // Para llegar hasta cada letra: cuánto suma el mejor camino, desde dónde viene y con qué pieza.
        let mut mejor = vec![(f32::NEG_INFINITY, 0, DESCONOCIDA); n + 1];
        mejor[0].0 = 0.0;
        for a in 0..n {
            for b in a + 1..=n.min(a + self.larga) {
                let (id, x) = match self.cada.get(&p[i[a]..i[b]]) {
                    Some(x) => *x,
                    None if b == a + 1 => (DESCONOCIDA, self.nunca),
                    None => continue,
                };
                if mejor[a].0 + x > mejor[b].0 {
                    mejor[b] = (mejor[a].0 + x, a, id);
                }
            }
        }
        let (mut v, mut b) = (vec![], n);
        while b > 0 {
            v.push(mejor[b].2);
            b = mejor[b].1;
        }
        v.reverse();
        // Varias letras desconocidas seguidas son una sola.
        v.dedup_by(|a, b| *a == DESCONOCIDA && *b == DESCONOCIDA);
        sale.extend(v);
    }

    fn de(&self, texto: &str) -> Vec<i32> {
        let t: String = format!("query: {}", texto.to_lowercase()).nfkc().filter(|c| !c.is_control() || c.is_whitespace()).collect();
        let mut v = vec![EMPIEZA];
        for p in t.split_whitespace() {
            self.palabra(&format!("▁{p}"), &mut v);
        }
        let mut v: Vec<i32> = v.into_iter().take(LARGO - 1).collect();
        v.push(TERMINA);
        v
    }
}

pub struct Lector {
    modelo: Model,
    piezas: Piezas,
    temas: Vec<String>,
}

impl Lector {
    pub fn abrir(carpeta: &Path) -> Result<Self, Falla> {
        let piezas = Piezas::leer(&std::fs::read_to_string(carpeta.join("piezas.txt"))?)?;
        let temas: Vec<String> = std::fs::read_to_string(carpeta.join("temas.txt"))?.lines().map(str::to_owned).collect();
        let lector = Self { modelo: ModelOptions::with_all_ops().prepack_weights(true).load_file(carpeta.join("entender.onnx"))?, piezas, temas };
        // Uno a medio copiar o de otra tanda se descubre aquí, no con un cliente.
        lector.leer("hola")?;
        Ok(lector)
    }

    pub fn temas(&self) -> &[String] {
        &self.temas
    }

    pub fn piezas(&self, texto: &str) -> Vec<i32> {
        self.piezas.de(texto)
    }

    /// Los temas posibles, del más al menos probable, con su certeza (suman uno).
    pub fn leer(&self, texto: &str) -> Result<Vec<(&str, f32)>, Falla> {
        let ids = self.piezas.de(texto);
        let n = ids.len();
        let (ids, mira) = (NdTensor::from_data([1, n], ids), NdTensor::from_data([1, n], vec![1i32; n]));
        let m = &self.modelo;
        let mut entra = vec![(m.node_id("input_ids")?, ids.view().into()), (m.node_id("attention_mask")?, mira.view().into())];
        // Desde la cuarta ronda el modelo distingue lo que escribió el cliente de lo que se dijo antes. Aquí se le da solo lo del cliente.
        if let Ok(suyo) = m.node_id("suyo") {
            entra.push((suyo, mira.view().into()));
        }
        let [sale] = m.run_n(entra, [m.node_id("temas")?], None)?;
        let sale: Tensor<f32> = sale.try_into()?;
        let z = sale.to_vec();
        if z.len() != self.temas.len() || z.iter().any(|x| !x.is_finite()) {
            return Err("El modelo y sus temas no son de la misma tanda".into());
        }
        let m = z.iter().copied().fold(f32::MIN, f32::max);
        let suma: f32 = z.iter().map(|x| (x - m).exp()).sum();
        let mut v: Vec<(&str, f32)> = self.temas.iter().map(String::as_str).zip(z.iter().map(|x| (x - m).exp() / suma)).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        Ok(v)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn piezas() -> Piezas {
        Piezas::leer("<s>\t0\n<pad>\t0\n</s>\t0\n<unk>\t0\n▁\t-4\n▁fo\t-6\ntos\t-6\n▁fotos\t-9\nf\t-8\no\t-7\nt\t-7\ns\t-5\n▁query:\t-5").unwrap()
    }

    #[test]
    fn toma_el_camino_mas_probable_y_no_el_primero() {
        let p = piezas();
        // Entera cuesta 9; en dos pedazos, 12.
        assert_eq!(p.de("FOTOS"), [EMPIEZA, 12, 7, TERMINA]);
        assert_eq!(p.de("fotoss"), [EMPIEZA, 12, 7, 11, TERMINA]);
    }

    #[test]
    fn lo_que_no_conoce_cuenta_una_vez_y_lo_largo_se_corta() {
        let p = piezas();
        assert_eq!(p.de("🚗🚗🚗"), [EMPIEZA, 12, 4, DESCONOCIDA, TERMINA]);
        assert_eq!(p.de(""), [EMPIEZA, 12, TERMINA]);
        let v = p.de(&"fotos ".repeat(200));
        assert_eq!((v.len(), v[0], v[63]), (64, EMPIEZA, TERMINA));
    }

    #[test]
    fn sin_modelo_lo_dice() {
        assert!(Lector::abrir(Path::new("no-existe")).is_err());
        assert!(Piezas::leer("").is_err());
        assert!(Piezas::leer("sin puntaje").is_err());
    }
}
