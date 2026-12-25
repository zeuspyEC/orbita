//! Mantiene abierta la sesión de WhatsApp: guarda en la base lo que llega y entrega lo que una persona respondió.
//!
//! Cada mensaje se confirma a WhatsApp solo cuando ya está en la base: si el programa o la PC se
//! caen antes, WhatsApp lo vuelve a entregar.

mod adjuntos;
mod etiquetas;
mod temporales;
mod gestion;
mod grupos;
mod salida;

use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use orbita_datos::conexiones::{self, Estado};
use orbita_datos::mensajes::Origen;
use orbita_datos::sqlx::{self, PgPool, postgres::PgPoolOptions};
use orbita_datos::vinculacion::{self, Clave, Cuenta, Intento};
use orbita_whatsapp::historial;
use orbita_whatsapp::lotes::{self, Lotes};
use orbita_whatsapp::vivo;
use tokio::sync::{broadcast, watch};
use whatsapp_rust::bot::Bot;
use whatsapp_rust::client::DeregistrationOutcome;
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::store::SqliteStore;
use whatsapp_rust::store::persistence_manager::PersistenceManager;
use whatsapp_rust::wacore::types::call::ElsewhereOutcome;
use whatsapp_rust::wacore::types::events::{Event, InboundMessage};
use whatsapp_rust::{Client, InboundDurabilityHook, PresencePolicy, async_trait};

/// Cada cuánto dice que sigue vivo. Muy por debajo de lo que se tarda en darlo por caído.
const LATIDO: Duration = Duration::from_secs(10);

type Fallo = Box<dyn Error + Send + Sync>;

const AYUDA: &str = "\
Uso: orbita-conector <orden>

  crear-conexion EMPRESA NOMBRE   Registra un número de WhatsApp y muestra su identificador
  importar CONEXION CARPETA       Pasa a la base los lotes de historial guardados. No se conecta
  resumen CONEXION CARPETA        Conteos y fechas de lo recibido. No muestra textos, nombres ni teléfonos
  servir CARPETA                  Atiende todos los números hasta que se detenga. Cada uno tiene ahí su carpeta
  desvincular CARPETA             Quita de WhatsApp el dispositivo de esa carpeta. Los mensajes guardados se quedan

ORBITA_BASE indica la base de datos.
ORBITA_ARCHIVOS es la carpeta para fotos, audios y documentos. Sin ella no se descargan.";

/// Repite hasta que la base conteste. Rendirse sería peor: WhatsApp no vuelve a entregar un mensaje
/// hasta la próxima reconexión, que puede tardar horas. Solo se rinde si la base rechaza el dato.
async fn insistir<T, F>(que: &str, mut f: impl FnMut() -> F) -> sqlx::Result<T>
where
    F: Future<Output = sqlx::Result<T>>,
{
    let mut espera = Duration::from_millis(250);
    loop {
        match f().await {
            Ok(v) => return Ok(v),
            Err(e) if rechazo(&e) => {
                eprintln!("la base rechazó {que}: {e}");
                return Err(e);
            }
            Err(e) => eprintln!("no se pudo guardar {que}, se reintenta en {} ms: {e}", espera.as_millis()),
        }
        tokio::time::sleep(espera).await;
        espera = (espera * 2).min(Duration::from_secs(5));
    }
}

/// Clases 22 y 23 de PostgreSQL: dato no válido o que incumple una regla. Repetir daría lo mismo.
fn rechazo(e: &sqlx::Error) -> bool {
    match e {
        sqlx::Error::Database(d) => d.code().is_some_and(|c| c.starts_with("22") || c.starts_with("23")),
        _ => false,
    }
}

/// Guarda antes de confirmar.
struct Guardian {
    base: PgPool,
    empresa: i64,
    conexion: i64,
    permiso: watch::Receiver<Option<bool>>,
}

