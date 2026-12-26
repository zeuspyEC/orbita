//! Órbita mejora con cada dato nuevo, y todo dentro de esta PC. Aprende de tres cosas:
//!
//! 1. **Quién termina en una cita.** Los pesos de `interes.rs` empiezan con sentido común y se corrigen con lo que pasó.
//!    Unos pesos nuevos solo reemplazan a los que mandan si aciertan más con clientes que no vieron.
//! 2. **Qué forma de decirlo consigue respuesta.** De cada frase con varias versiones, sale más la que más contestan, sin
//!    dejar de probar las otras.
//! 3. **Qué contestó una persona donde Órbita no supo.** De ahí propone frases nuevas para la base de casos; las acepta
//!    el dueño.

use std::collections::HashMap;
use std::time::Duration;

use axum::Json;
use axum::extract::{Path, State};
use orbita_datos::aprender::{self, Dicho};
use orbita_datos::casos::{self, Caso};
use orbita_datos::catalogo::{self as vehiculos, Vehiculo};
use orbita_datos::flujos::{self, Linea};
use orbita_datos::sesiones::Rol;
use orbita_datos::sqlx::{self, PgPool};
use orbita_intenciones::{Intencion, cuando::cuando, detectar, normalizar};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::interes::{self, N, RASGOS, Rasgos};
use crate::{Estado, Fallo, Yo, flujos as motor};

/// Días de conversaciones de los que se aprende: lo de hace un año habla de otro patio.
const DIAS: i32 = 180;
/// Cuánto después de lo que dijo cuenta la cita.
const PLAZO: i64 = 21 * 86_400;
/// Con menos clientes que llegaron a una cita, o que no, no se saca ninguna conclusión.
const MINIMO: usize = 12;
/// Cuánto se confía en el sentido común frente a los datos.
const FUERZAS: [f64; 5] = [1.0, 3.0, 10.0, 30.0, 100.0];

// ───────────── Quién termina en una cita ─────────────

/// Dijo que viene, con día u hora, o que ya está en camino.
pub fn propone_venir(texto: &str) -> bool {
    let n = normalizar(texto);
    motor::ya_viene(&n)
        || (detectar(texto).iter().any(|i| matches!(i, Intencion::Dia | Intencion::Visita | Intencion::Prueba))
            && cuando(&n, 0).is_some_and(|c| c.dia.is_some() || c.minuto.is_some()))
}

/// Quien atiende dio la visita por hecha: «te espero», «al llegar pregunta por…». Vale como cita aunque el cliente lo haya
/// dicho por teléfono o en un audio.
pub fn da_por_hecha(texto: &str) -> bool {
    let n = normalizar(texto);
    ["te espero", "le espero", "lo espero", "la espero", "los espero", "al llegar pregunt"].iter().any(|x| n.contains(x))
}

/// Cuándo quedó en venir, si quedó: lo primero que lo diga, de cualquiera de los dos.
fn quedo_en_venir<'a>(lineas: impl Iterator<Item = (bool, Option<&'a str>, i64)>) -> Option<i64> {
    lineas.filter(|(propio, t, _)| t.is_some_and(|t| if *propio { da_por_hecha(t) } else { propone_venir(t) })).map(|x| x.2).min()
}

/// Un momento de una conversación: lo que se notaba entonces y si después hubo cita.
#[derive(Debug, Clone, Copy)]
pub struct Momento {
    pub cliente: i64,
    pub rasgos: Rasgos,
    pub cita: bool,
}

/// Parte cada conversación en momentos: uno por cada vez que el cliente terminó de escribir, hasta que dijo que venía.
pub fn momentos(charlas: &[Dicho], citas: &HashMap<i64, i64>, v: &[Vehiculo], ahora: i64) -> Vec<Momento> {
    let mut todos = vec![];
    for charla in charlas.chunk_by(|a, b| a.conversacion == b.conversacion) {
        let id = charla[0].conversacion;
        let dicho = quedo_en_venir(charla.iter().map(|m| (m.propio, m.texto.as_deref(), m.fecha)));
        let cita = [citas.get(&id).copied(), dicho].into_iter().flatten().min();
        let mut historia: Vec<Linea> = vec![];
        for (n, m) in charla.iter().enumerate() {
            if cita.is_some_and(|c| m.fecha >= c) {
                break;
            }
            historia.insert(0, Linea { texto: m.texto.clone(), propio: m.propio, tipo: m.tipo.clone(), fecha: m.fecha });
            let termino = !m.propio && charla.get(n + 1).is_none_or(|x| x.propio);
            if !termino {
                continue;
            }
            let hubo = cita.is_some_and(|c| c - m.fecha <= PLAZO);
            // De lo reciente todavía no se sabe cómo termina.
            if hubo || ahora - m.fecha > 7 * 86_400 {
                todos.push(Momento { cliente: id, rasgos: interes::rasgos(&historia, v, m.fecha), cita: hubo });
            }
        }
    }
    todos
}

