//! Atiende todos los números de WhatsApp: abre los que ya entraron y espera los pedidos de la pantalla para los demás.
//!
//! Cada conexión tiene su carpeta (`CARPETA/<identificador>`) con su sesión y sus lotes de historial.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use orbita_datos::conexiones::{self, Estado};
use orbita_datos::sqlx::PgPool;
use orbita_datos::vinculacion::{self, Intento};
use tokio::sync::watch;
use tokio::time::sleep;

use crate::{Fallo, Fin, LATIDO, apagado, conectar, numero_de};

/// Cada cuánto se mira si hay un pedido: es lo que tarda en aparecer el QR tras pulsar el botón.
const RONDA: Duration = Duration::from_secs(1);
const FALTA: &str = "Falta entrar con el teléfono";

pub async fn servir(base: PgPool, raiz: PathBuf, mut parar: watch::Receiver<bool>) -> Result<(), Fallo> {
    fs::create_dir_all(&raiz)?;
    let _unico = bloquear(&raiz)?;
    vinculacion::abandonar(&base).await?;
    let mut tareas = HashMap::new();
    while !*parar.borrow() {
        match conexiones::del_canal(&base, "whatsapp").await {
            Ok(v) => {
                tareas.retain(|id, t: &mut tokio::task::JoinHandle<()>| {
                    let sigue = v.iter().any(|(x, _)| x == id);
                    if !sigue {
                        t.abort();
                    }
                    sigue && !t.is_finished()
                });
                for (id, empresa) in v {
                    tareas.entry(id).or_insert_with(|| {
                        tokio::spawn(atender(base.clone(), empresa, id, raiz.join(id.to_string()), parar.clone()))
                    });
                }
            }
            Err(e) => eprintln!("no se pudieron leer las conexiones: {e}"),
        }
        tokio::select! {
            _ = sleep(RONDA) => {}
            _ = apagado(&mut parar) => break,
        }
    }
    // Cada una cierra su sesión de forma limpia antes de salir.
    for (id, t) in tareas {
        if tokio::time::timeout(Duration::from_secs(20), t).await.is_err() {
            eprintln!("la conexión {id} no terminó a tiempo");
        }
    }
    Ok(())
}

/// Nunca dos programas con la misma sesión. El sistema suelta el bloqueo aunque este se caiga.
pub fn bloquear(carpeta: &Path) -> Result<File, Fallo> {
    let f = File::create(carpeta.join("en-uso.lock"))?;
    f.try_lock().map_err(|_| "Otro programa está usando esta sesión")?;
    Ok(f)
}

async fn atender(base: PgPool, empresa: i64, conexion: i64, carpeta: PathBuf, parar: watch::Receiver<bool>) {
    let mut espera = Duration::from_secs(5);
    let mut motivo: Option<&'static str> = None;
    while !*parar.borrow() {
        let antes = tokio::time::Instant::now();
        match turno(&base, empresa, conexion, &carpeta, motivo, &parar).await {
            Ok(Fin::Apagado) => return,
            Ok(Fin::Reintentar) => motivo = None,
            Ok(Fin::SinVincular) => {
                motivo = Some(FALTA);
                continue;
            }
            Ok(Fin::Detenida(m)) => {
                motivo = Some(m);
                continue;
            }
            Ok(Fin::Cerrada(m)) => {
                // La sesión ya no sirve, pero no se borra: se aparta.
                if let Err(e) = insistir_archivos(|| apartar(&carpeta)).await {
                    eprintln!("no se pudo apartar la sesión cerrada: {e}");
                }
                motivo = Some(m);
                continue;
            }
            Ok(Fin::Ajena { desde }) => {
                if let Err(e) = insistir_archivos(|| olvidar(&carpeta, desde)).await {
                    eprintln!("no se pudo borrar la sesión del otro número: {e}");
                }
                motivo = Some(FALTA);
                continue;
            }
            Err(e) => eprintln!("conexión {conexion}: {e}"),
        }
        if antes.elapsed() > Duration::from_secs(120) {
            espera = Duration::from_secs(5);
        }
        let mut p = parar.clone();
        tokio::select! {
            _ = sleep(espera) => espera = (espera * 2).min(Duration::from_secs(60)),
            _ = apagado(&mut p) => {}
        }
    }
}

/// `motivo` dice por qué no se debe conectar sin que alguien lo pida.
async fn turno(
    base: &PgPool,
    empresa: i64,
    conexion: i64,
    carpeta: &Path,
    motivo: Option<&'static str>,
    parar: &watch::Receiver<bool>,
) -> Result<Fin, Fallo> {
    fs::create_dir_all(carpeta)?;
    let _bloqueo = bloquear(carpeta)?;
    let entro = carpeta.join("sesion.db").exists() && numero_de(carpeta).await?.is_some();
    let pedido = if entro && motivo.is_none() {
        None
    } else {
        match esperar(base, conexion, motivo.unwrap_or(FALTA), parar.clone()).await? {
            Some(p) => Some(p),
            None => return Ok(Fin::Apagado),
        }
    };
    let intento = pedido.as_ref().map(|p| p.intento);
    let r = conectar(base.clone(), empresa, conexion, carpeta, pedido, parar.clone()).await;
    if let (Err(e), Some(i)) = (&r, intento) {
        eprintln!("conexión {conexion}: {e}");
        vinculacion::terminar(base, i, Err("No se pudo empezar. Inténtalo otra vez")).await?;
        return Ok(Fin::SinVincular);
    }
    r
}

