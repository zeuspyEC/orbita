//! El cerebro: repasa lo que se contestó, ve dónde falló, pregunta al dueño lo que no sabe, vuelve a mirar lo que quedó sin respuesta y
//! aprende. Corre solo mientras Órbita está encendida. Nada de lo que lee sale de esta PC.
//!
//! No cambia nada por una corazonada: una frase nueva se aprende si dos señales coinciden y no confunde lo que ya se sabía; una red nueva
//! manda solo si en el examen le gana a la de antes.

use std::collections::HashMap;
use std::path::{Path as Ruta, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::{Path, State};
use orbita_datos::casos::Caso;
use orbita_datos::cerebro::{self, Tanda};
use orbita_datos::flujos;
use orbita_datos::sesiones::Rol;
use orbita_datos::sqlx::{self, PgPool};
use orbita_intenciones::campos::{Campo, campos};
use orbita_intenciones::cuando::fecha;
use orbita_intenciones::{Intencion, asunto, detectar, normalizar};
use orbita_red::ruido::Azar;
use orbita_red::{Ejemplo, Opciones, Red, semillas};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::flujos::{self as motor, Negocio};
use crate::{Carpetas, Estado, Fallo, Yo, casos, catalogo, directo, frases, hilo, lectura, medicion, natural, perfiles, promesas, trato, tratos};

const RONDA: Duration = Duration::from_secs(45);
/// De madrugada se estudia lo del día, cuando nadie escribe.
const ESTUDIA: i32 = 2 * 60 + 30;
/// A quien buscaba crédito se le vuelve a escribir después de estos días.
const CREDITO_DIAS: i32 = 40;
/// Fuera de estas horas no se le contesta a quien escribió hace rato.
const DESPIERTOS: std::ops::Range<i32> = 7 * 60..22 * 60;
/// Hasta dónde se mira atrás en lo que se contestó a mano, en horas.
const DOS_MESES: i32 = 60 * 24;
/// Una respuesta que tarda más que esto es una demora.
const DEMORA: i64 = 10 * 60;

/// Lo que hizo en una vuelta.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Vuelta {
    pub fallos: usize,
    pub aprendio: usize,
    pub preguntas: usize,
    pub retomados: usize,
    pub notas: usize,
}

pub async fn mantener(base: PgPool, c: Carpetas) {
    let arranque = motor::ahora();
    usar_la_propia(&c);
    usar_significado(&c);
    tokio::time::sleep(Duration::from_secs(20)).await;
    if let Err(e) = lo_de_antes(&base).await {
        eprintln!("cerebro: {e}");
    }
    loop {
        if let Err(e) = vuelta(&base, &c, arranque).await {
            eprintln!("cerebro: {e}");
        }
        tokio::time::sleep(RONDA).await;
    }
}

/// Un repaso completo. `arranque`: desde cuándo corre esta versión; lo que la anterior no supo contestar se vuelve a mirar.
pub async fn vuelta(base: &PgPool, c: &Carpetas, arranque: i64) -> sqlx::Result<Vuelta> {
    let mut v = Vuelta::default();
    for empresa in flujos::empresas(base).await? {
        let n = motor::negocio(base, empresa).await?;
        // «Hoy no se atiende», «se vendió el Sail»: cambia lo que se sabe para todo lo demás de esta vuelta.
        let n = if crate::dueno::escuchar(base, c, &n, empresa).await? { motor::negocio(base, empresa).await? } else { n };
        tratos::contar(base, c, &n, empresa).await?;
        v.preguntas += preguntas(base, &n, empresa).await?;
        let (fallos, aprendio) = repasar(base, &n, empresa).await?;
        (v.fallos, v.aprendio) = (v.fallos + fallos, v.aprendio + aprendio);
        v.aprendio += de_lo_que_dice(base, &n, empresa, 1).await?;
        v.retomados += retomar(base, &n, empresa, arranque).await?;
        v.notas += revisar_catalogo(base, &n, empresa).await?;
        reclamar(base, &n, empresa).await?;
        visitas_sin_su_carro(base, &n, empresa).await?;
        noche(base, c, &n, empresa).await?;
        if let Some(d) = carpeta(c) {
            medicion::contar(base, &d, &n, empresa, motor::ahora()).await?;
        }
    }
    Ok(v)
}

// ───────────── Lo que no se sabe se pregunta ─────────────

/// Lo que escribió sirve de respuesta para la próxima vez, no solo para ahora.
fn es_respuesta(t: &str) -> bool {
    let n = format!(" {} ", normalizar(t));
    let palabras = t.split_whitespace().count();
    (1..=30).contains(&palabras) && !t.contains('?') && !promete_averiguar(t) && !solo_asiente(t) && ![" espera", " luego"].iter().any(|x| n.contains(x))
}

/// «Ya mi pana», «listo, jefe»: solo asiente. Tomarlo por la respuesta dejó guardado que un carro tiene aire porque «ya mi pana» (23-dic).
fn solo_asiente(t: &str) -> bool {
    let n = orbita_intenciones::limpiar(&sin_vocativo(t));
    ["ya", "ya ya", "ya listo", "ya esta", "listo", "ok", "okey", "okay", "oki", "dale", "de una", "perfecto", "bueno", "entendido", "simon", "con gusto", "a la orden"].contains(&n.trim())
}

/// «Déjeme confirmarle bien ese dato y le aviso»: todavía no es la respuesta. Tomarlo por una habría dejado al siguiente cliente con esa
/// misma frase y al dueño sin saber que alguien preguntó (23-dic).
fn promete_averiguar(t: &str) -> bool {
    let n = format!(" {} ", orbita_intenciones::limpiar(t));
    let contesta = [" si ", " no ", " claro ", " asi es "].iter().any(|x| n.starts_with(x)) && !n.starts_with(" no se ");
    !contesta
        && [
            " confirmarle ", " confirmarte ", " le confirmo ", " te confirmo ", " averiguo ", " averiguar ", " averiguarle ", " voy a preguntar ", " le pregunto ", " pregunto y ", " consulto ", " consultar ", " voy a revisar ", " lo reviso ", " reviso y ",
            " dejeme ver ", " dejame ver ", " deja ver ", " deje ver ", " ya le digo ", " ya te digo ", " y le aviso ", " y te aviso ", " un momento ", " un ratito ", " no se ", " luego le ", " despues le ", " manana le ",
        ]
        .iter()
        .any(|x| n.contains(x))
}

/// «Me dijo que tenía una fuga» y «¿entonces cómo está el motor?» preguntan lo mismo.
fn del_mismo_asunto(a: &str, b: &str) -> bool {
    let de_como_esta = |t: &str| orbita_intenciones::vendedor::de_fallas(t) || t.lines().flat_map(detectar).any(|i| i == Intencion::Estado);
    (de_como_esta(a) && de_como_esta(b)) || (asunto(a).is_some() && asunto(a) == asunto(b))
}

