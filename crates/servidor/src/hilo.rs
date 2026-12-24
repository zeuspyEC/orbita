//! El hilo de la conversación: qué escribió el cliente que falta contestar y de qué vehículo se está hablando.
//!
//! Prueba real del dueño (21-dic): preguntó por un Crown a las 22:09; a las 23:11 Órbita le ofreció otros tres, y a las
//! 23:12 «¿y si tienes fotos?» recibió once fotos del Crown. Un vendedor habría preguntado «¿de cuál?».

use orbita_datos::catalogo::Vehiculo;
use orbita_datos::flujos::{Ajustes, Linea};
use orbita_intenciones::cuando::al_dia_de_hoy;
use orbita_intenciones::{normalizar, presupuesto};

use crate::{catalogo, natural};

/// Entre dos mensajes seguidos del cliente, más de esto ya es otro momento de la conversación.
const PAUSA: i64 = 30 * 60;
/// Lo que el cliente nombró hace más de esto ya no se da por sabido.
const VIGENTE: i64 = 6 * 3600;

/// Lo que el cliente escribió y falta contestar, del más nuevo al más viejo. Si se calló un rato largo y volvió, lo de
/// antes ya no es parte del pedido: queda en la historia como contexto.
pub fn de_ahora(historia: &[Linea]) -> Vec<&Linea> {
    let mut v: Vec<&Linea> = vec![];
    for l in historia.iter().take_while(|l| !l.propio) {
        if let Some(antes) = v.last()
            && antes.fecha > 0
            && l.fecha > 0
            && antes.fecha - l.fecha > PAUSA
        {
            break;
        }
        v.push(l);
    }
    v
}

/// Reenvía lo mismo que se le escribió: no dice nada nuevo. A quien vendía el suyo se le leyó como dicho por él un «las fotos de su Peugeot» nuestro y
/// se le ofreció el del patio (un cliente real, 23-dic). `historia` va del más nuevo al más viejo.
pub fn sin_lo_reenviado(historia: &mut Vec<Linea>) {
    let clave = |t: &str| normalizar(t).split_whitespace().collect::<Vec<_>>().join(" ");
    let mios: std::collections::HashSet<String> = historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).map(clave).filter(|t| t.len() >= 25).collect();
    historia.retain(|l| l.propio || !l.texto.as_deref().is_some_and(|t| mios.contains(&clave(t))));
}

/// «Mañana» dicho ayer es hoy. Se pone al día lo de días anteriores antes de leerlo: a quien escribió anoche «mañana voy» y se le contesta
/// en la mañana se le estaría esperando un día tarde. Devuelve lo que cambió: cómo quedó y cómo estaba.
pub fn al_dia(historia: &mut [Linea], ajustes: &Ajustes, ahora: i64) -> Vec<(String, String)> {
    let (hoy, _) = ajustes.local(ahora);
    let mut v = vec![];
    for l in historia.iter_mut().filter(|l| l.fecha > 0) {
        let dicho = ajustes.local(l.fecha).0;
        if dicho >= hoy {
            continue;
        }
        if let Some(t) = l.texto.as_deref() {
            let nuevo = al_dia_de_hoy(t, dicho, hoy);
            if nuevo != t {
                v.push((nuevo.clone(), t.to_owned()));
                l.texto = Some(nuevo);
            }
        }
    }
    v
}

