//! Lo que el dueño anotó de cada vehículo en AutoPublicador (contrato 15): sus detalles, si se puede ver y probar, y si es solo de contado.
//! Se dice lo anotado, tal cual. Lo que no viene no se sabe, y se confirma: que falte un golpe en la lista no quiere decir que no lo tenga.

use std::sync::LazyLock;

use orbita_datos::catalogo::Vehiculo;
use orbita_intenciones::{Intencion, Regex, normalizar, patron, vendedor};
use serde_json::Value;

use crate::flujos::{Contestacion, Situacion, frase, ya_escrita};
use crate::{catalogo, directo, hilo, natural, promesas};

/// De qué puede ser un detalle, y con qué palabras preguntan por eso.
const TIPOS: [(&str, &str); 7] = [
    ("pintura", r"pintura|pintad\w+|repintad\w+|rayon\w*|rayad\w+"),
    ("golpe", r"golp\w+|chocad\w+|choque\w*|aboll\w+|rayon\w*|rayad\w+"),
    ("llantas", r"llantas?|neumaticos?"),
    ("motor", r"(?:como|bien|mal|falla|fallas) (?:esta |anda |va )?(?:de |del |el |en el )?motor|motor (?:esta|anda|falla|suena)"),
    ("mantenimiento", r"mantenimientos?|cambio de aceite|bandas?"),
    ("interior", r"tapiz\w*|asientos?|interior\w*|tablero"),
    ("otro", r"detalles?|que le falta|algo malo|algun problema|algun dano"),
];

/// Los de la lista que se entienden, como «golpe: rayón en la puerta». Un tipo que no se conoce es «otro». `None`: el catálogo no lo dice.
pub(crate) fn detalles(u: &Value) -> Option<Vec<String>> {
    let v = u.get("detalles")?.as_array()?;
    let uno = |d: &Value| {
        let texto = d.get("texto").and_then(Value::as_str)?.replace('\0', "").split_whitespace().collect::<Vec<_>>().join(" ");
        let tipo = d.get("tipo").and_then(Value::as_str).map(normalizar).unwrap_or_default();
        let tipo = TIPOS.iter().map(|t| t.0).find(|t| *t == tipo).unwrap_or("otro");
        (!texto.is_empty()).then(|| format!("{tipo}: {}", texto.chars().take(200).collect::<String>()))
    };
    Some(v.iter().filter_map(uno).take(20).collect())
}

/// Su catálogo ya trae estos datos: lo que falte es que no se sabe. Uno de antes no los trae y se contesta como siempre.
fn lo_trae(v: &Vehiculo) -> bool {
    v.detalles.is_some() || v.visita.is_some() || v.prueba_manejo.is_some() || v.solo_contado.is_some()
}

fn el_suyo<'a>(s: &Situacion<'a>, textos: &[&str]) -> Option<&'a Vehiculo> {
    match directo::de_cuales(s, textos)[..] {
        [v] => Some(v),
        [] => hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible"),
        _ => None,
    }
}

fn di(s: &Situacion, clave: &str, datos: &[(&str, &str)]) -> Option<Contestacion> {
    let todos: Vec<(&str, &str)> = std::iter::once(("{trato}", promesas::trato(s.historia).0)).chain(datos.iter().copied()).collect();
    let (texto, gancho) = frase(clave, s, &todos).filter(|x| !ya_escrita(&x.0, s))?;
    Some(Contestacion { texto, gancho, etapa: Some("interesado"), ..Default::default() })
}

/// Lo que no está anotado: se dice que se confirma, y se le pregunta al dueño.
fn confirmo(s: &Situacion, textos: &[&str], v: &Vehiculo) -> Option<Contestacion> {
    let c = di(s, "dato_confirmo", &[]).or_else(|| di(s, "eso_tambien", &[]))?;
    Some(Contestacion { pregunta: Some((Some(v.id), textos.join(" · "))), aviso: Some(format!("Pregunta algo de {} que no está anotado", catalogo::hablado(v))), ..c })
}

/// «Un golpe en la puerta, la pintura del capó y dos llantas».
fn enumerar(v: &[String]) -> String {
    match v {
        [] => String::new(),
        [x] => x.clone(),
        [todos @ .., x] => format!("{} y {x}", todos.join(", ")),
    }
}

/// «¿Tiene golpes?», «¿lo puedo manejar?», «¿aceptan tarjeta?»: del que se habla, con lo que está anotado.
pub(crate) fn contestar(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Cambio, Contado, Disponible, Estado, Interes, Prueba, Tecnico};
    let solo = |van: &[Intencion]| pide.iter().all(|i| i.es_social() || matches!(i, Disponible | Interes) || van.contains(i));
    let v = el_suyo(s, textos).filter(|v| lo_trae(v))?;
    let t = normalizar(&textos.join(" "));
    let nombre = catalogo::hablado(v);
    let el = ("{el_vehiculo}", nombre.as_str());
    if solo(&[Prueba, Estado]) && (pide.contains(&Prueba) || textos.iter().any(|t| vendedor::quiere_probarlo(t))) {
        return match v.prueba_manejo {
            Some(true) => di(s, "prueba_si", &[el]),
            Some(false) => di(s, "prueba_no", &[el]),
            None => confirmo(s, textos, v),
        };
    }
    static TARJETA: LazyLock<Regex> = LazyLock::new(|| patron(r"\btarjetas?\b|\bdiferid\w+\b"));
    if v.solo_contado == Some(true) && solo(&[Contado, Cambio]) && (pide.contains(&Cambio) || TARJETA.is_match(&t)) {
        return di(s, "solo_contado", &[el]);
    }
    static CUALES: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| TIPOS.iter().map(|(t, r)| (*t, patron(&format!(r"\b(?:{r})\b")))).collect());
    let de: Vec<&str> = CUALES.iter().filter(|(_, r)| r.is_match(&t)).map(|x| x.0).collect();
    if !solo(&[Estado, Tecnico]) || (de.is_empty() && !pide.contains(&Estado)) {
        return None;
    }
    let todos = de.is_empty() || de.contains(&"otro");
    let tiene: Vec<String> = v.detalles.iter().flatten().filter_map(|d| d.split_once(": ")).filter(|(tipo, _)| todos || de.contains(tipo)).map(|x| x.1.to_owned()).collect();
    if tiene.is_empty() {
        // Que no esté anotado no quiere decir que no lo tenga. «¿Cómo está el carro?» a secas ya tiene su respuesta: que lo revise su mecánico.
        return if de.is_empty() { None } else { confirmo(s, textos, v) };
    }
    di(s, "lo_anotado", &[el, ("{detalles}", enumerar(&tiene).as_str())])
}