/// Le contesta al cliente con lo que el dueño acaba de decir.
async fn decirselo(base: &PgPool, n: &Negocio, empresa: i64, pregunta: i64, conversacion: i64, mensaje: i64, dato: &str) -> sqlx::Result<bool> {
    // Si una persona ya le contestó, no se repite. «Déjeme confirmarle y le aviso» no contestó: todavía lo está esperando (23-dic).
    if cerebro::dicho_despues(base, conversacion, mensaje).await?.iter().any(|t| t.as_deref().is_none_or(|t| !promete_averiguar(t))) {
        return Ok(false);
    }
    let historia = flujos::historia(base, conversacion).await?;
    let (como, _) = promesas::trato(&historia);
    let mut dato = dato.trim().trim_end_matches('.').to_owned();
    if let Some(c) = dato.chars().next() {
        dato.replace_range(..c.len_utf8(), &c.to_lowercase().to_string());
    }
    let texto = frases::de("dato_llego", &n.frases).replace("{trato}", como);
    let texto = if trato::de_usted(&historia, trato::de_entrada(&n.frases)) { trato::usted(&texto) } else { texto };
    let texto = texto.replace("{dato}", &dato);
    cerebro::mandar_dato(base, empresa, conversacion, mensaje, &natural::a_mano(&natural::sin_punto(&texto)), &motor::externo(&format!("dato:{empresa}:{pregunta}"))).await
}

async fn preguntas(base: &PgPool, n: &Negocio, empresa: i64) -> sqlx::Result<usize> {
    let mut hechas = 0;
    // El dueño contestó en su chat, citando la pregunta.
    for (id, dicho) in cerebro::contestada_por_el_dueno(base, empresa).await?.into_iter().filter(|x| !promete_averiguar(&x.1) && !solo_asiente(&x.1)) {
        if let Some((conversacion, mensaje, _)) = cerebro::responder(base, empresa, id, &dicho, es_respuesta(&dicho), "dueno").await? {
            decirselo(base, n, empresa, id, conversacion, mensaje, &dicho).await?;
            hechas += 1;
        }
    }
    let (_, minuto) = n.ajustes.local(motor::ahora());
    let mut avisada = false;
    let mut cerradas: Vec<cerebro::Pregunta> = vec![];
    // De la más nueva a la más vieja.
    for p in cerebro::abiertas(base, empresa).await? {
        // Ya le contestaron lo mismo cuando volvió a preguntarlo.
        if cerradas.iter().any(|x| (x.conversacion, x.vehiculo) == (p.conversacion, p.vehiculo) && del_mismo_asunto(&x.texto, &p.texto)) {
            cerebro::cerrar(base, empresa, p.id).await?;
            continue;
        }
        // O se lo contestó directo al cliente: también se aprende.
        if let Some(r) = cerebro::contestada_en_el_chat(base, &p).await?.filter(|r| !promete_averiguar(r) && !solo_asiente(r)) {
            cerebro::responder(base, empresa, p.id, &r, es_respuesta(&r), "chat").await?;
            cerradas.push(p);
            continue;
        }
        // Ese carro ya no está: el dato no sirve. Al cliente se lo dice `seguimiento.rs`; pasado un par de días, se olvida.
        let suyo = p.vehiculo.and_then(|id| n.vehiculos.iter().find(|v| v.id == id));
        if p.vehiculo.is_some() && suyo.is_none_or(|v| v.estado != "disponible") {
            if suyo.is_none_or(|v| !crate::salio::recien(v, motor::ahora())) {
                cerebro::cerrar(base, empresa, p.id).await?;
            }
            continue;
        }
        if !p.avisada && !avisada && DESPIERTOS.contains(&minuto) {
            let de = suyo.map(|v| format!(" por {}", catalogo::hablado(v))).unwrap_or_default();
            let quien = p.cliente.as_deref().map(|c| perfiles::completo(c).unwrap_or_else(|| c.to_owned())).unwrap_or_else(|| "Un cliente".into());
            let texto = format!("{quien} pregunta{de}: «{}»\n\nContéstame citando este mensaje y yo se lo digo. Queda guardado para la próxima.", p.texto);
            avisada = cerebro::avisar_al_dueno(base, empresa, p.id, &texto, &motor::externo(&format!("pregunta:{empresa}:{}", p.id))).await?;
            hechas += usize::from(avisada);
        }
    }
    Ok(hechas)
}

// ───────────── Lo que dice a mano también enseña ─────────────

/// «No tiene, jefe» → «No tiene»; «Sí, vecino» → «Sí».
fn sin_vocativo(t: &str) -> String {
    const TRATO: [&str; 20] = [
        "amigo", "amiga", "amigazo", "mi", "caballero", "pana", "panita", "panas", "jefe", "estimado", "estimada", "hermano", "bro", "compa", "senor", "senora", "senorita", "veci", "vecino", "dama",
    ];
    let mut p: Vec<&str> = t.split_whitespace().collect();
    while p.len() > 1 && p.last().is_some_and(|w| TRATO.contains(&normalizar(w.trim_matches(|c: char| !c.is_alphanumeric())).as_str())) {
        p.pop();
    }
    p.join(" ").trim_end_matches([',', '.', ' ']).to_owned()
}

/// Lo que contestó dice el dato, y nada más: «No tiene», «Tiene 183 mil», «Sí, de fábrica». Un «ya caballero» no dice nada.
fn dice_el_dato(c: Campo, r: &str) -> bool {
    let n = format!(" {} ", orbita_intenciones::limpiar(r));
    let cifras = r.chars().any(|x| x.is_ascii_digit());
    if !es_respuesta(r) || r.split_whitespace().count() > 14 {
        return false;
    }
    match c {
        Campo::Kilometraje | Campo::Motor | Campo::Puertas => cifras,
        _ => [" si ", " no ", " claro ", " tiene ", " es ", " fue ", " era ", " con ", " sin ", " son "].iter().any(|x| n.starts_with(x)) || cifras,
    }
}

/// Al encender, lo de los últimos dos meses: lo que se dijo mientras no estaba también enseña.
async fn lo_de_antes(base: &PgPool) -> sqlx::Result<()> {
    for empresa in flujos::empresas(base).await? {
        let n = motor::negocio(base, empresa).await?;
        de_lo_que_dice(base, &n, empresa, DOS_MESES).await?;
    }
    Ok(())
}

