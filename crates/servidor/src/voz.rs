//! Notas de voz a texto, en esta PC. Escucha «orbita-voz», un programa aparte: ocupa mucha memoria, y solo mientras hay
//! algo que oír. Si se cae, el servidor sigue.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::State;
use orbita_datos::sesiones::Rol;
use orbita_datos::sqlx::{self, PgPool};
use orbita_datos::voz;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::time::{sleep, timeout};

use crate::{Carpetas, Estado, Fallo, Yo, red};

const RONDA: Duration = Duration::from_secs(2);
/// Sin nada que oír durante este tiempo, se cierra y devuelve la memoria.
const REPOSO: Duration = Duration::from_secs(90);
/// Lo que se espera para volver a intentarlo si no abre, casi siempre por falta de memoria.
const DESCANSO: Duration = Duration::from_secs(60);
/// Tres minutos de audio con la PC muy ocupada.
const PLAZO: Duration = Duration::from_secs(900);

struct Pieza {
    nombre: &'static str,
    direccion: &'static str,
    sha256: &'static str,
    bytes: u64,
}

/// Parakeet TDT 0.6B v3, de NVIDIA (CC-BY-4.0), en una versión fija: otra no pasa la comprobación.
const MODELO: [Pieza; 3] = [
    Pieza {
        nombre: "encoder-model.int8.onnx",
        direccion: "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/2b137ccbd5ba5421c1e1391a227af0ab94a9beb5/encoder-model.int8.onnx",
        sha256: "e8d4ad9e39f32d3fa75d7b688bd125fb9e4e471f84ef633254d8407982c80642",
        bytes: 636_386_400,
    },
    Pieza {
        nombre: "decoder_joint-model.int8.onnx",
        direccion: "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/2b137ccbd5ba5421c1e1391a227af0ab94a9beb5/decoder_joint-model.int8.onnx",
        sha256: "d72f8bc415771d70a03ce0bc5cb4d585ea1affb38d6c8177b44552915e5863b6",
        bytes: 23_543_873,
    },
    Pieza {
        nombre: "vocab.txt",
        direccion: "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/2b137ccbd5ba5421c1e1391a227af0ab94a9beb5/vocab.txt",
        sha256: "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d",
        bytes: 93_939,
    },
];

#[derive(Default)]
struct Bajada {
    activa: bool,
    bytes: u64,
    error: Option<String>,
}
static BAJADA: Mutex<Bajada> = Mutex::new(Bajada { activa: false, bytes: 0, error: None });
fn bajada() -> MutexGuard<'static, Bajada> {
    BAJADA.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Cada archivo entra con su nombre solo después de comprobar su huella: si está y mide lo que debe, vale. «orbita-voz» los
/// cambia por su versión a 7 bits, que mide lo mismo.
fn esta(d: &Path, p: &Pieza) -> bool {
    let f = d.join(p.nombre);
    [f.with_extension("7bits.onnx"), f].iter().any(|f| std::fs::metadata(f).is_ok_and(|m| m.len() == p.bytes))
}

fn instalada(c: &Carpetas) -> bool {
    c.voz.as_ref().is_some_and(|d| MODELO.iter().all(|p| esta(d, p)))
}

fn programa() -> Option<PathBuf> {
    let p = std::env::current_exe().ok()?.with_file_name(format!("orbita-voz{}", std::env::consts::EXE_SUFFIX));
    p.exists().then_some(p)
}

struct Oyente {
    hijo: Child,
    entrada: ChildStdin,
    salida: Lines<BufReader<ChildStdout>>,
}

impl Oyente {
    async fn abrir(programa: &Path, modelo: &Path) -> std::io::Result<Self> {
        let mut c = Command::new(programa);
        c.arg(modelo).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).kill_on_drop(true);
        // Sin ventana y por debajo de lo demás: WhatsApp y la pantalla van primero.
        #[cfg(windows)]
        c.creation_flags(0x0800_0000 | 0x0000_4000);
        let mut hijo = c.spawn()?;
        let (Some(entrada), Some(salida)) = (hijo.stdin.take(), hijo.stdout.take()) else {
            return Err(std::io::Error::other("no tiene entrada o salida"));
        };
        let mut salida = BufReader::new(salida).lines();
        match timeout(PLAZO, salida.next_line()).await?? {
            Some(l) if l == "listo" => Ok(Self { hijo, entrada, salida }),
            _ => Err(std::io::Error::other("no se pudo abrir")),
        }
    }

    /// `Ok(Err)` si ese audio no se puede oír; `Err` si el programa dejó de contestar.
    async fn oir(&mut self, ruta: &Path) -> std::io::Result<Result<(String, i16), String>> {
        self.entrada.write_all(format!("{}\n", ruta.display()).as_bytes()).await?;
        self.entrada.flush().await?;
        let l = timeout(PLAZO, self.salida.next_line()).await??.ok_or_else(|| std::io::Error::other("se cerró"))?;
        let (n, texto) = l.split_once('\t').ok_or_else(|| std::io::Error::other("contestó algo que no se entiende"))?;
        Ok(n.parse().map(|n| (texto.to_owned(), n)).map_err(|_| texto.to_owned()))
    }
}

