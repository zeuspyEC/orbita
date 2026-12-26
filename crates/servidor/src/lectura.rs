//! Lo que la red neuronal (`orbita-red`) entiende de un mensaje que las reglas no reconocieron. Segura, se contesta; si solo le parece,
//! se le pregunta al cliente con naturalidad; si no, nadie adivina.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use orbita_intenciones::cuando::cuando;
use orbita_intenciones::{Intencion, detectar, normalizar};
use orbita_red::{Red, con_lecciones, en_uso};
use orbita_significado::Lector;

use crate::flujos::{Contestacion, Situacion, dudar, frase, omitir, ya_escrita};
use crate::promesas;

/// Medido con mensajes reales que nunca vio: con esta certeza acertó 38 de 38 (`docs/RED.md`).
const SEGURA: f32 = 0.8;
/// Con esta acierta nueve de cada diez: alcanza para preguntar, no para afirmar.
const QUIZA: f32 = 0.5;
/// A la red de las lecciones se le cree desde aquí: con 199 mensajes que nunca vio, de 88 bien contestados se pasa a 104, y los errores suben de 23 a 25.
const LECCIONES: f32 = 0.7;

/// Lo más probable de un mensaje. Si nombra un día, «viene», «ese día» y «sí» contestan lo mismo, y su certeza se suma: repartida entre las
/// tres, un «ya mi bro mañana estare por ahi» se quedó sin entender (un cliente real, 22-dic).
fn leer_entero(red: &Red, t: &str) -> Option<(String, f32)> {
    lo_mas(&red.leer(t), t)
}

fn lo_mas(v: &[(&str, f32)], t: &str) -> Option<(String, f32)> {
    let mas = v.first().map(|x| (x.0.to_owned(), x.1))?;
    if cuando(&normalizar(t), 0).is_some_and(|c| c.dia.is_some()) {
        let viene: f32 = v.iter().filter(|x| matches!(x.0, "visita" | "dia" | "si")).map(|x| x.1).sum();
        if viene > mas.1 {
            return Some(("visita".into(), viene));
        }
    }
    Some(mas)
}

type Leido = (Arc<Red>, HashMap<String, Option<(String, f32)>>);

/// Lo mismo, sin leer dos veces. Para una sola respuesta se le pregunta decenas de veces por el mismo mensaje, y cada lectura cuesta casi dos milésimas:
/// «Ponerse al día» tardaba veinte segundos con 33 clientes (24-dic). Cada red recuerda lo suyo: si se cambia por otra, se lee de nuevo.
fn lo_que_mas(red: &Arc<Red>, t: &str) -> Option<(String, f32)> {
    const REDES: usize = 2;
    const MENSAJES: usize = 500;
    thread_local!(static LEIDOS: RefCell<Vec<Leido>> = const { RefCell::new(vec![]) });
    LEIDOS.with_borrow_mut(|v| {
        let i = v.iter().position(|x| Arc::ptr_eq(&x.0, red)).unwrap_or_else(|| {
            if v.len() >= REDES {
                v.remove(0);
            }
            v.push((red.clone(), HashMap::new()));
            v.len() - 1
        });
        let leidos = &mut v[i].1;
        if let Some(x) = leidos.get(t) {
            return x.clone();
        }
        if leidos.len() >= MENSAJES {
            leidos.clear();
        }
        let x = leer_entero(red, t);
        leidos.insert(t.to_owned(), x.clone());
        x
    })
}

/// Cuánto pesa cada lector: la red de siempre, la de las lecciones y el modelo de significado. Elegido con 386 mensajes reales de estudio, contestados por
/// modelos que no los habían visto; el examen se miró después (`docs/RED.md`).
const PESOS: [f32; 3] = [1.0, 1.0, 2.0];
/// Desde qué certeza de los tres juntos se afirma, y desde cuál se pregunta. No se comparan con las de una red sola: tres lectores que discrepan se
/// restan certeza, y por eso juntos se equivocan menos con números más bajos.
const JUNTOS_SEGURA: f32 = 0.55;
const JUNTOS_QUIZA: f32 = 0.4;

