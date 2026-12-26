//! Notas de voz a texto, en esta PC y sin mandar el audio a nadie. Usa Parakeet TDT 0.6B v3, de NVIDIA (CC-BY-4.0), un
//! modelo ya entrenado; leer el audio, el espectro y la escritura son de aquí. Por qué este: `docs/VOZ.md`.
//!
//! Devuelve también cuánta certeza tiene: quien lo use decide si alcanza para contestar.

mod siete_bits;

use std::error::Error;
use std::path::Path;

use opus_decoder::OpusDecoder;
use rten::{Model, ModelOptions};
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, Tensor};
use rustfft::{FftPlanner, num_complex::Complex};

pub type Falla = Box<dyn Error>;

/// Lo que el modelo espera: 16 000 muestras por segundo.
const RITMO: usize = 16_000;
/// Una nota larga se escucha por trozos. De 30 segundos el modelo se pasaba al inglés a mitad de camino y se perdía hasta un tercio de lo dicho;
/// de 8, casi nunca (medido con notas reales, 23-dic: `docs/VOZ.md`). También usa menos memoria: crece con lo que dura cada trozo.
const TROZO: usize = 8 * RITMO;
/// Con menos certeza que esto, un trozo se vuelve a oír en dos mitades y se queda lo que salga mejor.
const DUDOSO: f32 = 0.8;
/// Un momento cada 10 ms, mirando 25 ms.
const SALTO: usize = 160;
const VENTANA: usize = 400;
const FFT: usize = 512;
const BANDAS: usize = 128;
/// Una nota más larga la oye una persona: transcribirla ocuparía la PC varios minutos. Un cliente explicó en cuatro lo que esperaba de su compra,
/// y con el límite en tres nadie lo leyó (23-dic).
pub const MAXIMO_SEGUNDOS: usize = 480;

/// Los archivos del modelo, dentro de su carpeta.
const OYE: &str = "encoder-model.int8.onnx";
const ESCRIBE: &str = "decoder_joint-model.int8.onnx";
const PALABRAS: &str = "vocab.txt";

/// Los paquetes de un archivo OGG. No mira en qué orden dicen ir las páginas: al pausar una grabación, WhatsApp marca un
/// principio en medio del audio.
fn paquetes(d: &[u8]) -> Vec<Vec<u8>> {
    let (mut v, mut medio, mut i) = (vec![], vec![], 0);
    // Cada página: 27 bytes fijos, el largo de cada trozo y los trozos. Uno de 255 sigue en el siguiente.
    while let Some(cabeza) = d.get(i..i + 27).filter(|c| c.starts_with(b"OggS")) {
        let trozos = i + 27..i + 27 + usize::from(cabeza[26]);
        let mut desde = trozos.end;
        for n in d.get(trozos).unwrap_or_default() {
            let hasta = desde + usize::from(*n);
            let Some(t) = d.get(desde..hasta) else { return v };
            medio.extend_from_slice(t);
            desde = hasta;
            if *n < 255 {
                v.push(std::mem::take(&mut medio));
            }
        }
        i = desde;
    }
    v
}