pub async fn mantener(base: PgPool, c: Carpetas) {
    let mut oyente: Option<(Oyente, Instant)> = None;
    let mut caidas = 0;
    loop {
        let (Some(modelo), Some(archivos), Some(programa), true) = (&c.voz, &c.archivos, programa(), instalada(&c)) else {
            oyente = None;
            sleep(RONDA * 3).await;
            continue;
        };
        match una(&base, modelo, archivos, &programa, &mut oyente, &mut caidas).await {
            Ok(true) => continue,
            Ok(false) => {}
            Err(e) => eprintln!("notas de voz: {e}"),
        }
        if oyente.as_ref().is_some_and(|o| o.1.elapsed() > REPOSO)
            && let Some((o, _)) = oyente.take()
        {
            // Cerrar su entrada es la forma de pedirle que termine.
            let Oyente { mut hijo, entrada, salida: _salida } = o;
            drop(entrada);
            let _ = timeout(Duration::from_secs(10), hijo.wait()).await;
        }
        sleep(RONDA).await;
    }
}

/// Escucha la siguiente. Devuelve si había alguna.
async fn una(base: &PgPool, modelo: &Path, archivos: &Path, programa: &Path, oyente: &mut Option<(Oyente, Instant)>, caidas: &mut u32) -> sqlx::Result<bool> {
    voz::esperar(base).await?;
    let Some(p) = voz::siguiente(base).await? else { return Ok(false) };
    let (o, usado) = match oyente {
        Some(o) => o,
        None => match Oyente::abrir(programa, modelo).await {
            Ok(o) => oyente.insert((o, Instant::now())),
            // No es culpa del audio: se queda en espera. Si tarda, lo automático llama a una persona.
            Err(e) => {
                eprintln!("notas de voz: {e}");
                sleep(DESCANSO).await;
                return Ok(false);
            }
        },
    };
    match o.oir(&archivos.join(&p.ruta)).await {
        Ok(r) => {
            *caidas = 0;
            *usado = Instant::now();
            voz::anotar(base, p.id, r.as_ref().map(|(t, n)| (t.as_str(), *n)).map_err(String::as_str)).await?;
        }
        Err(e) => {
            eprintln!("notas de voz: {e}");
            *oyente = None;
            *caidas += 1;
            // A la segunda con el mismo, se deja: puede que falte memoria, o que ese audio lo tumbe.
            if *caidas >= 2 {
                *caidas = 0;
                voz::anotar(base, p.id, Err("No se pudo escuchar")).await?;
            } else {
                sleep(RONDA * 5).await;
            }
        }
    }
    Ok(true)
}

pub(crate) async fn ver(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    let (oidas, faltan) = voz::cuenta(&e.0.base, yo.persona.empresa).await?;
    let lista = instalada(&e.0.carpetas);
    let total: u64 = MODELO.iter().map(|p| p.bytes).sum();
    let b = bajada();
    Ok(Json(json!({
        "sePuede": e.0.carpetas.voz.is_some() && programa().is_some(), "lista": lista, "bajando": b.activa, "bytes": b.bytes,
        "total": total, "error": b.error, "oidas": oidas, "faltan": faltan,
    })))
}

pub(crate) async fn instalar(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    if yo.persona.rol != Rol::Dueno {
        return Err(Fallo::NoExiste);
    }
    let Some(d) = e.0.carpetas.voz.clone().filter(|_| programa().is_some()) else {
        return Err(Fallo::Invalido("Esta instalación no trae el programa que escucha"));
    };
    let empezar = {
        let mut b = bajada();
        let si = !b.activa && !instalada(&e.0.carpetas);
        if si {
            *b = Bajada { activa: true, ..Default::default() };
        }
        si
    };
    if empezar {
        tokio::task::spawn_blocking(move || {
            let r = bajar(&d);
            let mut b = bajada();
            b.activa = false;
            b.error = r.err();
        });
    }
    ver(State(e), yo).await
}

fn bajar(d: &Path) -> Result<(), String> {
    std::fs::create_dir_all(d).map_err(|e| format!("No se pudo crear la carpeta: {e}"))?;
    let mut antes = 0;
    for p in &MODELO {
        if !esta(d, p) {
            red::bajar(p.direccion, &d.join(p.nombre), p.bytes, p.sha256, |n| bajada().bytes = antes + n)?;
        }
        antes += p.bytes;
        bajada().bytes = antes;
    }
    Ok(())
}