/// Vuelve cuando hay que apagar.
async fn apagado(parar: &mut watch::Receiver<bool>) {
    let _ = parar.wait_for(|x| *x).await;
}

/// Espera a saber si el teléfono que entró es el de esta conexión.
async fn permitido(p: &watch::Receiver<Option<bool>>) -> bool {
    p.clone().wait_for(Option::is_some).await.is_ok_and(|x| *x == Some(true))
}

#[async_trait]
impl InboundDurabilityHook for Guardian {
    async fn on_messages(&self, _: Arc<Client>, lote: &[InboundMessage]) -> Result<(), Fallo> {
        if !permitido(&self.permiso).await {
            return Err("el teléfono es de otro número".into());
        }
        let antes = Instant::now();
        // Si falla, queda sin confirmar y WhatsApp lo entrega de nuevo al reconectar.
        let n = insistir("un mensaje", || vivo::guardar(&self.base, self.empresa, self.conexion, lote)).await?;
        println!("recibidos {} · nuevos {n} · {} ms", lote.len(), antes.elapsed().as_millis());
        Ok(())
    }
}

async fn importar(base: &PgPool, empresa: i64, conexion: i64, carpeta: &Path) -> Result<(), Fallo> {
    let mut total = historial::Informe::default();
    let lotes = Lotes::abrir(carpeta.join("lotes"))?.listar()?;
    // Dos vueltas: los nombres pueden venir en un lote anterior al de los chats.
    for vuelta in 0..2 {
        for ruta in &lotes {
            let h = lotes::leer(ruta)?;
            if vuelta == 0 {
                total.sumar(&historial::guardar(base, empresa, conexion, &h, Origen::Historial).await?);
            } else {
                historial::guardar_nombres(base, empresa, conexion, &h).await?;
            }
        }
    }
    println!("historial: {} lotes · {total:?}", lotes.len());
    Ok(())
}