/// «¿Viene con aire?» … «No tiene, jefe»: ese dato de ese carro queda aprendido, aunque Órbita no se lo hubiera preguntado. Solo si se
/// sabe de cuál hablaban y el catálogo no lo dice. De noche se repasa lo de atrás; ahí manda lo que ya se sabía.
async fn de_lo_que_dice(base: &PgPool, n: &Negocio, empresa: i64, horas: i32) -> sqlx::Result<usize> {
    let mut nuevos = 0;
    let mut sabidos: Vec<(i64, Campo, Option<&'static str>, String)> =
        n.saberes.iter().filter_map(|x| Some((x.vehiculo?, *campos(&x.pregunta).first()?, asunto(&x.pregunta), x.respuesta.clone()))).collect();
    for d in cerebro::contestado_a_mano(base, empresa, horas).await? {
        let [campo] = campos(&d.pregunta)[..] else { continue };
        let respuesta = sin_vocativo(&d.respuesta);
        if !dice_el_dato(campo, &d.respuesta) || respuesta.is_empty() {
            continue;
        }
        let nombrados: Vec<i64> = catalogo::que_le_interesa(&[d.pregunta.as_str()], None, &n.vehiculos).into_iter().map(|x| x.0.id).collect();
        let suyo = match nombrados[..] {
            [id] => Some(id),
            [] => {
                let historia: Vec<_> = flujos::historia(base, d.conversacion).await?.into_iter().filter(|l| l.fecha <= d.fecha).collect();
                hilo::el_de_ahora(&historia, &n.vehiculos).map(|v| v.id)
            }
            _ => None,
        };
        let Some(v) = suyo.and_then(|id| n.vehiculos.iter().find(|v| v.id == id)).filter(|v| directo::no_lo_trae(campo, v)) else { continue };
        let de_eso = asunto(&d.pregunta);
        let ya = sabidos.iter().position(|x| (x.0, x.1, x.2) == (v.id, campo, de_eso));
        if let Some(i) = ya
            && (horas > 1 || sabidos[i].3 == respuesta)
        {
            continue;
        }
        cerebro::anotar_lo_dicho(base, empresa, v.id, &d.pregunta, &respuesta).await?;
        println!("cerebro: aprendí un dato de {}", catalogo::hablado(v));
        ya.map(|i| sabidos.remove(i));
        sabidos.push((v.id, campo, de_eso, respuesta));
        nuevos += 1;
    }
    Ok(nuevos)
}

// ───────────── Dónde falló ─────────────

/// Se queja de lo que se le contestó: «eso no le pregunté», «ya le dije».
fn reclama(t: &str) -> bool {
    let n = format!(" {} ", normalizar(t));
    detectar(t).contains(&Intencion::Queja)
        || [" no le pregunte ", " no te pregunte ", " eso no es lo que ", " no es lo que pregunte ", " ya le dije ", " ya te dije ", " no me entiende ", " le pregunte ", " te pregunte ", " otra vez lo mismo ", " eso ya me "].iter().any(|x| n.contains(x))
}

fn temas(t: &str) -> Vec<Intencion> {
    let mut v: Vec<Intencion> = t.lines().flat_map(detectar).filter(|i| !i.es_social()).collect();
    v.sort_unstable_by_key(|i| i.texto());
    v.dedup();
    v
}

/// No pide nada: agradece, saluda, se ríe.
fn sin_pedido(t: &str) -> bool {
    t.trim().is_empty() || t.lines().all(|l| orbita_intenciones::solo_se_rie(l) || matches!(&detectar(l)[..], v @ [_, ..] if v.iter().all(|i| i.es_social())))
}

/// En qué falló esa respuesta. `antes`: la tanda anterior de la misma conversación.
fn fallas(t: &Tanda, antes: Option<&Tanda>, ahora: i64) -> Vec<&'static str> {
    let mut v = vec![];
    let motivo = t.motivo.as_deref().unwrap_or_default();
    if ["No queda claro", "Pregunta algo sin regla", "No hay una respuesta"].iter().any(|m| motivo.starts_with(m)) {
        v.push("no_entendio");
    } else if t.solo == Some(true) && t.hizo.as_deref().is_some_and(|h| normalizar(&trato::usted(h)).contains("no le entendi bien")) {
        // Se le preguntó de otra forma enseguida, en vez de callar: igual hay que aprenderlo.
        v.push("no_entendio");
    } else if motivo.starts_with("No sonaba natural") {
        v.push("no_contesto_eso");
    }
    if sin_pedido(&t.dijo) {
        return v;
    }
    if t.espero.map_or(ahora - t.fecha > DEMORA, |e| e > DEMORA) {
        v.push("demora");
    }
    if t.solo == Some(true) && t.cuantos > 4 {
        v.push("muchos");
    }
    if t.completo.is_some() {
        v.push("corregida");
    }
    if reclama(&t.dijo) {
        v.push("reclama");
    }
    // Volvió a preguntar lo mismo dentro de la hora: lo que se le dijo no le sirvió.
    if let Some(a) = antes.filter(|a| a.solo == Some(true) && t.fecha - a.fecha < 3600) {
        let (de_antes, de_ahora) = (temas(&a.dijo), temas(&t.dijo));
        let repetible = |i: &Intencion| !matches!(i, Intencion::Disponible | Intencion::Precio | Intencion::Fotos | Intencion::Interes | Intencion::Tipo | Intencion::Dia | Intencion::Visita);
        if !de_ahora.is_empty() && de_ahora.iter().filter(|i| repetible(i)).any(|i| de_antes.contains(i)) {
            v.push("insiste");
        }
    }
    v
}

/// Lo que una persona contestó a algo que Órbita no entendió enseña qué quería decir, si de ahí sale un solo tema y la red neuronal sospechaba
/// lo mismo. Dos señales que coinciden; una sola no alcanza.
fn leccion(t: &Tanda, sabidos: &[Caso]) -> Option<(String, Intencion)> {
    let contesto = t.completo.as_deref().or(t.hizo.as_deref().filter(|_| t.solo == Some(false)))?;
    let frase = t.dijo.trim();
    if frase.contains('\n') || !(2..=12).contains(&frase.split_whitespace().count()) || !detectar(frase).is_empty() || casos::reconocer(frase, sabidos).is_some() {
        return None;
    }
    let [tema] = temas(contesto)[..] else { return None };
    let sospecha = orbita_red::en_uso().leer(frase).into_iter().take(2).any(|(x, p)| x == tema.texto() && p >= 0.2);
    (sospecha && no_confunde(frase, tema, sabidos)).then(|| (frase.to_owned(), tema))
}

/// Con esa frase nueva, todas las que ya se sabían se siguen entendiendo igual.
fn no_confunde(frase: &str, tema: Intencion, sabidos: &[Caso]) -> bool {
    let Some(limpia) = orbita_datos::casos::limpia(frase) else { return false };
    let mut con: Vec<Caso> = sabidos.to_vec();
    con.push(Caso { id: 0, frase: limpia, tema: tema.texto().into(), origen: "chat".into(), usos: 0 });
    sabidos.iter().all(|c| casos::reconocer(&c.frase, &con).is_none_or(|x| x.tema == c.tema))
}