/// Quita las oraciones que cumplen `r`. `None`: no había ninguna.
fn sin(texto: &str, r: &dyn Fn(&str) -> bool) -> Option<String> {
    let mut quito = false;
    let mut queda = |p: &str| {
        let o = natural::oraciones(p);
        let van: Vec<String> = o.iter().filter(|o| !r(&normalizar(o))).cloned().collect();
        quito |= van.len() < o.len();
        van.join(" ")
    };
    let quedan: Vec<String> = texto.split("\n\n").map(&mut queda).filter(|p| !p.is_empty()).collect();
    quito.then(|| quedan.join("\n\n"))
}

/// Lo último antes de salir: que nada de lo que se dice de ese vehículo contradiga lo anotado.
pub(crate) fn revisar(mut c: Contestacion, s: &Situacion) -> Contestacion {
    let textos: Vec<&str> = hilo::de_ahora(s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    let Some(v) = el_suyo(s, &textos).filter(|v| lo_trae(v) && c.omitida.is_none() && !c.texto.is_empty()) else { return c };
    let nombre = catalogo::hablado(v);
    let pon = |c: &mut Contestacion, queda: String, clave: &str, aviso: &str| {
        let mas = di(s, clave, &[("{el_vehiculo}", nombre.as_str())]).map(|m| m.texto);
        // Ya se le había dicho y no queda nada más: se repite antes que dejarlo sin respuesta.
        let mas = mas.or_else(|| queda.is_empty().then(|| frase(clave, s, &[("{el_vehiculo}", nombre.as_str()), ("{trato}", "")]).map(|x| x.0)).flatten());
        c.texto = [Some(queda).filter(|t| !t.is_empty()), mas].into_iter().flatten().collect::<Vec<_>>().join("\n\n");
        c.aviso = Some(c.aviso.take().map_or_else(|| aviso.to_owned(), |a| format!("{a}. {aviso}")));
        c.gancho = None;
    };
    // Probarlo se ofrece solo si está anotado que se puede.
    if v.prueba_manejo != Some(true) {
        for x in [" y lo pruebes", " y lo pruebe", " y lo pruebas", " y lo prueba", " y lo prueban", " y lo probamos", ", lo pruebas con calma", ", lo prueba con calma", ", lo pruebas", ", lo prueba"] {
            // «Y lo pruebes» termina ahí: «y lo prueben» es otra palabra.
            while let Some(n) = c.texto.find(x).filter(|n| !c.texto[n + x.len()..].starts_with(char::is_alphabetic)) {
                c.texto.replace_range(n..n + x.len(), "");
            }
        }
    }
    static PAGO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(con|de|por) tarjeta\b|\bparte de pago\b|\b(recibo|recibimos|acepto|aceptamos) (lo tuyo|lo suyo|el tuyo|el suyo|la tuya|la suya|tu|su)\b"));
    if v.solo_contado == Some(true) && let Some(queda) = sin(&c.texto, &|o| PAGO.is_match(o)) {
        pon(&mut c, queda, "solo_contado", "Ese es solo de contado");
    }
    static VEN: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(ven|vengas?|vengan|vienes?|vente|vengase|te espero|le espero|te puedo esperar|le puedo esperar|te queda bien|le queda bien|te queda (hoy|manana)|le queda (hoy|manana)|que dia|acercate|acerquese|animate|animese|a verl[oa]|veas|vea)\b")
    });
    static HOY: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(hoy|ahorita|en este momento)\b"));
    let (hoy, _) = s.ajustes.local(s.ahora);
    match v.visita.as_deref() {
        Some("no") => {
            let viene = c.cita.take().is_some();
            if let Some(queda) = sin(&c.texto, &|o| VEN.is_match(o)).or_else(|| viene.then(String::new)) {
                pon(&mut c, queda, "visita_no", "Ese todavía no se puede ver: avísale cuando se pueda");
            }
        }
        Some("cita") => {
            let viene_hoy = c.cita.is_some_and(|(d, _)| d == hoy);
            if viene_hoy {
                c.cita = None;
            }
            let quita = sin(&c.texto, &|o| VEN.is_match(o) && HOY.is_match(o));
            if let Some(queda) = if viene_hoy { Some(String::new()) } else { quita } {
                pon(&mut c, queda, "visita_con_cita", "Ese se muestra solo con cita");
            }
        }
        _ => {}
    }
    c
}
