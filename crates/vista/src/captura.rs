//! Qué dice una captura de Messenger, por dónde está cada renglón: arriba, el nombre y el anuncio; a la izquierda, el cliente; a la
//! derecha, el negocio; en el centro, los avisos de la aplicación.

use orbita_intenciones::normalizar;

use crate::Renglon;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Captura {
    pub nombre: Option<String>,
    /// El del cliente, con diez cifras: «0990000001». Nunca uno del negocio.
    pub telefono: Option<String>,
    /// Hay más de uno que podría ser el suyo: que lo escoja una persona.
    pub otros: Vec<String>,
    /// Lo que decía la publicación, sin adornos.
    pub anuncio: Option<String>,
    /// Lo que escribió, un mensaje por renglón y en orden.
    pub dijo: Vec<String>,
    /// Lo que le contestó una persona del negocio. Las respuestas automáticas, que siempre dan el número, no cuentan.
    pub dijimos: Vec<String>,
    /// De dónde viene, como se le dice a la gente.
    pub origen: Option<&'static str>,
}

/// Los celulares de Ecuador que hay en un texto, con diez cifras. Entre cifras, el lector a veces ve letras: «O98», «l0».
pub fn telefonos(t: &str) -> Vec<String> {
    // Solo dentro de un grupo de cifras: «o al 099…» es una palabra.
    let t: String = t
        .split_inclusive(char::is_whitespace)
        .map(|p| {
            let solo = p.trim();
            let casi = solo.chars().all(|c| c.is_ascii_digit() || matches!(c, 'O' | 'o' | 'l' | 'I' | '|' | '.' | '-' | '+' | '(' | ')'));
            let cifras = solo.chars().any(|c| c.is_ascii_digit()) || (solo.len() >= 3 && solo.chars().all(|c| matches!(c, 'O' | 'o')));
            if casi && cifras { p.replace(['O', 'o'], "0").replace(['l', 'I', '|'], "1") } else { p.to_owned() }
        })
        .collect();
    let c: Vec<char> = t.chars().collect();
    let mut v: Vec<String> = vec![];
    let mut i = 0;
    while i < c.len() {
        if !(c[i].is_ascii_digit() || c[i] == '+') || (i > 0 && c[i - 1].is_alphanumeric()) {
            i += 1;
            continue;
        }
        let mut n = String::new();
        let mut j = i;
        // Entre las cifras, como mucho un espacio, un punto o un guion.
        while j < c.len() && (c[j].is_ascii_digit() || c[j] == '+' || (matches!(c[j], ' ' | '.' | '-' | '(' | ')') && c.get(j + 1).is_some_and(|x| x.is_ascii_digit() || *x == '('))) {
            if c[j].is_ascii_digit() {
                n.push(c[j]);
            }
            j += 1;
        }
        let limpio = n.strip_prefix("00593").or(n.strip_prefix("593")).map(|x| format!("0{}", x.trim_start_matches('0'))).unwrap_or_else(|| if n.len() == 9 && n.starts_with('9') { format!("0{n}") } else { n.clone() });
        if limpio.len() == 10 && limpio.starts_with("09") && !v.contains(&limpio) {
            v.push(limpio);
        }
        i = j.max(i + 1);
    }
    v
}

/// Lo que pone la aplicación, no la gente.
fn de_la_aplicacion(t: &str) -> bool {
    let n = normalizar(t);
    ["meta podria usar", "de marketplace con el fin", "estafas y el fraude", "inicio este chat", "ver perfil", "marcar como", "mas opciones", "nombre miembros", "respondiste a", "archivo adjunto", "a las 0", "a las 1", "a las 2", "mensaje nuevo", "visto", "escribe un mensaje"]
        .iter()
        .any(|x| n.contains(x))
        || n == "mensaje"
        || n == "nombre"
        || n == "miembros"
}

fn sin_adorno(t: &str) -> String {
    t.trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '?' | '¿' | '!' | '¡' | '$' | ')' | '(')).trim().to_owned()
}

