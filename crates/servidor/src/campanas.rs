//! Escribir por iniciativa propia: lo prepara y lo empieza el dueño. Aquí se arma el mensaje de cada uno.
//!
//! Nunca a dos personas a la vez: es la regla principal. Cada ronda pone en la cola a una sola por número, y la siguiente
//! espera a que esa termine y pasen unos minutos.

use axum::Json;
use axum::extract::{Path, State};
use orbita_datos::campanas::{self, Apertura, Nueva, Turno};
use orbita_datos::catalogo::{self as vehiculos, Vehiculo};
use orbita_datos::envios::Archivo;
use orbita_datos::flujos;
use orbita_datos::sesiones::Rol;
use orbita_datos::sqlx::{self, PgPool};
use orbita_intenciones::normalizar;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::flujos::{self as motor, Situacion};
use crate::{Carpetas, Estado, Fallo, Yo, apertura, catalogo, interes, natural, nombres, pdf};

/// Un cliente por número, si ya toca.
pub async fn ronda(base: &PgPool, c: &Carpetas) -> sqlx::Result<()> {
    campanas::frenar_las_malas(base).await?;
    for u in campanas::turnos(base).await? {
        let a = flujos::ajustes(base, u.empresa).await?;
        let ahora = motor::ahora();
        if !a.con_iniciativa(ahora) || (motor::es_fiesta(a.local(ahora).0) && !a.especial(a.local(ahora).0).is_some_and(|e| e.atiende)) {
            continue;
        }
        let historia = flujos::historia(base, u.conversacion).await?;
        let v = vehiculos::listar(base, u.empresa).await?;
        let armado = if let Some(t) = &u.propio {
            let otro = ya_no_esta(&u.vehiculos, &v, &orbita_datos::frases::listar(base, u.empresa).await?);
            let t = motor::completar(base, u.empresa, Some(u.conversacion), otro.as_ref().map_or(t, |x| &x.0), &historia, a.zona).await?;
            let mut r = propias(base, c, &u, otro.as_ref().map_or(&u.vehiculos, |x| &x.1), &t, &v).await;
            // Si va la dirección, va también el punto en el mapa.
            if let Ok(piezas) = &mut r {
                let suyas = orbita_datos::frases::listar(base, u.empresa).await?;
                let direccion = crate::frases::de("direccion", &suyas).to_owned();
                if !direccion.trim().is_empty()
                    && let Some(m) = crate::mapa::archivo(base, c, u.empresa, u.conversacion).await?
                {
                    crate::mapa::acompanar(piezas, &direccion, m);
                }
            }
            r
        } else {
            let textos: Vec<&str> = historia.iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).collect();
            let hola = saludo(i64::from(a.local(ahora).1));
            let texto = personalizar(&u.texto, u.nombre.as_deref(), &textos, &v, u.destino.unsigned_abs() as usize).replace("{saludo}", hola);
            let mut piezas: Piezas = motor::en_piezas(&texto, vec![]);
            let visto = if u.catalogo { flujos::visto_todo(base, u.conversacion).await? } else { None };
            if let Some(nuevos) = &visto {
                // Ya vio el catálogo: solo los que llegaron después (regla principal del dueño, 24-dic).
                let v: Vec<&Vehiculo> = motor::todas(&v).into_iter().filter(|x| nuevos.contains(&x.id)).collect();
                piezas.extend(motor::en_fotos(base, c, u.empresa, &v).await.into_iter().map(|f| (String::new(), Some(f))));
            } else if u.catalogo {
                match pdf::general(base, c, u.empresa).await {
                    Ok(x) => piezas.push((String::new(), Some(x))),
                    // Sin catálogo no se manda la presentación que lo anuncia: se queda esperando.
                    Err(m) => {
                        eprintln!("envío a varios: {m}");
                        continue;
                    }
                }
            }
            Ok(piezas)
        };
        match armado {
            Ok(piezas) => {
                let ids: Vec<String> = (0..piezas.len()).map(|n| motor::externo(&format!("campana:{}:{}:{n}", u.empresa, u.destino))).collect();
                campanas::enviar(base, &u, &piezas, &ids).await?;
            }
            Err(m) => campanas::saltar(base, &u, &m).await?,
        }
    }
    Ok(())
}

