//! Enciende la base, el servidor y el conector, los vuelve a abrir si se caen y los cierra en orden.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub type Resultado<T> = Result<T, String>;

const PIEZAS: [&str; 2] = ["servidor", "conector"];
const CIERRE: Duration = Duration::from_secs(30);

/// Dónde vive esta instalación.
#[derive(Clone)]
pub struct Lugar {
    /// Datos, copias, sesiones y registros.
    pub raiz: PathBuf,
    /// Donde están este programa y los otros dos.
    bin: PathBuf,
    puerto: u16,
    escucha: String,
}

impl Lugar {
    pub fn leer() -> Resultado<Self> {
        let raiz = match std::env::var_os("ORBITA_DATOS") {
            Some(d) => PathBuf::from(d),
            None => std::env::var_os("LOCALAPPDATA")
                .map(|d| Path::new(&d).join("Orbita"))
                .or_else(|| std::env::var_os("HOME").map(|d| Path::new(&d).join(".local/share/Orbita")))
                .ok_or("No sé dónde guardar los datos: indica ORBITA_DATOS")?,
        };
        let yo = std::env::current_exe().map_err(|e| e.to_string())?;
        let puerto = std::env::var("ORBITA_PG_PUERTO").unwrap_or_else(|_| "55440".into());
        Ok(Self {
            raiz,
            bin: yo.parent().ok_or("No sé dónde está instalada Órbita")?.to_owned(),
            puerto: puerto.parse().map_err(|_| "ORBITA_PG_PUERTO no es un puerto")?,
            escucha: std::env::var("ORBITA_ESCUCHA").unwrap_or_else(|_| "127.0.0.1:18100".into()),
        })
    }

    pub fn direccion(&self) -> String {
        format!("http://{}", self.escucha)
    }

    fn programa(&self, nombre: &str) -> PathBuf {
        self.bin.join(format!("orbita-{nombre}{}", std::env::consts::EXE_SUFFIX))
    }

    /// Los programas de PostgreSQL: los que vengan con Órbita o, si no, los más nuevos instalados en la PC.
    fn postgres(&self) -> Resultado<PathBuf> {
        let mut donde: Vec<PathBuf> = std::env::var_os("ORBITA_PG_BIN").map(PathBuf::from).into_iter().collect();
        donde.extend([self.bin.join("pg/bin"), self.raiz.join("pg/bin")]);
        if let Some(d) = std::env::var_os("ProgramFiles") {
            let mut v: Vec<_> = fs::read_dir(Path::new(&d).join("PostgreSQL")).into_iter().flatten().flatten().collect();
            v.sort_by_key(|e| std::cmp::Reverse(e.file_name().to_string_lossy().parse::<u32>().unwrap_or(0)));
            donde.extend(v.iter().map(|e| e.path().join("bin")));
        }
        donde
            .into_iter()
            .find(|d| d.join(format!("pg_ctl{}", std::env::consts::EXE_SUFFIX)).exists())
            .ok_or_else(|| "Falta PostgreSQL 16 o posterior. Instálalo desde postgresql.org y vuelve a abrir Órbita".into())
    }

    fn orden(&self, programa: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut c = Command::new(programa);
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // Sin esto, cada uno abriría una ventana negra.
            const SIN_VENTANA: u32 = 0x0800_0000;
            c.creation_flags(SIN_VENTANA);
        }
        c
    }

    fn pieza(&self, nombre: &str, clave: &str) -> Command {
        let mut c = self.orden(self.programa(nombre));
        c.env("ORBITA_BASE", format!("postgres://orbita:{clave}@127.0.0.1:{}/postgres", self.puerto))
            .env("ORBITA_COPIAS", self.raiz.join("copias"))
            .env("ORBITA_ARCHIVOS", self.raiz.join("archivos"))
            .env("ORBITA_SECRETOS", self.raiz.join("secretos"))
            .env("ORBITA_VOZ", self.raiz.join("voz"))
            .env("ORBITA_ESCUCHA", &self.escucha)
            .env("ORBITA_CIERRE_POR_ENTRADA", "1");
        c
    }
}

type Aviso = Arc<(Mutex<bool>, Condvar)>;

pub struct Orbita {
    lugar: Lugar,
    postgres: PathBuf,
    parar: Aviso,
    hilos: Vec<JoinHandle<()>>,
}

/// `None` si ya hay una abierta con estos datos. El sistema suelta el bloqueo aunque el programa se caiga.
pub fn unica(l: &Lugar) -> Resultado<Option<File>> {
    fs::create_dir_all(&l.raiz).map_err(|e| format!("No se pudo crear {}: {e}", l.raiz.display()))?;
    let f = File::create(l.raiz.join("orbita.lock")).map_err(|e| e.to_string())?;
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(e)) => Err(e.to_string()),
    }
}

