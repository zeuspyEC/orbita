//! Sonda W-01 a W-04: comprueba con un teléfono real qué historial entrega WhatsApp.
//!
//! No envía mensajes a nadie. La pantalla y `registro.jsonl` solo llevan conteos y fechas. La carpeta
//! de trabajo sí guarda datos privados (la sesión y los lotes originales): vive fuera del repositorio.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use orbita_historial::{Acumulado, Referencia};
use orbita_whatsapp::identidad;
use orbita_whatsapp::lotes::Lotes;
use serde_json::{Value, json};
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::*;
use whatsapp_rust::store::persistence_manager::PersistenceManager;
use whatsapp_rust::waproto::whatsapp as wa;

type Resultado<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

const AYUDA: &str = "\
Uso: orbita-sonda-whatsapp <orden> [opciones]

  comprobar              Abre el almacén y muestra la configuración. No se conecta.
  vincular               Se conecta; si no hay sesión, muestra el QR.

Opciones:
  --carpeta RUTA         Carpeta privada (por defecto %LOCALAPPDATA%\\Orbita\\sonda)
  --telefono NUMERO      Además del QR, pide un código de 8 caracteres
  --dias N               Días de historial que se piden (por defecto 1095)
  --completo             Con la sesión abierta, pide el historial completo al teléfono
  --por-chat             Pide 50 mensajes anteriores en el chat individual más activo
  --minutos N            Tiempo máximo de la prueba (por defecto 20)";

#[derive(Debug, Clone, PartialEq)]
struct Opciones {
    conectar: bool,
    carpeta: PathBuf,
    telefono: Option<String>,
    dias: u32,
    completo: bool,
    por_chat: bool,
    minutos: u64,
}

fn leer_opciones(args: &[String], carpeta: PathBuf) -> Result<Opciones, String> {
    let mut o = Opciones {
        conectar: match args.first().map(String::as_str) {
            Some("comprobar") => false,
            Some("vincular") => true,
            _ => return Err(AYUDA.into()),
        },
        carpeta,
        telefono: None,
        dias: 1095,
        completo: false,
        por_chat: false,
        minutos: 20,
    };
    let mut resto = args[1..].iter();
    while let Some(a) = resto.next() {
        let mut valor = || resto.next().ok_or(format!("Falta el valor de {a}"));
        match a.as_str() {
            "--carpeta" => o.carpeta = valor()?.into(),
            "--telefono" => {
                let solo: String = valor()?.chars().filter(char::is_ascii_digit).collect();
                if !(8..=15).contains(&solo.len()) {
                    return Err("El teléfono va con código de país, entre 8 y 15 dígitos".into());
                }
                o.telefono = Some(solo);
            }
            "--dias" => o.dias = valor()?.parse().map_err(|_| "--dias pide un número")?,
            "--minutos" => o.minutos = valor()?.parse().map_err(|_| "--minutos pide un número")?,
            "--completo" => o.completo = true,
            "--por-chat" => o.por_chat = true,
            _ => return Err(format!("Opción desconocida: {a}\n\n{AYUDA}")),
        }
    }
    Ok(o)
}

fn nombre_tipo(tipo: i32) -> &'static str {
    match tipo {
        0 => "inicial",
        1 => "estados",
        2 => "completo",
        3 => "reciente",
        4 => "nombres",
        5 => "datos",
        6 => "por-chat",
        9 => "recientes-por-pedido",
        _ => "otro",
    }
}

fn referencias(h: &wa::HistorySync) -> Vec<Referencia> {
    h.conversations
        .iter()
        .flat_map(|c| c.messages.iter().map(move |m| (c, m)))
        .filter_map(|(c, m)| {
            let info = m.message.as_option()?;
            let clave = info.key.as_option()?;
            Some(Referencia {
                chat: c.id.clone(),
                id: clave.id.clone()?,
                autor: clave.participant.clone().or_else(|| info.participant.clone()),
                propio: clave.from_me.unwrap_or(false),
                fecha: info.message_timestamp.filter(|f| *f > 0),
            })
        })
        .collect()
}

fn ahora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Fecha civil en UTC (algoritmo de Howard Hinnant).
fn dia(segundos: u64) -> String {
    let z = (segundos / 86_400) as i64 + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let a = yoe + era * 400 + i64::from(m <= 2);
    format!("{a:04}-{m:02}-{d:02}")
}

struct Registro {
    archivo: Mutex<File>,
}

impl Registro {
    fn abrir(carpeta: &Path) -> Resultado<Self> {
        let archivo = OpenOptions::new().create(true).append(true).open(carpeta.join("registro.jsonl"))?;
        Ok(Self { archivo: Mutex::new(archivo) })
    }

