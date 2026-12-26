//! El catálogo de vehículos: el que se escribe aquí y el que se lee de otro sistema del negocio.
//! De fuera se lee; solo se escribe el estado de uno que se reservó, se vendió o volvió a la venta, con la edición que se leyó.

use std::collections::{HashMap, HashSet};
use std::path::{Path as Ruta, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use orbita_datos::catalogo::{self, Guardado, Vehiculo};
use orbita_datos::envios::Archivo;
use orbita_datos::sesiones::{Persona, Rol};
use orbita_datos::sqlx::PgPool;
use orbita_intenciones::habla::raices;
use orbita_intenciones::modelos;
use orbita_intenciones::{Presupuesto, normalizar};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Carpetas, Estado, Fallo, Yo, acceso, pdf, red};

/// Cada cuánto se pregunta si hay cambios.
const CADA: Duration = Duration::from_secs(30);
/// Cada cuánto se lee entero, por si ese catálogo no sabe decir si cambió.
const ENTERO: Duration = Duration::from_secs(600);
const TAMANO: u64 = 20 << 20;
const FOTO: u64 = 5 << 20;

// ───────────── Leer el de fuera ─────────────

/// Solo HTTPS: la clave viaja con cada pedido. Dentro de la misma PC no hace falta.
fn direccion(t: &str) -> Result<String, &'static str> {
    let t = t.trim().trim_end_matches('/');
    let local = t.strip_prefix("http://").is_some_and(|r| {
        let n = r.split(['/', ':']).next().unwrap_or("");
        n == "127.0.0.1" || n == "localhost"
    });
    let resto = t.split_once("://").map_or("", |x| x.1);
    let bien = (t.starts_with("https://") || local)
        && t.len() <= 300
        && !resto.is_empty()
        && !resto.starts_with('/')
        && !resto.contains(|c: char| c.is_whitespace() || c.is_control() || "@?#\\".contains(c));
    if bien { Ok(t.to_owned()) } else { Err("Escribe la dirección completa del catálogo. Debe empezar con https://") }
}

/// El primer texto o número que haya en esas rutas.
fn dato(v: &Value, rutas: &[&str]) -> Option<String> {
    rutas.iter().find_map(|r| {
        let t = match v.pointer(r)? {
            Value::String(t) => t.trim().to_owned(),
            Value::Number(n) => n.to_string(),
            _ => return None,
        };
        (!t.is_empty()).then_some(t)
    })
}

/// «CHEVROLET SPARK GT» pasa a «Chevrolet Spark GT»: lo corto o con cifras son siglas.
fn titulo(t: &str) -> String {
    let palabra = |p: &str| {
        if p.chars().count() <= 3 || p.contains(|c: char| c.is_ascii_digit()) || p.chars().any(char::is_lowercase) {
            return p.to_owned();
        }
        let mut c = p.chars();
        c.next().into_iter().chain(c.flat_map(char::to_lowercase)).collect()
    };
    t.split_whitespace().map(palabra).collect::<Vec<_>>().join(" ")
}

/// Hasta qué año está pagada y lo que debe, como se le dice a quien pregunta. Nada si la consulta quedó a medias.
fn matricula(u: &Value) -> Option<String> {
    let sri = u.pointer("/consulta/sri")?;
    let pagada = dato(sri, &["/base/ultimoAnioPagado"]).map(|a| format!("Matrícula pagada hasta {a}"));
    if sri.get("incompleto").and_then(Value::as_array).is_some_and(|v| v.iter().any(|x| x == "rubros")) {
        return pagada;
    }
    let texto = |r: &Value, c: &str| r.get(c).and_then(Value::as_str).unwrap_or("").to_uppercase();
    // El traspaso no es una deuda del vehículo.
    let traspaso = |r: &Value| texto(r, "codigoTipoDeuda").contains("TRANSF") || texto(r, "descripcionRubro").contains("TRANSF");
    let rubros = sri.get("rubros").and_then(Value::as_array);
    let debe: f64 = rubros.into_iter().flatten().filter(|r| !traspaso(r)).filter_map(|r| r.get("valorRubro")?.as_f64()).filter(|x| *x > 0.0).sum();
    let debe = match (debe.ceil() as i64, dato(u, &["/deudas"]).as_deref()) {
        (0, _) => "No tiene valores pendientes".to_owned(),
        (_, Some("incluidas")) => "Lo que debe va incluido en el precio".to_owned(),
        (n, _) => format!("Debe ${}, que se pagan aparte", miles(n)),
    };
    Some(pagada.map_or(debe.clone(), |p| format!("{p}. {debe}")))
}

/// Una dirección de foto que se puede pedir: siempre dentro del mismo servidor del catálogo.
pub(crate) fn ruta_valida(f: &str) -> bool {
    f.starts_with('/') && !f.starts_with("//") && f.len() <= 300 && !f.contains(|c: char| c.is_whitespace() || c.is_control() || "\\@#".contains(c))
}

/// Moto, con la regla de AutoPublicador (`esMoto`, `TIPO_MOTO` y `PLACA_MOTO`): la carrocería que escribió el vendedor
/// manda; si no hay, la de la AMT o una placa de moto (dos letras, tres números y una letra).
fn es_moto(u: &Value, placa: &str) -> bool {
    let dice_moto = |t: &str| {
        let t = t.to_lowercase();
        t.split(|c: char| !c.is_alphanumeric()).any(|p| p.starts_with("moto"))
            || ["scooter", "cuadron", "cuadrón", "tricimoto", "enduro", "motoneta", "chopper", "pistera"].iter().any(|m| t.contains(m))
    };
    if let Some(escrito) = dato(u, &["/manual/carroceria"]) {
        return dice_moto(&escrito);
    }
    let amt = u.pointer("/amt/encontrada").and_then(Value::as_bool) == Some(true);
    let oficial = [dato(u, &["/amt/vehiculo/tipo"]), dato(u, &["/amt/vehiculo/subtipo"])].into_iter().flatten().filter(|_| amt).any(|t| dice_moto(&t));
    let b = placa.as_bytes();
    let de_moto = b.len() == 6 && b[..2].iter().all(u8::is_ascii_uppercase) && b[2..5].iter().all(u8::is_ascii_digit) && b[5].is_ascii_uppercase();
    oficial || de_moto
}

/// El motor que escribió el vendedor, con las reglas de AutoPublicador (`formatoCilindraje`): «1,6», «1600» o «1.6 L» es «1.6»; en una moto,
/// «162 cc». Nada si no parece un motor.
fn motor_escrito(t: &str, moto: bool) -> Option<String> {
    let t: String = t.to_lowercase().replace(',', ".").chars().filter(|c| !c.is_whitespace()).collect();
    let n: f64 = t.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '.').parse().ok()?;
    match (moto, n) {
        (true, n) if (0.04..10.0).contains(&n) => Some(format!("{:.0} cc", n * 1000.0)),
        (true, n) if (40.0..=2500.0).contains(&n) => Some(format!("{n:.0} cc")),
        (false, n) if (600.0..10_000.0).contains(&n) => Some(format!("{:.1}", n / 1000.0)),
        (false, n) if (0.5..10.0).contains(&n) => Some(format!("{n:.1}")),
        _ => None,
    }
}

/// El motor escrito a mano manda sobre el del nombre oficial: «Faro SX 1.4I» que lleva un 1.6 es «Faro SX 1.6». Se cambian los motores, y el que
/// tiene puesto no siempre es el registrado (dueño, 23-dic).
fn con_su_motor(modelo: &str, motor: Option<&str>) -> String {
    let Some(suyo) = motor.filter(|m| !m.ends_with("cc")) else { return modelo.to_owned() };
    let es_motor = |p: &str| matches!(p.as_bytes(), [a, b'.' | b',', c, resto @ ..] if a.is_ascii_digit() && c.is_ascii_digit() && resto.len() <= 3 && resto.iter().all(u8::is_ascii_alphabetic));
    modelo.split_whitespace().map(|p| if es_motor(p) && p[..3].replace(',', ".") != suyo { suyo } else { p }).collect::<Vec<_>>().join(" ")
}

/// Lo demás que escribió a mano y el nombre no dice. Donde va la tracción a veces escriben otra cosa.
fn rasgos(u: &Value, motor: Option<&str>, moto: bool) -> Option<String> {
    let a_mano = |c: &str| dato(u, &[format!("/manual/{c}").as_str()]);
    let puertas = a_mano("puertas").and_then(|t| t.parse::<u8>().ok()).filter(|n| !moto && (2..=5).contains(n));
    let traccion = a_mano("traccion").map(|t| normalizar(&t).replace(' ', "")).filter(|t| !moto && ["4x4", "4x2", "awd", "4wd"].contains(&t.as_str()));
    let carroceria = a_mano("carroceria").map(|t| t.chars().take(40).collect());
    let v: Vec<String> = [motor.map(|m| format!("motor {m}")), puertas.map(|n| format!("{n} puertas")), traccion, carroceria].into_iter().flatten().collect();
    (!v.is_empty()).then(|| v.join(" · "))
}

/// «2026-12-25T21:40:05.000Z» en segundos desde 1970. Siempre viene en UTC.
fn instante(t: &str) -> Option<i64> {
    let n: Vec<i64> = t.split(|c: char| !c.is_ascii_digit()).take(6).map(|x| x.parse().unwrap_or(-1)).collect();
    let [a, m, d, h, mi, s] = n[..] else { return None };
    if !(2000..2200).contains(&a) || !(1..=12).contains(&m) || !(1..=31).contains(&d) || !(0..24).contains(&h) || !(0..60).contains(&mi) || !(0..61).contains(&s) {
        return None;
    }
    // Días desde 1970, contando el año desde marzo.
    let (y, mes) = if m > 2 { (a, m - 3) } else { (a - 1, m + 9) };
    let dia = 365 * y + y / 4 - y / 100 + y / 400 + (153 * mes + 2) / 5 + d - 1 - 719_468;
    Some(dia * 86_400 + h * 3600 + mi * 60 + s)
}

fn unidad(u: &Value, fotos: Option<&Value>, tarjeta: Option<&Value>, minimo: Option<&Value>) -> Option<Vehiculo> {
    let externo = dato(u, &["/placa", "/id"])?;
    let moto = es_moto(u, &externo);
    // Lo que corrigió una persona manda sobre lo que dice la consulta oficial.
    let marca = dato(u, &["/manual/marca", "/marca", "/consulta/sri/base/descripcionMarca", "/consulta/atm/marca"]);
    let modelo = dato(u, &["/manual/modelo", "/modelo", "/consulta/sri/base/descripcionModelo", "/consulta/atm/modelo"]);
    let motor = dato(u, &["/manual/cilindraje"]).and_then(|t| motor_escrito(&t, moto));
    let modelo = modelo.map(|m| con_su_motor(&m, motor.as_deref()));
    // «Captiva Sport 3.6L» de versión «Sport»: ya lo dice.
    let dicho = normalizar(modelo.as_deref().unwrap_or(""));
    let version = dato(u, &["/version"]).filter(|v| !normalizar(v).split_whitespace().all(|p| dicho.split_whitespace().any(|x| x == p)));
    let partes: Vec<_> = [marca, modelo, version].into_iter().flatten().map(|t| titulo(&t)).collect();
    let nombre = if partes.is_empty() { format!("Vehículo {externo}") } else { partes.join(" ") };
    let anio = dato(u, &["/manual/anio", "/anio", "/consulta/sri/base/anioAuto", "/consulta/atm/anio"]);
    let fotos = fotos.or_else(|| u.get("fotos")).and_then(Value::as_array);
    let v = Vehiculo {
        dicho_vendido: false,
        id: 0,
        externo: Some(externo).filter(|e| e.len() <= 60 && !e.contains('\0')),
        nombre,
        anio: anio.and_then(|a| a.parse().ok()).filter(|a| (1900..=2100).contains(a)),
        precio: u.get("precio").and_then(Value::as_f64).map(|p| p.round() as i64).filter(|p| *p > 0),
        kilometraje: dato(u, &["/kilometraje"]),
        color: dato(u, &["/color"]),
        transmision: dato(u, &["/transmision"]),
        combustible: dato(u, &["/combustible"]),
        detalle: dato(u, &["/destacados", "/detalle"]),
        matricula: matricula(u),
        rasgos: rasgos(u, motor.as_deref(), moto),
        estado: dato(u, &["/estado"]).unwrap_or_else(|| "disponible".into()),
        fotos: fotos
            .into_iter()
            .flatten()
            .filter_map(|f| dato(f, &["/url"]).or_else(|| f.as_str().map(str::to_owned)))
            .filter(|f| ruta_valida(f))
            .take(40)
            .collect(),
        tarjeta: None,
        moto,
        // «De este carro se puede decir que se vendió»: casillero de AutoPublicador (dueño, 23-dic).
        se_dice_vendido: u.get("decirVendido").and_then(Value::as_bool),
        salio_en: None,
        fuera_de_venta: false,
        detalles: crate::anotado::detalles(u),
        visita: dato(u, &["/visita"]).map(|t| normalizar(&t)).filter(|t| ["patio", "cita", "no"].contains(&t.as_str())),
        prueba_manejo: u.get("pruebaManejo").and_then(Value::as_bool),
        solo_contado: u.get("soloContado").and_then(Value::as_bool),
        vendido_en: u.get("vendidoEl").and_then(Value::as_str).and_then(instante),
        minimo: minimo.and_then(Value::as_f64).map(|p| p.round() as i64).filter(|p| *p > 0),
        dejado: None,
        dejado_por_persona: false,
    };
    // Una foto con otro precio diría algo que ya no es cierto: sin ella, va la foto normal.
    let precio = |x: &Value| x.get("precio").and_then(Value::as_f64).map(|p| p.round() as i64);
    let v = Vehiculo {
        tarjeta: tarjeta.filter(|t| v.precio.is_some() && precio(t) == v.precio).and_then(|t| dato(t, &["/url"])).filter(|f| ruta_valida(f)),
        ..v
    };
    v.externo.as_ref()?;
    catalogo::revisar(v).ok()
}

