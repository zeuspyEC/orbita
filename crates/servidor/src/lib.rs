//! Servidor de Órbita (S-01). No habla con ningún canal: lo que una persona responde queda en la cola.

pub mod acceso;
mod al_dia;
mod adjuntos;
pub mod aplicacion;
mod apertura;
pub mod aprender;
pub mod citas;
mod casos;
mod continuidad;
mod listas;
mod lo_suyo;
pub mod campanas;
pub mod catalogo;
pub mod flujos;
pub mod frases;
mod hilo;
pub mod interes;
mod interfaz;
pub mod jugadas;
pub mod natural;
mod nombres;
mod otros_temas;
mod detalles;
mod directo;
pub mod cerebro;
mod avisos;
pub mod pendientes;
mod capturas;
mod cliente;
mod lectura;
mod negociar;
mod pedidos;
mod anotado;
mod horario;
mod maestro;
mod pistas;
pub mod faltas;
mod fichas_vistas;
mod pdf;
mod perfiles;
pub mod propuestas;
mod razonar;
mod recomendar;
mod saberes;
pub mod seguimiento;
mod subidos;
mod red;
mod mapa;
mod medicion;
pub mod marcas;
pub mod promesas;
mod vivo;
mod trato;
mod tratos;
mod vendedor;
mod viaje;
mod dias;
mod dueno;
mod sabido;
mod seguido;
mod salio;
pub mod vigilar;
pub mod voz;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{ConnectInfo, FromRequestParts, Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header, request::Parts};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use orbita_datos::atencion::{self, Accion, Resultado};
use orbita_datos::bandeja::{self, Conversacion, Cursor, Filtro, Mensaje, Vista};
use orbita_datos::conexiones;
use orbita_datos::envios::{self, Respuesta};
use orbita_datos::fichas::{self, Ficha, Guardado};
use orbita_datos::respuestas::{self, Guardada};
use orbita_datos::sesiones::{self, Persona, Rol};
use orbita_datos::sqlx::{self, PgPool};
use orbita_datos::vinculacion::{self, Pedida};
use orbita_intenciones::{Intencion, detectar_juntos, normalizar, presupuesto};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{Semaphore, broadcast};

const DURACION: Duration = Duration::from_secs(12 * 3600);
const GALLETA: &str = "orbita";

#[derive(Clone)]
struct Estado(Arc<Interno>);