/// El vehículo del que se está hablando, solo si no hay duda: el último que nombró el cliente, si después no se le
/// ofrecieron otros y no pasó demasiado tiempo. Si el cliente no nombró ninguno pero lo último que se le dijo habla de
/// uno solo («ese es el ASX, vale 13.900» → «¿me envía fotos?»), es ese. `historia` va del más nuevo al más viejo.
pub fn el_de_ahora<'a>(historia: &[Linea], vehiculos: &'a [Vehiculo]) -> Option<&'a Vehiculo> {
    let ahora = historia.first().map_or(0, |l| l.fecha);
    // Los que se le mostraron después de que nombró el suyo: si fueron varios, ya no se sabe de cuál habla.
    let mut mostrados: Vec<i64> = vec![];
    // Lo último que se le dijo es a lo que contesta, aunque haya tardado días: «¿sigues buscando el Rio?» … «sí, precio».
    let sin_contestar = historia.iter().take_while(|l| !l.propio).count();
    let ultimo_bloque = sin_contestar..sin_contestar + historia.iter().skip(sin_contestar).take_while(|l| l.propio).count();
    for (n, l) in historia.iter().enumerate() {
        let Some(t) = l.texto.as_deref() else { continue };
        if ahora > 0 && l.fecha > 0 && ahora - l.fecha > VIGENTE && !ultimo_bloque.contains(&n) {
            break;
        }
        let nombrados = catalogo::que_le_interesa(&[t], None, vehiculos);
        if l.propio {
            for (v, _) in nombrados {
                if !mostrados.contains(&v.id) {
                    mostrados.push(v.id);
                }
            }
            continue;
        }
        match nombrados[..] {
            [] => {}
            [(v, _)] if mostrados.iter().all(|m| *m == v.id) => return Some(v),
            _ => return None,
        }
    }
    // Nadie lo nombró del lado del cliente: vale el único del que se le habló.
    match mostrados[..] {
        [id] => vehiculos.iter().find(|v| v.id == id),
        _ => None,
    }
}

/// Lo último que nombró el cliente encaja en dos o tres («el corsa», con dos Corsa) y después no se le habló de otros: son
/// esos, para preguntarle cuál en vez de «¿de cuál?».
pub fn dudosos<'a>(historia: &[Linea], vehiculos: &'a [Vehiculo]) -> Vec<&'a Vehiculo> {
    let ahora = historia.first().map_or(0, |l| l.fecha);
    let mut mostrados: Vec<i64> = vec![];
    for l in historia.iter().take_while(|l| ahora == 0 || l.fecha == 0 || ahora - l.fecha <= VIGENTE) {
        let Some(t) = l.texto.as_deref() else { continue };
        let v: Vec<&Vehiculo> = catalogo::que_le_interesa(&[t], None, vehiculos).into_iter().map(|x| x.0).filter(|v| v.estado == "disponible").collect();
        if l.propio {
            mostrados.extend(v.iter().map(|x| x.id));
        } else if !v.is_empty() {
            let suyos = mostrados.iter().all(|m| v.iter().any(|x| x.id == *m));
            return if suyos && (2..=3).contains(&v.len()) { v } else { vec![] };
        }
    }
    vec![]
}

/// A qué está contestando el cliente cuando dice «sí», «no» u «ok».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pregunta {
    /// «¿Te gustaría venir a verlo?»
    Venir,
    /// «¿Qué día te queda bien?»: un «sí» no la contesta.
    Dia,
    /// «¿Te paso las fotos?»
    Ofrece,
    /// «¿Sigues interesado?», «¿qué te parece?»
    Interes,
    Otra,
}

/// Las palabras que se aprendió que escriben de otra forma («corza» es «corsa»), en lo que dijo el cliente.
pub fn con_palabras(historia: &mut [Linea], palabras: &[(String, String)]) {
    if palabras.is_empty() {
        return;
    }
    for l in historia.iter_mut().filter(|l| !l.propio) {
        let Some(t) = l.texto.as_deref() else { continue };
        let mut cambio = false;
        let nuevo: String = t
            .split_inclusive(|c: char| !c.is_alphanumeric())
            .map(|p| {
                let solo = p.trim_end_matches(|c: char| !c.is_alphanumeric());
                match palabras.iter().find(|x| !solo.is_empty() && x.0 == normalizar(solo)) {
                    Some((_, es)) => {
                        cambio = true;
                        format!("{es}{}", &p[solo.len()..])
                    }
                    None => p.to_owned(),
                }
            })
            .collect();
        if cambio {
            l.texto = Some(nuevo);
        }
    }
}