async fn resumen(base: &PgPool, empresa: i64, conexion: i64, carpeta: &Path) -> Result<(), Fallo> {
    println!("Por qué terminó el historial de cada chat, según el teléfono:");
    let mut omitidos = BTreeMap::new();
    for ruta in Lotes::abrir(carpeta.join("lotes"))?.listar()? {
        let h = lotes::leer(&ruta)?;
        let mut motivos = BTreeMap::<String, usize>::new();
        for c in &h.conversations {
            *motivos.entry(format!("{:?}", c.end_of_history_transfer_type)).or_default() += 1;
        }
        println!("  {:?}: {motivos:?}", h.sync_type);
        omitidos.extend(historial::omitidos(&h));
    }
    let mut causas = BTreeMap::<&str, usize>::new();
    for causa in omitidos.values() {
        *causas.entry(causa).or_default() += 1;
    }
    println!("Mensajes distintos que no se guardan, por causa:\n  {causas:?}");
    const CONSULTAS: [(&str, &str); 8] = [
        ("Conversaciones (tipo · total · con contacto · con fecha)",
         "SELECT concat_ws(' · ', tipo, count(*), count(contacto_id), count(ultimo_mensaje_en)) FROM conversaciones
          WHERE empresa_id = $1 AND conexion_id = $2 GROUP BY tipo"),
        ("Conversaciones sin ningún mensaje",
         "SELECT count(*)::text FROM conversaciones c WHERE empresa_id = $1 AND conexion_id = $2
          AND NOT EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = c.id)"),
        ("Mensajes por conversación (1 · 2 a 20 · más de 20 · máximo)",
         "SELECT concat_ws(' · ', count(*) FILTER (WHERE n = 1), count(*) FILTER (WHERE n BETWEEN 2 AND 20),
                 count(*) FILTER (WHERE n > 20), max(n))
          FROM (SELECT count(*) n FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id
                WHERE c.empresa_id = $1 AND c.conexion_id = $2 GROUP BY c.id) t"),
        ("Contactos por origen del nombre",
         "SELECT concat_ws(' · ', coalesce(k.nombre_origen, 'sin nombre'), count(*)) FROM contactos k
          JOIN conversaciones c ON c.contacto_id = k.id WHERE c.empresa_id = $1 AND c.conexion_id = $2
          GROUP BY k.nombre_origen"),
        ("Contactos por tipo de identidad",
         "SELECT concat_ws(' · ', t, count(*)) FROM (SELECT string_agg(DISTINCT i.tipo, '+' ORDER BY i.tipo) t
          FROM identidades i JOIN conversaciones c ON c.contacto_id = i.contacto_id
          WHERE c.empresa_id = $1 AND c.conexion_id = $2 GROUP BY i.contacto_id) x GROUP BY t"),
        ("Mensajes por origen y tipo",
         "SELECT concat_ws(' · ', m.origen, m.tipo, count(*)) FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id
          WHERE c.empresa_id = $1 AND c.conexion_id = $2 GROUP BY m.origen, m.tipo ORDER BY count(*) DESC"),
        ("Autores en grupos por tipo de dirección",
         "SELECT concat_ws(' · ', split_part(m.autor_externo, '@', 2), count(*)) FROM mensajes m
          JOIN conversaciones c ON c.id = m.conversacion_id
          WHERE c.empresa_id = $1 AND c.conexion_id = $2 AND m.autor_externo <> '' GROUP BY split_part(m.autor_externo, '@', 2)"),
        ("Por semana (desde · mensajes · conversaciones)",
         "SELECT concat_ws(' · ', date_trunc('week', m.enviado_en)::date, count(*), count(DISTINCT c.id)) FROM mensajes m
          JOIN conversaciones c ON c.id = m.conversacion_id WHERE c.empresa_id = $1 AND c.conexion_id = $2
          GROUP BY date_trunc('week', m.enviado_en) ORDER BY date_trunc('week', m.enviado_en)"),
    ];
    for (titulo, consulta) in CONSULTAS {
        let v: Vec<String> = sqlx::query_scalar(consulta).bind(empresa).bind(conexion).fetch_all(base).await?;
        println!("{titulo}:\n  {}", v.join("\n  "));
    }
    Ok(())
}

/// Mientras se desvincula no se confirma nada: lo que llegue sigue pendiente para los demás dispositivos.
struct SinGuardar;

#[async_trait]
impl InboundDurabilityHook for SinGuardar {
    async fn on_messages(&self, _: Arc<Client>, _: &[InboundMessage]) -> Result<(), Fallo> {
        Err("se está desvinculando".into())
    }
}

async fn desvincular(carpeta: &Path) -> Result<(), Fallo> {
    if !carpeta.join("sesion.db").exists() {
        return Err("En esa carpeta no hay una sesión".into());
    }
    let _bloqueo = gestion::bloquear(carpeta)?;
    let almacen = abrir(carpeta).await?;
    if numero_en(almacen.clone()).await?.is_none() {
        return Err("Esa sesión no está vinculada a ningún teléfono".into());
    }
    let (listo, mut conectado) = watch::channel(false);
    let bot = Bot::builder()
        .with_backend(almacen)
        .with_inbound_durability_hook(SinGuardar)
        .with_presence_policy(PresencePolicy::Manual)
        .on_event(move |evento, _| {
            if matches!(&*evento, Event::Connected(_)) {
                listo.send_replace(true);
            }
            async {}
        })
        .build()
        .await?;
    let cliente = bot.client();
    let tarea = tokio::spawn(bot.run());
    let llego = tokio::time::timeout(Duration::from_secs(60), conectado.wait_for(|x| *x)).await.is_ok_and(|r| r.is_ok());
    let r = if llego { Some(cliente.logout().await.deregistration) } else { None };
    if r.is_none() {
        let _ = cliente.shutdown().await;
    }
    let _ = tokio::time::timeout(Duration::from_secs(10), tarea).await;
    match r {
        Some(DeregistrationOutcome::Confirmed) => println!("WhatsApp confirmó que quitó el dispositivo."),
        Some(otro) => return Err(format!("WhatsApp no lo confirmó: {otro:?}. Míralo en el teléfono").into()),
        None => return Err("No se pudo conectar, así que sigue vinculado".into()),
    }
    Ok(())
}

/// Cómo terminó una conexión y, con eso, qué corresponde hacer después.
enum Fin {
    Apagado,
    /// Un corte: se vuelve a abrir.
    Reintentar,
    /// Reintentar sola lo empeoraría: espera a que una persona lo pida.
    Detenida(&'static str),
    /// El teléfono quitó este dispositivo: esa sesión ya no sirve.
    Cerrada(&'static str),
    SinVincular,
    /// Entró un teléfono que no es el de esta conexión.
    Ajena { desde: SystemTime },
}

async fn abrir(carpeta: &Path) -> Result<SqliteStore, Fallo> {
    Ok(SqliteStore::open(carpeta.join("sesion.db").to_str().ok_or("Ruta no válida")?).await?)
}

async fn numero_en(almacen: SqliteStore) -> Result<Option<String>, Fallo> {
    let gestor = PersistenceManager::new(Arc::new(almacen)).await?;
    let numero = gestor.get_device_snapshot().pn.as_ref().map(|j| j.user.to_string());
    gestor.flush().await?;
    Ok(numero)
}

/// El teléfono que entró en esa sesión, si entró alguno.
async fn numero_de(carpeta: &Path) -> Result<Option<String>, Fallo> {
    numero_en(abrir(carpeta).await?).await
}

/// Historial que se pide al entrar.
const DIAS: u32 = 1095;
/// Lo que dura un intento de entrar. Cada código vence antes; WhatsApp los va renovando.
const PLAZO: Duration = Duration::from_secs(300);

fn rechazo_de(c: Cuenta) -> Option<&'static str> {
    match c {
        Cuenta::Suya => None,
        Cuenta::OtroNumero => Some("Ese teléfono no es el de este número. Para otro WhatsApp, agrega un número nuevo"),
        Cuenta::YaEnOtra => Some("Ese WhatsApp ya está agregado en Órbita con otro nombre"),
    }
}

/// Mantiene abierta una conexión hasta que algo la termine. Con `pedido`, alguien espera en la pantalla.
async fn conectar(
    base: PgPool,
    empresa: i64,
    conexion: i64,
    carpeta: &Path,
    pedido: Option<Intento>,
    mut parar: watch::Receiver<bool>,
) -> Result<Fin, Fallo> {
    let (desde, inicio) = (SystemTime::now(), Instant::now());
    let almacen = abrir(carpeta).await?;
    let numero = numero_en(almacen.clone()).await?;
    let entrando = numero.is_none();
    let intento = pedido.as_ref().map(|p| p.intento);
    if entrando && pedido.is_none() {
        return Ok(Fin::SinVincular);
    }
    if let Some(n) = &numero
        && let Some(m) = rechazo_de(vinculacion::comprobar_cuenta(&base, conexion, n).await?)
    {
        if let Some(i) = intento {
            vinculacion::terminar(&base, i, Err(m)).await?;
        }
        return Ok(Fin::Detenida(m));
    }
    let (permiso, _) = watch::channel((!entrando).then_some(true));
    let permiso = Arc::new(permiso);

    // Antes de conectar: una edición puede referirse a un mensaje que solo está en un lote sin pasar a la base.
    importar(&base, empresa, conexion, carpeta).await?;

    let primero = if entrando { (Estado::Vinculando, Some("Esperando al teléfono")) } else { (Estado::Desconectada, Some("Conectando")) };
    let (estado, mut estados) = watch::channel(primero);
    let b = base.clone();
    let latidos = tokio::spawn(async move {
        loop {
            let (e, motivo) = *estados.borrow_and_update();
            if let Err(e) = conexiones::latir(&b, conexion, e, motivo).await {
                eprintln!("no se pudo anotar el estado: {e}");
            }
            tokio::select! {
                r = estados.changed() => if r.is_err() { return },
                _ = tokio::time::sleep(LATIDO) => {}
            }
        }
    });

    let conectada = estado.subscribe();
    let (confirma, _) = broadcast::channel(64);
    let confirmaciones = confirma.clone();
    let (fin, mut finales) = tokio::sync::mpsc::unbounded_channel::<Fin>();
    let fin_codigo = fin.clone();
    // El teléfono ya respondió, sea o no el de esta conexión.
    let respondio = Arc::new(AtomicBool::new(!entrando));
    let rechazado = Arc::new(OnceLock::<&'static str>::new());
    let (respondio2, rechazado2, permiso2) = (respondio.clone(), rechazado.clone(), permiso.clone());
    let b = base.clone();
    let estado = Arc::new(estado);
    let mut constructor = Bot::builder()
        .with_backend(almacen)
        .with_inbound_durability_hook(Guardian { base: base.clone(), empresa, conexion, permiso: permiso.subscribe() })
        .with_history_sync_capture_hook(Lotes::abrir(carpeta.join("lotes"))?)
        // Si se anunciara en línea, el teléfono dejaría de avisar los mensajes.
        .with_presence_policy(PresencePolicy::Manual)
        .on_event(move |evento, _| {
            let (b, fin, estado, confirma) = (b.clone(), fin.clone(), estado.clone(), confirma.clone());
            let (respondio, rechazado, permiso) = (respondio2.clone(), rechazado2.clone(), permiso2.clone());
            async move {
                let avisar = |f| {
                    let _ = fin.send(f);
                };
                if matches!(&*evento, Event::Messages(_) | Event::Receipt(_) | Event::HistorySync(_) | Event::UndecryptableMessage(_) | Event::MissedCall(_) | Event::CallEndedElsewhere(_))
                    && !permitido(&permiso.subscribe()).await
                {
                    return;
                }
                // El error ya quedó escrito y el dato sigue en WhatsApp o en la carpeta de lotes.
                match &*evento {
                    // Los pocos que no pasan por el guardián (recuperados por el teléfono).
                    Event::Messages(m) if !m.hook_committed => {
                        let _ = insistir("un mensaje recuperado", || {
                            vivo::guardar(&b, empresa, conexion, &m.messages)
                        })
                        .await;
                    }
                    Event::Receipt(r) => {
                        let _ = insistir("una confirmación", || {
                            vivo::anotar_recibo(&b, empresa, conexion, r)
                        })
                        .await;
                    }
                    Event::HistorySync(l) => match l.get() {
                        Some(h) => {
                            let i = insistir("un lote de historial", || {
                            historial::guardar(&b, empresa, conexion, h, Origen::Historial)
                        })
                            .await;
                            println!("historial: {i:?}");
                        }
                        None => eprintln!("lote de historial ilegible: queda guardado en la carpeta"),
                    },
                    Event::UndecryptableMessage(u) => {
                        let r = insistir("un mensaje ilegible", || {
                            vivo::guardar_ilegible(&b, empresa, conexion, &u.info, u.unavailable_type)
                        })
                        .await;
                        println!(
                            "no se pudo leer un mensaje · {:?} · {}",
                            u.unavailable_type,
                            if matches!(r, Ok(true)) { "anotado en su conversación" } else { "no es de una conversación" }
                        );
                    }
                    // Llamó y no se alcanzó a contestar, o se rechazó desde el teléfono: es de los que más ganas tienen, y nadie le decía nada (un cliente real, 23-dic).
                    Event::MissedCall(l) => {
                        let de = l.from.to_string();
                        let r = insistir("una llamada perdida", || vivo::guardar_llamada(&b, empresa, conexion, &de, &l.call_id, l.timestamp.as_secs())).await;
                        println!("llamada perdida · {}", if matches!(r, Ok(true)) { "anotada en su conversación" } else { "no es de una conversación" });
                    }
                    Event::CallEndedElsewhere(l) if l.outcome == ElsewhereOutcome::Rejected => {
                        let de = l.from.to_string();
                        let _ = insistir("una llamada rechazada", || vivo::guardar_llamada(&b, empresa, conexion, &de, &l.call_id, l.timestamp.as_secs())).await;
                    }
                    // Sin nadie esperando no es un error: el envío ya se dio por perdido y se repetirá.
                    Event::ServerAck(a) if a.class.as_deref() == Some("message") => {
                        let _ = confirma.send((a.id.clone(), a.error.clone()));
                    }
                    Event::PairSuccess(p) => {
                        respondio.store(true, Ordering::Relaxed);
                        let numero = p.id.user.to_string();
                        let c = insistir("el número", || vinculacion::comprobar_cuenta(&b, conexion, &numero)).await;
                        let rechazo = c.map_or(Some("No se pudo comprobar el número. Inténtalo otra vez"), rechazo_de);
                        if let Some(i) = intento {
                            let _ = insistir("el resultado", || vinculacion::terminar(&b, i, rechazo.map_or(Ok(()), Err))).await;
                        }
                        println!("conexión {conexion}: entró un teléfono · es el suyo: {}", rechazo.is_none());
                        if let Some(m) = rechazo {
                            let _ = rechazado.set(m);
                            permiso.send_replace(Some(false));
                            // Para poder quitarse del teléfono hay que terminar de conectar; si no pasa, se cierra igual.
                            tokio::time::sleep(Duration::from_secs(20)).await;
                            avisar(Fin::Ajena { desde });
                        } else {
                            permiso.send_replace(Some(true));
                            estado.send_replace((Estado::Desconectada, Some("Conectando")));
                        }
                    }
                    Event::PairError(_) => {
                        if let Some(i) = intento {
                            let _ = vinculacion::terminar(&b, i, Err("WhatsApp no aceptó la vinculación. Inténtalo otra vez")).await;
                        }
                        avisar(Fin::SinVincular);
                    }
                    Event::Connected(_) if rechazado.get().is_some() => avisar(Fin::Ajena { desde }),
                    // Mientras espera al teléfono también hay conexión, pero todavía no es la de nadie.
                    Event::Connected(_) if !respondio.load(Ordering::Relaxed) => {}
                    Event::Connected(_) => {
                        if let Some(i) = intento.filter(|_| !entrando) {
                            let _ = vinculacion::terminar(&b, i, Ok(())).await;
                        }
                        println!("conectado");
                        estado.send_replace((Estado::Conectada, None));
                    }
                    Event::Disconnected(_) if !respondio.load(Ordering::Relaxed) => {}
                    Event::Disconnected(d) => {
                        println!("desconectado: {:?}", d.reason);
                        estado.send_replace((Estado::Desconectada, Some("Reconectando")));
                    }
                    Event::LoggedOut(_) => avisar(Fin::Cerrada("El teléfono cerró esta sesión. Entra otra vez")),
                    Event::TemporaryBan(_) => avisar(Fin::Detenida("WhatsApp bloqueó este número por un tiempo")),
                    Event::ClientOutdated(_) => avisar(Fin::Detenida("WhatsApp exige una versión más nueva de Órbita")),
                    Event::StreamReplaced(_) => avisar(Fin::Detenida("Otro programa abrió esta misma sesión")),
                    _ => {}
                }
            }
        });
    if entrando && let Some(p) = pedido {
        let (b, i) = (base.clone(), p.intento);
        constructor = constructor.with_device_props(orbita_whatsapp::identidad(DIAS)).on_qr_code(move |qr, vence| {
            let b = b.clone();
            async move {
                let _ = insistir("el QR", || vinculacion::publicar(&b, i, Clave::Qr(&qr), vence.as_secs())).await;
            }
        });
        if let Some(telefono) = p.telefono {
            let b = base.clone();
            let opciones = move || PairCodeOptions { phone_number: telefono.clone(), ..Default::default() };
            constructor = constructor
                .with_pair_code(opciones())
                .on_pair_code(move |codigo, vence| {
                    let b = b.clone();
                    async move {
                        let _ = insistir("el código", || vinculacion::publicar(&b, i, Clave::Codigo(&codigo), vence.as_secs())).await;
                    }
                })
                .on_pair_code_refresh(move |_, cliente| {
                    let opciones = opciones();
                    async move {
                        if let Err(e) = cliente.pair_with_code(opciones).await {
                            eprintln!("no se pudo renovar el código: {e}");
                        }
                    }
                });
            let b = base.clone();
            constructor = constructor.on_pair_code_error(move |e, _| {
                let (b, fin) = (b.clone(), fin_codigo.clone());
                async move {
                    eprintln!("WhatsApp no dio el código: {:?} {}", e.rejection, e.error);
                    let m = if e.rejection.is_some_and(|r| r.is_throttled()) {
                        "WhatsApp pide esperar antes de dar otro código. Entra con el QR o prueba en un rato"
                    } else {
                        "WhatsApp no dio un código para ese número. Revísalo o entra con el QR"
                    };
                    let _ = vinculacion::terminar(&b, i, Err(m)).await;
                    let _ = fin.send(Fin::SinVincular);
                }
            });
        }
    }
    let carpeta_sesion = carpeta.to_path_buf();
    let bot = constructor.build().await?;
    let cliente = bot.client();
    let g = grupos::atender(base.clone(), empresa, conexion, cliente.clone(), conectada.clone());
    let mut aparte = vec![tokio::spawn(g)];
    aparte.push(tokio::spawn(etiquetas::atender(base.clone(), empresa, conexion, cliente.clone(), conectada.clone())));
    aparte.push(tokio::spawn(temporales::atender(base.clone(), conexion, cliente.clone(), conectada.clone(), carpeta_sesion)));
    if let Some(c) = std::env::var_os("ORBITA_ARCHIVOS") {
        for pedidos in [true, false] {
            let (b, cl, e, c) = (base.clone(), cliente.clone(), conectada.clone(), c.clone().into());
            aparte.push(tokio::spawn(adjuntos::atender(b, conexion, cl, e, c, pedidos)));
        }
    }
    let carpeta = std::env::var_os("ORBITA_ARCHIVOS").map(Into::into);
    let envios = tokio::spawn(salida::atender(base.clone(), conexion, cliente.clone(), conectada, confirmaciones, carpeta));
    let mut tarea = tokio::spawn(bot.run());

    let fin = loop {
        let esperando = !respondio.load(Ordering::Relaxed);
        tokio::select! {
            m = finales.recv() => break m.unwrap_or(Fin::Reintentar),
            _ = apagado(&mut parar) => break Fin::Apagado,
            _ = &mut tarea => break if esperando { Fin::SinVincular } else { Fin::Reintentar },
            _ = tokio::time::sleep(Duration::from_secs(1)), if esperando => {
                let i = intento.unwrap_or_default();
                // Si la base no contesta no se sabe si lo cancelaron: se sigue esperando.
                let acabo = inicio.elapsed() > PLAZO || !vinculacion::sigue(&base, i).await.unwrap_or(true);
                // Se mira después: al aceptar el teléfono el pedido también deja de estar en curso.
                if acabo && !respondio.load(Ordering::Relaxed) {
                    break Fin::SinVincular;
                }
            }
        }
    };
    if let (Fin::SinVincular, Some(i)) = (&fin, intento) {
        // No cambia nada si ya había un resultado o si lo cancelaron.
        let _ = vinculacion::terminar(&base, i, Err("Se terminó el tiempo. Pide otro QR o código")).await;
    }
    // Lo que quede a medias se repite con el mismo identificador al volver.
    envios.abort();
    for t in aparte {
        t.abort();
    }
    let cierre = if matches!(fin, Fin::Ajena { .. }) { cliente.logout().await.shutdown } else { cliente.shutdown().await };
    // Esperar dos veces a una tarea ya terminada detendría el programa.
    if !tarea.is_finished() {
        let _ = tokio::time::timeout(Duration::from_secs(10), tarea).await;
    }
    let (estado, texto) = match fin {
        Fin::Apagado => (Estado::Desconectada, "Órbita está detenido"),
        Fin::Reintentar => (Estado::Desconectada, "Reconectando"),
        Fin::Detenida(m) | Fin::Cerrada(m) => (Estado::RequiereIntervencion, m),
        Fin::SinVincular | Fin::Ajena { .. } => (Estado::RequiereIntervencion, "Falta entrar con el teléfono"),
    };
    latidos.abort();
    let _ = latidos.await;
    conexiones::latir(&base, conexion, estado, Some(texto)).await?;
    println!("conexión {conexion}: {texto} · cierre limpio: {} · sesión guardada: {}", cierre.is_clean(), cierre.device.is_ok());
    Ok(fin)
}

/// Ctrl+C, o que quien lo lanzó cierre la entrada estándar: en Windows es la forma de pedir un cierre limpio.
async fn apagar() {
    let entrada = async {
        if std::env::var_os("ORBITA_CIERRE_POR_ENTRADA").is_none() {
            std::future::pending::<()>().await;
        }
        let _ = tokio::task::spawn_blocking(|| std::io::copy(&mut std::io::stdin(), &mut std::io::sink())).await;
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = entrada => {}
    }
}

#[tokio::main]
async fn main() -> Result<(), Fallo> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let url = std::env::var("ORBITA_BASE");
    let base = || async {
        let url = url.map_err(|_| "Falta ORBITA_BASE")?;
        Ok::<_, Fallo>(PgPoolOptions::new().max_connections(8).acquire_timeout(Duration::from_secs(5)).connect(&url).await?)
    };
    let empresa_de = async |b: &PgPool, c: i64| {
        conexiones::empresa_de(b, c, "whatsapp").await?.ok_or_else(|| Fallo::from("No existe esa conexión de WhatsApp"))
    };
    match args.as_slice() {
        ["crear-conexion", empresa, nombre] => {
            let id = conexiones::crear(&base().await?, empresa.parse()?, "whatsapp", nombre).await?;
            println!("{id}");
        }
        ["importar", conexion, carpeta] => {
            let (b, c) = (base().await?, conexion.parse()?);
            importar(&b, empresa_de(&b, c).await?, c, Path::new(carpeta)).await?;
        }
        ["resumen", conexion, carpeta] => {
            let (b, c) = (base().await?, conexion.parse()?);
            resumen(&b, empresa_de(&b, c).await?, c, Path::new(carpeta)).await?;
        }
        ["desvincular", carpeta] => desvincular(Path::new(carpeta)).await?,
        ["servir", carpeta] => {
            let (avisar, parar) = watch::channel(false);
            tokio::spawn(async move {
                apagar().await;
                avisar.send_replace(true);
                // Sigue viva hasta el final: si se soltara, los que escuchan creerían que hay un fallo.
                std::future::pending::<()>().await;
            });
            gestion::servir(base().await?, carpeta.into(), parar).await?;
        }
        _ => {
            eprintln!("{AYUDA}");
            std::process::exit(2);
        }
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[tokio::test]
    async fn insiste_hasta_que_la_base_vuelve() {
        let mut intentos = 0;
        let r = insistir("algo", || {
            intentos += 1;
            let n = intentos;
            async move { if n < 3 { Err(sqlx::Error::PoolTimedOut) } else { Ok(n) } }
        })
        .await;
        assert_eq!(r.unwrap(), 3);
    }
}