/// Con más vehículos que estos no es una selección: es el catálogo.
const TODOS_DESDE: usize = 12;

/// Los mensajes de un cliente, en orden: un texto, o un archivo con su pie.
type Piezas = Vec<(String, Option<Archivo>)>;

/// Se preparó por un carro y mientras tanto se fue: en vez de saltarse al cliente, o de decirle que todavía está, se le ofrecen los
/// parecidos. Qué se le dice y cuáles van. `None`: sigue, o no hay ninguno que se le parezca.
fn ya_no_esta(eran: &[i64], v: &[Vehiculo], suyas: &[(String, String)]) -> Option<(String, Vec<i64>)> {
    let vistos: Vec<&Vehiculo> = eran.iter().filter_map(|id| v.iter().find(|x| x.id == *id)).collect();
    let ido = vistos.first().filter(|_| vistos.iter().all(|x| x.estado != "disponible"))?;
    let otros: Vec<i64> = catalogo::similares(ido, v).iter().map(|x| x.id).collect();
    let t = crate::frases::de("inicio_ya_no_esta", suyas).split("\n---").next()?.trim();
    (!otros.is_empty() && !t.is_empty()).then(|| (t.replace("{el_vehiculo}", &catalogo::hablado(ido)), otros))
}

/// Los mensajes de una apertura: lo que dice, las fotos con su ficha y la pregunta al final. `Err`: por qué ya no
/// corresponde escribirle.
async fn propias(base: &PgPool, c: &Carpetas, u: &Turno, van: &[i64], texto: &str, v: &[Vehiculo]) -> Result<Piezas, String> {
    // Se eligieron todos al prepararlo: van todos los de ahora, también los que llegaron con el envío ya empezado.
    let mut quedan: Vec<&Vehiculo> = if van.len() > TODOS_DESDE { motor::todas(v) } else { v.iter().filter(|x| van.contains(&x.id) && x.estado == "disponible").collect() };
    // Todo se manda una sola vez: a quien ya lo vio, los que llegaron después (regla principal del dueño, 24-dic).
    if van.len() > TODOS_DESDE
        && let Some(nuevos) = flujos::visto_todo(base, u.conversacion).await.map_err(|e| e.to_string())?
    {
        quedan.retain(|x| nuevos.contains(&x.id));
        if quedan.is_empty() {
            return Err("Ya vio todos los carros y no ha llegado ninguno nuevo".into());
        }
    }
    if quedan.is_empty() && !van.is_empty() {
        return Err("Ese vehículo ya no está disponible: prepáralo de nuevo".into());
    }
    let mut archivos: Vec<(Archivo, Option<String>)> = vec![];
    if let [uno] = quedan[..] {
        let fotos = motor::fotos(base, c, u.empresa, uno, apertura::FOTOS).await.unwrap_or_default();
        archivos.extend(fotos.into_iter().enumerate().map(|(n, f)| (f, (n == 0).then(|| catalogo::ficha(uno)))));
        match pdf::de_uno(base, c, u.empresa, uno).await {
            Ok(p) => archivos.push((p, None)),
            Err(m) => eprintln!("apertura: sin ficha en PDF: {m}"),
        }
    } else if quedan.len() > 3 {
        // Muchas van seguidas y sin pie, como un álbum: el precio ya está en cada una.
        archivos.extend(motor::en_fotos(base, c, u.empresa, &quedan).await.into_iter().map(|f| (f, None)));
    } else {
        for x in quedan {
            match motor::principal(base, c, u.empresa, x).await {
                Ok(f) => archivos.push((f, Some(catalogo::linea(x)))),
                Err(m) => eprintln!("apertura: sin foto de {}: {m}", x.nombre),
            }
        }
    }
    if !van.is_empty() && archivos.is_empty() {
        return Err("No llegaron las fotos que promete el mensaje: prepáralo de nuevo".into());
    }
    // Cada párrafo es un mensaje, como lo revisó el dueño.
    Ok(motor::en_piezas(texto, archivos))
}