/// «¿Hasta cuánto quieres invertir?» … «4000», «4 mil», «unos 4»: un número solo, contestando a eso, es su presupuesto. Se deja
/// escrito como tal para que todo lo demás lo entienda. `historia` va del más nuevo al más viejo.
pub fn con_presupuesto(historia: &mut [Linea]) {
    let mut pregunto = false;
    for l in historia.iter_mut().rev() {
        let Some(t) = l.texto.as_deref() else { continue };
        let n = normalizar(t);
        if l.propio {
            // Lo que se dice en una tanda va en varios mensajes: vale si alguno lo preguntó y después no se preguntó otra cosa.
            if n.contains('?') || n.contains("cuanto") {
                pregunto = n.contains("hasta cuanto") || n.contains("presupuest") || n.contains("pensado") || n.contains("cuanto quieres") || n.contains("cuanto piensas");
            }
            continue;
        }
        if !pregunto {
            continue;
        }
        let limpio: String = n.chars().map(|c| if matches!(c, '$' | '?' | '!' | ',') { ' ' } else { c }).collect();
        let palabras: Vec<&str> = limpio
            .split_whitespace()
            .map(|p| p.trim_end_matches('.'))
            .filter(|p| !matches!(*p, "" | "unos" | "como" | "de" | "hasta" | "dolares" | "dolar" | "usd" | "maximo" | "mas" | "o" | "menos" | "con" | "por" | "ahi" | "nomas" | "tengo" | "amigo"))
            .collect();
        let numero = |p: &str| p.replace('.', "").parse::<u32>().ok();
        let monto = match palabras[..] {
            [a] => numero(a).map(|n| if n < 100 { n * 1000 } else { n }),
            [a, "mil"] => numero(a).map(|n| n * 1000),
            // «La verdad unos 3200 mi estimado, qué dice»: entre otras palabras, una sola cifra que solo puede ser dinero.
            _ if !["km", "puerta", "ano", "modelo", "motor", "cc", "cuota", "entrada", "numero", "llam"].iter().any(|x| limpio.contains(x)) => {
                let cifras: Vec<u32> = palabras.iter().enumerate().filter_map(|(i, p)| numero(p).map(|n| if palabras.get(i + 1) == Some(&"mil") && n < 100 { n * 1000 } else { n })).collect();
                // Lo demás que diga («¿me financian el resto?») se queda; si ya se entiende cuánto tiene, no se toca.
                if let [m] = cifras[..]
                    && (500..=99_000).contains(&m)
                    // Sin más señas, 2010 es un año; 2000, la cifra redonda.
                    && (m == 2000 || !(1950..=2035).contains(&m))
                    && presupuesto(&n).is_none()
                {
                    l.texto = Some(format!("{t}. Tengo hasta {m} dolares"));
                }
                None
            }
            _ => None,
        };
        if let Some(m) = monto.filter(|m| (500..=99_000).contains(m)) {
            l.texto = Some(format!("tengo hasta {m} dolares"));
        }
    }
}

/// Lo último que se le dijo es que se le avisará («se lo confirmo bien y le aviso»). Un «ok» a eso solo dice que lo leyó: tomarlo por la respuesta a
/// una pregunta de antes le propuso a un cliente un día para venir mientras esperaba el dato (23-dic).
pub fn queda_en_avisar(historia: &[Linea]) -> bool {
    const AVISA: [&str; 14] = [
        " le aviso ", " te aviso ", " le confirmo ", " te confirmo ", " se lo confirmo ", " te lo confirmo ", " le escribo ", " te escribo ", " me comunico ", " le llamo ", " te llamo ", " lo llamo ", " la llamo ", " ya le digo ",
    ];
    let ultimo = historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).find_map(|l| l.texto.as_deref());
    ultimo.is_some_and(|t| !t.contains('?') && AVISA.iter().any(|x| format!(" {} ", orbita_intenciones::limpiar(t)).contains(x)))
}