struct Leido {
    lista: Vec<Vehiculo>,
    /// Cuántos venían mal.
    mal: usize,
    /// Hasta dónde llega, si lo dice: con esto se pregunta después solo por lo nuevo.
    marca: Option<Marca>,
    /// Cómo se llama el negocio y quién atiende, si el catálogo lo dice.
    negocio: (Option<String>, Option<String>),
    /// Cuándo se agregó cada uno, como lo escribe el catálogo.
    agregado: HashMap<String, String>,
    /// Las placas vendidas hace menos de 48 horas. `None`: no lo dice, y vale lo de antes.
    recientes: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Marca {
    hasta: i64,
    /// Cambia si su servidor se restauró de una copia.
    generacion: String,
}

fn marca(j: &Value) -> Option<Marca> {
    Some(Marca { hasta: j.get("hasta")?.as_i64()?, generacion: dato(j, &["/generacion"]).unwrap_or_default() })
}

fn interpretar(cuerpo: &[u8]) -> Result<Leido, String> {
    let j: Value = serde_json::from_slice(cuerpo).map_err(|_| "Contestó algo que no es un catálogo")?;
    let lista = j.get("unidades").and_then(Value::as_array).ok_or("Contestó algo que no es un catálogo")?;
    let mut vistos = HashSet::new();
    let buenos: Vec<_> = lista
        .iter()
        .filter_map(|u| {
            let de = |que: &str| dato(u, &["/placa", "/id"]).and_then(|p| j.get(que)?.get(&p));
            unidad(u, de("fotos"), de("tarjetas"), de("minimos")).filter(|v| vistos.insert(v.externo.clone()))
        })
        .collect();
    let mal = lista.len() - buenos.len();
    let texto = |p: &str| j.pointer(p).and_then(Value::as_str).map(str::trim).filter(|t| (2..=80).contains(&t.chars().count())).map(str::to_owned);
    let negocio = (texto("/negocio/nombre"), texto("/negocio/asesor"));
    let agregado = lista.iter().filter_map(|u| Some((dato(u, &["/placa", "/id"])?, u.get("agregado")?.as_str()?.to_owned()))).collect();
    let recientes = j.get("recienVendidos").and_then(Value::as_array).map(|v| v.iter().filter_map(Value::as_str).map(str::to_owned).take(500).collect());
    Ok(Leido { lista: buenos, mal, marca: marca(&j), negocio, agregado, recientes })
}

/// ¿Hay algo nuevo desde la última lectura? Ante cualquier duda, sí: se lee entero y se dice lo que falle.
fn cambio(direccion: &str, clave: &str, m: &Marca) -> bool {
    let url = format!("{direccion}/catalogo/cambios?desde={}", m.hasta);
    let Ok(r) = red::leer(&url, Some(("X-Clave", clave)), TAMANO) else { return true };
    let Ok(j) = serde_json::from_slice::<Value>(&r.cuerpo) else { return true };
    r.codigo != 200 || marca(&j).as_ref() != Some(m)
}

fn traer(direccion: &str, clave: &str) -> Result<Leido, String> {
    let r = red::leer(&format!("{direccion}/catalogo"), Some(("X-Clave", clave)), TAMANO)?;
    match r.codigo {
        200 => interpretar(&r.cuerpo),
        401 | 403 => Err("La clave no es correcta".into()),
        429 => Err("Pide esperar unos minutos antes de volver a intentarlo".into()),
        404 => Err("En esa dirección no hay un catálogo".into()),
        502..=504 | 530 => Err("Su servidor está apagado o sin conexión".into()),
        n => Err(format!("Contestó con el error {n}")),
    }
}

/// Lo que dice ese catálogo en este instante, sin guardarlo, y desde cuándo está cada uno en él.
pub(crate) fn ahora_mismo(direccion: &str, clave: &str) -> Result<(Vec<Vehiculo>, HashMap<String, String>), String> {
    let l = traer(direccion, clave)?;
    // Con uno que no se entiende no se puede saber si cambió.
    if l.mal > 0 { Err("Algunos vehículos vienen con datos que no se entienden".into()) } else { Ok((l.lista, l.agregado)) }
}

/// Cambia uno en el catálogo conectado, como lo haría el dueño en la aplicación: su estado y su casillero de «se vendió». Lo demás de su ficha
/// no cambia, y si alguien la estaba editando manda esa edición. `false`: allá ya estaba así.
fn poner_alla(direccion: &str, clave: &str, placa: &str, estado: &str, dice: Option<bool>) -> Result<bool, String> {
    let r = red::leer(&format!("{direccion}/catalogo"), Some(("X-Clave", clave)), TAMANO)?;
    let j: Value = serde_json::from_slice(&r.cuerpo).map_err(|_| "Contestó algo que no es un catálogo")?;
    let es = |u: &&Value| dato(u, &["/placa", "/id"]).as_deref() == Some(placa);
    let mut u = j.get("unidades").and_then(Value::as_array).and_then(|v| v.iter().find(es)).cloned().ok_or("Ya no está en su catálogo")?;
    let edicion = u.get("edicion").and_then(Value::as_i64).unwrap_or(0).to_string();
    let (era, decia) = (u.get("estado").and_then(Value::as_str).unwrap_or("disponible").to_owned(), u.get("decirVendido").and_then(Value::as_bool));
    // El que ya consta vendido no vuelve a «reservado».
    if era == "vendido" && estado == "reservado" {
        return Ok(false);
    }
    // Fuera de «vendido» el casillero no vale. Una versión que no lo trae se deja como está.
    let dice = decia.map(|d| estado == "vendido" && dice.unwrap_or(d));
    if era == estado && decia == dice {
        return Ok(false);
    }
    u["estado"] = json!(estado);
    if let Some(d) = dice {
        u["decirVendido"] = json!(d);
    }
    let ahora = crate::flujos::ahora();
    let (dia, s) = (ahora.div_euclid(86_400), ahora.rem_euclid(86_400));
    let (a, m, d) = orbita_intenciones::cuando::fecha(dia);
    u["actualizado"] = json!(format!("{a:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z", s / 3600, s / 60 % 60, s % 60));
    let r = red::poner(&format!("{direccion}/catalogo/{placa}"), &[("X-Clave", clave), ("X-Edicion-Base", &edicion), ("X-Dispositivo", "orbita-whatsapp")], &u, TAMANO)?;
    // Que conteste bien no basta: tiene que haber quedado.
    match serde_json::from_slice::<Value>(&r.cuerpo) {
        Ok(v) if r.codigo == 200 && v.get("estado").and_then(Value::as_str) == Some(estado) => Ok(true),
        _ if matches!(r.codigo, 401 | 403) => Err("La clave no permite cambiarlo".into()),
        _ => Err(format!("No lo aceptó ({})", r.codigo)),
    }
}

/// Lo que pasó al cambiar uno en AutoPublicador.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Alla {
    Cambio,
    /// No viene de allá, o ya estaba así.
    Igual,
    /// Tiene que cambiarlo el dueño.
    NoSePudo,
}

async fn en_autopublicador(base: &PgPool, c: &Carpetas, empresa: i64, v: &Vehiculo, estado: &'static str, dice: Option<bool>) -> orbita_datos::sqlx::Result<Alla> {
    let (Some(placa), Some(f)) = (v.externo.clone(), catalogo::fuente(base, empresa).await?) else { return Ok(Alla::Igual) };
    let Ok(clave) = clave_de(c, empresa) else { return Ok(Alla::NoSePudo) };
    let hecho = tokio::task::spawn_blocking(move || poner_alla(&f.direccion, &clave, &placa, estado, dice)).await.unwrap_or_else(|e| Err(e.to_string()));
    Ok(match hecho {
        Ok(true) => Alla::Cambio,
        Ok(false) => Alla::Igual,
        Err(m) => {
            eprintln!("catálogo: no se pudo dejar como {estado}: {m}");
            Alla::NoSePudo
        }
    })
}

/// Vuelve a estar a la venta, aquí y en AutoPublicador.
pub(crate) async fn vuelve_a_la_venta(base: &PgPool, c: &Carpetas, empresa: i64, v: &Vehiculo) -> orbita_datos::sqlx::Result<Alla> {
    let alla = if catalogo::fuera_de_venta(base, empresa, v.id).await? { en_autopublicador(base, c, empresa, v, "disponible", None).await? } else { Alla::Igual };
    if alla != Alla::NoSePudo {
        catalogo::volver(base, empresa, v.id).await?;
    }
    Ok(alla)
}

/// Lo reservaron o se lo llevaron: deja de ofrecerse también en AutoPublicador, en su PDF y en lo que se comparte (dueño, 24-dic: «cuando nos
/// hacen una reserva ya no se puede vender»). `dice`: a los clientes se les puede decir que se vendió.
pub(crate) async fn sale_de_la_venta(base: &PgPool, c: &Carpetas, empresa: i64, v: &Vehiculo, estado: &'static str, dice: Option<bool>) -> orbita_datos::sqlx::Result<Alla> {
    // Ya consta así: ni se pregunta, que puede estar sin conexión.
    if v.fuera_de_venta && dice.is_none() && (v.estado == estado || v.estado == "vendido") {
        return Ok(Alla::Igual);
    }
    let alla = en_autopublicador(base, c, empresa, v, estado, dice).await?;
    if alla == Alla::Cambio {
        catalogo::salio(base, empresa, v.id, estado, dice).await?;
    }
    Ok(alla)
}

// ───────────── Su clave ─────────────

/// La clave del catálogo conectado, para pedirle lo que no es público.
pub(crate) fn clave_de(c: &Carpetas, empresa: i64) -> Result<String, String> {
    std::fs::read_to_string(archivo_clave(c, empresa)?).map(|t| t.trim().to_owned()).map_err(|_| "Falta su clave: vuelve a conectarlo".to_owned())
}

fn archivo_clave(c: &Carpetas, empresa: i64) -> Result<PathBuf, String> {
    Ok(c.secretos.as_ref().ok_or("Falta ORBITA_SECRETOS: no hay dónde guardar la clave")?.join(format!("catalogo-{empresa}.clave")))
}