/// Resuelve `a · x = b`, con `a` simétrica y positiva.
fn resolver(mut a: Vec<Rasgos>, mut b: Rasgos) -> Rasgos {
    for i in 0..N {
        let p = (i..N).max_by(|x, y| a[*x][i].abs().total_cmp(&a[*y][i].abs())).unwrap_or(i);
        a.swap(i, p);
        b.swap(i, p);
        let fila = a[i];
        if fila[i].abs() < 1e-12 {
            continue;
        }
        for f in i + 1..N {
            let k = a[f][i] / fila[i];
            for (x, y) in a[f].iter_mut().zip(fila).skip(i) {
                *x -= k * y;
            }
            b[f] -= k * b[i];
        }
    }
    let mut x = [0.0; N];
    for i in (0..N).rev() {
        let suma: f64 = (i + 1..N).map(|j| a[i][j] * x[j]).sum();
        x[i] = if a[i][i].abs() < 1e-12 { 0.0 } else { (b[i] - suma) / a[i][i] };
    }
    x
}

/// Los pesos que mejor explican lo que pasó sin alejarse de `partida` más de lo que piden los datos. Quien habló mucho no
/// manda más que quien habló poco.
pub fn ajustar(m: &[&Momento], partida: &Rasgos, fuerza: f64) -> Rasgos {
    let mut veces: HashMap<i64, f64> = HashMap::new();
    for x in m {
        *veces.entry(x.cliente).or_default() += 1.0;
    }
    let mut w = *partida;
    for _ in 0..40 {
        let mut a = vec![[0.0; N]; N];
        let mut g = [0.0; N];
        for i in 0..N {
            a[i][i] = fuerza;
            g[i] = -fuerza * (w[i] - partida[i]);
        }
        for x in m {
            let peso = 1.0 / veces[&x.cliente].sqrt();
            let p = interes::probabilidad(&x.rasgos, &w);
            let (error, curva) = (f64::from(u8::from(x.cita)) - p, (p * (1.0 - p)).max(1e-6));
            for i in (0..N).filter(|i| x.rasgos[*i] != 0.0) {
                g[i] += peso * error * x.rasgos[i];
                for (celda, r) in a[i].iter_mut().zip(x.rasgos) {
                    *celda += peso * curva * x.rasgos[i] * r;
                }
            }
        }
        let paso = resolver(a, g);
        let mayor = paso.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
        for (x, p) in w.iter_mut().zip(paso) {
            *x += p.clamp(-2.0, 2.0);
        }
        if mayor < 1e-6 {
            break;
        }
    }
    w
}

/// Qué tan bien ordena: la probabilidad de darle más puntos a uno que llegó a la cita que a uno que no. 0,5 es azar.
pub fn acierto(notas: &[(f64, bool)]) -> f64 {
    type Notas = Vec<(f64, bool)>;
    let (si, no): (Notas, Notas) = notas.iter().partition(|x| x.1);
    if si.is_empty() || no.is_empty() {
        return 0.5;
    }
    let gana: f64 = si
        .iter()
        .flat_map(|a| no.iter().map(move |b| a.0.total_cmp(&b.0)))
        .map(|o| match o {
            std::cmp::Ordering::Greater => 1.0,
            std::cmp::Ordering::Equal => 0.5,
            std::cmp::Ordering::Less => 0.0,
        })
        .sum();
    gana / (si.len() * no.len()) as f64
}

/// Cuánto se equivoca, castigando la seguridad en lo falso.
fn error(notas: &[(f64, bool)]) -> f64 {
    let e: f64 = notas.iter().map(|(p, si)| -(if *si { *p } else { 1.0 - *p }).clamp(1e-6, 1.0).ln()).sum();
    e / notas.len().max(1) as f64
}