/// La última pregunta de lo que se le acaba de decir, si le preguntamos algo. Quien escribe a mano no siempre pone los
/// signos: «que dia puede venir» también es una pregunta.
pub fn pregunta_pendiente(historia: &[Linea]) -> Option<Pregunta> {
    const ABRE: [&str; 12] = [
        "que dia", "a que hora", "cuando", "cual", "le gustaria", "te gustaria", "desea", "quiere", "quieres", "le interesa", "te interesa", "puede venir",
    ];
    if queda_en_avisar(historia) {
        return None;
    }
    let frase = historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).find_map(|t| {
        natural::oraciones(t).into_iter().rev().map(|o| normalizar(&o).trim_start_matches('¿').trim().to_owned()).find(|o| {
            o.ends_with('?') || ABRE.iter().any(|a| o.starts_with(a))
        })
    })?;
    let tiene = |v: &[&str]| v.iter().any(|x| frase.contains(x));
    Some(if tiene(&["que dia", "a que hora", "que hora", "cuando pued", "cuando podr", "cuando vien", "queda mejor", "queda bien", "otro dia", "te queda ", "le queda "]) {
        Pregunta::Dia
    } else if tiene(&["venir", "visita", "verlo", "verla", "vienes", "viene a ver", "lo viene", "darse una vuelta", "darte una vuelta", "acercar", "pasar a ver"]) {
        Pregunta::Venir
    } else if tiene(&["te paso", "le paso", "te mando", "le mando", "te envio", "le envio", "ver fotos", "ver las fotos"]) {
        Pregunta::Ofrece
    // «¿Cuál te interesa?» pide que elija: un «sí» no dice cuál.
    } else if frase.starts_with("cual") {
        Pregunta::Otra
    } else if tiene(&["interes", "buscando", "sigues", "sigue", "animad", "te gust", "le gust", "te parece", "le parece", "lo ves"]) {
        Pregunta::Interes
    } else {
        Pregunta::Otra
    })
}

/// Cuántos vehículos distintos se le han nombrado o mostrado en la conversación.
pub fn presentados(historia: &[Linea], vehiculos: &[Vehiculo]) -> usize {
    let v: std::collections::HashSet<i64> =
        historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).flat_map(|t| catalogo::que_le_interesa(&[t], None, vehiculos)).map(|x| x.0.id).collect();
    v.len()
}