struct Interno {
    base: PgPool,
    freno: acceso::Freno,
    /// Cada comprobación de contraseña usa unos 19 MB: dos a la vez como mucho.
    turnos: Semaphore,
    /// Se compara contra esta cuando el correo no existe, para tardar lo mismo.
    clave_falsa: String,
    avisos: broadcast::Sender<vivo::Aviso>,
    carpetas: Carpetas,
    /// Fotos del catálogo que se piden a la vez a su servidor.
    fotos: Semaphore,
    /// La galleta solo viaja por HTTPS.
    https: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Carpetas {
    /// Donde el conector deja las fotos y documentos.
    pub archivos: Option<PathBuf>,
    /// Claves de otros servicios. No entran en la base ni en sus copias.
    pub secretos: Option<PathBuf>,
    /// Donde queda el modelo que pasa las notas de voz a texto.
    pub voz: Option<PathBuf>,
}

#[derive(Debug)]
pub enum Fallo {
    SinSesion,
    NoExiste,
    Invalido(&'static str),
    Cambio(&'static str),
    /// Lo que contestó un servicio de fuera, dicho en palabras.
    Dicho(String),
    Demasiados,
    Interno(String),
    /// No se pudo abrir otra conexión con la base. Con la PC muy cargada, Windows a veces se niega un instante (10022).
    SinBase(String),
}

/// Marca de una respuesta que vale la pena pedir otra vez.
#[derive(Clone)]
struct Pasajero;

impl IntoResponse for Fallo {
    fn into_response(self) -> Response {
        let dicho;
        let (codigo, texto) = match self {
            Self::Dicho(t) => {
                dicho = t;
                (StatusCode::BAD_GATEWAY, dicho.as_str())
            }
            Self::SinSesion => (StatusCode::UNAUTHORIZED, "Inicia sesión"),
            Self::NoExiste => (StatusCode::NOT_FOUND, "No existe"),
            Self::Invalido(t) => (StatusCode::BAD_REQUEST, t),
            Self::Cambio(t) => (StatusCode::CONFLICT, t),
            Self::Demasiados => (StatusCode::TOO_MANY_REQUESTS, "Demasiados intentos. Espera 15 minutos"),
            Self::Interno(e) => {
                // El detalle queda en el registro del servidor, no en la respuesta.
                eprintln!("error interno: {e}");
                (StatusCode::INTERNAL_SERVER_ERROR, "Error interno")
            }
            Self::SinBase(e) => {
                eprintln!("la base no atendió: {e}");
                let r = (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": "La PC está muy ocupada. Vuelve a intentarlo" })));
                return (axum::Extension(Pasajero), r).into_response();
            }
        };
        (codigo, Json(json!({ "error": texto }))).into_response()
    }
}

impl From<sqlx::Error> for Fallo {
    fn from(e: sqlx::Error) -> Self {
        match e {
            sqlx::Error::Io(_) | sqlx::Error::PoolTimedOut => Self::SinBase(e.to_string()),
            _ => Self::Interno(e.to_string()),
        }
    }
}

fn galleta(h: &HeaderMap) -> Option<&str> {
    h.get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|c| c.trim().strip_prefix(GALLETA)?.strip_prefix('='))
}

/// Quien pide, con su sesión vigente. Una ruta que lo reciba no puede atender a un desconocido.
struct Yo {
    persona: Persona,
    huella: Vec<u8>,
}

impl FromRequestParts<Estado> for Yo {
    type Rejection = Fallo;

    async fn from_request_parts(p: &mut Parts, e: &Estado) -> Result<Self, Fallo> {
        let huella = acceso::huella(galleta(&p.headers).ok_or(Fallo::SinSesion)?);
        let persona = sesiones::persona(&e.0.base, &huella).await?.ok_or(Fallo::SinSesion)?;
        Ok(Self { persona, huella })
    }
}

#[derive(Deserialize)]
struct Entrada {
    correo: String,
    clave: String,
}

async fn entrar(
    State(e): State<Estado>,
    ConnectInfo(origen): ConnectInfo<SocketAddr>,
    Json(d): Json<Entrada>,
) -> Result<Response, Fallo> {
    let correo = d.correo.trim().to_owned();
    if correo.len() > 254 || correo.contains('\0') {
        return Err(Fallo::Invalido("Correo no válido"));
    }
    if !e.0.freno.permite(origen.ip(), &correo) {
        return Err(Fallo::Demasiados);
    }
    let usuario = sesiones::clave_de(&e.0.base, &correo).await?;
    let guardada = usuario.as_ref().map_or(&e.0.clave_falsa, |u| &u.2).clone();
    let turno = e.0.turnos.acquire().await.map_err(|x| Fallo::Interno(x.to_string()))?;
    let bien = tokio::task::spawn_blocking(move || acceso::coincide(&d.clave, &guardada))
        .await
        .map_err(|x| Fallo::Interno(x.to_string()))?;
    drop(turno);
    // La misma respuesta si falla el correo o la clave: no revela quién tiene cuenta.
    let (empresa, id, _) = usuario.filter(|_| bien).ok_or(Fallo::SinSesion)?;
    e.0.freno.acerto(origen.ip(), &correo);
    let nuevo = acceso::identificador().map_err(|x| Fallo::Interno(x.to_string()))?;
    sesiones::abrir(&e.0.base, &acceso::huella(&nuevo), empresa, id, DURACION).await?;
    Ok(poner_galleta(&e, &nuevo, DURACION.as_secs()))
}

fn poner_galleta(e: &Estado, valor: &str, segundos: u64) -> Response {
    let segura = if e.0.https { "; Secure" } else { "" };
    let texto = format!("{GALLETA}={valor}; Path=/; HttpOnly; SameSite=Strict; Max-Age={segundos}{segura}");
    ([(header::SET_COOKIE, texto)], Json(json!({ "ok": true }))).into_response()
}

/// La primera cuenta se crea desde la pantalla solo en esta PC: en una dirección pública la tomaría cualquiera. Se mira
/// también el nombre pedido, porque una página ajena puede hacer que el suyo apunte aquí.
fn en_esta_pc(e: &Estado, h: &HeaderMap) -> bool {
    let pedido = h.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    let nombre = pedido.rsplit_once(':').map_or(pedido, |(n, _)| n);
    !e.0.https && matches!(nombre, "127.0.0.1" | "localhost" | "[::1]")
}

async fn por_estrenar(State(e): State<Estado>, h: HeaderMap) -> Result<Json<Value>, Fallo> {
    Ok(Json(json!({ "estreno": en_esta_pc(&e, &h) && sesiones::sin_estrenar(&e.0.base).await? })))
}

#[derive(Deserialize)]
struct Estreno {
    empresa: String,
    nombre: String,
    correo: String,
    clave: String,
}

async fn estrenar(State(e): State<Estado>, h: HeaderMap, Json(d): Json<Estreno>) -> Result<Response, Fallo> {
    if !en_esta_pc(&e, &h) || !sesiones::sin_estrenar(&e.0.base).await? {
        return Err(Fallo::NoExiste);
    }
    let (empresa, nombre, correo) = (d.empresa.trim(), d.nombre.trim(), d.correo.trim());
    let corto = |t: &str| (1..=80).contains(&t.chars().count()) && !t.contains(char::is_control);
    if !corto(empresa) || !corto(nombre) {
        return Err(Fallo::Invalido("Escribe el nombre del negocio y el tuyo, de hasta 80 letras"));
    }
    let partes = correo.split_once('@').is_some_and(|(a, b)| !a.is_empty() && !b.is_empty());
    if !partes || correo.len() > 254 || correo.contains(|c: char| c.is_whitespace() || c.is_control()) {
        return Err(Fallo::Invalido("Correo no válido"));
    }
    let turno = e.0.turnos.acquire().await.map_err(|x| Fallo::Interno(x.to_string()))?;
    let cifrada = tokio::task::spawn_blocking(move || acceso::cifrar(&d.clave))
        .await
        .map_err(|x| Fallo::Interno(x.to_string()))?
        .map_err(|_| Fallo::Invalido("La contraseña debe tener entre 10 y 256 letras o números"))?;
    drop(turno);
    let creada = sesiones::estrenar(&e.0.base, empresa, nombre, correo, &cifrada).await?;
    let (empresa, id) = creada.ok_or(Fallo::Cambio("Ya se creó la primera cuenta. Entra con ella"))?;
    let nuevo = acceso::identificador().map_err(|x| Fallo::Interno(x.to_string()))?;
    sesiones::abrir(&e.0.base, &acceso::huella(&nuevo), empresa, id, DURACION).await?;
    Ok(poner_galleta(&e, &nuevo, DURACION.as_secs()))
}

async fn salir(State(e): State<Estado>, yo: Yo) -> Result<Response, Fallo> {
    sesiones::cerrar(&e.0.base, &yo.huella).await?;
    Ok(poner_galleta(&e, "", 0))
}

#[derive(Deserialize)]
struct NuevaClave {
    actual: String,
    nueva: String,
}

/// Pide la actual: una sesión abierta en una PC prestada no basta para quedarse con la cuenta. Las demás sesiones se cierran.
async fn cambiar_clave(
    State(e): State<Estado>,
    ConnectInfo(origen): ConnectInfo<SocketAddr>,
    yo: Yo,
    Json(d): Json<NuevaClave>,
) -> Result<Json<Value>, Fallo> {
    let p = &yo.persona;
    let freno = format!("cambiar-clave:{}", p.usuario);
    if !e.0.freno.permite(origen.ip(), &freno) {
        return Err(Fallo::Demasiados);
    }
    if d.nueva == d.actual {
        return Err(Fallo::Invalido("La nueva contraseña tiene que ser distinta de la actual"));
    }
    let guardada = sesiones::clave_actual(&e.0.base, p.empresa, p.usuario).await?.ok_or(Fallo::SinSesion)?;
    let turno = e.0.turnos.acquire().await.map_err(|x| Fallo::Interno(x.to_string()))?;
    let cifrada = tokio::task::spawn_blocking(move || acceso::coincide(&d.actual, &guardada).then(|| acceso::cifrar(&d.nueva)))
        .await
        .map_err(|x| Fallo::Interno(x.to_string()))?;
    drop(turno);
    let cifrada = cifrada
        .ok_or(Fallo::Invalido("La contraseña actual no es esa"))?
        .map_err(|_| Fallo::Invalido("La contraseña nueva debe tener entre 10 y 256 letras o números"))?;
    if !sesiones::cambiar_clave(&e.0.base, p.empresa, p.usuario, &cifrada, Some(&yo.huella)).await? {
        return Err(Fallo::SinSesion);
    }
    e.0.freno.acerto(origen.ip(), &freno);
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct Negocio {
    negocio: Option<String>,
    asesor: Option<String>,
}

async fn ver_negocio(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    let (negocio, asesor) = orbita_datos::flujos::quienes(&e.0.base, yo.persona.empresa).await?;
    Ok(Json(json!({ "negocio": negocio, "asesor": asesor })))
}

/// Cómo se llama el negocio y por quién preguntar al llegar. Lo cambia el dueño.
async fn nombrar_negocio(State(e): State<Estado>, yo: Yo, Json(d): Json<Negocio>) -> Result<Json<Value>, Fallo> {
    if yo.persona.rol != Rol::Dueno {
        return Err(Fallo::NoExiste);
    }
    let limpio = |t: &Option<String>| t.as_deref().map(str::trim).map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "));
    let (negocio, asesor) = (limpio(&d.negocio), limpio(&d.asesor));
    if [&negocio, &asesor].iter().any(|t| t.as_ref().is_some_and(|t| !(2..=80).contains(&t.chars().count()) || t.chars().any(char::is_control))) {
        return Err(Fallo::Invalido("Escribe un nombre de 2 a 80 letras"));
    }
    orbita_datos::flujos::renombrar(&e.0.base, yo.persona.empresa, Some(yo.persona.usuario), negocio.as_deref(), asesor.as_deref()).await?;
    ver_negocio(State(e), yo).await
}

async fn quien_soy(yo: Yo) -> Json<Value> {
    Json(json!({ "nombre": yo.persona.nombre, "rol": yo.persona.rol.texto() }))
}

/// Minutos de diferencia de quien mira con la hora universal. Sin ellos no se sabe qué día es para esa persona.
fn desfase(h: &HeaderMap) -> i32 {
    h.get("x-desfase").and_then(|v| v.to_str().ok()?.parse().ok()).unwrap_or(0)
}

async fn contadores(State(e): State<Estado>, yo: Yo, h: HeaderMap) -> Result<Json<Value>, Fallo> {
    let c = bandeja::contadores(&e.0.base, &yo.persona, desfase(&h)).await?;
    let modo = orbita_datos::flujos::ajustes(&e.0.base, yo.persona.empresa).await?.modo;
    let pendientes = if yo.persona.rol == Rol::Dueno { orbita_datos::pendientes::cuantos(&e.0.base, yo.persona.empresa).await? } else { 0 };
    Ok(Json(json!({
        "esperando": c.esperando, "contestadas": c.contestadas, "atendiendo": c.atendiendo, "resueltas": c.resueltas, "grupos": c.grupos, "seguir": c.seguir,
        "ignoradas": c.ignoradas, "listos": c.listos, "ayuda": c.ayuda, "pendientes": pendientes, "modo": modo, "sinPdf": pdf::FALTA.load(std::sync::atomic::Ordering::Relaxed),
    })))
}

#[derive(Deserialize)]
struct Pagina {
    vista: Option<String>,
    buscar: Option<String>,
    cursor: Option<String>,
    cantidad: Option<i64>,
}

impl Pagina {
    fn cantidad(&self) -> i64 {
        self.cantidad.unwrap_or(50).clamp(1, 200)
    }

    /// «fecha:id», con la fecha vacía si el elemento no tenía.
    fn cursor(&self) -> Result<Option<Cursor>, Fallo> {
        let Some(t) = &self.cursor else { return Ok(None) };
        let leer = || {
            let (f, id) = t.split_once(':')?;
            // Fuera de este rango PostgreSQL no puede representar la fecha.
            let fecha = if f.is_empty() { None } else { Some(f.parse().ok().filter(|f: &i64| f.abs() < 1 << 57)?) };
            Some(Cursor { fecha, id: id.parse().ok()? })
        };
        leer().map(Some).ok_or(Fallo::Invalido("Cursor no válido"))
    }
}

/// Cursor de la página siguiente; nulo si esta no vino llena.
fn siguiente(ultimo: Option<(Option<i64>, i64)>, recibidos: usize, pedidos: i64) -> Value {
    match ultimo {
        Some((f, id)) if recibidos as i64 == pedidos => {
            json!(format!("{}:{id}", f.map_or(String::new(), |f| f.to_string())))
        }
        _ => Value::Null,
    }
}

async fn conversaciones(
    State(e): State<Estado>,
    yo: Yo,
    Query(p): Query<Pagina>,
    h: HeaderMap,
) -> Result<Json<Value>, Fallo> {
    let filtro = match p.buscar.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) if t.len() > 200 || t.contains('\0') => return Err(Fallo::Invalido("Búsqueda no válida")),
        Some(t) => Filtro::Buscar(t),
        None => {
            let vista = p.vista.as_deref().unwrap_or("esperando");
            Filtro::Vista(Vista::leer(vista).ok_or(Fallo::Invalido("Vista no válida"))?)
        }
    };
    let v = bandeja::conversaciones(&e.0.base, &yo.persona, desfase(&h), filtro, p.cursor()?, p.cantidad()).await?;
    let sigue = siguiente(v.last().map(|c| (c.fecha, c.id)), v.len(), p.cantidad());
    let lista: Vec<_> = v.into_iter().map(visible).collect();
    Ok(Json(json!({ "conversaciones": lista, "siguiente": sigue })))
}

fn visible(c: Conversacion) -> Value {
    let ultimo = c.ultimo_tipo.map(|t| json!({ "tipo": t, "texto": c.ultimo_texto, "propio": c.ultimo_propio, "fallido": c.ultimo_fallido }));
    json!({
        "id": c.id, "canal": c.canal, "tipo": c.tipo, "estado": c.estado, "nombre": c.nombre, "telefono": c.telefono,
        "responsable": c.responsable, "mia": c.mia, "fecha": c.fecha.map(|f| f / 1000), "ultimo": ultimo,
        "conexion": c.conexion, "envia": c.envia, "automatico": c.automatico, "automaticoPropio": c.automatico_propio, "dePrueba": c.de_prueba, "marca": c.marca, "lista": c.lista, "listaNombre": c.lista_nombre, "listaModo": c.lista_modo, "prioridad": c.prioridad, "entregada": c.entregada, "ayuda": c.ayuda, "ignorado": c.ignorado, "etapa": c.etapa, "seguirEl": c.seguir_el, "seguirMotivo": c.seguir_motivo,
        "interes": c.interes, "interesPor": c.interes_por, "quiere": c.quiere, "pausaHasta": c.pausa_hasta, "cita": c.cita.map(|para| json!({ "id": c.cita_id, "para": para, "estado": c.cita_estado, "sinHora": c.cita_sin_hora, "otros": c.cita_otros })),
    })
}

async fn conversacion(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    let v = bandeja::conversaciones(&e.0.base, &yo.persona, 0, Filtro::Una(id), None, 1).await?;
    v.into_iter().next().map(|c| Json(visible(c))).ok_or(Fallo::NoExiste)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FichaEscrita {
    nombre: Option<String>,
    etapa: Option<String>,
    busca: Option<String>,
    presupuesto: Option<i64>,
    notas: Option<String>,
    etiquetas: Vec<String>,
    seguir_el: Option<String>,
    seguir_motivo: Option<String>,
    version: i32,
}

fn ficha_visible(f: Ficha) -> Json<Value> {
    Json(json!({
        "nombre": f.nombre, "etapa": f.etapa, "busca": f.busca, "presupuesto": f.presupuesto, "notas": f.notas,
        "etiquetas": f.etiquetas, "seguirEl": f.seguir_el, "seguirMotivo": f.seguir_motivo, "version": f.version,
    }))
}

async fn ver_ficha(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    fichas::leer(&e.0.base, &yo.persona, id).await?.map(ficha_visible).ok_or(Fallo::NoExiste)
}

async fn guardar_ficha(
    State(e): State<Estado>,
    yo: Yo,
    Path(id): Path<i64>,
    Json(d): Json<FichaEscrita>,
) -> Result<Json<Value>, Fallo> {
    let f = Ficha {
        nombre: d.nombre,
        etapa: d.etapa,
        busca: d.busca,
        presupuesto: d.presupuesto,
        notas: d.notas,
        etiquetas: d.etiquetas,
        seguir_el: d.seguir_el,
        seguir_motivo: d.seguir_motivo,
        version: d.version,
    };
    let vendida = f.etapa.as_deref() == Some("vendido");
    let antes = if vendida { orbita_datos::cerebro::etapa(&e.0.base, yo.persona.empresa, id).await?.and_then(|x| x.0) } else { None };
    match fichas::guardar(&e.0.base, &yo.persona, id, f).await? {
        Guardado::Hecho(f) => {
            if vendida && antes.as_deref() != Some("vendido") {
                cliente::agradecer_la_compra(&e.0.base, yo.persona.empresa, id).await?;
            }
            Ok(ficha_visible(f))
        }
        Guardado::NoExiste => Err(Fallo::NoExiste),
        Guardado::Cambio => Err(Fallo::Cambio("La ficha cambió en otro sitio mientras la tenías abierta")),
        Guardado::NoValido(m) => Err(Fallo::Invalido(m)),
    }
}

#[derive(Deserialize)]
struct Pedido {
    /// Estado que veía la persona al pulsar.
    desde: String,
}

async fn atender(
    State(e): State<Estado>,
    yo: Yo,
    Path((id, accion)): Path<(i64, String)>,
    Json(d): Json<Pedido>,
) -> Result<Json<Value>, Fallo> {
    let accion = Accion::leer(&accion).ok_or(Fallo::NoExiste)?;
    match atencion::aplicar(&e.0.base, &yo.persona, id, accion, &d.desde).await? {
        Resultado::Hecho => conversacion(State(e), yo, Path(id)).await,
        Resultado::NoExiste => Err(Fallo::NoExiste),
        Resultado::Cambio => Err(Fallo::Cambio("La conversación cambió mientras tanto. Revisa su estado")),
    }
}

/// Lo escrito, o lo que se entendió bien de una nota de voz.
fn dicho(m: &Mensaje) -> Option<&str> {
    let oido = m.oido.as_deref().filter(|o| !o.is_empty() && m.certeza >= Some(orbita_datos::voz::FIABLE));
    m.texto.as_deref().or(oido)
}

/// Lo que el cliente escribió y nadie contestó, leído como un solo mensaje. Es una ayuda para la persona que
/// atiende: no responde ni cambia nada. Nulo si la última palabra es nuestra.
fn pide(del_mas_nuevo: &[Mensaje]) -> Option<(Vec<Intencion>, Value)> {
    let sin_responder: Vec<_> = del_mas_nuevo
        .iter()
        .filter(|m| m.tipo != "aviso" && !m.eliminado && m.estado_entrega.as_deref() != Some("fallido"))
        .take_while(|m| !m.propio)
        .collect();
    if sin_responder.is_empty() {
        return None;
    }
    let textos: Vec<&str> = sin_responder.iter().rev().filter_map(|m| dicho(m)).collect();
    let dinero = textos.iter().rev().find_map(|t| presupuesto(&normalizar(t)));
    let intenciones = detectar_juntos(&textos);
    let audios = sin_responder.iter().filter(|m| m.tipo == "audio" && dicho(m).is_none()).count();
    let visto = json!({
        "intenciones": intenciones.iter().map(|i| i.texto()).collect::<Vec<_>>(),
        "presupuesto": dinero.map(|d| json!({ "min": d.min, "max": d.max })),
        // No se sabe qué dicen: pueden pedir cualquier cosa.
        "audios": audios,
        "propuestas": [],
    });
    // Con un audio sin escuchar no se sabe qué pidió: no se propone nada.
    Some((if audios == 0 { intenciones } else { vec![] }, visto))
}

/// Los vehículos del catálogo de los que se está hablando, con el texto que se le podría mandar.
async fn que_le_interesa(e: &Estado, yo: &Yo, del_mas_nuevo: &[Mensaje]) -> Result<Vec<Value>, Fallo> {
    let vigentes = del_mas_nuevo.iter().filter(|m| !m.eliminado && m.tipo != "aviso");
    let textos: Vec<(&str, bool)> = vigentes.filter_map(|m| Some((dicho(m)?, m.propio))).collect();
    let catalogo = orbita_datos::catalogo::listar(&e.0.base, yo.persona.empresa).await?;
    if textos.is_empty() || catalogo.is_empty() {
        return Ok(vec![]);
    }
    let dinero = textos.iter().filter(|t| !t.1).find_map(|t| presupuesto(&normalizar(t.0)));
    let todos: Vec<&str> = textos.iter().map(|t| t.0).collect();
    let frase = orbita_datos::flujos::ajustes(&e.0.base, yo.persona.empresa).await?.reservado;
    Ok(catalogo::que_le_interesa(&todos, dinero, &catalogo)
        .into_iter()
        .map(|(v, por)| {
            let mut x = catalogo::visible(v);
            x["por"] = json!(por);
            x["ficha"] = json!(if v.estado == "disponible" { catalogo::ficha(v) } else { catalogo::reservado(v, &catalogo, &frase) });
            x
        })
        .collect())
}

async fn mensajes(
    State(e): State<Estado>,
    yo: Yo,
    Path(id): Path<i64>,
    Query(p): Query<Pagina>,
) -> Result<Json<Value>, Fallo> {
    let v = bandeja::mensajes(&e.0.base, &yo.persona, id, p.cursor()?, p.cantidad()).await?.ok_or(Fallo::NoExiste)?;
    let sigue = siguiente(v.last().map(|m| (m.fecha, m.id)), v.len(), p.cantidad());
    let mut pide = if p.cursor()?.is_none() { pide(&v) } else { None };
    if let Some((intenciones, visto)) = &mut pide {
        let temas = propuestas::temas(intenciones);
        if !temas.is_empty() {
            let r = respuestas::de_temas(&e.0.base, yo.persona.empresa, &temas).await?;
            visto["propuestas"] = json!(propuestas::armar(&temas, &r));
        }
    }
    let pide = pide.map(|(_, visto)| visto);
    let vehiculos = if p.cursor()?.is_none() { que_le_interesa(&e, &yo, &v).await? } else { vec![] };
    let lista: Vec<_> = v
        .into_iter()
        .map(|m| {
            json!({
                "id": m.id, "autor": m.autor, "autorNombre": m.autor_nombre, "propio": m.propio, "tipo": m.tipo, "texto": m.texto,
                "fecha": m.fecha.map(|f| f / 1000), "origen": m.origen, "entrega": m.estado_entrega,
                "eliminado": m.eliminado, "motivo": m.motivo_fallo, "automatico": m.automatico,
                "archivo": m.archivo.map(|e| json!({
                    "estado": e, "nombre": m.archivo_nombre, "bytes": m.archivo_bytes, "motivo": m.archivo_motivo,
                    "pedido": m.archivo_pedido, "ancho": m.ancho, "alto": m.alto,
                    "oido": m.oido, "claro": m.certeza >= Some(orbita_datos::voz::FIABLE), "sinOir": m.oido_falla, "oyendo": m.oyendo,
                })),
            })
        })
        .collect();
    Ok(Json(json!({ "mensajes": lista, "siguiente": sigue, "pide": pide, "vehiculos": vehiculos })))
}

#[derive(Deserialize)]
struct Escrito {
    /// La crea la pantalla una vez por mensaje: repetir el pedido no lo envía dos veces.
    clave: String,
    texto: String,
    /// Lo acompaña: el catálogo general o la foto de un vehículo.
    #[serde(default)]
    catalogo: bool,
    /// El punto del negocio en el mapa.
    #[serde(default)]
    ubicacion: bool,
    vehiculo: Option<i64>,
    /// Uno que la persona adjuntó desde su PC: la huella que devolvió `subir`.
    subido: Option<Subido>,
}

#[derive(Deserialize)]
struct Subido {
    huella: String,
    nombre: String,
}

/// Guarda lo que alguien adjunta para enviarlo. No sale nada todavía: eso pasa al pulsar «Enviar».
async fn subir(State(e): State<Estado>, _yo: Yo, h: HeaderMap, datos: axum::body::Bytes) -> Result<Json<Value>, Fallo> {
    if datos.is_empty() {
        return Err(Fallo::Invalido("El archivo está vacío"));
    }
    let carpeta = e.0.carpetas.archivos.clone().ok_or(Fallo::Invalido("Falta la carpeta de archivos"))?;
    // El nombre llega codificado: puede traer tildes y espacios.
    let crudo = h.get("x-nombre").and_then(|v| v.to_str().ok()).unwrap_or("");
    let nombre = subidos::nombre_limpio(&decodificar(crudo));
    let (mime, _) = subidos::reconocer(&datos);
    let huella = tokio::task::spawn_blocking(move || subidos::guardar(&carpeta, &datos))
        .await
        .map_err(|x| Fallo::Interno(x.to_string()))?
        .map_err(|x| Fallo::Interno(x.to_string()))?;
    let tipo = match mime.split('/').next() {
        Some("image") => "foto",
        Some("audio") => "audio",
        Some("video") => "video",
        _ => "documento",
    };
    Ok(Json(json!({ "huella": huella, "nombre": nombre, "tipo": tipo })))
}

/// `%C3%A9` → `é`. Lo que no se entiende se deja como vino.
fn decodificar(t: &str) -> String {
    let b = t.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b[i], hex) {
            (b'%', Some(x)) => {
                v.push(x);
                i += 3;
            }
            (c, _) => {
                v.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&v).into_owned()
}

/// Solo lo llama una persona al pulsar «Enviar».
async fn responder(
    State(e): State<Estado>,
    yo: Yo,
    Path(id): Path<i64>,
    Json(d): Json<Escrito>,
) -> Result<Json<Value>, Fallo> {
    if !(16..=64).contains(&d.clave.len()) {
        return Err(Fallo::Invalido("Pedido no válido"));
    }
    let p = &yo.persona;
    let externo = flujos::externo(&format!("{}:{}:{id}:{}", p.empresa, p.usuario, d.clave));
    let archivo = match (d.catalogo, d.vehiculo, &d.subido) {
        _ if d.ubicacion => Some(mapa::archivo(&e.0.base, &e.0.carpetas, p.empresa, id).await?.ok_or(Fallo::Invalido("Primero escribe el punto del mapa en «Frases»"))?),
        (true, _, _) => Some(pdf::general(&e.0.base, &e.0.carpetas, p.empresa).await.map_err(Fallo::Dicho)?),
        // La foto con precio, como la que manda Órbita: sin ella el cliente vuelve a preguntar cuánto cuesta.
        (_, Some(id), _) => {
            let v = orbita_datos::catalogo::listar(&e.0.base, p.empresa).await?;
            let v = v.iter().find(|x| x.id == id).ok_or(Fallo::Invalido("Ese vehículo ya no está en el catálogo"))?;
            Some(flujos::principal(&e.0.base, &e.0.carpetas, p.empresa, v).await.map_err(Fallo::Dicho)?)
        }
        (_, _, Some(s)) => {
            let carpeta = e.0.carpetas.archivos.as_ref().ok_or(Fallo::Invalido("Falta la carpeta de archivos"))?;
            Some(subidos::para_enviar(carpeta, &s.huella, &s.nombre).ok_or(Fallo::Invalido("Ese archivo ya no está: adjúntalo otra vez"))?)
        }
        _ => None,
    };
    if archivo.as_ref().is_some_and(|a| a.mime.starts_with("audio/")) && !d.texto.trim().is_empty() {
        return Err(Fallo::Invalido("Un audio va sin texto: envía el texto en otro mensaje"));
    }
    en_cola(envios::responder(&e.0.base, p, id, &externo, &d.texto, archivo.as_ref()).await?)
}

async fn reintentar(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    en_cola(envios::reintentar(&e.0.base, &yo.persona, id).await?)
}

fn en_cola(r: Respuesta) -> Result<Json<Value>, Fallo> {
    match r {
        Respuesta::EnCola(id) => Ok(Json(json!({ "id": id }))),
        Respuesta::NoExiste => Err(Fallo::NoExiste),
        Respuesta::NoCorresponde(m) => Err(Fallo::Invalido(m)),
    }
}

#[derive(Deserialize)]
struct Ignorado {
    motivo: Option<String>,
}

async fn ignorar(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>, Json(d): Json<Ignorado>) -> Result<Json<Value>, Fallo> {
    if d.motivo.as_deref().is_some_and(|m| !fichas::IGNORADOS.contains(&m)) {
        return Err(Fallo::Invalido("Motivo no válido"));
    }
    if !fichas::ignorar(&e.0.base, &yo.persona, id, d.motivo.as_deref()).await? {
        return Err(Fallo::NoExiste);
    }
    conversacion(State(e), yo, Path(id)).await
}

#[derive(Deserialize)]
struct Permiso {
    permitir: bool,
}

async fn permitir_responder(
    State(e): State<Estado>,
    yo: Yo,
    Path(id): Path<i64>,
    Json(d): Json<Permiso>,
) -> Result<Json<Value>, Fallo> {
    if !envios::permitir(&e.0.base, &yo.persona, id, d.permitir).await? {
        return Err(Fallo::NoExiste);
    }
    Ok(Json(json!({ "ok": true })))
}

/// Todos leen las respuestas del negocio; solo el dueño las cambia.
async fn ver_respuestas(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    let lista: Vec<_> = respuestas::listar(&e.0.base, yo.persona.empresa)
        .await?
        .into_iter()
        .map(|r| json!({ "id": r.id, "tema": r.tema, "texto": r.texto }))
        .collect();
    let temas: Vec<_> = Intencion::TODAS.iter().map(|i| i.texto()).collect();
    Ok(Json(json!({ "respuestas": lista, "temas": temas })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RespuestaEscrita {
    id: Option<i64>,
    tema: String,
    texto: String,
}

async fn guardar_respuesta(State(e): State<Estado>, yo: Yo, Json(d): Json<RespuestaEscrita>) -> Result<Json<Value>, Fallo> {
    if yo.persona.rol != Rol::Dueno {
        return Err(Fallo::NoExiste);
    }
    let tema = Intencion::leer(&d.tema).ok_or(Fallo::Invalido("Elige un tema"))?;
    match respuestas::guardar(&e.0.base, &yo.persona, d.id, tema.texto(), &d.texto).await? {
        Guardada::Hecha(r) => Ok(Json(json!({ "id": r.id, "tema": r.tema, "texto": r.texto }))),
        Guardada::NoExiste => Err(Fallo::NoExiste),
        Guardada::NoValida(m) => Err(Fallo::Invalido(m)),
    }
}

async fn quitar_respuesta(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    if yo.persona.rol != Rol::Dueno || !respuestas::quitar(&e.0.base, &yo.persona, id).await? {
        return Err(Fallo::NoExiste);
    }
    Ok(Json(json!({ "ok": true })))
}

/// Las etiquetas de WhatsApp Business de cada número y qué motivo de ignorar representa cada una.
async fn ver_etiquetas(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    let v = orbita_datos::etiquetas::ver(&e.0.base, &yo.persona).await?;
    let lista: Vec<_> =
        v.into_iter().map(|x| json!({ "conexion": x.conexion, "nombre": x.nombre, "color": x.color, "chats": x.chats, "motivo": x.motivo })).collect();
    Ok(Json(json!({ "etiquetas": lista })))
}

/// Pide crear en WhatsApp las etiquetas de los motivos que faltan. Las crea el conector en su siguiente ronda.
async fn crear_etiquetas(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    let n = orbita_datos::etiquetas::crear_todas(&e.0.base, &yo.persona).await?.ok_or(Fallo::NoExiste)?;
    Ok(Json(json!({ "pedidas": n })))
}

async fn ver_conexiones(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    let v = conexiones::listar(&e.0.base, yo.persona.empresa).await?;
    let lista: Vec<_> = v
        .into_iter()
        .map(|c| json!({ "id": c.id, "canal": c.canal, "nombre": c.nombre, "estado": c.estado, "motivo": c.motivo, "envia": c.envia, "sinUsar": c.sin_usar }))
        .collect();
    Ok(Json(json!({ "conexiones": lista })))
}

#[derive(Deserialize)]
struct NumeroNuevo {
    nombre: String,
}

async fn crear_conexion(State(e): State<Estado>, yo: Yo, Json(d): Json<NumeroNuevo>) -> Result<Json<Value>, Fallo> {
    if yo.persona.rol != Rol::Dueno {
        return Err(Fallo::NoExiste);
    }
    let id = vinculacion::crear_conexion(&e.0.base, &yo.persona, &d.nombre).await?.map_err(Fallo::Invalido)?;
    Ok(Json(json!({ "id": id })))
}

async fn quitar_conexion(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    if yo.persona.rol != Rol::Dueno || !vinculacion::quitar_conexion(&e.0.base, &yo.persona, id).await? {
        return Err(Fallo::NoExiste);
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct Vincular {
    /// Para entrar con un código en vez del QR.
    telefono: Option<String>,
}

async fn vincular(
    State(e): State<Estado>,
    yo: Yo,
    Path(id): Path<i64>,
    Json(d): Json<Vincular>,
) -> Result<Json<Value>, Fallo> {
    match vinculacion::pedir(&e.0.base, &yo.persona, id, d.telefono.as_deref()).await? {
        Pedida::Hecha => Ok(Json(json!({ "ok": true }))),
        Pedida::NoExiste => Err(Fallo::NoExiste),
        Pedida::NoCorresponde(m) => Err(Fallo::Invalido(m)),
    }
}

async fn ver_vinculacion(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    let v = match vinculacion::ver(&e.0.base, &yo.persona, id).await? {
        None => Value::Null,
        Some(v) => json!({
            "etapa": v.etapa, "codigo": v.codigo, "segundos": v.codigo_segundos, "motivo": v.motivo,
            "qr": v.qr.as_deref().map(dibujar_qr).transpose()?,
        }),
    };
    Ok(Json(json!({ "vinculacion": v })))
}

/// Los cuadros negros, como trazo de SVG: la pantalla lo dibuja sin recibir código HTML.
fn dibujar_qr(texto: &str) -> Result<Value, Fallo> {
    let q = qrcode::QrCode::new(texto).map_err(|x| Fallo::Interno(x.to_string()))?;
    let lado = q.width();
    let mut trazo = String::new();
    for (y, fila) in q.to_colors().chunks(lado).enumerate() {
        let mut x = 0;
        while x < lado {
            let n = fila[x..].iter().take_while(|c| **c == qrcode::Color::Dark).count();
            if n > 0 {
                trazo += &format!("M{x} {y}h{n}v1h-{n}z");
            }
            x += n.max(1);
        }
    }
    Ok(json!({ "lado": lado, "trazo": trazo }))
}

async fn cancelar_vinculacion(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    vinculacion::cancelar(&e.0.base, &yo.persona, id).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn salud(State(e): State<Estado>) -> Result<Json<Value>, Fallo> {
    sqlx::query("SELECT 1").execute(&e.0.base).await?;
    Ok(Json(json!({ "ok": true, "version": env!("CARGO_PKG_VERSION") })))
}

/// Son conversaciones privadas: ni el navegador ni un intermediario guardan copia, salvo lo que diga la ruta.
async fn cabeceras(pedido: Request, sigue: Next) -> Response {
    let (partes, cuerpo) = pedido.into_parts();
    // Leer otra vez no cambia nada: si la base no atendió, se repite una vez en lugar de enseñar un error.
    let otra = (partes.method == Method::GET).then(|| (sigue.clone(), partes.clone()));
    let mut r = sigue.run(Request::from_parts(partes, cuerpo)).await;
    if let Some((sigue, partes)) = otra.filter(|_| r.extensions().get::<Pasajero>().is_some()) {
        tokio::time::sleep(Duration::from_millis(250)).await;
        r = sigue.run(Request::from_parts(partes, axum::body::Body::empty())).await;
    }
    let h = r.headers_mut();
    h.entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static("no-store"));
    // Solo se ejecuta y se conecta con lo nuestro: un mensaje no puede traer código de fuera.
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
        ),
    );
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    r
}

/// Rutas del servidor. También empieza a escuchar los cambios de la base.
pub async fn rutas(
    base: PgPool,
    carpetas: Carpetas,
    https: bool,
) -> Result<Router, Box<dyn std::error::Error + Send + Sync>> {
    let (avisos, _) = broadcast::channel(256);
    vivo::escuchar(&base, avisos.clone()).await?;
    let clave_falsa = acceso::cifrar(&acceso::identificador()?)?;
    let estado = Estado(Arc::new(Interno {
        base,
        freno: acceso::Freno::default(),
        turnos: Semaphore::new(2),
        clave_falsa,
        avisos,
        carpetas,
        fotos: Semaphore::new(4),
        https,
    }));
    Ok(Router::new()
        .route("/api/salud", get(salud))
        .route("/api/entrar", post(entrar))
        .route("/api/estreno", get(por_estrenar).post(estrenar))
        .route("/api/salir", post(salir))
        .route("/api/clave", post(cambiar_clave))
        .route("/api/yo", get(quien_soy))
        .route("/api/negocio", get(ver_negocio).post(nombrar_negocio))
        .route("/api/contadores", get(contadores))
        .route("/api/conversaciones", get(conversaciones))
        .route("/api/conversaciones/{id}", get(conversacion))
        .route("/api/conversaciones/{id}/mensajes", get(mensajes).post(responder))
        .route("/api/subir", post(subir).layer(axum::extract::DefaultBodyLimit::max(subidos::MAXIMO)))
        .route("/api/capturas", post(capturas::leer).layer(axum::extract::DefaultBodyLimit::max(subidos::MAXIMO)))
        .route("/api/conversaciones/{id}/ficha", get(ver_ficha).post(guardar_ficha))
        .route("/api/conversaciones/{id}/pedidos", get(pedidos::ver))
        .route("/api/conversaciones/{id}/cliente", get(cliente::ver))
        .route("/api/vehiculos/{id}/ofrecer", post(catalogo::ofrecer))
        .route("/api/tratos", get(tratos::ver))
        .route("/api/pedidos", get(pedidos::mas_pedidos))
        .route("/api/avisos", get(avisos::ver))
        .route("/api/pendientes", get(pendientes::ver))
        .route("/api/pendientes/{id}/atendido", post(pendientes::atendido))
        .route("/api/aplicacion", get(aplicacion::ver))
        .route("/api/aplicacion/Orbita.apk", get(aplicacion::bajar))
        .route("/api/avisos/{id}/vistos", post(avisos::vistos))
        .route("/api/cerebro", get(cerebro::ver))
        .route("/api/cerebro/leer", post(cerebro::leer))
        .route("/api/cerebro/preguntas/{id}", post(cerebro::contestar))
        .route("/api/cerebro/saberes/{id}/olvidar", post(cerebro::olvidar))
        .route("/api/pedidos/{id}/quitar", post(pedidos::quitar))
        .route("/api/conversaciones/{id}/{accion}", post(atender))
        .route("/api/mensajes/{id}/archivo", get(adjuntos::ver))
        .route("/api/mensajes/{id}/descargar", post(adjuntos::pedir))
        .route("/api/mensajes/{id}/reintentar", post(reintentar))
        .route("/api/respuestas", get(ver_respuestas).post(guardar_respuesta))
        .route("/api/respuestas/{id}/quitar", post(quitar_respuesta))
        .route("/api/vehiculos", get(catalogo::ver).post(catalogo::guardar))
        .route("/api/vehiculos/{id}/quitar", post(catalogo::quitar))
        .route("/api/vehiculos/{id}/foto/{n}", get(catalogo::foto))
        .route("/api/conversaciones/{id}/ignorar", post(ignorar))
        .route("/api/conversaciones/{id}/automatico", post(flujos::con_cliente))
        .route("/api/conversaciones/{id}/patio", post(flujos::en_el_patio))
        .route("/api/conversaciones/{id}/prueba", post(flujos::chat_de_prueba))
        .route("/api/conversaciones/{id}/prioridad", post(listas::prioridad))
        .route("/api/etiquetas", get(ver_etiquetas))
        .route("/api/etiquetas/crear", post(crear_etiquetas))
        .route("/api/listas", get(listas::ver).post(listas::guardar))
        .route("/api/listas/miembros", post(listas::miembros))
        .route("/api/listas/{id}/quitar", post(listas::quitar))
        .route("/api/listas/{id}/retomar", post(listas::retomar))
        .route("/api/voz", get(voz::ver).post(voz::instalar))
        .route("/api/seguimiento", get(seguimiento::ver))
        .route("/api/seguimiento/{id}", post(seguimiento::mover))
        .route("/api/al-dia", get(al_dia::ver).post(al_dia::elegir))
        .route("/api/citas", get(citas::ver).post(citas::anotar))
        .route("/api/dias", get(dias::ver).post(dias::poner))
        .route("/api/dias/{dia}/quitar", post(dias::quitar))
        .route("/api/citas/{id}", post(citas::mover))
        .route("/api/frases", get(frases::ver).post(frases::guardar))
        .route("/api/medicion/{dias}", get(aprender::medicion))
        .route("/api/sugerencias/{id}", post(aprender::resolver_sugerencia))
        .route("/api/flujos", get(flujos::ver).post(flujos::ajustar))
        .route("/api/flujos/empezar", post(flujos::empezar))
        .route("/api/flujos/ensayar", post(flujos::ensayar))
        .route("/api/casos", get(casos::ver).post(casos::guardar))
        .route("/api/casos/{id}/quitar", post(casos::quitar))
        .route("/api/casos/csv", get(casos::exportar).post(casos::importar))
        .route("/api/flujos/reglas", post(flujos::guardar))
        .route("/api/flujos/reglas/{id}/quitar", post(flujos::quitar))
        .route("/api/campanas", get(campanas::ver).post(campanas::crear))
        .route("/api/campanas/candidatos", get(campanas::candidatos))
        .route("/api/campanas/preparar", post(campanas::preparar))
        .route("/api/campanas/{id}", post(campanas::mover))
        .route("/api/catalogo/pdf", get(catalogo::en_pdf))
        .route("/api/catalogo/conectar", post(catalogo::conectar))
        .route("/api/catalogo/leer", post(catalogo::leer_ahora))
        .route("/api/catalogo/desconectar", post(catalogo::desconectar))
        .route("/api/conexiones", get(ver_conexiones).post(crear_conexion))
        .route("/api/conexiones/{id}/quitar", post(quitar_conexion))
        .route("/api/conexiones/{id}/vincular", get(ver_vinculacion).post(vincular))
        .route("/api/conexiones/{id}/cancelar", post(cancelar_vinculacion))
        .route("/api/conexiones/{id}/responder", post(permitir_responder))
        .route("/api/vivo", get(vivo::conectar))
        .fallback(interfaz::archivo)
        .layer(middleware::from_fn(cabeceras))
        .with_state(estado))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tower::ServiceExt;

    #[tokio::test]
    async fn si_la_base_no_atiende_se_vuelve_a_leer_pero_no_a_escribir() {
        let veces = Arc::new(AtomicUsize::new(0));
        let v = veces.clone();
        let falla_una = move || {
            let n = v.fetch_add(1, Ordering::SeqCst);
            async move { if n == 0 { Err(Fallo::SinBase("de prueba".into())) } else { Ok("bien") } }
        };
        let a = Router::new().route("/x", get(falla_una.clone()).post(falla_una)).layer(middleware::from_fn(cabeceras));
        let pedir = |m: Method| a.clone().oneshot(Request::builder().method(m).uri("/x").body(axum::body::Body::empty()).unwrap());
        assert_eq!(pedir(Method::GET).await.unwrap().status(), StatusCode::OK);
        assert_eq!(veces.swap(0, Ordering::SeqCst), 2);
        assert_eq!(pedir(Method::POST).await.unwrap().status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(veces.load(Ordering::SeqCst), 1, "lo que escribe no se repite solo");
    }
}
