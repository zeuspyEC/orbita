//! Copias de seguridad de la base, sin programas aparte. Una copia es una carpeta: un archivo por tabla y un
//! manifiesto con las filas y la huella de cada uno. Contiene conversaciones reales: nunca va al repositorio.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use futures_util::TryStreamExt;
use sha2::{Digest, Sha256};
use sqlx::{AssertSqlSafe, Connection, PgConnection, PgPool};

type Fallo = Box<dyn std::error::Error + Send + Sync>;

/// En el orden en que se pueden volver a cargar, con la versión en que apareció cada una: una copia antigua se
/// comprueba con las que existían entonces. Las sesiones abiertas y los códigos para vincular no se guardan.
const TABLAS: [(&str, i64); 43] = [
    // En orden de carga: cada una después de las que nombra.
    ("empresas", 1), ("usuarios", 1), ("conexiones", 1), ("contactos", 1), ("identidades", 1), ("listas", 17), ("conversaciones", 1),
    ("mensajes", 1), ("archivos", 1), ("tareas", 1), ("auditoria", 1), ("respuestas", 7), ("perfiles", 10),
    ("vehiculos", 11), ("catalogos", 11), ("flujos", 12), ("reglas", 12), ("decisiones", 12),
    ("campanas", 12), ("campana_destinos", 12), ("casos", 15),
    ("etiquetas", 19), ("etiquetas_chats", 19), ("etiquetas_pedidos", 19),
    ("frases", 21), ("citas", 21), ("modelos", 21), ("sugerencias", 21), ("toques", 22), ("faltas_catalogo", 24),
    ("saberes", 33), ("preguntas", 33), ("palabras", 33), ("fallos", 33), ("pedidos", 34), ("avisos", 34), ("lo_dicho", 35), ("dias_especiales", 36),
    ("tratos", 37), ("trato_pagos", 37), ("trato_movimientos", 37), ("rebajas", 43), ("rebaja_pasos", 43),
];
const FUERA: [&str; 3] = ["sesiones", "vinculaciones", "_sqlx_migrations"];
const MANIFIESTO: &str = "manifiesto.txt";
/// Marca de las copias diarias. Solo esas se rotan: las hechas a mano o antes de migrar nunca se borran solas.
const DIARIA: &str = "diaria";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tabla {
    pub nombre: String,
    pub columnas: String,
    pub filas: u64,
    pub huella: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copia {
    pub version: i64,
    pub tablas: Vec<Tabla>,
}

fn hexa(h: Sha256) -> String {
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Copia todo a una carpeta nueva dentro de `destino`, tal como estaba en un mismo instante. La base sigue en uso.
pub async fn respaldar(base: &PgPool, destino: &Path) -> Result<PathBuf, Fallo> {
    let mut c = base.acquire().await?.detach();
    let mut t = c.begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY").await?;
    let nombre: String = sqlx::query_scalar("SELECT to_char(now(), 'YYYY-MM-DD_HH24-MI-SS')").fetch_one(&mut *t).await?;
    let version: i64 = sqlx::query_scalar("SELECT max(version) FROM _sqlx_migrations").fetch_one(&mut *t).await?;
    let desconocidas: Vec<String> = sqlx::query_scalar(
        "SELECT tablename::text FROM pg_tables WHERE schemaname = 'public' AND tablename <> ALL ($1)",
    )
    .bind(tablas(version).chain(FUERA).collect::<Vec<_>>())
    .fetch_all(&mut *t)
    .await?;
    if !desconocidas.is_empty() {
        return Err(format!("La copia quedaría incompleta: faltan {desconocidas:?}").into());
    }

    // Otro nombre hasta que esté completa: un corte no deja una copia a medias que parezca buena.
    let parcial = destino.join(format!("{nombre}.parcial"));
    fs::create_dir_all(destino)?;
    fs::create_dir(&parcial)?;
    let mut manifiesto = format!("orbita {version}\n");
    for tabla in tablas(version) {
        let columnas = columnas(&mut t, tabla).await?;
        let mut archivo = io::BufWriter::new(File::create(parcial.join(tabla))?);
        let (mut huella, mut filas) = (Sha256::new(), 0);
        {
            let orden = format!("COPY (SELECT {columnas} FROM {tabla} ORDER BY id) TO STDOUT");
            let mut datos = t.copy_out_raw(&orden).await?;
            while let Some(trozo) = datos.try_next().await? {
                huella.update(&trozo);
                // En este formato cada fila termina en salto de línea y los del texto van escapados.
                filas += trozo.iter().filter(|b| **b == b'\n').count();
                archivo.write_all(&trozo)?;
            }
        }
        archivo.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        manifiesto += &format!("{tabla} {filas} {} {}\n", hexa(huella), columnas.replace(' ', ""));
    }
    t.commit().await?;
    let mut m = File::create(parcial.join(MANIFIESTO))?;
    m.write_all(manifiesto.as_bytes())?;
    m.sync_all()?;
    drop(m);
    let lista = destino.join(nombre);
    renombrar(&parcial, &lista)?;
    verificar(&lista)?;
    Ok(lista)
}

/// Las fotos de los comprobantes van también a la carpeta de las copias, una sola vez cada una: ahí no rotan. Las demás fotos no: son muchas y
/// ninguna es de dinero. Devuelve cuántas se copiaron.
pub async fn comprobantes(base: &PgPool, archivos: &Path, destino: &Path) -> Result<usize, Fallo> {
    let rutas: Vec<String> = sqlx::query_scalar("SELECT DISTINCT a.ruta FROM trato_pagos p JOIN archivos a ON a.mensaje_id = p.mensaje_id WHERE a.ruta IS NOT NULL AND a.estado = 'disponible'").fetch_all(base).await?;
    let carpeta = destino.join("comprobantes");
    let mut n = 0;
    for r in rutas {
        let Some(nombre) = Path::new(&r).file_name() else { continue };
        let (de, a) = (archivos.join(&r), carpeta.join(nombre));
        if a.exists() || !de.exists() {
            continue;
        }
        fs::create_dir_all(&carpeta)?;
        let parcial = a.with_extension("parcial");
        fs::copy(&de, &parcial)?;
        renombrar(&parcial, &a)?;
        n += 1;
    }
    Ok(n)
}

/// En Windows, si otro programa (un antivirus, el buscador) está leyendo algo recién escrito, se niega un instante
/// a cambiarle el nombre a su carpeta. Se insiste unos segundos antes de darlo por perdido.
fn renombrar(de: &Path, a: &Path) -> io::Result<()> {
    let mut espera = 50;
    loop {
        match fs::rename(de, a) {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied && espera <= 3200 => {
                std::thread::sleep(std::time::Duration::from_millis(espera));
                espera *= 2;
            }
            r => return r,
        }
    }
}

fn tablas(version: i64) -> impl Iterator<Item = &'static str> {
    TABLAS.into_iter().filter(move |t| t.1 <= version).map(|t| t.0)
}

async fn columnas(c: &mut PgConnection, tabla: &str) -> sqlx::Result<String> {
    sqlx::query_scalar(
        "SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position) FROM information_schema.columns
         WHERE table_schema = 'public' AND table_name = $1 AND is_generated = 'NEVER'",
    )
    .bind(tabla)
    .fetch_one(c)
    .await
}

/// Lee la copia entera y comprueba cada archivo con su huella.
pub fn verificar(carpeta: &Path) -> Result<Copia, Fallo> {
    let texto = fs::read_to_string(carpeta.join(MANIFIESTO)).map_err(|_| "La copia está incompleta: no tiene manifiesto")?;
    let mal = || Fallo::from("El manifiesto de la copia está dañado");
    let mut lineas = texto.lines();
    let version = lineas.next().and_then(|l| l.strip_prefix("orbita ")).and_then(|v| v.parse().ok()).ok_or_else(mal)?;
    let esperadas: Vec<_> = self::tablas(version).collect();
    let mut tablas = vec![];
    for l in lineas {
        let [nombre, filas, huella, columnas] = l.split(' ').collect::<Vec<_>>()[..] else { return Err(mal()) };
        // Estos nombres forman parte de una orden: solo valen los que escribe este programa.
        let limpio = columnas.split(',').all(|c| !c.is_empty() && c.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'));
        if esperadas.get(tablas.len()) != Some(&nombre) || !limpio {
            return Err(mal());
        }
        let mut calculada = Sha256::new();
        let mut f = File::open(carpeta.join(nombre))?;
        let mut trozo = vec![0; 1 << 16];
        loop {
            let n = f.read(&mut trozo)?;
            if n == 0 {
                break;
            }
            calculada.update(&trozo[..n]);
        }
        if hexa(calculada) != huella {
            return Err(format!("La copia está dañada: «{nombre}» no coincide con su huella").into());
        }
        tablas.push(Tabla {
            nombre: nombre.into(),
            columnas: columnas.into(),
            filas: filas.parse().map_err(|_| mal())?,
            huella: huella.into(),
        });
    }
    if tablas.len() != esperadas.len() {
        return Err(mal());
    }
    Ok(Copia { version, tablas })
}

/// Carga una copia en una base vacía y la pone al día. Si algo falla, la base queda sin datos, no con una parte.
pub async fn restaurar(base: &PgPool, carpeta: &Path) -> Result<Copia, Fallo> {
    let copia = verificar(carpeta)?;
    let hay_tablas: bool =
        sqlx::query_scalar("SELECT to_regclass('public.empresas') IS NOT NULL").fetch_one(base).await?;
    if hay_tablas && sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM empresas)").fetch_one(base).await? {
        return Err("Solo se restaura en una base vacía: así nunca pisa datos".into());
    }
    if !crate::MIGRACIONES.version_exists(copia.version) {
        return Err("La copia es de una versión más nueva de Órbita".into());
    }
    crate::migrar(base).await?;
    crate::deshacer_hasta(base, copia.version).await?;
    let mut c = base.acquire().await?;
    let mut t = c.begin().await?;
    for tabla in &copia.tablas {
        let (nombre, columnas) = (&tabla.nombre, &tabla.columnas);
        let mut entrada = t.copy_in_raw(&format!("COPY {nombre} ({columnas}) FROM STDIN")).await?;
        let mut f = File::open(carpeta.join(nombre))?;
        let mut trozo = vec![0; 1 << 16];
        loop {
            let n = f.read(&mut trozo)?;
            if n == 0 {
                break;
            }
            entrada.send(&trozo[..n]).await?;
        }
        let filas = entrada.finish().await?;
        if filas != tabla.filas {
            return Err(format!("«{nombre}» tenía {} filas y se cargaron {filas}", tabla.filas).into());
        }
        // Lo siguiente que se cree sigue la numeración.
        let orden = format!(
            "SELECT setval(pg_get_serial_sequence('{nombre}', 'id'), coalesce(max(id), 1), max(id) IS NOT NULL) FROM {nombre}"
        );
        sqlx::query(AssertSqlSafe(orden)).execute(&mut *t).await?;
    }
    t.commit().await?;
    drop(c);
    crate::migrar(base).await?;
    Ok(copia)
}