/// Cómo se saluda a esa hora del día (minutos desde la medianoche, hora del negocio).
pub(crate) fn saludo(minuto: i64) -> &'static str {
    match minuto / 60 {
        0..12 => "Muy buenos días",
        12..19 => "Muy buenas tardes",
        _ => "Muy buenas noches",
    }
}

/// Elige una versión y completa `{nombre}` y `{vehiculo}`. Lo que no se sabe no se inventa ni deja huecos.
fn personalizar(texto: &str, nombre: Option<&str>, escribio: &[&str], v: &[Vehiculo], turno: usize) -> String {
    let versiones: Vec<&str> = texto.split("\n---").map(str::trim).filter(|t| !t.is_empty()).collect();
    let t = versiones.get(turno % versiones.len().max(1)).copied().unwrap_or_default();
    let t = nombres::poner(t, nombre.and_then(|n| nombres::de_pila(n, true)).as_deref());
    t.replace("{vehiculo}", catalogo::el_suyo(escribio, v).as_deref().unwrap_or("un carrito")).trim().to_owned()
}

/// «0991234567 Juan», una por línea. Devuelve el número completo o la línea que no se entendió.
fn telefonos(texto: &str, pais: &str) -> Result<Vec<(String, Option<String>)>, String> {
    let mut v: Vec<(String, Option<String>)> = vec![];
    for l in texto.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let corte = l.find(|c: char| !(c.is_ascii_digit() || " +-().".contains(c))).unwrap_or(l.len());
        let (numero, nombre) = l.split_at(corte);
        let mut d: String = numero.chars().filter(char::is_ascii_digit).collect();
        if let Some(local) = d.strip_prefix('0') {
            d = format!("{pais}{}", local.trim_start_matches('0'));
        } else if !numero.trim_start().starts_with('+') && d.len() <= 9 {
            d = format!("{pais}{d}");
        }
        if !(10..=15).contains(&d.len()) {
            return Err(format!("No parece un teléfono: {}", l.chars().take(40).collect::<String>()));
        }
        let nombre = nombre.trim_matches(|c: char| !c.is_alphanumeric()).to_owned();
        if !v.iter().any(|x| x.0 == d) {
            v.push((d, (!nombre.is_empty() && nombre.chars().count() <= 80).then_some(nombre)));
        }
    }
    Ok(v)
}

fn dueno(yo: &Yo) -> Result<(), Fallo> {
    if yo.persona.rol == Rol::Dueno { Ok(()) } else { Err(Fallo::NoExiste) }
}

pub(crate) async fn ver(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    dueno(&yo)?;
    let hechas: Vec<_> = campanas::listar(&e.0.base, yo.persona.empresa)
        .await?
        .into_iter()
        .map(|k| {
            json!({ "id": k.id, "nombre": k.nombre, "texto": k.texto, "catalogo": k.catalogo, "sigue": k.sigue, "porDia": k.por_dia,
                    "estado": k.estado, "propia": k.propia, "freno": k.freno, "total": k.total, "enviados": k.enviados, "omitidos": k.omitidos, "contestaron": k.contestaron, "envia": k.envia })
        })
        .collect();
    Ok(Json(json!(hechas)))
}