fn guardar_clave(ruta: &Ruta, clave: &str) -> std::io::Result<()> {
    if let Some(d) = ruta.parent() {
        std::fs::create_dir_all(d)?;
    }
    let nueva = ruta.with_extension("nueva");
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(&nueva)?;
    std::io::Write::write_all(&mut f, clave.as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(nueva, ruta)
}

/// Lee el catálogo de una empresa y deja lo suyo al día. El error es lo que se le dice a la persona.
async fn actualizar(base: &PgPool, c: &Carpetas, empresa: i64) -> Result<(catalogo::Cambios, Option<Marca>), String> {
    let interno = |e: orbita_datos::sqlx::Error| {
        eprintln!("catálogo: {e}");
        "Error interno".to_owned()
    };
    let Some(f) = catalogo::fuente(base, empresa).await.map_err(interno)? else { return Err("No hay un catálogo conectado".into()) };
    let hecho: Result<_, String> = async {
        let clave = std::fs::read_to_string(archivo_clave(c, empresa)?).map_err(|_| "Falta su clave: vuelve a conectarlo")?;
        let empieza = Instant::now();
        let Leido { lista, mal, marca, negocio, recientes, .. } =
            tokio::task::spawn_blocking(move || traer(&f.direccion, &clave)).await.map_err(|e| e.to_string())??;
        if lista.is_empty() && f.leido.is_some() {
            let habia = catalogo::listar(base, empresa).await.map_err(interno)?.iter().any(|v| v.externo.is_some());
            if habia || mal > 0 {
                return Err("Llegó vacío. Se conservan los vehículos que había".into());
            }
        }
        let cambios = catalogo::leido(base, empresa, &lista).await.map_err(interno)?;
        if let Some(v) = recientes {
            catalogo::recien_vendidos(base, empresa, &v).await.map_err(interno)?;
        }
        // Va al final: quien espera para mandar un vehículo ya encuentra los cambios guardados.
        catalogo::comprobado(base, empresa, empieza.elapsed().as_secs_f64()).await.map_err(interno)?;
        if negocio.0.is_some() || negocio.1.is_some() {
            orbita_datos::flujos::renombrar(base, empresa, None, negocio.0.as_deref(), negocio.1.as_deref()).await.map_err(interno)?;
        }
        if mal > 0 {
            catalogo::fallo(base, empresa, &format!("{mal} de sus vehículos vienen con datos que no se entienden")).await.map_err(interno)?;
        }
        Ok((cambios, marca))
    }
    .await;
    if let Err(m) = &hecho {
        catalogo::fallo(base, empresa, m).await.map_err(interno)?;
    }
    hecho
}

async fn oir(base: &PgPool) -> orbita_datos::sqlx::Result<orbita_datos::sqlx::postgres::PgListener> {
    let mut o = orbita_datos::sqlx::postgres::PgListener::connect_with(base).await?;
    o.listen(orbita_datos::envios::CANAL_CATALOGO).await?;
    Ok(o)
}

/// Mientras el servidor esté encendido.
pub async fn mantener(base: PgPool, c: Carpetas) {
    // Lo último que se leyó bien de cada uno. Tras un fallo no hay marca: se lee entero.
    let mut marcas: HashMap<i64, (Option<Marca>, Instant)> = HashMap::new();
    // Antes de mandar un vehículo se pide confirmarlo: entonces no se espera a la próxima vuelta.
    let mut pedidos = None;
    loop {
        match catalogo::fuentes(&base).await {
            Ok(v) => {
                for f in v {
                    if let Some((m, cuando)) = marcas.get(&f.empresa_id)
                        && cuando.elapsed() < ENTERO
                    {
                        let Some(m) = m.clone() else { continue };
                        let clave = archivo_clave(&c, f.empresa_id).ok().and_then(|r| std::fs::read_to_string(r).ok());
                        let Some(clave) = clave else { continue };
                        let dir = f.direccion.clone();
                        let empieza = Instant::now();
                        if !tokio::task::spawn_blocking(move || cambio(&dir, &clave, &m)).await.unwrap_or(true) {
                            if let Err(e) = catalogo::comprobado(&base, f.empresa_id, empieza.elapsed().as_secs_f64()).await {
                                eprintln!("catálogo: {e}");
                            }
                            if let Err(e) = catalogo::sin_cambios(&base, f.empresa_id).await {
                                eprintln!("catálogo: {e}");
                            }
                            continue;
                        }
                    }
                    let r = actualizar(&base, &c, f.empresa_id).await;
                    if let Ok((_, m)) = &r {
                        marcas.insert(f.empresa_id, (m.clone(), Instant::now()));
                    } else {
                        marcas.remove(&f.empresa_id);
                    }
                    match r.map(|x| x.0) {
                        Ok(n) if n != catalogo::Cambios::default() => {
                            println!("catálogo: {} nuevos, {} cambiados, {} retirados", n.nuevos, n.cambiados, n.retirados);
                        }
                        Ok(_) => {}
                        // Se repite a menudo: en el registro, solo cuando cambia.
                        Err(m) if f.motivo.as_ref() != Some(&m) => eprintln!("catálogo: {m}"),
                        Err(_) => {}
                    }
                }
            }
            Err(e) => eprintln!("catálogo: {e}"),
        }
        if pedidos.is_none() {
            pedidos = oir(&base).await.inspect_err(|e| eprintln!("catálogo: {e}")).ok();
        }
        match &mut pedidos {
            Some(p) => {
                if let Ok(Err(e)) = tokio::time::timeout(CADA, p.recv()).await {
                    eprintln!("catálogo: {e}");
                    pedidos = None;
                }
            }
            None => tokio::time::sleep(CADA).await,
        }
    }
}

// ───────────── Rutas ─────────────

fn solo_dueno(yo: &Yo) -> Result<(), Fallo> {
    if yo.persona.rol == Rol::Dueno { Ok(()) } else { Err(Fallo::NoExiste) }
}

pub fn visible(v: &Vehiculo) -> Value {
    // La huella cambia si la foto es otra: así el navegador puede guardarla.
    let foto = |(n, f): (usize, &String)| format!("/api/vehiculos/{}/foto/{n}?v={}", v.id, &huella(f)[..8]);
    json!({
        "id": v.id, "externo": v.externo, "nombre": v.nombre, "anio": v.anio, "precio": v.precio, "kilometraje": v.kilometraje,
        "color": v.color, "transmision": v.transmision, "combustible": v.combustible, "detalle": v.detalle, "matricula": v.matricula, "rasgos": v.rasgos, "detalles": v.detalles, "visita": v.visita, "pruebaManejo": v.prueba_manejo, "soloContado": v.solo_contado, "estado": v.estado, "moto": v.moto, "dichoVendido": v.dicho_vendido, "diceVendido": crate::salio::se_dice_vendido(v),
        "fotos": v.fotos.iter().enumerate().map(foto).collect::<Vec<_>>(),
        // La foto con precio que le llega al cliente, si su catálogo la tiene.
        "tarjeta": v.tarjeta.as_ref().map(|t| format!("/api/vehiculos/{}/foto/{}?v={}", v.id, catalogo::TARJETA, &huella(t)[..8])),
    })
}

fn huella(t: &str) -> String {
    acceso::huella(t).iter().take(16).map(|b| format!("{b:02x}")).collect()
}

pub(crate) async fn ver(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    // Con quién va cada venta y cuánto falta, solo para el dueño.
    let tratos = if yo.persona.rol == orbita_datos::sesiones::Rol::Dueno { orbita_datos::tratos::abiertos(&e.0.base, yo.persona.empresa).await? } else { vec![] };
    let con_trato = |v: &Vehiculo| {
        let mut x = visible(v);
        x["trato"] = json!(tratos.iter().find(|t| t.vehiculo == Some(v.id) && !t.prueba).map(crate::tratos::en_una_linea));
        x
    };
    let lista: Vec<_> = catalogo::listar(&e.0.base, yo.persona.empresa).await?.iter().map(con_trato).collect();
    let fuente = catalogo::fuente(&e.0.base, yo.persona.empresa)
        .await?
        .map(|f| json!({ "direccion": f.direccion, "leido": f.leido, "motivo": f.motivo }));
    Ok(Json(json!({ "vehiculos": lista, "fuente": fuente })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Escrito {
    id: Option<i64>,
    nombre: String,
    anio: Option<i32>,
    precio: Option<i64>,
    kilometraje: Option<String>,
    color: Option<String>,
    transmision: Option<String>,
    combustible: Option<String>,
    detalle: Option<String>,
    estado: String,
}

pub(crate) async fn guardar(State(e): State<Estado>, yo: Yo, Json(d): Json<Escrito>) -> Result<Json<Value>, Fallo> {
    solo_dueno(&yo)?;
    let v = Vehiculo {
        id: d.id.unwrap_or(0),
        nombre: d.nombre,
        anio: d.anio,
        precio: d.precio,
        kilometraje: d.kilometraje,
        color: d.color,
        transmision: d.transmision,
        combustible: d.combustible,
        detalle: d.detalle,
        estado: d.estado,
        ..Default::default()
    };
    match catalogo::guardar(&e.0.base, &yo.persona, v).await? {
        Guardado::Hecho(v) => Ok(Json(visible(&v))),
        Guardado::NoExiste => Err(Fallo::NoExiste),
        Guardado::NoValido(m) => Err(Fallo::Invalido(m)),
    }
}

pub(crate) async fn quitar(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    solo_dueno(&yo)?;
    if !catalogo::retirar(&e.0.base, &yo.persona, id).await? {
        return Err(Fallo::NoExiste);
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub(crate) struct Conectar {
    direccion: String,
    clave: String,
}

/// Primero se lee: solo si contesta bien se guarda la dirección y la clave.
pub(crate) async fn conectar(State(e): State<Estado>, yo: Yo, Json(d): Json<Conectar>) -> Result<Json<Value>, Fallo> {
    solo_dueno(&yo)?;
    enlazar(&e.0.base, &e.0.carpetas, &yo.persona, &d.direccion, &d.clave).await?;
    ver(State(e), yo).await
}

/// Comprueba que la dirección y la clave sirvan antes de guardar nada, y lo lee por primera vez.
pub async fn enlazar(base: &PgPool, c: &Carpetas, p: &Persona, dir: &str, clave: &str) -> Result<(), Fallo> {
    let dir = direccion(dir).map_err(Fallo::Invalido)?;
    let clave = clave.trim().to_owned();
    if clave.is_empty() || clave.len() > 300 || !clave.bytes().all(|b| (0x21..0x7f).contains(&b)) {
        return Err(Fallo::Invalido("Escribe la clave del catálogo, sin espacios"));
    }
    let ruta = archivo_clave(c, p.empresa).map_err(Fallo::Interno)?;
    let (a, b) = (dir.clone(), clave.clone());
    tokio::task::spawn_blocking(move || traer(&a, &b)).await.map_err(|x| Fallo::Interno(x.to_string()))?.map_err(Fallo::Dicho)?;
    guardar_clave(&ruta, &clave).map_err(|x| Fallo::Interno(x.to_string()))?;
    catalogo::conectar(base, p, &dir).await?;
    actualizar(base, c, p.empresa).await.map_err(Fallo::Dicho).map(|_| ())
}

pub(crate) async fn leer_ahora(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    solo_dueno(&yo)?;
    actualizar(&e.0.base, &e.0.carpetas, yo.persona.empresa).await.map_err(Fallo::Dicho)?;
    ver(State(e), yo).await
}

pub(crate) async fn desconectar(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    solo_dueno(&yo)?;
    if !catalogo::desconectar(&e.0.base, &yo.persona).await? {
        return Err(Fallo::NoExiste);
    }
    if let Ok(r) = archivo_clave(&e.0.carpetas, yo.persona.empresa) {
        // La clave no debe quedar si ya no se usa.
        match std::fs::remove_file(r) {
            Err(x) if x.kind() != std::io::ErrorKind::NotFound => return Err(Fallo::Interno(x.to_string())),
            _ => {}
        }
    }
    ver(State(e), yo).await
}

/// Solo se entrega lo que de verdad es una imagen.
fn tipo_de_imagen(b: &[u8]) -> Option<&'static str> {
    match b {
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

/// La foto se trae una vez y queda en esta PC: el catálogo puede estar en un equipo lento o apagado.
pub(crate) async fn foto(State(e): State<Estado>, yo: Yo, Path((id, n)): Path<(i64, i32)>) -> Result<Response, Fallo> {
    if n != catalogo::TARJETA && !(0..100).contains(&n) {
        return Err(Fallo::NoExiste);
    }
    let turno = e.0.fotos.acquire().await.map_err(|x| Fallo::Interno(x.to_string()))?;
    let b = traer_foto(&e.0.base, &e.0.carpetas, yo.persona.empresa, id, n, 480).await.map_err(|_| Fallo::NoExiste)?;
    drop(turno);
    let t = tipo_de_imagen(&b).ok_or(Fallo::NoExiste)?;
    Ok(entregar(t, b))
}

/// La foto `n` de un vehículo, de unos `lado` puntos. De esta PC si ya está.
pub async fn traer_foto(base: &PgPool, c: &Carpetas, empresa: i64, id: i64, n: i32, lado: u32) -> Result<Vec<u8>, String> {
    let (dir, ruta) = catalogo::foto(base, empresa, id, n).await.map_err(|e| e.to_string())?.ok_or("No tiene esa foto")?;
    let url = format!("{dir}{ruta}{}lado={lado}", if ruta.contains('?') { '&' } else { '?' });
    // La foto con precio no se guarda: vale solo mientras el catálogo la sirva, y pedirla es comprobarlo.
    let guardada = c.archivos.as_ref().filter(|_| n != catalogo::TARJETA).map(|c| c.join("catalogo").join(huella(&url)));
    if let Some(b) = guardada.as_ref().and_then(|g| std::fs::read(g).ok())
        && tipo_de_imagen(&b).is_some()
    {
        return Ok(b);
    }
    // La clave no se manda: las fotos de un catálogo son públicas por su dirección.
    let r = tokio::task::spawn_blocking(move || red::leer(&url, None, FOTO)).await.map_err(|x| x.to_string())?;
    let b = r.ok().filter(|r| r.codigo == 200).map(|r| r.cuerpo).ok_or("No se pudo traer la foto")?;
    if tipo_de_imagen(&b).is_none() {
        return Err("Eso no es una foto".into());
    }
    if let Some(g) = guardada {
        let guardar = || {
            std::fs::create_dir_all(g.parent().unwrap_or(&g))?;
            let parcial = g.with_extension(acceso::identificador().map_err(std::io::Error::other)?);
            std::fs::write(&parcial, &b)?;
            std::fs::rename(parcial, &g)
        };
        // Si no se puede guardar, igual se ve.
        if let Err(x) = guardar() {
            eprintln!("catálogo: no se pudo guardar una foto: {x}");
        }
    }
    Ok(b)
}

/// La foto con precio tal como la sirve ahora el catálogo. Si ya no vale (cambió el precio, la foto o el estado), se
/// vuelve a leer el catálogo por si ya hay otra; si tampoco, nada, y va la foto normal.
pub async fn foto_con_precio(base: &PgPool, c: &Carpetas, empresa: i64, id: i64) -> Option<Archivo> {
    if let Ok(a) = foto_para_enviar(base, c, empresa, id, catalogo::TARJETA).await {
        return Some(a);
    }
    if let Err(m) = actualizar(base, c, empresa).await {
        eprintln!("foto con precio: no se pudo volver a leer el catálogo: {m}");
        return None;
    }
    foto_para_enviar(base, c, empresa, id, catalogo::TARJETA).await.ok()
}

/// La primera foto, lista para la cola de salida.
pub async fn foto_para_enviar(base: &PgPool, c: &Carpetas, empresa: i64, id: i64, n: i32) -> Result<Archivo, String> {
    let b = traer_foto(base, c, empresa, id, n, 1200).await?;
    let medida = pdf::medida(&b).ok_or("WhatsApp necesita la foto en JPEG")?;
    let carpeta = c.archivos.as_ref().ok_or("Falta la carpeta de archivos")?;
    let (ruta, sha256) = pdf::guardar(carpeta, &b).map_err(|e| e.to_string())?;
    let medida = Some((medida.0 as i32, medida.1 as i32));
    Ok(Archivo { ruta, mime: "image/jpeg", nombre: "foto.jpg".into(), bytes: b.len() as i64, sha256, medida })
}

/// El catálogo general, para verlo antes de mandarlo.
pub(crate) async fn en_pdf(State(e): State<Estado>, yo: Yo) -> Result<Response, Fallo> {
    let a = pdf::general(&e.0.base, &e.0.carpetas, yo.persona.empresa).await.map_err(Fallo::Dicho)?;
    let carpeta = e.0.carpetas.archivos.as_ref().ok_or(Fallo::NoExiste)?;
    let b = std::fs::read(carpeta.join(&a.ruta)).map_err(|x| Fallo::Interno(x.to_string()))?;
    let nombre = format!("attachment; filename=\"{}\"", a.nombre);
    let cabeceras = [
        (header::CONTENT_TYPE, HeaderValue::from_static("application/pdf")),
        (header::CONTENT_DISPOSITION, HeaderValue::from_str(&nombre).unwrap_or(HeaderValue::from_static("attachment"))),
    ];
    Ok((cabeceras, b).into_response())
}

fn entregar(tipo: &'static str, b: Vec<u8>) -> Response {
    let cabeceras = [
        (header::CONTENT_TYPE, HeaderValue::from_static(tipo)),
        (header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=86400")),
    ];
    (cabeceras, b).into_response()
}

// ───────────── Qué vehículo le interesa al cliente ─────────────

/// Palabras que llevan muchos nombres y no dicen cuál es.
const COMUNES: [&str; 33] = [
    "4x4", "4x2", "4wd",
    "doble", "cabina", "simple", "full", "sport", "family", "plus", "automatico", "automatica", "manual", "diesel", "gasolina", "motor",
    "moto", "auto", "carro", "camioneta", "jeep", "sedan", "suv", "vehiculo", "van", "max", "one", "new", "con", "del", "los", "las", "para",
];

fn palabras(normal: &str) -> impl Iterator<Item = &str> {
    normal.split(|c: char| !c.is_ascii_alphanumeric()).filter(|p| !p.is_empty())
}

/// Cómo suena: «chebrolet», «Jiundai» o lo que se oyó en un audio dan lo mismo que el nombre bien escrito.
fn suena(p: &str) -> String {
    let mut s = String::with_capacity(p.len());
    let v: Vec<char> = p.chars().collect();
    let mut i = 0;
    while i < v.len() {
        let sigue = v.get(i + 1).copied().unwrap_or(' ');
        let suave = matches!(sigue, 'e' | 'i' | 'y');
        let (c, n) = match v[i] {
            'h' => (' ', 1),
            'j' if i == 0 && matches!(sigue, 'i' | 'y') => (' ', 1),
            'q' if sigue == 'u' => ('k', 2),
            'c' if sigue == 'h' => ('x', 2),
            'c' if suave => ('s', 1),
            'c' | 'q' => ('k', 1),
            'l' if sigue == 'l' => ('i', 2),
            'g' if suave => ('j', 1),
            'x' | 'z' => ('s', 1),
            // «Croun», «tuingo»: ahí la «w» suena a «u».
            'w' if i > 0 && (matches!(v[i - 1], 't' | 'd' | 'k' | 'g') || !matches!(sigue, 'a' | 'e' | 'i' | 'o' | 'u')) => ('u', 1),
            'v' | 'w' => ('b', 1),
            'y' => ('i', 1),
            c => (c, 1),
        };
        if c != ' ' && !s.ends_with(c) {
            s.push(c);
        }
        i += n;
    }
    s
}

/// Las palabras de un texto, y cómo suenan las que podrían ser un nombre mal escrito. Se prepara una vez para todos los vehículos.
struct Dice<'a> {
    palabras: HashSet<&'a str>,
    suenan: Vec<(usize, String)>,
}

impl<'a> Dice<'a> {
    fn nuevo(palabras: HashSet<&'a str>) -> Self {
        let suenan = palabras.iter().filter(|t| t.len() >= 3 && !CORRIENTES.contains(t)).map(|t| (t.len(), suena(t))).collect();
        Self { palabras, suenan }
    }

    /// Dice esa palabra, aunque sea mal escrita. Las cortas tienen que sonar igual: «quia» es «kia», «vio» no es «rio».
    fn dice(&self, p: &str, nombre: &str) -> bool {
        self.palabras.contains(p)
            || (p.len() >= 3
                && !p.contains(|c: char| c.is_ascii_digit())
                // «Haz» suena como «ASX» y «test» como nada que se venda: lo que es castellano corriente no se toma por un modelo.
                && self.suenan.iter().any(|(largo, t)| largo.abs_diff(p.len()) <= 2 && (t == nombre || (p.len() >= 8 && a_una_letra(t, nombre)) || (p.len() >= 7 && t.len() >= 6 && t.len() + 1 == nombre.len() && nombre.starts_with(t.as_str())))))
    }
}

/// Las palabras propias del nombre de un vehículo y cómo suenan.
type Nombre = Arc<Vec<(String, String)>>;

fn del_nombre(nombre: &str) -> Nombre {
    static LISTOS: LazyLock<Mutex<HashMap<String, Nombre>>> = LazyLock::new(Mutex::default);
    let mut m = LISTOS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(v) = m.get(nombre) {
        return v.clone();
    }
    if m.len() >= 2000 {
        m.clear();
    }
    let normal = normalizar(nombre);
    let sueltas: Vec<&str> = palabras(&normal).map(|p| if p == "vw" { "volkswagen" } else { p }).collect();
    // «D-Max» también se dice «dmax», y el Lada 21214 nadie lo llama por su número.
    let juntas = sueltas.windows(2).filter(|w| w[0].len() == 1).map(<[&str]>::concat);
    let apodo = sueltas.iter().any(|p| matches!(*p, "2121" | "21213" | "21214")).then(|| "niva".to_owned());
    let mut v: Vec<(String, String)> =
        sueltas.iter().filter(|p| !COMUNES.contains(p)).map(|p| (*p).to_owned()).chain(juntas).chain(apodo).map(|p| (suena(&p), p)).map(|(s, p)| (p, s)).collect();
    v.sort();
    v.dedup();
    let v = Arc::new(v);
    m.insert(nombre.to_owned(), v.clone());
    v
}

/// Los disponibles que llevan esa marca o ese modelo en el nombre: «Jeep» es la Jeep Patriot; «Fiat», el Mille y el Fiorino. Es lo último que se mira antes de decir «no tengo».
pub fn del_patio<'a>(modelo: &str, v: &'a [Vehiculo]) -> Vec<&'a Vehiculo> {
    let pide = normalizar(modelo);
    let pide: Vec<&str> = palabras(&pide).collect();
    v.iter()
        .filter(|x| {
            let nombre = normalizar(&x.nombre);
            let suyas: Vec<&str> = palabras(&nombre).map(|p| if p == "vw" { "volkswagen" } else { p }).collect();
            x.estado == "disponible" && !pide.is_empty() && pide.iter().all(|p| suyas.contains(p))
        })
        .collect()
}

/// Iguales salvo una letra cambiada, de más o de menos.
fn a_una_letra(a: &str, b: &str) -> bool {
    let (a, b) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let igual = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    match b.len() - a.len() {
        0 => a.as_bytes().get(igual + 1..) == b.as_bytes().get(igual + 1..),
        1 => a[igual..] == b[igual + 1..],
        _ => false,
    }
}

/// Cuántas palabras del nombre dice el texto. Una cifra sola no basta: «2008» puede ser el año.
fn parecido(texto: &Dice, v: &Vehiculo) -> usize {
    let nombre = del_nombre(&v.nombre);
    let dichas: Vec<&str> = nombre.iter().filter(|(p, son)| texto.dice(p, son)).map(|x| x.0.as_str()).collect();
    // «El C3», «la Z1»: una letra y una cifra también es un modelo. «V6» y «V8» son motores.
    let corto = |p: &str| matches!(p.as_bytes(), [l, n] if l.is_ascii_alphabetic() && *l != b'v' && n.is_ascii_digit());
    // «El 21043»: cinco cifras seguidas no son un año ni un precio de los que hay aquí.
    // «Hay 306», «algún 206»: tampoco lo es una de tres que no sea redonda. «220» o «300» sí podrían ser plata.
    let numero = |p: &str| (p.len() == 5 || p.len() == 3 && !p.ends_with('0')) && p.bytes().all(|b| b.is_ascii_digit());
    if !dichas.iter().any(|p| corto(p) || numero(p) || (p.len() >= 3 && p.contains(|c: char| c.is_ascii_alphabetic()))) {
        return 0;
    }
    let anio = v.anio.is_some_and(|a| texto.palabras.contains(a.to_string().as_str()));
    dichas.len() + usize::from(anio)
}

const CUANTOS: usize = 3;

/// «Corsas», «corsita», «un cosita» (así escribe el dictado del teléfono): el nombre como está en el catálogo. Lo demás, igual.
fn como_se_llaman(normal: &str, v: &[Vehiculo]) -> String {
    let normal = modelos::dictado(normal);
    // El Mille es un Uno: así lo pide todo el mundo.
    let hay = |n: &str| v.iter().any(|x| del_nombre(&x.nombre).iter().any(|(p, _)| p == n));
    let normal = if normal.contains("fiat uno") && hay("mille") && !hay("uno") { std::borrow::Cow::Owned(normal.replace("fiat uno", "fiat mille")) } else { normal };
    // «La placa del jeep»: con un solo Jeep en el patio, habla de ese. «Busco un jeep» sigue siendo el tipo.
    let normal = match v.iter().filter(|x| x.estado == "disponible" && normalizar(&x.nombre).starts_with("jeep ")).collect::<Vec<_>>()[..] {
        [uno] if [" el jeep ", " la jeep ", " del jeep ", " al jeep ", " ese jeep "].iter().any(|x| format!(" {} ", palabras(&normal).collect::<Vec<_>>().join(" ")).contains(x)) => {
            std::borrow::Cow::Owned(normal.replacen("jeep", &normalizar(&uno.nombre), 1))
        }
        _ => normal,
    };
    let dudosa = |p: &str| p.len() >= 5 && (p.ends_with('s') || p.ends_with("ito") || p.ends_with("ita")) && !COMUNES.contains(&p) && !CORRIENTES.contains(&p);
    if !palabras(&normal).any(dudosa) {
        return normal.into_owned();
    }
    // «Un ladita»: la marca también se dice en chiquito.
    let es_nombre = |p: &str| v.iter().any(|x| del_nombre(&x.nombre).iter().any(|(n, _)| n == p) || normalizar(&x.nombre).split_whitespace().next() == Some(p));
    let mut s = String::with_capacity(normal.len());
    for (i, p) in normal.split_inclusive(|c: char| !c.is_ascii_alphanumeric()).enumerate() {
        let _ = i;
        let solo = p.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
        let entero = (dudosa(solo) && !es_nombre(solo))
            .then(|| raices(solo).into_iter().find(|r| r.len() >= 3 && !COMUNES.contains(&r.as_str()) && !CORRIENTES.contains(&r.as_str()) && !modelos::es_corriente(r) && es_nombre(r)))
            .flatten();
        match entero {
            Some(r) => s.push_str(&format!("{r}{}", &p[solo.len()..])),
            None => s.push_str(p),
        }
    }
    s
}

/// Palabras de todos los días que, dichas por cómo suenan, se confundirían con un modelo.
const CORRIENTES: [&str; 64] = [
    "haz", "has", "hay", "hace", "hacer", "asi", "ahi", "aqui", "alla", "aca", "ese", "esa", "eso", "esta", "este", "esto", "que", "quien",
    "como", "cual", "cuanto", "cuando", "donde", "pero", "mas", "muy", "soy", "son", "ser", "sea", "dia", "dias", "ver", "vez", "voy", "vas",
    "hoy", "ayer", "bien", "buen", "buena", "buenas", "hola", "holi", "test", "prueba", "pruebas", "tiene", "tengo", "quiero", "puede",
    "mira", "vale", "okey", "gracias", "favor", "amigo", "pana", "yo", "usted", "ud", "mi", "tu", "algo",
];

/// De lo que dijo, solo la marca encaja con ese: «Suzuki Vitara», con un Suzuki Forsa en el patio.
pub fn solo_por_la_marca(textos: &[&str], v: &Vehiculo, todos: &[Vehiculo]) -> bool {
    let marca = normalizar(&v.nombre).split_whitespace().next().map(str::to_owned).unwrap_or_default();
    let encajan: Vec<String> = textos
        .iter()
        .flat_map(|t| {
            let normal = como_se_llaman(&normalizar(t), todos);
            let sueltas: Vec<&str> = palabras(&normal).collect();
            let juntas: Vec<String> = sueltas.windows(2).map(<[&str]>::concat).collect();
            let dice = Dice::nuevo(sueltas.iter().copied().chain(juntas.iter().map(String::as_str)).collect());
            del_nombre(&v.nombre).iter().filter(|(p, son)| dice.dice(p, son)).map(|x| x.0.clone()).collect::<Vec<_>>()
        })
        .collect();
    !encajan.is_empty() && encajan.iter().all(|p| *p == marca)
}

/// Hasta tres: los que se nombraron en el mensaje más reciente que nombre alguno o, si no, los que entran en su presupuesto.
/// `textos` va del más nuevo al más viejo.
pub fn que_le_interesa<'a>(textos: &[&str], dinero: Option<Presupuesto>, v: &'a [Vehiculo]) -> Vec<(&'a Vehiculo, &'static str)> {
    for t in textos {
        let normal = como_se_llaman(&normalizar(t), v);
        // En un audio, un nombre puede salir partido: «y lux» es «Hilux».
        let sueltas: Vec<&str> = palabras(&normal).collect();
        let juntas: Vec<String> = sueltas.windows(2).map(<[&str]>::concat).collect();
        let dice = Dice::nuevo(sueltas.iter().copied().chain(juntas.iter().map(String::as_str)).collect());
        let mejor = v.iter().map(|v| parecido(&dice, v)).max().unwrap_or(0);
        // «Fotos del logan y del kia rio»: cada parte nombra el suyo. Solo cuentan las partes con un único candidato.
        if mejor > 0 {
            let partes: Vec<&str> = normal.split([',', ';']).flat_map(|p| p.split(" y ")).flat_map(|p| p.split(" o ")).collect();
            if partes.len() > 1 {
                let mut uno_por_parte: Vec<&Vehiculo> = vec![];
                for p in &partes {
                    let s: Vec<&str> = palabras(p).collect();
                    let j: Vec<String> = s.windows(2).map(<[&str]>::concat).collect();
                    let d = Dice::nuevo(s.iter().copied().chain(j.iter().map(String::as_str)).collect());
                    let m = v.iter().map(|v| parecido(&d, v)).max().unwrap_or(0);
                    // «El megane y el corsa azul»: el color, dicho ahí mismo, también dice cuál.
                    let cuales = por_senas(&[*p], v.iter().filter(|v| m > 0 && parecido(&d, v) == m).collect());
                    if let [x] = cuales[..]
                        && !uno_por_parte.iter().any(|y| y.id == x.id)
                    {
                        uno_por_parte.push(x);
                    }
                }
                if uno_por_parte.len() > 1 {
                    return uno_por_parte.into_iter().take(CUANTOS).map(|v| (v, "nombrado")).collect();
                }
            }
            let mut iguales: Vec<&Vehiculo> = v.iter().filter(|v| parecido(&dice, v) == mejor).collect();
            // «El corsa azul», que ya se vendió, con el gris a la venta: habla de ese, no del que queda. A quien quería separar el azul se le apartaba el gris
            // (simulacro del 24-dic).
            if let [ese] = por_senas(&[*t], iguales.clone())[..] {
                return vec![(ese, "nombrado")];
            }
            // «El Sail», con uno vendido y otro a la venta: habla del que se puede comprar.
            if iguales.iter().any(|v| v.estado == "disponible") {
                iguales.retain(|v| v.estado == "disponible");
            }
            // «El corsa azul», «el corsa de 3.690»: entre dos que se llaman igual, el color o el precio dice cuál. Cada camino lo miraba por su lado y el de la
            // reserva preguntaba «¿para cuál es?» a quien ya lo había dicho (simulacro del 24-dic).
            let mut iguales = por_senas(&[*t], iguales);
            iguales.truncate(CUANTOS);
            // Un solo nombre que encaja igual de bien en varios («el kia»): no se sabe cuál, se le pregunta.
            let por = if iguales.len() > 1 { "dudoso" } else { "nombrado" };
            return iguales.into_iter().map(|v| (v, por)).collect();
        }
    }
    let Some(d) = dinero else { return vec![] };
    let (min, max) = (d.min.unwrap_or(0) as i64, d.max.map_or(i64::MAX, |m| i64::from(m) * 11 / 10));
    let meta = i64::from(d.max.or(d.min).unwrap_or(0));
    // Por defecto, carros (dueño, 21-dic): las motos solo si las pide.
    let motos = textos.iter().any(|t| palabras(&normalizar(t)).any(|p| p.starts_with("moto")));
    let mut entran: Vec<_> =
        v.iter().filter(|v| v.estado == "disponible" && v.moto == motos && v.precio.is_some_and(|p| (min..=max).contains(&p))).collect();
    entran.sort_by_key(|v| (v.precio.unwrap_or(0) - meta).abs());
    entran.into_iter().take(CUANTOS).map(|v| (v, "presupuesto")).collect()
}

/// Cómo nombrar lo que miraba un cliente («el Suzuki Forsa 1989»), solo si todavía se le puede vender. `textos` va del más nuevo al más viejo.
pub fn el_suyo(textos: &[&str], v: &[Vehiculo]) -> Option<String> {
    que_le_interesa(textos, None, v).into_iter().map(|x| x.0).find(|x| x.estado == "disponible").map(hablado)
}

pub fn miles(n: i64) -> String {
    let t = n.to_string();
    let mut s = String::new();
    for (i, c) in t.chars().enumerate() {
        if i > 0 && (t.len() - i).is_multiple_of(3) {
            s.push('.');
        }
        s.push(c);
    }
    s
}

/// Nombre y año: para nombrarlo en una frase.
pub fn corto(v: &Vehiculo) -> String {
    let anio = v.anio.map(|a| a.to_string()).filter(|a| !v.nombre.contains(a.as_str()));
    [Some(v.nombre.clone()), anio].into_iter().flatten().collect::<Vec<_>>().join(" ")
}

/// Como lo diría una persona: «el Chevrolet Corsa 2002», no «Chevrolet Corsa 5P A/C 1.4L». Las motos, «la moto Haojue DR160».
pub fn hablado(v: &Vehiculo) -> String {
    // Desde la primera palabra que ya no es nombre (puertas, cilindraje, equipamiento) empieza la ficha técnica.
    let tecnica = |p: &str| {
        let n = p.to_uppercase();
        matches!(n.as_str(), "A/C" | "AC" | "FULL" | "SD" | "STD" | "TM" | "TA" | "HB" | "FUEL" | "INJECTION" | "DOBLE" | "CABINA" | "4X2" | "4X4")
            || (n.contains('.') && n.chars().any(|c| c.is_ascii_digit()))
            || (n.len() <= 3 && n.ends_with(['P', 'L', 'V']) && n.starts_with(|c: char| c.is_ascii_digit()))
    };
    let nombre: Vec<&str> = v.nombre.split_whitespace().take(4).take_while(|p| !tecnica(p)).collect();
    let nombre = if nombre.is_empty() { v.nombre.clone() } else { nombre.join(" ") };
    let anio = v.anio.map(|a| a.to_string()).filter(|a| !nombre.contains(a.as_str()));
    let dicho = [Some(nombre), anio].into_iter().flatten().collect::<Vec<_>>().join(" ");
    if v.moto { format!("la moto {dicho}") } else { format!("el {dicho}") }
}

/// Cómo nombrarlo para que no se confunda con `otros`: nombre y año; si otro se llama igual, también el color, y si
/// tampoco basta, el precio.
pub fn distinto(v: &Vehiculo, otros: &[&Vehiculo]) -> String {
    let c = corto(v);
    let iguales: Vec<&&Vehiculo> = otros.iter().filter(|x| x.id != v.id && corto(x) == c).collect();
    if iguales.is_empty() {
        return c;
    }
    match v.color.as_deref() {
        Some(color) if iguales.iter().all(|x| x.color.as_deref().map(str::to_lowercase) != Some(color.to_lowercase())) => {
            format!("{c} {}", color.to_lowercase())
        }
        _ => linea(v),
    }
}

/// Las cifras de un texto normalizado, desde 500: «el de 3.690», «está en 3900».
pub fn cifras(t: &str) -> Vec<i64> {
    t.split_whitespace().filter_map(|p| p.trim_matches(|c: char| !c.is_ascii_digit()).replace(['.', ','], "").parse().ok()).filter(|n| *n >= 500).collect()
}

/// «El corsa plomo», «el corsa de 3.690»: entre varios que se llaman igual, el color o el precio dice cuál, si solo uno es así.
pub fn por_senas<'a>(textos: &[&str], v: Vec<&'a Vehiculo>) -> Vec<&'a Vehiculo> {
    let dice: Vec<String> = textos.iter().map(|t| normalizar(t)).collect();
    let solo = |es: &dyn Fn(&Vehiculo) -> bool| {
        let suyo: Vec<&Vehiculo> = v.iter().copied().filter(|x| es(x)).collect();
        (suyo.len() == 1).then_some(suyo)
    };
    // «El verde y el blanco», entre tres del mismo nombre: esos dos.
    let algunos = |es: &dyn Fn(&Vehiculo) -> bool| {
        let suyos: Vec<&Vehiculo> = v.iter().copied().filter(|x| es(x)).collect();
        (!suyos.is_empty() && suyos.len() < v.len()).then_some(suyos)
    };
    let color = algunos(&|x| x.color.as_deref().is_some_and(|c| dice.iter().any(|t| de_color(t, c))));
    color.or_else(|| solo(&|x| x.precio.is_some_and(|p| dice.iter().any(|t| cifras(t).contains(&p))))).unwrap_or(v)
}

/// Lo mismo, cuando se nombran varios modelos: «el megane o el corsa azul» son dos carros, aunque haya otro Corsa.
pub fn cada_uno<'a>(textos: &[&str], v: Vec<&'a Vehiculo>) -> Vec<&'a Vehiculo> {
    let mut van: Vec<&Vehiculo> = vec![];
    for x in &v {
        let iguales: Vec<&Vehiculo> = v.iter().copied().filter(|y| corto(y) == corto(x)).collect();
        for y in if iguales.len() > 1 { por_senas(textos, iguales) } else { iguales } {
            if !van.iter().any(|z| z.id == y.id) {
                van.push(y);
            }
        }
    }
    van
}