impl Orbita {
    pub fn encender(l: Lugar) -> Resultado<Self> {
        for p in PIEZAS {
            if !l.programa(p).exists() {
                return Err(format!("Falta {}", l.programa(p).display()));
            }
        }
        relevar(&l)?;
        let postgres = l.postgres()?;
        let clave = preparar_base(&l, &postgres)?;
        let o = Self { lugar: l, postgres, parar: Aviso::default(), hilos: vec![] };
        // Desde aquí, lo que falle apaga lo que ya se encendió.
        match o.resto(&clave) {
            Ok(hilos) => Ok(Self { hilos, ..o }),
            Err(e) => {
                o.apagar();
                Err(e)
            }
        }
    }

    fn resto(&self, clave: &str) -> Resultado<Vec<JoinHandle<()>>> {
        let l = &self.lugar;
        encender_base(l, &self.postgres)?;
        let s = l.pieza("servidor", clave).arg("migrar").stderr(Stdio::piped()).output().map_err(|e| e.to_string())?;
        if !s.status.success() {
            return Err(format!("No se pudo preparar la base: {}", String::from_utf8_lossy(&s.stderr).trim()));
        }
        Ok(PIEZAS
            .into_iter()
            .map(|p| {
                let (l, clave, parar) = (l.clone(), clave.to_owned(), self.parar.clone());
                thread::spawn(move || cuidar(&l, p, &clave, &parar))
            })
            .collect())
    }

    /// Espera a que el servidor conteste.
    pub fn lista(&self) -> Resultado<()> {
        let fin = Instant::now() + Duration::from_secs(30);
        while std::net::TcpStream::connect(&self.lugar.escucha).is_err() {
            if Instant::now() > fin {
                return Err(format!("El servidor no arranca. Mira {}", self.lugar.raiz.join("servidor.log").display()));
            }
            thread::sleep(Duration::from_millis(150));
        }
        Ok(())
    }

    /// Primero WhatsApp y la pantalla, que terminan lo que estén guardando; la base, al final.
    pub fn apagar(self) {
        *self.parar.0.lock().unwrap() = true;
        self.parar.1.notify_all();
        for h in self.hilos {
            let _ = h.join();
        }
        let l = &self.lugar;
        let bien = l.orden(self.postgres.join("pg_ctl")).arg("-D").arg(l.raiz.join("base")).args(["-m", "fast", "-w", "stop"]).status();
        println!("base: {}", if bien.is_ok_and(|s| s.success()) { "apagada" } else { "ya estaba apagada" });
    }
}

