//! Lector del archivo de texto que genera «Exportar chat» de WhatsApp (D-03).
//!
//! El archivo no trae identificadores, zona horaria ni el orden de día y mes. Nada de eso se supone:
//! la fecha queda como hora local y, si el orden es ambiguo, hay que indicarlo.
//!
//! Límite conocido: un aviso del sistema que contenga «: » no se distingue de un mensaje.

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orden {
    DiaMes,
    MesDia,
}

/// Fecha y hora tal como las mostraba el teléfono, sin zona horaria.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FechaLocal {
    pub ano: u16,
    pub mes: u8,
    pub dia: u8,
    pub hora: u8,
    pub minuto: u8,
    /// Android no lo exporta.
    pub segundo: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exportado {
    pub fecha: FechaLocal,
    /// `None` en los avisos del sistema.
    pub autor: Option<String>,
    pub texto: String,
    /// Nombre del archivo que acompaña al mensaje dentro del .zip.
    pub adjunto: Option<String>,
    /// Puesto entre mensajes iguales de la misma fecha: dos «ok» seguidos son dos mensajes.
    pub repeticion: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorExportado {
    /// Ninguna línea tiene el formato esperado.
    FormatoDesconocido,
    /// Todas las fechas valen de las dos formas: lo decide una persona.
    OrdenAmbiguo,
    /// Hay fechas que se contradicen entre sí o con el orden indicado.
    FechaInvalida { linea: usize },
}

struct Cabecera<'a> {
    partes: [u16; 3],
    hora: u8,
    minuto: u8,
    segundo: Option<u8>,
    resto: &'a str,
}

fn es_marca(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{feff}')
}

fn numeros<const N: usize>(t: &str, separadores: &[char]) -> Option<Vec<u16>> {
    let v: Option<Vec<u16>> = t
        .split(separadores)
        .map(|n| (!n.is_empty() && n.len() <= 4 && n.bytes().all(|b| b.is_ascii_digit())).then(|| n.parse().ok())?)
        .collect();
    v.filter(|v| v.len() <= N)
}

/// Lee «19/12/26, 10:44 p. m.» y devuelve sus números.
fn fecha_hora(t: &str) -> Option<([u16; 3], u8, u8, Option<u8>)> {
    let (fecha, hora) = t.split_once([',', ' '])?;
    let partes: [u16; 3] = numeros::<3>(fecha, &['/', '.', '-'])?.try_into().ok()?;
    let hora = hora.trim().to_lowercase();
    let corte = hora.find(|c: char| !c.is_ascii_digit() && c != ':').unwrap_or(hora.len());
    let (reloj, mitad) = hora.split_at(corte);
    let r = numeros::<3>(reloj, &[':'])?;
    if r.len() < 2 {
        return None;
    }
    let mitad: String = mitad.chars().filter(|c| c.is_alphabetic()).collect();
    let mut h = r[0];
    match mitad.as_str() {
        "" => {}
        "am" | "pm" if !(1..=12).contains(&h) => return None,
        "am" => h %= 12,
        "pm" => h = h % 12 + 12,
        _ => return None,
    }
    let s = r.get(2).copied();
    if h > 23 || r[1] > 59 || s.is_some_and(|s| s > 59) {
        return None;
    }
    Some((partes, h as u8, r[1] as u8, s.map(|s| s as u8)))
}

fn cabecera(linea: &str) -> Option<Cabecera<'_>> {
    let l = linea.trim_start_matches(es_marca);
    let (fecha, resto) = match l.strip_prefix('[') {
        Some(l) => l.split_once("] ")?,
        None => l.split_once(" - ")?,
    };
    let (partes, hora, minuto, segundo) = fecha_hora(fecha)?;
    Some(Cabecera { partes, hora, minuto, segundo, resto })
}

fn dias_del_mes(ano: u16, mes: u16) -> u16 {
    match mes {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if ano.is_multiple_of(4) && (!ano.is_multiple_of(100) || ano.is_multiple_of(400)) => 29,
        2 => 28,
        _ => 0,
    }
}

