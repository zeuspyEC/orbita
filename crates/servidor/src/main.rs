use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use orbita_datos::sqlx::{self, postgres::PgPoolOptions};
use orbita_datos::sesiones::{self, Persona};
use orbita_datos::{al_dia, migrar, respaldo, respuestas};
use orbita_servidor::interes::RASGOS;
use orbita_servidor::{Carpetas, acceso, aprender, catalogo, cerebro, flujos, propuestas, rutas, vigilar, voz};

type Resultado<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

const AYUDA: &str = "\
Uso: orbita-servidor <orden>

  migrar                                Crea o actualiza las tablas. Antes hace una copia en ORBITA_COPIAS.
  respaldar CARPETA                     Copia la base en una carpeta nueva ahí dentro, sin detener nada.
  comprobar COPIA                       Lee una copia entera y la compara con sus huellas.
  restaurar COPIA                       Carga una copia en una base vacía.
  crear-empresa EMPRESA NOMBRE CORREO   Crea una empresa y su dueño. Lee la contraseña de la entrada estándar.
  importar-respuestas EMPRESA ARCHIVO   Agrega respuestas propuestas desde un JSON de temas y textos.
  conectar-catalogo EMPRESA DIRECCION   Conecta el catálogo de vehículos. Lee la clave de la entrada estándar.
  poner-reglas EMPRESA                  Crea las reglas de fábrica si no hay ninguna. No enciende nada.
  nueva-clave EMPRESA                   Cambia la contraseña del dueño, leída de la entrada estándar, y cierra sus sesiones.
  estudiar EMPRESA                      Muestra qué se aprende de las conversaciones. No cambia nada ni enseña mensajes.
  exportar-aprendizaje EMPRESA ARCHIVO  Escribe solo números, para entrenar en otra parte.
  recibir-pesos EMPRESA ARCHIVO         Prueba pesos entrenados fuera. Mandan solo si aciertan más con tus clientes.
  cerebro EMPRESA                       Repasa lo de hoy: dónde falló, qué aprendió y cómo va. Lo hace sola; esto es para verlo.
  entrenar-red EMPRESA                  Enseña a la red neuronal con los chats de aquí. Manda la nueva solo si le gana a la de antes.
  vigilar EMPRESA                       Un renglón por cada cosa que hace Órbita, en vivo y sin datos de clientes.
  servir                                Atiende la interfaz.

Configuración (variables de entorno):
  ORBITA_BASE      postgres://usuario:clave@servidor/base (obligatoria)
  ORBITA_ESCUCHA   Dirección y puerto (por defecto 127.0.0.1:18100, solo esta PC)
  ORBITA_COPIAS    Carpeta para una copia diaria; se conservan las 7 últimas
  ORBITA_ARCHIVOS  Carpeta de fotos, audios y documentos, la misma del conector
  ORBITA_SECRETOS  Carpeta de las claves de otros servicios
  ORBITA_VOZ       Carpeta del modelo que escucha las notas de voz (se descarga desde la pantalla)
  ORBITA_SIGNIFICADO  Carpeta del modelo que entiende por significado (si no se indica, `cerebro/significado` al lado de los archivos)
  ORBITA_HTTPS     1 si se publica detrás de HTTPS";

