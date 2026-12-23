//! El lector de texto de Windows (Windows.Media.Ocr).

use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
use windows::core::{HSTRING, Result};

use crate::Renglon;

/// En español si está; si no, en el idioma de la PC: los números se leen igual.
fn motor() -> Result<OcrEngine> {
    for i in ["es-ES", "es-MX", "es"] {
        let i = Language::CreateLanguage(&HSTRING::from(i))?;
        if OcrEngine::IsLanguageSupported(&i)? {
            return OcrEngine::TryCreateFromLanguage(&i);
        }
    }
    OcrEngine::TryCreateFromUserProfileLanguages()
}

pub fn leer(imagen: &[u8]) -> Result<Vec<Renglon>> {
    let datos = InMemoryRandomAccessStream::new()?;
    let escribe = DataWriter::CreateDataWriter(&datos)?;
    escribe.WriteBytes(imagen)?;
    escribe.StoreAsync()?.join()?;
    escribe.DetachStream()?;
    datos.Seek(0)?;
    let foto = BitmapDecoder::CreateAsync(&datos)?.join()?.GetSoftwareBitmapAsync()?.join()?;
    let foto = SoftwareBitmap::ConvertWithAlpha(&foto, BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied)?;
    let (ancho, alto) = (foto.PixelWidth()? as f32, foto.PixelHeight()? as f32);
    let leido = motor()?.RecognizeAsync(&foto)?.join()?;
    let mut v = vec![];
    for l in leido.Lines()? {
        let mut r = Renglon { texto: l.Text()?.to_string(), izquierda: 1.0, arriba: 1.0, ..Default::default() };
        for p in l.Words()? {
            let c = p.BoundingRect()?;
            r.izquierda = r.izquierda.min(c.X / ancho);
            r.derecha = r.derecha.max((c.X + c.Width) / ancho);
            r.arriba = r.arriba.min(c.Y / alto);
            r.abajo = r.abajo.max((c.Y + c.Height) / alto);
        }
        v.push(r);
    }
    v.sort_by(|a, b| a.arriba.total_cmp(&b.arriba));
    Ok(v)
}