/// Lo que lo distingue de `otros` que se llaman igual: su color o, si es el mismo, lo que cuesta.
pub fn sena(v: &Vehiculo, otros: &[&Vehiculo]) -> Option<String> {
    let demas = || otros.iter().filter(|x| x.id != v.id);
    let color = v.color.as_deref().map(str::to_lowercase).filter(|c| demas().all(|x| x.color.as_deref().is_none_or(|y| !de_color(&normalizar(c), y))));
    color.or_else(|| v.precio.filter(|p| demas().all(|x| x.precio != Some(*p))).map(|p| format!("de {}", miles(p))))
}

/// Cómo nombrarlo sin que se confunda con otro que todavía está: «el Corsa azul» si queda uno gris; si no, «el Chevrolet Corsa 2002».
pub fn sin_confundir(v: &Vehiculo, todos: &[Vehiculo]) -> String {
    let suyo = hablado(v);
    let iguales: Vec<&Vehiculo> = todos.iter().filter(|x| x.id != v.id && x.estado == "disponible" && hablado(x) == suyo).collect();
    if iguales.is_empty() { suyo } else { conversado(v, &iguales) }
}

/// Un nombre corto que, leído otra vez, solo sirve para ese: «Corsa azul». Con el nombre completo, «A/C» se leía como que preguntaba por el aire (24-dic).
pub fn para_leer(v: &Vehiculo, todos: &[Vehiculo]) -> String {
    let otros: Vec<&Vehiculo> = todos.iter().filter(|x| x.estado == "disponible" || x.id == v.id).collect();
    let conversado = conversado(v, &otros);
    let conversado = conversado.trim_start_matches("el ").trim_start_matches("la ").to_owned();
    let hablado = hablado(v).trim_start_matches("el ").trim_start_matches("la ").to_owned();
    let con_sena = sena(v, &otros).map(|s| format!("{hablado} {s}"));
    [Some(conversado), Some(hablado), con_sena].into_iter().flatten().find(|n| matches!(que_le_interesa(&[n.as_str()], None, todos)[..], [(x, _)] if x.id == v.id)).unwrap_or_else(|| linea(v))
}

