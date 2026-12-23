//! Importa el archivo «Exportar chat» de WhatsApp (D-03). Repetir la importación no duplica nada.
//!
//! Lo que el archivo no dice lo indica una persona: quién es «yo», la zona horaria y, si las fechas
//! son ambiguas, el orden de día y mes.
//!
//! Límites: los archivos adjuntos se guardan por ahora como texto con su nombre, y no se comparan con
//! los que ya llegaron por la conexión. Un historial que llegue después de importar no se compara.

use std::collections::{BTreeSet, HashMap};

use orbita_datos::mensajes::{self, Guardados, Identidad, Nuevo, Origen};
use orbita_datos::sqlx::{self, PgPool};
use orbita_historial::exportado::{self, ErrorExportado, Exportado, FechaLocal, Orden};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone)]
pub struct Opciones {
    pub empresa: i64,
    pub conversacion: i64,
    pub grupo: bool,
    /// Nombre con el que aparece el dueño del teléfono. `None` si no escribió nada.
    pub yo: Option<String>,
    /// Minutos respecto de UTC. Es fijo: no contempla horario de verano.
    pub desfase_minutos: i32,
    /// `None`: se deduce de las fechas o se rechaza si es ambiguo.
    pub orden: Option<Orden>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Informe {
    pub leidos: u64,
    pub nuevos: u64,
    /// De una importación anterior.
    pub repetidos: u64,
    /// Ya habían llegado por la conexión, con su identificador.
    pub ya_recibidos: u64,
}

#[derive(Debug)]
pub enum Error {
    Archivo(ErrorExportado),
    /// El nombre indicado no escribió en el chat. Trae los que sí, para elegir.
    NombreAusente(Vec<String>),
    /// Un chat individual con más de dos personas no es individual.
    ParecenVarios(Vec<String>),
    DesfaseInvalido,
    Base(sqlx::Error),
}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        Self::Base(e)
    }
}

impl From<ErrorExportado> for Error {
    fn from(e: ErrorExportado) -> Self {
        Self::Archivo(e)
    }
}

/// Segundos desde 1970 de una fecha local (calendario gregoriano).
fn segundos(f: &FechaLocal, desfase_minutos: i32) -> i64 {
    let (m, d) = (i64::from(f.mes), i64::from(f.dia));
    let a = i64::from(f.ano) - i64::from(m <= 2);
    let era = a.div_euclid(400);
    let dia_del_ano = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let ano_de_era = a.rem_euclid(400);
    let dias = era * 146_097 + ano_de_era * 365 + ano_de_era / 4 - ano_de_era / 100 + dia_del_ano - 719_468;
    dias * 86_400 + i64::from(f.hora) * 3_600 + i64::from(f.minuto) * 60 + i64::from(f.segundo.unwrap_or(0))
        - i64::from(desfase_minutos) * 60
}

/// En un chat individual no entra el nombre: si el contacto cambia de nombre, sigue siendo el mismo mensaje.
fn huella(m: &Exportado, propio: bool, grupo: bool) -> Vec<u8> {
    let f = &m.fecha;
    let autor = if grupo { m.autor.as_deref().unwrap_or("") } else { "" };
    let quien = if m.autor.is_none() { "aviso" } else if propio { "yo" } else { "otro" };
    let mut h = Sha256::new();
    h.update(format!("{}-{}-{} {}:{}:{:?}", f.ano, f.mes, f.dia, f.hora, f.minuto, f.segundo));
    for parte in [quien, autor, m.texto.trim_end()] {
        // Con el largo delante, dos campos distintos no pueden dar la misma secuencia.
        h.update((parte.len() as u64).to_le_bytes());
        h.update(parte);
    }
    h.update(m.repeticion.to_le_bytes());
    h.finalize().to_vec()
}