/// `nuestros`: los teléfonos del negocio, con diez cifras. Salen en cada captura y no son del cliente.
pub fn interpretar(r: &[Renglon], nuestros: &[String]) -> Captura {
    let mut c = Captura::default();
    let centro = |x: &Renglon| (x.izquierda + x.derecha) / 2.0;
    // Hasta dónde llega el encabezado: los botones del anuncio, o la barra de título.
    let botones = r.iter().filter(|x| x.arriba < 0.3).filter(|x| { let n = normalizar(&x.texto); n.contains("marcar como") || n.contains("mas opciones") }).map(|x| x.abajo).fold(0.0f32, f32::max);
    let titulo = r.iter().filter(|x| x.arriba > 0.035 && x.arriba < 0.1);
    let cuerpo = if botones > 0.0 { botones } else { 0.105 };
    // «Ana • VENDO HERMOSO SUZ…»: antes del punto, el nombre.
    for x in titulo {
        if let Some((n, _)) = x.texto.split_once(['•', '·']) {
            let n = sin_adorno(n);
            if !n.is_empty() && n.chars().any(char::is_alphabetic) {
                c.nombre = Some(n);
                break;
            }
        }
    }
    // El anuncio: lo que está entre el título y los botones. El primer renglón dice de dónde es.
    let caja: Vec<&Renglon> = r.iter().filter(|x| x.arriba >= 0.105 && x.abajo <= botones && !de_la_aplicacion(&x.texto)).collect();
    // El teléfono que sale en el anuncio es del negocio, aunque no esté en la lista.
    let nuestros: Vec<String> = nuestros.iter().cloned().chain(caja.iter().flat_map(|x| telefonos(&x.texto))).collect();
    if let Some(primero) = caja.first() {
        c.origen = Some(if normalizar(&primero.texto).contains("marketplace") { "por Marketplace" } else { "por Facebook" });
        let t: Vec<&str> = caja.iter().skip(1).map(|x| x.texto.trim()).filter(|t| telefonos(t).is_empty()).collect();
        let t = t.join(" ");
        c.anuncio = Some(t).filter(|t| !t.trim().is_empty());
    }
    let cuerpo: Vec<&Renglon> = r.iter().filter(|x| x.arriba > cuerpo && x.abajo < 0.945).collect();
    // Encima de «Ana inició este chat» solo está el anuncio en grande: no lo escribió nadie.
    let empieza = cuerpo.iter().filter(|x| { let n = normalizar(&x.texto); n.contains("inicio este chat") || n.contains("perfil del comprador") }).map(|x| x.arriba).fold(0.0f32, f32::max);
    // «Ana inició este chat.»
    for x in &cuerpo {
        if c.nombre.is_none()
            && let Some(i) = normalizar(&x.texto).find(" inicio este chat")
        {
            c.nombre = Some(sin_adorno(&x.texto.chars().take(i).collect::<String>())).filter(|n| !n.is_empty());
        }
    }
    let cuerpo: Vec<&Renglon> = cuerpo.into_iter().filter(|x| x.arriba > empieza).collect();
    // Lo del cliente arranca a la izquierda; lo nuestro llega hasta el borde derecho, y los avisos van centrados.
    let del_cliente = |x: &Renglon| x.izquierda < 0.24 && !((centro(x) - 0.5).abs() < 0.035 && x.izquierda > 0.1 && x.derecha > 0.6) && !de_la_aplicacion(&x.texto);
    let suyos: Vec<&&Renglon> = cuerpo.iter().filter(|x| del_cliente(x)).collect();
    // El nombre también va encima de sus mensajes, en letra más chica y aparte.
    let etiqueta = |i: usize| {
        let x = suyos[i];
        let sigue = suyos.get(i + 1).map_or(0.0, |y| y.arriba - x.arriba);
        x.texto.split_whitespace().count() <= 4 && !x.texto.contains(['?', '¿']) && telefonos(&x.texto).is_empty() && (0.024..0.037).contains(&sigue)
    };
    if c.nombre.is_none() {
        c.nombre = (0..suyos.len()).find(|i| etiqueta(*i) && (0..suyos.len()).filter(|j| suyos[*j].texto == suyos[*i].texto).count() > 1).or_else(|| (0..suyos.len()).find(|i| etiqueta(*i))).map(|i| sin_adorno(&suyos[i].texto));
    }
    let nombre = c.nombre.clone().unwrap_or_default();
    let mut antes: Option<f32> = None;
    let mut hallados: Vec<String> = vec![];
    for x in &suyos {
        let t = sin_adorno(&x.texto);
        if t.is_empty() || normalizar(&t) == normalizar(&nombre) || t.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
            antes = None;
            continue;
        }
        let n = telefonos(&t);
        if !n.is_empty() {
            hallados.extend(n.into_iter().filter(|n| !nuestros.contains(n)));
            // «Mi número es 099…» no dice nada más; «099… mándeme fotos», sí.
            let resto: String = t.chars().filter(|c| c.is_alphabetic() || *c == ' ').collect();
            if resto.split_whitespace().count() < 3 {
                antes = None;
                continue;
            }
        }
        // «0:22» es lo que dura un audio.
        if t.len() <= 5 && t.contains(':') {
            continue;
        }
        match (antes, c.dijo.last_mut()) {
            // El mismo globo sigue en otro renglón.
            (Some(a), Some(u)) if x.arriba - a < 0.0255 => *u = format!("{u} {t}"),
            _ => c.dijo.push(t),
        }
        antes = Some(x.arriba);
    }
    // Lo nuestro llega hasta el borde derecho. Los renglones del mismo globo van pegados y empiezan en el mismo sitio.
    let mut anterior: Option<&Renglon> = None;
    for x in cuerpo.iter().filter(|x| x.derecha > 0.86 && x.izquierda > 0.28 && !de_la_aplicacion(&x.texto)) {
        let t = sin_adorno(&x.texto);
        match (anterior, c.dijimos.last_mut()) {
            (Some(a), Some(u)) if x.arriba - a.arriba < 0.0255 && (x.izquierda - a.izquierda).abs() < 0.02 => *u = format!("{u} {t}"),
            _ => c.dijimos.push(t),
        }
        anterior = Some(x);
    }
    c.dijimos.retain(|t| t.chars().any(char::is_alphabetic) && telefonos(t).is_empty() && !normalizar(t).contains("whatsapp"));
    hallados.dedup();
    if hallados.is_empty() {
        // Puede estar en otro lado de la pantalla (un perfil, un contacto), pero nunca lo nuestro.
        let todos: Vec<String> = cuerpo.iter().flat_map(|x| telefonos(&x.texto)).filter(|n| !nuestros.contains(n)).collect();
        hallados = todos;
        hallados.dedup();
    }
    // Lo último que escribió manda.
    c.telefono = hallados.pop();
    c.otros = hallados.into_iter().filter(|n| Some(n) != c.telefono.as_ref()).collect();
    c
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn r(izquierda: f32, derecha: f32, arriba: f32, texto: &str) -> Renglon {
        Renglon { texto: texto.into(), izquierda, derecha, arriba, abajo: arriba + 0.012 }
    }

    #[test]
    fn halla_los_celulares_como_se_escriben() {
        for (t, es) in [
            ("099 000 0001 »", &["0990000001"][..]),
            ("0990000001", &["0990000001"]),
            ("mi número es 0990.000.001", &["0990000001"]),
            ("+593 99 000 0001", &["0990000001"]),
            ("593990000001", &["0990000001"]),
            ("990000001", &["0990000001"]),
            ("O99 OOO OOO1", &["0990000001"]),
            ("$2.900 1.0L MANUAL", &[]),
            ("a las 07:22", &[]),
            ("cédula 1700000001", &[]),
            ("0990000001 o al 0980000002", &["0990000001", "0980000002"]),
        ] {
            assert_eq!(telefonos(t), es, "{t}");
        }
    }

    /// Como sale de Messenger, con datos inventados.
    #[test]
    fn entiende_una_captura_de_marketplace() {
        let nuestro = "0980000002".to_owned();
        let v = [
            r(0.07, 0.20, 0.02, "22:37"),
            r(0.25, 0.35, 0.07, "Ana •"),
            r(0.42, 0.85, 0.07, "VENDO HERMOSO COM..."),
            r(0.14, 0.50, 0.12, "Publicación de Marketplace"),
            r(0.14, 0.93, 0.13, "$5,000 - VENDO HERMOSO MARCA COMETA 2010"),
            r(0.14, 0.47, 0.15, "$5.000 1.OL MANUAL"),
            r(0.53, 0.74, 0.15, "0980.000.002"),
            r(0.08, 0.44, 0.19, "Marcar como pendiente"),
            r(0.64, 0.85, 0.19, "Más opciones"),
            r(0.06, 0.42, 0.28, "1.0L MANUAL"),
            r(0.52, 0.94, 0.28, "[hidden inform..."),
            r(0.20, 0.80, 0.34, "Ana inició este chat. Ver perfil del comprador"),
            r(0.16, 0.21, 0.38, "Ana"),
            r(0.16, 0.73, 0.41, "Hola. ¿Sigue estando disponible?"),
            r(0.35, 0.79, 0.46, "Buenas noches, soy Luis"),
            r(0.35, 0.92, 0.56, "WhatsApp 0980000002 y le paso"),
            r(0.15, 0.85, 0.64, "Meta podría usar tecnología para revisar los mensajes"),
            r(0.16, 0.21, 0.70, "Ana"),
            r(0.16, 0.52, 0.73, "099 000 0001 »"),
            r(0.16, 0.68, 0.77, "Por favor envíeme detalles del"),
            r(0.16, 0.76, 0.79, "estado de vehículo y fotos. Gracias"),
            r(0.36, 0.76, 0.91, "Alejandro, 0980000002."),
            r(0.42, 0.56, 0.96, "Mensaje"),
        ];
        let c = interpretar(&v, &[nuestro]);
        assert_eq!((c.nombre.as_deref(), c.telefono.as_deref(), c.origen), (Some("Ana"), Some("0990000001"), Some("por Marketplace")), "{c:?}");
        assert_eq!(c.dijo, ["Hola. ¿Sigue estando disponible?", "Por favor envíeme detalles del estado de vehículo y fotos. Gracias"]);
        assert!(c.anuncio.as_deref().is_some_and(|a| a.contains("MARCA COMETA 2010")) && c.otros.is_empty());
    }

    /// Lo que contestó una persona sirve para seguir desde ahí; la respuesta automática, no.
    #[test]
    fn distingue_lo_que_escribio_el_negocio() {
        let v = [
            r(0.25, 0.87, 0.07, "Ana • FERIA DE VEHÍCULOS A..."),
            r(0.10, 0.42, 0.20, "Marcar como vendido"),
            r(0.35, 0.94, 0.37, "Con gusto le ayudo ¿Quiere ver"),
            r(0.35, 0.95, 0.39, "el catálogo con precios? Le espero"),
            r(0.35, 0.95, 0.41, "en el WhatsApp 0980000002, Ana"),
            r(0.64, 0.95, 0.49, "Respondiste a Ana"),
            r(0.74, 0.95, 0.57, "Serio panita"),
            r(0.48, 0.95, 0.69, "Si me llegaron más carritos"),
            r(0.16, 0.37, 0.77, "0990000001"),
            r(0.35, 0.92, 0.82, "¡Perfecto, muchas gracias! Ya"),
            r(0.35, 0.95, 0.84, "tengo su número. Soy 0980000002"),
        ];
        let c = interpretar(&v, &["0980000002".to_owned()]);
        assert_eq!((&c.dijimos[..], c.telefono.as_deref()), (&["Serio panita".to_owned(), "Si me llegaron más carritos".to_owned()][..], Some("0990000001")), "{c:?}");
    }

    /// El título no siempre se lee: el nombre también va encima de cada mensaje. Y un audio no dice nada.
    #[test]
    fn saca_el_nombre_de_encima_de_los_mensajes() {
        let v = [
            r(0.40, 0.87, 0.06, "FERIA DE VEHÍCULOS A..."),
            r(0.14, 0.66, 0.12, "Compra y venta en Quito"),
            r(0.26, 0.85, 0.13, "FERIA DE VEHÍCULOS AL NORTE"),
            r(0.10, 0.42, 0.20, "Marcar como vendido"),
            r(0.16, 0.19, 0.64, "AC"),
            r(0.16, 0.37, 0.67, "0990000001"),
            r(0.36, 0.92, 0.72, "¡Perfecto, muchas gracias!"),
            r(0.16, 0.19, 0.83, "AC"),
            r(0.16, 0.40, 0.86, "El cometa rojo"),
            r(0.16, 0.32, 0.90, "Donde es"),
        ];
        let c = interpretar(&v, &[]);
        assert_eq!((c.nombre.as_deref(), c.telefono.as_deref(), c.origen), (Some("AC"), Some("0990000001"), Some("por Facebook")), "{c:?}");
        assert_eq!(c.dijo, ["El cometa rojo", "Donde es"]);
    }

    #[test]
    fn si_solo_esta_el_nuestro_no_inventa() {
        let v = [r(0.16, 0.21, 0.5, "Ana"), r(0.16, 0.60, 0.53, "me interesa"), r(0.36, 0.76, 0.6, "Escríbame al 0980000002")];
        let c = interpretar(&v, &["0980000002".into()]);
        assert_eq!((c.telefono, c.dijo.len()), (None, 1));
    }
}
