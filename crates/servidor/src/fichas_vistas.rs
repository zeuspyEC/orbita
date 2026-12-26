//! Una captura de lo nuestro. El cliente abre el catálogo, le toma una captura y escribe «más información de este renault» y «el corsita que está debajo»: la
//! placa está ahí, en la imagen. Órbita leyó «matrícula» y «SRI» y le contestó que ya revisaba cuánto debía la suya (24-dic). Lo que el cliente enseña
//! cuenta como nombrado, igual que si lo hubiera escrito.

use orbita_datos::catalogo::Vehiculo;
use orbita_datos::flujos::Linea;
use orbita_datos::tratos::Imagen;
use orbita_intenciones::{limpiar, normalizar};

use crate::catalogo;

/// Al leer una imagen se confunden: la O con el cero, la I con el uno, la S con el cinco.
fn parecida(t: &str) -> String {
    t.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| match c.to_ascii_uppercase() {
            'O' | 'Q' | 'D' => '0',
            'I' | 'L' => '1',
            'Z' => '2',
            'S' => '5',
            'G' => '6',
            'B' => '8',
            c => c,
        })
        .collect()
}

/// El nuestro cuya placa sale en ese renglón.
fn de_placa<'a>(renglon: &str, v: &'a [Vehiculo]) -> Option<&'a Vehiculo> {
    let p: Vec<String> = renglon.split(|c: char| !c.is_ascii_alphanumeric()).filter(|x| !x.is_empty()).map(parecida).collect();
    let juntas: Vec<String> = p.windows(2).map(|w| w.concat()).collect();
    v.iter().find(|x| x.externo.as_deref().map(parecida).is_some_and(|e| e.len() >= 6 && (p.contains(&e) || juntas.contains(&e))))
}

/// Los nuestros que salen en la imagen, de arriba abajo. Vacío: no es de lo nuestro.
pub(crate) fn en_la_imagen<'a>(letras: &str, v: &'a [Vehiculo]) -> Vec<&'a Vehiculo> {
    let lineas: Vec<String> = letras.lines().map(normalizar).collect();
    let mut van: Vec<&Vehiculo> = vec![];
    let mut pon = |x: Option<&'a Vehiculo>| {
        if let Some(x) = x.filter(|x| !van.iter().any(|y| y.id == x.id)) {
            van.push(x);
        }
    };
    // Cada ficha empieza con su título y enseguida va la placa. «Verifícalo con la placa…» al pie es de la que quedó cortada arriba.
    let empieza: Vec<usize> = lineas.iter().enumerate().filter(|(_, l)| l.contains("ficha") && l.contains("veh")).map(|x| x.0).collect();
    for (n, i) in empieza.iter().enumerate() {
        let fin = empieza.get(n + 1).copied().unwrap_or(lineas.len()).min(i + 9);
        pon(lineas[*i..fin].iter().find_map(|l| de_placa(l, v)));
    }
    if empieza.is_empty() {
        lineas.iter().for_each(|l| pon(de_placa(l, v)));
    }
    if van.is_empty() {
        // Una foto con precio, o la publicación: el modelo y lo que cuesta.
        let t = format!(" {} ", limpiar(letras));
        let precios = catalogo::cifras(&normalizar(letras));
        let modelo = |x: &Vehiculo| normalizar(&x.nombre).split_whitespace().skip(1).filter(|p| p.len() >= 4 && p.chars().all(char::is_alphabetic)).any(|p| t.contains(&format!(" {p} ")));
        van.extend(v.iter().filter(|x| x.precio.is_some_and(|p| precios.contains(&p)) && modelo(x)).take(3));
    }
    van
}