    fn anotar(&self, evento: &str, datos: Value) {
        println!("[{evento}] {datos}");
        let linea = json!({ "t": ahora(), "evento": evento, "datos": datos });
        let mut archivo = self.archivo.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = writeln!(archivo, "{linea}") {
            eprintln!("No se pudo escribir el registro: {e}");
        }
    }
}

/// Lo que permite volver a entrar sin otro QR. No muestra el teléfono ni las claves privadas.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Sesion {
    vinculada: bool,
    /// Comienzo de la clave pública: si cambia entre dos aperturas, la sesión no se recuperó.
    huella: String,
}

async fn leer_sesion(almacen: SqliteStore) -> Resultado<Sesion> {
    let gestor = PersistenceManager::new(Arc::new(almacen)).await?;
    let d = gestor.get_device_snapshot();
    let s = Sesion {
        vinculada: d.pn.is_some() && d.account.is_some(),
        huella: d.identity_key.public_key.public_key_bytes().iter().take(6).map(|b| format!("{b:02x}")).collect(),
    };
    gestor.flush().await?;
    Ok(s)
}

fn guardar_qr(carpeta: &Path, codigo: &str) -> Resultado<PathBuf> {
    let svg = qrcode::QrCode::new(codigo)?
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(420, 420)
        .build();
    let ruta = carpeta.join("qr.html");
    fs::write(
        &ruta,
        format!(
            "<!doctype html><meta charset=utf-8><meta http-equiv=refresh content=3>\
             <title>Vincular Órbita</title><body style='display:grid;place-items:center;\
             min-height:100vh;margin:0;background:#fff;font:18px system-ui'><div>{svg}\
             <p>WhatsApp → Dispositivos vinculados → Vincular un dispositivo</p></div>"
        ),
    )?;
    Ok(ruta)
}