#[tokio::main]
async fn main() -> Resultado<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["migrar"] | ["servir"] | ["respaldar" | "restaurar", _] | ["crear-empresa", _, _, _] | ["importar-respuestas" | "conectar-catalogo" | "exportar-aprendizaje" | "recibir-pesos", _, _] | ["poner-reglas" | "nueva-clave" | "estudiar" | "vigilar" | "cerebro" | "entrenar-red", _] => {}
        ["comprobar", copia] => {
            mostrar(&respaldo::verificar(Path::new(copia))?);
            return Ok(());
        }
        _ => {
            eprintln!("{AYUDA}");
            std::process::exit(2);
        }
    }
    let copias = std::env::var_os("ORBITA_COPIAS").map(PathBuf::from);
    let url = std::env::var("ORBITA_BASE").map_err(|_| "Falta ORBITA_BASE")?;
    // Unas cuantas siempre abiertas: con la PC muy cargada, Windows a veces se niega a abrir otra.
    // Al prender la PC, con todo arrancando a la vez, la base puede tardar: preparar las tablas lo espera.
    let paciencia = std::time::Duration::from_secs(if args.first() == Some(&"migrar") { 180 } else { 30 });
    let base = PgPoolOptions::new().min_connections(4).max_connections(10).acquire_timeout(paciencia).connect(&url).await?;
    let carpeta = |v: &str| std::env::var_os(v).map(PathBuf::from);
    let carpetas = Carpetas { archivos: carpeta("ORBITA_ARCHIVOS"), secretos: carpeta("ORBITA_SECRETOS"), voz: carpeta("ORBITA_VOZ") };
    let quien = async |empresa: &str| -> Resultado<Persona> {
        Ok(sesiones::dueno(&base, empresa.parse()?).await?.ok_or("Esa empresa no existe")?)
    };
    match args.as_slice() {
        ["migrar"] => {
            let con_datos: bool =
                sqlx::query_scalar("SELECT to_regclass('public.empresas') IS NOT NULL").fetch_one(&base).await?;
            if con_datos && !al_dia(&base).await? {
                let copias = copias.ok_or("Indica en ORBITA_COPIAS dónde guardar la copia previa")?;
                println!("Copia previa: {}", respaldo::respaldar(&base, &copias).await?.display());
            }
            migrar(&base).await?;
            println!("Base al día.");
        }
        ["respaldar", carpeta] => {
            let nueva = respaldo::respaldar(&base, Path::new(carpeta)).await?;
            println!("{}", nueva.display());
            mostrar(&respaldo::verificar(&nueva)?);
        }
        ["restaurar", copia] => mostrar(&respaldo::restaurar(&base, Path::new(copia)).await?),
        ["importar-respuestas", empresa, archivo] => {
            let nuevas = propuestas::leer(&std::fs::read_to_string(archivo)?)?;
            let n = respuestas::importar(&base, empresa.parse()?, &nuevas).await?;
            println!("{n} respuestas nuevas, {} ya estaban.", nuevas.len() as u64 - n);
        }
        ["crear-empresa", empresa, nombre, correo] => {
            let mut clave = String::new();
            std::io::stdin().read_line(&mut clave)?;
            let cifrada = acceso::cifrar(clave.trim_end_matches(['\r', '\n']))?;
            let id = sesiones::crear_empresa(&base, empresa, nombre, correo, &cifrada).await?;
            println!("Empresa {id} creada.");
        }
        ["conectar-catalogo", empresa, direccion] => {
            let p = quien(empresa).await?;
            let mut clave = String::new();
            std::io::stdin().read_line(&mut clave)?;
            catalogo::enlazar(&base, &carpetas, &p, direccion, &clave).await.map_err(|e| format!("{e:?}"))?;
            println!("Catálogo conectado: {} vehículos.", orbita_datos::catalogo::listar(&base, p.empresa).await?.len());
        }
        // Para quien olvidó la suya: solo desde la consola de esta PC, que ya da acceso a la base.
        ["nueva-clave", empresa] => {
            let p = quien(empresa).await?;
            let mut clave = String::new();
            std::io::stdin().read_line(&mut clave)?;
            let cifrada = acceso::cifrar(clave.trim_end_matches(['\r', '\n']))?;
            sesiones::cambiar_clave(&base, p.empresa, p.usuario, &cifrada, None).await?;
            println!("Contraseña de {} cambiada. Sus sesiones abiertas se cerraron.", p.nombre);
        }
        ["poner-reglas", empresa] => {
            flujos::poner_reglas(&base, &quien(empresa).await?).await.map_err(|e| format!("{e:?}"))?;
            println!("Reglas listas. Nada queda encendido.");
        }
        ["estudiar", empresa] => {
            let m = aprender::momentos_de(&base, empresa.parse()?).await?;
            println!("{} momentos de conversaciones que ya terminaron.", m.len());
            let clientes: std::collections::HashSet<i64> = m.iter().map(|x| x.cliente).collect();
            let llegaron: std::collections::HashSet<i64> = m.iter().filter(|x| x.cita).map(|x| x.cliente).collect();
            println!("{} clientes; {} quedaron en venir.", clientes.len(), llegaron.len());
            match aprender::estudiar(&m) {
                None => println!("Faltan casos para concluir algo: manda el sentido común."),
                Some(i) => {
                    println!("Acierto con clientes que no vio: {:.3} (sentido común solo: {:.3})", i.aprendido.0, i.partida.0);
                    println!("Error: {:.4} (sentido común solo: {:.4})", i.aprendido.1, i.partida.1);
                    for (r, w) in RASGOS.iter().zip(i.pesos) {
                        println!("  {:<14} {:>6.2}  antes {:>5.2}", r.0, w, r.1);
                    }
                }
            }
        }
        ["exportar-aprendizaje", empresa, archivo] => {
            let m = aprender::momentos_de(&base, empresa.parse()?).await?;
            std::fs::write(archivo, aprender::en_csv(&m))?;
            println!("{} renglones de números en {archivo}", m.len());
        }
        ["recibir-pesos", empresa, archivo] => {
            let (nuevo, antes, manda) = aprender::recibir(&base, empresa.parse()?, &std::fs::read_to_string(archivo)?).await?;
            println!("Acierto {nuevo:.3}; el de hoy, {antes:.3}. {}", if manda { "Desde ahora manda el nuevo." } else { "Se queda el de hoy." });
        }
        ["vigilar", empresa] => vigilar::vigilar(&base, empresa.parse()?).await?,
        ["cerebro", empresa] => println!("{}", cerebro::informe(&base, empresa.parse()?).await?),
        ["entrenar-red", empresa] => println!("{}", cerebro::estudiar(&base, &carpetas, empresa.parse()?).await?),
        _ => servir(base, carpetas, copias).await?,
    }
    Ok(())
}