#[derive(Debug, Clone)]
pub struct Informe {
    pub momentos: usize,
    pub clientes: usize,
    pub con_cita: usize,
    /// Acierto y error con clientes que no vio: de lo aprendido y del sentido común solo.
    pub aprendido: (f64, f64),
    pub partida: (f64, f64),
    pub pesos: Rasgos,
}

/// Prueba cada fuerza con clientes que no vio y se queda con la que menos se equivoca. `None`: faltan casos.
pub fn estudiar(m: &[Momento]) -> Option<Informe> {
    let mut clientes: Vec<(i64, bool)> = vec![];
    for x in m {
        match clientes.iter_mut().find(|c| c.0 == x.cliente) {
            Some(c) => c.1 |= x.cita,
            None => clientes.push((x.cliente, x.cita)),
        }
    }
    let con_cita = clientes.iter().filter(|c| c.1).count();
    if con_cita < MINIMO || clientes.len() - con_cita < MINIMO {
        return None;
    }
    let inicial = interes::de_partida();
    // Cinco grupos con la misma mezcla de los que llegaron y los que no.
    let mut grupo: HashMap<i64, usize> = HashMap::new();
    for si in [true, false] {
        for (n, c) in clientes.iter().filter(|c| c.1 == si).enumerate() {
            grupo.insert(c.0, n % 5);
        }
    }
    let notas = |f: f64| -> Vec<(f64, bool)> {
        let mut v = vec![];
        for g in 0..5 {
            let (fuera, dentro): (Vec<&Momento>, Vec<&Momento>) = m.iter().partition(|x| grupo[&x.cliente] == g);
            let w = ajustar(&dentro, &inicial, f);
            v.extend(fuera.iter().map(|x| (interes::probabilidad(&x.rasgos, &w), x.cita)));
        }
        v
    };
    let (fuerza, mejores) = FUERZAS.iter().map(|f| (*f, notas(*f))).min_by(|a, b| error(&a.1).total_cmp(&error(&b.1)))?;
    let solas: Vec<(f64, bool)> = m.iter().map(|x| (interes::probabilidad(&x.rasgos, &inicial), x.cita)).collect();
    Some(Informe {
        momentos: m.len(),
        clientes: clientes.len(),
        con_cita,
        aprendido: (acierto(&mejores), error(&mejores)),
        partida: (acierto(&solas), error(&solas)),
        pesos: ajustar(&m.iter().collect::<Vec<_>>(), &inicial, fuerza),
    })
}

/// Los pesos que mandan: los aprendidos o, si todavía no hay, los de partida.
pub async fn pesos(base: &PgPool, empresa: i64) -> sqlx::Result<Rasgos> {
    let m = aprender::vigente(base, empresa, "cita").await?;
    Ok(m.and_then(|m| leer(&m.pesos)).unwrap_or_else(interes::de_partida))
}

/// Por nombre: si mañana hay rasgos nuevos, los pesos viejos siguen sirviendo.
fn leer(t: &str) -> Option<Rasgos> {
    let d: HashMap<String, f64> = serde_json::from_str(t).ok()?;
    let mut w = interes::de_partida();
    for (x, r) in w.iter_mut().zip(RASGOS) {
        if let Some(p) = d.get(r.0).filter(|p| p.is_finite()) {
            *x = *p;
        }
    }
    Some(w)
}

fn escribir(w: &Rasgos) -> String {
    let d: HashMap<&str, f64> = RASGOS.iter().zip(w).map(|(r, w)| (r.0, (w * 10_000.0).round() / 10_000.0)).collect();
    json!(d).to_string()
}