#[tokio::main]
async fn main() -> Resultado<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    let o = match leer_opciones(&args, base.join("Orbita").join("sonda")) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    fs::create_dir_all(&o.carpeta)?;

    // Nunca dos procesos con la misma sesión. El sistema suelta el bloqueo aunque el proceso muera.
    let bloqueo = File::create(o.carpeta.join("en-uso.lock"))?;
    if bloqueo.try_lock().is_err() {
        return Err("Ya hay una sonda usando esta sesión".into());
    }

    let sesion = o.carpeta.join("sesion.db");
    let almacen = SqliteStore::open(sesion.to_str().ok_or("La ruta de la carpeta no es válida")?).await?;
    println!("Carpeta privada: {}", o.carpeta.display());
    println!("Identidad: Órbita, aplicación de escritorio, historial de {} días", o.dias);
    let sesion = leer_sesion(almacen.clone()).await?;
    println!("Sesión {}: {}", sesion.huella, if sesion.vinculada { "vinculada" } else { "sin vincular" });
    if !o.conectar {
        println!("Almacén abierto. No se hizo ninguna conexión.");
        return Ok(());
    }

    let registro = Arc::new(Registro::abrir(&o.carpeta)?);
    let acumulado = Arc::new(Mutex::new(Acumulado::default()));
    let (aviso, mut avisos) = tokio::sync::mpsc::unbounded_channel::<&'static str>();

    let (reg, acu, carpeta) = (registro.clone(), acumulado.clone(), o.carpeta.clone());
    let carpeta_qr = o.carpeta.clone();
    let mut constructor = Bot::builder()
        .with_backend(almacen)
        .with_device_props(identidad(o.dias))
        // Sin esto la librería confirma cada lote antes de descargarlo, y un corte lo pierde.
        .with_history_sync_capture_hook(Lotes::abrir(o.carpeta.join("lotes"))?)
        // Manual: si la sonda se anunciara en línea, el teléfono dejaría de avisar los mensajes.
        .with_presence_policy(whatsapp_rust::PresencePolicy::Manual)
        .on_qr_code(move |codigo, vence| {
            let carpeta = carpeta_qr.clone();
            async move {
                match guardar_qr(&carpeta, &codigo) {
                    Ok(r) => println!("QR listo ({} s): {}", vence.as_secs(), r.display()),
                    Err(e) => eprintln!("No se pudo crear el QR: {e}"),
                }
            }
        })
        .on_pair_code(|codigo, vence| async move {
            println!("Código de vinculación ({} s): {codigo}", vence.as_secs());
        })
        .on_event(move |evento, _| {
            let (reg, acu, carpeta, aviso) = (reg.clone(), acu.clone(), carpeta.clone(), aviso.clone());
            async move {
                match &*evento {
                    Event::HistorySync(lote) => {
                        // El original ya está en disco: lo guardó `Lotes` antes de confirmarlo.
                        let Some(h) = lote.get() else {
                            reg.anotar("lote-ilegible", json!({ "tipo": nombre_tipo(lote.sync_type()) }));
                            return;
                        };
                        let refs = referencias(h);
                        let (r, total) = {
                            let mut a = acu.lock().unwrap_or_else(|e| e.into_inner());
                            (a.sumar(h.conversations.len(), &refs), a.total())
                        };
                        reg.anotar("historial", json!({
                            "tipo": nombre_tipo(lote.sync_type()),
                            "orden": lote.chunk_order(),
                            "progreso": lote.progress(),
                            "chats": r.chats,
                            "mensajes": r.mensajes,
                            "nuevos": r.nuevos,
                            "repetidos": r.repetidos,
                            "sin_fecha": r.sin_fecha,
                            "desde": r.desde.map(dia),
                            "hasta": r.hasta.map(dia),
                            "nombres": h.pushnames.len(),
                            "pares_lid": h.phone_number_to_lid_mappings.len(),
                            "total": total,
                        }));
                        let _ = aviso.send("historial");
                    }
                    Event::FullHistorySyncOnDemandResponse(r) => {
                        reg.anotar("respuesta-completo", json!({ "codigo": format!("{:?}", r.response_code) }));
                    }
                    Event::PairSuccess(p) => {
                        let listo = "<!doctype html><meta charset=utf-8><title>Órbita</title>\
                                     <h1 style='font:32px system-ui;text-align:center;margin-top:30vh'>Vinculado. Ya puedes cerrar esta página.</h1>";
                        let _ = fs::write(carpeta.join("qr.html"), listo);
                        reg.anotar("vinculado", json!({ "plataforma": p.platform }));
                    }
                    Event::PairError(_) => reg.anotar("error-al-vincular", Value::Null),
                    Event::Connected(_) => {
                        reg.anotar("conectado", Value::Null);
                        let _ = aviso.send("conectado");
                    }
                    Event::Disconnected(_) => reg.anotar("desconectado", Value::Null),
                    Event::LoggedOut(_) => {
                        reg.anotar("sesion-cerrada", Value::Null);
                        let _ = aviso.send("fin");
                    }
                    Event::TemporaryBan(_) => {
                        reg.anotar("bloqueo-temporal", Value::Null);
                        let _ = aviso.send("fin");
                    }
                    Event::ClientOutdated(_) => {
                        reg.anotar("version-rechazada", Value::Null);
                        let _ = aviso.send("fin");
                    }
                    Event::Messages(m) => reg.anotar("en-vivo", json!({ "mensajes": m.len() })),
                    _ => {}
                }
            }
        });
    let reg = registro.clone();
    constructor = constructor.on_pair_code_error(move |e, _| {
        let reg = reg.clone();
        async move { reg.anotar("codigo-rechazado", json!({ "motivo": format!("{:?}", e.rejection) })) }
    });
    if let Some(telefono) = o.telefono.clone() {
        constructor = constructor.with_pair_code(PairCodeOptions { phone_number: telefono, ..Default::default() });
    }
    let bot = constructor.build().await?;
    let cliente = bot.client();
    let mut tarea = tokio::spawn(bot.run());

    let limite = tokio::time::Instant::now() + Duration::from_secs(o.minutos * 60);
    let (mut conectado, mut pedido) = (false, false);
    loop {
        // Las peticiones salen cuando el historial lleva 60 s sin llegar, para no mezclar lotes.
        let calma = tokio::time::sleep(Duration::from_secs(60));
        tokio::select! {
            _ = tokio::time::sleep_until(limite) => break println!("Se cumplió el tiempo de la prueba."),
            _ = tokio::signal::ctrl_c() => break println!("Detenida por el usuario."),
            fin = &mut tarea => {
                registro.anotar("fin-de-conexion", json!({ "motivo": format!("{fin:?}") }));
                return Ok(());
            }
            a = avisos.recv() => match a {
                Some("conectado") => conectado = true,
                Some("fin") | None => break,
                _ => {}
            },
            _ = calma, if conectado && !pedido => {
                pedido = true;
                if o.completo {
                    let r = cliente.request_full_history_sync(None, Some(o.dias)).await;
                    registro.anotar("pedido-completo", json!({ "enviado": r.is_ok(), "error": r.err().map(|e| e.to_string()) }));
                }
                if o.por_chat {
                    let m = {
                        let a = acumulado.lock().unwrap_or_else(|e| e.into_inner());
                        a.chat_mas_activo(|c| c.ends_with("@lid") || c.ends_with("@s.whatsapp.net"))
                            .and_then(|c| a.mas_antiguo(c).cloned())
                    };
                    match m.and_then(|m| Some((m.chat.parse::<Jid>().ok()?, m.fecha?, m))) {
                        Some((chat, fecha, m)) => {
                            let r = cliente
                                .fetch_message_history(&chat, &m.id, m.propio, fecha as i64 * 1000, 50)
                                .await;
                            registro.anotar("pedido-por-chat", json!({
                                "antes_de": dia(fecha), "enviado": r.is_ok(), "error": r.err().map(|e| e.to_string()),
                            }));
                        }
                        None => registro.anotar("pedido-por-chat", json!({ "enviado": false, "error": "no hay un chat con historial" })),
                    }
                }
            }
        }
    }

    // Cierra la conexión sin desvincular: la sesión queda guardada para la siguiente prueba.
    // Si algo no se guardó, la sesión podría pedir otro QR: queda anotado.
    let cierre = cliente.shutdown().await;
    registro.anotar("cierre", json!({
        "limpio": cierre.is_clean(), "sesion_guardada": cierre.device.is_ok(),
        "error": cierre.device.as_ref().err().map(|e| e.to_string()),
    }));
    let _ = tokio::time::timeout(Duration::from_secs(15), tarea).await;
    let _ = fs::remove_file(o.carpeta.join("qr.html"));
    let a = acumulado.lock().unwrap_or_else(|e| e.into_inner());
    registro.anotar("resumen", json!({ "mensajes": a.total(), "desde": a.desde().map(dia) }));
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use whatsapp_rust::waproto::whatsapp::device_props::PlatformType;

    #[tokio::test]
    async fn la_sesion_se_recupera_tras_cerrar_y_volver_a_abrir() {
        let carpeta = std::env::temp_dir().join(format!("orbita-sesion-{}", std::process::id()));
        fs::create_dir_all(&carpeta).unwrap();
        let ruta = carpeta.join("sesion.db");
        let abrir = || async { SqliteStore::open(ruta.to_str().unwrap()).await.unwrap() };

        let nueva = leer_sesion(abrir().await).await.unwrap();
        assert!(!nueva.vinculada);
        // Una vinculación inventada, escrita por el mismo camino que usa la librería.
        {
            let g = PersistenceManager::new(Arc::new(abrir().await)).await.unwrap();
            g.modify_device(|d| {
                d.core.pn = Some("15550000001:7@s.whatsapp.net".parse().unwrap());
                d.core.account = Some(Arc::new(wa::ADVSignedDeviceIdentity::default()));
            })
            .await;
            g.flush().await.unwrap();
        }
        let recuperada = leer_sesion(abrir().await).await.unwrap();
        assert!(recuperada.vinculada);
        assert_eq!(recuperada.huella, nueva.huella, "son las mismas claves");
        assert_eq!(leer_sesion(abrir().await).await.unwrap(), recuperada);
        let _ = fs::remove_dir_all(carpeta);
    }

    fn op(args: &[&str]) -> Result<Opciones, String> {
        leer_opciones(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>(), "x".into())
    }

    #[test]
    fn sin_orden_no_se_conecta() {
        assert!(op(&[]).is_err());
        assert!(!op(&["comprobar"]).unwrap().conectar);
        assert!(op(&["vincular", "--nada"]).is_err());
        assert!(op(&["vincular", "--dias"]).is_err());
    }

    #[test]
    fn el_telefono_se_limpia_y_se_valida() {
        assert_eq!(op(&["vincular", "--telefono", "+1 555-123-4567"]).unwrap().telefono.unwrap(), "15551234567");
        assert!(op(&["vincular", "--telefono", "123"]).is_err());
    }

    #[test]
    fn la_identidad_es_propia_y_pide_historial_completo() {
        let i = identidad(1095);
        assert_eq!(i.os.as_deref(), Some("Orbita"));
        assert_eq!(i.platform_type, Some(PlatformType::DESKTOP));
        assert_eq!(i.require_full_sync, Some(true));
        assert_eq!(i.history_sync_config.unwrap().full_sync_days_limit, Some(1095));
    }

    #[test]
    fn las_fechas_son_correctas() {
        assert_eq!(dia(0), "1970-01-01");
        assert_eq!(dia(951_782_400), "2000-02-29");
        assert_eq!(dia(1_796_083_199), "2026-11-30");
    }
}