/// Windows no deja escribir en un programa abierto. Con esto se sabe si `local.sh` lo dejó encendido, y se le pide cerrar.
fn relevar(l: &Lugar) -> Resultado<()> {
    if fs::canonicalize(&l.bin).ok() != fs::canonicalize(l.raiz.join("bin")).ok() {
        return Ok(());
    }
    let abierto = |p: &str| OpenOptions::new().append(true).open(l.programa(p)).is_err();
    for p in PIEZAS.into_iter().filter(|p| abierto(p)) {
        let _ = File::create(l.raiz.join(format!("parar-{p}")));
    }
    let fin = Instant::now() + CIERRE;
    while let Some(p) = PIEZAS.into_iter().find(|p| abierto(p)) {
        if Instant::now() > fin {
            return Err(format!("Hay otro «{p}» de Órbita abierto y no se cierra. Reinicia la PC y vuelve a intentarlo"));
        }
        thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

/// Crea la base la primera vez. Devuelve su contraseña, que nunca sale de esta PC.
fn preparar_base(l: &Lugar, pg: &Path) -> Resultado<String> {
    let (datos, secreto) = (l.raiz.join("base"), l.raiz.join("base.clave"));
    let con = |que: &'static str| move |e: io::Error| format!("{que}: {e}");
    if datos.join("PG_VERSION").exists() {
        return fs::read_to_string(&secreto).map(|s| s.trim().to_owned()).map_err(con("No se pudo leer la clave de la base"));
    }
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    let clave: String = b.iter().map(|x| format!("{x:02x}")).collect();
    File::create(&secreto).and_then(|mut f| f.write_all(clave.as_bytes())).map_err(con("No se pudo guardar la clave de la base"))?;
    // Se crea aparte y se cambia de sitio entera: si se corta la luz a medias, la próxima vez empieza de nuevo.
    let nueva = l.raiz.join("base-a-medias");
    if nueva.exists() {
        fs::remove_dir_all(&nueva).map_err(con("No se pudo limpiar una base a medias"))?;
    }
    let s = l
        .orden(pg.join("initdb"))
        .arg("-D")
        .arg(&nueva)
        .args(["-U", "orbita", "-A", "scram-sha-256", "-E", "UTF8", "--locale=C"])
        .arg(format!("--pwfile={}", secreto.display()))
        .stderr(Stdio::piped())
        .output()
        .map_err(con("No se pudo ejecutar PostgreSQL"))?;
    if !s.status.success() {
        return Err(format!("PostgreSQL no pudo crear la base: {}", String::from_utf8_lossy(&s.stderr).trim()));
    }
    // Un antivirus que esté mirando lo recién escrito hace que Windows se niegue un momento.
    let mut intentos = 0;
    while let Err(e) = fs::rename(&nueva, &datos) {
        intentos += 1;
        if e.kind() != std::io::ErrorKind::PermissionDenied || intentos > 20 {
            return Err(con("No se pudo dejar lista la base")(e));
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Ok(clave)
}

fn encender_base(l: &Lugar, pg: &Path) -> Resultado<()> {
    let datos = l.raiz.join("base");
    let encendida = l.orden(pg.join("pg_ctl")).arg("-D").arg(&datos).arg("status").status();
    if !encendida.map_err(|e| e.to_string())?.success() {
        let s = l
            .orden(pg.join("pg_ctl"))
            .arg("-D")
            .arg(&datos)
            .arg("-l")
            .arg(l.raiz.join("base.log"))
            .args(["-w", "-o", &format!("-p {} -c listen_addresses=127.0.0.1 -c unix_socket_directories=", l.puerto), "start"])
            .status()
            .map_err(|e| e.to_string())?;
        if !s.success() {
            return Err(format!("La base no arranca. Mira {}", l.raiz.join("base.log").display()));
        }
    }
    println!("base: encendida");
    Ok(())
}

/// Espera hasta que pase el tiempo o haya que parar. Devuelve si hay que parar.
fn dormir(parar: &Aviso, cuanto: Duration) -> bool {
    let g = parar.0.lock().unwrap();
    *parar.1.wait_timeout_while(g, cuanto, |p| !*p).unwrap().0
}

fn cuidar(l: &Lugar, nombre: &str, clave: &str, parar: &Aviso) {
    let mut espera = Duration::from_secs(1);
    while !dormir(parar, Duration::ZERO) {
        let desde = Instant::now();
        match abrir(l, nombre, clave) {
            Ok(mut hijo) => {
                println!("{nombre}: encendido {}", hijo.id());
                loop {
                    match hijo.try_wait() {
                        Ok(None) => {}
                        fin => {
                            println!("{nombre}: se cerró ({fin:?})");
                            break;
                        }
                    }
                    if dormir(parar, Duration::from_millis(300)) {
                        return cerrar(nombre, hijo);
                    }
                }
            }
            Err(e) => println!("{nombre}: no se pudo abrir: {e}"),
        }
        // Si aguantó un rato, fue un tropiezo suelto: se vuelve a abrir enseguida.
        espera = if desde.elapsed() > Duration::from_secs(60) { Duration::from_secs(1) } else { (espera * 2).min(Duration::from_secs(60)) };
        dormir(parar, espera);
    }
}

fn abrir(l: &Lugar, nombre: &str, clave: &str) -> io::Result<Child> {
    let registro = l.raiz.join(format!("{nombre}.log"));
    if registro.exists() {
        let _ = fs::rename(&registro, l.raiz.join(format!("{nombre}.anterior.log")));
    }
    let f = File::create(&registro)?;
    let mut c = l.pieza(nombre, clave);
    c.arg("servir").stdin(Stdio::piped()).stdout(f.try_clone()?).stderr(f);
    if nombre == "conector" {
        c.arg(l.raiz.join("sesiones"));
    }
    c.spawn()
}

/// Cerrar su entrada es el aviso para que termine bien. Si este programa se cae, pasa lo mismo.
fn cerrar(nombre: &str, mut hijo: Child) {
    drop(hijo.stdin.take());
    let fin = Instant::now() + CIERRE;
    while matches!(hijo.try_wait(), Ok(None)) {
        if Instant::now() > fin {
            println!("{nombre}: no se cerró a tiempo");
            let _ = hijo.kill();
        }
        thread::sleep(Duration::from_millis(100));
    }
    println!("{nombre}: apagado");
}