/// Los vehículos que se le mostraron en lo último que se le dijo, en orden.
pub fn mostrados<'a>(historia: &[Linea], vehiculos: &'a [Vehiculo]) -> Vec<&'a Vehiculo> {
    // La historia va del más nuevo al más viejo: se recorre al revés para devolverlos en el orden en que se mostraron.
    let bloque: Vec<&Linea> = historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).collect();
    let mut v: Vec<&Vehiculo> = vec![];
    for l in bloque.into_iter().rev() {
        for (x, _) in catalogo::que_le_interesa(&[l.texto.as_deref().unwrap_or_default()], None, vehiculos) {
            if !v.iter().any(|y| y.id == x.id) {
                v.push(x);
            }
        }
    }
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn v(id: i64, nombre: &str, precio: i64) -> Vehiculo {
        Vehiculo { id, nombre: nombre.into(), anio: Some(2010), precio: Some(precio), estado: "disponible".into(), ..Default::default() }
    }
    fn l(propio: bool, t: &str, fecha: i64) -> Linea {
        Linea { texto: Some(t.into()), propio, tipo: "texto".into(), fecha }
    }

    #[test]
    fn despues_de_ofrecerle_otros_ya_no_se_sabe_de_cual_habla() {
        let patio = [v(1, "Toyota Crown", 1000), v(2, "Fiat Mille", 2100), v(3, "Volkswagen Amarok", 2400)];
        // Del más nuevo al más viejo, como la prueba real.
        let h = [
            l(false, "Y si tienes fotos", 4000),
            l(false, "Quiero algo de 5000", 3990),
            l(true, "Fiat Mille 2010 · $2.100", 3900),
            l(true, "Toyota Crown 2010 · $1.000", 3900),
            l(false, "¿sigue disponible el Toyota Crown?", 100),
        ];
        assert_eq!(el_de_ahora(&h, &patio), None);
        // Si lo único que se le mostró fue ese mismo, sí.
        let h = [l(false, "tiene fotos?", 500), l(true, "Toyota Crown 2010 · $1.000", 400), l(false, "precio del crown?", 300)];
        assert_eq!(el_de_ahora(&h, &patio).map(|x| x.id), Some(1));
        // Lo nombró ayer: ya no se da por sabido.
        let h = [l(false, "tiene fotos?", 100_000), l(false, "precio del crown?", 300)];
        assert_eq!(el_de_ahora(&h, &patio), None);
    }

    #[test]
    fn contesta_a_lo_ultimo_que_se_le_dijo_aunque_tarde_dias() {
        let patio = [v(1, "Toyota Crown", 1000), v(2, "Fiat Mille", 2100)];
        let h = [l(false, "sí, qué precio tiene?", 300_000), l(true, "¿Sigues buscando el Fiat Mille?", 1000), l(false, "precio del crown", 500)];
        assert_eq!(el_de_ahora(&h, &patio).map(|x| x.id), Some(2));
    }

    #[test]
    fn sabe_a_que_le_dicen_que_si() {
        for (t, p) in [
            ("¿Te gustaría venir a verlo o te cuento algo más?", Some(Pregunta::Venir)),
            ("¡Perfecto! ¿Qué día y a qué hora te queda bien? Te lo confirmo enseguida.", Some(Pregunta::Dia)),
            ("¡Listo! ¿A qué hora te queda bien mañana?", Some(Pregunta::Dia)),
            ("Que dia puede venir", Some(Pregunta::Dia)),
            ("Te escribo por el Rio. ¿Te paso las fotos y la ficha?", Some(Pregunta::Ofrece)),
            ("¿Lo sigues buscando?", Some(Pregunta::Interes)),
            ("¿Lo prefieres manual o automático?", Some(Pregunta::Otra)),
            ("Te paso las fotos", None),
        ] {
            assert_eq!(pregunta_pendiente(&[l(false, "si", 20), l(true, t, 10)]), p, "{t}");
        }
        // La ficha y las fotos van después de la pregunta o antes: vale la del mismo turno.
        assert_eq!(pregunta_pendiente(&[l(false, "si", 20), l(true, "Marca Cometa 2016", 11), l(true, "¿Lo sigues buscando?", 10)]), Some(Pregunta::Interes));
    }

    #[test]
    fn lee_lo_que_aprendio_que_escriben_de_otra_forma() {
        let mut h = [l(false, "Tiene el corza, precio?", 2), l(true, "corza", 1)];
        con_palabras(&mut h, &[("corza".into(), "Corsa".into())]);
        assert_eq!((h[0].texto.as_deref(), h[1].texto.as_deref()), (Some("Tiene el Corsa, precio?"), Some("corza")), "lo nuestro no se toca");
    }

    #[test]
    fn un_numero_solo_contesta_cuanto_quiere_invertir() {
        for (t, r) in [("4000", "tengo hasta 4000 dolares"), ("4 mil", "tengo hasta 4000 dolares"), ("unos 4", "tengo hasta 4000 dolares"), ("$2.000", "tengo hasta 2000 dolares"), ("2000 dólares", "tengo hasta 2000 dolares"), ("el corsa", "el corsa"), ("4 puertas", "4 puertas"), ("La verdad unos 3200 mi estimado qué dice", "La verdad unos 3200 mi estimado qué dice. Tengo hasta 3200 dolares"), ("tengo 2.000 y no sé si el resto me financian", "tengo 2.000 y no sé si el resto me financian"), ("del 2010", "del 2010")] {
            let mut h = vec![l(false, t, 20), l(true, "Así te digo qué tengo parecido", 11), l(true, "Hasta cuánto quieres invertir?", 10)];
            con_presupuesto(&mut h);
            assert_eq!(h[0].texto.as_deref(), Some(r), "{t}");
        }
        // Sin esa pregunta, «2010» puede ser el año.
        let mut h = vec![l(false, "2010", 20), l(true, "De qué año lo buscas?", 10)];
        con_presupuesto(&mut h);
        assert_eq!(h[0].texto.as_deref(), Some("2010"));
    }

    #[test]
    fn lo_de_hace_rato_no_es_parte_del_pedido() {
        let h = [l(false, "hola", 10_000), l(false, "busco camioneta", 9_990), l(false, "precio?", 100), l(true, "hola", 50)];
        assert_eq!(de_ahora(&h).len(), 2);
        // Sin horas (pruebas viejas), todo lo que falta contestar.
        let h = [l(false, "hola", 0), l(false, "precio?", 0), l(true, "hola", 0)];
        assert_eq!(de_ahora(&h).len(), 2);
    }
}