fn fecha_de(c: &Cabecera, orden: Orden) -> Option<FechaLocal> {
    let [a, b, ano] = c.partes;
    let (dia, mes) = if orden == Orden::DiaMes { (a, b) } else { (b, a) };
    let ano = if ano < 100 { 2000 + ano } else { ano };
    if dia == 0 || dia > dias_del_mes(ano, mes) {
        return None;
    }
    Some(FechaLocal { ano, mes: mes as u8, dia: dia as u8, hora: c.hora, minuto: c.minuto, segundo: c.segundo })
}

fn adjunto(texto: &str) -> Option<String> {
    let t = texto.lines().next()?.trim_matches(es_marca).trim();
    let nombre = ["(archivo adjunto)", "(file attached)"]
        .iter()
        .find_map(|m| t.strip_suffix(m))
        .or_else(|| ["<adjunto: ", "<attached: "].iter().find_map(|m| t.strip_prefix(m)?.strip_suffix('>')))?;
    let nombre = nombre.trim_matches(es_marca).trim();
    // Un nombre con ruta podría apuntar fuera del .zip.
    (!nombre.is_empty() && !nombre.contains(['/', '\\', ':']) && nombre != "..").then(|| nombre.to_owned())
}

/// Orden de día y mes según las propias fechas. Nunca adivina.
pub fn detectar_orden(texto: &str) -> Result<Orden, ErrorExportado> {
    let (mut alguna, mut dia_mes, mut mes_dia) = (false, true, true);
    for (n, linea) in texto.lines().enumerate() {
        if let Some(c) = cabecera(linea) {
            alguna = true;
            dia_mes &= fecha_de(&c, Orden::DiaMes).is_some();
            mes_dia &= fecha_de(&c, Orden::MesDia).is_some();
            if !dia_mes && !mes_dia {
                return Err(ErrorExportado::FechaInvalida { linea: n + 1 });
            }
        }
    }
    match (alguna, dia_mes, mes_dia) {
        (false, ..) => Err(ErrorExportado::FormatoDesconocido),
        (_, true, false) => Ok(Orden::DiaMes),
        (_, false, true) => Ok(Orden::MesDia),
        _ => Err(ErrorExportado::OrdenAmbiguo),
    }
}