pub async fn importar(base: &PgPool, archivo: &str, o: &Opciones) -> Result<Informe, Error> {
    if o.desfase_minutos.abs() > 14 * 60 {
        return Err(Error::DesfaseInvalido);
    }
    let orden = match o.orden {
        Some(orden) => orden,
        None => exportado::detectar_orden(archivo)?,
    };
    let leidos = exportado::leer(archivo, orden)?;
    let autores: BTreeSet<&str> = leidos.iter().filter_map(|m| m.autor.as_deref()).collect();
    let lista = || autores.iter().map(|a| a.to_string()).collect();
    if o.yo.as_deref().is_some_and(|yo| !autores.contains(yo)) {
        return Err(Error::NombreAusente(lista()));
    }
    let maximo = if o.yo.is_some() { 2 } else { 1 };
    if !o.grupo && autores.len() > maximo {
        return Err(Error::ParecenVarios(lista()));
    }

    let fechas: Vec<i64> = leidos.iter().map(|m| segundos(&m.fecha, o.desfase_minutos)).collect();
    let desde = fechas.iter().min().copied().unwrap_or(0).div_euclid(60) * 60;
    let hasta = fechas.iter().max().copied().unwrap_or(0) + 60;
    let mut recibidos: HashMap<(i64, bool, String), i64> =
        mensajes::textos_por_minuto(base, o.empresa, o.conversacion, desde, hasta)
            .await?
            .into_iter()
            .map(|(minuto, propio, texto, veces)| ((minuto, propio, texto.trim_end().to_owned()), veces))
            .collect();

    let mut informe = Informe { leidos: leidos.len() as u64, ..Default::default() };
    let mut lote = vec![];
    for (m, fecha) in leidos.iter().zip(fechas) {
        let propio = m.autor.is_some() && m.autor == o.yo;
        let texto = m.texto.trim_end().to_owned();
        if m.autor.is_some()
            && let Some(n) = recibidos.get_mut(&(fecha.div_euclid(60), propio, texto.clone()))
            && *n > 0
        {
            *n -= 1;
            informe.ya_recibidos += 1;
            continue;
        }
        lote.push(Nuevo {
            identidad: Identidad::Huella(huella(m, propio, o.grupo)),
            autor: if o.grupo { m.autor.clone().unwrap_or_default() } else { String::new() },
            propio,
            tipo: match (&m.autor, &m.adjunto) {
                (None, _) => "aviso",
                (_, Some(_)) => "archivo",
                _ => "texto",
            }
            .into(),
            texto: Some(texto),
            enviado_en: Some(fecha),
        });
    }
    let Guardados { nuevos, repetidos } =
        mensajes::guardar(base, o.empresa, o.conversacion, Origen::Importado, &lote).await?;
    Ok(Informe { nuevos, repetidos, ..informe })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn f(ano: u16, mes: u8, dia: u8, hora: u8) -> FechaLocal {
        FechaLocal { ano, mes, dia, hora, minuto: 0, segundo: None }
    }

    #[test]
    fn las_fechas_locales_pasan_bien_a_utc() {
        assert_eq!(segundos(&f(1970, 1, 1, 0), 0), 0);
        assert_eq!(segundos(&f(2000, 2, 29, 0), 0), 951_782_400);
        assert_eq!(segundos(&f(2000, 3, 1, 0), 0), 951_868_800);
        assert_eq!(segundos(&f(2026, 1, 1, 0), 0), 1_767_225_600);
        // Las 19:00 con UTC-5 son las 00:00 UTC del día siguiente.
        assert_eq!(segundos(&f(2025, 12, 31, 19), -300), 1_767_225_600);
    }

    #[test]
    fn la_huella_distingue_lo_distinto_e_ignora_el_nombre_en_un_chat_individual() {
        let m = Exportado { fecha: f(2026, 1, 1, 0), autor: Some("Ana".into()), texto: "ok".into(), adjunto: None, repeticion: 0 };
        let renombrada = Exportado { autor: Some("Ana P.".into()), ..m.clone() };
        assert_eq!(huella(&m, false, false), huella(&renombrada, false, false));
        assert_ne!(huella(&m, false, true), huella(&renombrada, false, true));
        assert_ne!(huella(&m, false, false), huella(&m, true, false));
        assert_ne!(huella(&m, false, false), huella(&Exportado { repeticion: 1, ..m.clone() }, false, false));
    }
}