async fn repasar(base: &PgPool, n: &Negocio, empresa: i64) -> sqlx::Result<(usize, usize)> {
    let mut desde = cerebro::repasado(base, empresa).await?;
    if desde == 0 {
        desde = cerebro::primero_reciente(base, empresa, 2).await?;
    }
    let v = cerebro::tandas(base, empresa, desde, 200).await?;
    let ahora = motor::ahora();
    let mut antes: HashMap<i64, &Tanda> = HashMap::new();
    let (mut fallos, mut aprendio) = (0, 0);
    for t in &v {
        for clase in fallas(t, antes.get(&t.conversacion).copied(), ahora) {
            fallos += usize::from(cerebro::anotar(base, empresa, t, clase).await?);
        }
        if let Some((frase, tema)) = leccion(t, &n.casos) {
            let caso = Caso { id: 0, frase: orbita_datos::casos::limpia(&frase).unwrap_or(frase), tema: tema.texto().into(), origen: "chat".into(), usos: 0 };
            aprendio += orbita_datos::casos::guardar(base, empresa, &[caso]).await? as usize;
            for f in cerebro::sin_arreglar(base, empresa, 2).await?.iter().filter(|f| f.mensaje == t.mensaje) {
                cerebro::arreglar(base, f.id, &format!("Aprendí que eso es «{}»", tema.texto())).await?;
            }
        }
        antes.insert(t.conversacion, t);
    }
    if let Some(u) = v.last() {
        cerebro::hasta(base, empresa, u.mensaje).await?;
    }
    Ok((fallos, aprendio))
}

/// Quien se quedó sin respuesta: con una versión nueva, lo de las últimas horas; cada mañana al abrir, lo que quedó de la noche. Uno por
/// vuelta, para no escribirles a varios a la vez.
async fn retomar(base: &PgPool, n: &Negocio, empresa: i64, arranque: i64) -> sqlx::Result<usize> {
    let ahora = motor::ahora();
    let (dia, minuto) = n.ajustes.local(ahora);
    if !DESPIERTOS.contains(&minuto) {
        return Ok(0);
    }
    let abre = n.ajustes.instante(dia, n.ajustes.citas_desde);
    let (desde, horas) = if (0..90 * 60).contains(&(ahora - abre)) { (abre, 20) } else { (arranque, 3) };
    match cerebro::sin_contestar(base, empresa, desde, horas).await?.first() {
        Some((conversacion, mensaje, _)) => Ok(usize::from(cerebro::reintentar(base, *conversacion, *mensaje, horas).await?)),
        None => Ok(0),
    }
}

/// Lo que el catálogo dice de dos formas distintas: se le avisa al dueño, y mientras tanto no se le afirma a nadie.
async fn revisar_catalogo(base: &PgPool, n: &Negocio, empresa: i64) -> sqlx::Result<usize> {
    let (_, minuto) = n.ajustes.local(motor::ahora());
    if !DESPIERTOS.contains(&minuto) {
        return Ok(0);
    }
    // Una por vuelta y una sola vez cada una: el identificador sale de lo que se nota.
    for (clave, texto) in notas(n) {
        if cerebro::decir_al_dueno(base, empresa, &texto, &motor::externo(&format!("nota:{empresa}:{clave}"))).await? {
            return Ok(1);
        }
    }
    Ok(0)
}

/// Lo que habría que corregir en el catálogo: (qué cosa, dicho para el dueño).
fn notas(n: &Negocio) -> Vec<(String, String)> {
    let de = |v: &orbita_datos::catalogo::Vehiculo| {
        catalogo::contradicciones(v).into_iter().map(|(que, d)| (format!("{}:{que}", v.id), format!("Ojo con {} en el catálogo: {d}. {}", catalogo::hablado(v), if que == "modelo" { "Revisa el nombre: a quien pide de ese tipo no se lo ofrezco" } else { "Mientras no se corrija, no lo digo" }))).collect::<Vec<_>>()
    };
    n.vehiculos.iter().filter(|v| v.estado == "disponible").flat_map(de).collect()
}

/// Desde qué minuto se le puede reclamar lo que se prometió en ese: al rato, o al rato de abrir si se prometió para la mañana. Cuenta los días.
fn cuando_toca((dia, minuto): (i64, i32), desde: i32, hasta: i32) -> (i64, i32) {
    const UN_RATO: i32 = 20;
    if minuto < desde {
        (dia, desde + UN_RATO)
    } else if minuto < hasta {
        (dia, minuto + UN_RATO)
    } else {
        (dia + 1, desde + UN_RATO)
    }
}

/// Un cliente pidió un video o que lo llamen, Órbita le dijo que sí y el dueño no lo ha hecho: se le reclama, una vez (dueño, 23-dic).
async fn reclamar(base: &PgPool, n: &Negocio, empresa: i64) -> sqlx::Result<()> {
    let ahora = motor::ahora();
    let hoy = n.ajustes.local(ahora);
    if !DESPIERTOS.contains(&hoy.1) {
        return Ok(());
    }
    for p in orbita_datos::avisos::sin_cumplir(base, empresa).await? {
        let de = |x: &'static str| p.texto.strip_prefix(x).map(|x| x.split(':').next().unwrap_or(x));
        let video = de("Quiere un video de ");
        let fotos = de("Quiere fotos de cómo está por dentro ").or_else(|| de("Quiere más fotos de "));
        let llamo = p.texto.starts_with("Te llamó y no");
        // Los mismos plazos que se le dijeron al cliente (`vendedor.rs`).
        let (desde, hasta) = if video.is_some() || fotos.is_some() { (n.ajustes.citas_desde, n.ajustes.citas_hasta) } else { (8 * 60, 20 * 60) };
        if hoy < cuando_toca(n.ajustes.local(p.creado), desde, hasta) {
            continue;
        }
        let quien = p.cliente.as_deref().map(|c| perfiles::completo(c).unwrap_or_else(|| c.to_owned())).unwrap_or_else(|| "Un cliente".into());
        let hace = match (ahora - p.creado) / 60 {
            m if m < 60 => format!("hace {m} minutos"),
            m if m < 120 => "hace una hora".into(),
            m if m < 6 * 60 => format!("hace {} horas", m / 60),
            _ => "ayer".into(),
        };
        let texto = match video {
            _ if llamo => format!("{quien} te llamó {hace} y no alcanzaste a contestar. Le escribí, pero quien llama es porque quiere comprar: devuélvele la llamada."),
            None if fotos.is_some() => format!("{quien} te pidió más fotos {} {hace}, le dije que ya se las tomabas y todavía no se las mandas. Está esperando.", format!("de {}", fotos.unwrap_or_default()).replace("de el ", "del ")),
            Some(v) => format!("{quien} te pidió un video {} {hace}, le dije que sí y todavía no se lo mandas. Está esperando.", format!("de {v}").replace("de el ", "del ")),
            None => format!("{quien} te pidió que lo llames {hace} y le dije que sí. Si ya hablaron no me hagas caso; si no, llámalo ahora que está interesado."),
        };
        cerebro::decir_al_dueno(base, empresa, &texto, &motor::externo(&format!("reclamo:{empresa}:{}", p.aviso))).await?;
    }
    Ok(())
}