/// Como se le dice conversando: «el Corsa azul», «el Megane», «el Peugeot 206». El color, solo si hay otro igual.
pub fn conversado(v: &Vehiculo, otros: &[&Vehiculo]) -> String {
    let p: Vec<&str> = v.nombre.split_whitespace().collect();
    let modelo = |v: &Vehiculo| {
        let p: Vec<&str> = v.nombre.split_whitespace().collect();
        // «Peugeot Berlina 206», «Lada 21043»: el número solo no dice nada.
        p.iter().skip(1).find(|x| x.chars().count() > 2 && x.chars().all(char::is_alphabetic)).map_or_else(|| p.iter().take(2).copied().collect::<Vec<_>>().join(" "), |x| (*x).to_owned())
    };
    if p.len() < 2 || v.moto {
        return hablado(v);
    }
    let m = modelo(v);
    let color = v.color.as_deref().filter(|_| otros.iter().any(|x| x.id != v.id && modelo(x) == m)).map(|c| format!(" {}", c.to_lowercase())).unwrap_or_default();
    format!("el {m}{color}")
}

/// El texto (normalizado) nombra el color `color` del catálogo. «Plomo», «gris» y «plata» son el mismo.
pub fn de_color(texto: &str, color: &str) -> bool {
    let grupo = |p: &str| match p {
        "plomo" | "ploma" | "gris" | "plata" | "plateado" | "plateada" | "plomito" | "plomita" => "gris".to_owned(),
        "negro" | "negra" | "negrito" | "negrita" => "negro".to_owned(),
        "blanco" | "blanca" | "blanquito" | "blanquita" => "blanco".to_owned(),
        "rojo" | "roja" | "rojito" | "rojita" => "rojo".to_owned(),
        "azul" | "azulito" | "azulita" => "azul".to_owned(),
        p => p.to_owned(),
    };
    let suyo: Vec<String> = normalizar(color).split_whitespace().map(grupo).collect();
    // «El corsa gris?», «el gris, tiene aire»: el signo va pegado a la palabra.
    let palabras: Vec<&str> = texto.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect();
    // «Le llevo la plata completa» es dinero: se le mandaban seis carros plateados (decimoquinta tanda, 25-dic).
    let dinero = |i: usize| {
        // «No vino nadie» tampoco es el color vino.
        palabras[i] == "vino" && i > 0 && matches!(palabras[i - 1], "no" | "ya" | "si" | "el" | "ella" | "se" | "nadie" | "quien" | "cuando" | "mi")
            || palabras[i] == "plata" && i > 0 && matches!(palabras[i - 1], "la" | "mi" | "su" | "esa" | "tengo" | "tenga" | "tiene" | "con" | "sin" | "mas" | "menos" | "poca" | "mucha" | "harta" | "llevo" | "traigo" | "falta" | "de" | "junto" | "junte" | "hay")
    };
    let dice: Vec<String> = (0..palabras.len()).filter(|i| !dinero(*i)).map(|i| grupo(palabras[i])).collect();
    // «El celeste» es el «Celeste Perlado»: el primer color es el que se dice (octava tanda del simulacro, 25-dic).
    suyo.first().is_some_and(|c| dice.contains(c))
}

