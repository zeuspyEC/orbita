//! Arma las respuestas que se proponen a quien atiende. No envía, no guarda y no inventa: solo une las del negocio.

use std::collections::BTreeMap;

use orbita_datos::respuestas::Respuesta;
use orbita_intenciones::Intencion;

/// Más temas en una sola respuesta suenan a máquina; los demás quedan a la vista para quien atiende.
const TEMAS: usize = 2;
const ALTERNATIVAS: usize = 3;

/// De qué debe hablar la respuesta. El saludo solo cuenta si el cliente no pidió nada más.
pub fn temas(intenciones: &[Intencion]) -> Vec<&'static str> {
    let social = intenciones.iter().all(|i| i.es_social());
    intenciones.iter().filter(|i| social || !i.es_social()).map(|i| i.texto()).collect()
}

/// Hasta tres alternativas distintas, en el orden en que se pidieron los temas.
pub fn armar(temas: &[&str], respuestas: &[Respuesta]) -> Vec<String> {
    let por_tema: Vec<Vec<&str>> = temas
        .iter()
        .map(|t| respuestas.iter().filter(|r| r.tema == *t).map(|r| r.texto.as_str()).collect::<Vec<_>>())
        .filter(|v| !v.is_empty())
        .take(TEMAS)
        .collect();
    let cuantas = por_tema.iter().map(Vec::len).max().unwrap_or(0).min(ALTERNATIVAS);
    let mut v: Vec<String> = vec![];
    for k in 0..cuantas {
        let mut partes: Vec<&str> = vec![];
        for t in &por_tema {
            let p = t[k % t.len()];
            if !partes.contains(&p) {
                partes.push(p);
            }
        }
        let texto = partes.join(" ");
        if !v.contains(&texto) {
            v.push(texto);
        }
    }
    v
}

/// `{"tema": ["texto", …]}`. Rechaza el archivo entero si un tema no existe.
pub fn leer(json: &str) -> Result<Vec<(String, String)>, String> {
    let m: BTreeMap<String, Vec<String>> = serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    if let Some(t) = m.keys().find(|t| Intencion::leer(t).is_none()) {
        let hay: Vec<_> = Intencion::TODAS.iter().map(|i| i.texto()).collect();
        return Err(format!("No existe el tema «{t}». Los que hay: {}", hay.join(", ")));
    }
    Ok(m.into_iter().flat_map(|(t, v)| v.into_iter().map(move |x| (t.clone(), x))).collect())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn r(tema: &str, texto: &str) -> Respuesta {
        Respuesta { id: 0, tema: tema.into(), texto: texto.into() }
    }

    #[test]
    fn el_saludo_no_tapa_lo_que_pidio() {
        use Intencion::*;
        assert_eq!(temas(&[Saludo, Precio, Cortesia]), ["precio"]);
        assert_eq!(temas(&[Saludo]), ["saludo"]);
        assert!(temas(&[]).is_empty());
    }

    #[test]
    fn une_dos_temas_y_no_repite() {
        let v = [r("precio", "P1"), r("precio", "P2"), r("fotos", "F1"), r("visita", "V1"), r("visita", "V2"), r("visita", "V3"), r("visita", "V4")];
        assert_eq!(armar(&["precio", "fotos", "visita"], &v), ["P1 F1", "P2 F1"], "el tercer tema no entra");
        assert_eq!(armar(&["garantia", "visita"], &v), ["V1", "V2", "V3"], "un tema sin respuesta no ocupa lugar");
        assert_eq!(armar(&["fotos"], &v), ["F1"]);
        assert!(armar(&["garantia"], &v).is_empty() && armar(&[], &v).is_empty());
        // Dos temas con la misma frase la dicen una vez.
        assert_eq!(armar(&["a", "b"], &[r("a", "X"), r("b", "X")]), ["X"]);
    }

    #[test]
    fn lee_el_archivo_y_rechaza_temas_desconocidos() {
        assert_eq!(leer("\u{feff}{\"precio\": [\"A\", \"B\"]}").unwrap().len(), 2);
        assert!(leer("{\"presio\": [\"A\"]}").unwrap_err().contains("presio"));
        assert!(leer("[]").is_err());
    }
}