/// La certeza de los tres juntos, dicha en la escala de siempre (`QUIZA` y `SEGURA`).
fn en_la_escala(p: f32) -> f32 {
    if p < JUNTOS_QUIZA {
        p / JUNTOS_QUIZA * QUIZA
    } else if p < JUNTOS_SEGURA {
        QUIZA + (p - JUNTOS_QUIZA) / (JUNTOS_SEGURA - JUNTOS_QUIZA) * (SEGURA - QUIZA)
    } else {
        SEGURA + (p - JUNTOS_SEGURA) / (1.0 - JUNTOS_SEGURA) * (1.0 - SEGURA)
    }
}

/// Los tres juntos, del tema más al menos probable. Cada uno se equivoca en cosas distintas: las redes miran cómo está escrito; el modelo, qué significa.
fn unir<'a>(tres: [&[(&'a str, f32)]; 3]) -> Vec<(&'a str, f32)> {
    let mut suma: HashMap<&str, f32> = HashMap::new();
    for (v, peso) in tres.iter().zip(PESOS) {
        for (tema, p) in *v {
            *suma.entry(*tema).or_default() += p * peso / PESOS.iter().sum::<f32>();
        }
    }
    let mut v: Vec<(&str, f32)> = suma.into_iter().collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
    v
}

fn leer_juntos(l: &Lector, una: &Red, t: &str) -> Option<(String, f32)> {
    let de_siempre = una.leer(t);
    let sola = lo_mas(&de_siempre, t);
    // Segura la red de siempre, manda ella: así lo nuevo no daña lo que ya se hacía bien, y no hace falta leer dos veces más.
    if sola.as_ref().is_some_and(|x| x.1 >= SEGURA) {
        return sola;
    }
    match l.leer(t) {
        Ok(significa) => lo_mas(&unir([&de_siempre, &con_lecciones().leer(t), &significa]), t).map(|x| (x.0, en_la_escala(x.1.min(1.0)))),
        // Contesta la red de siempre: peor que los tres, pero nunca callada.
        Err(e) => {
            eprintln!("lectura: el modelo de significado falló: {e}");
            sola
        }
    }
}

/// Con qué lectores se leyó, y lo leído.
type Juntos = Option<(Arc<Lector>, Arc<Red>, HashMap<String, Option<(String, f32)>>)>;

/// Lo mismo, sin leer dos veces y para todos los hilos: el modelo tarda unas treinta milésimas.
fn juntos(l: &Arc<Lector>, t: &str) -> Option<(String, f32)> {
    const MENSAJES: usize = 2000;
    static LEIDOS: Mutex<Juntos> = Mutex::new(None);
    let una = en_uso();
    let mismos = |x: &(Arc<Lector>, Arc<Red>, HashMap<_, _>)| Arc::ptr_eq(&x.0, l) && Arc::ptr_eq(&x.1, &una);
    if let Some(x) = LEIDOS.lock().unwrap_or_else(PoisonError::into_inner).as_ref().filter(|x| mismos(x)).and_then(|x| x.2.get(t)) {
        return x.clone();
    }
    let x = leer_juntos(l, &una, t);
    let mut leidos = LEIDOS.lock().unwrap_or_else(PoisonError::into_inner);
    if !leidos.as_ref().is_some_and(|x| mismos(x) && x.2.len() < MENSAJES) {
        *leidos = Some((l.clone(), una, HashMap::new()));
    }
    if let Some(v) = leidos.as_mut() {
        v.2.insert(t.to_owned(), x.clone());
    }
    x
}

/// Puede que diga que viene. Solo alcanza si se le acaba de invitar.
pub(crate) fn quiza_viene(textos: &[&str]) -> bool {
    tema(textos).is_some_and(|x| matches!(x.0.as_str(), "visita" | "dia") && x.1 >= QUIZA)
}

/// Lo que solo conoce la red de las lecciones: está trabajando, se le borraron los mensajes, va a mirar, ya viene, en qué terminal está, pide consejo, ve un
/// golpe, quiere verlo por dentro.
const DE_LECCIONES: [&str; 29] = [
    "trabaja", "borrado", "mira", "viene", "terminal", "consejo", "dano", "interior",
    // Lo que casi nadie pregunta (`otros_temas.rs`).
    "transferencia", "parqueadero", "metro", "no_estaba", "con_el_dueno", "varios_carros", "otro_igual", "que_llevo", "se_lo_lleva_hoy", "duda_km", "mala_fama", "felicita", "mecanico", "hay_interesados", "factura",
    "demora_tramite", "cupo", "redes", "cuantos_tienen", "seguro", "requisito_edad",
];