/// Nombre, año y precio.
pub fn linea(v: &Vehiculo) -> String {
    let nombre = corto(v);
    match v.precio {
        Some(p) => format!("{nombre} · ${}", miles(p)),
        None => nombre,
    }
}

/// «189.000 km», si consta.
pub fn kilometros(v: &Vehiculo) -> Option<String> {
    v.kilometraje.as_ref().map(|k| match k.parse::<i64>() {
        Ok(n) => format!("{} km", miles(n)),
        Err(_) => k.clone(),
    })
}

/// Kilometraje, transmisión, combustible y color, si constan.
pub fn datos(v: &Vehiculo) -> String {
    let km = kilometros(v);
    // Si el catálogo se contradice, no se afirma.
    let caja = v.transmision.clone().filter(|_| !caja_dudosa(v));
    [&km, &caja, &v.combustible, &v.color].into_iter().flatten().map(String::as_str).collect::<Vec<_>>().join(" · ")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Ofrecer {
    si: bool,
}

/// Dijo en un chat que se vendió y no era ese, o al revés: se corrige con un toque.
pub(crate) async fn ofrecer(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>, Json(d): Json<Ofrecer>) -> Result<Json<Value>, Fallo> {
    if yo.persona.rol != Rol::Dueno || !catalogo::dicho_vendido(&e.0.base, yo.persona.empresa, id, !d.si).await? {
        return Err(Fallo::NoExiste);
    }
    Ok(Json(json!({ "ok": true })))
}

/// Lo que el catálogo dice de dos formas distintas: (qué, explicación). Un cliente real supo antes que nosotros que era automático (22-dic).
pub fn contradicciones(v: &Vehiculo) -> Vec<(&'static str, String)> {
    let p: Vec<String> = v.nombre.split_whitespace().map(|x| normalizar(x).to_uppercase()).collect();
    let hay = |m: &[&str]| p.iter().any(|x| m.contains(&x.as_str()));
    let auto = hay(&["T/A", "TA", "A/T", "AT", "AUT", "AUT.", "AUTOMATICO", "AUTOMATICA"]);
    let manual = hay(&["T/M", "TM", "M/T", "MT", "MANUAL"]);
    let mut r = vec![];
    let caja = v.transmision.as_deref().map(normalizar).unwrap_or_default();
    if auto && !manual && caja.starts_with("man") {
        r.push(("caja", "el nombre dice automática y la ficha, manual".to_owned()));
    }
    if manual && !auto && caja.starts_with("autom") {
        r.push(("caja", "el nombre dice manual y la ficha, automática".to_owned()));
    }
    if hay(&["4X4"]) && hay(&["4X2"]) {
        r.push(("traccion", "el nombre dice 4x4 y 4x2".to_owned()));
    }
    let otro = p.iter().filter_map(|x| x.parse::<i32>().ok()).find(|a| (1950..=2035).contains(a) && Some(*a) != v.anio);
    if let (Some(a), Some(suyo)) = (otro, v.anio) {
        r.push(("anio", format!("el nombre dice {a} y la ficha, {suyo}")));
    }
    if let Some((modelo, salio)) = no_existia(v) {
        let modelo = modelo[..1].to_uppercase() + &modelo[1..];
        r.push(("modelo", format!("ese modelo salió en {salio}, así que un {modelo} {} debe ser otro", v.anio.unwrap_or_default())));
    }
    r
}

/// Desde qué año existen: solo los que se saben con seguridad y se confunden con otro nombre.
const SALIERON: [(&str, i32); 14] = [
    ("amarok", 2010), ("d-max", 2002), ("bt-50", 2006), ("fortuner", 2004), ("captiva", 2006), ("tucson", 2004), ("tiguan", 2007), ("duster", 2009), ("sandero", 2007), ("logan", 2004), ("qashqai", 2006), ("kicks", 2016), ("ecosport", 2003), ("aveo", 2002),
];

/// «Volkswagen Amarok 1987»: ese nombre no puede ser. Era un Amazon, un sedán, y se le ofrecía a quien pedía camionetas (23-dic).
pub fn no_existia(v: &Vehiculo) -> Option<(&'static str, i32)> {
    let (n, anio) = (format!(" {} ", normalizar(&v.nombre)), v.anio?);
    // Un modelo se vende desde el año anterior al suyo.
    SALIERON.iter().find(|(m, salio)| n.contains(&format!(" {m} ")) && anio + 1 < *salio).copied()
}

pub fn caja_dudosa(v: &Vehiculo) -> bool {
    contradicciones(v).iter().any(|x| x.0 == "caja")
}

/// Los que se le pueden ofrecer en lugar de `v`: de un precio parecido o más baratos, nunca bastante más caros (quien
/// miraba uno de $1.000 no busca uno de $9.000). Sin precio para comparar, los de la misma marca.
pub fn similares<'a>(v: &Vehiculo, todos: &'a [Vehiculo]) -> Vec<&'a Vehiculo> {
    let marca = |x: &Vehiculo| normalizar(&x.nombre).split(' ').next().unwrap_or("").to_owned();
    let clase = crate::recomendar::clase(v);
    // Cuánto se aleja, en puntos: el precio, los años y la caja. A quien miraba uno de 2013 no le sirve uno de 1981 que cueste casi lo mismo
    // (un cliente real, 23-dic). Quien miraba un auto puede cambiar a un jeep si se parece en lo demás; quien miraba un jeep quiere otro.
    let lejos = |x: &Vehiculo| {
        let precio = match (v.precio, x.precio) {
            (Some(a), Some(b)) if a > 0 => (a - b).abs() * 100 / a,
            _ => 100,
        };
        let anios = v.anio.zip(x.anio).map_or(30, |(a, b)| i64::from((a - b).abs()) * 3);
        let caja = v.transmision.as_ref().zip(x.transmision.as_ref()).is_some_and(|(a, b)| normalizar(a) != normalizar(b));
        precio + anios + if caja { 10 } else { 0 } + if clase.is_none() && crate::recomendar::clase(x).is_some() { 20 } else { 0 }
    };
    let entra = |x: &Vehiculo| match (v.precio, x.precio) {
        (Some(a), Some(b)) if a > 0 => b <= a * 11 / 10 && b * 2 >= a,
        _ => marca(x) == marca(v),
    };
    // A quien miraba un carro no se le ofrece una moto, ni al revés.
    let libres: Vec<&Vehiculo> = todos.iter().filter(|x| x.estado == "disponible" && x.id != v.id && x.moto == v.moto).collect();
    let de_su_clase = |x: &Vehiculo| clase.is_some() && crate::recomendar::clase(x) == clase && v.precio.zip(x.precio).is_none_or(|(a, b)| b * 10 <= a * 13);
    // Quien miraba una camioneta trabaja con ella: si hay otra, aunque sea más barata, solo esas (un cliente real, 23-dic).
    let solo_esas = matches!(clase, Some("camioneta" | "furgoneta")) && libres.iter().any(|x| de_su_clase(x));
    let mut s: Vec<&Vehiculo> = libres.iter().copied().filter(|x| de_su_clase(x) || (!solo_esas && entra(x))).collect();
    // Motos hay pocas: si ninguna cuesta parecido, igual se le enseñan las que quedan (dueño, 24-dic).
    if s.is_empty() && v.moto {
        s = libres;
    }
    s.sort_by_key(|x| (clase.is_some() && crate::recomendar::clase(x) != clase, lejos(x)));
    s.truncate(CUANTOS);
    s
}