/// «Este renault», «el corsita que está debajo»: con la captura al frente se sabe cuál es, y se escribe con su nombre.
fn precisar(t: &str, vistos: &[&Vehiculo], todos: &[Vehiculo]) -> Option<String> {
    let n = format!(" {} ", limpiar(t));
    let hay = |v: &[&str]| v.iter().any(|x| n.contains(x));
    let solos: Vec<Vehiculo> = vistos.iter().map(|x| (*x).clone()).collect();
    let nombra = catalogo::que_le_interesa(&[t], None, &solos);
    let nombra_otro = nombra.is_empty() && !catalogo::que_le_interesa(&[t], None, todos).is_empty();
    let id = if nombra_otro {
        return None;
    } else if let [(uno, ..)] = nombra[..] {
        uno.id
    } else if hay(&[" debajo ", " abajo ", " siguiente ", " que sigue ", " segundo "]) {
        vistos.get(1)?.id
    } else if hay(&[" este ", " esta ", " ese ", " esa ", " arriba ", " primero ", " de ahi "]) {
        vistos.first()?.id
    } else {
        return None;
    };
    let v = todos.iter().find(|x| x.id == id)?;
    // Se quita la palabra que servía para varios y va el nombre que solo sirve para ese.
    let sin: Vec<&str> = t.split_whitespace().filter(|p| catalogo::que_le_interesa(&[*p], None, todos).is_empty()).collect();
    Some(format!("{} {}", sin.join(" "), catalogo::para_leer(v, todos)))
}

/// La página donde se consulta cuánto debe una placa.
pub(crate) fn es_consulta(letras: &str) -> bool {
    let t = normalizar(letras);
    // Nuestras fichas también dicen «valores pendientes».
    t.contains("placa") && !t.contains("ficha") && ["ordenes de pago", "orden de pago", "por generar", "obligaciones", "valor a pagar", "total a pagar"].iter().any(|x| t.contains(x))
}

/// De quién es esa consulta, si es de uno nuestro: por la placa, o por el modelo y el año cuando la placa se leyó mal.
pub(crate) fn el_consultado<'a>(letras: &str, v: &'a [Vehiculo]) -> Option<&'a Vehiculo> {
    if let [uno] = en_la_imagen(letras, v)[..] {
        return Some(uno);
    }
    let t = format!(" {} ", limpiar(letras));
    let es = |x: &&Vehiculo| x.anio.is_some_and(|a| t.contains(&format!(" {a} "))) && normalizar(&x.nombre).split_whitespace().skip(1).take(1).all(|p| p.len() > 2 && t.contains(&format!(" {p} ")));
    let mut hay = v.iter().filter(es);
    hay.next().filter(|_| hay.next().is_none())
}