fn mostrar(c: &respaldo::Copia) {
    println!("Copia correcta · versión {}", c.version);
    for t in &c.tablas {
        println!("  {:<15} {:>8} filas", t.nombre, t.filas);
    }
}

/// Una copia al día mientras el servidor esté encendido.
async fn copiar_cada_dia(base: sqlx::PgPool, copias: PathBuf, archivos: Option<PathBuf>) {
    loop {
        match respaldo::al_dia(&base, &copias, Duration::from_secs(24 * 3600), 7).await {
            Ok(Some(c)) => println!("copia de seguridad: {}", c.display()),
            Ok(None) => {}
            Err(e) => eprintln!("no se pudo hacer la copia de seguridad: {e}"),
        }
        if let Some(a) = &archivos
            && let Err(e) = respaldo::comprobantes(&base, a, &copias).await
        {
            eprintln!("no se pudieron copiar los comprobantes: {e}");
        }
        tokio::time::sleep(Duration::from_secs(3600)).await;
    }
}

async fn servir(base: sqlx::PgPool, carpetas: Carpetas, copias: Option<PathBuf>) -> Resultado<()> {
    if !al_dia(&base).await? {
        return Err("Las tablas no están al día: ejecuta «migrar»".into());
    }
    let escucha: SocketAddr = std::env::var("ORBITA_ESCUCHA").unwrap_or_else(|_| "127.0.0.1:18100".into()).parse()?;
    let https = std::env::var("ORBITA_HTTPS").is_ok_and(|v| v == "1");
    if !escucha.ip().is_loopback() && !https {
        return Err("Fuera de esta PC las contraseñas viajarían sin cifrar: usa HTTPS y ORBITA_HTTPS=1".into());
    }
    if let Some(copias) = copias {
        tokio::spawn(copiar_cada_dia(base.clone(), copias, carpetas.archivos.clone()));
    }
    tokio::spawn(catalogo::mantener(base.clone(), carpetas.clone()));
    tokio::spawn(flujos::mantener(base.clone(), carpetas.clone()));
    tokio::spawn(orbita_servidor::faltas::mantener(base.clone(), carpetas.clone()));
    tokio::spawn(aprender::mantener(base.clone()));
    tokio::spawn(cerebro::mantener(base.clone(), carpetas.clone()));
    tokio::spawn(voz::mantener(base.clone(), carpetas.clone()));
    let app = rutas(base, carpetas, https).await?;
    let puerto = tokio::net::TcpListener::bind(escucha).await?;
    println!("Órbita en http://{}", puerto.local_addr()?);
    let (cerrar, cerrando) = tokio::sync::oneshot::channel();
    let servidor = axum::serve(puerto, app.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(async {
        apagar().await;
        let _ = cerrar.send(());
    });
    // El teléfono puede estar esperando avisos hasta cuatro minutos: para terminar lo que se estaba contestando bastan cinco segundos.
    let prisa = async {
        let _ = cerrando.await;
        tokio::time::sleep(Duration::from_secs(5)).await;
    };
    tokio::select! {
        r = servidor.into_future() => r?,
        () = prisa => {}
    }
    Ok(())
}

/// Ctrl+C, o que quien lo lanzó cierre la entrada estándar: en Windows es la forma de pedir un cierre limpio.
async fn apagar() {
    if std::env::var_os("ORBITA_CIERRE_POR_ENTRADA").is_none() {
        let _ = tokio::signal::ctrl_c().await;
        return;
    }
    // Un hilo suelto: si llega Ctrl+C, la lectura pendiente no impide terminar.
    let (avisar, aviso) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        let _ = avisar.send(());
    });
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = aviso => {}
    }
}