/// Lo hablado en un archivo OGG con Opus, el formato de las notas de voz, en un solo canal.
pub fn decodificar(datos: &[u8]) -> Result<Vec<f32>, Falla> {
    let paquetes = paquetes(datos);
    let cabeza = paquetes.first().filter(|c| c.starts_with(b"OpusHead") && c.len() >= 19).ok_or("No es una nota de voz")?;
    let canales = usize::from(cabeza[9]);
    if !(1..=2).contains(&canales) {
        return Err("El audio tiene demasiados canales".into());
    }
    // El principio trae un relleno que no es sonido, contado a 48 000.
    let relleno = usize::from(u16::from_le_bytes([cabeza[10], cabeza[11]])) / 3;
    let mut d = OpusDecoder::new(RITMO as u32, canales)?;
    let mut tramo = vec![0f32; d.max_frame_size_per_channel() * canales];
    let mut v: Vec<f32> = vec![];
    let mut malos = 0;
    for p in paquetes.iter().filter(|p| !p.is_empty() && !p.starts_with(b"OpusHead") && !p.starts_with(b"OpusTags")) {
        // Al cortar, el teléfono puede dejar un paquete vacío. Se salta: solo si fueran muchos el audio está dañado.
        let n = match d.decode_float(p, &mut tramo, false) {
            Ok(n) => n,
            Err(_) if malos <= paquetes.len() / 50 => {
                malos += 1;
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        v.extend(tramo[..n * canales].chunks_exact(canales).map(|c| c.iter().sum::<f32>() / canales as f32));
        if v.len() > MAXIMO_SEGUNDOS * RITMO {
            return Err("Es demasiado largo".into());
        }
    }
    v.drain(..relleno.min(v.len()));
    if v.len() < RITMO / 5 {
        return Err("Casi no tiene sonido".into());
    }
    Ok(v)
}

/// Filtros que agrupan las frecuencias como las oye una persona: una fila por banda.
fn filtros() -> Vec<Vec<f32>> {
    // Escala de Slaney: lineal hasta 1000 Hz y logarítmica después.
    let (paso, quiebre) = (200.0 / 3.0, 15.0);
    let log = 6.4f64.ln() / 27.0;
    let a_hz = |m: f64| if m < quiebre { m * paso } else { 1000.0 * ((m - quiebre) * log).exp() };
    let tope = quiebre + (8000f64 / 1000.0).ln() / log;
    let puntos: Vec<f64> = (0..BANDAS + 2).map(|i| a_hz(tope * i as f64 / (BANDAS + 1) as f64)).collect();
    (0..BANDAS)
        .map(|b| {
            let (i, c, f) = (puntos[b], puntos[b + 1], puntos[b + 2]);
            (0..=FFT / 2)
                .map(|k| {
                    let hz = k as f64 * RITMO as f64 / FFT as f64;
                    (((hz - i) / (c - i)).min((f - hz) / (f - c)).max(0.0) * 2.0 / (f - i)) as f32
                })
                .collect()
        })
        .collect()
}

/// Energía por banda y momento, en una fila por banda: cada una con media 0 y desviación 1.
fn espectro(audio: &[f32]) -> NdTensor<f32, 3> {
    let ventana: Vec<f32> = (0..VENTANA).map(|i| (std::f32::consts::PI * i as f32 / (VENTANA - 1) as f32).sin().powi(2)).collect();
    // Realza los agudos. Fuera del audio hay silencio.
    let toma = |i: isize| {
        let x = |i: isize| usize::try_from(i).ok().and_then(|i| audio.get(i)).copied().unwrap_or(0.0);
        if i < audio.len() as isize { x(i) - 0.97 * x(i - 1) } else { 0.0 }
    };
    let plan = FftPlanner::<f32>::new().plan_fft_forward(FFT);
    let filtros = filtros();
    let margen = (FFT - VENTANA) / 2;
    let momentos = audio.len() / SALTO;
    let mut mel = vec![0f32; BANDAS * momentos];
    let mut b = vec![Complex::default(); FFT];
    for t in 0..momentos {
        b.fill(Complex::default());
        for (k, v) in ventana.iter().enumerate() {
            // Cada ventana va centrada en su momento.
            b[margen + k] = Complex::new(toma((t * SALTO + margen + k) as isize - (FFT / 2) as isize) * v, 0.0);
        }
        plan.process(&mut b);
        for (banda, f) in filtros.iter().enumerate() {
            let x: f32 = f.iter().zip(&b).map(|(w, x)| w * x.norm_sqr()).sum();
            mel[banda * momentos + t] = (x + 2f32.powi(-24)).ln();
        }
    }
    for fila in mel.chunks_exact_mut(momentos) {
        let media = fila.iter().sum::<f32>() / momentos as f32;
        let varianza = fila.iter().map(|x| (x - media).powi(2)).sum::<f32>() / (momentos - 1) as f32;
        for x in fila.iter_mut() {
            *x = (*x - media) / (varianza.sqrt() + 1e-5);
        }
    }
    NdTensor::from_data([1, BANDAS, momentos], mel)
}

/// El momento más callado entre esos dos, para no cortar una palabra.
fn callado(audio: &[f32], desde: usize, hasta: usize) -> usize {
    let tramo = RITMO / 10;
    (desde..hasta - tramo).step_by(tramo / 2).min_by_key(|i| (audio[*i..i + tramo].iter().map(|x| x * x).sum::<f32>() * 1e6) as u64).map_or(hasta, |i| i + tramo / 2)
}

/// Dónde partir una nota larga: en lo más callado del final de cada trozo.
fn trozos(audio: &[f32], largo: usize) -> Vec<&[f32]> {
    let mut v = vec![];
    let mut resto = audio;
    while resto.len() > largo {
        let (a, b) = resto.split_at(callado(resto, largo - (largo * 2 / 5).min(6 * RITMO), largo));
        v.push(a);
        resto = b;
    }
    v.push(resto);
    v
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Oido {
    pub texto: String,
    /// De 0 a 1: la probabilidad que el modelo le da, en promedio, a cada pedazo de palabra.
    pub certeza: f32,
}

/// Cuánta certeza hay en conjunto: una palabra muy dudosa pesa más que diez seguras.
fn certeza(notas: &[f32]) -> f32 {
    if notas.is_empty() { 0.0 } else { (notas.iter().map(|p| p.max(1e-6).ln()).sum::<f32>() / notas.len() as f32).exp() }
}

/// La posición del mayor y la probabilidad que le toca.
fn mayor(v: &[f32]) -> (usize, f32) {
    let (i, m) = v.iter().copied().enumerate().fold((0, f32::MIN), |a, b| if b.1 > a.1 { b } else { a });
    (i, 1.0 / v.iter().map(|x| (x - m).exp()).sum::<f32>())
}

/// Abre un modelo. La primera vez lo deja convertido en el disco, en el lugar del original y con el mismo tamaño: así la
/// biblioteca lo lee por partes y no hacen falta dos copias en memoria.
fn abrir_modelo(ruta: &Path) -> Result<Model, Falla> {
    let listo = ruta.with_extension("7bits.onnx");
    if !listo.exists() {
        let mut d = std::fs::read(ruta)?;
        siete_bits::pasar(&mut d).ok_or("El modelo no se entiende")?;
        let medias = ruta.with_extension("a-medias");
        std::fs::write(&medias, d)?;
        std::fs::rename(&medias, &listo)?;
        std::fs::remove_file(ruta)?;
    }
    Ok(ModelOptions::with_all_ops().load_file(&listo)?)
}

/// Palabras inglesas enteras del vocabulario con las que no empieza ninguna española. El modelo sabe 25 idiomas y no se le puede decir cuál se habla: con ruido o con prisa se pasa al inglés.
const INGLESAS: [&str; 16] = [" the", " that", " you", " have", " with", " this", " they", " there", " what", " your", " how", " was", " my", " know", " yeah", " because"];

pub struct Oyente {
    /// Los pedazos de [`INGLESAS`].
    vetados: Vec<usize>,
    oye: Model,
    escribe: Model,
    palabras: Vec<String>,
}

impl Oyente {
    /// Ocupa cerca de 1 GB mientras existe.
    pub fn abrir(carpeta: &Path) -> Result<Self, Falla> {
        let mut palabras: Vec<String> = vec![];
        for l in std::fs::read_to_string(carpeta.join(PALABRAS))?.lines() {
            let (p, n) = l.rsplit_once(' ').ok_or("vocab.txt no es válido")?;
            let n: usize = n.parse()?;
            palabras.resize(palabras.len().max(n + 1), String::new());
            palabras[n] = p.replace('▁', " ");
        }
        let vetados = (0..palabras.len()).filter(|i| INGLESAS.contains(&palabras[*i].as_str())).collect();
        Ok(Self { vetados, oye: abrir_modelo(&carpeta.join(OYE))?, escribe: abrir_modelo(&carpeta.join(ESCRIBE))?, palabras })
    }

    pub fn escuchar(&self, audio: &[f32]) -> Result<Oido, Falla> {
        self.escuchar_en(audio, TROZO)
    }

    /// Lo mismo, en trozos de hasta `largo` muestras: para medir cuál conviene.
    pub fn escuchar_en(&self, audio: &[f32], largo: usize) -> Result<Oido, Falla> {
        let (mut texto, mut notas) = (String::new(), vec![]);
        for t in trozos(audio, largo).into_iter().filter(|t| t.len() >= RITMO / 5) {
            let (mut ids, mut n) = self.trozo(t)?;
            // Suele ser que se pasó al inglés: con menos por delante vuelve al español.
            if certeza(&n) < DUDOSO && t.len() > 3 * RITMO {
                let (a, b) = t.split_at(callado(t, t.len() / 3, t.len() * 2 / 3));
                let (mut a, b) = (self.trozo(a)?, self.trozo(b)?);
                a.0.extend(b.0);
                a.1.extend(b.1);
                if certeza(&a.1) > certeza(&n) {
                    (ids, n) = a;
                }
            }
            let dicho: String = ids.iter().map(|i| self.palabras[*i].as_str()).collect();
            if !texto.is_empty() {
                texto.push(' ');
            }
            texto += dicho.trim();
            notas.extend(n);
        }
        Ok(Oido { texto: texto.trim().to_owned(), certeza: certeza(&notas) })
    }

    /// Escribe lo que oye. Si salió inglés, lo vuelve a escribir sin permitírselo: aquí nadie lo habla.
    fn trozo(&self, audio: &[f32]) -> Result<(Vec<usize>, Vec<f32>), Falla> {
        let (oido, total) = self.oir(audio)?;
        let r = self.escribir(&oido, total, &[])?;
        if r.0.iter().any(|i| self.vetados.contains(i)) { self.escribir(&oido, total, &self.vetados) } else { Ok(r) }
    }

    fn oir(&self, audio: &[f32]) -> Result<(NdTensor<f32, 3>, usize), Falla> {
        let mel = espectro(audio);
        let largo = NdTensor::from_data([1], vec![mel.size(2) as i32]);
        let o = &self.oye;
        let [oido, cuantos] = o.run_n(
            [(o.node_id("audio_signal")?, mel.view().into()), (o.node_id("length")?, largo.view().into())].into(),
            [o.node_id("outputs")?, o.node_id("encoded_lengths")?],
            None,
        )?;
        let oido: NdTensor<f32, 3> = oido.try_into()?;
        let cuantos: Tensor<i32> = cuantos.try_into()?;
        let total = (cuantos.iter().next().copied().unwrap_or(0) as usize).min(oido.size(2));
        Ok((oido, total))
    }

    /// Avanza por lo oído escribiendo pedazos de palabra, cada uno con su certeza. Los `vetados` no los escribe.
    fn escribir(&self, oido: &NdTensor<f32, 3>, total: usize, vetados: &[usize]) -> Result<(Vec<usize>, Vec<f32>), Falla> {
        let e = &self.escribe;
        let entra = [e.node_id("encoder_outputs")?, e.node_id("targets")?, e.node_id("target_length")?, e.node_id("input_states_1")?, e.node_id("input_states_2")?];
        let sale = [e.node_id("outputs")?, e.node_id("output_states_1")?, e.node_id("output_states_2")?];
        let nada = self.palabras.len() - 1;
        let uno = NdTensor::from_data([1], vec![1i32]);
        let (mut h, mut c) = (Tensor::<f32>::zeros(&[2, 1, 640]), Tensor::<f32>::zeros(&[2, 1, 640]));
        let (mut ids, mut notas, mut t, mut seguidas) = (vec![], vec![], 0, 0);
        while t < total {
            let momento = NdTensor::from_data([1, oido.size(1), 1], (0..oido.size(1)).map(|i| oido[[0, i, t]]).collect::<Vec<_>>());
            let ultimo = NdTensor::from_data([1, 1], vec![*ids.last().unwrap_or(&nada) as i32]);
            let [s, h2, c2] = e.run_n(
                [(entra[0], momento.view().into()), (entra[1], ultimo.view().into()), (entra[2], uno.view().into()), (entra[3], h.view().into()), (entra[4], c.view().into())].into(),
                sale,
                None,
            )?;
            let s: Tensor<f32> = s.try_into()?;
            let mut s = s.to_vec();
            for i in vetados {
                s[*i] = f32::NEG_INFINITY;
            }
            let (id, p) = mayor(&s[..=nada]);
            let mut salto = mayor(&s[nada + 1..]).0;
            if id != nada {
                ids.push(id);
                notas.push(p);
                (h, c) = (h2.try_into()?, c2.try_into()?);
                seguidas += 1;
            }
            if salto == 0 && (id == nada || seguidas >= 10) {
                salto = 1;
            }
            if salto > 0 {
                seguidas = 0;
            }
            t += salto;
        }
        Ok((ids, notas))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lo_vetado_no_se_escoge_y_ninguna_palabra_de_aqui_empieza_asi() {
        let (i, p) = mayor(&[1.0, f32::NEG_INFINITY, 3.0]);
        assert!(i == 2 && p > 0.8 && p <= 1.0);
        for x in ["twingo", "toyota", "wingle", "trae", "yaris", "hay", "tiene", "muy", "matricula", "kia"] {
            assert!(INGLESAS.iter().all(|y| !x.starts_with(y.trim())), "{x}");
        }
    }

    #[test]
    fn un_tono_cae_en_su_banda() {
        let f = filtros();
        assert!(f.len() == BANDAS && f.iter().all(|b| b.iter().any(|x| *x > 0.0)));
        // Medio segundo de 1000 Hz y medio de silencio.
        let tono: Vec<f32> = (0..RITMO).map(|i| if i < RITMO / 2 { (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / RITMO as f32).sin() * 0.5 } else { 0.0 }).collect();
        let e = espectro(&tono);
        assert_eq!(e.shape(), [1, BANDAS, 100]);
        let banda = (0..BANDAS).max_by(|a, b| f[*a][1000 * FFT / RITMO].total_cmp(&f[*b][1000 * FFT / RITMO])).unwrap();
        assert!(e[[0, banda, 25]] > 0.9 && e[[0, banda, 75]] < -0.9, "{} {}", e[[0, banda, 25]], e[[0, banda, 75]]);
    }

    #[test]
    fn una_nota_larga_se_parte_donde_hay_silencio() {
        let mut a = vec![0.3f32; 50 * RITMO];
        a[27 * RITMO..27 * RITMO + RITMO / 2].fill(0.0);
        let v = trozos(&a, 30 * RITMO);
        assert_eq!(v.len(), 2);
        assert!((27 * RITMO..27 * RITMO + RITMO / 2).contains(&v[0].len()));
        assert_eq!(v.iter().map(|x| x.len()).sum::<usize>(), a.len(), "no se pierde nada");
        assert_eq!(trozos(&a[..30 * RITMO], 30 * RITMO).len(), 1);
        // Por defecto, de ocho en ocho: ninguno más largo, y se corta donde calla.
        a[6 * RITMO..6 * RITMO + RITMO / 2].fill(0.0);
        let v = trozos(&a, TROZO);
        assert!((6 * RITMO..6 * RITMO + RITMO / 2).contains(&v[0].len()) && v.iter().all(|x| x.len() <= TROZO));
        assert_eq!(v.iter().map(|x| x.len()).sum::<usize>(), a.len());
        assert!(certeza(&[0.99, 0.99, 0.2]) < 0.7 && certeza(&[]) == 0.0);
    }

    /// Una página con estos paquetes, todos de menos de 255 bytes.
    fn pagina(marca: u8, v: &[&[u8]]) -> Vec<u8> {
        let mut p = b"OggS\0".to_vec();
        p.push(marca);
        p.extend([0; 20]);
        p.push(v.len() as u8);
        p.extend(v.iter().map(|x| x.len() as u8));
        p.extend(v.concat());
        p
    }

    #[test]
    fn una_nota_pausada_se_lee_entera() {
        let cabeza = b"OpusHead\x01\x01\x00\x00\x80\xbb\x00\x00\x00\x00\x00";
        // Un paquete Opus de 20 ms de silencio.
        let silencio: &[u8] = &[0xf8, 0xff, 0xfe];
        let mitad = [silencio; 10];
        // La segunda mitad vuelve a decir que es el principio.
        let nota = [pagina(2, &[cabeza]), pagina(0, &[b"OpusTags"]), pagina(0, &mitad), pagina(2, &mitad)].concat();
        assert_eq!(decodificar(&nota).unwrap().len(), 20 * RITMO / 50);
        // Sin los últimos 5 bytes faltan dos paquetes de tres.
        assert_eq!(decodificar(&nota[..nota.len() - 5]).unwrap().len(), 18 * RITMO / 50, "cortada, vale lo que llegó");
    }

    #[test]
    fn un_paquete_vacio_al_final_no_pierde_el_audio() {
        let cabeza = b"OpusHead\x01\x01\x00\x00\x80\xbb\x00\x00\x00\x00\x00";
        let silencio: &[u8] = &[0xf8, 0xff, 0xfe];
        let nota = |malos: usize| [pagina(2, &[cabeza]), pagina(0, &[silencio; 20]), pagina(4, &vec![&[0x69u8][..]; malos])].concat();
        assert_eq!(decodificar(&nota(1)).unwrap().len(), 20 * RITMO / 50);
        assert!(decodificar(&nota(9)).is_err(), "con muchos, está dañado");
    }

    #[test]
    fn un_paquete_puede_seguir_en_otra_pagina() {
        let mut d = b"OggS".to_vec();
        d.extend([0; 22]);
        d.extend([1, 255]);
        d.extend([7; 255]);
        d.extend(pagina(1, &[&[8; 3], &[9]]));
        assert_eq!(paquetes(&d).iter().map(Vec::len).collect::<Vec<_>>(), [258, 1]);
    }

    #[test]
    fn lo_que_no_es_una_nota_de_voz_se_rechaza() {
        for x in [&b""[..], b"OggS", b"RIFF0000WAVEfmt ", &[0; 400]] {
            assert!(decodificar(x).is_err());
        }
    }
}