pub fn leer(texto: &str, orden: Orden) -> Result<Vec<Exportado>, ErrorExportado> {
    let mut mensajes: Vec<Exportado> = vec![];
    for (n, linea) in texto.lines().enumerate() {
        match cabecera(linea) {
            Some(c) => {
                let fecha = fecha_de(&c, orden).ok_or(ErrorExportado::FechaInvalida { linea: n + 1 })?;
                let (autor, cuerpo) = match c.resto.split_once(": ") {
                    Some((a, t)) => (Some(a.trim_matches(es_marca).to_owned()), t),
                    None => (None, c.resto),
                };
                let texto = cuerpo.trim_start_matches(es_marca).to_owned();
                mensajes.push(Exportado { fecha, autor, texto, adjunto: None, repeticion: 0 });
            }
            // Sin cabecera es la continuación de un mensaje de varias líneas.
            None => match mensajes.last_mut() {
                Some(m) => {
                    m.texto.push('\n');
                    m.texto.push_str(linea);
                }
                None if linea.trim_matches(es_marca).trim().is_empty() => {}
                None => return Err(ErrorExportado::FormatoDesconocido),
            },
        }
    }
    if mensajes.is_empty() {
        return Err(ErrorExportado::FormatoDesconocido);
    }
    let mut vistos: HashMap<(FechaLocal, Option<String>, String), u32> = HashMap::new();
    for m in &mut mensajes {
        m.adjunto = adjunto(&m.texto);
        let veces = vistos.entry((m.fecha, m.autor.clone(), m.texto.clone())).or_default();
        m.repeticion = *veces;
        *veces += 1;
    }
    Ok(mensajes)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    // Textos inventados con el formato conocido. Falta comprobarlo con una exportación real.
    const ANDROID: &str = "19/12/26, 10:44 - Los mensajes están cifrados\n\
        19/12/26, 10:44 - Ana Pruebas: hola\nsegunda línea\n\n\
        19/12/26, 10:45 - Ana Pruebas: ok\n19/12/26, 10:45 - Ana Pruebas: ok\n\
        19/12/26, 22:01 - Vendedor: IMG-0001.jpg (archivo adjunto)\npie de foto";

    #[test]
    fn android_con_avisos_varias_lineas_repetidos_y_adjuntos() {
        assert_eq!(detectar_orden(ANDROID), Ok(Orden::DiaMes));
        let m = leer(ANDROID, Orden::DiaMes).unwrap();
        assert_eq!(m.len(), 5);
        assert_eq!(m[0].autor, None);
        assert_eq!(m[1].texto, "hola\nsegunda línea\n");
        assert_eq!((m[2].repeticion, m[3].repeticion), (0, 1));
        assert_eq!(m[4].adjunto.as_deref(), Some("IMG-0001.jpg"));
        assert_eq!((m[4].fecha.ano, m[4].fecha.mes, m[4].fecha.hora, m[4].fecha.segundo), (2026, 12, 22, None));
    }

    #[test]
    fn iphone_con_segundos_marcas_invisibles_y_doce_horas() {
        let t = "\u{200e}[12/31/26, 12:05:09\u{202f}a.\u{a0}m.] Ana: \u{200e}<adjunto: 0001-AUDIO.opus>\n\
                 [12/31/26, 1:05:09\u{202f}PM] Ana: listo";
        assert_eq!(detectar_orden(t), Ok(Orden::MesDia));
        let m = leer(t, Orden::MesDia).unwrap();
        assert_eq!((m[0].fecha.hora, m[0].fecha.segundo), (0, Some(9)));
        assert_eq!(m[0].adjunto.as_deref(), Some("0001-AUDIO.opus"));
        assert_eq!((m[1].fecha.hora, m[1].fecha.dia), (13, 31));
    }

    #[test]
    fn no_adivina_el_orden_ni_acepta_fechas_imposibles() {
        assert_eq!(detectar_orden("01/02/26, 10:00 - Ana: hola"), Err(ErrorExportado::OrdenAmbiguo));
        let mezcla = "13/01/26, 10:00 - A: x\n01/13/26, 10:00 - A: x";
        assert_eq!(detectar_orden(mezcla), Err(ErrorExportado::FechaInvalida { linea: 2 }));
        let bisiesto = leer("29/02/27, 10:00 - A: x", Orden::DiaMes);
        assert_eq!(bisiesto, Err(ErrorExportado::FechaInvalida { linea: 1 }));
        assert!(leer("29/02/28, 10:00 - A: x", Orden::DiaMes).is_ok());
    }

    #[test]
    fn un_texto_que_parece_fecha_no_corta_el_mensaje() {
        let m = leer("19/12/26, 10:44 - Ana: cita\n20/12 - a las 10\n99:99 - nada", Orden::DiaMes).unwrap();
        assert_eq!(m.len(), 1);
        assert!(m[0].texto.ends_with("99:99 - nada"));
    }

    #[test]
    fn otro_archivo_se_rechaza_y_un_adjunto_no_sale_de_la_carpeta() {
        assert_eq!(leer("cualquier cosa", Orden::DiaMes), Err(ErrorExportado::FormatoDesconocido));
        assert_eq!(leer("", Orden::DiaMes), Err(ErrorExportado::FormatoDesconocido));
        let m = leer("19/12/26, 10:44 - Ana: ../../clave.txt (archivo adjunto)", Orden::DiaMes).unwrap();
        assert_eq!(m[0].adjunto, None);
    }

    #[test]
    fn leer_dos_veces_da_lo_mismo() {
        assert_eq!(leer(ANDROID, Orden::DiaMes), leer(ANDROID, Orden::DiaMes));
    }
}