/// El tema y qué tan segura está. La red de siempre manda; la de las lecciones solo llena lo que aquella no entiende, para no dañar lo que ya hacía bien
/// (dueño, 24-dic).
pub(crate) fn tema(textos: &[&str]) -> Option<(String, f32)> {
    if let Some(l) = orbita_significado::en_uso() {
        return segun(|t| juntos(&l, t), textos);
    }
    let red = en_uso();
    let antes = segun(|t| lo_que_mas(&red, t), textos);
    if antes.as_ref().is_some_and(|x| x.1 >= QUIZA) {
        return antes;
    }
    de_las_lecciones(textos).filter(|x| x.1 >= LECCIONES && !DE_LECCIONES.contains(&x.0.as_str())).or(antes)
}

fn de_las_lecciones(textos: &[&str]) -> Option<(String, f32)> {
    let red = con_lecciones();
    segun(|t| lo_que_mas(&red, t), textos)
}

/// Lo que entiende quien lee. Varios mensajes seguidos se leen juntos y por separado: manda el más claro.
fn segun(lee_uno: impl Fn(&str) -> Option<(String, f32)>, textos: &[&str]) -> Option<(String, f32)> {
    // El saludo que lo acompaña no dice qué pide.
    let textos: Vec<&str> = textos.iter().copied().filter(|t| detectar(t).is_empty() || detectar(t).iter().any(|i| !i.es_social())).collect();
    let junto = textos.join(" ");
    let mut lee: Vec<&str> = if textos.len() > 1 { textos.clone() } else { vec![] };
    lee.push(&junto);
    let leidos = lee.iter().filter(|t| t.chars().filter(|c| c.is_alphanumeric()).count() >= 3).filter_map(|t| lee_uno(t));
    // «Nada» en uno de ellos no tapa lo que pide el otro.
    let v: Vec<(String, f32)> = leidos.collect();
    let pide = v.iter().filter(|x| x.0 != "nada").max_by(|a, b| a.1.total_cmp(&b.1)).filter(|x| x.1 >= QUIZA);
    pide.or_else(|| v.iter().max_by(|a, b| a.1.total_cmp(&b.1))).cloned()
}

fn segura(textos: &[&str]) -> Option<String> {
    tema(textos).filter(|x| x.1 >= SEGURA).map(|x| x.0)
}

/// La intención de las reglas que corresponde, si está segura.
pub(crate) fn intencion(textos: &[&str]) -> Option<Intencion> {
    Intencion::leer(&segura(textos)?)
}

/// Está segura de que dice eso, que no es una intención de las reglas: «aplaza», «avisa», «reserva».
pub(crate) fn dice(textos: &[&str], que: &str) -> bool {
    if DE_LECCIONES.contains(&que) && orbita_significado::en_uso().is_none() {
        return de_las_lecciones(textos).is_some_and(|x| x.0 == que && x.1 >= SEGURA);
    }
    segura(textos).as_deref() == Some(que)
}

/// Lo que la red cree que pregunta, sin estar segura. Solo sirve cuando ya se sabe de cuál habla.
pub(crate) fn a_medias(textos: &[&str]) -> Option<Intencion> {
    let (que, certeza) = tema(textos)?;
    (certeza >= QUIZA && ["precio", "tecnico", "deuda", "dato", "estado", "fotos"].contains(&que.as_str())).then(|| Intencion::leer(&que)).flatten()
}