/// Los momentos de una empresa, listos para estudiar.
pub async fn momentos_de(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Momento>> {
    let charlas = aprender::charlas(base, empresa, DIAS).await?;
    let citas: HashMap<i64, i64> = aprender::con_cita(base, empresa).await?.into_iter().collect();
    let v = vehiculos::listar(base, empresa).await?;
    let ahora = motor::ahora();
    Ok(tokio::task::spawn_blocking(move || momentos(&charlas, &citas, &v, ahora)).await.unwrap_or_default())
}

/// Repasa todo lo hablado y guarda lo aprendido. Manda desde ahora solo si se equivoca menos que el sentido común.
pub async fn estudiar_empresa(base: &PgPool, empresa: i64) -> sqlx::Result<Option<Informe>> {
    let m = momentos_de(base, empresa).await?;
    let Some(i) = tokio::task::spawn_blocking(move || estudiar(&m)).await.unwrap_or(None) else { return Ok(None) };
    aprender::guardar_modelo(base, empresa, "cita", &escribir(&i.pesos), i.aprendido.0, i.clientes as i32, i.aprendido.1 < i.partida.1).await?;
    Ok(Some(i))
}

/// Solo números, un momento por renglón, para entrenar en otra parte (Colab): los rasgos y si hubo cita. El cliente va
/// como un número de orden que no corresponde a nada de la base.
pub fn en_csv(m: &[Momento]) -> String {
    let mut orden: HashMap<i64, usize> = HashMap::new();
    let mut s = format!("cliente,cita,{}\n", RASGOS.map(|r| r.0).join(","));
    for x in m {
        let n = orden.len();
        let c = *orden.entry(x.cliente).or_insert(n);
        s += &format!("{c},{},{}\n", u8::from(x.cita), x.rasgos.map(|v| format!("{v:.4}")).join(","));
    }
    s
}

/// Pesos que llegan de fuera (Colab): se prueban aquí con los clientes de verdad y mandan solo si se equivocan menos que
/// los que mandan hoy.
pub async fn recibir(base: &PgPool, empresa: i64, texto: &str) -> Result<(f64, f64, bool), String> {
    let nuevos = leer(texto).ok_or("Ese archivo no trae pesos de Órbita")?;
    let m = momentos_de(base, empresa).await.map_err(|e| e.to_string())?;
    if m.is_empty() {
        return Err("Todavía no hay conversaciones terminadas para comprobarlos".into());
    }
    let hoy = pesos(base, empresa).await.map_err(|e| e.to_string())?;
    let notas = |w: &Rasgos| m.iter().map(|x| (interes::probabilidad(&x.rasgos, w), x.cita)).collect::<Vec<_>>();
    let (a, b) = (notas(&nuevos), notas(&hoy));
    let mejor = error(&a) < error(&b);
    let clientes = m.iter().map(|x| x.cliente).collect::<std::collections::HashSet<_>>().len();
    aprender::guardar_modelo(base, empresa, "cita", &escribir(&nuevos), acierto(&a), clientes as i32, mejor).await.map_err(|e| e.to_string())?;
    Ok((acierto(&a), acierto(&b), mejor))
}

/// Mide a los clientes que escribieron desde la última vez.
pub async fn medir_pendientes(base: &PgPool) -> sqlx::Result<usize> {
    let mut negocios: HashMap<i64, (Rasgos, Vec<Vehiculo>)> = HashMap::new();
    let lista = aprender::por_medir(base).await?;
    for (empresa, conversacion, leido) in &lista {
        if !negocios.contains_key(empresa) {
            negocios.insert(*empresa, (pesos(base, *empresa).await?, vehiculos::listar(base, *empresa).await?));
        }
        let (w, v) = &negocios[empresa];
        let historia = flujos::historia(base, *conversacion).await?;
        let i = interes::medir(&historia, v, motor::ahora(), w);
        let propuso = quedo_en_venir(historia.iter().map(|l| (l.propio, l.texto.as_deref(), l.fecha)));
        let quiere = crate::hilo::el_de_ahora(&historia, v).map(|x| crate::catalogo::para_leer(x, v));
        aprender::medida(base, *conversacion, *leido, i.puntos, &i.motivos, propuso, quiere.as_deref()).await?;
    }
    Ok(lista.len())
}

// ───────────── Qué forma de decirlo consigue respuesta ─────────────

/// Frase → veces que salió y veces que contestaron.
pub type Ganchos = HashMap<String, (i64, i64)>;

pub async fn ganchos(base: &PgPool, empresa: i64) -> sqlx::Result<Ganchos> {
    Ok(aprender::ganchos(base, empresa).await?.into_iter().map(|(t, n, r)| (t, (n, r))).collect())
}

/// Cuál de las versiones decir. Mientras no se sabe cuál rinde, se turnan; después sale más la que más contestan, con un
/// margen para la que se ha probado poco. `turno` reparte los empates.
pub fn elegir(versiones: &[&str], g: &Ganchos, turno: usize) -> usize {
    let n = versiones.len().max(1);
    let datos: Vec<(f64, f64)> = versiones.iter().map(|v| g.get(*v).map_or((0.0, 0.0), |x| (x.0 as f64, x.1 as f64))).collect();
    let total: f64 = datos.iter().map(|x| x.0).sum();
    let nota = |i: usize| {
        let (veces, si) = datos.get(i).copied().unwrap_or_default();
        (si + 1.0) / (veces + 2.0) + 0.5 * ((total + 1.0).ln() / (veces + 1.0)).sqrt()
    };
    // Empieza por la que toca: si empatan, gana esa.
    (0..n).map(|k| (turno + k) % n).fold(turno % n, |mejor, i| if nota(i) > nota(mejor) + 1e-9 { i } else { mejor })
}

// ───────────── Qué contestó una persona donde Órbita no supo ─────────────

/// El tema que se deduce de cómo contestó una persona. Ante la duda, ninguno.
pub fn tema_de(respuesta: Option<&str>, tipos: &[String]) -> Option<Intencion> {
    let tiene = |t: &str| tipos.iter().any(|x| x == t);
    if tiene("ubicacion") {
        return Some(Intencion::Ubicacion);
    }
    let dice = respuesta.unwrap_or_default();
    let breve = dice.split_whitespace().count() < 12;
    if tiene("documento") && breve {
        return Some(Intencion::Catalogo);
    }
    if tiene("imagen") && breve {
        return Some(Intencion::Fotos);
    }
    use Intencion::{Cambio, Contado, Deuda, Garantia, Horario, Papeles, Precio, Ubicacion};
    let v: Vec<Intencion> = detectar(dice).into_iter().filter(|i| !i.es_social()).collect();
    match v[..] {
        [i] if matches!(i, Ubicacion | Horario | Precio | Contado | Papeles | Garantia | Cambio | Deuda) => Some(i),
        _ => None,
    }
}

/// De lo que contestó una persona donde Órbita no supo, saca frases nuevas para que el dueño las apruebe.
pub async fn proponer_casos(base: &PgPool, empresa: i64) -> sqlx::Result<()> {
    for c in aprender::contestadas(base, empresa).await? {
        if let Some(i) = tema_de(c.respuesta.as_deref(), &c.tipos) {
            aprender::sugerir(base, empresa, &c, i.texto()).await?;
        }
    }
    Ok(())
}

/// Cada cuánto se busca a quién medir.
const RONDA: Duration = Duration::from_secs(5);
/// Rondas entre un estudio y el siguiente: seis horas.
const ESTUDIO: u32 = 4320;

/// En segundo plano: mide lo nuevo cada pocos segundos y, cada seis horas, vuelve a estudiar lo que pasó.
pub async fn mantener(base: PgPool) {
    let mut vuelta = 0u32;
    loop {
        let r: sqlx::Result<()> = async {
            while medir_pendientes(&base).await? > 0 {
                tokio::time::sleep(Duration::from_millis(400)).await;
            }
            if vuelta.is_multiple_of(ESTUDIO) {
                for e in flujos::empresas(&base).await? {
                    proponer_casos(&base, e).await?;
                    if let Some(i) = estudiar_empresa(&base, e).await? {
                        println!("aprendizaje: {} clientes, acierto {:.2} (sentido común {:.2})", i.clientes, i.aprendido.0, i.partida.0);
                    }
                }
            }
            Ok(())
        }
        .await;
        if let Err(e) = r {
            eprintln!("aprendizaje: {e}");
            tokio::time::sleep(RONDA * 12).await;
        }
        vuelta = vuelta.wrapping_add(1);
        tokio::time::sleep(RONDA).await;
    }
}

// ───────────── Rutas ─────────────

fn dueno(yo: &Yo) -> Result<(), Fallo> {
    if yo.persona.rol == Rol::Dueno { Ok(()) } else { Err(Fallo::NoExiste) }
}

/// Cómo va el negocio hacia la cita y qué se ha aprendido, en los últimos `dias`.
pub(crate) async fn medicion(State(e): State<Estado>, yo: Yo, Path(dias): Path<i32>) -> Result<Json<Value>, Fallo> {
    dueno(&yo)?;
    let dias = dias.clamp(1, 365);
    let (b, empresa) = (&e.0.base, yo.persona.empresa);
    let m = aprender::embudo(b, empresa, dias).await?;
    let t = aprender::tiempos(b, empresa, dias).await?;
    let w = aprender::trabajo(b, empresa, dias).await?;
    let sin_catalogo = orbita_datos::faltas::cuantas(b, empresa, dias).await?;
    let modelos = aprender::modelos(b, empresa, "cita").await?;
    let manda = modelos.iter().find(|x| x.vigente);
    let pesos = manda.and_then(|x| leer(&x.pesos)).unwrap_or_else(interes::de_partida);
    let mut empuja: Vec<(f64, &str)> = RASGOS.iter().zip(pesos).skip(1).map(|(r, w)| (w, r.2)).collect();
    empuja.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut frases = aprender::ganchos(b, empresa).await?;
    // De la que más contestan a la que menos.
    frases.sort_by(|a, b| (b.2 * a.1.max(1)).cmp(&(a.2 * b.1.max(1))));
    let nuevas = aprender::sugerencias(b, empresa).await?;
    let meta = flujos::ajustes(b, empresa).await?.meta;
    Ok(Json(json!({
        "dias": dias, "meta": meta, "frenado": flujos::frenado(b, empresa).await?.map(|s| s * 1000),
        "embudo": { "hablados": m.hablados, "siguieron": m.siguieron, "conCita": m.con_cita, "faltaFecha": m.falta_fecha,
                    "curiosos": m.curiosos, "vinieron": m.vinieron, "noVinieron": m.no_vinieron },
        "tiempos": t.iter().map(|x| json!({ "solo": x.solo, "veces": x.veces, "mitad": x.mitad.round(), "casiTodos": x.casi_todos.round() })).collect::<Vec<_>>(),
        "trabajo": { "contestadas": w.contestadas, "calladas": w.calladas, "frenadas": w.frenadas, "retomadas": w.retomadas,
                     "naturalidad": w.naturalidad.map(f64::round), "sinRespuesta": w.sin_respuesta, "enviados": w.enviados,
                     "sinCatalogo": { "veces": sin_catalogo.0, "clientes": sin_catalogo.1 } },
        "aprendido": {
            "acierto": manda.map(|x| x.acierto), "clientes": manda.map(|x| x.casos), "veces": modelos.len(),
            "historia": modelos.iter().rev().map(|x| json!({ "fecha": x.fecha, "acierto": x.acierto, "clientes": x.casos, "manda": x.vigente })).collect::<Vec<_>>(),
            "empuja": empuja.iter().map(|x| json!({ "que": x.1, "peso": (x.0 * 100.0).round() / 100.0 })).collect::<Vec<_>>(),
        },
        "frases": frases.iter().take(30).map(|x| json!({ "texto": x.0, "veces": x.1, "contestaron": x.2 })).collect::<Vec<_>>(),
        "sugerencias": nuevas.iter().map(|s| json!({ "id": s.id, "conversacion": s.conversacion, "frase": s.frase, "tema": s.tema, "respuesta": s.respuesta })).collect::<Vec<_>>(),
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Resuelta {
    aceptar: bool,
}

pub(crate) async fn resolver_sugerencia(
    State(e): State<Estado>,
    yo: Yo,
    Path(id): Path<i64>,
    Json(d): Json<Resuelta>,
) -> Result<Json<Value>, Fallo> {
    dueno(&yo)?;
    let (frase, tema) = aprender::resolver(&e.0.base, &yo.persona, id, d.aceptar).await?.ok_or(Fallo::NoExiste)?;
    if d.aceptar {
        casos::guardar(&e.0.base, yo.persona.empresa, &[Caso { id: 0, frase, tema, origen: "chat".into(), usos: 0 }]).await?;
    }
    Ok(Json(json!({ "hecho": id })))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const DIA: i64 = 86_400;

    fn dicho(c: i64, propio: bool, t: &str, fecha: i64) -> Dicho {
        Dicho { conversacion: c, propio, tipo: "texto".into(), texto: Some(t.into()), fecha }
    }

    #[test]
    fn sabe_cuando_un_cliente_dice_que_viene() {
        for t in ["voy mañana a las 10", "ya estoy afuera", "puedo ir el sábado", "en 20 minutos llego", "ok mañana me acerco"] {
            assert!(propone_venir(t), "{t}");
        }
        for t in ["precio del kia", "gracias", "mañana le aviso", "qué kilometraje tiene", "mañana abren"] {
            assert!(!propone_venir(t), "{t}");
        }
        assert!(da_por_hecha("Al llegar pregunte por Ana") && !da_por_hecha("le paso las fotos"));
    }

    #[test]
    fn aprende_de_como_terminaron_y_no_de_lo_que_paso_despues() {
        let charla = [
            dicho(1, false, "hola precio del carro", 100),
            dicho(1, true, "8.900", 200),
            dicho(1, false, "dónde quedan?", 300),
            dicho(1, true, "En el norte", 400),
            dicho(1, false, "voy mañana a las 10", 500),
            dicho(1, true, "te espero", 600),
            dicho(1, false, "ya llegué", 700),
        ];
        let m = momentos(&charla, &HashMap::new(), &[], 100 * DIA);
        assert_eq!(m.len(), 2, "solo lo de antes de decir que venía");
        assert!(m.iter().all(|x| x.cita));
        // Lo que todavía puede terminar bien no cuenta como fracaso.
        assert!(momentos(&charla[..3], &HashMap::new(), &[], 300 + DIA).is_empty());
        assert!(!momentos(&charla[..3], &HashMap::new(), &[], 300 + 30 * DIA)[0].cita);
    }

    fn lugar(n: &str) -> usize {
        RASGOS.iter().position(|r| r.0 == n).unwrap()
    }

    /// Clientes inventados donde solo importan dos rasgos, uno al revés de lo que dice el sentido común.
    fn inventados(n: usize) -> Vec<Momento> {
        (0..n)
            .map(|i| {
                let mut r = [0.0; N];
                r[0] = 1.0;
                r[lugar("fotos")] = f64::from(u8::from(i % 2 == 0));
                r[lugar("urgencia")] = f64::from(u8::from(i % 5 == 0));
                // Con fotos casi siempre hay cita; con urgencia, casi nunca.
                Momento { cliente: i as i64, rasgos: r, cita: (i % 2 == 0 && i % 5 != 0) != (i % 17 == 0) }
            })
            .collect()
    }

    #[test]
    fn con_pocos_casos_no_concluye_y_con_muchos_corrige_el_sentido_comun() {
        assert!(estudiar(&inventados(15)).is_none());
        let i = estudiar(&inventados(300)).unwrap();
        assert!(i.aprendido.0 > 0.85 && i.aprendido.1 < i.partida.1, "{:?} {:?}", i.aprendido, i.partida);
        let peso = |n: &str| i.pesos[lugar(n)];
        assert!(peso("fotos") > 1.5 && peso("urgencia") < 0.0, "{} {}", peso("fotos"), peso("urgencia"));
        // De lo que no vio nada, sigue pensando lo mismo.
        assert!((peso("dinero") - 1.3).abs() < 1e-6);
        let vuelta = leer(&escribir(&i.pesos)).unwrap();
        assert!(vuelta.iter().zip(i.pesos).all(|(a, b)| (a - b).abs() < 1e-4));
        assert!(leer("[]").is_none());
    }

    #[test]
    fn lo_que_sale_para_entrenar_fuera_son_solo_numeros() {
        let t = en_csv(&inventados(3));
        let mut l = t.lines();
        assert!(l.next().unwrap().starts_with("cliente,cita,base,urgencia"));
        assert!(l.all(|r| r.split(',').count() == N + 2 && r.split(',').all(|c| c.parse::<f64>().is_ok())));
    }

    #[test]
    fn sale_mas_la_frase_que_mas_contestan_sin_dejar_de_probar() {
        let v = ["a", "b", "c"];
        let g = Ganchos::new();
        assert_eq!([0, 1, 2, 3].map(|t| elegir(&v, &g, t)), [0, 1, 2, 0], "al principio se turnan");
        let g: Ganchos = [("a".into(), (40, 4)), ("b".into(), (40, 24)), ("c".into(), (40, 6))].into();
        assert!((0..6).all(|t| elegir(&v, &g, t) == 1));
        let g: Ganchos = [("a".into(), (40, 20)), ("b".into(), (40, 24))].into();
        assert_eq!(elegir(&v, &g, 0), 2, "la que no se ha probado merece su oportunidad");
    }

    #[test]
    fn deduce_el_tema_de_como_contesto_una_persona() {
        let t = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        assert_eq!(tema_de(None, &t(&["ubicacion"])), Some(Intencion::Ubicacion));
        assert_eq!(tema_de(Some("claro"), &t(&["imagen", "texto"])), Some(Intencion::Fotos));
        assert_eq!(tema_de(None, &t(&["documento"])), Some(Intencion::Catalogo));
        assert_eq!(tema_de(Some("ya le confirmo"), &t(&["texto"])), None);
    }
}