/// Copias completas, de la más antigua a la más nueva.
pub fn listar(destino: &Path) -> io::Result<Vec<PathBuf>> {
    let mut v = vec![];
    if destino.is_dir() {
        for e in fs::read_dir(destino)? {
            let ruta = e?.path();
            if ruta.join(MANIFIESTO).is_file() && ruta.extension().is_none() {
                v.push(ruta);
            }
        }
    }
    v.sort();
    Ok(v)
}

/// Hace una copia si la última tiene más de `cada` y conserva las `cuantas` diarias más nuevas.
/// Las que no hizo este turno diario (a mano, antes de migrar o de versiones anteriores) no se tocan.
pub async fn al_dia(base: &PgPool, destino: &Path, cada: Duration, cuantas: usize) -> Result<Option<PathBuf>, Fallo> {
    if let Some(ultima) = listar(destino)?.last() {
        let hecha = fs::metadata(ultima.join(MANIFIESTO))?.modified()?;
        if SystemTime::now().duration_since(hecha).is_ok_and(|d| d < cada) {
            return Ok(None);
        }
    }
    let nueva = respaldar(base, destino).await?;
    fs::write(nueva.join(DIARIA), "")?;
    // Las viejas se quitan solo cuando la nueva ya está completa y comprobada.
    let diarias: Vec<_> = listar(destino)?.into_iter().filter(|c| c.join(DIARIA).is_file()).collect();
    for vieja in diarias.iter().take(diarias.len().saturating_sub(cuantas)) {
        fs::remove_dir_all(vieja)?;
    }
    Ok(Some(nueva))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn espera_a_quien_tiene_abierta_la_carpeta() {
        let raiz = std::env::temp_dir().join(format!("orbita-renombrar-{}", std::process::id()));
        let (de, a) = (raiz.join("de"), raiz.join("a"));
        fs::create_dir_all(&de).unwrap();
        fs::write(de.join("x"), "x").unwrap();
        let abierto = File::open(de.join("x")).unwrap();
        #[cfg(windows)]
        assert_eq!(fs::rename(&de, &a).unwrap_err().kind(), io::ErrorKind::PermissionDenied, "así falla Windows");
        let suelta = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            drop(abierto);
        });
        renombrar(&de, &a).unwrap();
        suelta.join().unwrap();
        assert!(a.join("x").exists() && !de.exists());
        assert!(renombrar(&de, &a).is_err(), "lo que no existe no se espera");
        fs::remove_dir_all(raiz).unwrap();
    }
}