/// Qué decir del que ya no se puede ofrecer: que está reservado, y se le enseña lo que hay. Que se vendió, solo si el dueño lo marcó en ese carro.
pub fn reservado(v: &Vehiculo, todos: &[Vehiculo], frase: &str) -> String {
    let otros = similares(v, todos);
    let vendido = crate::salio::se_dice_vendido(v);
    // Sin opciones parecidas no se anuncian: queda la frase hasta donde las promete.
    if otros.is_empty() {
        return match (v.moto, vendido) {
            (true, true) => "Esa ya se vendió y por ahora no me quedan otras motos. ¿Te gustaría ver los carritos?".into(),
            (true, false) => "Esa ya está reservada y por ahora no me quedan otras motos. ¿Te gustaría ver los carritos?".into(),
            (false, true) => "Ese ya se vendió. ¿Qué otro carrito te gustaría ver?".into(),
            (false, false) => "Ese ya está reservado. ¿Qué otro carrito te gustaría ver?".into(),
        };
    }
    let frase = match frase.trim() {
        f if !vendido => f.to_owned(),
        f if f.contains("está reservado") => f.replace("está reservado", "se vendió"),
        _ => "Ese ya se vendió, pero tengo estos parecidos:".into(),
    };
    // Con una sola no se prometen varias, y a una moto no se le dice «ese».
    let frase = if otros.len() == 1 { frase.replace("otras opciones similares", if v.moto { "esta otra moto" } else { "otra opción similar" }).replace("estos parecidos", if v.moto { "esta otra" } else { "este parecido" }) } else { frase };
    let frase = if v.moto { frase.replace("Ese ya", "Esa ya").replace("está reservado", "está reservada").replace("estos parecidos", "estas otras") } else { frase };
    otros.iter().fold(frase, |s, x| s + "\n• " + &linea(x))
}