/// Espera a que alguien lo pida desde la pantalla. `None` si hay que apagar.
async fn esperar(
    base: &PgPool,
    conexion: i64,
    motivo: &str,
    mut parar: watch::Receiver<bool>,
) -> Result<Option<Intento>, Fallo> {
    let mut vueltas = 0;
    loop {
        if let Some(p) = vinculacion::tomar(base, conexion).await? {
            return Ok(Some(p));
        }
        if vueltas % LATIDO.as_secs() == 0 {
            conexiones::latir(base, conexion, Estado::RequiereIntervencion, Some(motivo)).await?;
        }
        vueltas += 1;
        tokio::select! {
            _ = sleep(RONDA) => {}
            _ = apagado(&mut parar) => return Ok(None),
        }
    }
}

/// En Windows un archivo recién cerrado puede tardar un momento en soltarse.
async fn insistir_archivos(mut f: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    for _ in 0..20 {
        if f().is_ok() {
            return Ok(());
        }
        sleep(Duration::from_millis(500)).await;
    }
    f()
}

fn de_la_sesion(carpeta: &Path) -> impl Iterator<Item = PathBuf> {
    ["sesion.db", "sesion.db-wal", "sesion.db-shm"].map(|n| carpeta.join(n)).into_iter().filter(|r| r.exists())
}

/// Se puede repetir si se quedó a medias: lo ya movido no vuelve a aparecer.
fn apartar(carpeta: &Path) -> io::Result<()> {
    let n = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    for r in de_la_sesion(carpeta) {
        let nombre = r.file_name().unwrap_or_default().to_string_lossy().into_owned();
        fs::rename(&r, carpeta.join(format!("cerrada-{n}-{nombre}")))?;
    }
    Ok(())
}

/// Entró un teléfono que no es el de esta conexión: no queda nada suyo. Solo borra lo creado en ese intento.
fn olvidar(carpeta: &Path, desde: SystemTime) -> io::Result<()> {
    for r in de_la_sesion(carpeta) {
        fs::remove_file(r)?;
    }
    let lotes = carpeta.join("lotes");
    if lotes.is_dir() {
        for e in fs::read_dir(lotes)? {
            let e = e?;
            if e.metadata()?.modified()? >= desde {
                fs::remove_file(e.path())?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn carpeta(nombre: &str) -> PathBuf {
        let c = std::env::temp_dir().join(format!("orbita-gestion-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&c);
        fs::create_dir_all(c.join("lotes")).unwrap();
        c
    }

    #[test]
    fn una_sesion_cerrada_se_aparta_sin_perderla() {
        let c = carpeta("aparta");
        fs::write(c.join("sesion.db"), "claves").unwrap();
        fs::write(c.join("lotes/1.zlib"), "historial").unwrap();
        apartar(&c).unwrap();
        apartar(&c).unwrap();
        assert!(!c.join("sesion.db").exists() && c.join("lotes/1.zlib").exists());
        let guardada = fs::read_dir(&c).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with("cerrada-")).unwrap();
        assert_eq!(fs::read_to_string(guardada.path()).unwrap(), "claves");
        fs::remove_dir_all(c).unwrap();
    }

    #[test]
    fn de_otro_numero_no_queda_nada_y_lo_anterior_sigue() {
        let c = carpeta("olvida");
        fs::write(c.join("lotes/propio.zlib"), "x").unwrap();
        std::thread::sleep(Duration::from_millis(50));
        let desde = SystemTime::now();
        std::thread::sleep(Duration::from_millis(50));
        fs::write(c.join("lotes/ajeno.zlib"), "x").unwrap();
        fs::write(c.join("sesion.db"), "x").unwrap();
        olvidar(&c, desde).unwrap();
        assert!(c.join("lotes/propio.zlib").exists());
        assert!(!c.join("lotes/ajeno.zlib").exists() && !c.join("sesion.db").exists());
        fs::remove_dir_all(c).unwrap();
    }

    #[test]
    fn dos_programas_no_usan_la_misma_carpeta() {
        let c = carpeta("bloqueo");
        let uno = bloquear(&c).unwrap();
        assert!(bloquear(&c).is_err());
        drop(uno);
        assert!(bloquear(&c).is_ok());
        fs::remove_dir_all(c).unwrap();
    }
}