/// Viene por un carro que se vendió después de poner el día. Al cliente no se le dice, para que venga; al dueño sí, una vez, con el que más se le parece, para que se lo tenga
/// listo (dueño, 24-dic: «que venga y se lleve el otro»).
async fn visitas_sin_su_carro(base: &PgPool, n: &Negocio, empresa: i64) -> sqlx::Result<()> {
    let ahora = motor::ahora();
    if n.vehiculos.iter().all(|v| !crate::salio::recien(v, ahora)) {
        return Ok(());
    }
    let (hoy, _) = n.ajustes.local(ahora);
    for z in orbita_datos::citas::por_delante(base, empresa).await? {
        let historia = flujos::historia(base, z.conversacion).await?;
        let salio = crate::salio::el_que_salio(&historia, &n.vehiculos, ahora).or_else(|| crate::salio::el_de_su_visita(&historia, &n.vehiculos, ahora, z.vehiculo));
        let Some((v, true)) = salio.filter(|(v, _)| !crate::salio::quiza_es_suyo(&historia, v.salio_en.unwrap_or(ahora))) else { continue };
        let quien = z.cliente.as_deref().map(|c| perfiles::completo(c).unwrap_or_else(|| c.to_owned())).unwrap_or_else(|| "Un cliente".into());
        let otro = catalogo::similares(v, &n.vehiculos).first().map(|x| format!(" Tenle listo {}, que está en ${}.", catalogo::sin_confundir(x, &n.vehiculos), catalogo::miles(x.precio.unwrap_or_default()))).unwrap_or_default();
        let texto = format!("{quien} viene {} por {}, que ya no está. No le dije nada, para que venga.{otro}", orbita_intenciones::cuando::decir_dia(n.ajustes.local(z.para).0, hoy), catalogo::sin_confundir(v, &n.vehiculos));
        cerebro::decir_al_dueno(base, empresa, &texto, &motor::externo(&format!("sin-su-carro:{empresa}:{}:{}", z.id, v.id))).await?;
    }
    Ok(())
}

// ───────────── Cada noche ─────────────

/// Donde guarda lo suyo: al lado de los archivos.
fn carpeta(c: &Carpetas) -> Option<PathBuf> {
    c.archivos.as_ref().and_then(|a| a.parent()).map(|p| p.join("cerebro"))
}

/// Los números de cada día, un renglón por día: (día contado desde 1970, sus números), del más nuevo al más viejo.
fn informes(d: &Ruta) -> Vec<(i64, Value)> {
    let leer = |l: &str| -> Option<(i64, Value)> {
        let x: Value = serde_json::from_str(l).ok()?;
        Some((x.get("dia")?.as_i64()?, x.get("datos")?.clone()))
    };
    let mut v: Vec<(i64, Value)> = std::fs::read_to_string(d.join("dias.jsonl")).unwrap_or_default().lines().filter_map(leer).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    v.dedup_by_key(|x| x.0);
    v
}

fn anotar_dia(d: &Ruta, dia: i64, datos: &Value) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(d)?;
    writeln!(std::fs::OpenOptions::new().create(true).append(true).open(d.join("dias.jsonl"))?, "{}", json!({ "dia": dia, "datos": datos }))
}

fn archivo_de_la_red(d: &Ruta) -> PathBuf {
    d.join("propia.red")
}

/// La que aprendió con los chats de aquí, si hay una y está sana.
fn usar_la_propia(c: &Carpetas) {
    let propia = carpeta(c).and_then(|d| std::fs::read(archivo_de_la_red(&d)).ok()).and_then(|d| Red::abrir(&d));
    if let Some(r) = propia {
        println!("cerebro: uso la red que aprendió aquí");
        orbita_red::usar(Some(Arc::new(r)));
    }
}

/// El modelo que entiende por significado, si en esta PC hay uno: `cerebro/significado`, al lado de los archivos. Sin él, o si está a medias, se lee como siempre.
pub fn usar_significado(c: &Carpetas) {
    let d = std::env::var_os("ORBITA_SIGNIFICADO").map(PathBuf::from).or_else(|| carpeta(c).map(|d| d.join("significado")));
    let Some(d) = d.filter(|d| d.is_dir()) else { return };
    match orbita_significado::Lector::abrir(&d) {
        Ok(l) => {
            println!("cerebro: leo también con el modelo de significado");
            orbita_significado::usar(Some(Arc::new(l)));
        }
        Err(e) => eprintln!("cerebro: el modelo de significado no abre: {e}"),
    }
}

async fn noche(base: &PgPool, c: &Carpetas, n: &Negocio, empresa: i64) -> sqlx::Result<()> {
    let ahora = motor::ahora();
    let (hoy, minuto) = n.ajustes.local(ahora);
    if minuto < ESTUDIA {
        return Ok(());
    }
    let ayer = hoy - 1;
    let Some(d) = carpeta(c) else { return Ok(()) };
    if informes(&d).iter().any(|x| x.0 >= ayer) {
        return Ok(());
    }
    let datos = medir(base, n, empresa, ayer).await?;
    cerebro::regresa_de_credito(base, empresa, CREDITO_DIAS).await?;
    de_lo_que_dice(base, n, empresa, DOS_MESES).await?;
    // Si no se pudo anotar, no se estudia: se repetiría en cada vuelta.
    if let Err(e) = anotar_dia(&d, ayer, &datos) {
        eprintln!("cerebro: no se pudo guardar el informe: {e}");
        return Ok(());
    }
    {
        let (a, m, dd) = fecha(ayer);
        let _ = std::fs::write(d.join(format!("informe-{a}-{m:02}-{dd:02}.txt")), en_palabras(&datos, ayer));
        medicion::cerrar(base, &d, n, empresa, informes(&d).last().map(|x| x.0), ayer).await?;
        // Qué los dejó callados y qué los mantuvo conversando: con eso escoge desde hoy cómo cerrar cada respuesta.
        crate::jugadas::estudiar(base, empresa, ahora).await?;
        estudiar_aparte(empresa).await;
        usar_la_propia(c);
    }
    Ok(())
}