/// Lo que se le diría a un cliente: solo lo que está escrito en el catálogo.
pub fn ficha(v: &Vehiculo) -> String {
    let mut s = linea(v);
    let datos = datos(v);
    if !datos.is_empty() {
        s += &format!("\n{datos}");
    }
    // Lo que debe, dicho en el mensaje: el cliente no tiene que abrir el PDF para saberlo.
    if let Some(m) = &v.matricula {
        s += &format!("\n{m}");
    }
    for l in v.detalle.iter().flat_map(|d| d.lines()).map(|l| l.trim().trim_start_matches(['-', '•', '·', '*']).trim()).filter(|l| !l.is_empty()) {
        s += &format!("\n• {l}");
    }
    s
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn v(nombre: &str, anio: i32, precio: i64) -> Vehiculo {
        Vehiculo { nombre: nombre.into(), anio: Some(anio), precio: Some(precio), estado: "disponible".into(), ..Default::default() }
    }

    #[test]
    fn lo_que_paso_en_la_prueba_real_del_dueno() {
        // 21-dic: «Haz las pruebas de órbita» se tomó por el ASX (vendido) y tapó al Crown que había preguntado antes.
        let mut patio = [v("Toyota Crown", 1985, 1000), v("Toyota Corolla 1.8 T/M", 2005, 8490), v("Mitsubishi ASX AC 2.0 5P 4X2 TM", 2013, 13_900)];
        patio.iter_mut().enumerate().for_each(|(i, x)| x.id = i as i64 + 1);
        patio[1].estado = "vendido".into();
        patio[2].estado = "vendido".into();
        let textos = ["Haz las pruebas de órbita", "Soy yo Mario", "Aquí es el test", "¿sigue disponible el Toyota Crown?"];
        let v = que_le_interesa(&textos, None, &patio);
        assert_eq!(v.iter().map(|x| x.0.nombre.as_str()).collect::<Vec<_>>(), ["Toyota Crown"]);
        // Escrito tal cual, el ASX sí se reconoce.
        assert_eq!(que_le_interesa(&["y el asx?"], None, &patio)[0].0.id, 3);
    }

    #[test]
    fn las_opciones_son_de_precio_parecido_o_mas_baratas() {
        let mut patio = [v("Mitsubishi ASX", 2013, 13_900), v("Great Wall Wingle", 2022, 15_900), v("Jeep Patriot", 2010, 9_900), v("Kia Rio", 2015, 13_000), v("Lada 2107", 1995, 2_500), v("Mitsubishi Lancer", 2008, 14_900)];
        patio.iter_mut().enumerate().for_each(|(i, x)| x.id = i as i64 + 1);
        let s: Vec<&str> = similares(&patio[0], &patio).iter().map(|x| x.nombre.as_str()).collect();
        // El Wingle cuesta un 14 % más y el Lada no se parece en nada: no van. El Lancer, apenas un 7 % más, sí. Primero, el que también es jeep.
        assert_eq!(s, ["Jeep Patriot", "Kia Rio", "Mitsubishi Lancer"]);
        // Por un auto de 2013 no se ofrece un clásico del 81 que cuesta casi lo mismo, habiendo otros más parecidos (23-dic).
        let mut patio = [v("Marca Sol", 2013, 7_200), v("Volkswagen Escarabajo", 1981, 6_900), v("Marca Luna", 2005, 5_500), v("Marca Nube", 2010, 7_450), v("Marca Faro", 2008, 4_900)];
        patio.iter_mut().enumerate().for_each(|(i, x)| x.id = i as i64 + 1);
        assert_eq!(similares(&patio[0], &patio).iter().map(|x| x.id).collect::<Vec<_>>(), [4, 5, 3]);
    }

    #[test]
    fn reconoce_el_nombre_mal_escrito_o_mal_oido() {
        let patio = [v("Chevrolet Aveo", 2010, 7000), v("Hyundai Tucson", 2012, 12_000), v("Kia Rio", 2015, 9000), v("Mazda 3", 2011, 8000), v("Mazda 6", 2011, 8500), v("Nissan Sentra", 2012, 7900), v("Toyota Hilux", 2014, 18_000)];
        let que = |t: &str| que_le_interesa(&[t], None, &patio).iter().map(|x| x.0.nombre.as_str()).collect::<Vec<_>>().join(",");
        for (dice, es) in [
            ("el chebrolet abeo", "Chevrolet Aveo"),
            ("el jiundai tucson", "Hyundai Tucson"),
            ("el hiundai", "Hyundai Tucson"),
            ("un chevrole", "Chevrolet Aveo"),
            ("el Mazda tres", "Mazda 3"),
            ("el nisan centra", "Nissan Sentra"),
            ("lo último por el quia rio", "Kia Rio"),
            ("cuántos kilómetros tiene el y lux", "Toyota Hilux"),
            ("tengo tres carros", ""),
            ("lo vio mi hermano en el centro", ""),
            ("voy a comprar mañana", ""),
        ] {
            assert_eq!(que(dice), es, "«{dice}»");
        }
    }

    #[test]
    fn solo_direcciones_seguras() {
        assert_eq!(direccion(" https://catalogo.invalid/ ").unwrap(), "https://catalogo.invalid");
        assert!(direccion("http://127.0.0.1:8080").is_ok() && direccion("http://localhost").is_ok());
        for no in ["", "catalogo.invalid", "http://catalogo.invalid", "http://127.0.0.1.malo.invalid", "https://", "https:///x", "https://a@b", "https://a?x=1", "file:///c"] {
            assert!(direccion(no).is_err(), "{no}");
        }
    }

    #[test]
    fn lee_el_formato_y_salta_lo_que_viene_mal() {
        let j = json!({
            "unidades": [
                { "placa": "TST0001", "precio": 7499.6, "version": "", "kilometraje": "85000", "estado": "disponible", "destacados": "Llantas nuevas",
                  "consulta": { "sri": { "base": { "descripcionMarca": "CHEVROLET", "descripcionModelo": "SPARK GT AC 1.2", "anioAuto": 2015 } } } },
                { "id": "2", "marca": "Kia", "modelo": "Rio", "anio": "2018", "precio": 0, "fotos": ["/f/2.jpg", "//malo.invalid/x.jpg", "https://malo.invalid/x"] },
                { "placa": "TST0003", "precio": 1, "estado": "inventado" },
                { "precio": 1 },
                { "id": "2", "precio": 5 },
            ],
            "fotos": { "TST0001": [{ "url": "/fotos/TST0001/a.jpg" }] },
            "tarjetas": { "TST0001": { "url": "/fotos/TST0001/tarjeta-0123456789ab.jpg", "precio": 7500 }, "2": { "url": "/fotos/2/t.jpg", "precio": 5 } },
        });
        let Leido { lista: l, mal, marca, negocio, .. } = interpretar(j.to_string().as_bytes()).unwrap();
        assert_eq!(negocio, (None, None));
        assert_eq!(marca, None);
        assert_eq!((l.len(), mal), (2, 3));
        assert_eq!((l[0].nombre.as_str(), l[0].anio, l[0].precio), ("Chevrolet Spark GT AC 1.2", Some(2015), Some(7500)));
        assert_eq!(l[0].fotos, ["/fotos/TST0001/a.jpg"]);
        assert_eq!(l[0].tarjeta.as_deref(), Some("/fotos/TST0001/tarjeta-0123456789ab.jpg"), "con el precio de ahora");
        assert_eq!(l[1].tarjeta, None, "sin precio, o con otro, la foto con precio no vale");
        assert_eq!((l[1].nombre.as_str(), l[1].precio, l[1].fotos.len()), ("Kia Rio", None, 1));
        assert!(interpretar(b"<html>").is_err() && interpretar(b"{}").is_err());
    }

    /// Contrato 15: campos nuevos, uno que todavía no existe, uno a medias y el contrato de antes.
    #[test]
    fn lee_lo_nuevo_y_tolera_lo_que_no_conoce() {
        let j = json!({
            "contrato": 15, "algoQueNoExiste": { "a": [1] }, "recienVendidos": ["TST0002"], "minimos": { "TST0001": 3700 },
            "unidades": [
                { "placa": "TST0001", "marca": "Kia", "modelo": "Rio", "precio": 4000, "estado": "disponible", "campoDelFuturo": [{ "x": 1 }], "visita": "cita", "pruebaManejo": false, "soloContado": true,
                  "detalles": [{ "tipo": "golpe", "texto": "rayón en la puerta" }, { "tipo": "holograma", "texto": "sello raro" }, { "tipo": "motor" }, { "texto": "sin tipo" }, 7] },
                { "placa": "TST0002", "marca": "Kia", "modelo": "Rio", "precio": 4000, "estado": "vendido", "vendidoEl": "2026-12-25T21:40:05.000Z", "visita": "quizas", "detalles": "nada", "decirVendido": false },
                { "placa": "TST0003", "marca": "Kia", "modelo": "Rio", "precio": 4000, "estado": "disponible" },
            ],
        });
        let l = interpretar(j.to_string().as_bytes()).unwrap();
        assert_eq!((l.lista.len(), l.mal, l.recientes), (3, 0, Some(vec!["TST0002".to_owned()])));
        let [a, b, c] = &l.lista[..] else { panic!() };
        assert_eq!(a.detalles.as_deref().unwrap(), ["golpe: rayón en la puerta", "otro: sello raro", "otro: sin tipo"]);
        assert_eq!((a.visita.as_deref(), a.prueba_manejo, a.solo_contado, a.minimo), (Some("cita"), Some(false), Some(true), Some(3700)));
        assert_eq!((b.vendido_en, b.visita.as_deref(), b.detalles.as_ref()), (Some(1_798_234_805), None, None));
        assert_eq!((&c.detalles, &c.visita, c.prueba_manejo, c.solo_contado, c.minimo, c.vendido_en), (&None, &None, None, None, None, None), "el contrato de antes");
        assert_eq!(instante("1970"), None);
        assert_eq!(instante("2000-03-01T00:00:00Z"), Some(951_868_800));
        assert!(!visible(a).to_string().contains("3700"), "el mínimo no sale en ninguna pantalla");
        assert_eq!(interpretar(br#"{"unidades":[]}"#).unwrap().recientes, None);
    }

    /// Uno con otro motor que el registrado, y lo que se escribe a mano (23-dic): no llegaba a Órbita.
    #[test]
    fn lo_escrito_a_mano_llega_y_manda_sobre_el_nombre_oficial() {
        let u = |manual: Value, version: &str| {
            let j = json!({ "placa": "TST0009", "precio": 4000, "estado": "disponible", "version": version, "manual": manual,
                "consulta": { "sri": { "base": { "descripcionMarca": "MARCA", "descripcionModelo": "FARO SX 1.4I", "anioAuto": 2005 } } } });
            let v = unidad(&j, None, None, None).unwrap();
            (v.nombre, v.rasgos.unwrap_or_default())
        };
        assert_eq!(u(json!({ "cilindraje": "1.6", "puertas": "5", "traccion": "4X4", "carroceria": "SUV" }), "SX"), ("Marca Faro SX 1.6".into(), "motor 1.6 · 5 puertas · 4x4 · SUV".into()));
        assert_eq!(u(json!({ "cilindraje": "1,4 L" }), "Full"), ("Marca Faro SX 1.4I Full".into(), "motor 1.4".into()), "si es el mismo, el nombre no cambia");
        assert_eq!(u(json!({ "traccion": "Sedán", "puertas": "muchas" }), ""), ("Marca Faro SX 1.4I".into(), String::new()));
        assert_eq!(u(json!({}), ""), ("Marca Faro SX 1.4I".into(), String::new()));
        for (t, moto, es) in [("1600", false, Some("1.6")), ("1.", false, Some("1.0")), ("3.3L", false, Some("3.3")), ("1600 c.c.", false, Some("1.6")), ("162", true, Some("162 cc")), ("0.37", true, Some("370 cc")), ("150cc", true, Some("150 cc")), ("V6", false, None), ("", false, None), ("99", false, None)] {
            assert_eq!(motor_escrito(t, moto).as_deref(), es, "{t}");
        }
    }

    #[test]
    fn reconoce_el_que_nombran_y_no_confunde_el_ano() {
        let c = [v("Chevrolet Spark GT", 2015, 7500), v("Chevrolet Aveo Family", 2012, 6800), v("Peugeot 2008", 2017, 14000), v("Mazda BT-50 Doble Cabina", 2014, 16500)];
        let dijo = |t: &[&str]| que_le_interesa(t, None, &c).iter().map(|x| x.0.nombre.clone()).collect::<Vec<_>>();
        assert_eq!(dijo(&["Hola, sigue disponible el SPARK 2015?"]), ["Chevrolet Spark GT"]);
        assert_eq!(dijo(&["tienen chevrolet?"]).len(), 2);
        assert_eq!(dijo(&["busco algo del 2008"]), Vec::<String>::new(), "es un año");
        assert_eq!(dijo(&["busco camioneta doble cabina"]), Vec::<String>::new(), "no nombra ninguna");
        assert_eq!(dijo(&["y la bt 50?"]), Vec::<String>::new(), "dos letras no bastan");
        assert_eq!(dijo(&["sí, ese", "me interesa el aveo", "info del spark"]), ["Chevrolet Aveo Family"], "manda lo último que nombró");
        // Una letra y una cifra también es un modelo; un motor, no.
        let c = [v("Citroen C3 1.4", 2008, 5000), v("Marca Faro V6", 2010, 6000), v("Z1", 2020, 1100)];
        let dijo = |t: &str| que_le_interesa(&[t], None, &c).iter().map(|x| x.0.nombre.clone()).collect::<Vec<_>>();
        assert_eq!((dijo("el c3 todavía lo tiene?"), dijo("la Z1 cuánto cuesta?")), (vec!["Citroen C3 1.4".to_owned()], vec!["Z1".to_owned()]));
        assert_eq!(dijo("busco un v6"), Vec::<String>::new());
    }

    #[test]
    fn por_defecto_carros_y_motos_solo_si_las_pide() {
        let mut c = vec![v("Fiat Mille", 1994, 2100), v("Honda Moto", 2020, 2000), v("Suzuki Forsa", 1989, 2900)];
        c[1].moto = true;
        let d = |t: &str| que_le_interesa(&[t], Some(Presupuesto { min: None, max: Some(3000) }), &c).iter().map(|x| x.0.nombre.clone()).collect::<Vec<_>>();
        assert_eq!(d("tengo 3000"), ["Suzuki Forsa", "Fiat Mille"]);
        assert_eq!(d("una moto de 3000"), ["Honda Moto"]);
        assert!(similares(&c[0], &c).iter().all(|x| !x.moto), "a quien mira un carro no se le ofrece una moto");
        let placa = |p: &str| es_moto(&serde_json::json!({}), p);
        assert!(placa("IA123B") && !placa("PBA1234") && !placa("PBA123"));
        assert!(es_moto(&serde_json::json!({ "manual": { "carroceria": "Motocicleta" } }), "PBA1234"));
        assert!(!es_moto(&serde_json::json!({ "manual": { "carroceria": "Sedán" } }), "IA123B"), "lo escrito manda");
        assert!(es_moto(&serde_json::json!({ "amt": { "encontrada": true, "vehiculo": { "tipo": "MOTOCICLETA" } } }), "PBA1234"));
        assert!(!es_moto(&serde_json::json!({ "amt": { "encontrada": true, "vehiculo": { "tipo": "AUTOMOVIL", "subtipo": "SEDAN" } } }), "PBA1234"));
    }

    #[test]
    fn entre_uno_vendido_y_otro_a_la_venta_habla_del_que_se_vende() {
        // 21-dic (evaluación con chats reales): «el Sail» con un Sail 2015 vendido y un Sail 2013 a la venta.
        let mut c = vec![v("Chevrolet Sail STD 1.4", 2015, 8450), v("Chevrolet Sail TM 1.4", 2013, 7200), v("Suzuki Forsa", 1989, 2900)];
        c[0].estado = "vendido".into();
        let r = que_le_interesa(&["sigue disponible el Sail"], None, &c);
        assert_eq!(r.iter().map(|x| (x.0.anio, x.1)).collect::<Vec<_>>(), [(Some(2013), "nombrado")]);
        // Si nombra justo el vendido, es ese.
        assert_eq!(que_le_interesa(&["el sail 2015"], None, &c)[0].0.anio, Some(2015));
        assert_eq!(que_le_interesa(&["busco un suzuki forza"], None, &c)[0].0.anio, Some(1989), "forza = forsa");
    }

    #[test]
    fn por_presupuesto_solo_lo_que_puede_pagar_y_se_vende() {
        let mut c = vec![v("A uno", 2015, 7500), v("B dos", 2012, 6800), v("C tres", 2017, 14000), v("D cuatro", 2010, 5000)];
        c[0].estado = "vendido".into();
        let d = |min, max| que_le_interesa(&["tengo plata"], Some(Presupuesto { min, max }), &c).iter().map(|x| x.0.precio.unwrap()).collect::<Vec<_>>();
        assert_eq!(d(None, Some(7000)), [6800, 5000]);
        assert_eq!(d(Some(6000), None), [6800, 14000]);
        assert!(d(None, Some(600)).is_empty());
    }

    #[test]
    fn la_ficha_no_inventa() {
        let mut x = v("Kia Rio", 2018, 12900);
        assert_eq!(ficha(&x), "Kia Rio 2018 · $12.900");
        x.kilometraje = Some("85000".into());
        x.color = Some("Rojo".into());
        x.detalle = Some("- Llantas nuevas\n\n• Único dueño".into());
        assert_eq!(ficha(&x), "Kia Rio 2018 · $12.900\n85.000 km · Rojo\n• Llantas nuevas\n• Único dueño");
        assert_eq!(ficha(&Vehiculo { nombre: "Moto".into(), ..Default::default() }), "Moto");
        let debe = Vehiculo { nombre: "Moto".into(), matricula: Some("Matrícula pagada hasta 2025. Debe $120, que se pagan aparte".into()), ..Default::default() };
        assert_eq!(ficha(&debe), "Moto\nMatrícula pagada hasta 2025. Debe $120, que se pagan aparte", "la deuda va en el mensaje");
    }

    #[test]
    fn solo_imagenes() {
        assert_eq!(tipo_de_imagen(&[0xff, 0xd8, 0xff, 0]), Some("image/jpeg"));
        assert!(tipo_de_imagen(b"<svg onload=x>").is_none() && tipo_de_imagen(b"").is_none());
    }
}