/// Lo que se le contesta cuando ni las reglas ni la base de casos lo entendieron. `None`: la red tampoco.
pub(crate) fn sin_reglas(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    let (tema, certeza) = tema(textos)?;
    let (trato, _) = promesas::trato(s.historia);
    let di = |clave: &str| {
        frase(clave, s, &[("{trato}", trato)]).filter(|x| !ya_escrita(&x.0, s)).map(|(texto, gancho)| Contestacion { texto, gancho, etapa: Some("interesado"), ..Default::default() })
    };
    if certeza >= SEGURA {
        return match tema.as_str() {
            "nada" => Some(omitir("Conversa sin pedir nada")),
            "persona" => Some(dudar("Habla de un trámite o un pago: lo tienes que ver tú")),
            // «No entiendo», después de un precio: no entiende eso, no quién le escribe.
            "aclara" if s.historia.iter().find(|l| l.propio).and_then(|l| l.texto.as_deref()).is_some_and(|t| t.chars().any(|c| c.is_ascii_digit())) => Some(dudar("No entendió lo que le dijiste: explícaselo tú")),
            "aclara" => di("aclara"),
            "otro" => di("otro_tema"),
            _ => None,
        };
    }
    if certeza < QUIZA {
        return None;
    }
    // «Muestra», con las fotos recién mandadas: falta saber cuál.
    let recien_mandadas = s.historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).filter(|l| l.tipo == "imagen").count() > 2;
    let clave = match tema.as_str() {
        "ubicacion" => "quiza_direccion",
        "fotos" if recien_mandadas => "cual_dices",
        "fotos" => "quiza_fotos",
        "precio" | "disponible" | "tecnico" | "deuda" | "dato" | "estado" => "quiza_cual",
        "catalogo" | "tipo" | "interes" | "presupuesto" => "quiza_todo",
        "visita" | "dia" | "prueba" | "horario" => "quiza_venir",
        "negociable" | "oferta" => "ultimo_precio",
        _ => return None,
    };
    let (hoy, _) = crate::flujos::proximos_dias(s);
    frase(clave, s, &[("{trato}", trato), ("{dia}", &hoy)]).filter(|x| !ya_escrita(&x.0, s)).map(|(texto, gancho)| Contestacion { texto, gancho, etapa: Some("interesado"), ..Default::default() })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn entiende_lo_que_las_reglas_no() {
        for (t, es) in [("en q sector esq qdan", "ubicacion"), ("mandm fotitoss porfis", "fotos"), ("me anoto con ese carrito, esta bonito", "interes"), ("yo mñana travajo no me da tienpo", "aplaza")] {
            let v = tema(&[t]).unwrap();
            assert!(v.0 == es && v.1 >= QUIZA, "{t}: {v:?}");
        }
        assert_eq!(tema(&["?"]), None);
    }

    #[test]
    fn la_escala_respeta_el_orden_y_los_limites() {
        assert_eq!((en_la_escala(0.0), en_la_escala(1.0)), (0.0, 1.0));
        assert!((en_la_escala(JUNTOS_QUIZA) - QUIZA).abs() < 1e-6 && (en_la_escala(JUNTOS_SEGURA) - SEGURA).abs() < 1e-6);
        assert!(en_la_escala(JUNTOS_QUIZA - 0.001) < QUIZA && en_la_escala(JUNTOS_SEGURA - 0.001) < SEGURA);
        assert!((0..100).all(|i| en_la_escala(i as f32 / 100.0) < en_la_escala((i + 1) as f32 / 100.0)));
    }

    #[test]
    fn juntos_gana_lo_que_ven_varios_y_pesa_mas_el_significado() {
        let v = unir([&[("precio", 0.5), ("fotos", 0.3)], &[("fotos", 0.4)], &[("fotos", 0.6), ("visita", 0.4)]]);
        assert_eq!(v[0].0, "fotos");
        assert!((v[0].1 - (0.3 + 0.4 + 2.0 * 0.6) / 4.0).abs() < 1e-6);
        // Un tema que solo conoce uno de los tres también cuenta.
        assert!(v.iter().any(|x| x.0 == "visita" && (x.1 - 0.2).abs() < 1e-6));
        assert!(unir([&[], &[], &[]]).is_empty());
    }

    #[test]
    fn recordar_lo_leido_no_cambia_lo_que_entiende_ni_mezcla_redes() {
        let vacia = Arc::new(Red::default());
        let redes = [en_uso(), con_lecciones(), vacia];
        for _ in 0..3 {
            for r in &redes {
                for t in ["mandm fotitoss porfis", "en q sector esq qdan", "yo mñana travajo no me da tienpo"] {
                    assert_eq!(lo_que_mas(r, t), leer_entero(r, t), "{t}");
                }
            }
        }
    }
}