/// En otro programa y con la prioridad más baja: aprender no puede hacer lento el contestar.
async fn estudiar_aparte(empresa: i64) {
    let Ok(yo) = std::env::current_exe() else { return };
    let mut p = tokio::process::Command::new(yo);
    p.args(["entrenar-red", &empresa.to_string()]).stdin(std::process::Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    p.creation_flags(0x0800_0000 | 0x0000_0040);
    match tokio::time::timeout(Duration::from_secs(900), p.output()).await {
        Ok(Ok(o)) => println!("cerebro: {}", String::from_utf8_lossy(&o.stdout).lines().last().unwrap_or("no dijo nada")),
        Ok(Err(e)) => eprintln!("cerebro: no se pudo estudiar: {e}"),
        Err(_) => eprintln!("cerebro: estudiar tardó demasiado"),
    }
}

fn mediana(mut v: Vec<i64>) -> Option<i64> {
    v.sort_unstable();
    v.get(v.len() / 2).copied()
}

/// Mide los días que terminaron `ayer` y se lo cuenta al dueño, como lo hace sola cada cinco. `d`: dónde queda escrito.
pub async fn medicion(base: &PgPool, d: &Ruta, empresa: i64, primero: Option<i64>, ayer: i64, ahora: i64) -> sqlx::Result<(bool, bool)> {
    let n = motor::negocio(base, empresa).await?;
    Ok((medicion::cerrar(base, d, &n, empresa, primero, ayer).await?, medicion::contar(base, d, &n, empresa, ahora).await?))
}

/// Los números de un día, siempre las mismas cuentas para poder comparar.
pub(crate) async fn medir(base: &PgPool, n: &Negocio, empresa: i64, dia: i64) -> sqlx::Result<Value> {
    medir_dias(base, n, empresa, dia, 1).await
}

/// Los de varios días juntos, desde `dia`. Quien escribió dos días cuenta como un solo cliente.
pub(crate) async fn medir_dias(base: &PgPool, n: &Negocio, empresa: i64, dia: i64, cuantos: i64) -> sqlx::Result<Value> {
    let (desde, hasta) = (n.ajustes.instante(dia, 0), n.ajustes.instante(dia + cuantos, 0));
    let primero = cerebro::primero_desde(base, empresa, desde).await?;
    let v: Vec<Tanda> = cerebro::tandas(base, empresa, primero, 3000).await?.into_iter().filter(|t| (desde..hasta).contains(&t.fecha)).collect();
    let clientes: std::collections::HashSet<i64> = v.iter().map(|t| t.conversacion).collect();
    let piden: Vec<&Tanda> = v.iter().filter(|t| !sin_pedido(&t.dijo)).collect();
    // Después de contestarle, volvió a escribir.
    let siguio = |t: &Tanda| v.iter().any(|x| x.conversacion == t.conversacion && x.fecha > t.fecha);
    let de = |quien: bool| {
        let s: Vec<&&Tanda> = piden.iter().filter(|t| t.solo == Some(quien)).collect();
        json!({
            "respuestas": s.len(), "siguieron": s.iter().filter(|t| siguio(t)).count(),
            "espera": mediana(s.iter().filter_map(|t| t.espero).collect()), "mensajes": s.iter().map(|t| t.cuantos).sum::<i64>(),
        })
    };
    let cuenta = |c: &str| piden.iter().filter(|t| fallas(t, None, hasta).contains(&c)).count();
    let (mut acordadas, mut vinieron, mut faltaron) = (0, 0, 0);
    for d in dia..dia + cuantos {
        let (a, v, f) = cerebro::citas_del_dia(base, empresa, n.ajustes.instante(d, 0)).await?;
        (acordadas, vinieron, faltaron) = (acordadas + a, vinieron + v, faltaron + f);
    }
    Ok(json!({
        "clientes": clientes.len(), "piden": piden.len(), "orbita": de(true), "personas": de(false),
        "sin_respuesta": piden.iter().filter(|t| t.hizo.is_none()).count(),
        "no_entendio": cuenta("no_entendio"), "callo_de_mas": cuenta("no_contesto_eso"), "demoras": cuenta("demora"), "corregidas": cuenta("corregida"), "reclamos": cuenta("reclama"),
        "citas": acordadas, "vinieron": vinieron, "faltaron": faltaron,
    }))
}

/// El informe del día, dicho en palabras.
fn en_palabras(d: &Value, dia: i64) -> String {
    let (a, m, dd) = fecha(dia);
    let n = |c: &str| d.pointer(c).and_then(Value::as_i64).unwrap_or(0);
    let por_ciento = |a: i64, b: i64| if b > 0 { format!("{} %", 100 * a / b) } else { "—".into() };
    format!(
        "Órbita, {dd:02}/{m:02}/{a}\n\n\
         Escribieron {} clientes; pidieron algo {} veces.\n\
         Contestó Órbita: {} ({}), en {} segundos por lo general. Siguieron conversando {}.\n\
         Contestó una persona: {}. Siguieron conversando {}.\n\
         Sin respuesta: {}.\n\n\
         No entendió: {} ({}). Calló teniendo qué decir: {}. Demoras: {}. Corregidas por una persona: {}. Reclamos: {}.\n\n\
         Visitas acordadas: {}. De las que eran para ese día: vinieron {}, faltaron {}.\n",
        n("/clientes"), n("/piden"), n("/orbita/respuestas"), por_ciento(n("/orbita/respuestas"), n("/piden")), n("/orbita/espera"), por_ciento(n("/orbita/siguieron"), n("/orbita/respuestas")),
        n("/personas/respuestas"), por_ciento(n("/personas/siguieron"), n("/personas/respuestas")), n("/sin_respuesta"), n("/no_entendio"), por_ciento(n("/no_entendio"), n("/piden")),
        n("/callo_de_mas"), n("/demoras"), n("/corregidas"), n("/reclamos"), n("/citas"), n("/vinieron"), n("/faltaron"),
    )
}

/// Cómo va hoy, para leerlo en la consola.
pub async fn informe(base: &PgPool, empresa: i64) -> sqlx::Result<String> {
    let n = motor::negocio(base, empresa).await?;
    let (hoy, _) = n.ajustes.local(motor::ahora());
    let mut t = en_palabras(&medir(base, &n, empresa, hoy).await?, hoy);
    let mut clases: std::collections::BTreeMap<&str, usize> = Default::default();
    let fallos = cerebro::sin_arreglar(base, empresa, 7).await?;
    fallos.iter().for_each(|f| *clases.entry(f.clase.as_str()).or_default() += 1);
    t += &format!("\nEn la semana, por revisar: {}\n", clases.iter().map(|(c, n)| format!("{} {n}", c.replace('_', " "))).collect::<Vec<_>>().join(", "));
    t += &crate::jugadas::en_palabras(&n.ganchos).map(|x| format!("{x}\n")).unwrap_or_default();
    t += &format!("Sabe {} frases, {} datos que contestaste y espera {} respuestas tuyas.\n", n.casos.len(), n.saberes.len(), cerebro::abiertas(base, empresa).await?.len());
    for (_, x) in notas(&n) {
        t += &format!("{x}\n");
    }
    Ok(t)
}

// ───────────── La red aprende de aquí ─────────────

fn huella(t: &str) -> u32 {
    t.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

/// Aciertos sobre un examen: (cuántos acierta, cuántos acierta de los que da por seguros, cuántos da por seguros).
fn examinar(r: &Red, v: &[Ejemplo]) -> (usize, usize, usize) {
    v.iter().fold((0, 0, 0), |(a, b, c), e| {
        let l = r.leer(&e.texto);
        let Some((tema, certeza)) = l.first() else { return (a, b, c) };
        let bien = usize::from(*tema == e.tema);
        let segura = usize::from(*certeza >= 0.8);
        (a + bien, b + bien * segura, c + segura)
    })
}

/// En cuántas partes se reparte lo de aquí para el examen: cada una la contesta una red que estudió solo las otras.
const PARTES: u32 = 3;

/// Entrena una red con las frases de fábrica y lo que se ha escrito en este negocio. Manda solo si, con mensajes que no estudió, le gana a la
/// de fábrica y no se equivoca más estando segura. Devuelve lo que pasó, en palabras.
///
/// No se compara con la que está en uso: esa ya estudió todos estos mensajes, los acierta de memoria y ninguna nueva le ganaría (23-dic).
pub async fn estudiar(base: &PgPool, c: &Carpetas, empresa: i64) -> sqlx::Result<String> {
    // Lo que se enseñó a mano o se aprendió vale más que lo que entienden las reglas.
    let mut reales: Vec<Ejemplo> =
        orbita_datos::casos::listar(base, empresa).await?.into_iter().map(|x| Ejemplo { texto: x.frase, tema: x.tema, peso: 1.5 }).collect();
    let ensenados = reales.len();
    for t in cerebro::escritos(base, empresa, 8000).await? {
        let i = detectar(&t);
        let claros: Vec<&Intencion> = i.iter().filter(|x| !x.es_social()).collect();
        let tema = match (&claros[..], &i[..]) {
            ([uno], _) => **uno,
            ([], [uno]) => *uno,
            _ => continue,
        };
        reales.push(Ejemplo { texto: t, tema: tema.texto().into(), peso: 0.6 });
    }
    let temas_de_fabrica: std::collections::HashSet<&str> = semillas::frases(semillas::DE_FABRICA).iter().map(|x| x.0).collect();
    reales.retain(|e| temas_de_fabrica.contains(e.tema.as_str()));
    if reales.len() < 60 {
        return Ok(format!("Todavía hay pocos mensajes para aprender de aquí: {}", reales.len()));
    }
    let armar = |v: &[Ejemplo], semilla: u64| {
        let mut a = Azar::nuevo(semilla);
        let mut todo = semillas::ejemplos(semillas::DE_FABRICA, 12, &mut a);
        todo.extend(v.iter().flat_map(|e| semillas::variar(e, if e.peso > 1.0 { 6 } else { 2 }, &mut a)).collect::<Vec<_>>());
        todo
    };
    let antes = examinar(&orbita_red::base(), &reales);
    let ahora = (0..PARTES).fold((0, 0, 0), |(a, b, c), p| {
        let (examen, clase): (Vec<Ejemplo>, Vec<Ejemplo>) = reales.iter().cloned().partition(|e| huella(&e.texto) % PARTES == p);
        let x = examinar(&orbita_red::entrenar(&armar(&clase, 21 + u64::from(p)), Opciones::default()), &examen);
        (a + x.0, b + x.1, c + x.2)
    });
    let resumen = format!("de {} mensajes de aquí, sin haberlos estudiado, la de fábrica entiende {} y la que aprende aquí {}", reales.len(), antes.0, ahora.0);
    let errores = |x: (usize, usize, usize)| x.2 - x.1;
    if ahora.0 <= antes.0 || errores(ahora) > errores(antes) + reales.len() / 100 {
        return Ok(format!("Se queda la red que hay: {resumen}"));
    }
    // Pasó el examen: la que se guarda aprende también de esos.
    let mejor = orbita_red::entrenar(&armar(&reales, 22), Opciones::default());
    let Some(d) = carpeta(c) else { return Ok("No sé dónde guardarla".into()) };
    let guarda = || -> std::io::Result<()> {
        std::fs::create_dir_all(&d)?;
        let (destino, parcial) = (archivo_de_la_red(&d), d.join("propia.parcial"));
        std::fs::write(&parcial, mejor.guardar())?;
        std::fs::rename(parcial, destino)
    };
    Ok(match guarda() {
        Ok(()) => format!("Desde ahora manda la red nueva: {resumen}. Aprendió de {} mensajes de aquí, {ensenados} enseñados a mano", reales.len()),
        Err(e) => format!("No se pudo guardar la red nueva: {e}"),
    })
}

// ───────────── A la vista ─────────────

fn dueno(yo: &Yo) -> Result<(), Fallo> {
    if yo.persona.rol == Rol::Dueno { Ok(()) } else { Err(Fallo::NoExiste) }
}

/// Lo que sabe, lo que le falta y cómo le va.
pub(crate) async fn ver(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    dueno(&yo)?;
    let (b, empresa) = (&e.0.base, yo.persona.empresa);
    let n = motor::negocio(b, empresa).await?;
    let nombre = |id: Option<i64>| id.and_then(|id| n.vehiculos.iter().find(|v| v.id == id)).map(catalogo::corto);
    let mut clases: std::collections::BTreeMap<String, usize> = Default::default();
    let fallos = cerebro::sin_arreglar(b, empresa, 7).await?;
    fallos.iter().for_each(|f| *clases.entry(f.clase.clone()).or_default() += 1);
    let (hoy, _) = n.ajustes.local(motor::ahora());
    Ok(Json(json!({
        "preguntas": cerebro::abiertas(b, empresa).await?.iter().map(|p| json!({ "id": p.id, "conversacion": p.conversacion, "cliente": p.cliente, "vehiculo": nombre(p.vehiculo), "texto": p.texto, "fecha": p.creada * 1000 })).collect::<Vec<_>>(),
        "saberes": n.saberes.iter().map(|x| json!({ "id": x.id, "vehiculo": nombre(x.vehiculo), "pregunta": x.pregunta, "respuesta": x.respuesta, "usos": x.usos })).collect::<Vec<_>>(),
        "palabras": n.palabras.iter().map(|(dicho, es)| json!({ "dicho": dicho, "es": es })).collect::<Vec<_>>(),
        "notas": notas(&n).into_iter().map(|x| x.1).collect::<Vec<_>>(),
        "fallos": clases,
        "recientes": fallos.iter().take(25).map(|f| json!({ "conversacion": f.conversacion, "cliente": f.cliente, "clase": f.clase, "dijo": f.dijo, "hizo": f.hizo, "fecha": f.creado * 1000 })).collect::<Vec<_>>(),
        "arreglados": cerebro::arreglados(b, empresa, 7).await?.iter().take(15).map(|f| json!({ "dijo": f.dijo, "como": f.como })).collect::<Vec<_>>(),
        "hoy": medir(b, &n, empresa, hoy).await?,
        "dias": carpeta(&e.0.carpetas).map(|d| informes(&d)).unwrap_or_default().into_iter().take(30).map(|(d, x)| json!({ "fecha": n.ajustes.instante(d, 12 * 60) * 1000, "datos": x })).collect::<Vec<_>>(),
        "frases": n.casos.len(),
        "propia": carpeta(&e.0.carpetas).is_some_and(|d| archivo_de_la_red(&d).exists()),
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Contesta {
    respuesta: String,
}

/// El dueño contesta desde la pantalla lo que un cliente preguntó.
pub(crate) async fn contestar(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>, Json(d): Json<Contesta>) -> Result<Json<Value>, Fallo> {
    dueno(&yo)?;
    let r = d.respuesta.trim();
    if r.is_empty() || r.chars().count() > 300 {
        return Err(Fallo::Invalido("Escribe una respuesta corta"));
    }
    let (b, empresa) = (&e.0.base, yo.persona.empresa);
    let n = motor::negocio(b, empresa).await?;
    let (conversacion, mensaje, _) = cerebro::responder(b, empresa, id, r, true, "dueno").await?.ok_or(Fallo::NoExiste)?;
    let dicho = decirselo(b, &n, empresa, id, conversacion, mensaje, r).await?;
    Ok(Json(json!({ "enviado": dicho })))
}

pub(crate) async fn olvidar(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    dueno(&yo)?;
    if cerebro::olvidar(&e.0.base, yo.persona.empresa, id).await? { Ok(Json(json!({ "ok": true }))) } else { Err(Fallo::NoExiste) }
}

/// Lo que la red entiende de un mensaje, para probarla desde la pantalla.
pub(crate) async fn leer(State(_): State<Estado>, yo: Yo, Json(d): Json<Contesta>) -> Result<Json<Value>, Fallo> {
    dueno(&yo)?;
    let t: String = d.respuesta.chars().take(500).collect();
    let v = orbita_red::en_uso().leer(&t).into_iter().take(3).map(|(tema, p)| json!({ "tema": tema, "certeza": (p * 100.0).round() })).collect::<Vec<_>>();
    Ok(Json(json!({ "reglas": detectar(&t).iter().map(|i| i.texto()).collect::<Vec<_>>(), "red": v, "segura": lectura::intencion(&[&t]).map(|i| i.texto()) })))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn t(dijo: &str, hizo: Option<&str>) -> Tanda {
        Tanda { conversacion: 1, dijo: dijo.into(), hizo: hizo.map(str::to_owned), solo: hizo.map(|_| true), cuantos: 1, espero: hizo.map(|_| 30), fecha: 1000, ..Default::default() }
    }

    #[test]
    fn de_lo_que_dice_a_mano_toma_solo_el_dato() {
        for (t, dato) in [("No tiene, jefe", "No tiene"), ("Tiene 120 mil vecino", "Tiene 120 mil"), ("Sí, vecino", "Sí"), ("Sí, de fábrica.", "Sí, de fábrica"), ("Amigo", "Amigo")] {
            assert_eq!(sin_vocativo(t), dato);
        }
        for (c, t) in [(Campo::Aire, "No tiene, jefe"), (Campo::Dato, "Sí, vecino"), (Campo::Dato, "Fue taxi hasta el 2020"), (Campo::Kilometraje, "Tiene 120 mil"), (Campo::Dato, "2 dueños")] {
            assert!(dice_el_dato(c, t), "{t}");
        }
        for (c, t) in [(Campo::Aire, "Ya, vecino"), (Campo::Dato, "No sé de eso, jefe"), (Campo::Dato, "Uy, esa pregunta me corchó"), (Campo::Kilometraje, "Sí, jefe"), (Campo::Dato, "Déjeme confirmarle y le aviso"), (Campo::Aire, "Cuál?")] {
            assert!(!dice_el_dato(c, t), "{t}");
        }
    }

    #[test]
    fn prometer_averiguar_no_es_contestar() {
        for t in ["Disculpe mi estimado, sobre eso déjeme confirmarle bien ese dato y le aviso", "deme un momento", "voy a preguntar al dueño", "no se amigo, ya le digo", "Mañana le confirmo"] {
            assert!(promete_averiguar(t), "{t}");
            assert!(!es_respuesta(t), "{t}");
        }
        for t in ["No, es de uso particular", "Sí fue taxi hasta 2020", "No fue taxi, si quiere le confirmo con los papeles", "Era de una señora"] {
            assert!(!promete_averiguar(t), "{t}");
        }
        assert!(es_respuesta("No, es de uso particular") && es_respuesta("Era de una señora"));
    }

    #[test]
    fn ve_donde_fallo_y_donde_no() {
        assert!(fallas(&t("cuánto cuesta el megane?", Some("Está en $5.000")), None, 2000).is_empty());
        assert_eq!(fallas(&Tanda { motivo: Some("No queda claro qué pide".into()), ..t("208", None) }, None, 1100), ["no_entendio"]);
        assert_eq!(fallas(&t("tiene fotos del megane?", None), None, 9000), ["demora"]);
        assert!(fallas(&t("muchas gracias", None), None, 9000).is_empty(), "a las gracias no hay que contestar");
        assert_eq!(fallas(&Tanda { completo: Some("también hay el 206".into()), ..t("tiene algo más?", Some("Claro")) }, None, 2000), ["corregida"]);
        assert!(fallas(&t("eso no le pregunté", Some("Claro")), None, 2000).contains(&"reclama"));
        let antes = t("dónde están?", Some("Sí, está disponible"));
        assert!(fallas(&Tanda { fecha: 1500, ..t("la dirección por favor", Some("Claro")) }, Some(&antes), 2000).contains(&"insiste"));
    }

    #[test]
    fn aprende_solo_si_dos_senales_coinciden() {
        let base = [Caso { id: 1, frase: "en que calle es".into(), tema: "ubicacion".into(), origen: "chat".into(), usos: 0 }];
        let ensena = |dijo: &str, persona: &str| leccion(&Tanda { solo: Some(false), ..t(dijo, Some(persona)) }, &base).map(|x| x.1);
        assert_eq!(ensena("x dond qda eso pana", "Estamos en la calle principal, le paso la ubicación"), Some(Intencion::Ubicacion));
        assert_eq!(ensena("x dond qda eso pana", "Cómo está mi pana"), None, "la respuesta no dice nada");
        assert_eq!(ensena("y el de mi primo que tal", "Estamos en la calle principal, le paso la ubicación"), None, "la red no sospechaba eso");
    }

    #[test]
    fn reclama_al_rato_o_al_rato_de_abrir() {
        let toca = |m| cuando_toca((7, m), 510, 1050);
        assert_eq!([toca(600), toca(400), toca(1100)], [(7, 620), (7, 530), (8, 530)]);
    }

    #[test]
    fn sabe_si_lo_que_dijo_el_dueno_sirve_para_la_proxima() {
        for (x, si) in [("no, es de uso particular", true), ("sí tiene airbag", true), ("no sé, averiguo", false), ("cuál carro?", false), ("ya le digo", false), ("Ya mi pana", false), ("listo jefe", false), ("Sí, jefe", true)] {
            assert_eq!(es_respuesta(x), si, "{x}");
        }
    }

    #[test]
    fn cuenta_el_dia_en_palabras() {
        let d = json!({ "clientes": 12, "piden": 20, "orbita": { "respuestas": 15, "siguieron": 9, "espera": 31 }, "personas": { "respuestas": 3, "siguieron": 3 }, "sin_respuesta": 2, "no_entendio": 1, "citas": 2 });
        let x = en_palabras(&d, 20_809);
        assert!(x.contains("Contestó Órbita: 15 (75 %)") && x.contains("Visitas acordadas: 2"), "{x}");
    }
}