pub(crate) async fn candidatos(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    dueno(&yo)?;
    let v: Vec<_> = campanas::candidatos(&e.0.base, yo.persona.empresa)
        .await?
        .into_iter()
        .map(|c| {
            json!({ "id": c.conversacion, "conexion": c.conexion, "nombre": c.nombre, "telefono": c.telefono, "etapa": c.etapa,
                    "escribio": c.escribio, "callado": c.callado, "nuestro": c.nuestro, "dias": c.dias })
        })
        .collect();
    Ok(Json(json!(v)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Escrita {
    conexion: i64,
    nombre: String,
    texto: String,
    catalogo: bool,
    sigue: bool,
    #[serde(rename = "porDia")]
    por_dia: i32,
    clientes: Vec<i64>,
    telefonos: String,
    pais: String,
    /// Números con su mensaje ya revisado.
    #[serde(default)]
    aperturas: Vec<Fila>,
}

/// Un renglón de «Iniciar conversaciones».
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fila {
    telefono: String,
    #[serde(default)]
    nombre: String,
    /// La nota del dueño. Nunca se envía.
    #[serde(default)]
    contexto: String,
    #[serde(default)]
    texto: String,
    #[serde(default)]
    vehiculos: Vec<i64>,
    #[serde(default)]
    gancho: Option<String>,
    #[serde(default)]
    sigue: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Borrador {
    conexion: i64,
    pais: String,
    /// De dónde salieron estos números, si vale para todos.
    #[serde(default)]
    origen: String,
    filas: Vec<Fila>,
}

fn pais_valido(p: &str) -> Result<(), Fallo> {
    if p.is_empty() || p.len() > 3 || !p.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Fallo::Invalido("El código del país son solo números, como 593"));
    }
    Ok(())
}

/// Arma el primer mensaje de cada uno para que el dueño lo revise. No guarda ni envía nada.
pub(crate) async fn preparar(State(e): State<Estado>, yo: Yo, Json(d): Json<Borrador>) -> Result<Json<Value>, Fallo> {
    dueno(&yo)?;
    pais_valido(&d.pais)?;
    if d.filas.is_empty() || d.filas.len() > 50 {
        return Err(Fallo::Invalido("De 1 a 50 números por vez"));
    }
    let (b, empresa) = (&e.0.base, yo.persona.empresa);
    let n = motor::negocio(b, empresa).await?;
    let ahora = motor::ahora();
    let mut vistos: Vec<String> = vec![];
    let mut v = vec![];
    for (turno, f) in d.filas.iter().enumerate() {
        let telefono = match telefonos(&f.telefono, &d.pais) {
            Ok(t) if t.len() == 1 => t[0].0.clone(),
            _ => {
                v.push(json!({ "impide": "No parece un teléfono" }));
                continue;
            }
        };
        if vistos.contains(&telefono) {
            v.push(json!({ "telefono": telefono, "impide": "Está repetido más arriba" }));
            continue;
        }
        vistos.push(telefono.clone());
        let suyo = campanas::conocido(b, empresa, d.conexion, &telefono, normalizar(&f.contexto).contains("escribio")).await?;
        let historia = match &suyo {
            Some(c) => flujos::historia(b, c.conversacion).await?,
            None => vec![],
        };
        let escrito = Some(f.nombre.trim()).filter(|t| !t.is_empty());
        let nombre = match (escrito, &suyo) {
            (Some(t), _) => nombres::de_pila(t, true),
            (None, Some(c)) => c.nombre.as_deref().and_then(|t| nombres::de_pila(t, c.escrito)),
            _ => None,
        };
        let conversaba = suyo.as_ref().is_some_and(|c| c.escribio);
        let s = Situacion {
            historia: &historia,
            primero: !conversaba,
            abierto: true,
            ajustes: &n.ajustes,
            reglas: &n.reglas,
            respuestas: &n.respuestas,
            vehiculos: &n.vehiculos,
            dichos: &[],
            turno,
            casos: &n.casos,
            citas: true,
            solo_informa: false,
            ahora,
            frases: &n.frases,
            ganchos: &n.ganchos,
            interes: interes::medir(&historia, &n.vehiculos, ahora, &n.pesos).puntos,
            cita: None,
            catalogo_dado: false,
            visto: None,
            saberes: &[],
        leido: None,
        tratos: &[],
        imagenes: &[],
        };
        let Some(a) = apertura::abrir(&f.contexto, Some(&d.origen), conversaba, &s) else {
            v.push(json!({ "telefono": telefono, "impide": "No hay una frase para abrir con lo que se sabe" }));
            continue;
        };
        let texto = nombres::poner(&a.texto, nombre.as_deref());
        // Como lo vería el cliente si saliera ahora.
        let hoy = motor::completar(b, empresa, None, &texto, &historia, n.ajustes.zona).await?;
        let mensajes: Vec<String> = hoy.split("\n\n").flat_map(natural::en_mensajes).collect();
        let mios: Vec<&str> = historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).collect();
        let j = natural::juzgar(&mensajes, &mios, &[], false);
        v.push(json!({
            "telefono": telefono, "nombre": nombre, "texto": en_globos(&hoy), "gancho": a.gancho, "vehiculos": a.vehiculos, "sabe": a.sabe,
            "adjuntos": n.vehiculos.iter().filter(|x| a.vehiculos.contains(&x.id)).map(catalogo::corto).collect::<Vec<_>>(),
            "puntos": j.puntos, "peros": j.peros, "conversacion": suyo.as_ref().map(|c| c.conversacion), "impide": suyo.and_then(|c| c.impide),
        }));
    }
    Ok(Json(json!(v)))
}

/// El saludo depende de la hora en que salga, no de cuando se preparó.
/// Como va a salir: un párrafo por mensaje.
fn en_globos(texto: &str) -> String {
    motor::en_piezas(texto, vec![]).into_iter().map(|p| p.0).collect::<Vec<_>>().join("\n\n")
}

fn sin_hora(texto: &str) -> String {
    let t = texto.trim();
    match ["Muy buenos días", "Muy buenas tardes", "Muy buenas noches"].iter().find_map(|s| t.strip_prefix(s)) {
        Some(resto) => format!("{{saludo}}{resto}"),
        None => t.to_owned(),
    }
}

/// Lo que revisó el dueño, listo para guardar.
fn revisadas(filas: &[Fila], pais: &str) -> Result<Vec<Apertura>, Fallo> {
    let mut v = vec![];
    for f in filas {
        let numero = telefonos(&f.telefono, pais).map_err(Fallo::Dicho)?;
        let [(telefono, _)] = &numero[..] else { return Err(Fallo::Invalido("Va un teléfono por renglón")) };
        let texto = sin_hora(&f.texto);
        let mensajes: Vec<String> = texto.replace("{saludo}", "Muy buenos días").split("\n\n").flat_map(natural::en_mensajes).collect();
        v.push(Apertura {
            telefono: telefono.clone(),
            nombre: Some(f.nombre.trim().to_owned()).filter(|n| !n.is_empty() && n.chars().count() <= 80),
            contexto: Some(f.contexto.chars().take(1000).filter(|c| *c != '\0').collect()),
            texto,
            vehiculos: f.vehiculos.iter().copied().take(40).collect(),
            gancho: f.gancho.clone().filter(|g| g.chars().count() <= 1500),
            // Lo que escribió el dueño sale como lo escribió: el puntaje solo queda anotado.
            puntos: Some(natural::juzgar(&mensajes, &[], &[], false).puntos),
            sigue: f.sigue,
        });
    }
    Ok(v)
}

pub(crate) async fn crear(State(e): State<Estado>, yo: Yo, Json(d): Json<Escrita>) -> Result<Json<Value>, Fallo> {
    dueno(&yo)?;
    pais_valido(&d.pais)?;
    let aperturas = revisadas(&d.aperturas, &d.pais)?;
    let telefonos = telefonos(&d.telefonos, &d.pais).map_err(Fallo::Dicho)?;
    let n = Nueva {
        conexion: d.conexion,
        nombre: &d.nombre,
        texto: &d.texto,
        catalogo: d.catalogo,
        sigue: d.sigue,
        por_dia: d.por_dia,
        clientes: &d.clientes,
        telefonos: &telefonos,
        aperturas: &aperturas,
    };
    campanas::crear(&e.0.base, &yo.persona, &n).await?.map_err(Fallo::Invalido)?;
    ver(State(e), yo).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Mover {
    enviar: bool,
}

pub(crate) async fn mover(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>, Json(d): Json<Mover>) -> Result<Json<Value>, Fallo> {
    if !campanas::mover(&e.0.base, &yo.persona, id, d.enviar).await? {
        return Err(Fallo::NoExiste);
    }
    ver(State(e), yo).await
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn si_el_carro_ya_no_esta_se_ofrecen_los_parecidos() {
        let v = |id, nombre: &str, precio, estado: &str| Vehiculo { id, nombre: nombre.into(), precio: Some(precio), estado: estado.into(), ..Default::default() };
        let patio = [v(1, "Chevrolet D-Max", 9000, "vendido"), v(2, "Chevrolet Cheyenne", 3000, "disponible"), v(3, "Kia Rio", 9000, "disponible")];
        let (t, van) = ya_no_esta(&[1], &patio, &[]).unwrap();
        assert!(t.contains("Ya no tengo") && t.contains("D-Max") && !t.contains("{el_vehiculo}"), "{t}");
        assert_eq!(van, [2], "una camioneta, no un auto");
        assert!(ya_no_esta(&[3], &patio, &[]).is_none() && ya_no_esta(&[], &patio, &[]).is_none() && ya_no_esta(&[1, 3], &patio, &[]).is_none());
    }

    #[test]
    fn cada_mensaje_dice_lo_que_se_sabe() {
        let rio = Vehiculo { nombre: "Kia Rio".into(), estado: "disponible".into(), ..Default::default() };
        let v = [rio.clone()];
        let t = "Hola {nombre}, ¿sigues buscando {vehiculo}?\n---\nBuenas {nombre}. ¿Viste {vehiculo}?";
        assert_eq!(personalizar(t, Some("MARÍA pérez"), &["precio del kia rio"], &v, 0), "Hola María, ¿sigues buscando el Kia Rio?");
        assert_eq!(personalizar(t, Some("+593 99"), &["hola"], &v, 1), "Buenas. ¿Viste un carrito?");
        let ido = [Vehiculo { estado: "vendido".into(), ..rio }];
        assert!(personalizar(t, None, &["precio del kia rio"], &ido, 0).contains("un carrito"), "no se ofrece lo que ya no está");
    }

    #[test]
    fn saluda_segun_la_hora_y_sin_nombre_no_deja_huecos() {
        assert_eq!((saludo(8 * 60), saludo(12 * 60), saludo(18 * 60 + 59), saludo(19 * 60), saludo(23 * 60 + 59)), (
            "Muy buenos días",
            "Muy buenas tardes",
            "Muy buenas tardes",
            "Muy buenas noches",
            "Muy buenas noches"
        ));
        let t = "{saludo} {nombre}, me llegó su mensajito por Messenger.";
        assert_eq!(personalizar(t, None, &[], &[], 0).replace("{saludo}", saludo(20 * 60)), "Muy buenas noches, me llegó su mensajito por Messenger.");
        assert_eq!(personalizar(t, Some("edison"), &[], &[], 0).replace("{saludo}", saludo(9 * 60)), "Muy buenos días Edison, me llegó su mensajito por Messenger.");
    }

    #[test]
    fn telefonos_como_los_anota_la_gente() {
        let v = telefonos("0990000001 Juan\n+593 99 000 0002\n\n593990000001\n 99-000-0003 - Ana ", "593").unwrap();
        let n: Vec<_> = v.iter().map(|x| (x.0.as_str(), x.1.as_deref())).collect();
        assert_eq!(n, [("593990000001", Some("Juan")), ("593990000002", None), ("593990000003", Some("Ana"))]);
        assert!(telefonos("123", "593").is_err() && telefonos("Juan", "593").is_err());
    }
}