/// Lo que se ve en sus capturas pasa a la conversación como si lo hubiera escrito. Esas imágenes ya no son un comprobante ni la matrícula de nadie.
pub(crate) fn nombrar(historia: &mut [Linea], imagenes: &mut Vec<Imagen>, todos: &[Vehiculo]) {
    // De la más vieja a la más nueva: manda la última captura.
    for i in imagenes.iter().rev() {
        if es_consulta(i.letras.as_deref().unwrap_or_default()) {
            continue;
        }
        let vistos = en_la_imagen(i.letras.as_deref().unwrap_or_default(), todos);
        let Some(principal) = vistos.first() else { continue };
        let Some(n) = historia.iter().position(|l| !l.propio && l.tipo == "imagen" && l.fecha == i.fecha) else { continue };
        let dijo = historia[n].texto.take().filter(|t| !t.trim().is_empty());
        let nombre = catalogo::para_leer(principal, todos);
        historia[n].tipo = "texto".into();
        historia[n].texto = Some(dijo.map_or(nombre.clone(), |t| precisar(&t, &vistos, todos).unwrap_or(format!("{t} {nombre}"))));
        // Lo que escribió después, mientras se habla de eso.
        for l in historia[..n].iter_mut().filter(|l| !l.propio && l.tipo == "texto" && l.fecha - i.fecha < 3600) {
            if let Some(t) = l.texto.as_deref().and_then(|t| precisar(t, &vistos, todos)) {
                l.texto = Some(t);
            }
        }
    }
    imagenes.retain(|i| es_consulta(i.letras.as_deref().unwrap_or_default()) || en_la_imagen(i.letras.as_deref().unwrap_or_default(), todos).is_empty());
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn patio() -> Vec<Vehiculo> {
        let v = |id: i64, nombre: &str, precio: i64, color: &str, placa: &str| Vehiculo {
            id,
            nombre: nombre.into(),
            anio: Some(2002),
            precio: Some(precio),
            color: Some(color.into()),
            externo: Some(placa.into()),
            estado: "disponible".into(),
            ..Default::default()
        };
        vec![
            v(1, "Renault Megane 1.6 M/T", 3450, "Plateado", "ABX483"),
            v(2, "Chevrolet Corsa 5P A/C 1.4L", 3690, "Azul", "MZY0327"),
            v(3, "Chevrolet Corsa 5P A/C 1.4L", 3900, "Gris", "BBH0088"),
            v(4, "Daewoo Cielo GLE", 2990, "Rojo", "PSE279"),
            v(5, "Renault Twingo", 2600, "Verde", "PQR0555"),
        ]
    }

    /// Como lo lee el lector de Windows: con letras cambiadas y restos de la ficha de arriba y de la de abajo.
    const CAPTURA: &str = "Consultado el 23/ Verificalo mismo en\nsrienlinea Con PSE279\nPOR QUE ESTE PRECIO\nSRI, ATM y AMT.\nMatricula pagada hasta 2025.\nFICHA DEL VEHÍCULO\np R_7M .\nABX4B3\nVEHiCULO IS DEL CATALOGO\nRENAULT\n1.6L\nPRECIO • NEGOCIABLE\n$3.450\nFICHA TÉCNICA\nCILINDRAJE\nCHASIS (AMT)\nVALORES PENDIENTES EN EL SRI\nCon laplaca ABX483,\nFICHA DEL VEHÍCULO\nMZY 0327\nVEHICULO 14 DEL CATÁLOGO\nCHEVROLET\nCORSA";

    #[test]
    fn lee_que_carros_nuestros_salen_en_una_captura() {
        let v = patio();
        let ids = |t: &str| en_la_imagen(t, &v).iter().map(|x| x.id).collect::<Vec<_>>();
        assert_eq!(ids(CAPTURA), [1, 2], "de arriba abajo, y sin el que quedó cortado");
        assert_eq!(ids("RENAULT TWINGO 1.2L\n2002\nPRECIO NEGOCIABLE\n$2.600"), [5], "una foto con precio");
        for t in ["COMPROBANTE DE TRANSFERENCIA\n$ 300,00\nBanco Inventado", "PLACA ACTUAL GTY1234\nMARCA FORD\nCHASIS\nMATRICULA", ""] {
            assert!(ids(t).is_empty(), "{t}");
        }
    }

    #[test]
    fn este_renault_y_el_corsita_que_esta_debajo_son_los_de_la_captura() {
        let v = patio();
        let l = |tipo: &str, t: Option<&str>, fecha: i64| Linea { texto: t.map(str::to_owned), propio: false, tipo: tipo.into(), fecha };
        let mut h = vec![l("texto", Some("del corsita que está debajo también páseme los datos"), 300), l("texto", Some("quiero saber más de este renault"), 130), l("imagen", None, 100)];
        let mut i = vec![Imagen { mensaje: 9, trato: None, letras: Some(CAPTURA.into()), fecha: 100 }];
        nombrar(&mut h, &mut i, &v);
        assert!(i.is_empty(), "ya no es un comprobante ni la matrícula del suyo");
        let t: Vec<&str> = h.iter().map(|l| l.texto.as_deref().unwrap()).collect();
        assert!(t[2].contains("Megane") && t[1].contains("Megane") && !t[1].contains("de este renault"), "{t:?}");
        assert!(t[0].to_lowercase().contains("azul") || t[0].contains("3.690"), "{t:?}");
        // Pregunta por otro que no sale en la captura: ese.
        let mut h = vec![l("texto", Some("y el twingo?"), 130), l("imagen", None, 100)];
        nombrar(&mut h, &mut vec![Imagen { mensaje: 9, trato: None, letras: Some(CAPTURA.into()), fecha: 100 }], &v);
        assert_eq!(h[0].texto.as_deref(), Some("y el twingo?"));
    }
}
