//! Conversaciones reales que salieron mal o que el dueño corrigió, con los datos cambiados. Cada una se queda aquí para siempre: si algo
//! vuelve a contestarlas mal, se nota antes de instalarlo.

use orbita_datos::cerebro::Saber;

use super::*;

/// Martes 22 de diciembre de 2026, 20:07 en Quito.
const AHORA: i64 = 1_797_988_020;

fn patio() -> Vec<Vehiculo> {
    let v = |id: i64, nombre: &str, anio: i32, precio: i64, color: &str, estado: &str| Vehiculo {
        id,
        nombre: nombre.into(),
        anio: Some(anio),
        precio: Some(precio),
        color: Some(color.into()),
        estado: estado.into(),
        fotos: vec!["/f".into()],
        matricula: Some("Matrícula pagada hasta 2025. Debe $90, que se pagan aparte".into()),
        ..Default::default()
    };
    vec![
        v(1, "Chevrolet Corsa 5P A/C 1.4L", 2004, 4100, "Azul", "disponible"),
        v(2, "Chevrolet Corsa 5P A/C 1.4L", 2004, 4300, "Gris", "disponible"),
        v(3, "Peugeot Berlina 206 XT 5P 1.6", 2010, 4600, "Rojo", "disponible"),
        v(4, "Peugeot Break 306 XR 1.6", 2001, 3700, "Verde", "disponible"),
        v(5, "Renault Megane 1.6 M/T", 2005, 5000, "Plateado", "disponible"),
        v(6, "Fiat Mille", 1999, 1800, "Blanco", "disponible"),
        v(7, "Chevrolet Sail 1.4 4P AC", 2015, 8100, "Plateado", "disponible"),
        v(8, "Chevrolet Cheyenne 4X4", 1990, 3100, "Rojo", "disponible"),
        v(9, "Suzuki Forsa", 1995, 2500, "Blanco", "vendido"),
    ]
}

/// «C: …» lo escribió el cliente; «O: …», el negocio; «I: …», una foto nuestra con su pie; «F:», una foto del cliente que no es de las nuestras. Del más viejo al más nuevo.
fn historia(l: &[&str]) -> Vec<Linea> {
    let n = l.len() as i64;
    let mut h: Vec<Linea> = l
        .iter()
        .enumerate()
        .rev()
        .map(|(i, x)| {
            let (quien, t) = x.split_once(':').expect("quién lo dijo");
            let foto = quien == "F";
            Linea { texto: (!foto).then(|| t.trim().to_owned()), propio: matches!(quien, "O" | "I"), tipo: if foto || quien == "I" { "imagen" } else { "texto" }.into(), fecha: AHORA - (n - i as i64) * 20 }
        })
        .collect();
    hilo::de_corrido(&mut h);
    hilo::sin_lo_reenviado(&mut h);
    hilo::con_presupuesto(&mut h);
    hilo::sin_el_suyo(&mut h);
    hilo::con_el_elegido(&mut h, &patio());
    h
}

fn contesta_con(l: &[&str], interes: i32, cita: Option<(i64, bool)>, frases: &[(&str, &str)]) -> Contestacion {
    contesta_en(l, interes, cita, frases, &patio(), &[])
}

fn contesta_en(l: &[&str], interes: i32, cita: Option<(i64, bool)>, frases: &[(&str, &str)], v: &[Vehiculo], saberes: &[Saber]) -> Contestacion {
    contesta_visto(l, interes, cita, frases, v, saberes, None)
}

/// `visto`: ya vio todo lo que hay, y estos llegaron después.
fn contesta_visto(l: &[&str], interes: i32, cita: Option<(i64, bool)>, frases: &[(&str, &str)], v: &[Vehiculo], saberes: &[Saber], visto: Option<&[i64]>) -> Contestacion {
    contesta_a(AHORA, l, interes, cita, frases, v, saberes, visto)
}

#[allow(clippy::too_many_arguments)]
fn contesta_a(ahora: i64, l: &[&str], interes: i32, cita: Option<(i64, bool)>, frases: &[(&str, &str)], v: &[Vehiculo], saberes: &[Saber], visto: Option<&[i64]>) -> Contestacion {
    contesta_h(ahora, &historia(l), interes, cita, frases, v, saberes, visto, false)
}

/// Con la historia ya armada, y si es `de_noche`.
#[allow(clippy::too_many_arguments)]
fn contesta_h(ahora: i64, h: &[Linea], interes: i32, cita: Option<(i64, bool)>, frases: &[(&str, &str)], v: &[Vehiculo], saberes: &[Saber], visto: Option<&[i64]>, de_noche: bool) -> Contestacion {
    let suyas: Vec<(String, String)> =
        [("direccion", "Estamos en la Calle Inventada y Otra Calle.")].iter().chain(frases).map(|(a, b)| ((*a).into(), (*b).into())).collect();
    let respuestas: Vec<Respuesta> = [("horario", "Atiendo de 8:30 a 17:30"), ("ubicacion", "Estamos en el norte"), ("papeles", "Tengo los papeles firmados"), ("credito", "Solo de contado"), ("contado", "Efectivo o tarjeta")]
        .iter()
        .enumerate()
        .map(|(i, (tema, texto))| Respuesta { id: i as i64 + 1, tema: (*tema).into(), texto: (*texto).into() })
        .collect();
    let reglas: Vec<Regla> = recomendadas().into_iter().zip(1..).map(|(r, id)| Regla { id, ..r }).collect();
    let a = Ajustes { citas_solas: true, dias: vec![1, 2, 3, 4, 5, 6, 7], desde: 0, hasta: 1440, citas_desde: 510, citas_hasta: 1050, zona: -300, ..Default::default() };
    contestar(&Situacion {
        historia: h,
        primero: false,
        abierto: true,
        ajustes: &a,
        reglas: &reglas,
        respuestas: &respuestas,
        vehiculos: v,
        dichos: &[],
        turno: 0,
        casos: &[],
        citas: ahora != AHORA,
        solo_informa: de_noche,
        ahora,
        frases: &suyas,
        ganchos: &SIN_GANCHOS,
        interes,
        cita,
        catalogo_dado: true,
        visto,
        saberes,
        leido: None,
        tratos: &[],
        imagenes: &[],
    })
}

/// El mismo patio, con uno que dejó de estar disponible hace esos segundos. El último mensaje es de hace 20; el anterior, de hace 40.
fn patio_sin(id: i64, estado: &str, se_dice: Option<bool>, hace: i64) -> Vec<Vehiculo> {
    patio().into_iter().map(|v| if v.id == id { Vehiculo { estado: estado.into(), se_dice_vendido: se_dice, salio_en: Some(AHORA - hace), ..v } } else { v }).collect()
}

/// Con la historia ya armada: para mensajes sin texto o sin fecha.
fn salio_de(h: &[Linea], v: &[Vehiculo]) -> Contestacion {
    let textos: Vec<&str> = hilo::de_ahora(h).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    let a = Ajustes::default();
    let s = Situacion { historia: h, primero: false, abierto: true, ajustes: &a, reglas: &[], respuestas: &[], vehiculos: v, dichos: &[], turno: 0, casos: &[], citas: false, solo_informa: false, ahora: AHORA, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: true, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] };
    crate::salio::contestar(&s, &textos, &detectar_juntos(&textos)).unwrap_or_default()
}

fn contesta(l: &[&str]) -> Contestacion {
    contesta_con(l, 50, None, &[])
}

/// Dice todo eso y nada de lo otro.
#[track_caller]
fn dice(c: &Contestacion, si: &[&str], no: &[&str]) {
    let t = trato::usted(&c.texto);
    assert!(si.iter().all(|x| t.contains(x)) && !no.iter().any(|x| t.contains(x)) && c.ayuda.is_none(), "{t}\n{c:?}");
}

const LOS_CORSA: [&str; 4] = ["C: corsas tiene?", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.100", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.300", "O: Cuál le gusta más?"];
const LOS_PEUGEOT: [&str; 4] =
    ["O: Peugeot Break 306 XR 1.6 2001 · $3.700", "O: Peugeot Berlina 206 XT 5P 1.6 2010 · $4.600", "C: Algun otro tipo", "O: Claro mi estimado, a ese precio también tengo el Megane 2005 en $5.000"];

#[test]
fn quien_busca_algo_que_no_hay_queda_anotado() {
    let c = contesta(&[&LOS_CORSA[..], &["C: 3 puertas"]].concat());
    dice(&c, &["De 3 puertas no me queda ninguno por ahora", "le aviso"], &["?"]);
    assert_eq!((c.pedido.as_deref(), &c.adjunto), (Some("Corsa de 3 puertas"), &None));
    // «208», hablando de Peugeot. La risa no estorba.
    let c = contesta(&[&LOS_PEUGEOT[..], &["O: Cuál le gusta más?", "C: 208", "C: Jajaja"]].concat());
    dice(&c, &["Peugeot 208", "le aviso"], &["?"]);
    assert_eq!(c.pedido.as_deref(), Some("Peugeot 208"));
    // Pide que le avisen, después de decirle que no hay.
    let c = contesta(&["C: tiene vitara 3 puertas 4x4?", "O: Vitara no me queda ninguno por ahora, apenas me llegue uno le aviso", "C: Si ves alguno por ahí me avisas"]);
    assert!(c.pedido.as_deref().is_some_and(|p| p.contains("Vitara") && p.contains("4x4") && p.contains("3 puertas")), "{c:?}");
}

#[test]
fn una_foto_que_no_es_nuestra_no_se_confunde() {
    let c = contesta(&["C: Ese Corsa ya no lo tiene", "F:"]);
    dice(&c, &["Ese no lo tengo", "tengo estos"], &["refiere"]);
    assert!(c.adjunto == Some(Adjunto::Opciones(vec![1, 2])) && c.aviso.is_some(), "{c:?}");
    let c = contesta(&["F:", "C: este cuánto cuesta?"]);
    dice(&c, &["Ese no lo tengo", "otros carritos"], &["De cuál"]);
    // Una foto sola la ve una persona; con otra cosa escrita, manda lo escrito.
    assert!(contesta(&["F:"]).ayuda.is_some());
    dice(&contesta(&["C: dónde están ubicados?", "F:"]), &["norte", "ía"], &["Calle Inventada"]);
}

#[test]
fn si_no_puede_ese_dia_se_le_da_otra_salida() {
    let invitado = ["C: lo último del fiat mille", "O: Claro mi pana, yo le doy la manito con el precio", "O: Venga mañana acá al patio y pregunte por mí"];
    let c = contesta(&[&invitado[..], &["C: Mi pana, esque mañana trabajo temprano", "C: Cómo podemos hacer"]].concat());
    dice(&c, &["No hay problema", "un ratito en la tarde", "17:30"], &["presupuest"]);
    let c = contesta(&[&invitado[..], &["O: Si mañana no alcanza, dígame qué día puede y con gusto le espero", "C: Creo que ya es para la otra semana"]].concat());
    dice(&c, &["Con gusto", "espero"], &["17:30?"]);
    // El lunes 28 se le vuelve a escribir, no antes.
    assert_eq!(c.seguir.map(orbita_intenciones::cuando::fecha), Some((2026, 12, 28)), "{c:?}");
    // Si dice otro día, es ese.
    let c = contesta(&[&invitado[..], &["C: por mi trabajo no puedo, pero el día sábado estoy ahí visitándoles"]].concat());
    assert!(c.cita.is_some_and(|x| orbita_intenciones::cuando::fecha(x.0) == (2026, 12, 26)), "{c:?}");
}

#[test]
fn dice_un_dia_y_se_le_espera_sin_preguntarle_la_hora() {
    let c = contesta(&["C: Ok por favor ayúdeme con la ubicación", "O: Estamos en la Calle Inventada y Otra Calle", "O: Al llegar pregunte por mí", "C: Ok muchas gracias", "C: Podría ir el día jueves tal ve atiende ?"]);
    dice(&c, &["le espero el jueves 24", "de 8:30 a 17:30"], &["hora le queda", "?"]);
    assert!(c.cita.is_some_and(|x| x.1.is_none()) && c.texto.matches("8:30").count() == 1, "{c:?}");
}

#[test]
fn a_quien_ofrece_menos_se_le_pide_un_poquito_mas() {
    let megane = ["C: Me interesa el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "O: Cuánto está presupuestando?"];
    let c = contesta(&[&megane[..], &["C: La verdad unos 4600 mi estima que dice"]].concat());
    // Desde el 25-dic, sin mínimo anotado se mantiene el precio y se le avisa al dueño.
    dice(&c, &["El precio es de $5.000", "viéndolo"], &["4.600"]);
    assert!(c.aviso.as_deref().is_some_and(|a| a.contains("$4.600") && a.contains("$5.000")) && negociar::nivel(c.aviso.as_deref().unwrap()) == 3, "{c:?}");
    // Casi lo que cuesta, o muy poco: tampoco se acepta por chat.
    dice(&contesta(&[&megane[..], &["C: le doy 4900"]].concat()), &["El precio es de $5.000", "Venga mañana"], &["4.900"]);
    dice(&contesta(&[&megane[..], &["C: le doy 2500"]].concat()), &["El precio es de $5.000", "Venga mañana"], &["2.500"]);
}

#[test]
fn acepta_las_fotos_aunque_lo_escriba_como_suena() {
    let c = contesta(&["O: Me llegó el Chevrolet Cheyenne 1990 y me acordé de usted", "O: Le paso las fotos?", "C: Ola ya listo enbiemelas"]);
    assert_eq!(c.adjunto, Some(Adjunto::Fotos(vec![8])), "{c:?}");
}

#[test]
fn apartar_el_carro_es_la_excepcion() {
    let corsa = ["C: el corsa gris", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.300"];
    let c = contesta(&[&corsa[..], &["C: me lo puede separar?"]].concat());
    dice(&c, &["Con una reserva"], &[]);
    assert!(c.pregunta.is_some() && c.aviso.as_deref().is_some_and(|a| negociar::nivel(a) == 3), "{c:?}");
    // Viene en varios días por uno de los que vuelan: se le ofrece. Por otro, no.
    let viene = "C: voy el sábado";
    let rapidos = [("se_venden_rapido", "Sail, Aveo, Corsa, Forsa")];
    assert!(contesta_con(&[&corsa[..], &[viene]].concat(), 50, None, &rapidos).texto.contains("con una reserva"));
    assert!(!contesta_con(&["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", viene], 50, None, &rapidos).texto.contains("reservar"));
    assert!(!contesta(&[&corsa[..], &["C: voy mañana"]].concat()).texto.contains("reservar"), "mañana no hace falta");
}

#[test]
fn a_quien_agradece_se_le_contesta_una_vez_y_sin_pedirle_nada() {
    // «Estaremos en contacto» no es aceptar la visita.
    let c = contesta(&["O: Venga a verla mañana y le ayudo con un descuento", "C: Bueno, estaremos en contacto"]);
    assert!(c.cita.is_none() && c.ayuda.is_none(), "{c:?}");
    for t in ["Mil disculpas", "Jajaja"] {
        let c = contesta(&["O: Venga a verla mañana y le ayudo con un descuento", &format!("C: {t}")]);
        assert!(c.omitida.is_some() && c.ayuda.is_none(), "{t}: {c:?}");
    }
    for (t, es) in [("Mil gracias, Dios lo bendiga", "Con gusto, aquí le espero"), ("Gracias por toda la información", "Con gusto. Si se anima"), ("Mil gracias ya estoy mirando.", "Con gusto. Si se anima"), ("Gracias ya lod voy a revisar ahorita", "Con gusto. Si se anima")] {
        let c = contesta(&["O: Le paso los carritos que tengo disponibles", &format!("C: {t}")]);
        let v = trato::usted(&c.texto);
        assert!(v.contains(es) && !v.contains('?') && c.calma && c.adjunto.is_none(), "{t}: {c:?}");
        // Si vuelve a agradecer, ya no.
        let c = contesta(&["O: Le paso los carritos que tengo disponibles", "C: gracias", "O: Con gusto, aquí le espero", &format!("C: {t}")]);
        assert!(c.texto.is_empty() && c.ayuda.is_none(), "{t}: {c:?}");
    }
}

/// Un cliente real reenvió la foto de uno de los nuestros: Órbita armó la respuesta y la calló porque ya le había preguntado cuánto
/// presupuestaba. Se quedó sin saber nada.
#[test]
fn una_pregunta_repetida_no_deja_al_cliente_sin_respuesta() {
    let c = contesta(&["C: .", "O: Suzuki Vitara 1995 · $5.500", "O: Cuánto está presupuestando? Así le ayudo con un descuento", "C: Chevrolet Cheyenne 4X4 1990 · $3.100", "C: Y esta amigo"]);
    assert_eq!(c.adjunto, Some(Adjunto::Vehiculo(8)), "{c:?}");
    dice(&c, &["$3.100"], &["presupuestando"]);
    // Y si aun así quedara una frase repetida, se quita esa y sale lo demás.
    let h = historia(&["O: Le paso el catálogo con todo lo que tengo disponible", "C: Quisiera ver una doble cabina"]);
    let p: Piezas = vec![("Le paso el catálogo con todo lo que tengo disponible".into(), None), ("Doble cabina no me queda ninguna por ahora".into(), None)];
    let (q, j) = podar(&p, &h).unwrap();
    assert!(q.len() == 1 && q[0].0.starts_with("Doble cabina") && j.puntos >= natural::MINIMO);
}

#[test]
fn doble_cabina_no_es_cabina_simple() {
    let visto = ["O: Le paso las fotos de todos con su precio", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.100", "O: Peugeot Break 306 XR 1.6 2001 · $3.700"];
    let c = contesta(&[&visto[..], &["C: Quisiera ver una doble cabina"]].concat());
    dice(&c, &["oble cabina no me queda ninguna por ahora", "le aviso"], &["catálogo"]);
    assert!(c.pedido.as_deref().is_some_and(|p| p.contains("doble cabina")), "{c:?}");
}

/// «Cojen otro carro por pago y tambien dan crédito»: preguntó dos cosas, se le contestó una y se lo apartó como si solo buscara crédito.
#[test]
fn quien_da_el_suyo_en_parte_de_pago_no_se_aparta_por_preguntar_por_credito() {
    let c = contesta(&["O: Mercedes Benz E 220 1993", "C: Cojen otro carro por pago y tambien dan crédito"]);
    assert!(c.aparta.is_none() && c.omitida.is_none(), "{c:?}");
    let t = c.texto.to_lowercase();
    assert!((t.contains("parte de pago") || t.contains("qué tienes")) && t.contains("contado"), "las dos cosas: {c:?}");
    // Quien solo pregunta por crédito, sí.
    assert_eq!(contesta(&["O: Mercedes Benz E 220 1993", "C: dan crédito?"]).aparta, Some("solo_credito"));
}

/// Le dijimos «es manual» y el cliente sabía que no: estaba mal en el catálogo.
#[test]
fn si_el_cliente_sabe_mas_que_el_catalogo_se_confirma() {
    let l = ["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "O: Es manual", "C: No, es automático"];
    let c = contesta(&l);
    dice(&c, &["confirmarle bien ese dato"], &["manual", "automático"]);
    assert!(c.pregunta.as_ref().is_some_and(|p| p.0 == Some(5)) && c.aviso.is_some(), "{c:?}");
    // Pedir uno automático no es corregirnos.
    assert!(contesta(&["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "O: Es manual", "C: tiene alguno automático?"]).pregunta.is_none());
}

/// «Venga mañana acá al patio» … «ya mi bro mañana estare por ahi», y Órbita no entendió que venía. De cualquier forma que lo diga, se
/// le espera ese día, sin preguntarle la hora, y queda anotado.
#[test]
fn quien_dice_que_viene_queda_anotado_lo_diga_como_lo_diga() {
    let invitado = ["C: Ese precio es fijo o negociable", "O: Claro, yo le doy la manito con el precio", "O: Venga mañana acá al patio y pregunte por mí"];
    let dia = |t: &str| {
        let c = contesta(&[&invitado[..], &[&format!("C: {t}")]].concat());
        let v = trato::usted(&c.texto);
        assert!(v.contains("e espero") && !v.contains('?') && c.ayuda.is_none(), "{t}: {c:?}");
        (orbita_intenciones::cuando::fecha(c.cita.unwrap_or_else(|| panic!("{t}: {c:?}")).0).2, v)
    };
    for t in [
        "Ya mi bro mañana estare por ahi", "mañana le caigo", "ahi le llego mañana", "ahí nos vemos mañana", "mañana sin falta", "mañana voy con mi esposa", "ok mañana me doy una vuelta", "ya mi pana mañana",
        "mañana estaremos por ahí con mi papá", "si Dios quiere mañana estoy ahí", "Voy a ver si puedo ir mañana", "Dale mañana a las 10 estoy ahi", "manana ire", "Listo", "Ya listo", "ahi estare", "estare por ahi",
    ] {
        assert_eq!(dia(t).0, 23, "{t}");
    }
    assert_eq!(dia("el sabado estare por ahi").0, 26);
    // Dijo la parte del día: se le repite.
    assert!(dia("mañana en la tarde caigo").1.contains("mañana en la tarde"));
    assert!(dia("mañana a primera hora estoy ahi").1.contains("mañana en la mañana"));
    // No viene, o todavía no sabe.
    for t in ["mañana trabajo", "mañana voy a trabajar", "mañana no puedo", "mañana le aviso", "mañana me voy de viaje"] {
        let c = contesta(&[&invitado[..], &[&format!("C: {t}")]].concat());
        assert!(c.cita.is_none() && c.ayuda.is_none() && !c.texto.contains("espero mañana"), "{t}: {c:?}");
    }
}

/// Lo escribió anoche y se le contesta en la mañana: viene hoy, no mañana.
#[test]
fn manana_dicho_anoche_es_hoy() {
    let mut h = historia(&["O: Venga mañana acá al patio y pregunte por mí", "C: Ya mi bro mañana estare por ahi"]);
    let a = Ajustes { zona: -300, ..Default::default() };
    let v = hilo::al_dia(&mut h, &a, AHORA + 12 * 3600);
    assert_eq!(h[0].texto.as_deref(), Some("Ya mi bro hoy estare por ahi"));
    assert_eq!(h[1].texto.as_deref(), Some("Venga hoy acá al patio y pregunte por mí"));
    assert_eq!(v[0].1, "Ya mi bro mañana estare por ahi", "para citar su mensaje hace falta como lo escribió");
    assert!(hilo::al_dia(&mut historia(&["C: mañana voy"]), &a, AHORA + 3600).is_empty(), "el mismo día no cambia nada");
}

/// Preguntó por una camioneta, volvió para decir que por el momento no puede, y se le ofrecieron tres carros más.
#[test]
fn a_quien_por_ahora_no_puede_se_le_deja_tranquilo() {
    let antes = ["C: vi una camioneta cheyenne quería saber si los precios son reales", "O: Chevrolet Cheyenne 4X4 1990 · $3.100", "O: Cuánto está presupuestando? Así veo cómo le ayudo con un descuento"];
    for t in [
        "Hola disculpe que recién responda a su mensaje estimado, si yo estaba interesado en la camioneta, pero la verdad que por el momento no puedo",
        "por ahora no puedo comprar", "no tengo la plata todavia", "estoy ahorrando", "mas adelante le escribo cuando tenga el dinero", "Por el momento no gracias",
    ] {
        let c = contesta(&[&antes[..], &[&format!("C: {t}")]].concat());
        let v = trato::usted(&c.texto);
        assert!((v.contains("no hay problema") || v.contains("No se preocupe")) && !v.contains('?') && !v.contains('$') && c.adjunto.is_none() && c.ayuda.is_none(), "{t}: {c:?}");
        // El miércoles 6 de enero, quince días después, se le vuelve a escribir.
        assert_eq!(c.seguir.map(orbita_intenciones::cuando::fecha), Some((2027, 1, 6)), "{t}");
    }
    // Lo que sigue pidiendo algo, o habla de la visita, no es eso.
    for t in ["por el momento no puedo ir, el sábado paso", "por ahora no tengo todo, ¿cuánto sería lo último?", "no tengo el dinero completo, dan crédito?"] {
        let c = contesta(&[&antes[..], &[&format!("C: {t}")]].concat());
        assert!(!c.texto.contains("no hay problema. Cualquier"), "{t}: {c:?}");
    }
}

/// «Similares» a una camioneta son camionetas.
#[test]
fn a_quien_miraba_una_camioneta_se_le_ofrecen_camionetas() {
    let mut v = patio();
    v.push(Vehiculo { id: 20, nombre: "Chevrolet Luv D-Max".into(), anio: Some(2008), precio: Some(8000), estado: "reservado".into(), ..Default::default() });
    let de = |i: usize| catalogo::similares(&v[i], &v).iter().map(|x| x.id).collect::<Vec<_>>();
    assert_eq!(de(9), [8], "la Cheyenne, aunque cueste menos; no el Sail");
    assert!(!de(6).contains(&8), "a quien mira un Sail no se le ofrece una camioneta");
}

/// Con el dueño viendo cuánto vale lo del cliente, Órbita no se mete a adivinar: recibe los datos y le avisa.
#[test]
fn lo_del_cliente_lo_ve_una_persona() {
    let datos = |antes: &[&str], t: &str| {
        let c = contesta(&[antes, &[&format!("C: {t}")]].concat());
        assert!(c.ayuda.as_deref().is_some_and(|a| a.contains("su vehículo")) && !c.texto.contains("disponible") && !c.texto.contains("manito"), "{t}: {c:?}");
        c.texto
    };
    let placas = ["C: Tengo 2 motos y si quisiera cuadrar", "O: Lo que necesito es ver en qué precio te cogen a las dos motos", "O: Placa de las dos panita", "O: Para verle en el sistema"];
    assert!(datos(&[&placas[..], &["C: AB123C", "C: Esa es la de la 200", "C: CD456E"]].concat(), "Q dice").contains("ya recibí las dos placas"));
    assert!(datos(&["O: Porque tengo dos clientes bien interesados en un Swift", "O: Cuánto tiene de km amigo disculpe"], "35500").contains("ya lo reviso"));
    assert!(datos(&["O: Que año panita", "O: 2023?"], "Si es 2023").contains("ya lo reviso"));
    datos(&["O: aún tiene el carrito", "C: Si", "O: Puede dictarme la placa", "C: ABC123", "O: Ya le reviso"], "Como 1300 debe");
    datos(&["C: ayudeme para no viajar de gana", "O: Pásame su placa", "O: De la moto"], "buenas tardes amigo que oaso digame");
    datos(&["O: Pero usted tiene que traer la moto"], "los mil esta mucho / y por cual me harian cambio por cambio ?");
    let dinero = ["C: tengo una moto para dar", "O: Si le hacen el cambio inmediato", "O: Me van a pedir de 500 a mil por su moto"];
    datos(&dinero, "me piden 300 o 600 dice encima?");
    datos(&dinero, "esas motos son de carrera no pasan revision amigo");
    datos(&["C: Ustedes compran carros", "O: Sí amigo"], "Es un for fiesta del 99 pero tiene algo de deuda y es manual");
    let c = contesta(&["C: tengo 2 motos para dar en parte de pago", "O: Ya amigo me avisa aquí ando", "C: Esa es la Suzuki q le dije"]);
    assert!(c.ayuda.is_some() && c.texto.is_empty(), "{c:?}");
    // «Gracias» no es un dato.
    let c = contesta(&["O: Pásame la placa", "O: Ya le están checando su moto amigo", "C: bueno chevere gracias mi estimado"]);
    assert!(c.texto.contains("Con gusto") && c.ayuda.is_none(), "{c:?}");
    // Lo que Órbita sabe, lo sigue contestando.
    let c = contesta(&[&placas[..], &["C: y donde estan ubicados?"]].concat());
    // El sector y qué día viene; con el día va la dirección (dueño, 25-dic).
    assert!(c.texto.contains("norte") && c.texto.contains("día") && c.ayuda.is_none(), "{c:?}");
}

#[test]
fn un_si_por_favor_junto_tambien_es_un_si() {
    // «Sí, porfavor», junto, a «sí está el Corsa»: quiere verlo.
    let c = contesta(&["C: Un megane", "O: Si está en el catálogo el Megane 2005 amigo", "C: Si porfavor"]);
    assert!(!c.texto.is_empty() || c.adjunto.is_some(), "{c:?}");
}

#[test]
fn a_quien_cuenta_cual_compro_no_se_le_ofrece_nada() {
    let c = contesta(&["O: Venga para que se lleve algún carrito", "C: Q tal amigaso ya conseguí uno", "O: Chévere panita cual se compró", "C: El wosbaguem"]);
    assert!(c.texto.is_empty() && c.ayuda.is_none(), "{c:?}");
}

#[test]
fn si_pueden_ir_hasta_alla_lo_dice_el_dueno() {
    let c = contesta(&["O: Ya me confirmaron", "C: buen dia", "C: ustedes podrian venir hasta aca ?"]);
    assert!(c.pregunta.is_some() && c.texto.contains("confirmo"), "{c:?}");
}

/// Lo que se vio al ensayar la guía del dueño (23-dic): bien dicho, pero no era lo que el cliente necesitaba.
#[test]
fn la_atencion_que_da_un_buen_vendedor() {
    let mira = ["C: el megane cuánto cuesta", "O: Renault Megane 1.6 M/T 2005 · $5.000"];
    let de = |t: &str| contesta(&[&mira[..], &[&format!("C: {t}")]].concat());
    // Más barato que el que mira, no el catálogo entero. Los más cercanos primero.
    let c = de("algo más barato tiene?");
    assert!(matches!(&c.adjunto, Some(Adjunto::Opciones(v)) if v[0] == 3 && !v.contains(&5)), "{c:?}");
    let c = contesta(&["C: el fiat mille", "O: Fiat Mille 1999 · $1.800", "C: no tiene uno más económico?"]);
    assert!(c.texto.contains("de los más económicos") && c.adjunto.is_none(), "{c:?}");
    // «Algo hasta 4.500», aunque estuviera mirando otro: con fotos.
    let c = de("tiene algo hasta 4500?");
    assert!(matches!(&c.adjunto, Some(Adjunto::Opciones(v)) if v.len() > 2), "{c:?}");
    // Su moto es «ella».
    let c = de("aceptan mi moto en parte de pago?");
    assert!(c.texto.contains("te la recibo") && c.texto.contains("venderla"), "{c:?}");
    assert!(de("aceptan mi carro en parte de pago?").texto.contains("te lo recibo"));
    // Los envíos los sabe el dueño: se le pregunta una vez.
    for t in ["hacen envíos a Guayaquil?", "me lo entregan en Loja?", "realizan entregas a otras ciudades", "soy de Ambato, me puede enviar?", "me lo puede enviar a Manta", "cuánto cuesta el envío?"] {
        let c = de(t);
        assert!(c.pregunta.is_some() && c.aviso.as_deref().is_some_and(|a| a.contains("entrega")), "{t}: {c:?}");
    }
    for t in ["si me gusta lo puedo llevar hasta Loja", "me envía fotos?", "me puede enviar la ubicación", "me puede enviar?", "me manda más fotos a este número", "soy de Ambato, me puede enviar fotos?"] {
        assert!(!de(t).aviso.is_some_and(|a| a.contains("entrega")), "{t}");
    }
    // No puede mañana, aunque no se le hubiera invitado todavía.
    assert!(de("yo mañana trabajo temprano, cómo hacemos").texto.contains("ratito en la tarde") || de("yo mañana trabajo temprano, cómo hacemos").texto.contains("qué día puedes"));
}

/// Cuando no está claro, no se cambia de tema: lo sigue quien le preguntó.
#[test]
fn no_cambia_de_tema_cuando_no_entiende() {
    for l in [&["O: ya compró su carrito?", "O: En el patio amigo", "O: O en otro lado", "C: En otro lado"][..], &["C: Cuanto quieres para hacer negocio", "O: 2290", "C: No le entiendo disculpe"][..]] {
        let c = contesta(l);
        assert!(c.texto.is_empty() && c.ayuda.is_some(), "{c:?}");
    }
}

/// Segundo ensayo de la guía (23-dic): el precio que frena, quién vende y cuáles se parecen.
#[test]
fn no_deja_pasar_a_quien_le_parece_caro() {
    let mira = ["C: el megane cuánto cuesta", "O: Renault Megane 1.6 M/T 2005 · $5.000"];
    let de = |t: &str| contesta(&[&mira[..], &[&format!("C: {t}")]].concat());
    for t in ["está muy caro", "uy no me alcanza", "se me sale del presupuesto", "carísimo", "no tengo tanto"] {
        let c = de(t);
        assert!(c.texto.contains("negociable") && c.texto.contains("Cuánto tienes pensado") && c.ayuda.is_none(), "{t}: {c:?}");
    }
    // Ya dijo cuánto tiene: van los que le alcanzan.
    let c = contesta(&["C: tengo 4500", "O: Listo", "C: el megane cuánto cuesta", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: está muy caro"]);
    assert!(matches!(&c.adjunto, Some(Adjunto::Opciones(v)) if !v.is_empty()) && c.texto.contains("más económicos"), "{c:?}");
    // «Un caro» es un carro mal escrito, y pedir uno que no sea caro no es quejarse.
    for t in ["quiero un caro por favor", "uno que no sea muy caro", "no me alcanza el tiempo"] {
        assert!(!de(t).texto.contains("el precio es negociable"), "{t}");
    }
    // Quién vende y por qué: lo mismo que contesta el dueño.
    for t in ["usted es el dueño o es patio?", "es de patio o particular?", "por qué lo vende?", "es dueño directo?"] {
        assert!(de(t).texto.contains("patio de compra y venta"), "{t}: {:?}", de(t));
    }
    assert!(!de("es placa particular?").texto.contains("patio de compra") && !de("fue taxi o es de uso particular?").texto.contains("patio de compra"));
    // Cuántos dueños tuvo es un dato de ese carro: se confirma y se le pregunta al dueño.
    let c = de("cuántos dueños ha tenido?");
    assert!(c.pregunta.is_some(), "{c:?}");
    // Parecidos al que mira, no el catálogo entero.
    let c = de("qué otro tiene parecido");
    assert!(matches!(&c.adjunto, Some(Adjunto::Opciones(v)) if !v.is_empty()), "{c:?}");
    // Los documentos que lleva él los sabe el dueño.
    let c = de("qué documentos necesito para comprar?");
    assert!(c.aviso.as_deref().is_some_and(|a| a.contains("documentos")), "{c:?}");
    // «Qué onda» saluda.
    assert!(!de("que onda bro aun tiene el carro").texto.contains("Honda"));
}

/// Tercer ensayo de la guía (23-dic): conversaciones enteras. En cada una, lo que diría un buen vendedor.
#[test]
fn contesta_como_un_buen_vendedor() {
    let mira = ["C: el megane cuánto cuesta", "O: Renault Megane 1.6 M/T 2005 · $5.000"];
    let de = |t: &str| contesta(&[&mira[..], &[&format!("C: {t}")]].concat());
    // Pone precio y día: se le contestan los dos. Solo el día parecería que se acepta el precio.
    let c = de("4900 y voy mañana mismo");
    assert!(c.texto.contains("un poquito") && c.texto.contains("te espero mañana") && c.cita.is_some() && c.aviso.as_deref().is_some_and(|a| a.contains("$4.900")), "{c:?}");
    // Ya casi se cierra por hoy: también se le contesta el precio.
    let c = de("4900 y voy hoy mismo");
    assert!((c.texto.contains("El precio es de $5.000") || c.texto.contains("un poquito")) && c.texto.contains("mañana"), "{c:?}");
    let c = de("le doy 4000 y voy mañana");
    assert!(c.texto.contains("Súbele un poquito") && c.texto.contains("mañana") && c.cita.is_some(), "{c:?}");
    // No es estafa, y el precio es ese.
    assert!(de("no es estafa?").texto.contains("tengo los papeles"));
    assert!(de("los precios del anuncio son de verdad?").texto.contains("ese es el precio"));
    // Un video lo graba el dueño: se le avisa, y mientras van las fotos.
    let c = de("quisiera ver un videito de ese carro");
    assert!(c.texto.contains("te lo grabo") && c.aviso.as_deref().is_some_and(|a| a.contains("video")) && c.ayuda.is_none(), "{c:?}");
    // Que lo llamen: se le dice que sí y al dueño se le avisa enseguida.
    let c = de("me puede llamar?");
    assert!(c.texto.contains("te llamo") && crate::negociar::nivel(c.aviso.as_deref().unwrap_or_default()) == 3, "{c:?}");
    assert!(de("a qué número le llamo?").texto.contains("este mismo número"));
    // Lo conversa en su casa: se le da su tiempo y se invita a los dos.
    let c = de("muchas gracias, lo converso con mi esposa");
    assert!(c.texto.contains("con calma") && c.calma, "{c:?}");
    // Me pagan a fin de mes: con una reserva se le aparta.
    assert!(de("tengo ahorita dos mil y a fin de mes me pagan, me puede esperar?").texto.contains("confirmo"), "sin reserva firmada no se asegura: lo decide el dueño (25-dic)");
    // Cuál le recomienda: de los que vio, lo de cada uno. Si no vio ninguno, primero con cuánto cuenta.
    let c = contesta(&[&LOS_CORSA[..], &["C: cuál me recomienda?"]].concat());
    // Una opinión con su razón, no «depende para qué lo necesitas» (así aconsejó el dueño, 24-dic).
    assert!(c.texto.contains("yo me iría por el Corsa azul: te sale más económico") && c.adjunto.is_none(), "{c:?}");
    let c = contesta(&["C: buenas", "O: ¿Qué carrito buscas?", "C: cuál me recomienda?"]);
    assert!(c.texto.contains("cuánto tienes pensado") && c.adjunto.is_none(), "{c:?}");
    // No quiere ir en vano y todavía no puso el día: se le confirma que está.
    let c = de("seguro lo tiene todavía? para no ir en vano");
    assert!(c.texto.contains("todavía lo tengo") && c.ayuda.is_none(), "{c:?}");
    // Para quién es: falta con cuánto cuenta.
    for t in ["es para mi hija que está aprendiendo a manejar", "algo para trabajar en uber"] {
        let c = contesta(&["C: buenas", "O: ¿Qué carrito buscas?", &format!("C: {t}")]);
        assert!(c.texto.contains("cuánto tienes pensado") && c.adjunto.is_none(), "{t}: {c:?}");
    }
    // Dice que ya viene y no es hora: que no llegue y encuentre cerrado. El dueño se entera enseguida.
    let c = contesta(&["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: ya estoy por la avenida, dónde exactamente?"]);
    assert!(c.texto.contains("ya estoy cerrando") && c.ayuda.is_none() && crate::negociar::nivel(c.aviso.as_deref().unwrap_or_default()) == 3, "{c:?}");
}

/// «¿Le quedó alguna duda con un vehículo?» no lo dice nadie (23-dic): si no se sabe cuál miraba, se le pregunta por lo que vio o qué busca.
#[test]
fn el_seguimiento_nombra_el_suyo_o_no_nombra_ninguno() {
    let regla = Regla { id: 1, activa: true, cuando: "silencio".into(), texto: Some("¿Te sigue interesando {vehiculo}?".into()), ..Default::default() };
    let sigue = |l: &[&str], vio: bool| {
        let (h, v, a) = (historia(l), patio(), Ajustes { zona: -300, ..Default::default() });
        crate::flujos::insistir(&Situacion { historia: &h, primero: false, abierto: true, ajustes: &a, reglas: &[], respuestas: &[], vehiculos: &v, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: AHORA, frases: &[], ganchos: &SIN_GANCHOS, interes: 10, cita: None, catalogo_dado: vio, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] }, &regla).texto
    };
    assert_eq!(sigue(&["C: el megane cuánto cuesta", "O: Está en $5.000"], false), "¿Te sigue interesando el Renault Megane 2005?");
    assert!(sigue(&["C: hola buenas", "O: Aquí tienes el catálogo"], true).contains("los carritos que te pasé"));
    let t = sigue(&["C: hola buenas", "O: ¿Qué carrito buscas?"], false);
    assert!(t.contains("buscando un carrito") || t.contains("buscas un carrito"), "{t}");
    // El 21 de diciembre de 2026 es el día 20.808.
    assert_eq!([20_811, 20_812, 20_813, 20_819].map(crate::flujos::es_fiesta), [false, true, false, true]);
}

/// Un nombre que no cuadra con el año no dice de qué tipo es: un «Amarok» de los ochenta no es camioneta. Se le avisa al dueño.
#[test]
fn no_se_fia_de_un_modelo_que_todavia_no_existia() {
    let v = |anio| Vehiculo { id: 9, nombre: "Volkswagen Amarok".into(), anio: Some(anio), precio: Some(2000), estado: "disponible".into(), ..Default::default() };
    assert_eq!((crate::recomendar::clase(&v(1987)), crate::recomendar::clase(&v(2012))), (None, Some("camioneta")));
    assert!(crate::catalogo::contradicciones(&v(1987)).iter().any(|x| x.0 == "modelo") && crate::catalogo::contradicciones(&v(2012)).is_empty());
}

/// «¿Con tarjeta de crédito?» pregunta cómo se paga, no pide financiamiento (un cliente real, 21-dic). Si el dueño ya dijo cómo se difiere, eso.
#[test]
fn la_tarjeta_de_credito_no_es_pedir_credito() {
    let mira = ["C: el megane cuánto cuesta", "O: Renault Megane 1.6 M/T 2005 · $5.000"];
    let de = |t: &str| contesta(&[&mira[..], &[&format!("C: {t}")]].concat());
    let c = de("aceptan tarjeta de crédito?");
    assert!(c.texto.contains("Efectivo o tarjeta") && !c.texto.contains("contado, en"), "{c:?}");
    assert!(de("se puede diferir con la tarjeta?").pregunta.is_some());
    for t in ["dan crédito directo?", "con cuánto de entrada?", "tienen financiamiento?"] {
        assert!(!de(t).texto.contains("Efectivo o tarjeta"), "{t}");
    }
}

/// Cuarto ensayo (23-dic): lo que se contesta a un primer mensaje nuestro. Ninguno se queda sin respuesta ni recibe la de otra cosa.
#[test]
fn a_ninguno_lo_deja_sin_respuesta() {
    let mira = ["O: Muy buenos días, me escribió por el Renault Megane 2005", "O: Renault Megane 1.6 M/T 2005 · $5.000", "O: ¿Qué día lo viene a ver?"];
    let todos = ["O: Muy buenos días, me escribió por los carritos que tengo", "O: ¿Cuál le interesa?"];
    let de = |antes: &[&str], t: &str| contesta(&[antes, &[&format!("C: {t}")]].concat());
    for (t, dice) in [
        ("no recuerdo haber escrito", "le escribo por los carritos"),
        ("número equivocado", "la molestia"),
        ("ayer pasé y estaba cerrado", "qué pena"),
        ("ya lo vi, está muy oxidado", "algo distinto"),
        ("no tengo el dinero completo", "Cuánto tiene pensado"),
        ("me faltan 500", "Cuánto tiene pensado"),
        ("mi esposo le escribe", "Con gusto"),
        ("es nuevo?", "usados"),
    ] {
        let c = de(&mira, t);
        assert!(trato::usted(&c.texto).contains(dice) && c.ayuda.is_none(), "{t}: {c:?}");
    }
    assert_eq!(crate::negociar::nivel(de(&mira, "fui el sábado y no había nadie").aviso.as_deref().unwrap_or_default()), 3);
    // Preguntas que solo sabe el dueño: se le hacen a él, una vez.
    for t in ["cuánto gasta de gasolina?", "es original el motor?", "puede traerlo a la Villaflora?"] {
        assert!(de(&mira, t).pregunta.is_some(), "{t}: {:?}", de(&mira, t));
    }
    // Cómo lo busca, aunque lo diga en dos palabras.
    let opciones = |t: &str| match de(&todos, t).adjunto { Some(Adjunto::Opciones(v)) => v, otro => panic!("{t}: {otro:?}") };
    assert!(!opciones("cuáles son de 4500 para abajo").is_empty() && !opciones("el más nuevo que tenga").is_empty());
    assert!(de(&todos, "el segundo").texto.contains("Dime el modelo"), "{:?}", de(&todos, "el segundo"));
}

/// Lo mismo, como lo escribe la gente (23-dic).
#[test]
fn entiende_igual_lo_mal_escrito() {
    let mira = ["C: el megane cuánto cuesta", "O: Renault Megane 1.6 M/T 2005 · $5.000"];
    let de = |t: &str| contesta(&[&mira[..], &[&format!("C: {t}")]].concat());
    for (t, dice) in [
        ("sta muy karo", "negociable"),
        ("no m alcansa", "negociable"),
        ("ayer fui i estava serrado", "qué pena"),
        ("es de comfianza?", "tengo los papeles"),
        ("asta cuanto me deja", "El precio es de $"),
        ("si se puede bajar algo voy", "El precio es de $"),
        ("me puede yamar", "te llamo"),
        ("me manda la ubi", "norte"),
        ("se puede matricular a mi nombre", "firmados"),
        ("aseptan moto", "te la recibo"),
    ] {
        assert!(de(t).texto.contains(dice), "{t}: {:?}", de(t));
    }
    // «Un caro» sigue siendo un carro.
    assert!(!de("kiero un caro").texto.contains("No te preocupes"));
}

/// Charlas enteras (23-dic): lo que solo se ve cuando la conversación sigue.
#[test]
fn en_una_charla_larga_no_se_queda_muda_ni_se_repite() {
    let muchos = ["C: hasta 5000", "O: Mira, estos son:", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.100", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.300", "O: Renault Megane 1.6 M/T 2005 · $5.000", "O: Fiat Mille 1999 · $1.800"];
    let tras = |antes: &[&str], suyos: &[&str]| contesta(&antes.iter().map(|x| (*x).to_owned()).chain(suyos.iter().map(|t| format!("C: {t}"))).collect::<Vec<_>>().iter().map(String::as_str).collect::<Vec<_>>());
    // Un dato que no se sabe, y no se sabe de cuál: se le pregunta a él. Lo que diga después se le contesta igual.
    let c = tras(&muchos, &["y ese gasta mucho?"]);
    assert!(c.texto.contains("De cuál") && c.ayuda.is_none(), "{c:?}");
    let c = tras(&muchos, &["y ese gasta mucho?", "el domingo en la mañana voy"]);
    assert!(c.cita.is_some() && c.pregunta.is_some() && c.ayuda.is_none(), "{c:?}");
    // Vio cuatro: se le recomiendan dos, con la razón.
    let c = tras(&muchos, &["cuál me recomienda"]);
    assert!(c.texto.contains("los más nuevos") && c.texto.matches('$').count() >= 2 && c.adjunto.is_none(), "{c:?}");
    // La suya es la suya, aunque la marca no esté en el patio. Cuánto le dan se ve en el patio.
    let moto = ["C: reciben moto?", "O: Sí te la recibo en parte de pago, o te ayudo a venderla si prefieres", "O: Mándame fotos, el año, el kilometraje y si está al día"];
    let c = tras(&moto, &["es una bajaj 2020"]);
    assert!(!c.texto.contains("no me queda") && c.texto.contains("reviso") && !c.texto.contains("la marca"), "{c:?}");
    let c = tras(&moto, &["cuánto me dan"]);
    assert!(c.texto.contains("cuánto te cotizan") && c.texto.contains("esperas por ella") && c.ayuda.is_none() && c.aviso.is_some(), "{c:?}");
    // Vive lejos: no se le hace viajar sin saber cuánto. Y «¿cuánto valoran esa?», ante una nuestra, pregunta por la nuestra.
    assert!(tras(&[&moto[..], &["C: son 4 horas de viaje", "O: Ya mi amigo"]].concat(), &["cuánto me dan"]).ayuda.is_some());
    assert!(!tras(&["C: fotos de camionetas", "O: Chevrolet D-Max 2008 · $9.000"], &["y en cuánto valoran esa?"]).texto.contains("sin compromiso"));
    // Cuánto le dan ya lo sabe el dueño; lo que pide después se le contesta igual.
    let ya = [&moto[..], &["C: es una bajaj 2020, cuánto me dan", "O: Eso te lo digo viéndola aquí en el patio, sin compromiso", "O: ¿Qué día la traes?"]].concat();
    let c = tras(&ya, &["pero más o menos cuánto me dan", "puedo ir mañana?"]);
    assert!(c.cita.is_some() && c.ayuda.is_none() && c.aviso.is_some(), "{c:?}");
    // Callar no: se le dice que se está viendo, y el dueño se entera (dueño, 25-dic).
    let c = tras(&ya, &["pero más o menos cuánto me dan"]);
    assert!(c.texto.contains("cuánto te cotizan") && (c.ayuda.is_some() || c.aviso.is_some()), "{c:?}");
    // De lejos lo dijo antes.
    let c = tras(&["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: soy de Loja", "O: No te preocupes"], &["me lo puede enviar?"]);
    assert!(c.aviso.as_deref().is_some_and(|a| a.contains("entregas")), "{c:?}");
    assert!(tras(&moto, &["cómo hacemos el pago"]).texto.contains("Efectivo"));
    // Le alcanza y dice que está caro: regatea.
    let c = tras(&["C: tengo 5500", "O: Listo", "C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000"], &["está caro"]);
    assert!(c.texto.contains("El precio es de $5.000") && c.aviso.is_some(), "{c:?}");
}

/// Otras seis charlas (23-dic): el apurado, el que cambia de día y la que vende.
#[test]
fn el_apurado_el_que_cambia_de_dia_y_la_que_vende() {
    let megane = ["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000"];
    let de = |antes: &[&str], t: &str| contesta(&[antes, &[&format!("C: {t}")]].concat());
    assert!(de(&megane, "cuánto me demoro del aeropuerto?").texto.contains("Calle Inventada"));
    // El suyo: cuánto pagan se ve en el patio; cuánto se cobra por venderlo se dice; y trae el carro el lunes.
    let vende = ["C: compran carros?", "O: Sí compramos, a precio comercial según el modelo", "O: Mándame fotos, el año y el kilometraje", "C: es un aveo 2009", "O: Listo, ya lo reviso y te confirmo por aquí"];
    let c = de(&vende, "cuánto pagan?");
    assert!(c.texto.contains("patio") && c.ayuda.is_none(), "{c:?}");
    assert!(de(&vende, "cuánto cobran").texto.contains("ayudo a vender"), "{:?}", de(&vende, "cuánto cobran"));
    let c = de(&vende, "le llevo el lunes");
    assert!(c.cita.is_some() && c.texto.contains("lunes"), "{c:?}");
    // Quedó para un día y agrega otro: valen los dos.
    let hoy = AHORA.div_euclid(86_400);
    let sabado = (hoy + 1..hoy + 8).find(|d| orbita_intenciones::cuando::dia_de_semana(*d) == 5).unwrap();
    let c = contesta_con(&[&megane[..], &["C: voy el sábado", "O: Perfecto, te espero el sábado", "C: o el domingo si no alcanzo"]].concat(), 50, Some((sabado * 86_400 + 22 * 3600, true)), &[]);
    assert!(c.texto.contains("sábado") && c.texto.contains("domingo") && c.cita.is_some() && c.otros.len() == 1, "{c:?}");
}

/// El primero al que se le escribió por una captura contestó al medio minuto (23-dic): el horario de esos días, y un «saludos» que despide.
#[test]
fn el_horario_del_fin_de_semana_y_la_despedida_con_saludos() {
    let mira = ["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "O: ¿Qué día lo viene a ver?"];
    let de = |suyos: &[&str]| contesta(&mira.iter().map(|x| (*x).to_owned()).chain(suyos.iter().map(|t| format!("C: {t}"))).collect::<Vec<_>>().iter().map(String::as_str).collect::<Vec<_>>());
    let c = de(&["qué horario tienen este fin de semana?"]);
    assert!(c.texto.contains("el sábado 26 y el domingo 27") && c.texto.contains("Qué día te espero"), "{c:?}");
    let c = de(&["atienden el domingo?"]);
    assert!(c.texto.contains("Te espero el domingo 27?"), "{c:?}");
    // Un feriado lo decide el dueño: se le pregunta a él, una vez.
    let c = de(&["el viernes atienden?"]);
    assert!(c.pregunta.is_some() && c.aviso.as_deref().is_some_and(|a| a.contains("feriado")), "{c:?}");
    let c = de(&["atienden el 25?"]);
    assert!(c.pregunta.as_ref().is_some_and(|p| p.1 == "Atienden el 25 de diciembre?"), "{c:?}");
    // El día, por su número.
    let c = de(&["voy el 26"]);
    assert!(c.cita.is_some() && c.texto.contains("sábado 26"), "{c:?}");
    let c = de(&["puedo ir el 28 o el 29"]);
    assert!(c.cita.is_some() && c.otros.len() == 1, "{c:?}");
    // A media charla, «saludos» despide.
    let c = de(&["Ok listo", "ya los reviso", "Saludos"]);
    assert!(!c.texto.contains("{saludo}") && !c.texto.contains("buen"), "{c:?}");
    assert!(de(&["Saludos"]).texto.is_empty());
}

/// Las charlas que llegan al cierre (23-dic): quien se decide, quien paga y quien ya vino.
#[test]
fn al_cierre_no_se_le_escapa_nadie() {
    let mira = ["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "O: ¿Lo viene a ver?"];
    let de = |t: &str| contesta(&[&mira[..], &[&format!("C: {t}")]].concat());
    let nivel = |c: &Contestacion| crate::negociar::nivel(c.aviso.as_deref().or(c.ayuda.as_deref()).unwrap_or_default());
    // Se decidió: nunca «súbele un poquito». El dueño se entera enseguida.
    for t in ["me lo llevo", "trato hecho", "listo, lo compro"] {
        let c = de(t);
        assert!(c.texto.contains("Excelente") && !c.texto.contains("Súbele") && nivel(&c) == 3, "{t}: {c:?}");
    }
    let c = de("me lo llevo, mañana lo retiro");
    assert!(c.texto.contains("Excelente") && c.texto.contains("mañana") && c.cita.is_some(), "{c:?}");
    // Un pago o una cuenta los ve siempre el dueño: ni se da una cuenta ni se confirma nada.
    for t in ["a qué cuenta le deposito?", "ya le hice la transferencia", "le mando el comprobante"] {
        let c = de(t);
        assert!(c.texto.contains("confirmo yo mismo") && c.ayuda.is_some() && c.entrega && nivel(&c) == 3, "{t}: {c:?}");
    }
    assert!(de("aceptan cheque?").aviso.as_deref().is_some_and(|a| a.contains("otra forma")));
    // Una parte ahora y otra después: con una reserva se le aparta.
    assert!(de("mitad ahora y mitad en enero?").texto.contains("reserva"));
    // Lo quiere probar, y el día ya dicho no se vuelve a preguntar.
    assert!(de("se puede probar?").texto.contains("lo probamos aquí"));
    let c = de("voy el 27 con mi mecánico");
    assert!(c.cita.is_some() && !c.texto.contains('?'), "{c:?}");
    // Ya vino: qué le pareció. Si su mecánico le halló algo, se conversa en el precio.
    let c = de("ayer fui a ver el megane");
    assert!(c.vino && c.texto.contains("Qué te pareció") && c.adjunto.is_none(), "{c:?}");
    assert!(de("mi mecánico dice que tiene una fuga").texto.contains("conversamos en el precio"));
    let c = de("le doy 4900 y me lo llevo mañana");
    assert!(c.cita.is_some() && !c.texto.contains("Qué día"), "{c:?}");
    // Nadie le contesta: se le contesta.
    let c = de("nadie me contesta");
    assert!(c.texto.contains("aquí estoy") && nivel(&c) == 3, "{c:?}");
    assert!(contesta(&[&mira[..], &["C: buenas tardes", "C: me lo llevo"]].concat()).texto.starts_with("{saludo}"));
    // Lo que cuesta el traspaso no es el precio del carro.
    assert!(!de("el traspaso cuánto es?").texto.contains("5.000"), "{:?}", de("el traspaso cuánto es?"));
}

/// Una visita que se acuerda sin la hora también le avisa al dueño (23-dic): la primera del día no le avisó.
#[test]
fn toda_visita_le_avisa_al_dueno() {
    let mira = ["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "O: ¿Qué día lo viene a ver?"];
    let de = |t: &str| contesta(&[&mira[..], &[&format!("C: {t}")]].concat());
    let nivel = |c: &Contestacion| crate::negociar::nivel(c.aviso.as_deref().unwrap_or_default());
    for t in ["voy mañana", "mañana a las 3 voy", "el sábado o el domingo paso", "4900 y voy mañana", "me lo llevo, voy mañana"] {
        let c = de(t);
        assert!(c.cita.is_some() && c.aviso.as_deref().is_some_and(|a| a.contains("venir") && nivel(&c) >= 2), "{t}: {c:?}");
    }
    // En feriado se le pregunta si atiende.
    assert!(de("voy el jueves").aviso.is_some_and(|a| a.contains("ya se lo confirmé. Es Nochebuena: ¿atiendes ese día?")), "{:?}", de("voy el jueves"));
    // Hoy mismo es urgente.
    let manana_temprano = |t: &str| {
        let (h, v) = (historia(&[&mira[..], &[&format!("C: {t}")]].concat()), patio());
        let a = Ajustes { citas_solas: true, dias: vec![1, 2, 3, 4, 5, 6, 7], desde: 0, hasta: 1440, citas_desde: 510, citas_hasta: 1050, zona: -300, ..Default::default() };
        let reglas: Vec<Regla> = recomendadas().into_iter().zip(1..).map(|(r, id)| Regla { id, ..r }).collect();
        // El 23 de diciembre a las 9 de la mañana.
        contestar(&Situacion { historia: &h, primero: false, abierto: true, ajustes: &a, reglas: &reglas, respuestas: &[], vehiculos: &v, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: 20_810 * 86_400 + 14 * 3600, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: true, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] })
    };
    let c = manana_temprano("hoy en la tarde voy");
    assert!(c.cita.is_some() && nivel(&c) == 3, "{c:?}");
}

/// El 23 de diciembre a las 10 de la mañana, con los días especiales que se le pongan.
fn con_dias(l: &[&str], especiales: Vec<orbita_datos::flujos::Especial>) -> Contestacion {
    let suyas: Vec<(String, String)> = [("direccion", "Estamos en la Calle Inventada.")].iter().map(|(a, b)| ((*a).into(), (*b).into())).collect();
    let respuestas = [Respuesta { id: 1, tema: "horario".into(), texto: "Atiendo todos los días de 8:30 a 17:30".into() }];
    let reglas: Vec<Regla> = recomendadas().into_iter().zip(1..).map(|(r, id)| Regla { id, ..r }).collect();
    let (h, v, ahora) = (historia(l), patio(), 20_810 * 86_400 + 15 * 3600);
    let a = Ajustes { citas_solas: true, dias: vec![1, 2, 3, 4, 5, 6, 7], desde: 0, hasta: 1440, zona: -300, especiales, ..Default::default() };
    let citas = a.en_citas(ahora);
    contestar(&Situacion { historia: &h, primero: false, abierto: true, solo_informa: false, ajustes: &a, reglas: &reglas, respuestas: &respuestas, vehiculos: &v, dichos: &[], turno: 0, casos: &[], citas, ahora, frases: &suyas, ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: true, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] })
}

/// «Hoy no se atiende, hay un programa» (dueño, 23-dic): nadie viene de gana. Se le piden disculpas, se le dice por qué y se le propone
/// otro día, como lo diría él.
#[test]
fn un_dia_que_no_se_atiende_nadie_viene_de_gana() {
use orbita_datos::flujos::Especial;
    let cerrado = || vec![Especial { dia: 20_810, atiende: false, motivo: Some("De último momento se organizó una cena".into()), ..Default::default() }, Especial { dia: 20_811, atiende: true, ..Default::default() }, Especial { dia: 20_812, atiende: true, ..Default::default() }];
    let mira = ["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "O: Venga hoy acá al patio y pregunte por mí"];
    let de = |t: &str| con_dias(&[&mira[..], &[&format!("C: {t}")]].concat(), cerrado());
    for t in ["voy hoy en la tarde", "ya listo, hoy paso", "ya salgo para allá", "ok listo, ahí estaré", "atienden hoy?", "a qué hora atienden?", "hoy a las 3 le caigo"] {
        let c = de(t);
        assert!(c.texto.contains("Mil disculpas") && c.texto.contains("hoy no atendemos") && c.texto.contains("se organizó una cena") && c.texto.contains("mañana o el viernes 25") && c.cita.is_none(), "{t}: {c:?}");
    }
    assert_eq!(crate::negociar::nivel(de("ya salgo para allá").aviso.as_deref().unwrap_or_default()), 3);
    // Ya no se le invita para hoy, y mañana se le espera sin preguntarle al dueño si atiende: ya lo dijo.
    let c = de("en cuánto sería lo último");
    assert!(c.texto.contains("mañana") && !c.texto.contains("Ven hoy"), "{c:?}");
    let c = de("voy mañana");
    assert!(c.cita.is_some() && c.aviso.as_deref().is_some_and(|a| !a.contains("atiendes")), "{c:?}");
    assert!(de("atienden el 25?").texto.contains("atiendo de 8:30 a 17:30"), "{:?}", de("atienden el 25?"));
    // Pide la dirección: puede estar por salir.
    let c = de("me pasa la dirección?");
    // Primero qué día viene, y con eso la ubicación (dueño, 25-dic).
    assert!(c.texto.contains("día") && !c.texto.contains("Ven hoy"), "{c:?}");
    // Sin motivo no queda el hueco.
    let c = con_dias(&[&mira[..], &["C: voy hoy"]].concat(), vec![Especial { dia: 20_810, atiende: false, ..Default::default() }]);
    assert!(c.texto.contains("hoy no atendemos.\n\nTe espero"), "{c:?}");
    // Ese día se cierra antes.
    let antes = || vec![Especial { dia: 20_811, atiende: true, hasta: Some(14 * 60), ..Default::default() }];
    let c = con_dias(&[&mira[..], &["C: voy mañana"]].concat(), antes());
    assert!(c.cita.is_some() && c.texto.contains("de 8:30 a 14:00"), "{c:?}");
    let c = con_dias(&[&mira[..], &["C: voy mañana a las 4"]].concat(), antes());
    assert!(c.cita.is_none() && c.texto.contains("13:30"), "{c:?}");
}

/// «Esos por el momento no; una camioneta es lo que busco, barata pero que ande» (un cliente real, 23-dic): se quedó con el «no» y lo despidió.
#[test]
fn si_dice_que_busca_otra_cosa_no_se_le_despide() {
    let vino = ["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "O: Un gusto saludarle hoy en el patio", "O: ¿Qué le parecieron los carritos que vio?"];
    for t in ["Hola buenas\nEsos por el momento no\nUna camioneta es lo que busco\nbaratita pero que ande", "por ahora no me convencen, una camioneta necesito"] {
        let c = contesta(&[&vino[..], &[&format!("C: {t}")]].concat());
        assert!(!c.texto.contains("cuando puedas") && !c.texto.contains("no hay problema") && (c.texto.contains("camioneta") || c.adjunto.is_some()), "{t}: {c:?}");
    }
    // Quien solo dice que por ahora no, queda tranquilo.
    let c = contesta(&[&vino[..], &["C: por el momento no gracias"]].concat());
    assert!(c.adjunto.is_none() && c.texto.matches('?').count() == 0, "{c:?}");
}

/// «Sabe que mi estimado, mil disculpas, el vehículo lo acaban de negociar» (dueño, 23-dic): se vendió mientras hablaban. Pida lo que pida de ese
/// carro, primero se le dice, y se le muestran parecidos. «Se vendió», solo si el dueño lo marcó en ese carro.
#[test]
fn si_se_vende_mientras_hablan_se_le_dice_y_se_le_muestran_parecidos() {
    let mira = ["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "O: Está disponible mi estimado, qué día lo viene a ver?"];
    let (vendido, reservado) = (patio_sin(5, "vendido", Some(true), 30), patio_sin(5, "vendido", None, 30));
    for t in ["en cuánto sería lo último", "voy mañana", "sí, me interesa", "me manda más fotos", "ya salgo para allá", "listo, mañana le caigo", "dónde están?", "cómo está de papeles?", "tengo 4500 le sirve?", "me lo llevo"] {
        let dijo = format!("C: {t}");
        let l = [&mira[..], &[&dijo]].concat();
        let c = contesta_en(&l, 50, None, &[], &vendido, &[]);
        dice(&c, &["Sabe que mi estimado, mil disculpas, el Renault Megane 2005 lo acaban de negociar, ya se vendió.", "parecido"], &[]);
        assert!(c.cita.is_none() && matches!(&c.adjunto, Some(Adjunto::Opciones(v)) if !v.is_empty() && !v.contains(&5)), "{t}: {c:?}");
        dice(&contesta_en(&l, 50, None, &[], &reservado, &[]), &["mil disculpas, el Renault Megane 2005 lo acaban de reservar."], &["vendi"]);
    }
    let de = |t: &str, v: &[Vehiculo]| contesta_en(&[&mira[..], &[&format!("C: {t}")]].concat(), 50, None, &[], v, &[]);
    // Si ya venía en camino, el dueño se entera enseguida.
    assert_eq!(crate::negociar::nivel(de("ya salgo para allá", &vendido).aviso.as_deref().unwrap_or_default()), 3);
    // Una vez dicho, no se repite; las gracias no lo necesitan; y si pregunta por otro, se le contesta de ese.
    let ya = contesta_en(&["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: voy mañana", "O: Mil disculpas, el Renault Megane 2005 lo acaban de reservar.", "O: Tengo estos parecidos:", "C: ah ya, dónde están ubicados?"], 50, None, &[], &patio_sin(5, "vendido", None, 90), &[]);
    assert!(!ya.texto.contains("acaban de"), "{ya:?}");
    for t in ["gracias", "y el berlina 206?"] {
        assert!(!de(t, &vendido).texto.contains("acaban de"), "{t}: {:?}", de(t, &vendido));
    }
    // Quien pregunta por él cuando ya no estaba: «reservado», o que se vendió si está marcado.
    let nuevo = |v: &[Vehiculo]| contesta_en(&["C: buenas, tiene el megane?"], 50, None, &[], v, &[]).texto;
    assert!(nuevo(&vendido).contains("Ese ya se vendió, pero tengo") && nuevo(&reservado).contains("Ese ya está reservado"), "{} / {}", nuevo(&vendido), nuevo(&reservado));
    // Preguntó por él y se le contestó con fotos, sin nombrarlo: también se hablaba de ese (examen del 23-dic). Días después, ya no «acaban de».
    for (v, es) in [(&vendido, "lo acaban de negociar, ya se vendió"), (&patio_sin(5, "vendido", Some(true), 40 * 86_400), "el Renault Megane 2005 ya se vendió."), (&patio_sin(5, "vendido", None, 40 * 86_400), "el Renault Megane 2005 ya está reservado.")] {
        let ultimo = if es.contains("acaban") { AHORA } else { 0 };
        let mut h = historia(&["C: sigue disponible el megane?", "O: Claro que sí", "F:", "C: me manda fotos?"]);
        h[1].propio = true;
        h.iter_mut().filter(|_| ultimo == 0).for_each(|l| l.fecha = 0);
        let c = salio_de(&h, v);
        assert!(trato::usted(&c.texto).contains(es) && c.texto.contains("parecido"), "{es}: {c:?}");
    }
    // «Tengo un Megane» habla del suyo.
    assert!(!contesta_en(&["C: tengo un megane para vender", "O: Mándame unas fotos y te digo", "C: cuánto me daría?"], 50, None, &[], &vendido, &[]).texto.contains("acaban de"));
    // Puede ser quien lo reservó: decirle que lo acaban de reservar sería un disparate.
    let c = contesta_en(&["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: ya le hice la transferencia de la reserva", "O: Listo mi estimado, queda separado", "C: a qué hora lo retiro?"], 50, None, &[], &patio_sin(5, "reservado", None, 30), &[]);
    assert!(c.texto.is_empty() && c.ayuda.as_deref().is_some_and(|a| a.contains("quien lo reservó")), "{c:?}");
}

/// Un cliente recordó una falla que el dueño le había contado en persona y se le volvió a mandar la ficha (23-dic). Se le da la razón, se le
/// pregunta al dueño, y desde ahí se le dice a todo el que pregunte cómo está ese carro.
#[test]
fn lo_que_el_dueno_conto_de_un_carro_no_se_tapa() {
    let mira = ["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000"];
    let l = [&mira[..], &["C: pero usted me dijo que tenía una fuga de aceite"]].concat();
    let c = contesta(&l);
    dice(&c, &["Tiene razón", "se lo confirmo bien y le aviso"], &["$5.000"]);
    assert!(c.adjunto.is_none() && c.pregunta.as_ref().is_some_and(|p| p.0 == Some(5)) && c.aviso.is_some(), "{c:?}");
    let c = contesta(&[&l[..], &["O: Tienes razón, disculpa. Eso te lo confirmo bien y te aviso.", "C: cómo está el motor?"]].concat());
    assert!(!c.texto.contains("mecánico") && c.pregunta.is_some(), "{c:?}");
    let sabe = [Saber { id: 1, vehiculo: Some(5), pregunta: "usted me dijo que tenía una fuga de aceite".into(), respuesta: "Sí, toca cambiarle un empaque, por eso está en ese precio".into(), ..Default::default() }];
    for t in ["cómo está de motor?", "tiene alguna falla?", "en qué estado está?"] {
        dice(&contesta_en(&[&mira[..], &[&format!("C: {t}")]].concat(), 50, None, &[], &patio(), &sabe), &["toca cambiarle un empaque", "con su mecánico"], &[]);
    }
    // De otro carro no se dice nada de eso.
    assert!(!contesta_en(&["C: el sail", "O: Chevrolet Sail 1.4 4P AC 2015 · $8.100", "C: cómo está de motor?"], 50, None, &[], &patio(), &sabe).texto.contains("empaque"));
}

/// «Eso se lo confirmo bien y le aviso» … «ok»: solo dice que lo leyó. Se le había preguntado antes qué día venía, y se le propusieron días (23-dic).
#[test]
fn un_ok_a_le_aviso_no_contesta_nada() {
    let l = ["C: cómo está el motor del megane?", "O: Venga a revisarlo con calma, traiga a su mecánico", "O: Qué día le queda bien?", "O: Disculpe mi estimado, eso se lo confirmo bien y le aviso"];
    for t in ["ok", "ya listo", "bueno gracias"] {
        let c = contesta(&[&l[..], &[&format!("C: {t}")]].concat());
        assert!(c.texto.is_empty() && c.omitida.is_some() && c.ayuda.is_none(), "{t}: {c:?}");
    }
    // Si dice algo más, se le contesta.
    assert!(contesta(&[&l[..], &["C: ok, voy mañana"]].concat()).cita.is_some());
    // «Ok» a la pregunta de verdad sigue siendo un sí.
    assert!(!contesta(&[&l[..3], &["C: ok"]].concat()).texto.is_empty());
}

/// Como se habla aquí (ensayo del 23-dic): «cruce» es dar el suyo, «tímbreme» es que lo llamen, «chiro» es sin dinero.
#[test]
fn entiende_como_se_habla_aqui() {
    let mira = ["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "O: Es negociable, qué le parece?"];
    let de = |t: &str| contesta(&[&mira[..], &[&format!("C: {t}")]].concat());
    for t in ["hacen cruce?", "le cruzo con mi moto", "acepta cruces?"] {
        let c = de(t);
        assert!(c.texto.contains("parte de pago") || c.texto.contains("recib") || c.texto.contains("fotos"), "{t}: {c:?}");
        assert!(!c.texto.contains("Cruze"), "{t}: {c:?}");
    }
    for t in ["hágame una atención pues", "y la yapa?", "bájele algo pues"] {
        assert!(de(t).texto.contains("viéndolo") || de(t).texto.contains("manito"), "{t}: {:?}", de(t));
    }
    assert!(de("me fía?").texto.contains("contado"), "{:?}", de("me fía?"));
    for t in ["es bueno para carretera?", "qué tal sube?"] {
        assert!(de(t).texto.contains("mecánico") || de(t).texto.contains("probamos"), "{t}: {:?}", de(t));
    }
    assert!(de("cuándo puedo caer?").texto.contains('?') && de("cuándo puedo caer?").ayuda.is_none(), "{:?}", de("cuándo puedo caer?"));
    for t in ["tímbreme", "me puede timbrar?"] {
        let c = de(t);
        assert!(c.texto.contains("te llamo") && crate::negociar::nivel(c.aviso.as_deref().unwrap_or_default()) == 3, "{t}: {c:?}");
    }
    let c = de("ahorita ando chiro");
    assert!(c.adjunto.is_none() && c.calma, "{c:?}");
    for t in ["ya mismo le caigo", "ahorita salgo"] {
        assert!(de(t).aviso.is_some() || de(t).ayuda.is_some(), "{t}: {:?}", de(t));
    }
    assert!(!ya_viene(&normalizar("ahorita voy a ver las fotos")));
    // Dijo que entendió: no pide nada.
    for t in ["ya le caché", "copiado", "anotado mi pana"] {
        assert!(de(t).texto.is_empty() && de(t).ayuda.is_none(), "{t}: {:?}", de(t));
    }
    // «Algo de 2000» es dinero; «algo del 2000», el año.
    assert!(matches!(contesta(&["C: tiene algo de 2000?"]).adjunto, Some(Adjunto::Opciones(v)) if v == [6]));
}

/// La tarde del 23-dic, con otras palabras: ofrece la placa de lo suyo, y quiere que se lo lleven a su casa.
#[test]
fn ofrece_la_placa_de_lo_suyo_y_pide_que_se_lo_lleven() {
    let c = contesta(&["C: quiero vender mi carro", "O: Mándame fotos, el año y el kilometraje", "C: más tarde le envío las fotos y el número de placa para que lo revise"]);
    assert!(!c.ayuda.as_deref().unwrap_or_default().contains("placa de un vehículo"), "{c:?}");
    let c = contesta(&["C: el megane me lo pueden traer hasta mi casa?"]);
    assert!(c.aviso.as_deref() == Some("Pregunta si pueden ir hasta donde está") && c.pregunta.is_some(), "{c:?}");
}

/// Vende el suyo, y en el patio hay otro de esa marca (23-dic): al reenviar lo que se le escribió se le ofreció el nuestro, y al pedir que se le
/// revise la deuda del suyo se le dio la del nuestro.
#[test]
fn quien_vende_el_suyo_no_recibe_el_nuestro_de_la_misma_marca() {
    let antes = ["C: me interesa vender mi peugeot", "O: Ya vimos las fotos de su Peugeot, le podemos dar hasta $4.000 según cómo se encuentre", "O: Para cerrar el valor tiene que acercarse al patio con el vehículo"];
    let con = |mas: &[&str]| {
        let l: Vec<String> = antes.iter().chain(mas).map(|x| (*x).to_owned()).collect();
        contesta(&l.iter().map(String::as_str).collect::<Vec<_>>())
    };
    let nuestro = |c: &Contestacion| c.adjunto.is_some() || ["4.600", "206", "$90", "presupuest"].iter().any(|x| c.texto.contains(x));
    let c = con(&["C: Ya vimos las fotos de su Peugeot, le podemos dar hasta $4.000 según cómo se encuentre", "C: Para cerrar el valor tiene que acercarse al patio con el vehículo"]);
    assert!(c.omitida.is_some() && c.ayuda.is_none(), "reenviar lo nuestro no es pedir nada: {c:?}");
    for t in ["C: me puede revisar cuánto debe de matrícula?", "C: por eso le mando los datos de lo que adeuda"] {
        let c = con(&[t]);
        assert!(!nuestro(&c) && c.texto.contains("confirmo cuánto debe") && c.aviso.is_some(), "{t}: {c:?}");
    }
    let c = con(&["C: por menos no la suelto, ya le digo que tiene matrícula y todo"]);
    assert!(!c.texto.contains("cuánto debe"), "la nombra, no pregunta: {c:?}");
    let c = con(&["C: es el peugeot verde el que quiero vender"]);
    assert!(!nuestro(&c), "{c:?}");
    // A quien mira uno nuestro sí se le dice lo que debe ese.
    assert!(contesta(&["C: me interesa el corsa azul", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.100", "C: cuánto debe de matrícula?"]).texto.contains("$90"));
}

/// Un audio en que «Vitara» se oyó mal, de alguien que vive lejos y viene en enero (23-dic).
#[test]
fn a_quien_vive_lejos_no_se_le_dice_ven_manana_y_se_le_muestra_lo_que_pide() {
    let mut v = patio();
    v[7].rasgos = Some("4x4".into());
    v.push(Vehiculo { id: 21, nombre: "Lada Niva".into(), anio: Some(2001), precio: Some(3300), estado: "disponible".into(), fotos: vec!["/f".into()], rasgos: Some("3 puertas · 4x4".into()), ..Default::default() });
    let c = |l: &[&str]| contesta_en(l, 0, None, &[], &v, &[]);
    let van = |c: &Contestacion| if let Some(Adjunto::Opciones(v)) = &c.adjunto { v.clone() } else { vec![] };
    // «Un 4x4»: todos los que lo son, también el que no lo lleva en el nombre.
    for t in ["C: busco un 4x4", "C: quiero un carrito, si hay un cuatro por cuatro mejor"] {
        let c = c(&[t]);
        assert!(van(&c).contains(&8) && van(&c).contains(&21) && van(&c).len() == 2, "{t}: {c:?}");
    }
    let lejos = ["C: vivo en Esmeraldas, me queda lejos. Quiero un carrito, si hay un cuatro por cuatro mejor", "O: ¿De cuál te paso los datos?", "C: tendría que ser en enero, ahorita imposible. Pero mándame la foto, el que quieras"];
    assert!(van(&c(&lejos)).contains(&21), "{:?}", c(&lejos));
    // «El Captiva», en un audio, sale «el cautiva»: y le contesta lo que pregunta de ese.
    v.push(Vehiculo { id: 22, nombre: "Chevrolet Captiva Sport 3.6L".into(), anio: Some(2011), precio: Some(7600), color: Some("Blanco".into()), estado: "disponible".into(), fotos: vec!["/f".into()], rasgos: Some("5 puertas · 4x4".into()), ..Default::default() });
    let d = contesta_en(&["C: el cautiva me gusta, el blanco. ese es 4x4?"], 0, None, &[], &v, &[]);
    assert!(d.texto.contains("4x4") && !d.texto.contains("confirmo"), "{d:?}");
    v.pop();
    let c = |l: &[&str]| contesta_en(l, 0, None, &[], &v, &[]);
    // Mal oído, sigue siendo un modelo: no hay, y se le muestran los que se parecen.
    for t in ["C: albitara, el de tres puertas", "C: quiero un guitarra de tres puertas", "C: un vitara de tres puertas"] {
        let c = c(&[t]);
        assert!(!c.texto.is_empty() && !c.texto.contains("mañana"), "{t}: {c:?}");
    }
}

/// «¿Qué motor tiene?» se contestaba con «venga a revisarlo», y «¿es 4x4?» con la lista de otros (23-dic).
#[test]
fn que_motor_cuantas_puertas_y_si_es_4x4_se_contestan_con_el_dato() {
    let mut v = patio();
    v[5].rasgos = Some("motor 1.3 · 3 puertas".into());
    v[7].rasgos = Some("motor 4.3 · Camioneta".into());
    let c = |t: &str| contesta_en(&[&format!("C: {t}")], 0, None, &[], &v, &[]).texto;
    for (t, dice) in [("el mille qué motor tiene?", "motor 1.3"), ("de qué motor es el mille?", "motor 1.3"), ("cuántas puertas tiene el mille?", "de 3 puertas"), ("la cheyenne es 4x4?", "4x4"), ("la cheyenne tiene doble tracción?", "4x4"), ("el corsa qué motor es?", "motor 1.4")] {
        assert!(c(t).contains(dice), "{t}: {}", c(t));
    }
    // Lo que no consta se le pregunta al dueño; cómo está el motor es otra cosa.
    assert!(!c("el mille es 4x4?").contains("4x4"), "{}", c("el mille es 4x4?"));
    assert!(!c("cómo está el motor del mille?").contains("1.3"), "{}", c("cómo está el motor del mille?"));
}

/// Vive en la costa y solo le sirve con aire (23-dic): se le mandaron las fotos de todos y después un jeep que no lo trae.
#[test]
fn los_que_tengan_aire_son_solo_esos() {
    for t in ["páseme los que vengan con aire acondicionado, por favor", "cuáles tienen aire acondicionado?", "busco uno con aire"] {
        let c = contesta(&["C: hola, qué carritos tiene?", "O: Estos son todos los carritos que tengo, con su precio:", &format!("C: {t}")]);
        let van = match &c.adjunto {
            Some(Adjunto::Opciones(v)) => v.clone(),
            _ => vec![],
        };
        assert!(!van.is_empty() && van.iter().all(|id| [1, 2, 7].contains(id)), "{t}: {c:?}");
    }
    // Del que está viendo se contesta lo que dice el catálogo.
    let c = contesta(&["C: el corsa azul", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.100", "C: tiene aire acondicionado?"]);
    assert!(c.texto.contains("aire"), "{c:?}");
}

/// «A/C» en el nombre dice que lo trae, no que enfríe. El dueño contó cómo está: un cliente iba a viajar medio día por uno (24-dic).
#[test]
fn del_aire_se_dice_como_esta_y_no_solo_que_lo_trae() {
    let v = patio();
    let sabe = |id: i64, r: &str| Saber { id, vehiculo: Some(id), pregunta: "tiene aire acondicionado? el compresor está bueno o dañado?".into(), respuesta: r.into(), ..Default::default() };
    let recarga = "Sí tiene aire acondicionado, solo hay que recargarle el gas";
    let iguales = [sabe(1, recarga), sabe(2, recarga)];
    let distintos = [sabe(1, "Sí tiene aire acondicionado y enfría bien"), sabe(2, "Sí tiene aire acondicionado, toca cambiarle la banda")];
    let c = |t: &str, s: &[Saber]| contesta_en(&["C: me gusta el corsa", "O: Tengo estos dos:", &format!("C: {t}")], 0, None, &[], &v, s).texto;
    for t in ["los corsa tienen aire acondicionado?", "el compresor del aire de los corsa está bueno o dañado?", "al corsa le funciona el aire?"] {
        assert!(c(t, &iguales).contains("Los dos tienen aire acondicionado, solo hay que recargarle el gas"), "{t}: {}", c(t, &iguales));
    }
    // El color o el precio dicen cuál de los dos.
    for (t, dice, no) in [("el corsa azul tiene aire?", "enfría bien", "banda"), ("el corsa gris, su compresor está bueno?", "banda", "enfría"), ("tiene aire el corsa gris?", "banda", "enfría"), ("el corsa de 4300 tiene aire?", "banda", "enfría")] {
        let r = c(t, &distintos);
        assert!(r.contains(dice) && !r.contains(no), "{t}: {r}");
    }
    let r = c("los corsa tienen aire?", &distintos);
    assert!(r.contains("El de $4.100:") && r.contains("enfría bien") && r.contains("El de $4.300:") && r.contains("banda"), "{r}");
    // Si no ha contado nada, lo que dice el catálogo.
    assert!(c("el corsa azul tiene aire?", &[]).contains("Sí tiene aire acondicionado"), "{}", c("el corsa azul tiene aire?", &[]));
}

/// Por una moto reservada: «esa», y se le enseña la otra aunque cueste distinto, no el catálogo, que es de carros (24-dic).
#[test]
fn por_una_moto_reservada_se_ofrece_la_otra() {
    let mut v = patio();
    let moto = |id, nombre: &str, precio, estado: &str| Vehiculo { id, nombre: nombre.into(), anio: Some(2020), precio: Some(precio), moto: true, estado: estado.into(), fotos: vec!["/f".into()], ..Default::default() };
    v.push(moto(30, "Marca Zumbido 250", 1200, "reservado"));
    v.push(moto(31, "Marca Trueno 150", 2400, "disponible"));
    let c = contesta_en(&["C: la zumbido sigue disponible?"], 0, None, &[], &v, &[]);
    assert!(c.texto.contains("Esa ya está reservada, pero tengo esta otra moto:") && c.texto.contains("Trueno") && c.adjunto == Some(Adjunto::Opciones(vec![31])), "{c:?}");
    v.pop();
    let c = contesta_en(&["C: la zumbido sigue disponible?"], 0, None, &[], &v, &[]);
    assert!(c.texto.contains("Esa ya está reservada y por ahora no me quedan otras motos") && c.adjunto.is_none(), "{c:?}");
}

/// Solo la historia: para lo que no mira nada más.
fn situacion_minima(h: &[Linea]) -> Situacion<'_> {
    static A: LazyLock<Ajustes> = LazyLock::new(Ajustes::default);
    Situacion { historia: h, primero: false, abierto: true, ajustes: &A, reglas: &[], respuestas: &[], vehiculos: &[], dichos: &[], turno: 0, casos: &[], citas: false, solo_informa: false, ahora: AHORA, frases: &[], ganchos: &SIN_GANCHOS, interes: 0, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] }
}

/// Ya se le había bajado el precio a mano, y «unos $200 menos» sonaba a otros $200 (un cliente que iba a viajar, 24-dic).
#[test]
fn si_ya_se_le_bajo_el_precio_no_le_ofrece_la_misma_rebaja() {
    let c = |l: &[&str]| contesta_con(l, 60, None, &[("rebaja_hasta", "200")]);
    let pie = "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.100";
    // Sin mínimo anotado no se le baja nada: el final se habla en el patio (dueño, 25-dic).
    let r = c(&["C: el corsa azul", pie, "C: me hace un descuento?", "O: El precio lo conversamos viéndolo", "C: cuánto sería lo último?"]);
    assert!(r.texto.contains("precio final se habla en el patio") && !r.texto.contains("$200"), "{r:?}");
    for bajo in ["Si te lo llevas ese rato, el Corsa azul te lo dejo en $3.900", "Ya te bajé $200 en ese Corsa", "En el patio te ayudo con unos $200 menos"] {
        let r = c(&["C: el corsa azul", pie, "C: me hace un descuento?", &format!("O: {bajo}"), "C: deme el último precio, por favor"]);
        assert!(!r.texto.contains("$200") && r.texto.contains("precio final se habla en el patio") && r.aviso.is_some(), "{bajo}: {r:?}");
        // Pone una cifra más baja: que se suba un poquito. Con lo que ya se le dejó, se cierra.
        let r = c(&["C: el corsa azul", pie, "C: me hace un descuento?", &format!("O: {bajo}"), "C: le doy 3400"]);
        assert!(r.texto.contains("un poquito baja") && r.texto.contains("un poquito más") && r.texto.contains("valor final acá en el patio"), "{bajo}: {r:?}");
    }
    let r = c(&["C: el corsa azul", pie, "C: me hace un descuento?", "O: Si te lo llevas ese rato, el Corsa azul te lo dejo en $3.900", "C: le doy 3900"]);
    assert!(!r.texto.contains("un poquito baja") && r.texto.contains("lo cerramos"), "{r:?}");
    // Lo que se le bajó fue otro: de este todavía no.
    let r = c(&["C: el megane", "O: El Megane te lo dejo en $4.800", "C: me hace un descuento por el corsa azul?", "O: El precio lo conversamos viéndolo", "C: cuánto sería lo último por el corsa azul?"]);
    assert!(r.texto.contains("precio final se habla en el patio"), "{r:?}");
}

/// El punto de un negocio inventado, en el norte de Quito, y cómo se llega desde cada terminal.
const EN_QUITO: [(&str, &str); 3] = [("mapa", "-0.18, -78.48"), ("rebaja_hasta", "200"), ("como_llegar", "Quitumbe: coges el metro hasta la última parada\nCarcelén: coges un taxi")];

/// «Ya voy a» y «Ver», en dos mensajes, era «ya voy a ver»: se leyó «ya voy» y se le preguntó «¿vienes hoy o te queda mejor mañana?» a quien ya había
/// dicho el día y estaba trabajando (24-dic).
#[test]
fn una_frase_partida_en_dos_se_lee_de_corrido_y_no_se_pregunta_el_dia_que_ya_dijo() {
    let cita = Some((AHORA + 86_400, true));
    let antes = ["C: vivo en Chone, podría ir mañana", "O: Perfecto, te espero mañana. Atiendo de 8:30 a 17:30", "C: mándeme lo que tiene", "O: Ahí va el catálogo de hoy, con todos los precios"];
    let c = |l: &[&str], ganas: i32| contesta_con(&antes.iter().chain(l).copied().collect::<Vec<_>>(), ganas, cita, &EN_QUITO);
    for l in [&["C: Ya voy a", "C: Ver"][..], &["C: ya voy a ver"], &["C: Ya voy a", "C: Ver", "C: ahorita estoy en el trabajo"], &["C: déjeme ver y le aviso"]] {
        for ganas in [30, 90] {
            let r = c(l, ganas);
            assert!(!r.texto.contains("ué día") && !r.texto.contains("hoy") && !r.texto.contains("mejor mañana") && !r.texto.contains("Cualquier duda") && r.ayuda.is_none(), "{l:?}: {r:?}");
        }
    }
    // Con el día puesto, ni «qué día» ni «hoy o mañana», lo diga como lo diga.
    for t in ["sí voy a ir", "ahí nos vemos", "claro que voy", "me interesa bastante"] {
        for ganas in [30, 90] {
            let r = c(&[&format!("C: {t}")], ganas);
            assert!(!r.texto.contains("día") && !r.texto.contains("hoy o") && !r.texto.contains("mejor mañana"), "{t}: {r:?}");
        }
    }
    // Si ya no puede, sí se conversa el día.
    let r = c(&["C: mañana no voy a poder"], 60);
    assert!(r.texto.contains("día"), "{r:?}");
    let h = |l: &[&str]| { let mut h = historia(l); (hilo::de_corrido(&mut h), h.len()) };
    assert_eq!(h(&["C: quiero el", "C: corsa azul"]).1, 1);
    assert_eq!(h(&["C: qué precio tiene", "C: me gusta"]).1, 2, "dos ideas siguen siendo dos");
}

/// «Ya voy»: puede llegar incluso antes de lo acordado. «Dale, dime a qué hora estarías aquí para estar al pendiente», y nada más (dueño, 24-dic).
#[test]
fn a_quien_dice_ya_voy_solo_se_le_pregunta_a_que_hora_llega() {
    let h = historia(&["O: Estamos en la Calle Inventada y Otra Calle", "C: ya voy"]);
    let reglas: Vec<Regla> = recomendadas().into_iter().zip(1..).map(|(r, id)| Regla { id, ..r }).collect();
    let a = Ajustes { citas_solas: true, dias: vec![1, 2, 3, 4, 5, 6, 7], desde: 0, hasta: 1440, citas_desde: 510, citas_hasta: 1290, zona: -300, ..Default::default() };
    let s = Situacion { historia: &h, primero: false, abierto: true, ajustes: &a, reglas: &reglas, respuestas: &[], vehiculos: &patio(), dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: AHORA, frases: &[("direccion".into(), "Estamos en la Calle Inventada y Otra Calle.".into())], ganchos: &SIN_GANCHOS, interes: 60, cita: None, catalogo_dado: true, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] };
    let c = contestar(&s);
    assert!(c.texto.contains("dime a qué hora estarías aquí para estar al pendiente") && !c.texto.contains("hoy o"), "{c:?}");
    let h = historia(&["O: Estamos en la Calle Inventada y Otra Calle", "C: ya voy, en 20 minutos llego"]);
    let c = contestar(&Situacion { historia: &h, ..s });
    assert!(c.texto.contains("aquí te espero") && !c.texto.contains("a qué hora"), "{c:?}");
}

/// Vivía a siete horas, ya se le había bajado el precio y pidió «el último precio» antes de viajar: «en el patio te ayudo» no le servía. El dueño lo cerró así:
/// «cuéntame por cuál estás más animado, a ver si de pronto te solicito un descuento, para ver si hacemos negocio hoy mismo» (24-dic).
#[test]
fn con_quien_vive_lejos_se_cierra_por_chat() {
    let c = |l: &[&str]| contesta_con(l, 70, None, &EN_QUITO);
    let base = ["C: el corsa azul y el megane me gustan", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.100", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: Pasa que vivo en manabi", "O: No hay ningún problema, en bus son unas 7 horas"];
    let con = |l: &[&str]| c(&base.iter().chain(l).copied().collect::<Vec<_>>());
    let r = con(&["C: hágame un descuento, yo voy ya con el último precio"]);
    assert!(r.texto.contains("descuent") && r.texto.contains("hacemos negocio hoy mismo") && !r.texto.contains("patio") && !r.texto.contains('$') && r.ayuda.is_none(), "{r:?}");
    // Dice cuál: el valor final lo pone el dueño, y al cliente se le dice que ya se lo está viendo.
    for pregunta in ["O: Cuéntame por cuál te animas más, a ver si de pronto te solicito un descuento y hacemos negocio hoy mismo", "O: Que tal amigo cuéntame por cual estás más animado a ver si de pronto te solicito un descuento"] {
        for t in ["el corsa azul", "por el azul me animo", "el megane mejor"] {
            let r = con(&["C: hágame un descuento", pregunta, &format!("C: {t}")]);
            assert!(r.texto.contains("te confirmo por aquí") && r.ayuda.as_deref().is_some_and(|a| a.contains("valor final por") && a.contains("dile en cuánto")), "{t}: {r:?}");
            assert!(!r.texto.contains('$'), "{t}: {r:?}");
        }
    }
    // Quien vive en la ciudad sigue como siempre: el valor final, en el patio.
    let r = c(&["C: el corsa azul", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.100", "C: vivo en Tumbaco", "O: Qué bueno", "C: hágame un descuento"]);
    assert!(r.texto.contains("viéndolo") && !r.texto.contains("solicit"), "{r:?}");
}

/// «Pasa que vivo en Manabí»: que no hay problema, cuánto tarda el bus y que está cerquita. Kilómetros, nunca (dueño, 24-dic).
#[test]
fn a_quien_vive_en_otra_ciudad_se_le_da_confianza_y_se_le_dice_como_llegar() {
    let entrega = [Saber { id: 1, vehiculo: None, pregunta: "hacen envíos o entregas a otra ciudad?".into(), respuesta: "Sí hacemos entregas, coordinando un día antes".into(), ..Default::default() }];
    let c = |l: &[&str], s: &[Saber]| contesta_en(l, 40, None, &EN_QUITO, &patio(), s);
    let r = c(&["O: Cuándo podrías venir?", "C: Pasa que vivo en manabi"], &[]);
    assert!(r.texto.contains("en bus son 7 horas") && r.texto.contains("Quitumbe") && r.texto.contains("Quito"), "{r:?}");
    assert!(!r.texto.to_lowercase().contains("kil") && !r.texto.contains(" km"), "{r:?}");
    let r = c(&["O: Cuándo podrías venir?", "C: soy de Loja"], &entrega);
    assert!(r.texto.contains("te lo llevamos hasta allá"), "{r:?}");
    // Dentro de la ciudad no se le habla de buses.
    let r = c(&["O: Cuándo podrías venir?", "C: vivo en Tumbaco"], &[]);
    assert!(!r.texto.contains("bus"), "{r:?}");
    for (t, dice) in [("ya estoy en quitumbe, cómo llego?", "desde Quitumbe coges el metro"), ("llego al terminal de carcelén", "desde Carcelén coges un taxi"), ("y qué bus cojo para ir?", "terminal Quitumbe"), ("a qué terminal llego?", "terminal Quitumbe")] {
        let r = c(&["C: vivo en Chone", "O: No hay ningún problema", &format!("C: {t}")], &[]);
        assert!(r.texto.contains(dice), "{t}: {r:?}");
    }
    // Pone el día: que avise al llegar, en lugar de solo «pregunta por mí».
    let r = c(&["C: vivo en Chone", "O: Qué día podrías venir?", "C: el sábado"], &[]);
    assert!(r.cita.is_some() && r.texto.contains("Cuando llegues a Quito me avisas"), "{r:?}");
    // «Ven mañana» no se le dice a quien tiene que viajar.
    for t in ["qué precio tiene el corsa azul?", "me interesa el megane", "qué carros económicos tiene?"] {
        let r = c(&["C: vivo en Chone", "O: No hay ningún problema", &format!("C: {t}")], &[]);
        assert!(!r.texto.contains("mañana") && !r.texto.contains("hoy o"), "{t}: {r:?}");
    }
}

/// Ya se le habían mandado las fotos de todos; al otro día pidió un solo carro, y Órbita le volvió a mandar las 28 (24-dic). El catálogo completo se manda una
/// vez; después, solo los que llegan, y todo de nuevo únicamente si lo pide.
#[test]
fn el_catalogo_completo_se_manda_una_sola_vez() {
    let c = |l: &[&str], visto: Option<&[i64]>| contesta_visto(l, 40, None, &[], &patio(), &[], visto);
    let todo = |c: &Contestacion| matches!(c.adjunto, Some(Adjunto::Catalogo | Adjunto::Todas));
    let antes = ["C: hola", "O: Estos son todos los carritos que tengo, con su precio:"];
    let con = |t: &str, visto: Option<&[i64]>| c(&[antes[0], antes[1], &format!("C: {t}")], visto);
    // Lo pide: van todos otra vez.
    for t in ["páseme el catálogo otra vez", "qué carros tiene?", "mándeme fotos de todos los carros"] {
        assert!(todo(&con(t, Some(&[]))), "{t}: {:?}", con(t, Some(&[])));
    }
    // No lo pide: no se le repite.
    for t in ["busco un carro", "quiero un carrito", "me interesa", "tiene algún Lamborghini?"] {
        let r = con(t, Some(&[]));
        assert!(!todo(&r), "{t}: {r:?}");
    }
    // Llegaron dos después: solo esos.
    let r = con("busco un carro", Some(&[3, 7]));
    assert!(!todo(&r), "{r:?}");
    if let Some(Adjunto::Opciones(v)) = &r.adjunto {
        assert_eq!(v, &[3, 7], "{r:?}");
    }
    // Ya escogió uno: ni el catálogo ni los nuevos. Se cierra con ese, lo haya visto todo o no.
    for visto in [Some(&[][..]), Some(&[3, 7][..]), None] {
        for t in ["sí me interesa ese", "me interesa", "me gusta bastante"] {
            let r = c(&[antes[0], "O: Hola, en qué te ayudo?", "C: el corsa azul", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.100", &format!("C: {t}")], visto);
            assert!(!todo(&r) && r.adjunto != Some(Adjunto::Opciones(vec![3, 7])), "{t}, {visto:?}: {r:?}");
        }
    }
}

/// «Mándame todo», «el catálogo otra vez», «qué más tienes»: ahí sí van todos de nuevo.
#[test]
fn si_pide_todo_se_le_manda_otra_vez() {
    for t in ["no alcance a verlos se me borro todos los chats", "se me reinició el whatsapp, puede enviarme nuevamente", "mándame todo", "mándame todos los carros", "el catálogo otra vez por favor", "qué más tienes?", "páseme el catálogo", "tiene más carros?"] {
        let c = contesta_visto(&["C: hola", "O: Estos son todos los carritos que tengo, con su precio:", "C: ok gracias", "O: Con gusto", &format!("C: {t}")], 40, None, &[], &patio(), &[], Some(&[]));
        assert!(matches!(c.adjunto, Some(Adjunto::Catalogo | Adjunto::Todas)), "{t}: {c:?}");
    }
}

/// Con las palabras del dueño: «no se preocupe, no hay ningún problema, ya le envío nuevamente todos los carritos» (24-dic).
#[test]
fn a_quien_se_le_borro_el_chat_se_le_manda_todo_otra_vez() {
    let c = contesta_visto(&["C: hola", "O: Pudiste ver los carritos que te pasé?", "C: no alcance a verlos se me borro todos los chats", "C: Puede enviarme nuevamente", "C: se me reseteo el guasap"], 40, None, &[], &patio(), &[], Some(&[]));
    assert!(c.texto.contains("no hay ningún problema. Ya te envío nuevamente todos los carritos") && c.texto.contains("Dime cuál te interesa") && matches!(c.adjunto, Some(Adjunto::Catalogo | Adjunto::Todas)), "{c:?}");
}

/// Lo que el examen con chats reales todavía contestaba mal, con otras palabras (24-dic).
#[test]
fn lo_que_faltaba_del_examen() {
    // Otro negocio contesta solo: no se conversa con una máquina.
    let c = contesta(&["O: Buenos días", "C: Gracias por comunicarte con Repuestos Inventados. En breve te atenderemos"]);
    assert!(c.omitida.is_some() && c.ayuda.is_none(), "{c:?}");
    // «No tendría el efectivo»: lo frena el dinero. Se le pregunta con cuánto cuenta.
    let c = contesta(&["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: es que no tendría el efectivo completo"]);
    assert!(c.texto.contains("uánto tienes pensado") && !c.texto.contains("tarjeta"), "{c:?}");
    // «El precio incluye todo?»: los papeles van aparte, y cuánto.
    let c = contesta_con(&["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: el precio ya incluye todo?"], 50, None, &[("traspaso_aparte", "El traspaso es aparte, son $150.")]);
    assert!(c.texto.contains("$150"), "{c:?}");
    // «Sí, por favor» a los que se le acaban de nombrar.
    let c = contesta(&["C: un corsa", "O: Sí está el corsita azul y el gris, amigo", "C: si por favor"]);
    assert!(c.omitida.is_none() && (c.adjunto.is_some() || c.texto.contains("Corsa")), "{c:?}");
    // «Qué dice amigo, cómo está» saluda, no señala un carro.
    let c = contesta(&["C: hola", "O: Cómo está mi panita, cuénteme", "C: que dice", "C: amigo", "C: cómo está"]);
    assert!(!c.texto.contains("mándame la foto") && !c.texto.contains("Dime el modelo"), "{c:?}");
    // Cuenta cómo es su moto: no pregunta por el año de una nuestra.
    let c = contesta(&["C: el megane me gusta, recibe moto?", "O: Qué moto tienes?", "C: una Pulsar 200", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: es del año"]);
    assert!(!c.texto.contains("2005"), "{c:?}");
}

/// El dueño atendió este chat a propósito para enseñarle: aconseja con sinceridad, explica el daño y promete acordarse de la visita (24-dic).
#[test]
fn aconseja_como_lo_hace_el_dueno() {
    let f = [("se_venden_rapido", "Sail, Aveo, Corsa, Forsa"), ("en_un_ano", "Y aquí a un año me lo puedes dar en parte de pago por lo mismo que pagaste, y te llevas otro.")];
    let antes = ["C: me gustan el megane y el corsa azul", "O: Renault Megane 1.6 M/T 2005 · $5.000", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.100"];
    let c = |t: &str| contesta_con(&[antes[0], antes[1], antes[2], &format!("C: {t}")], 60, None, &f);
    for t in ["usted cómo asesor qué me dice sobre ese megane, es buen auto o es mejor el corsa azul", "entre el megane y el corsa azul cuál es mejor?"] {
        let r = c(t);
        assert!(r.texto.contains("Siendo sincero") && r.texto.contains("mejor el Corsa azul") && r.texto.contains("más comercial") && r.texto.contains("en parte de pago por lo mismo"), "{t}: {r:?}");
    }
    // De uno que no vuela no se promete recibirlo.
    let r = contesta_con(&["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: es buen carro?"], 60, None, &f);
    assert!(!r.texto.contains("en parte de pago por lo mismo") && !r.texto.contains("Depende"), "{r:?}");
    // Le ve un golpe: por eso el precio.
    for t in ["Ese tiene un golpe de aquel lado", "este tiene un daño en ese lado", "está rayado de la puerta", "tiene un golpecito atrás"] {
        let r = c(t);
        assert!(r.texto.contains("por eso el precio") && r.texto.contains("descuentito"), "{t}: {r:?}");
    }
    // Por dentro: la foto la toma el dueño.
    let r = contesta_con(&["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: Puede ayudarme con foto de lo interno del renault"], 60, None, &f);
    assert!(r.texto.contains("fotitos") && r.aviso.as_deref().is_some_and(|a| a.contains("por dentro")), "{r:?}");
    // Pone un día de la otra semana: la noche anterior se le hace acuerdo.
    let r = contesta_con(&["C: el corsa azul", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.100", "C: el lunes voy a visitarlo"], 60, None, &f);
    assert!(r.cita.is_some() && r.texto.contains("en la noche te escribo para hacerte acuerdo"), "{r:?}");
}

/// «Ya, aquí estoy. Cualquier duda me escribes» no avanza nada: a quien está trabajando se le pregunta a qué hora sale y se le dice hasta qué hora se atiende (24-dic).
#[test]
fn ya_voy_y_estoy_en_el_trabajo_se_contestan_con_la_hora() {
    // Ese mismo martes a las 10:24, con el patio abierto; y a las 20:07, cerrado.
    let en_la_manana = AHORA - 9 * 3600 - 43 * 60;
    let c = |ahora: i64, l: &[&str], cita| contesta_a(ahora, l, 50, cita, &EN_QUITO, &patio(), &[], Some(&[]));
    let antes = ["C: hola", "O: Estos son todos los carritos que tengo, con su precio:"];
    for l in [&["C: ahorita estoy en el trabajo"][..], &["C: ya voy a", "C: ver", "C: ahorita estoy en el trabajo"], &["C: estoy trabajando ahorita"]] {
        let l: Vec<&str> = antes.iter().chain(l).copied().collect();
        let r = c(en_la_manana, &l, None);
        assert!(r.texto.contains("¿A qué hora sales? Te espero hasta las 17:30"), "{l:?}: {r:?}");
        let r = c(AHORA, &l, None);
        assert!(r.texto.contains("te espero desde las 8:30") && r.texto.contains("a qué hora"), "{l:?}: {r:?}");
        // Ya quedó en venir el jueves: ese día, y la hora.
        let r = c(en_la_manana, &l, Some((AHORA + 2 * 86_400, true)));
        assert!(r.texto.contains("te espero") && r.texto.contains("hora") && !r.texto.contains("ué día"), "{l:?}: {r:?}");
        assert!(!r.texto.contains("Cualquier duda"), "{l:?}: {r:?}");
    }
    // Contesta a qué hora sale: si alcanza, hoy; si no, mañana.
    let sale = |t: &str| c(en_la_manana, &["C: estoy en el trabajo", "O: A qué hora sales? Te espero hasta las 17:30", &format!("C: {t}")], None);
    let r = sale("a las 3 de la tarde");
    assert!(r.texto.contains("te espero hoy") && r.cita.is_some(), "{r:?}");
    let r = sale("salgo a las 6 de la tarde");
    assert!(r.texto.contains("mañana te espero desde las 8:30") || r.texto.contains("Mañana te espero desde las 8:30"), "{r:?}");
    // «Ya voy a ver»: cuál le gustó y a qué hora vendría. Sirve para las dos cosas que pudo querer decir.
    for t in ["ya voy a ver", "voy a ver los carritos", "déjeme ver"] {
        let r = c(en_la_manana, &[antes[0], antes[1], &format!("C: {t}")], None);
        assert!(r.texto.contains("cuál te gustó") && r.texto.contains("a qué hora") && !r.texto.contains("Cualquier duda"), "{t}: {r:?}");
    }
}

/// «¿Cuál le interesa?» y «¿cuál le gustó de los que le mandé?» preguntan lo mismo: dos veces seguidas cansa (24-dic).
#[test]
fn no_repite_lo_que_acaba_de_preguntar() {
    let c = |l: &[&str]| contesta_visto(l, 90, None, &[], &patio(), &[], Some(&[]));
    for (pregunta, no) in [("Qué día te queda bien para verlo?", "ué día"), ("Vienes hoy o te queda mejor mañana?", "mejor mañana"), ("Hasta cuánto tienes pensado?", "asta cuánto")] {
        for t in ["cuánto debe de matrícula?", "los papeles están en regla?", "dónde quedan?", "me manda fotos?"] {
            let r = c(&["C: el corsa azul", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.100", &format!("O: {pregunta}"), &format!("C: {t}")]);
            assert!(!r.texto.contains(no) && !(no.contains("día") && crate::sabido::repite_pregunta(&r.texto, &situacion_minima(&historia(&["O: Qué día te queda bien para verlo?", "C: ya"])))), "{pregunta} / {t}: {r:?}");
        }
    }
    // Ya se le preguntó cuál le interesa y no lo dice: se le pregunta otra cosa.
    let r = c(&["C: hola", "O: Estos son todos los carritos que tengo, con su precio:", "O: Cuál te interesa?", "C: sí me interesa"]);
    assert!(!r.texto.contains("uál te interesa") && !r.texto.contains("uál te gust"), "{r:?}");
}

/// De Loja, de Chone, de Ibarra: cuánto tarda, dicho con seguridad, y los dos terminales por los que se entra. «Cerquita nomás» no es para quien está a siete horas.
#[test]
fn a_un_canton_lejano_se_le_dice_el_tiempo_y_las_dos_entradas() {
    for (t, tiempo) in [("vivo en Portoviejo", "7 horas"), ("soy de Ambato", "dos horas y media"), ("le escribo desde Loja", "13 horas"), ("estoy en Ibarra", "dos horas y media"), ("soy de Riobamba", "cuatro horas")] {
        let r = contesta_en(&["O: Qué día podrías venir?", &format!("C: {t}")], 40, None, &EN_QUITO, &patio(), &[]);
        assert!(r.texto.contains(tiempo) && r.texto.contains("Quitumbe") && r.texto.contains("Carcelén"), "{t}: {r:?}");
        assert!(!r.texto.contains("cerquita") && !r.texto.contains(" km") && !r.texto.contains("kilómetro"), "{t}: {r:?}");
    }
    // Un cantón vecino: a un rato, sin terminales.
    let r = contesta_en(&["O: Qué día podrías venir?", "C: vivo en Cayambe"], 40, None, &EN_QUITO, &patio(), &[]);
    assert!(r.texto.contains("Estás a una hora") && !r.texto.contains("Quitumbe"), "{r:?}");
}

/// Uno a buen precio que no anda: se lleva en grúa, y lo que cuesta se dice de una vez. Si el dueño no ha puesto cuánto, no se inventa (24-dic).
#[test]
fn el_que_no_esta_operativo_va_en_grua_y_se_dice_cuanto_cuesta() {
    let sabe = [
        Saber { id: 1, vehiculo: None, pregunta: "hacen envíos o entregas a otra ciudad?".into(), respuesta: "Sí hacemos entregas, coordinando un día antes, con una reserva que se descuenta del precio. Los gastos de movilización van aparte".into(), ..Default::default() },
        Saber { id: 2, vehiculo: Some(8), pregunta: "cómo está el motor?".into(), respuesta: "Tiene soplado el empaque y hay que repararle esa parte del motor".into(), ..Default::default() },
    ];
    let c = |t: &str, f: &[(&str, &str)]| contesta_en(&["C: la cheyenne me interesa", "O: Chevrolet Cheyenne 4X4 1990 · $3.100", "C: vivo en Chone", "O: No hay ningún problema", &format!("C: {t}")], 40, None, f, &patio(), &sabe);
    let con: Vec<(&str, &str)> = EN_QUITO.iter().copied().chain([("grua_costo", "desde $80, según la ciudad")]).collect();
    for t in ["me la pueden enviar?", "hacen entregas a provincia?"] {
        let r = c(t, &con);
        assert!(r.texto.contains("grúa cuesta desde $80") && r.texto.contains("coordinando un día antes") && r.texto.contains("reserva"), "{t}: {r:?}");
        let r = c(t, &EN_QUITO);
        assert!(r.texto.contains("te lo confirmo antes de coordinar") && r.aviso.as_deref().is_some_and(|a| a.contains("cuánto cuesta la grúa")), "{t}: {r:?}");
    }
    // El que sí anda, sin grúa.
    let r = contesta_en(&["C: me interesa ese megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: hacen envíos a Loja?"], 40, None, &con, &patio(), &sabe);
    assert!(!r.texto.contains("grúa") && r.texto.contains("entregas"), "{r:?}");
}

/// Ya había visto las fotos de todos, escogió uno y pidió un video. Tocaba «¿para qué ciudad sería la entrega?», y le cayó el catálogo otra vez (24-dic).
#[test]
fn cuando_ya_escogio_se_cierra_y_no_sale_el_catalogo() {
    let mut v = patio();
    let lada = |id: i64, nombre: &str, color: &str, precio: i64, r: &str| Vehiculo { id, nombre: nombre.into(), anio: Some(1993), precio: Some(precio), color: Some(color.into()), estado: "disponible".into(), fotos: vec!["/f".into()], rasgos: Some(r.into()), ..Default::default() };
    v.extend([lada(20, "Lada 21043 1.5L", "Blanco", 2790, "Familiar · 5 puertas"), lada(21, "Lada Niva 1.7L", "Verde", 3900, "4x4 · 3 puertas")]);
    let entrega = [Saber { id: 1, vehiculo: None, pregunta: "hacen envíos o entregas a otra ciudad?".into(), respuesta: "Sí hacemos entregas, coordinando un día antes".into(), ..Default::default() }];
    // El color ya dice cuál (24-dic).
    assert_eq!(catalogo::que_le_interesa(&["ese lada blanco"], None, &v).len(), 1);
    assert_eq!(catalogo::que_le_interesa(&["Maestro. Aquel ladita blanco estilo wagon"], None, &v).len(), 1, "en chiquito");
    let antes = ["C: Verá yo soy de la Costa y por eso pregunto. El problema es el viaje", "O: Estos son todos los carritos que tengo, con su precio:", "O: Cuál le interesa?"];
    let c = |l: &[&str], visto| contesta_visto(&antes.iter().chain(l).copied().collect::<Vec<_>>(), 60, None, &EN_QUITO, &v, &entrega, visto);
    for visto in [Some(&[][..]), Some(&[7][..])] {
        let r = c(&["C: Maestro. Aquel ladita blanco estilo wagon", "C: Familiar", "C: me graba un videito"], visto);
        assert!(r.adjunto == Some(Adjunto::Fotos(vec![20])) && r.texto.contains("te lo grabo") && r.texto.contains("¿Para qué ciudad sería la entrega?"), "{r:?}");
        // Dice la ciudad: queda el día. El catálogo no vuelve a aparecer.
        let r = c(&["C: Maestro. Aquel ladita blanco", "O: Lada 21043 1.5L 1993 · $2.790", "O: Para qué ciudad sería la entrega?", "C: para Manta"], visto);
        assert!(!matches!(r.adjunto, Some(Adjunto::Catalogo | Adjunto::Todas | Adjunto::Opciones(_))) && !r.texto.contains("ué ciudad"), "{r:?}");
    }
    // De la misma ciudad: el cierre es el día.
    let r = contesta_visto(&["C: hola", "O: Estos son todos los carritos que tengo, con su precio:", "C: el corsa azul me gusta, me manda un video?"], 60, None, &EN_QUITO, &v, &entrega, Some(&[]));
    assert!(r.texto.contains("ué día te queda bien para verlo") && r.adjunto == Some(Adjunto::Fotos(vec![1])), "{r:?}");
}

/// Lo que ya dijo no se le vuelve a preguntar: ni qué día viene ni cuánto tiene (dueño, 24-dic).
#[test]
fn no_vuelve_a_preguntar_lo_que_ya_se_sabe() {
    let cita = Some((AHORA + 2 * 86_400, true));
    for t in ["qué carros automáticos tiene?", "páseme fotos del corsa azul", "dónde queda?", "tiene el megane todavía?", "los papeles están al día?", "se puede probar?"] {
        let r = contesta_con(&["C: tengo 5000", "O: Con eso te ayudo", "C: voy el jueves", "O: Perfecto, te espero el jueves 24", &format!("C: {t}")], 90, cita, &[]);
        for no in ["ué día", "hoy o", "asta cuánto", "uánto tienes", "ienes a verlo", "me visitas"] {
            assert!(!r.texto.contains(no), "{t}: {r:?}");
        }
        assert!(!r.texto.is_empty() || r.adjunto.is_some() || r.omitida.is_some(), "{t}: {r:?}");
    }
}

// ───────────── Lo que enseñaron los simulacros y el cliente que se enfrió (24-dic) ─────────────

/// Con la hora de visitas abierta: jueves 24 de diciembre de 2026, 14:00.
const DE_TARDE: i64 = 1_798_138_800;

fn de_tarde(l: &[&str], primero: bool, frases: &[(&str, &str)], v: &[Vehiculo], saberes: &[Saber]) -> Contestacion {
    let suyas: Vec<(String, String)> = [("direccion", "Estamos en la Calle Inventada y Otra Calle."), ("mapa", "-0.18, -78.48")].iter().chain(frases).map(|(a, b)| ((*a).into(), (*b).into())).collect();
    let respuestas: Vec<Respuesta> = [("horario", "Atiendo de 8:30 a 17:30"), ("ubicacion", "Estamos en el norte"), ("papeles", "Tengo los papeles firmados"), ("credito", "Solo de contado"), ("contado", "Efectivo o tarjeta"), ("cambio", "Sí te lo recibo en parte de pago. Mándame fotos, el año y el kilometraje"), ("viaje", "Avísame qué día vienes")]
        .iter()
        .enumerate()
        .map(|(i, (tema, texto))| Respuesta { id: i as i64 + 1, tema: (*tema).into(), texto: (*texto).into() })
        .collect();
    let reglas: Vec<Regla> = recomendadas().into_iter().zip(1..).map(|(r, id)| Regla { id, ..r }).collect();
    let mut h = historia(l);
    for x in &mut h {
        x.fecha += DE_TARDE - AHORA;
    }
    hilo::con_presupuesto(&mut h);
    hilo::con_el_elegido(&mut h, v);
    let a = Ajustes { citas_solas: true, dias: vec![1, 2, 3, 4, 5, 6, 7], desde: 0, hasta: 1440, citas_desde: 510, citas_hasta: 1050, zona: -300, ..Default::default() };
    contestar(&Situacion {
        historia: &h, primero, abierto: true, ajustes: &a, reglas: &reglas, respuestas: &respuestas, vehiculos: v, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: DE_TARDE, frases: &suyas,
        ganchos: &SIN_GANCHOS, interes: 40, cita: None, catalogo_dado: false, visto: None, saberes, leido: None, tratos: &[], imagenes: &[],
    })
}

/// A uno que daba su moto y vivía lejos se le preguntó cuatro veces cuánto dinero tenía, y se fue (23-dic).
#[test]
fn a_quien_no_dijo_cuanto_tiene_no_se_le_insiste() {
    let ya = ["C: busco un carro para el campo", "O: ¿Hasta cuánto tienes pensado? Te digo qué tengo parecido", "C: que aguante la montaña"];
    for t in ["cuál me recomienda?", "y qué más hay?", "está muy caro"] {
        let c = de_tarde(&[&ya[..], &[&format!("C: {t}")]].concat(), false, &[], &patio(), &[]);
        let pregunta = natural::oraciones(&c.texto).iter().any(|o| crate::sabido::de_que(o) == Some(crate::sabido::Que::Dinero));
        assert!(!pregunta, "{t}: {c:?}");
    }
    // La primera vez sí se le pregunta.
    let c = de_tarde(&["C: cuál me recomienda?"], true, &[], &patio(), &[]);
    assert!(natural::oraciones(&c.texto).iter().any(|o| crate::sabido::de_que(o) == Some(crate::sabido::Que::Dinero)), "{c:?}");
}

#[test]
fn a_quien_da_lo_suyo_se_le_hacen_las_cuentas() {
    let tasado = ["C: tengo una moto 2023 para dar en parte de pago", "O: Por tu moto te podemos dar entre $900 y $1.100, dependiendo de cómo esté", "C: me gusta el sail", "O: Chevrolet Sail 1.4 4P AC 2015 · $8.100"];
    // Ya se le dijo en cuánto se la reciben: la resta, y por dónde seguir.
    let c = de_tarde(&[&tasado[..], &["C: cuánto sería lo último?"]].concat(), false, &[], &patio(), &[]);
    assert!(c.texto.contains("$8.100") && c.texto.contains("$900") && c.texto.contains("$7.200") && !c.texto.contains("cuánto cuentas"), "{c:?}");
    // «¿Y a crédito?»: no se le aparta, y sabe qué puede diferir.
    let tarjeta = [Saber { id: 1, vehiculo: None, pregunta: "si pago con tarjeta de crédito se puede diferir?".into(), respuesta: "Con tarjeta lo difieres con tu banco".into(), ..Default::default() }];
    let c = de_tarde(&[&tasado[..], &["C: y a crédito me lo da?"]].concat(), false, &[], &patio(), &tarjeta);
    assert!(c.aparta.is_none() && c.texto.contains("parte de pago") && c.texto.contains("difieres con tu banco") && c.ayuda.is_none(), "{c:?}");
    // «Yo pido 2.000, ¿en cuánto usted me la recibe?», al otro día: el mismo número y la salida, no «¿qué carrito te gustaría ver?» (así lo recuperó el dueño, 24-dic).
    let c = de_tarde(&[&tasado[..], &["C: quiero 2000 por la moto mía, usted en cuánto me la recibe", "C: a ver si me decido"]].concat(), false, &[], &patio(), &[]);
    assert!(c.texto.contains("$900") && c.texto.contains("dinero en mano") && c.texto.contains("$7.200") && c.ayuda.is_none(), "{c:?}");
    let c = de_tarde(&["C: tengo una moto 2023, en cuánto usted me la recibe?", "O: Solo por mil pana", "O: Más de eso no", "C: me gusta el sail", "O: Chevrolet Sail 1.4 4P AC 2015 · $8.100", "C: y entonces en cuánto me queda con mi moto?"], false, &[], &patio(), &[]);
    assert!(c.texto.contains("$1.000") && c.texto.contains("$7.100"), "{c:?}");
    // Sin saber cuánto vale lo suyo no se inventa: se le pide verlo.
    let c = de_tarde(&["C: tengo una moto 2023 para dar en parte de pago", "O: Mándame fotos, el año y el kilometraje", "C: cuánto es lo último del sail con mi moto?"], false, &[], &patio(), &[]);
    assert!(!c.texto.contains("quedaría en unos") && c.texto.contains("cuánto te quedaría"), "{c:?}");
}

#[test]
fn el_color_dice_cual_en_todas_partes() {
    let v = patio();
    let ids = |t: &str| catalogo::que_le_interesa(&[t], None, &v).iter().map(|x| (x.0.id, x.1)).collect::<Vec<_>>();
    assert_eq!(ids("el corsa azul"), [(1, "nombrado")]);
    assert_eq!(ids("el corsa de 4.300"), [(2, "nombrado")]);
    assert_eq!(ids("me gustan el megane y el corsa gris"), [(5, "nombrado"), (2, "nombrado")]);
    assert_eq!(ids("el corsa").len(), 2, "sin señas, los dos");
    // El azul ya se vendió y queda el gris: «el azul» sigue siendo el azul.
    let sin = patio_sin(1, "vendido", Some(true), 600);
    assert_eq!(catalogo::que_le_interesa(&["quiero separar el corsa azul"], None, &sin).iter().map(|x| x.0.id).collect::<Vec<_>>(), [1]);
    let c = de_tarde(&["C: cuánto debe de matrícula el corsa azul?"], true, &[], &sin, &[]);
    assert!(c.texto.contains("vendi") && matches!(&c.adjunto, Some(Adjunto::Opciones(o)) if o.contains(&2)), "{c:?}");
}

#[test]
fn despues_de_escoger_habla_de_ese() {
    let v = patio();
    let queda = |l: &[&str]| { let mut h = historia(l); hilo::con_el_elegido(&mut h, &v); catalogo::que_le_interesa(&[h[0].texto.as_deref().unwrap()], None, &v).iter().map(|x| x.0.id).collect::<Vec<_>>() };
    let base = ["C: me gusta el corsa azul", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.100"];
    let con = |t: &str| queda(&[base[0], base[1], &format!("C: {t}")]);
    assert_eq!(con("el corsa tiene aire?"), [1]);
    assert_eq!(con("y el otro corsa cuánto cuesta?"), [2]);
    assert_eq!(con("qué corsa tiene más barato?").len(), 2, "pregunta por los dos");
    // «El azul», entre los dos que se le acaban de mostrar.
    assert_eq!(queda(&["C: el corsa", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.100", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.300", "C: el azul"]), [1]);
    // «¿Es bueno el megane o mejor el corsa?»: «corsa» no puede ser el Megane del que se venía hablando.
    assert_eq!(queda(&["C: me gustan el megane y el corsa azul", "O: Buena elección", "C: es buen carro el megane o es mejor el corsa?"]), [5, 1]);
}

#[test]
fn de_la_misma_marca_no_es_el_que_pidio() {
    let c = de_tarde(&["C: tiene un chevrolet spark?"], true, &[], &patio(), &[]);
    assert!(c.texto.contains("Spark") && !c.texto.contains("Sí,") && c.texto.contains("De esa marca") && matches!(c.adjunto, Some(Adjunto::Opciones(_))), "{c:?}");
    assert_eq!(c.pedido.as_deref(), Some("Spark"), "queda anotado para avisarle");
    // El que sí hay, y solo la marca, como siempre.
    for t in ["tiene el chevrolet sail?", "tiene chevrolet?"] {
        let c = de_tarde(&[&format!("C: {t}")], true, &[], &patio(), &[]);
        assert!(!c.texto.contains("De esa marca") && c.texto.contains("Sail"), "{t}: {c:?}");
    }
}

#[test]
fn el_primer_mensaje_se_presenta_y_no_pasa_de_cuatro() {
    let entrega = [Saber { id: 1, vehiculo: None, pregunta: "hacen envíos o entregas a otra ciudad?".into(), respuesta: "Sí hacemos entregas, coordinando un día antes".into(), ..Default::default() }];
    for t in ["hacen envíos a loja?", "podría ir sábado o domingo", "puedo ir el sábado a ver el corsa azul?", "dónde están ubicados?", "qué pésima atención, nadie me contesta", "me gusta el megane, lo converso con mi esposa y le aviso"] {
        let c = de_tarde(&[&format!("C: {t}")], true, &[("pregunta_por_mi", "Cuando llegues pregunta por mí, {asesor}, así queda válida tu cita.\n\nSi llegamos a un acuerdo te ayudo con un descuentito en el precio final.")], &patio(), &entrega);
        assert_eq!(c.texto.matches("{presentacion}").count(), 1, "{t}: {c:?}");
        let h = historia(&[&format!("C: {t}")]);
        let p = con_medida(en_piezas(&c.texto, vec![]), &h);
        assert!(p.len() <= 4, "{t}: {p:?}");
    }
    // Quién lo espera es lo último que se quita.
    let h = historia(&["C: puedo ir el sábado?"]);
    let p = con_medida(en_piezas("Muy buenas tardes, te saluda Ana de Tu Patio. Perfecto, te espero el sábado. Atiendo de 8:30 a 17:30\n\nEstamos en la Calle Inventada\n\nCuando llegues pregunta por mí, Ana\n\nTe ayudo con un descuentito en el precio final\n\nSi quieres asegurarlo, con una reserva te lo aparto", vec![]), &h);
    let junto = p.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join(" / ");
    assert!(p.len() == 4 && junto.contains("pregunta por mí") && !junto.contains("descuentito") && !junto.contains("asegurarlo"), "{junto}");
}

#[test]
fn con_lo_que_contesta_van_las_fotos_del_que_nombra() {
    let c = de_tarde(&["C: vivo en Chone y me gusta el megane"], true, &[], &patio(), &[]);
    assert!(c.adjunto == Some(Adjunto::Vehiculo(5)) && c.texto.contains("en bus son"), "{c:?}");
    // Ya las vio: solo lo que falta.
    let c = de_tarde(&["C: precio del megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: es que vivo en Chone y me gusta el megane"], false, &[], &patio(), &[]);
    assert!(c.adjunto.is_none() && c.texto.contains("en bus son"), "{c:?}");
}

#[test]
fn pide_que_se_lo_lleven_de_muchas_formas() {
    let entrega = [Saber { id: 1, vehiculo: None, pregunta: "hacen envíos o entregas a otra ciudad?".into(), respuesta: "Sí hacemos entregas, coordinando un día antes".into(), ..Default::default() }];
    let c = |t: &str| de_tarde(&["C: soy de cuenca, me gusta el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "O: En bus son 9 horas", &format!("C: {t}")], false, &[], &patio(), &entrega);
    for t in ["no puedo viajar, me lo mandan?", "y me lo traen hasta acá?", "me lo pueden llevar?"] {
        assert!(c(t).texto.contains("hacemos entregas"), "{t}: {:?}", c(t));
    }
    let r = c("cuánto cuesta que me lo lleven?");
    assert!(r.pregunta.is_some() && !r.texto.contains('$'), "el costo lo dice el dueño: {r:?}");
}

#[test]
fn quien_viaja_para_aca_pone_el_dia() {
    let c = de_tarde(&["C: vivo en loja y me gusta el megane", "O: En bus son 13 horas", "C: el lunes viajo para allá"], false, &[], &patio(), &[]);
    assert!(c.cita.is_some() && c.texto.contains("lunes 28"), "{c:?}");
    let c = de_tarde(&["C: soy de Ambato, voy en mi carro el sábado, por dónde llego?"], true, &[("ruta_en_carro", "Tomas la autopista y sales por la avenida")], &patio(), &[]);
    assert!(c.cita.is_some() && c.texto.contains("sábado 26") && c.texto.contains("autopista"), "{c:?}");
}

#[test]
fn la_llamada_perdida_se_contesta_y_se_avisa() {
    let llamada = orbita_datos::mensajes::LLAMADA_PERDIDA;
    let c = de_tarde(&["C: precio del megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", &format!("C: {llamada}")], false, &[], &patio(), &[]);
    assert!(c.texto.contains("no alcancé a contestarte") && c.aviso.as_deref().is_some_and(|a| a.contains("devuélvele la llamada")) && c.omitida.is_none(), "{c:?}");
    assert_eq!(negociar::nivel(c.aviso.as_deref().unwrap()), 3, "es urgente");
    // Escribió además algo: se le contesta eso, y el aviso va igual.
    let c = de_tarde(&["C: precio del megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", &format!("C: {llamada}"), "C: cuánto debe de matrícula?"], false, &[], &patio(), &[]);
    assert!(c.texto.contains("$90") && c.aviso.as_deref().is_some_and(|a| a.contains("Te llamó")), "{c:?}");
}

#[test]
fn de_los_que_vio_para_cuales_le_alcanza() {
    let v: Vec<Vehiculo> = patio().into_iter().map(|v| Vehiculo { transmision: Some(if v.id == 5 || v.id == 7 { "Automática" } else { "Manual" }.into()), ..v }).collect();
    let c = de_tarde(&["C: tienes automáticos?", "O: Renault Megane 1.6 M/T 2005 · $5.000", "O: Chevrolet Sail 1.4 4P AC 2015 · $8.100", "O: ¿Hasta cuánto tienes pensado?", "C: hasta 6000"], false, &[], &v, &[]);
    assert!(c.texto.contains("te alcanza para este") && c.texto.contains("Megane") && !c.texto.contains("Sail") && !c.texto.contains("no tengo uno así"), "{c:?}");
}

/// Cada una falló la primera vez que un cliente inventado la escribió (segunda tanda del simulacro).
#[test]
fn lo_que_mostro_la_segunda_tanda() {
    let roto = [Saber { id: 1, vehiculo: Some(8), pregunta: "cómo está el motor? tiene alguna falla?".into(), respuesta: "Tiene soplado el empaque y hay que repararlo".into(), ..Default::default() }];
    let v: Vec<Vehiculo> = patio().into_iter().map(|v| Vehiculo { transmision: Some(if v.id == 5 { "Automática" } else { "Manual" }.into()), ..v }).collect();
    let con = |l: &[&str], primero: bool| de_tarde(l, primero, &[("lugares_cerca", "La Glorieta, El Obelisco")], &v, &roto);
    let uno = |t: &str| con(&[&format!("C: {t}")], true);
    assert!(uno("tienen local?").texto.contains("norte"), "{:?}", uno("tienen local?"));
    let c = uno("ya estoy en el obelisco, por dónde es?");
    assert!(c.texto.contains("cerquita") && c.texto.contains("Calle Inventada") && !c.texto.contains("Qué día") && c.cita.is_some(), "{c:?}");
    assert!(matches!(uno("tienes automaticos?").adjunto, Some(Adjunto::Opciones(ref o)) if o == &[5]), "{:?}", uno("tienes automaticos?"));
    let c = uno("con quién hablo?");
    assert!(c.texto.contains("{asesor}") && !c.texto.contains("hace unos días"), "{c:?}");
    let c = uno("trabajo de lunes a sábado, los domingos atienden?");
    assert!(c.texto.contains("domingo 27") && !c.texto.contains("lunes"), "{c:?}");
    let c = con(&["C: hola", "C: estoy viendo el live", "C: cuánto el rojito?"], true);
    assert!(matches!(c.adjunto, Some(Adjunto::Opciones(_))) && !c.texto.contains("Cualquier duda"), "{c:?}");
    let c = uno("cuál es el más económico en gasolina?");
    assert!(c.texto.contains("menos gastan"), "{c:?}");
    assert!(uno("la cheyenne funciona?").texto.contains("empaque"), "{:?}", uno("la cheyenne funciona?"));
    let vio = ["C: qué tiene?", "O: Fiat Mille 1999 · $1.800", "O: Chevrolet Cheyenne 4X4 1990 · $3.100", "O: Renault Megane 1.6 M/T 2005 · $5.000"];
    let c = con(&[&vio[..], &["C: el más barato de esos"]].concat(), false);
    assert!(c.texto.contains("Fiat Mille") && c.texto.contains("$1.800"), "{c:?}");
    let c = con(&["C: disculpa no voy a poder ir mañana", "O: No te preocupes, ¿qué día te queda bien? Con gusto te espero", "C: el domingo sí"], false);
    assert!(c.cita.is_some() && c.texto.contains("domingo 27"), "{c:?}");
    let c = con(&["C: le doy 1500 por el corsa azul", "O: Así me queda bajo, súbale un poquito y conversamos", "O: Venga hoy a verlo", "C: 1800?"], false);
    assert!(c.aviso.as_deref().is_some_and(|a| a.contains("1.800")), "{c:?}");
}

/// Quinta tanda del simulacro (24-dic): lo que falló no era un caso suelto. El que nombra el cliente como suyo no es uno de los nuestros.
#[test]
fn el_carro_del_cliente_no_se_confunde_con_los_nuestros() {
    use orbita_intenciones::el_suyo_sin_nombre as sin;
    for (t, es) in [
        ("tengo un chevrolet aveo 2009", "tengo un carro 2009"),
        ("Tengo una suzuki gn 125 2018, está al día", "Tengo una moto 2018, está al día"),
        ("cambio mi corsa por el captiva", "cambio mi carro por el captiva"),
        ("cuánto me dan por un kia rio 2015?", "cuánto me dan por un carro 2015?"),
        ("cuánto me dan por mi aveo?", "cuánto me dan por mi carro?"),
    ] {
        assert_eq!(sin(t, false).as_deref(), Some(es), "{t}");
    }
    for t in ["me gusta el corsa", "mi hermano quiere un corsa", "tengo una duda del corsa", "tengo 3000", "tiene un aveo?", "le doy 1500 por el golf", "quiero un kia rio", "tengo un carro 2010"] {
        assert_eq!(sin(t, false), None, "{t}");
    }
    // Recién se le pidieron los datos del suyo.
    assert_eq!(sin("es un aveo 2009 full", true).as_deref(), Some("es un carro 2009 full"));
    assert_eq!(sin("y el corsa cuánto?", true), None);
    let pedimos = "O: Mándame fotos, el año, el kilometraje y si está al día";
    for t in ["tengo un chevrolet aveo 2009", "una pulsar 200 del 2019", "es un renault logan 2012"] {
        let c = de_tarde(&["C: recibe auto en parte de pago?", pedimos, &format!("C: {t}")], false, &[], &patio(), &[]);
        assert!(c.adjunto.is_none() && c.ayuda.is_some() && !c.entrega && !c.texto.contains("tengo estos"), "{t}: {c:?}");
    }
    let c = de_tarde(&["C: recibe auto en parte de pago?", pedimos, "C: cuánto me daría?"], false, &[], &patio(), &[]);
    assert!(c.texto.contains("viéndol") || c.texto.to_lowercase().contains("tráe"), "{c:?}");
    let c = de_tarde(&["C: cambian moto por carro?"], true, &[], &patio(), &[]);
    assert!(c.texto.contains("parte de pago") && c.adjunto.is_none(), "{c:?}");
    // Lo ofrecemos nosotros; él no tiene ninguno.
    let c = de_tarde(&["C: el mille en 1000 y cerramos", "O: Así me queda bajo, súbele un poquito y conversamos", "O: También recibo carros o motos en parte de pago, y si tienes uno que no ocupes te ayudo a venderlo", "C: no pues muy caro"], false, &[], &patio(), &[]);
    assert!(!c.texto.contains("Tráelo"), "{c:?}");
}

/// Pide dos cosas: las dos. Se contestaba la primera que se entendía.
#[test]
fn pide_dos_cosas_y_se_le_contestan_las_dos() {
    let dos = |t: &str, primero: bool| de_tarde(&[&format!("C: {t}")], primero, &[], &patio(), &[]);
    let c = de_tarde(&["C: soy de manta, algún carro con aire?", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.100", "O: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.300", "C: el corsa cuánto y me lo traen?"], false, &[], &patio(), &[]);
    // El precio va en la foto de cada uno, o escrito.
    assert!(matches!(c.adjunto, Some(Adjunto::Opciones(ref v)) if v == &[1, 2]) || (c.texto.contains("4.100") && c.texto.contains("4.300")), "{c:?}");
    let c = dos("el peuyo 206 cuánto bale y si asepta canbio", true);
    assert!(matches!(c.adjunto, Some(Adjunto::Vehiculo(3))) && (c.texto.contains("parte de pago") || c.texto.contains("cuánto te doy")), "{c:?}");
    let c = dos("dónde están y hasta qué hora atienden?", true);
    assert!(c.texto.contains("norte") && c.texto.contains("8:30"), "{c:?}");
}

/// «Sí» se dice cuando preguntan si hay. A lo demás, no: sería afirmar lo que no se sabe.
#[test]
fn no_dice_que_si_a_lo_que_no_le_preguntaron() {
    let uno = |t: &str| de_tarde(&[&format!("C: {t}")], true, &[], &patio(), &[]);
    for t in ["en el anuncio decía 1000 el fiat", "el megane es de 3 puertas?", "el corsa no lo tiene en rojo?"] {
        assert!(!uno(t).texto.contains("Sí,"), "{t}: {:?}", uno(t));
    }
    assert!(uno("el megane es de 3 puertas?").pregunta.is_some(), "{:?}", uno("el megane es de 3 puertas?"));
    let c = uno("el corsa no lo tiene en rojo?");
    assert!(c.texto.contains("En rojo no me queda") && c.texto.contains("azul y gris"), "{c:?}");
    assert!(uno("tiene el megane?").texto.contains("Sí,"), "{:?}", uno("tiene el megane?"));
}

/// El dinero en palabras, lo que ofrece sin decir «le doy» y para qué lo quiere.
#[test]
fn entiende_el_dinero_y_para_que_lo_quiere() {
    let uno = |t: &str| de_tarde(&[&format!("C: {t}")], true, &[], &patio(), &[]);
    let c = uno("buenas tardes de dos mil algo que tenga?");
    assert!(matches!(c.adjunto, Some(Adjunto::Opciones(ref v)) if v.contains(&6)), "{c:?}");
    let ofrece = ["C: por el megane le doy 3000 en efectivo ahorita"];
    let c = de_tarde(&ofrece, true, &[], &patio(), &[]);
    assert!(!c.texto.contains("tarjeta") && c.aviso.as_deref().is_some_and(|a| a.contains("3.000")), "{c:?}");
    let c = de_tarde(&[&ofrece[..], &["O: Así me queda bajo, súbele un poquito y conversamos", "C: 3500 y nada más"]].concat(), false, &[], &patio(), &[]);
    assert!(!c.texto.is_empty() && c.aviso.as_deref().is_some_and(|a| a.contains("3.500")), "{c:?}");
    for t in ["necesito algo para cargar material no muy caro que tenga balde", "quiero un carrito para la finca que tenga fuerza"] {
        assert!(matches!(uno(t).adjunto, Some(Adjunto::Opciones(ref v)) if v == &[8]), "{t}: {:?}", uno(t));
    }
    let c = de_tarde(&["C: financian?", "O: Financiamiento no manejo, es solo de contado", "O: Cuando cuentes con el efectivo me escribes y te ayudo", "C: solo tengo 2000 de entrada"], false, &[], &patio(), &[]);
    assert!(matches!(c.adjunto, Some(Adjunto::Opciones(ref v)) if v == &[6]), "{c:?}");
}

/// Lo que casi nadie dice, contestado a lo que dijo.
#[test]
fn contesta_a_lo_que_dijo_y_no_otra_cosa() {
    let di = |l: &[&str]| de_tarde(l, false, &[], &patio(), &[]);
    let donde = ["C: dónde están ubicados", "O: Estamos en la Calle Inventada y Otra Calle", "C: pero en qué parte exactamente"];
    assert!(di(&donde).texto.contains("marca el mapa"), "{:?}", di(&donde));
    let c = di(&["C: me gusta el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: ok, y si no me gusta al verlo?"]);
    assert!(c.texto.contains("sin compromiso"), "{c:?}");
    let c = di(&["C: precio del megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: ya no gracias"]);
    assert!(c.texto.contains("gracias por escribirme") && c.calma, "{c:?}");
    let c = di(&["C: mande más fotos del megane", "O: Listo, permítame, ya le tomo unas fotitos de ahorita para que lo vea", "C: del motor"]);
    assert!(c.texto.contains("fotito") && c.aviso.is_some(), "{c:?}");
    let c = di(&["C: buen live jefe", "O: Gracias, aquí a la orden para lo que necesite", "C: siga así"]);
    assert!(c.texto.is_empty() && c.ayuda.is_none(), "{c:?}");
    let c = di(&["C: me interesa el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "O: Ven mañana a verlo", "C: se me hizo tarde, puedo ir mañana temprano?"]);
    assert!(c.cita.is_some() && !c.texto.contains("en la tarde"), "{c:?}");
    assert!(de_tarde(&["C: arreglan carros ahí?"], true, &[], &patio(), &[]).texto.contains("compramos y vendemos"));
    assert!(de_tarde(&["C: tiene un ferrari?"], true, &[], &patio(), &[]).texto.contains("Ferrari"));
}

/// Sexta y séptima tandas del simulacro (24-dic): de cuál le hablan se sabe por lo que se le acaba de pasar.
#[test]
fn sabe_de_cual_le_hablan_por_lo_que_se_le_acaba_de_pasar() {
    let mut v = patio();
    v.push(Vehiculo { id: 20, nombre: "Haojue DR160".into(), anio: Some(2023), precio: Some(2400), color: Some("Rojo".into()), estado: "disponible".into(), moto: true, fotos: vec!["/f".into()], ..Default::default() });
    let di = |l: &[&str], primero: bool| de_tarde(l, primero, &[], &v, &[]);
    // Con dos Corsa en el patio, el que se le acaba de pasar.
    let c = di(&["C: algo de 4200 para abajo", "I: Chevrolet Corsa 5P A/C 1.4L 2004 · $4.100", "I: Fiat Mille 1999 · $1.800", "C: el corsa qué color es"], false);
    assert!(c.texto.to_lowercase().contains("azul") && !c.texto.to_lowercase().contains("gris"), "{c:?}");
    let c = di(&["C: hola soy Marco de Tumbaco, me interesa la moto"], true);
    assert!(matches!(c.adjunto, Some(Adjunto::Vehiculo(20))), "{c:?}");
    let c = di(&["C: cuánto debe el megane", "O: Matrícula pagada hasta 2025, debe $90", "C: y eso quién paga"], false);
    assert!(c.texto.contains("aparte"), "{c:?}");
    // Los dos que nombró él.
    let con_motor: Vec<Vehiculo> = v.iter().cloned().map(|x| Vehiculo { rasgos: (x.id == 5).then(|| "motor 1.6".to_owned()), ..x }).collect();
    let c = de_tarde(&["C: qué es mejor el sail o el megane", "O: Siendo sincero, yo me iría por el Sail: es más nuevo", "C: y cuál gasta menos"], false, &[], &con_motor, &[]);
    assert!(c.texto.contains("menos gasta") && c.texto.contains("Sail"), "{c:?}");
    // Más de las que se le acaban de mandar.
    let c = di(&["C: fotos del megane", "I: Renault Megane 1.6 M/T 2005 · $5.000", "I: Renault Megane 1.6 M/T 2005 · $5.000", "C: tiene más?"], false);
    assert!(c.texto.contains("fotitos"), "{c:?}");
}

/// Lo mismo, dicho de otra manera: lo que quiere decir, y no la primera palabra que suena conocida.
#[test]
fn entiende_lo_que_quiso_decir() {
    let di = |l: &[&str], primero: bool| de_tarde(l, primero, &[], &patio(), &[]);
    let uno = |t: &str| di(&[&format!("C: {t}")], true);
    let c = uno("tengo una pulsar ns 200 del 2020 y 1500 dolares para que me alcanza");
    assert!(c.texto.contains("parte de pago") && c.ayuda.is_none(), "{c:?}");
    let c = uno("necesito vender mi carro urgente es un sail 2014");
    assert!(c.adjunto.is_none() && !c.texto.contains("vendió"), "{c:?}");
    let c = uno("2500 por el megane");
    assert!(c.aviso.as_deref().is_some_and(|a| a.contains("2.500")), "{c:?}");
    let c = uno("hay promoción de navidad?");
    assert!(c.texto.contains("conversamos"), "{c:?}");
    let c = uno("quiero uno que no me deje botado");
    assert!(c.texto.contains("revisarlo bien"), "{c:?}");
    let c = uno("es que salgo a las 6 del trabajo");
    assert!(c.texto.contains("8:30") && !c.texto.contains("en la tarde"), "{c:?}");
    let c = di(&["C: vivo en esmeraldas me gusta el megane", "O: No hay ningún problema, en bus son 6 horas y hay directos para Quito", "C: cuántas horas es?"], false);
    assert!(c.texto.contains("horas") && c.adjunto.is_none() && !c.texto.contains("Megane"), "{c:?}");
    let c = di(&["C: ubicación", "O: Estamos en la Calle Inventada y Otra Calle", "O: ¿Qué día te queda bien para pasar?", "C: gracias allá nos vemos"], false);
    assert!(c.texto.contains("aquí te espero"), "{c:?}");
    let c = di(&["C: dan garantía?", "O: Así es la garantía:", "C: o sea si se me daña la caja no me responden"], false);
    assert!(!c.texto.contains("Disculpa la demora"), "{c:?}");
}

/// Lo que se pregunta a continuación, con pocas palabras y dando por sabido lo anterior (octava tanda del simulacro, 25-dic).
#[test]
fn sigue_el_hilo_con_pocas_palabras() {
    let di = |l: &[&str]| de_tarde(l, false, &[("mapa", "-0.15, -78.47")], &patio(), &[]);
    let azul = ["C: el corsa azul cuánto debe?", "O: Matrícula pagada hasta 2025, debe $90"];
    for t in ["o sea en total cuánto me saldría", "y con todo cuánto sería?", "cuánto me queda en total"] {
        let c = di(&[azul[0], azul[1], &format!("C: {t}")]);
        assert!(c.texto.contains("4.100") && c.texto.contains("4.190") && c.texto.starts_with("El "), "{t}: {c:?}");
    }
    for t in ["no es mucho?", "uy es bastante", "está muy recorrido"] {
        let c = di(&["C: qué kilometraje tiene el megane", "O: Tiene 285.000 km", &format!("C: {t}")]);
        assert!(c.texto.contains("mecánico") && c.ayuda.is_none(), "{t}: {c:?}");
    }
    // Sin hablar de kilómetros, «¿no es mucho?» es otra cosa.
    assert!(!di(&["C: precio del megane", "O: Está en $5.000 negociable", "C: no es mucho?"]).texto.contains("lo que marca"));
    let c = di(&["C: qué camionetas tiene", "I: Chevrolet Cheyenne 4X4 1990 · $3.100", "I: Chevrolet Sail 1.4 4P AC 2015 · $8.100", "C: la más barata cuánto carga"]);
    assert!(c.texto.contains("confirmo") && c.pregunta.as_ref().is_some_and(|p| p.0 == Some(8)), "{c:?}");
    for t in ["cuál es el que menos gasolina gasta", "cuál gasta menos?"] {
        let c = de_tarde(&[&format!("C: {t}")], true, &[], &patio(), &[]);
        assert!(matches!(&c.adjunto, Some(Adjunto::Opciones(v)) if !v.is_empty()) && c.texto.contains("motor"), "{t}: {c:?}");
    }
    for t in ["o sea si se me daña la caja no me responden", "y si se daña después?", "si me falla el motor a la semana?"] {
        let c = di(&["C: dan garantía?", "O: Así es la garantía:", &format!("C: {t}")]);
        assert!(c.texto.contains("mecánico") && !c.texto.contains("disculpas"), "{t}: {c:?}");
    }
    // Una queja de verdad sigue siendo una queja.
    assert!(di(&["C: precio del megane", "O: Está en $5.000", "C: qué mala atención, no me responden"]).texto.contains("disculpas"));
    for t in ["me cambia por un terreno?", "recibe una lancha en parte de pago?"] {
        let c = di(&["C: me gusta el megane", "I: Renault Megane 1.6 M/T 2005 · $5.000", &format!("C: {t}")]);
        assert!(c.pregunta.is_some() && c.texto.contains("confirmo"), "{t}: {c:?}");
    }
}

/// Cuánto se cobra por vender el suyo: el valor lo escribió el dueño. Si no lo escribió, se le pregunta a él.
#[test]
fn cuanto_se_cobra_por_venderlo() {
    let compran = "Sí compramos, tráelo.\n\nO te lo vendemos aquí: son $300 fijos que se restan al final.";
    let l = ["C: me compran un aveo 2012?", "O: Sí compramos, tráelo.", "O: Mándame fotos, el año y el kilometraje", "C: cuánto cobran por venderlo"];
    let c = de_tarde(&l, false, &[("si_compramos", compran), ("vende_el_suyo", compran)], &patio(), &[]);
    assert!(c.texto.contains("$300") && (c.texto.contains("cuando se vende") || c.texto.contains("al final")), "{c:?}");
}

/// Tres cobros que no se mezclan (dueño, 25-dic): lo que se cobra por vender el suyo, lo que un cliente ofrece de diferencia y los papeles.
#[test]
fn la_comision_la_diferencia_y_los_papeles_no_se_mezclan() {
    let compran = "Sí compramos, tráelo.\n\nO te lo vendemos aquí: son $290 que se restan al final.";
    let f = [("si_compramos", compran), ("vende_el_suyo", compran), ("papeles_valor", "140"), ("traspaso_aparte", "El traspaso es aparte, son $140.")];
    let con = |l: &[&str]| de_tarde(l, false, &f, &patio(), &[]);
    // Ofrece su moto y algo encima: es su propuesta, y la decide el dueño.
    let c = con(&["C: info del megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: recibe moto en parte de pago?", "O: Sí, qué moto tienes?", "C: una Yamaha 2019", "O: Buena moto", "C: le doy la moto y le encimo 250 si me baja un poquito"]);
    assert!(c.texto.contains("250") && !c.texto.contains("290") && !c.texto.contains("140") && (c.ayuda.is_some() || c.aviso.is_some()), "{c:?}");
    // Los papeles de uno del patio no llevan comisión.
    let c = con(&["C: info del megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: cuánto cuesta el traspaso?"]);
    assert!(c.texto.contains("140") && !c.texto.contains("290"), "{c:?}");
}

/// Contó del suyo lo que se le pidió: no se le habla de uno nuestro de esa marca, y no se queda sin respuesta.
#[test]
fn lo_que_cuenta_del_suyo_es_del_suyo() {
    for t in ["tiene 210 mil km, matriculada al día", "está al día y sin multas", "es de único dueño, papeles en regla"] {
        let c = de_tarde(&["C: recibe una suzuki forsa del 95 por el megane?", "O: Sí te lo recibo en parte de pago", "O: Mándame fotos, el año, el kilometraje y si está al día", &format!("C: {t}")], false, &[], &patio(), &[]);
        assert!(c.texto.contains("reviso") && !c.texto.contains("vendió") && c.adjunto.is_none(), "{t}: {c:?}");
    }
}

/// «El celeste» es el «Celeste Perlado», y no el catálogo entero.
#[test]
fn el_color_dicho_a_medias_senala_uno() {
    let mut v = patio();
    v.push(Vehiculo { id: 20, nombre: "Volkswagen Escarabajo".into(), anio: Some(1981), precio: Some(6200), color: Some("Celeste Perlado".into()), estado: "disponible".into(), fotos: vec!["/f".into()], ..Default::default() });
    for t in ["me gustó el celeste", "el celeste qué precio tiene?"] {
        let c = de_tarde(&["C: hola, los estoy viendo en tiktok", "O: ¿Qué carrito te gustó?", &format!("C: {t}")], false, &[], &v, &[]);
        assert!(matches!(c.adjunto, Some(Adjunto::Vehiculo(20) | Adjunto::Fotos(_))) || c.texto.contains("6.200"), "{t}: {c:?}");
    }
}

/// Lo más común: entra con un «hola» y nada más. Se le saluda y se le pregunta qué carro busca; de ahí, al carro, al presupuesto y al día.
#[test]
fn de_un_hola_se_llega_a_la_cita() {
    for t in ["hola", "ola", "buenas", "Buenas tardes", "hola cómo estás", "hola q tal", "hola buenas noches", "buen día amigo", "hola, vi una publicación", "hola vi su anuncio", "hola vengo de facebook", "hola info", "👋", "hola 😊"] {
        let c = de_tarde(&[&format!("C: {t}")], true, &[], &patio(), &[]);
        let n = normalizar(&c.texto);
        assert!(c.omitida.is_none() && c.texto.contains("{saludo}") && (n.contains("carr") || n.contains("modelo") || n.contains("busca")) && n.contains('?'), "{t}: {c:?}");
    }
}

/// Lo que mostró la octava tanda del simulacro (25-dic): lo tenía y decía que no; perdía de cuál se hablaba; no entendía al que venía en bus; y dejaba la charla sin pregunta.
#[test]
fn no_niega_lo_que_tiene_ni_pierde_de_cual_se_habla() {
    let c = de_tarde(&["C: fotos del peugeot 306", "I: Peugeot Break 306 XR 1.6 2001 · $3.700", "C: y el 206"], false, &[], &patio(), &[]);
    assert!(matches!(c.adjunto, Some(Adjunto::Vehiculo(3) | Adjunto::Fotos(_))) || c.texto.contains("4.600"), "{c:?}");
    let c = de_tarde(&["C: buenas tiene el 206?"], true, &[], &patio(), &[]);
    assert!(matches!(c.adjunto, Some(Adjunto::Vehiculo(3) | Adjunto::Fotos(_))) || c.texto.contains("4.600"), "{c:?}");
    let mut v = patio();
    v.push(Vehiculo { id: 21, nombre: "Jeep Patriot".into(), anio: Some(2010), precio: Some(9900), color: Some("Tomate".into()), estado: "disponible".into(), fotos: vec!["/f".into()], matricula: Some("Matrícula pagada hasta 2024. Debe $334, que se pagan aparte".into()), ..Default::default() });
    for t in ["y tiene la matrícula de este año?", "y está matriculado?", "cuánto debe?"] {
        let c = de_tarde(&["C: de qué provincia es la placa del jeep", "O: Ese dato te lo confirmo enseguida", &format!("C: {t}")], false, &[], &v, &[]);
        assert!(c.texto.contains("334"), "{t}: {c:?}");
    }
    for t in ["vengo de ibarra en bus, dónde me bajo?", "soy de Ibarra, en qué terminal me quedo?"] {
        let c = de_tarde(&[&format!("C: {t}")], true, &[("mapa", "-0.15, -78.47")], &patio(), &[]);
        assert!(c.texto.contains("Carcelén"), "{t}: {c:?}");
    }
    let c = de_tarde(&["C: vengo de ibarra en bus, dónde me bajo?", "O: Te bajas en el terminal de Carcelén", "C: y de ahí cómo llego"], false, &[("mapa", "-0.15, -78.47")], &patio(), &[]);
    assert!(c.texto.contains("taxi") && c.texto.contains("Calle Inventada"), "{c:?}");
    let c = de_tarde(&["C: hola soy Pedro", "O: ¿Qué carrito buscas? Dime la marca o hasta cuánto quieres invertir y te paso opciones", "C: ando viendo un carrito para mi familia"], false, &[], &patio(), &[]);
    assert!(c.texto.contains('?'), "{c:?}");
}

/// Nombre, color y cómo lo dice la gente.
type Dicho = (&'static str, &'static str, &'static [&'static str]);

/// Un patio corriente. Precio, año y deuda, inventados y distintos en cada uno.
fn patio_grande() -> (Vec<Dicho>, Vec<Vehiculo>) {
    let lista: [Dicho; 24] = [
        ("Toyota Crown 2.0", "Plomo", &["crown", "toyota", "toyota crown", "croun"]),
        ("Fiat Mille", "Blanco", &["mille", "fiat mille", "fiat uno"]),
        ("Chevrolet Cheyenne 4X4", "Rojo", &["cheyenne", "cheyene"]),
        ("VW Amazon", "Verde", &["amazon", "volkswagen amazon", "vw amazon"]),
        ("Lada 21043", "Crema", &["lada 21043", "21043"]),
        ("Volkswagen Golf 1.8", "Negro", &["golf", "volkswagen golf"]),
        ("Renault Twingo", "Amarillo", &["twingo", "renault", "tuingo"]),
        ("Suzuki Forsa", "Blanco", &["forsa", "forza", "suzuki"]),
        ("Lada 21214 Niva", "Rojo", &["niva", "lada niva"]),
        ("Changan Q20", "Plateado", &["changan", "chanan"]),
        ("Daewoo Cielo", "Azul", &["cielo", "daewoo"]),
        ("Hyundai Accent 1.5", "Vino", &["accent", "hyundai", "acent", "jiundai accent"]),
        ("Peugeot Break 306 XR 1.6", "Gris", &["306", "peugeot 306"]),
        ("Peugeot Berlina 206 XT 5P 1.6", "Rojo", &["206", "peugeot 206"]),
        ("Chevrolet Corsa 5P A/C 1.4L", "Gris", &["corsa", "corsita", "chevrolet corsa", "corza"]),
        ("GMC Safari M15", "Azul", &["safari", "gmc"]),
        ("Citroen C3 SX 1.6", "Azul", &["c3", "citroen", "citroen c3", "citroen azul"]),
        ("Nissan Sentra 1.6 M/T", "Plateado", &["sentra", "nissan sentra", "nissan"]),
        ("Mercedes Benz E 220", "Negro", &["mercedes", "mercedez", "mercedes benz"]),
        ("Fiat Fiorino Fire 1.3", "Blanco", &["fiorino", "fiat fiorino"]),
        ("Volkswagen Escarabajo", "Celeste Perlado", &["escarabajo", "escarabajo celeste"]),
        ("Chevrolet Captiva Sport", "Negro", &["captiva"]),
        ("Infinity FX35", "Negro", &["infinity", "infiniti"]),
        ("Jeep Patriot 4X4", "Tomate", &["patriot", "jeep", "jeep patriot"]),
    ];
    let v: Vec<Vehiculo> = lista
        .iter()
        .zip(1..)
        .map(|((nombre, color, _), id)| Vehiculo {
            id, nombre: (*nombre).into(), anio: Some(1985 + id as i32), precio: Some(2000 + id * 310), color: Some((*color).into()), estado: "disponible".into(), fotos: vec!["/f".into()],
            matricula: Some(format!("Matrícula pagada hasta 2025. Debe ${}, que se pagan aparte", 100 + id * 7)), ..Default::default()
        })
        .collect();
    (lista.to_vec(), v)
}

/// Cada carro del patio, nombrado como lo nombra la gente y seguido de frases a medias: siempre tiene que saber de cuál se habla. Pedido por el dueño el 25-dic: que una
/// el nombre con lo que sigue y no lea palabra por palabra. Los nombres son los de un patio corriente; precios, deudas y años, inventados y distintos en cada uno.
#[test]
fn sabe_de_cual_se_habla_sea_cual_sea_el_carro() {
    let (lista, v) = patio_grande();
    let (mut mal, mut total) = (vec![], 0);
    for ((_, _, dichos), uno) in lista.iter().zip(&v) {
        let debe = format!("${}", 100 + uno.id * 7);
        for x in *dichos {
            let charlas: [&[String]; 11] = [
                &[format!("C: cuánto debe el {x}?")],
                &[format!("C: el {x}"), "C: cuánto debe".into()],
                &[format!("C: buenas me interesa el {x}"), "C: y cuánto debe de matrícula".into()],
                &[format!("C: una pregunta del {x}"), "O: Claro, dime".into(), "C: cuánto debe?".into()],
                &[format!("C: me gusta el {x}"), "O: Está muy bueno, ¿lo vienes a ver?".into(), "C: a ver pero dime cuánto debe".into()],
                &[format!("C: sigue disponible el {x}?"), "O: Sí, está disponible".into(), "C: ya y ese está matriculado?".into()],
                &[format!("C: el {x} es a gasolina?"), "O: Sí, a gasolina".into(), "C: gracias".into(), "C: y deudas tiene?".into()],
                &[format!("C: buenas tardes mire yo vi ayer en una publicación un {x} y quería saber si todavía lo tiene y cuánto debe de matrícula")],
                &["O: Te cuento que tengo varios carritos, ¿qué buscas?".into(), format!("C: el {x} ese"), "C: es que quería saber".into(), "C: cuánto se debe".into()],
                &[format!("C: vi el {x}"), "O: ¿Qué te pareció?".into(), "C: bonito".into(), "O: ¿Lo vienes a ver?".into(), "C: primero dime si debe algo".into()],
                &[format!("C: hola amigo como está, del {x} que tiene publicado"), "C: me podría decir porfa".into(), "C: valores pendientes".into()],
            ];
            for (n, l) in charlas.iter().enumerate() {
                total += 1;
                let l: Vec<&str> = l.iter().map(String::as_str).collect();
                let c = de_tarde(&l, l.iter().all(|x| x.starts_with("C:")), &[], &v, &[]);
                if !(c.texto.contains(&debe) || matches!(c.adjunto, Some(Adjunto::Vehiculo(i)) if i == uno.id)) {
                    mal.push(format!("{x} #{n}: {} {:?} {:?}", c.texto.replace('\n', " "), c.adjunto, c.ayuda));
                }
            }
        }
    }
    assert!(mal.is_empty(), "{} de {total} mal:\n{}", mal.len(), mal.join("\n"));
}

/// Lo que se sabe de cada uno, pedido con otras palabras; y cuando cambia de carro a media charla, se habla del nuevo.
#[test]
fn contesta_lo_de_ese_carro_y_sigue_cuando_cambia_a_otro() {
    let (lista, v) = patio_grande();
    let (mut mal, mut total) = (vec![], 0);
    let mut mira = |l: &[String], uno: &Vehiculo, dato: &str| {
        total += 1;
        let l: Vec<&str> = l.iter().map(String::as_str).collect();
        let c = de_tarde(&l, l.iter().all(|x| x.starts_with("C:")), &[], &v, &[]);
        if !(c.texto.to_lowercase().contains(&dato.to_lowercase()) || matches!(c.adjunto, Some(Adjunto::Vehiculo(i)) if i == uno.id)) {
            mal.push(format!("{l:?} -> {} {:?} {:?}", c.texto.replace('\n', " "), c.adjunto, c.ayuda));
        }
    };
    for (k, ((_, color, dichos), uno)) in lista.iter().zip(&v).enumerate() {
        let x = dichos[0];
        let (precio, anio, debe) = (catalogo::miles(uno.precio.unwrap()), uno.anio.unwrap().to_string(), format!("${}", 100 + uno.id * 7));
        let color = color.split(' ').next().unwrap();
        for (pide, dato) in [
            ("en cuánto lo tiene?", precio.as_str()), ("y a cómo está", &precio), ("qué precio", &precio), ("cuánto pide por él", &precio), ("cuál es el valor", &precio),
            ("de qué año es", &anio), ("qué año", &anio), ("es del año qué?", &anio), ("de qué color es?", color), ("y el color?", color), ("está al día en matrícula?", &debe), ("tiene multas", &debe),
        ] {
            mira(&[format!("C: hola vi el {x}"), "O: Sí, está disponible".into(), format!("C: {pide}")], uno, dato);
            mira(&[format!("C: el {x}"), format!("C: {pide}")], uno, dato);
        }
        // Cambia a otro, y después vuelve al primero.
        let (otro, suyo) = (lista[(k + 7) % 24].2[0], &v[(k + 7) % 24]);
        let del_otro = format!("${}", 100 + suyo.id * 7);
        mira(&[format!("C: me interesa el {x}"), "O: Claro, está disponible".into(), format!("C: y el {otro}?"), "O: También".into(), "C: cuánto debe de matrícula".into()], suyo, &del_otro);
        mira(&[format!("C: me interesa el {x}"), "O: Claro, está disponible".into(), format!("C: mejor el {otro}"), "C: cuánto debe?".into()], suyo, &del_otro);
        mira(&[format!("C: el {x} me gustó"), "O: Está muy bueno".into(), format!("C: y el {otro}?"), "O: También está disponible".into(), format!("C: no mejor el {x}, cuánto debe")], uno, &debe);
    }
    assert!(mal.is_empty(), "{} de {total} mal:\n{}", mal.len(), mal.join("\n"));
}

/// Los cimientos (undécima tanda, 25-dic): lo que se pregunta todos los días, dicho de otra manera. Cada causa va con frases que no estaban en la tanda.
#[test]
fn los_cimientos_dichos_de_muchas_maneras() {
    let (_, v) = patio_grande();
    let di = |l: &[&str]| de_tarde(l, l.iter().all(|x| x.starts_with("C:")), &[], &v, &[]);
    let mut mal = vec![];
    let mut mira = |l: &[&str], bien: &dyn Fn(&Contestacion) -> bool| {
        let c = di(l);
        if !bien(&c) {
            mal.push(format!("{l:?} -> {} {:?} {:?} {:?}", c.texto.replace('\n', " "), c.adjunto, c.omitida, c.ayuda));
        }
    };
    // Cuánto tiene.
    for t in ["no paso de los 5 mil", "no puedo pagar más de los 5000", "ando con 4800 nomás", "estoy con 5 mil dólares", "vengo con unos 4500"] {
        mira(&[&format!("C: {t}")], &|c| matches!(c.adjunto, Some(Adjunto::Opciones(_))));
    }
    // Quiere verlo por dentro: fotos, no una visita.
    for t in ["quiero ver el corsa por dentro", "me muestra el interior del corsa", "se puede ver el tablero del corsa"] {
        mira(&[&format!("C: {t}")], &|c| c.aviso.as_deref().is_some_and(|a| a.contains("por dentro")));
    }
    // Pregunta si tiene un golpe: no se le inventa un choque.
    for t in ["está chocado el golf", "el golf está chocado?", "tiene golpes el golf", "ha sido chocado el golf"] {
        mira(&[&format!("C: {t}")], &|c| !c.texto.contains("por eso el precio"));
    }
    // El cambio.
    for t in ["cambia por una moto", "me lo cambian por otro carro?", "me interesa pero quisiera dar el mío", "puedo entregar el mío y la diferencia?"] {
        mira(&[&format!("C: {t}")], &|c| c.texto.contains("parte de pago") || c.texto.contains("fotos, el año"));
    }
    for t in ["me hace una atención en el sentra", "hace alguna atención por el sentra?", "hágame una atención en el sentra"] {
        mira(&[&format!("C: {t}")], &|c| c.texto.contains("conversamos") || c.texto.contains("manito"));
    }
    // Lo que las reglas no conocen lo lee la red, también en el primer mensaje.
    for t in ["los feriados trabajan", "trabajan los domingos?", "el sábado atienden?"] {
        mira(&[&format!("C: {t}")], &|c| c.texto.contains("8:30"));
    }
    mira(&["C: en q sector esq qdan"], &|c| !c.texto.contains("Qué carrito buscas"));
    assert!(mal.is_empty(), "{} mal:\n{}", mal.len(), mal.join("\n"));
}

/// La duodécima tanda (25-dic): otra vez los cimientos, con otras palabras. Cada causa, con variaciones que no estaban en ella.
#[test]
fn los_cimientos_con_otras_palabras() {
    let (_, mut v) = patio_grande();
    v.push(Vehiculo { id: 40, nombre: "Chevrolet Spark".into(), anio: Some(2012), precio: Some(5000), estado: "vendido".into(), salio_en: Some(DE_TARDE - 86_400), ..Default::default() });
    let di = |l: &[&str]| de_tarde(l, l.iter().all(|x| x.starts_with("C:")), &[], &v, &[]);
    let mut mal = vec![];
    let mut mira = |l: &[&str], bien: &dyn Fn(&Contestacion) -> bool| {
        let c = di(l);
        if !bien(&c) {
            mal.push(format!("{l:?} -> {} {:?} {:?} {:?}", c.texto.replace('\n', " "), c.adjunto, c.omitida, c.ayuda));
        }
    };
    let ese = |c: &Contestacion, id: i64| matches!(&c.adjunto, Some(Adjunto::Vehiculo(i)) if *i == id);
    // Cuánto, sin haberle dicho el precio: el precio. Después, se conversa.
    for t in ["la captiva a cuánto me la deja", "el corsa en cuánto lo deja?", "a cómo me da el golf"] {
        mira(&[&format!("C: {t}")], &|c| matches!(c.adjunto, Some(Adjunto::Vehiculo(_))));
    }
    mira(&["C: cuánto el golf", "O: Volkswagen Golf 1.8 1991 · $3.860", "C: y en cuánto me lo deja"], &|c| c.texto.contains("conversamos") || c.texto.contains("manito"));
    mira(&["C: cuánto es lo último de la captiva"], &|c| c.texto.contains("conversamos") || c.texto.contains("manito"));
    mira(&["C: en cuanto lo deja"], &|c| c.texto.contains("cuál"));
    for t in ["de contado cuánto el forsa", "cuánto el forsa de contado", "el forsa en efectivo cuánto me sale"] {
        mira(&[&format!("C: {t}")], &|c| ese(c, 8) || c.texto.contains("4.480"));
    }
    for t in ["aceptan carro como entrada", "reciben una moto como entrada?", "mi carro por el sentra y le pongo la diferencia", "mi moto por el corsa", "tengo un spark 2012 y le doy encima dos mil por la captiva", "tengo un spark y le doy dos mil encima"] {
        mira(&[&format!("C: {t}")], &|c| !c.texto.contains("vendió") && !c.texto.contains("contado") && (c.texto.contains("fotos") || c.texto.contains("parte de pago")));
    }
    for t in ["me baja algo del forsa", "bajan un poquito el forsa?", "el forsa en 4000 le doy", "por el forsa a 4 mil le compro"] {
        mira(&[&format!("C: {t}")], &|c| ["conversamos", "manito", "patio", "poquito", "Ven"].iter().any(|x| c.texto.contains(x)) && !matches!(c.adjunto, Some(Adjunto::Vehiculo(_))));
    }
    for t in ["cómo se hace el papeleo", "entregan con todo legal", "está todo en regla?"] {
        mira(&[&format!("C: {t}")], &|c| c.texto.contains("papeles"));
    }
    for t in ["reciben diners", "puedo pagar con visa", "aceptan mastercard?"] {
        mira(&[&format!("C: {t}")], &|c| c.texto.contains("tarjeta"));
    }
    for t in ["esto es real?", "es en serio?", "son reales?"] {
        mira(&[&format!("C: {t}")], &|c| c.texto.contains("mecánico"));
    }
    for (t, id) in [("un carro pequeño", 7), ("algo chiquito para la ciudad", 7), ("algo familiar grande", 16), ("busco uno amplio de 7 pasajeros", 16)] {
        mira(&[&format!("C: {t}")], &|c| matches!(&c.adjunto, Some(Adjunto::Opciones(x)) if x.len() <= 5 && x.contains(&id)));
    }
    mira(&["C: me alcanza con 5 mil?"], &|c| matches!(c.adjunto, Some(Adjunto::Opciones(_))));
    mira(&["C: hay que hacer contrato?"], &|c| c.pregunta.is_some() || c.texto.contains("papeles"));
    // Lo que ya se entendía sigue igual.
    mira(&["C: tienen financiamiento con entrada?"], &|c| c.texto.contains("contado"));
    mira(&["C: cómo está de caja el golf"], &|c| c.texto.contains("prob") || c.texto.contains("revis"));
    mira(&["C: me interesa la captiva", "O: Con gusto, ven a verla", "C: este sábado no puedo, trabajo todo el día"], &|c| !c.texto.contains("te espero el sábado"));
    assert!(mal.is_empty(), "{} mal:\n{}", mal.len(), mal.join("\n"));
}

/// La decimotercera tanda (25-dic): charlas enteras. Lo que falló, y lo que el revisor dio por bueno y leyéndolo no lo era.
#[test]
fn charlas_enteras_del_saludo_a_la_cita() {
    let (_, mut v) = patio_grande();
    for x in &mut v {
        if x.id == 22 { x.transmision = Some("Automática".into()); }
    }
    let di = |l: &[&str]| de_tarde(l, l.iter().all(|x| x.starts_with("C:")), &[], &v, &[]);
    let mut mal = vec![];
    let mut mira = |l: &[&str], bien: &dyn Fn(&Contestacion) -> bool| {
        let c = di(l);
        if !bien(&c) {
            mal.push(format!("{l:?} -> {} {:?} {:?} {:?}", c.texto.replace('\n', " "), c.adjunto, c.omitida, c.ayuda));
        }
    };
    for t in ["buenas tengo un aveo 2008 lo quiero cambiar", "tengo una moto la quiero cambiar", "quiero cambiar mi carro"] {
        mira(&[&format!("C: {t}")], &|c| c.texto.contains("parte de pago") && c.texto.contains("fotos"));
    }
    for t in ["hace kredito?", "ase kredito", "dan kreditos"] {
        mira(&[&format!("C: {t}")], &|c| c.texto.contains("contado"));
    }
    let dos = ["C: hola", "O: Suzuki Forsa 1989 · $4.480", "O: Chevrolet Captiva Sport 2007 · $8.820"];
    let con = |t: &str| { let mut l: Vec<String> = dos.iter().map(|x| (*x).to_owned()).collect(); l.push(format!("C: {t}")); l };
    for t in ["cual es mas nuevo", "cual de los dos es mas nuevo?", "el mas nuevo"] {
        let l = con(t);
        mira(&l.iter().map(String::as_str).collect::<Vec<_>>(), &|c| matches!(c.adjunto, Some(Adjunto::Vehiculo(22))) || c.texto.contains("Captiva"));
    }
    for t in ["que diferencia hay entre el forsa y la captiva", "compáreme el forsa con la captiva", "en qué se diferencian?"] {
        let l = con(t);
        mira(&l.iter().map(String::as_str).collect::<Vec<_>>(), &|c| c.texto.contains("más nuevo") && c.texto.contains("económico"));
    }
    let l = con("algo automatico");
    mira(&l.iter().map(String::as_str).collect::<Vec<_>>(), &|c| matches!(&c.adjunto, Some(Adjunto::Opciones(v)) if v.contains(&22)) || matches!(c.adjunto, Some(Adjunto::Vehiculo(22))));
    // Pregunta por uno, aunque se le acaben de mostrar otros.
    let l = con("el sentra es bueno?");
    mira(&l.iter().map(String::as_str).collect::<Vec<_>>(), &|c| !c.texto.contains("Captiva") && !c.texto.contains("Forsa"));
    mira(&["C: me interesa la captiva", "O: Chevrolet Captiva Sport 2007 · $8.820", "C: me la tiene lista para el lunes"], &|c| c.texto.contains("lunes") && c.cita.is_some());
    // Uno con su número y el otro con su nombre, en el primer mensaje.
    {
        let n = |a: &str| format!("C: {a}");
        for t in ["que diferencia hay entre el 206 y el forsa", "compáreme el forsa con el 206"] {
            mira(&[&n(t)], &|c| c.texto.contains("206") && c.texto.contains("Forsa"));
        }
    }
    // Se le dijo que era solo de contado y pregunta dónde queda, mal escrito.
    for t in ["i onde kedan", "aonde es", "onde keda el patio"] {
        mira(&["C: me interesa la captiva", "O: Chevrolet Captiva Sport 2007 · $8.820", &format!("C: {t}")], &|c| c.texto.contains("6 de Diciembre") || c.texto.contains("stamos en") || c.texto.contains("{direccion}"));
    }
    mira(&["C: la verdad no se quiero un carro para ir al trabajo"], &|c| c.texto.contains("uánto"));
    assert!(mal.is_empty(), "{} mal:\n{}", mal.len(), mal.join("\n"));
}

/// La tanda T (26-dic): el día que no puede tomado como uno de los que propone, quien ya sale para acá sin dirección, y lo que se preguntaba dos veces. Con otras palabras.
#[test]
fn lo_que_la_tanda_t_encontro_se_entiende() {
    let (_, v) = patio_grande();
    let di = |l: &[&str]| de_tarde(l, l.iter().all(|x| x.starts_with("C:")), &[], &v, &[]);
    let mut mal = vec![];
    let mut mira = |l: &[&str], bien: &dyn Fn(&Contestacion) -> bool| {
        let c = di(l);
        if !bien(&c) {
            mal.push(format!("{l:?} -> {} {:?} {:?} {:?} {:?} {:?}", c.texto.replace('\n', " "), c.adjunto, c.cita, c.otros, c.omitida, c.ayuda));
        }
    };
    let hoy = (DE_TARDE - 5 * 3600) / 86_400;
    let nombre = |d: i64| ["jueves", "viernes", "sabado", "domingo", "lunes", "martes", "miercoles"][(d % 7) as usize];
    let en_tres = nombre(hoy + 3);
    for t in [format!("mejor el {en_tres}, manana trabajo"), format!("manana no puedo, voy el {en_tres}"), format!("puedo ir el {en_tres} porque manana tengo turno")] {
        mira(&["C: el sentra", "F: Nissan Sentra 1.6 M/T 2003 · $7.580", "O: ¿Qué día vienes a verlo?", &format!("C: {t}")], &|c| c.cita.is_some_and(|x| x.0 == hoy + 3) && c.otros.is_empty());
    }
    // Con la visita ya puesta para mañana: se cambia, no se queda en los dos ni callado.
    let manana = DE_TARDE + 20 * 3600;
    for t in [format!("mejor el {en_tres}, manana trabajo"), format!("se me complico, prefiero el {en_tres}"), format!("no voy a poder manana, que sea el {en_tres}")] {
        let c = contesta_a(DE_TARDE, &["C: voy manana a ver el sentra", "O: Perfecto, te espero mañana. Atiendo de 8:30 a 17:30", &format!("C: {t}")], 60, Some((manana, true)), &[], &v, &[], None);
        assert!(c.cita.is_some_and(|x| x.0 == hoy + 3) && c.otros.is_empty() && !c.texto.is_empty(), "{t}: {c:?}");
    }
    for t in ["ya estoy saliendo para alla a ver el sentra", "salgo para alla ahorita"] {
        mira(&["C: atienden a esta hora?", "O: Sí, atiendo de 8:30 a 17:30", &format!("C: {t}")], &|c| c.aviso.as_deref().is_some_and(|a| a.contains("Ya viene")));
    }
    mira(&["C: recibe carro en parte de pago?", "O: Te puedo recibir un carro o una moto en parte de pago, lo evaluamos aquí en el patio", "C: yo tengo un spark 2003"], &|c| c.texto.contains("parte de pago") && c.texto.contains("fotos") && !c.texto.contains("ayudo a venderlo"));
    for t in ["les escribi el jueves y no me respondieron", "nunca me contestaron", "me dejaron en visto"] {
        mira(&[&format!("C: {t}")], &|c| c.texto.contains("Disculpa"));
    }
    for t in ["somos 7 en la familia que carro me sirve", "para una familia numerosa que tiene"] {
        mira(&[&format!("C: {t}")], &|c| matches!(&c.adjunto, Some(Adjunto::Opciones(x)) if x.contains(&16)));
    }
    let sentra = ["C: el sentra", "I: Nissan Sentra 1.6 M/T 2003 · $7.580"];
    mira(&[&sentra[..], &["C: esta en buen estado? no quisiera ir de gana"]].concat(), &|c| c.texto.contains("te confirmo") && c.ayuda.is_some());
    mira(&[&sentra[..], &["C: le doy 6000", "O: El precio es de $7.580. Lo conversamos aquí viéndolo", "C: sin tantas vueltas, si o no"]].concat(), &|c| c.texto.contains("7.580"));
    mira(&[&sentra[..], &["C: no esta muy viejito?"]].concat(), &|c| c.texto.contains("2003"));
    assert!(mal.is_empty(), "{} mal:\n{}", mal.len(), mal.join("\n"));
}

/// La tanda V (26-dic): lo general. Con lo primero que escribe nunca se calla, y todo el catálogo solo va a quien lo pide.
#[test]
fn ni_callado_ni_todo_el_catalogo_sin_pedirlo() {
    let (_, v) = patio_grande();
    let di = |l: &[&str]| de_tarde(l, l.iter().all(|x| x.starts_with("C:")), &[], &v, &[]);
    let mut mal = vec![];
    let mut mira = |l: &[&str], bien: &dyn Fn(&Contestacion) -> bool| {
        let c = di(l);
        if !bien(&c) {
            mal.push(format!("{l:?} -> {} {:?} {:?} {:?} {:?}", c.texto.replace('\n', " "), c.adjunto, c.omitida, c.ayuda, c.aviso));
        }
    };
    let todo = |c: &Contestacion| matches!(c.adjunto, Some(Adjunto::Catalogo | Adjunto::Todas));
    // Lo primero que escribe, aunque no se entienda.
    for t in ["mi vecino me conto de ustedes", "ando con un problema en la casa", "le escribia por lo de la otra vez", "vi pasar el carro ayer por la avenida"] {
        mira(&[&format!("C: {t}")], &|c| !c.texto.is_empty() && !todo(c));
    }
    for t in ["gracias por la info", "buenas tardes, muchas gracias"] {
        mira(&[&format!("C: {t}")], &|c| c.texto.contains("en qué te ayudo"));
    }
    // La tanda W (26-dic), con otras palabras.
    mira(&["C: como llego", "O: Estamos en El Inca, al norte de Quito", "O: ¿Qué día vienes?", "C: arranco ahorita"], &|c| !c.texto.is_empty());
    mira(&["C: ese lada ya no me interesa", "C: tiene alguna camioneta?"], &|c| c.adjunto.is_some());
    mira(&["C: el twingo", "I: Renault Twingo 1.2 1998 · $3.990", "C: trae llanta de emergencia?"], &|c| !c.texto.is_empty() && !c.texto.contains("No te entendí"));
    mira(&["C: el twingo", "I: Renault Twingo 1.2 1998 · $3.990", "C: y si a la semana se me dana?"], &|c| c.texto.contains("mecánico"));
    mira(&["C: el twingo", "I: Renault Twingo 1.2 1998 · $3.990", "C: podemos hacer una videollamada para verlo?"], &|c| c.ayuda.is_some() && c.texto.contains("video"));
    mira(&["C: el twingo y el sentra", "I: Renault Twingo 1.2 1998 · $3.990", "I: Nissan Sentra 1.6 M/T 2003 · $7.580", "C: cual tiene los repuestos mas economicos?"], &|c| !c.texto.contains("más económico es"));
    // La tanda X (26-dic), con otras palabras.
    for t in ["buenas, estaba viendo el marketplace", "vi su anuncio en marketplace"] {
        mira(&[&format!("C: {t}")], &|c| !todo(c) && c.texto.contains('?'));
    }
    mira(&["C: el traspaso donde lo hacen", "O: Tengo los papeles firmados y el traspaso queda a tu nombre", "C: y en cuanto tiempo sale?"], &|c| c.aviso.as_deref().is_some_and(|a| a.contains("traspaso")));
    mira(&["C: el twingo", "I: Renault Twingo 1.2 1998 · $3.990", "O: Listo, ahorita lo grabo y te lo mando", "C: ok quedo pendiente"], &|c| c.texto.contains("apenas lo tenga"));
    mira(&["C: reciben tarjeta", "O: Sí, y al cancelar con tarjeta lo difiere con el banco", "C: hasta cuantas cuotas?"], &|c| c.aviso.as_deref().is_some_and(|a| a.contains("difiere")));
    mira(&["C: el twingo", "I: Renault Twingo 1.2 1998 · $3.990", "C: y si viene otro y se lo lleva primero?"], &|c| c.texto.contains("reserva"));
    mira(&["C: iba a pasar hoy por el twingo pero se me daño la llanta"], &|c| c.cita.is_none() && !c.texto.is_empty());
    mira(&["C: algo para hacer entregas que aguante carga"], &|c| c.adjunto.is_some() && !todo(c));
    mira(&["C: vendo mi corsa 2004", "O: Con gusto te ayudo. Mándame fotos, el año y el kilometraje", "C: esta botado, no prende"], &|c| c.texto.contains("grúa"));
    mira(&["C: uno donde quepan mis cuatro hijos?"], &|c| !c.texto.is_empty() && !c.texto.contains("No te entendí"));
    // Todo el catálogo, no.
    for t in ["antes de pagar tengo que probarlo bien", "primero lo pruebo", "quisiera revisarlo con calma"] {
        mira(&["C: aceptan deposito?", "O: Sí, también por transferencia o depósito", &format!("C: {t}")], &|c| !todo(c) && !c.texto.is_empty());
    }
    mira(&["C: tiene camionetas de doble cabina?"], &|c| !todo(c));
    // Y a quien lo pide, sí.
    for t in ["que carros tiene?", "paseme el catalogo", "que tiene disponible"] {
        mira(&[&format!("C: {t}")], &|c| todo(c));
    }
    let twingo = ["C: el twingo", "I: Renault Twingo 1.2 1998 · $3.990"];
    let tras = |t: &str| vec![twingo[0].to_owned(), twingo[1].to_owned(), format!("C: {t}")];
    fn r(l: &[String]) -> Vec<&str> { l.iter().map(String::as_str).collect() }
    mira(&["C: el sentra", "I: Nissan Sentra 1.6 M/T 2003 · $7.580", "C: gasta bastante gasolina?"], &|c| c.texto.contains("motor 1.6"));
    mira(&["C: fotos del twingo", "I: Renault Twingo 1.2 1998 · $3.990", "C: y del tablero?"], &|c| c.ayuda.as_deref().or(c.aviso.as_deref()).is_some_and(|a| a.contains("fotos")));
    mira(&["C: por que cobran tan caro por carros viejos"], &|c| c.texto.contains("De cuál"));
    mira(&["C: cuanto me cobra por el twingo y el sentra, me llevo los dos"], &|c| c.texto.contains("Juntos serían"));
    mira(&r(&tras("ha tenido algun choque?")), &|c| !c.texto.is_empty());
    mira(&["C: el twingo", "I: Renault Twingo 1.2 1998 · $3.990", "C: ha tenido algun choque?", "O: Ven a revisarlo con calma, lo probamos y trae a tu mecánico, sin compromiso", "C: pero digame la verdad"], &|c| c.ayuda.is_some());
    mira(&["C: no conozco nada de carros, que me aconseja para empezar"], &|c| c.texto.contains("cuánto tienes pensado"));
    // Ya dijo cuánto pide por la suya.
    mira(&["C: le doy mi moto suzuki 2018 en parte de pago del twingo", "O: Sí te la recibo en parte de pago, o te ayudo a venderla si prefieres. Mándame fotos, el año, el kilometraje y si está al día", "C: la moto vale 1700 creo"], &|c| !c.texto.contains("cuánto esperas"));
    assert!(mal.is_empty(), "{} mal:\n{}", mal.len(), mal.join("\n"));
}

/// La tanda U (26-dic). Con otras palabras.
#[test]
fn lo_que_la_tanda_u_encontro_se_entiende() {
    let (_, v) = patio_grande();
    let di = |l: &[&str]| de_tarde(l, l.iter().all(|x| x.starts_with("C:")), &[("traspaso_aparte", "El traspaso es aparte, son $99.")], &v, &[]);
    let mut mal = vec![];
    let mut mira = |l: &[&str], bien: &dyn Fn(&Contestacion) -> bool| {
        let c = di(l);
        if !bien(&c) {
            mal.push(format!("{l:?} -> {} {:?} {:?} {:?} {:?} {:?}", c.texto.replace('\n', " "), c.adjunto, c.cita, c.omitida, c.ayuda, c.aviso));
        }
    };
    let sentra = ["C: el sentra", "I: Nissan Sentra 1.6 M/T 2003 · $7.580"];
    let tras = |t: &str| vec![sentra[0].to_owned(), sentra[1].to_owned(), format!("C: {t}")];
    fn r(l: &[String]) -> Vec<&str> { l.iter().map(String::as_str).collect() }
    for t in ["que pena no pude pasar el otro dia, mi mama estuvo enferma", "no alcance a llegar, se me hizo tarde"] {
        mira(&[&format!("C: {t}")], &|c| c.texto.contains("qué día") || c.texto.contains("aquí te espero"));
        mira(&r(&tras(t)), &|c| !c.texto.is_empty());
    }
    for t in ["le puedo dar la mitad ahorita y el resto en febrero?", "aceptan pagar en dos pagos?", "puedo dar 2000 ahora y lo demas a fin de mes"] {
        mira(&r(&tras(t)), &|c| c.texto.contains("no manejo") && c.texto.contains("reserva"));
    }
    for t in ["puedo sacarlo hasta un taller de confianza?", "me deja llevar el sentra donde un mecanico mio?"] {
        mira(&r(&tras(t)), &|c| c.ayuda.is_some() && c.texto.contains("mecánico"));
    }
    mira(&r(&tras("puedo llevar a mi mecanico?")), &|c| c.ayuda.is_none());
    mira(&r(&tras("y que cubre el precio?")), &|c| c.texto.contains("7.580") && c.texto.contains("$99"));
    mira(&r(&tras("entonces cuanto me saldria todo")), &|c| c.texto.contains("$7.806"));
    mira(&["C: a mi esposo le gusta el twingo pero yo quiero uno mas amplio, que me recomienda"], &|c| matches!(&c.adjunto, Some(Adjunto::Opciones(x)) if x.contains(&16) && !x.contains(&7)));
    mira(&r(&tras("tiene aire acondicionado? y puedo ir hoy a las cinco")), &|c| c.cita.is_some() && (normalizar(&c.texto).contains("aire") || c.texto.contains("dato")));
    // Quince fotos en medio no borran lo que se venía hablando.
    let mut l = vec!["C: recibe carro en parte de pago por el sentra?".to_owned(), "O: Te puedo recibir un carro o una moto en parte de pago, lo evaluamos aquí en el patio".into(), "O: Mándame unas fotos por aquí y te confirmo cuánto te ofrecen".into()];
    l.extend((0..15).map(|_| "I: Nissan Sentra 1.6 M/T 2003 · $7.580".to_owned()));
    l.push("C: yo tengo un spark 2003".into());
    mira(&r(&l), &|c| !c.texto.contains("ayudo a venderlo") && !c.texto.is_empty());
    // Lo que pide por el suyo no son kilómetros.
    let h = ["C: quiero vender mi spark 2012", "O: Con gusto te ayudo. Mándame unas fotos, el año y el kilometraje", "C: tiene 120 mil km y quiero 6800"];
    let c = di(&h);
    assert!(!format!("{:?}{:?}", c.ayuda, c.aviso).contains("6.800 km"), "{c:?}");
    assert!(mal.is_empty(), "{} mal:\n{}", mal.len(), mal.join("\n"));
}

/// La tanda S (26-dic): se callaba, ponía una cita que nadie pidió y no unía lo que se dice a medias. Con otras palabras, que no son las de la tanda.
#[test]
fn lo_que_se_dice_a_medias_no_queda_sin_respuesta() {
    let (_, v) = patio_grande();
    let di = |l: &[&str]| de_tarde(l, l.iter().all(|x| x.starts_with("C:")), &[], &v, &[]);
    let mut mal = vec![];
    let mut mira = |l: &[&str], bien: &dyn Fn(&Contestacion) -> bool| {
        let c = di(l);
        if c.texto.is_empty() || !bien(&c) {
            mal.push(format!("{l:?} -> {} {:?} {:?} {:?} {:?}", c.texto.replace('\n', " "), c.adjunto, c.cita, c.omitida, c.ayuda));
        }
    };
    let sentra = ["C: el sentra", "F: Nissan Sentra 1.6 M/T 2003 · $7.580", "O: Te ayudo con un descuento, ven a verlo hoy"];
    let tras = |t: &str| { let mut l: Vec<String> = sentra.iter().map(|x| (*x).to_owned()).collect(); l.push(format!("C: {t}")); l };
    fn r(l: &[String]) -> Vec<&str> { l.iter().map(String::as_str).collect() }
    // Agradecer no es quedar en venir.
    for t in ["ya muchisimas gracias", "ok gracias", "bueno muchas gracias", "listo gracias señor"] {
        mira(&r(&tras(t)), &|c| c.cita.is_none());
    }
    for t in ["ok dele, gracias", "ya voy, gracias", "ok"] {
        mira(&r(&tras(t)), &|c| c.cita.is_some());
    }
    // Cómo está: se contesta.
    for t in ["y arranca bien?", "oiga y prende normal?", "camina bien?", "donde lo pruebo", "ya, si me gusta, y donde lo miro"] {
        mira(&r(&tras(t)), &|c| !c.texto.contains("No te entendí") && !c.texto.contains("Cualquier duda"));
    }
    mira(&r(&tras("cuanto sale con la matricula y sin la matricula")), &|c| c.texto.contains("$7.580") && c.texto.contains("$7.806"));
    // Dice cómo es, sin nombrarlo.
    mira(&["C: hola", "I: Ahí van todos", "C: el de la camionetita"], &|c| matches!(c.adjunto, Some(Adjunto::Vehiculo(3) | Adjunto::Opciones(_))));
    mira(&["C: buenos dias disculpe que le moleste, el auto rojo que tiene publicado en la foto sigue disponible"], &|c| matches!(&c.adjunto, Some(Adjunto::Opciones(x)) if x[..] == [3, 9, 14]));
    mira(&["C: el carrito amarillo todavia lo tiene?"], &|c| matches!(c.adjunto, Some(Adjunto::Vehiculo(7) | Adjunto::Fotos(_))));
    // Cuánto tiene, como se habla.
    mira(&["C: algo para mi hermana que no sea muy grande", "O: Mira, tengo estos:", "O: ¿Hasta cuánto tienes pensado?", "C: unos cuatro y medio por ahi"], &|c| matches!(c.adjunto, Some(Adjunto::Opciones(_))));
    // Parecido y que cueste menos.
    mira(&r(&tras("no pues esta carisimo, algo parecido pero mas economico")), &|c| matches!(&c.adjunto, Some(Adjunto::Opciones(x)) if !x.is_empty() && !x.contains(&18)));
    // Una foto de quien atiende.
    for t in ["me puede mandar una foto suya para ver que es de verdad", "mandeme foto del local"] {
        mira(&r(&tras(t)), &|c| c.aviso.as_deref().is_some_and(|a| a.contains("foto tuya")) && !c.texto.contains("De cuál"));
    }
    // Primero vende el suyo.
    let suyo = "C: me gusta el sentra pero tengo que vender el mio primero";
    mira(&[suyo], &|c| c.texto.contains("parte de pago") && c.texto.contains("fotos"));
    mira(&[suyo, "O: No hace falta venderlo antes: te lo recibo en parte de pago por el Nissan Sentra, o te ayudo a venderlo aquí.", "O: Mándame unas fotos y cuéntame la marca y el modelo, el año.", "C: es un aveo del 2009 bien cuidadito"], &|c| !c.texto.contains("no me queda") && !c.texto.contains("te aviso"));
    mira(&["C: tiene peugeot?", "I: Peugeot Break 306 XR 1.6 1998 · $6.030", "I: Peugeot Berlina 206 XT 5P 1.6 1999 · $6.340", "C: y de esos cual es mas bueno"], &|c| c.texto.contains("306") || c.texto.contains("206"));
    // Lo quiere apartado y de ese modelo hay dos: se le pregunta cuál de los dos, no «¿cuál de todos?».
    mira(&["C: el lunes no pude pasar a ver el lada, se me complico", "O: Con gusto. Dime qué día vienes y te espero", "C: lo quiero reservar"], &|c| c.texto.contains("Lada 21043") && c.texto.contains("Niva"));
    // Lo que no quiere también dice qué busca.
    for t in ["algo para aprender a manejar, nada grande", "que no sea muy grande por favor"] {
        mira(&[&format!("C: {t}")], &|c| matches!(&c.adjunto, Some(Adjunto::Opciones(x)) if x.contains(&7) && !x.contains(&22) && !x.contains(&16)));
    }
    // De los blancos que vio, el que es furgoneta.
    mira(&["C: carros blancos", "I: Suzuki Forsa 1993 · $4.480", "I: Fiat Fiorino Fire 1.3 2005 · $8.200", "C: el de la furgonetita"], &|c| matches!(c.adjunto, Some(Adjunto::Vehiculo(20))));
    // De uno se sabe y del otro no.
    mira(&["C: algo de trabajo", "I: Changan Q20 1995 · $5.100", "I: Chevrolet Cheyenne 4X4 1988 · $2.930", "C: esos tienen doble traccion?"], &|c| c.texto.contains("Cheyenne es 4x4") && !c.texto.contains("Ese dato"));
    // Hoy es ese día: «¿te espero hoy?» … «a las cuatro» es hoy.
    let hoy = (DE_TARDE - 5 * 3600) / 86_400;
    let dia = ["jueves", "viernes", "sabado", "domingo", "lunes", "martes", "miercoles"][(hoy % 7) as usize];
    mira(&[&format!("C: abren el {dia}?"), "O: Sí, atiendo de 8:30 a 17:30", "O: ¿Te espero hoy?", "C: listo a las cinco estoy ahi"], &|c| c.cita.is_some_and(|x| x.0 == hoy));
    mira(&[&format!("C: abren el {dia}?"), "O: Sí, atiendo de 8:30 a 17:30", "O: ¿Te espero hoy?", "C: hasta que hora", "O: Todos los días de 8:30 a 17:30", "C: ya a las cinco llego"], &|c| c.cita.is_some_and(|x| x.0 == hoy));
    assert!(mal.is_empty(), "{} mal:\n{}", mal.len(), mal.join("\n"));
}

/// Lo difícil (décima tanda, 25-dic): señala sin nombrar, pone condiciones, nombra dos, cuenta lo que le pasó.
#[test]
fn une_lo_que_dice_con_lo_que_ya_vio() {
    let (_, v) = patio_grande();
    let di = |l: &[&str]| de_tarde(l, l.iter().all(|x| x.starts_with("C:")), &[], &v, &[]);
    let mut mal = vec![];
    let mut mira = |l: &[&str], bien: &dyn Fn(&Contestacion) -> bool| {
        let c = di(l);
        if !bien(&c) {
            mal.push(format!("{l:?} -> {} {:?} {:?} {:?}", c.texto.replace('\n', " "), c.adjunto, c.omitida, c.ayuda));
        }
    };
    let ese = |c: &Contestacion, id: i64| matches!(&c.adjunto, Some(Adjunto::Vehiculo(i)) if *i == id) || matches!(&c.adjunto, Some(Adjunto::Fotos(x)) if x[..] == [id]);
    let peugeots = ["C: tiene peugeot?", "I: Peugeot Break 306 XR 1.6 1998 · $6.030", "I: Peugeot Berlina 206 XT 5P 1.6 1999 · $6.340"];
    for (t, id) in [("el más barato", 13), ("y el más económico?", 13), ("me gusta el más nuevo", 14), ("el más caro de los dos", 14), ("mejor el más barato de esos", 13)] {
        mira(&[peugeots[0], peugeots[1], peugeots[2], &format!("C: {t}")], &|c| ese(c, id));
    }
    // Sin haberle enseñado varios, busca uno económico.
    mira(&["C: el más barato"], &|c| matches!(c.adjunto, Some(Adjunto::Opciones(_))));
    for t in ["precio del 306 y del 206", "cuánto el 306 y el 206?", "el 206 y el 306 cuánto cuestan"] {
        mira(&[&format!("C: {t}")], &|c| c.texto.contains("6.030") && c.texto.contains("6.340") || matches!(&c.adjunto, Some(Adjunto::Opciones(x)) if x.len() == 2));
    }
    let vio = ["C: hola el accent sigue", "O: Sí, sigue disponible: Hyundai Accent 1.5 1997 · $5.720"];
    for t in ["si me baja unos 300 voy hoy mismo", "si me rebaja un poco voy mañana", "voy hoy si me hace un descuento", "si me descuenta algo cerramos"] {
        mira(&[vio[0], vio[1], &format!("C: {t}")], &|c| (c.texto.contains("conversamos") || c.texto.contains("manito")) && c.cita.is_none());
    }
    for t in ["ya me pagaron ahora si puedo", "ya tengo la plata", "ya me salió el préstamo", "ya vendí el mío"] {
        mira(&[vio[0], vio[1], &format!("C: {t}")], &|c| c.texto.contains('?') && c.omitida.is_none());
    }
    for t in ["me interesa la fiorino pero la última vez me estafaron por internet", "quiero el golf pero una vez me engañaron en otro patio", "me da miedo, ya una vez me robaron por facebook"] {
        mira(&[&format!("C: {t}")], &|c| c.texto.contains("mecánico"));
    }
    // Reclamarnos a nosotros es de una persona.
    mira(&["C: ustedes me estafaron"], &|c| c.texto.is_empty());
    mira(&["C: oiga y el", "O: ¿Qué carrito buscas?", "C: jeep"], &|c| ese(c, 24));
    mira(&["C: jeep"], &|c| ese(c, 24));
    mira(&["C: me gusta el jeep", "O: Jeep Patriot 4X4 2009 · $9.440", "C: que tal sale"], &|c| c.texto.contains("sincero"));
    mira(&["C: cuánto el infinity", "O: Infinity FX35 2008 · $9.130", "C: uuu por eso me compro dos"], &|c| c.omitida.is_none());
    mira(&["C: el carro ese que tiene a 9440 es manual?"], &|c| ese(c, 24) || c.texto.to_lowercase().contains("manual") || c.pregunta.is_some());
    mira(&["C: mire le cuento yo tengo cinco mil dolares ahorrados y mi esposa quiere automático pero yo prefiero manual por los repuestos usted que me aconseja"], &|c| c.omitida.is_none());
    mira(&["C: tengo un spark 2012 y le doy encima dos mil por la captiva"], &|c| !c.texto.contains("vendió") && !c.texto.contains("no tengo") && !c.texto.is_empty());
    mira(&["C: me interesa la captiva", "O: Con gusto, ven a verla", "C: si salgo temprano del trabajo el sábado paso"], &|c| c.texto.to_lowercase().contains("sábado"));
    mira(&["C: me interesa la captiva", "O: Con gusto, ven a verla", "C: y si me gusta me la puedo llevar ese rato?"], &|c| c.pregunta.is_some() || c.texto.contains("papeles"));
    assert!(mal.is_empty(), "{} mal:\n{}", mal.len(), mal.join("\n"));
}

/// La decimocuarta tanda (25-dic): quien se corrige, niega, suma o señala lo que ya se dijo.
#[test]
fn razona_con_lo_que_se_venia_hablando() {
    let (_, mut v) = patio_grande();
    for x in v.iter_mut().filter(|x| x.transmision.is_none()) {
        x.transmision = Some(if x.id == 22 { "Automática" } else { "Manual" }.into());
    }
    let di = |l: &[&str]| de_tarde(l, l.iter().all(|x| x.starts_with("C:")), &[], &v, &[]);
    let nombre = |c: &Contestacion| match &c.adjunto {
        Some(Adjunto::Vehiculo(i)) => vec![*i],
        Some(Adjunto::Opciones(x) | Adjunto::Fotos(x)) => x.clone(),
        _ => vec![],
    }
    .iter()
    .filter_map(|i| v.iter().find(|x| x.id == *i))
    .map(|x| x.nombre.clone())
    .collect::<Vec<_>>()
    .join(", ");
    let mut mal = vec![];
    let mut mira = |l: &[&str], bien: &dyn Fn(&Contestacion, &str) -> bool| {
        let c = di(l);
        let n = nombre(&c);
        if !bien(&c, &n) {
            mal.push(format!("{l:?} -> {} [{n}] {:?} {:?} {:?}", c.texto.replace('\n', " "), c.adjunto, c.omitida, c.ayuda));
        }
    };
    // Se corrige.
    for t in ["perdon la captiva no, el forsa", "no quiero la captiva, quiero el forsa", "en vez de la captiva el forsa"] {
        mira(&["C: me interesa la captiva", "O: Chevrolet Captiva Sport 2007 · $8.820", &format!("C: {t}")], &|c, n| n.contains("Forsa") || c.texto.contains("Forsa"));
    }
    // No le gusta: otros.
    mira(&["C: algo de 5000", "O: Suzuki Forsa 1989 · $4.480", "O: ¿Cuál te gusta más?", "C: el forsa no me gusta"], &|_, n| !n.is_empty() && !n.contains("Forsa"));
    // Suma y vuelve a preguntar con eso.
    let h = ["C: tengo 2 mil ahorita y en enero me pagan 3 mil mas", "O: Mira, estos carritos son los que mejor te quedan:", "C: entonces cual me alcanza en enero"];
    mira(&h, &|c, n| !n.is_empty() || matches!(c.adjunto, Some(Adjunto::Economicos(_))));
    // Dos al frente, y de uno falta el motor: no se inventa cuál gasta menos.
    let dos = ["C: yo quiero la captiva pero mi esposa prefiere el forsa", "O: Chevrolet Captiva Sport 2007 · $8.820", "O: Suzuki Forsa 1989 · $4.480"];
    mira(&[&dos[..], &["C: cual gasta menos de los dos"]].concat(), &|c, _| c.pregunta.is_some() && !c.texto.contains("menos gasta"));
    mira(&[&dos[..], &["C: cual gasta menos de los dos", "O: Ese dato te lo confirmo enseguida.", "C: y cual es mas barato"]].concat(), &|c, _| c.texto.contains("Forsa"));
    // Se corrigió, y dos mensajes después sigue hablando del segundo.
    mira(&["C: me interesa la captiva", "O: Chevrolet Captiva Sport 2007 · $8.820", "C: perdon la captiva no, el forsa", "O: Suzuki Forsa 1989 · $4.480", "C: ese que año es", "O: Es 1989", "C: y cuanto me dijo que vale"], &|c, n| n.contains("Forsa") || c.texto.contains("4.480"));
    // Un dato que falta, después de otro que faltaba.
    for t in ["tiene vidrios electricos?", "le prende el check engine?", "es original o esta modificado"] {
        mira(&["C: me interesa la captiva", "O: Chevrolet Captiva Sport 2007 · $8.820", "C: tiene bolsas de aire?", "O: Ese dato te lo confirmo enseguida.", &format!("C: {t}")], &|c, _| c.pregunta.is_some() && c.omitida.is_none());
    }
    // «Ese», el que se le acaba de decir.
    mira(&["C: algo de 5000", "O: Suzuki Forsa 1989 · $4.480", "O: Volkswagen Golf GL 1995 · $4.000", "C: de esos cual es mas nuevo", "O: De esos, el más nuevo es el Volkswagen Golf 1995.", "C: ese me gusta, cuando puedo ir"], &|c, n| !matches!(c.adjunto, Some(Adjunto::Todas | Adjunto::Catalogo)) && !n.contains("Forsa") && (c.texto.contains("hoy") || c.texto.contains("día")));
    mira(&["C: gasolina que no trague mucho"], &|c, n| !n.is_empty() || c.texto.contains("uánto"));
    mira(&["C: busco carro pero que no sea automatico"], &|c, _| !matches!(c.adjunto, Some(Adjunto::Todas | Adjunto::Catalogo)));
    // Un pago que se atrasa: lo decide el dueño, y no se le pregunta qué carro busca.
    for t in ["buenas tardes tengo un problema con el pago del miércoles, en la oficina nos informan que nos van a cancelar hasta fin de mes y no sé si me pueda ayudar hasta esa fecha", "tuve un inconveniente con mi sueldo, no voy a poder pagarle este viernes"] {
        mira(&["C: ya le deposité", "O: Listo, estoy al pendiente", &format!("C: {t}")], &|c, _| c.ayuda.is_some() && !c.texto.contains("busca"));
    }
    // Los números del PDF.
    for t in ["deme datos del vehículo 3, 4,5, y 12", "me interesan los números 3 y 7"] {
        mira(&["C: el catálogo por favor", "F: ", "I: Ahí van todos", &format!("C: {t}")], &|c, _| c.texto.contains("modelo") && c.adjunto.is_none());
        mira(&["C: hola buenas tardes", "C: quisiera ver el catálogo de carros", "I: ", &format!("C: {t}"), "C: me interesa"], &|c, _| c.adjunto.is_none() && !c.texto.contains("todos los"));
    }
    // Fotos del que le contó una persona y no está en el catálogo.
    mira(&["C: y ese blanco?", "O: Ese vale 13900", "O: Es 2013 manual", "C: sí, me puede pasar unas fotitos"], &|c, _| c.ayuda.is_some() && !c.texto.contains("De cuál"));
    // Contesta qué moto tiene.
    mira(&["C: cambia por una moto?", "O: Qué moto tienes?", "C: o tal vez algún video", "O: Unos 600 ha de estar", "C: Zonsen 250"], &|c, _| c.ayuda.is_some());
    assert!(mal.is_empty(), "{} mal:\n{}", mal.len(), mal.join("\n"));
}

/// Un cliente real del 25-dic, con otros datos: mandó la captura de un anuncio, la consulta de la placa y corrigió la placa. De principio a fin hablaba del mismo carro, y se le preguntó
/// «¿de qué es?» y «¿qué carrito busca?».
#[test]
fn sabe_de_cual_se_viene_hablando_y_no_lo_vuelve_a_preguntar() {
    const PAGINA: &str = "Consulta y paga las obligaciones vehiculares pendientes\nInformación del vehículo\nplaca\nP3H0123\nAño\n1989\nMarca\nSUZUKI\nModelo\nFORSA\nórdenes de pago generadas\n$ 10.00\n$ 500.16";
    let (_, mut v) = patio_grande();
    for x in v.iter_mut().filter(|x| x.nombre.contains("Forsa")) {
        x.anio = Some(1989);
        x.externo = Some("TSV0123".into());
        x.matricula = Some("Matrícula pagada hasta 2025. Debe $97, que se pagan aparte".into());
    }
    let di = |l: &[&str], letras: Option<&str>| {
        let mut h = historia(l);
        let mut im: Vec<orbita_datos::tratos::Imagen> = letras
            .and_then(|t| h.iter().find(|x| !x.propio && x.tipo == "imagen").map(|x| orbita_datos::tratos::Imagen { mensaje: 1, trato: None, letras: Some(t.into()), fecha: x.fecha }))
            .into_iter()
            .collect();
        crate::fichas_vistas::nombrar(&mut h, &mut im, &v);
        contestar(&Situacion { vehiculos: &v, imagenes: &im, ..situacion_minima(&h) })
    };
    let con_reglas = |l: &[&str]| de_tarde(l, false, &[], &v, &[]);
    let pregunta = |c: &Contestacion| ["qué carrito", "De cuál", "De qué es", "el modelo"].iter().any(|x| c.texto.contains(x));
    let antes = ["C: buenos días me ayuda con información del suzuki", "O: Suzuki Forsa 1989 · $4.480", "C: solo ese suzuki tiene?", "O: Sí está disponible", "O: Si mi amigo es el único Forza que tengo", "O: Ahí le ayudo con un descuentito, cuándo podría venir?"];
    // La consulta de su placa: se le confirma que es ese.
    let c = di(&[&antes[..], &["C: es este el vehiculo?", "F:"]].concat(), Some(PAGINA));
    assert!(c.texto.contains("ese mismo es") && c.texto.contains("$97") && c.aviso.is_some() && !pregunta(&c), "{c:?}");
    // La de otro: no se afirma nada.
    let c = di(&[&antes[..], &["C: es este el vehiculo?", "F:"]].concat(), Some(&PAGINA.replace("FORSA", "VITARA").replace("1989", "1995")));
    assert!(c.texto.contains("revisar esos valores") && !c.texto.contains("mismo es") && c.ayuda.is_some(), "{c:?}");
    // Corrige lo que escribió, o dice algo que no se entiende: se concreta por ese, sin preguntarle cuál.
    let sigue = [&antes[..], &["C: es este el vehiculo?", "O: Si pana", "O: Ese es", "O: Pero es TSV"]].concat();
    let mut mal = vec![];
    for t in ["ah TSV se me fue mal", "perdón me equivoqué al escribir", "ah ya es que lo escribí mal", "y cuanto me dijo que vale", "a ver y ese valor", "ya veo ya", "mmm depende de eso mismo nomas", "y que tal ese"] {
        let dice = format!("C: {t}");
        let l = [&sigue[..], &[&dice]].concat();
        for c in [di(&l, None), con_reglas(&l), super::sostener(&Situacion { vehiculos: &v, ..situacion_minima(&historia(&l)) }, dudar("No queda claro qué pide"))] {
            if pregunta(&c) {
                mal.push(format!("{t} -> {}", c.texto));
            }
        }
    }
    let c = di(&[&sigue[..], &["C: ah TSV se me fue mal"]].concat(), None);
    assert!(c.texto.contains("Forsa"), "{c:?}");
    // Vive en otra ciudad y por eso pide los datos: van los datos, no «qué día viene».
    let c = con_reglas(&["C: buenos días me ayuda con información del suzuki", "O: Suzuki Forsa 1989 · $4.480", "C: solo ese suzuki tiene?", "O: Sí está disponible", "C: soy de otra ciudad por eso quería ver si me ayudaba con información del vehiculo"]);
    if c.adjunto.is_none() && !c.texto.contains("4.480") {
        mal.push(format!("otra ciudad -> {} {:?}", c.texto, c.ayuda));
    }
    // Si busca otro, la pregunta sí hace falta.
    let c = di(&[&sigue[..], &["C: y otro carro no tiene?"]].concat(), None);
    assert!(!c.texto.contains("venir a ver el Suzuki"), "{c:?}");
    assert!(mal.is_empty(), "{}", mal.join("\n"));
}

/// Lo que pidió el dueño el 25-dic: a quien quedó en venir y no se supo de él se le ofrece otro día sin reclamarle; si dice que sí vino, no se le discute, y según lo que cuente sigue
/// por un camino distinto.
#[test]
fn tras_una_visita_sigue_segun_lo_que_cuente() {
    let (_, v) = patio_grande();
    let di = |l: &[&str]| de_tarde(l, false, &[], &v, &[]);
    let preguntas = [
        "O: Muy buenas noches, disculpe que le escriba a esta hora. Pudo venir hoy al patio?",
        "O: Muy buenos días, cómo está? No tuve a nadie que preguntara por mí, quizás se le complicó. No hay problema, qué día le puedo esperar?",
        "O: Buenos días, espero que todo esté bien. Dígame si alguno de estos días le puedo esperar en el patio, así estoy pendiente de usted",
        "O: Qué tal amigo, cuénteme, se acercó al patio?",
    ];
    let inicio = ["C: me interesa el forsa", "O: Suzuki Forsa 1989 · $4.480", "C: voy el jueves"];
    let con = |q: &str, sigue: &[&str]| di(&[&inicio[..], &[q], sigue].concat());
    let mut mal = vec![];
    let mut ve = |t: &str, q: &str, c: &Contestacion, si: &[&str], no: &[&str], vino: bool| {
        if !si.iter().all(|x| c.texto.contains(x)) || no.iter().any(|x| c.texto.contains(x)) || c.vino != vino {
            mal.push(format!("[{}] {t} -> {} {:?} vino={}", q.chars().take(30).collect::<String>(), c.texto, c.omitida, c.vino));
        }
    };
    for q in preguntas {
        for t in ["no amigo si fui", "pero sí fui amigo", "si fui el jueves pero no pregunté por usted", "claro que fui", "yo pasé el jueves por la tarde", "sí estuve ahí", "fui con mi esposa"] {
            ve(t, q, &con(q, &[&format!("C: {t}")]), &["sí viniste", "gracias por confirmarme", "Qué carrito"], &["te atendió", "Qué día"], true);
        }
        for t in ["si fui pero no me gustó ninguno", "sí fui, la verdad ninguno me convenció", "fui pero no era lo que buscaba"] {
            ve(t, q, &con(q, &[&format!("C: {t}")]), &["No hay problema", "avisando"], &["Qué carrito fue"], true);
        }
        ve("nadie", q, &con(q, &["C: si fui pero nadie me atendió"]), &["Disculpa", "pregunta por mí"], &[], true);
        ve("captiva", q, &con(q, &["C: si fui, me gustó la captiva"]), &["Captiva", "precio"], &["Qué carrito fue"], true);
        // No pudo: se le ofrece otro día, sin reclamos.
        for t in ["no pude ir disculpe", "no amigo se me complicó", "tuve que trabajar", "no fui, me salió un viaje"] {
            ve(t, q, &con(q, &[&format!("C: {t}")]), &["qué día"], &["Qué carrito"], false);
        }
        // Pone otro día.
        let c = con(q, &["C: no pude, el lunes voy"]);
        assert!(c.cita.is_some(), "{c:?}");
    }
    // Lo que sigue, turno por turno.
    let vino = [&inicio[..], &[preguntas[1], "C: no amigo sí fui", "O: Qué chévere que sí vino amigo, gracias por confirmarme", "O: Qué carrito fue el que más le gustó? Así veo si quedamos en negocio"]].concat();
    for t in ["ninguno", "ninguno la verdad", "no me gustó ninguno amigo", "la verdad no me convencieron", "no había lo que busco"] {
        ve(t, "cual gusto", &di(&[&vino[..], &[&format!("C: {t}")]].concat()), &["No hay problema", "avisando"], &[], false);
    }
    for t in ["la captiva", "me gustó la captiva", "la captiva estaba bonita"] {
        ve(t, "cual gusto", &di(&[&vino[..], &[&format!("C: {t}")]].concat()), &["Captiva", "Qué día podrías volver"], &[], false);
    }
    let ninguno = [&vino[..], &["C: ninguno", "O: No hay problema amigo. Por ahora no tengo su carrito ideal, pero siempre van llegando otros", "O: Quiere que le vaya avisando cuando lleguen? También los publicamos en Facebook"]].concat();
    for t in ["si por favor", "sí", "claro avíseme", "ya, me avisa"] {
        ve(t, "avisar", &di(&[&ninguno[..], &[&format!("C: {t}")]].concat()), &["apenas lleguen te escribo"], &[], false);
    }
    // Hablar de otra cosa no es haber venido.
    for t in ["ya pasé el comprobante", "fui a otro patio y compré", "no he ido todavía"] {
        let c = di(&[&inicio[..], &[&format!("C: {t}")]].concat());
        ve(t, "sin pregunta", &c, &[], &["sí viniste"], false);
    }
    assert!(mal.is_empty(), "{}", mal.join("\n"));
}

/// Decimoquinta tanda (25-dic), con otras palabras: comentarios cortos sobre el que se le mostró.
#[test]
fn un_comentario_sobre_el_que_se_le_mostro_no_queda_sin_respuesta() {
    let (_, v) = patio_grande();
    let di = |l: &[&str]| de_tarde(l, false, &[], &v, &[]);
    let forsa = ["C: me interesa el forsa", "O: Suzuki Forsa 1989 · $4.480", "O: Lo viene a ver o le cuento más?"];
    let mut mal = vec![];
    for t in ["está bonito", "ta bueno", "de una", "ya entiendo", "ese mismo", "la verdad no sé"] {
        let c = di(&[&forsa[..], &[&format!("C: {t}")]].concat());
        if !c.texto.contains("Forsa") || c.adjunto.is_some() {
            mal.push(format!("{t} -> {} {:?} {:?}", c.texto, c.omitida, c.adjunto));
        }
    }
    let no_se = di(&[&forsa[..], &["C: mmm no sé la verdad"]].concat());
    assert!(no_se.texto.contains("te hace dudar"), "{no_se:?}");
    // Algo personal no se contesta con una venta.
    let c = di(&[&forsa[..], &["C: mi mamá está en el hospital"]].concat());
    assert!(!c.texto.contains("Cuándo podrías"), "{c:?}");
    // El dinero no es un color.
    let c = di(&[&forsa[..], &["C: le llevo la plata completa"]].concat());
    assert!(!matches!(c.adjunto, Some(Adjunto::Opciones(_))), "{c:?}");
    assert!(crate::catalogo::de_color("el corsa plata", "Plateado") && crate::catalogo::de_color("en plata", "Gris") && !crate::catalogo::de_color("le llevo la plata completa", "Gris"));
    assert!(mal.is_empty(), "{}", mal.join("\n"));
}

/// Se quedaba callada cuando el cliente comentaba algo sin preguntar, o cuando la respuesta iba a salir repetida (tanda O, 25-dic). Con lo que se venía hablando se sigue.
#[test]
fn no_deja_hablando_solo_a_quien_comenta_algo() {
    let (_, v) = patio_grande();
    let di = |l: &[&str]| de_tarde(l, false, &[], &v, &[]);
    for m in ["somos 6 en la casa", "mi señora lo quiere para el trabajo", "ahí le aviso a mi primo que sabe", "justo eso andaba buscando para mi hija"] {
        let c = di(&["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860", m_c(m).as_str()]);
        assert!(!c.texto.is_empty(), "{m} -> {c:?}");
        assert!(!c.texto.contains("qué carrito buscas"), "{m} -> {}", c.texto);
    }
    // Lo personal lo ve el dueño: no se le habla de carros.
    let c = di(&["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860", "C: mi hijo está enfermo en el hospital"]);
    assert!(!c.texto.contains("Golf"), "{c:?}");
    for (m, dice) in [("no sé si me entiende", "te entiendo"), ("es el mismo que publicaron ayer", "es el mismo"), ("tengo 3500 en la mano", "poquito")] {
        let c = di(&["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860", m_c(m).as_str()]);
        assert!(c.texto.contains(dice), "{m} -> {c:?}");
    }
    // Le falta mucho: eso no es «súbele un poquito».
    assert!(!di(&["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860", "C: tengo 1000 en la mano"]).texto.contains("poquito"));
}

fn m_c(m: &str) -> String {
    format!("C: {m}")
}

/// Una palabra suelta no decide: «entrada», «papeleo», «barato», «estafaron» en una oración que dice otra cosa (tanda P, 25-dic; el dueño lo pidió varias veces).
#[test]
fn lee_la_oracion_entera_y_no_una_palabra() {
    let (_, v) = patio_grande();
    let visto = ["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860"];
    let di = |m: &str| de_tarde(&[&visto[..], &[m_c(m).as_str()]].concat(), false, &[], &v, &[]);
    let mira = |m: &str, si: &[&str], no: &[&str]| {
        let c = di(m);
        let t = c.texto.to_lowercase();
        assert!(si.is_empty() || si.iter().any(|x| t.contains(x)), "{m} -> {c:?}");
        assert!(!t.is_empty() && !no.iter().any(|x| t.contains(x)), "{m} -> {c:?}");
    };
    for m in ["por la entrada del local se puede dejar la moto?", "en la entrada del patio me espera usted?", "a la entrada hay donde estacionar?"] {
        mira(m, &[], &["contado", "financ", "efectivo"]);
    }
    for m in ["no me importa el tramite sino que me quede botado en la carretera", "no me preocupan los papeles sino que salga malo el motor"] {
        mira(m, &["revis", "prueb", "mecánico"], &["firmados"]);
    }
    for m in ["a mi hermano ya lo engañaron pero a mi una vez me estafaron por facebook", "no pago nada sin probar el carro"] {
        mira(m, &["mecánico"], &["contado"]);
    }
    mira("en otro patio me piden 4300 por uno parecido", &["3.860"], &["no me queda otro"]);
    mira("estuve ayer en el patio y no lo encontré", &["sigue disponible"], &["qué bueno que vin"]);
    mira("el embrague está suave o duro", &["revis", "prob"], &[]);
    // Lo de siempre no cambia: la entrada de dinero es crédito, y los papeles son papeles.
    mira("cuánto es la entrada", &["contado"], &[]);
    mira("y los papeles?", &["papeles"], &[]);
    let c = di("perdón no el golf, el cielo le quería decir");
    assert!(matches!(c.adjunto, Some(Adjunto::Vehiculo(11))), "{c:?}");
    let c = de_tarde(&["C: tiene la jeep?"], true, &[], &v, &[]);
    assert!(matches!(c.adjunto, Some(Adjunto::Vehiculo(24))) && !c.texto.contains("no tengo"), "{c:?}");
}

/// «¿Tiene la Jeep?» decía «no tengo Jeep» con una Patriot en el patio. Con cada carro, por su marca y por su modelo, y de todas las maneras en que se pregunta: nunca se niega
/// uno que está (dueño, 25-dic).
#[test]
fn nunca_dice_que_no_tiene_uno_que_esta_en_el_catalogo() {
    let (lista, v) = patio_grande();
    let (mut mal, mut total) = (vec![], 0);
    for ((nombre, _, dichos), uno) in lista.iter().zip(&v) {
        let marca = nombre.split(' ').next().unwrap().to_lowercase();
        for x in dichos.iter().map(|d| (*d).to_owned()).chain([marca]) {
            for m in [
                format!("tiene la {x}?"), format!("tiene el {x}?"), format!("tienen {x}?"), format!("hay {x}"), format!("tendrá un {x} disponible?"), format!("algún {x} que tenga"), format!("y en {x} qué tiene?"),
                format!("busco {x}"), format!("todavía está la {x}?"), format!("me interesa una {x}"),
            ] {
                total += 1;
                let c = de_tarde(&[m_c(&m).as_str()], true, &[], &v, &[]);
                let niega = ["no tengo", "no me queda", "me llegue"].iter().any(|n| c.texto.to_lowercase().contains(n));
                let van: Vec<i64> = match &c.adjunto { Some(Adjunto::Vehiculo(i)) => vec![*i], Some(Adjunto::Opciones(o)) => o.clone(), _ => vec![] };
                if niega || !(van.contains(&uno.id) || matches!(c.adjunto, Some(Adjunto::Todas | Adjunto::Catalogo)) || c.texto.contains(nombre)) {
                    mal.push(format!("{m} -> {} {:?} {:?}", c.texto.replace('\n', " "), c.adjunto, c.omitida));
                }
            }
        }
    }
    assert!(mal.is_empty(), "{} de {total} mal:\n{}", mal.len(), mal.join("\n"));
    // Lo que de verdad no hay se sigue diciendo.
    assert!(de_tarde(&["C: tiene un kia rio?"], true, &[], &v, &[]).texto.to_lowercase().contains("kia rio"));
}

/// Junta las pistas (marca, color, año, precio), descarta los que no encajan y manda solo los que quedan: nunca el catálogo entero ni uno que no viene al caso (dueño, 25-dic).
#[test]
fn con_las_pistas_descarta_los_demas_y_manda_solo_los_que_encajan() {
    let (lista, v) = patio_grande();
    let (mut mal, mut total) = (vec![], 0);
    let mut mira = |l: &[String], van: &[i64]| {
        total += 1;
        let l: Vec<&str> = l.iter().map(String::as_str).collect();
        let c = de_tarde(&l, l.len() == 1, &[], &v, &[]);
        let dio: Vec<i64> = match &c.adjunto { Some(Adjunto::Vehiculo(i)) => vec![*i], Some(Adjunto::Opciones(o) | Adjunto::Fotos(o)) => o.clone(), Some(_) => vec![-1], None => vec![] };
        let nombra = van.iter().any(|i| c.texto.contains(lista[*i as usize - 1].0) || c.texto.contains(catalogo::hablado(&v[*i as usize - 1]).trim_start_matches("el ")) || c.texto.contains(&catalogo::miles(v[*i as usize - 1].precio.unwrap())));
        if dio.iter().any(|i| !van.contains(i)) || (dio.is_empty() && !nombra) {
            mal.push(format!("{l:?} debe {van:?} -> {} {:?}", c.texto.replace('\n', " "), c.adjunto));
        }
    };
    let marca = |n: &str| n.split(' ').next().unwrap().replace("VW", "Volkswagen").to_lowercase();
    for ((nombre, color, _), uno) in lista.iter().zip(&v) {
        let (m, color, anio) = (marca(nombre), color.split(' ').next().unwrap().to_lowercase(), uno.anio.unwrap());
        let iguales: Vec<i64> = lista.iter().zip(&v).filter(|((n, c, _), _)| marca(n) == m && c.to_lowercase().starts_with(&color)).map(|x| x.1.id).collect();
        let de_marca: Vec<i64> = lista.iter().zip(&v).filter(|((n, _, _), _)| marca(n) == m).map(|x| x.1.id).collect();
        mira(&[format!("C: tiene el {m} {color}?")], &iguales);
        mira(&[format!("C: me interesa el {m} del {anio}")], &[uno.id]);
        mira(&[format!("C: busco un {m}")], &de_marca);
        mira(&[format!("C: el carrito {color} del {anio} sigue disponible?")], &[uno.id]);
        mira(&[format!("C: vi uno {color} en {} sigue disponible?", uno.precio.unwrap())], &[uno.id]);
        // Lo dicho antes también es una pista.
        mira(&[format!("C: tiene {m}?"), "O: Sí, claro".into(), format!("C: el del {anio}")], &[uno.id]);
        mira(&[format!("C: busco un carro {color}"), "O: Claro".into(), format!("C: es un {m}")], &iguales);
    }
    let ficha = |i: usize| format!("O: {} {} · ${}", lista[i].0, v[i].anio.unwrap(), catalogo::miles(v[i].precio.unwrap()));
    for k in 0..24 {
        let j = (k + 9) % 24;
        let l = [format!("C: info del {}", lista[k].2[0]), ficha(k), format!("C: y el {}", lista[j].2[0]), ficha(j)];
        let con = |m: &str| [&l[..], &[format!("C: {m}")]].concat();
        mira(&con("el primero que le pregunté en cuánto está?"), &[v[k].id]);
        mira(&con("y del otro, cuánto es?"), &[v[k].id]);
        mira(&con("mándeme fotos de ese"), &[v[j].id]);
        mira(&con("de los dos cuál es más barato?"), &[v[k].id, v[j].id]);
    }
    assert!(mal.is_empty(), "{} de {total} mal:\n{}", mal.len(), mal.join("\n"));
}

/// «Muy buenos días», y nada más, en cada punto de una charla: se devuelve el saludo y se sigue desde donde quedó, hacia lo que falta (dueño, 25-dic).
#[test]
fn devuelve_el_saludo_y_sigue_desde_donde_quedo() {
    let (_, v) = patio_grande();
    let golf = ["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860"];
    type Punto<'a> = (&'a str, &'a [&'a str], &'a [&'a str], &'a [&'a str]);
    let puntos: [Punto; 8] = [
        ("vio uno", &golf, &["golf"], &["qué carrito buscas", "qué vehículo"]),
        ("le iba a decir el día", &["C: me interesa el golf", "O: ¿Qué día te queda bien para verlo?"], &["qué día", "cuándo", "te espero"], &["qué carrito buscas"]),
        ("dijo que avisaba", &["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860", "C: ya le aviso cuando pueda ir", "O: Listo, quedo atento"], &["qué día", "cuándo", "te espero"], &["qué carrito buscas"]),
        ("vio varios", &["C: qué carros tiene", "O: Fiat Mille 1987 · $2.620\nRenault Twingo 1992 · $4.170\nSuzuki Forsa 1993 · $4.480", "O: ¿Cuál te interesa?"], &["cuál", "alguno"], &["qué carrito buscas"]),
        ("le preguntamos cuánto", &["C: busco un carro", "O: ¿Hasta cuánto tienes pensado?"], &["con su precio"], &["hasta cuánto"]),
        ("dijo cuánto", &["C: tengo 3000 dólares", "O: Claro, con eso te ayudo"], &["3.000", "3000", "opciones", "cuál", "estos"], &["hasta cuánto"]),
        ("da el suyo", &["C: tengo un aveo 2009 para dar en parte de pago", "O: Claro, mándame las fotos y el precio"], &["fotos"], &["qué carrito buscas"]),
        ("nada todavía", &["C: hola", "O: Hola, ¿cómo estás?"], &["carrito", "ayud"], &[]),
    ];
    let mut mal = vec![];
    for (donde, l, si, no) in puntos {
        for m in ["muy buenos días", "buenas tardes amigo", "hola cómo está", "buen día estimado", "hola buenas"] {
            let c = de_tarde(&[l, &[m_c(m).as_str()]].concat(), false, &[], &v, &[]);
            let t = c.texto.to_lowercase();
            if !t.contains("{saludo}") || !si.iter().any(|x| t.contains(x)) || no.iter().any(|x| t.contains(x)) {
                mal.push(format!("{donde} · {m} -> {} {:?} {:?}", c.texto.replace('\n', " "), c.adjunto, c.omitida));
            }
        }
    }
    assert!(mal.is_empty(), "{} de 40 mal:\n{}", mal.len(), mal.join("\n"));
}

/// Lo que dejó ver la decimoséptima tanda (25-dic), con otras palabras: entre esos, tipos que descarta, cifras en letras, lo que aprueba y lo que pregunta.
#[test]
fn une_lo_que_dice_con_lo_que_vio_y_no_se_queda_callada() {
    let (_, mut v) = patio_grande();
    v[23].transmision = Some("Automática".into());
    v[5].transmision = Some("Manual".into());
    let dos = ["C: algo de renault o de suzuki", "O: Renault Twingo 1992 · $4.170\nSuzuki Forsa 1993 · $4.480"];
    let dice = |antes: &[&str], m: &str| de_tarde(&[antes, &[m_c(m).as_str()]].concat(), antes.is_empty(), &[], &v, &[]);
    let mut mal = vec![];
    let mut mira = |antes: &[&str], m: &str, si: &[&str], no: &[&str]| {
        let c = dice(antes, m);
        let t = format!("{} {:?}", c.texto, c.adjunto).to_lowercase();
        if c.texto.is_empty() || !si.iter().any(|x| t.contains(x)) || no.iter().any(|x| t.contains(x)) {
            mal.push(format!("{m} -> {} {:?} {:?}", c.texto.replace('\n', " "), c.adjunto, c.omitida));
        }
    };
    for m in ["de esos cuál es más barato", "cuál es el más económico de los dos", "entre esos el más barato cuál es"] {
        mira(&dos, m, &["twingo", "(7)"], &["crown", "(8)"]);
    }
    mira(&dos, "y cuál de los dos es más nuevo?", &["forsa", "(8)"], &["wingle", "(7)"]);
    mira(&dos, "a ver ese", &["cuál"], &[]);
    let jeep = ["C: tiene el jeep?", "O: Jeep Patriot 4X4 2009 · $9.440\nAutomática · Gasolina"];
    for m in ["automática o manual", "es manual o automático"] {
        mira(&jeep, m, &["automátic"], &["confirm"]);
    }
    let golf = ["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860"];
    for m in ["me parece bien el precio pero me asusta lo que debe", "está bien el valor pero cuánto debe"] {
        mira(&golf, m, &["$142", "debe"], &["negociable"]);
    }
    mira(&golf, "aunque esté medio feo me interesa", &["golf", "día", "cuándo", "ver", "veas"], &["algo distinto"]);
    mira(&golf, "en lugar de fotos páseme mejor la ubicación", &["calle inventada", "ubica", "norte"], &["foto"]);
    mira(&golf, "no gracias, está muy antiguo", &["año"], &["qué carrito"]);
    mira(&golf, "la verdad estoy indeciso", &["golf", "día"], &["qué carrito"]);
    for m in ["uno que no sea ni camioneta ni moto", "busco carro que no sea moto ni furgoneta"] {
        let c = dice(&[], m);
        assert!(!matches!(c.adjunto, Some(Adjunto::Todas | Adjunto::Catalogo)) && !c.texto.is_empty(), "{m} -> {c:?}");
    }
    let cuanto = ["C: busco un carro", "O: ¿Hasta cuánto tienes pensado?"];
    for m in ["unos tres mil y pico", "cuatro mil máximo", "lo que me alcance con 4000", "tres mil quinientos", "unos dos mil ochocientos", "cuatro mil doscientos más o menos"] {
        mira(&cuanto, m, &["opciones", "$"], &["hasta cuánto", "9.", "8."]);
    }
    assert!(mal.is_empty(), "{} mal:\n{}", mal.len(), mal.join("\n"));
    // Un año en letras no es dinero.
    assert_eq!(crate::razonar::en_claro("es del dos mil diez", &[], &v), None);
}

/// El examen con chats reales (25-dic): a «no le entiendo» se le contestaba «le entiendo, amigo».
#[test]
fn a_quien_no_entiende_no_se_le_dice_que_se_le_entiende() {
    let (_, v) = patio_grande();
    let golf = ["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860"];
    for m in ["No le entiendo", "no entiendo nada", "la verdad no te entendí", "no le comprendo amigo", "no me quedó claro"] {
        let c = de_tarde(&[&golf[..], &[m_c(m).as_str()]].concat(), false, &[], &v, &[]);
        assert!(!normalizar(&c.texto).replace("no te entend", "").contains("te entiendo") && !normalizar(&c.texto).contains("le entiendo"), "{m} -> {c:?}");
    }
}

/// Lo que dejó ver la decimoctava tanda (25-dic), con otras palabras.
#[test]
fn lee_bien_lo_mal_escrito_y_no_ofrece_lo_que_se_descarto() {
    use crate::razonar::{en_claro, que_no_sea};
    let (_, v) = patio_grande();
    let mut mal = vec![];
    for (m, si) in [
        ("paso el savado", "sabado"), ("busco una camoineta", "camioneta"), ("una camionetta barata", "camioneta"), ("voi el biernes", "voy el viernes"), ("tiene matrícula al dia? y la matricla", "matricula"),
        ("mi esposa pregunta si tiene aire", "tiene aire?"), ("dice que si puede llevar mecánico", "puede llevar mecanico?"), ("mi papá quiere saber cuánto debe", "cuanto debe?"),
    ] {
        let c = en_claro(m, &[], &v).unwrap_or_default();
        if !c.contains(si) {
            mal.push(format!("{m} -> {c}"));
        }
    }
    // Lo que está bien escrito no se toca.
    for m in ["el mecánico dice que está bien", "le llevo el martes", "por partes", "la caja es mecánica", "ese camionero es mi tío"] {
        let c = en_claro(m, &[], &v);
        if c.is_some() {
            mal.push(format!("{m} -> {c:?}"));
        }
    }
    assert!(que_no_sea("menos de 4000", &v).is_empty() && que_no_sea("pero no tengo tiempo", &v).is_empty());
    let marca = |id: i64| v.iter().find(|x| x.id == id).map(|x| x.nombre.clone()).unwrap_or_default();
    for (m, no) in [("tengo cuatro mil, que no sea lada", "Lada"), ("algo hasta 5000 menos peugeot", "Peugeot"), ("busco uno de 4000 pero no renault", "Renault")] {
        let c = de_tarde(&[m_c(m).as_str()], true, &[], &v, &[]);
        match &c.adjunto {
            Some(Adjunto::Opciones(ids)) if !ids.is_empty() && ids.iter().all(|i| !marca(*i).contains(no)) => {}
            _ => mal.push(format!("{m} -> {} {:?}", c.texto, c.adjunto)),
        }
    }
    let golf = ["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860"];
    for (m, si, no) in [
        ("ese es del 1991 no?", "1991", "no te entend"), ("es del 1991 verdad?", "1991", "no te entend"), ("será caro de mantener?", "mecánico", "te cuento"), ("piénselo y me dice", "aviso", "te entiendo"), ("jaja qué chiquito", "", "de ese tamaño"),
    ] {
        let c = de_tarde(&[&golf[..], &[m_c(m).as_str()]].concat(), false, &[], &v, &[]);
        if !c.texto.to_lowercase().contains(si) || c.texto.to_lowercase().contains(no) {
            mal.push(format!("{m} -> {c:?}"));
        }
    }
    for m in ["si cancelo eso ya queda al día?", "pagando lo que debe queda limpio no?"] {
        let c = de_tarde(&[&golf[..], &["C: y cuánto debe", "O: Matrícula pagada hasta 2024. Debe $142, que se pagan aparte", m_c(m).as_str()]].concat(), false, &[], &v, &[]);
        if !c.texto.contains("$142") || !c.texto.contains("placa") {
            mal.push(format!("{m} -> {c:?}"));
        }
    }
    let c = de_tarde(&["C: ya no gracias, compré en otro lado", "C: pero mi primo sí busca, tiene algo de 4 mil?"], true, &[], &v, &[]);
    if c.texto.is_empty() {
        mal.push(format!("mi primo -> {c:?}"));
    }
    let loja = ["C: soy de loja, el golf todavia lo tiene?", "O: Volkswagen Golf 1.8 1991 · $3.860", "C: me toca viajar toda la noche entonces quiero ir seguro"];
    let c = de_tarde(&loja, false, &[], &v, &[]);
    if c.texto.contains("qué ciudad") {
        mal.push(format!("loja -> {c:?}"));
    }
    assert!(mal.is_empty(), "{} mal:\n{}", mal.len(), mal.join("\n"));
}

/// Contrato 15 de AutoPublicador (25-dic): se dice lo anotado y lo que falta se confirma.
#[test]
fn dice_lo_anotado_y_nunca_que_no_tiene_nada() {
    let (_, v) = patio_grande();
    let id = v.iter().find(|x| x.nombre.contains("Golf")).unwrap().id;
    let golf = ["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860"];
    let con = |cambia: &dyn Fn(&mut Vehiculo), m: &str| {
        let mut v = v.clone();
        cambia(v.iter_mut().find(|x| x.id == id).unwrap());
        de_tarde(&[&golf[..], &[m_c(m).as_str()]].concat(), false, &[], &v, &[])
    };
    let detalles = |d: &[&str]| Some(d.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>());
    let mut mal = vec![];
    let mut mira = |c: Contestacion, m: &str, si: &[&str], no: &[&str]| {
        let t = c.texto.to_lowercase();
        if t.is_empty() || !si.iter().any(|x| t.contains(x)) || no.iter().any(|x| t.contains(x)) {
            mal.push(format!("{m} -> {c:?}"));
        }
    };
    // Lo que está anotado, y solo de lo que pregunta.
    let dos = |x: &mut Vehiculo| x.detalles = detalles(&["golpe: rayón en la puerta", "llantas: a media vida"]);
    mira(con(&dos, "tiene algún golpe?"), "golpe", &["rayón en la puerta"], &["media vida", "buen estado"]);
    mira(con(&dos, "las llantas cómo están?"), "llantas", &["media vida"], &["rayón"]);
    mira(con(&dos, "qué detalles tiene?"), "todos", &["rayón en la puerta y a media vida"], &[]);
    // Lo que no está, no se niega.
    for m in ["y la pintura cómo está?", "el tapizado está bien?"] {
        mira(con(&dos, m), m, &["confirm"], &["no tiene", "buen estado", "perfect"]);
    }
    mira(con(&|x| { x.visita = Some("patio".into()); x.detalles = None; }, "tiene golpes?"), "dato que falta", &["confirm"], &["no tiene"]);
    // La prueba de manejo, solo si es verdad.
    mira(con(&|x| x.prueba_manejo = Some(true), "lo puedo probar?"), "prueba sí", &["lo puedes probar"], &[]);
    mira(con(&|x| x.prueba_manejo = Some(false), "lo puedo probar?"), "prueba no", &["no se puede manejar"], &["puedes probar"]);
    mira(con(&|x| x.visita = Some("patio".into()), "lo puedo probar?"), "prueba que no se sabe", &["confirm"], &["puedes probar"]);
    // Solo de contado: ni tarjeta ni parte de pago.
    for m in ["aceptan tarjeta?", "me recibe mi carro en parte de pago?"] {
        mira(con(&|x| x.solo_contado = Some(true), m), m, &["solo de contado"], &["tarjeta", "parte de pago", "mándame las fotos"]);
    }
    // Todavía no se puede ver, o solo con cita.
    for m in ["puedo ir a verlo hoy?", "voy mañana a las 10"] {
        let c = con(&|x| x.visita = Some("no".into()), m);
        assert!(c.cita.is_none(), "{c:?}");
        mira(c, m, &["todavía no se puede ver"], &["te espero", "qué día"]);
    }
    let c = con(&|x| x.visita = Some("cita".into()), "puedo ir hoy a verlo?");
    assert!(c.cita.is_none(), "{c:?}");
    mira(c, "cita hoy", &["solo con cita"], &["te espero", "hoy"]);
    let c = con(&|x| x.visita = Some("cita".into()), "voy mañana a las 10");
    assert!(c.cita.is_some(), "otro día sí: {c:?}");
    // El contrato de antes contesta como siempre.
    for m in ["tiene algún golpe?", "lo puedo probar?", "voy mañana a las 10", "aceptan tarjeta?"] {
        assert_eq!(con(&|_| (), m), de_tarde(&[&golf[..], &[m_c(m).as_str()]].concat(), false, &[], &v, &[]));
    }
    assert!(mal.is_empty(), "{} mal:\n{}", mal.len(), mal.join("\n"));
}

/// Nunca bajo el mínimo; cuando ya no queda margen, el patio; y si vuelve a insistir, se espera al dueño (dueño, 25-dic).
#[test]
fn sin_margen_manda_al_patio_y_despues_espera() {
    let (_, v) = patio_grande();
    let id = v.iter().find(|x| x.nombre.contains("Golf")).unwrap().id;
    let con = |minimo: Option<i64>, l: &[&str]| {
        let mut v = v.clone();
        v.iter_mut().find(|x| x.id == id).unwrap().minimo = minimo;
        let todo: Vec<&str> = ["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860"].iter().chain(l).copied().collect();
        de_tarde(&todo, false, &[], &v, &[])
    };
    let pide = "C: me hace un descuento?";
    // Doscientos menos, o el mínimo si está más cerca.
    for (minimo, queda) in [(3000, "$3.660"), (3660, "$3.660"), (3800, "$3.800")] {
        let c = con(Some(minimo), &[pide]);
        assert!(c.texto.contains(queda) && !c.pausa, "{minimo}: {c:?}");
    }
    // Ni se dice el mínimo, ni que lo hay.
    let c = con(Some(3000), &[pide]);
    assert!(!c.texto.contains("3.000") && !c.texto.contains("nimo") && !c.aviso.as_deref().unwrap_or("").contains("3.000"), "{c:?}");
    // Sin mínimo, o si ya está en él, no se baja nada.
    for minimo in [None, Some(3860), Some(4500)] {
        let c = con(minimo, &[pide]);
        assert!(c.texto.contains("$3.860") && !c.texto.contains("$3.660") && c.aviso.is_some() && !c.pausa, "{minimo:?}: {c:?}");
    }
    // Insiste en un precio que escribió una persona: no se le baja más.
    let bajo = "O: Te lo puedo dejar en $3.660. ¿Qué día vienes a verlo?";
    let c = con(Some(3000), &[pide, bajo, "C: menos no se puede?, deme el último precio"]);
    assert!(c.texto.contains("precio final se habla en el patio") && c.texto.contains("$3.660") && !c.pausa, "{c:?}");
    // Vuelve a insistir: calla, avisa y ese chat queda en pausa.
    let fin = "O: El precio final se habla en el patio. Ven mañana y lo cerramos viéndolo.";
    let hasta = [pide, bajo, "C: deme el último precio", fin];
    let c = con(Some(3000), &[&hasta[..], &["C: pero cuánto es lo último"]].concat());
    assert!(c.pausa && c.omitida.is_some() && c.ayuda.as_deref().is_some_and(|a| a.contains("10 minutos") && !a.contains("3.000")), "{c:?}");
    // Lo demás no pone en pausa a nadie.
    for m in ["C: ya, gracias", "C: dónde están ubicados?", "C: voy mañana a las 10"] {
        let c = con(Some(3000), &[&hasta[..], &[m]].concat());
        assert!(!c.pausa && c.omitida.is_none(), "{m}: {c:?}");
    }
    // Ya se le dijo que son presenciales: no se le repite, pero tampoco se lo deja sin respuesta.
    let c = con(Some(3000), &[&hasta[..], &["C: cuánto es lo último último", "O: Amigo, no le puedo dar esa respuesta. Tiene que venir al patio, los negocios son presenciales", "C: ya pero deme el último precio"]].concat());
    assert!(!c.pausa && c.omitida.is_none() && c.aviso.is_some(), "{c:?}");
    assert!(c.texto.contains("día") && c.texto.contains("en persona") && !c.texto.contains("presenciales") && !c.texto.contains('$'), "{c:?}");
}

/// Negocia sola dentro del margen, paso a paso, con cualquier forma de decirlo, y nunca pasa del mínimo ni lo nombra (dueño, 25-dic, 21:10).
#[test]
fn negocia_por_pasos_hasta_el_minimo() {
    let (_, v) = patio_grande();
    let golf = v.iter().find(|x| x.nombre.contains("Golf")).unwrap().id;
    let con = |minimo: Option<i64>, dejado: Option<i64>, persona: bool, l: &[&str]| {
        let mut v = v.clone();
        let x = v.iter_mut().find(|x| x.id == golf).unwrap();
        (x.minimo, x.dejado, x.dejado_por_persona) = (minimo, dejado, persona);
        let todo: Vec<&str> = ["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860"].iter().chain(l).copied().collect();
        de_tarde(&todo, false, &[], &v, &[])
    };
    let dio = |n: i64| format!("O: Te puedo dejar el Volkswagen Golf 1991 en ${}, amigo. ¿Qué día vienes a verlo?", catalogo::miles(n));
    // Insiste con otras palabras: un paso más, y en el último, justo el mínimo.
    for t in ["bájele un poquito más", "me hace otra rebajita?", "menos no se puede?", "qué es lo último?", "deme una ayudita más con el precio"] {
        for (dejado, queda) in [(3660, 3460), (3460, 3300)] {
            let c = con(Some(3300), Some(dejado), false, &["C: me hace un descuento?", &dio(dejado), &format!("C: {t}")]);
            assert!(c.rebaja == Some((golf, queda)) && c.texto.contains(&catalogo::miles(queda)) && !c.texto.contains("nimo"), "{t} {dejado}: {c:?}");
        }
        // Ya está en el mínimo: ni un dólar menos.
        let c = con(Some(3300), Some(3300), false, &["C: me hace un descuento?", &dio(3300), &format!("C: {t}")]);
        assert!(c.rebaja.is_none() && !c.pausa && !c.texto.contains("nimo") && !c.texto.is_empty(), "{t}: {c:?}");
    }
    // Pone un precio: se acepta si alcanza, se parte la diferencia si está cerca, y por debajo del mínimo lo decide el dueño.
    let c = con(Some(3000), None, false, &["C: le doy 3700 por el golf"]);
    assert!(c.rebaja == Some((golf, 3700)) && c.texto.contains("3.700") && c.texto.contains("cerramos"), "{c:?}");
    let c = con(Some(3000), None, false, &["C: le doy 3200 por el golf"]);
    assert!(c.rebaja == Some((golf, 3550)) && c.texto.contains("3.550"), "{c:?}");
    let c = con(Some(3000), Some(3550), false, &["C: le doy 3200 por el golf", &dio(3550), "C: 3200 y cerramos"]);
    assert!(c.rebaja == Some((golf, 3200)) && c.texto.contains("3.200"), "{c:?}");
    let c = con(Some(3000), None, false, &["C: le doy 2500 por el golf"]);
    assert!(c.rebaja == Some((golf, 3660)) && c.texto.contains("no te lo puedo confirmar") && !c.texto.contains("3.000") && c.aviso.as_deref().is_some_and(|a| a.contains("2.500") && !a.contains("3.000")), "{c:?}");
    // Sin mínimo anotado, o si el precio lo puso el dueño, no baja por su cuenta.
    for (minimo, dejado, persona) in [(None, None, false), (Some(3000), Some(3600), true)] {
        for t in ["C: bájele un poquito más", "C: le doy 3300 por el golf"] {
            let c = con(minimo, dejado, persona, &[&dio(dejado.unwrap_or(3860)), t]);
            assert!(c.rebaja.is_none() && !c.texto.contains("3.300") && !c.texto.contains("3.400"), "{t} {dejado:?}: {c:?}");
        }
    }
    // Con cualquier precio, mínimo y oferta: nunca por debajo.
    for minimo in (2500..=3860).step_by(170) {
        for dejado in [None, Some(3860), Some(3500), Some(minimo)].into_iter().filter(|d| d.is_none_or(|d| d >= minimo)) {
            for o in (2000..=3900).step_by(130) {
                let c = con(Some(minimo), dejado, false, &[&dio(dejado.unwrap_or(3860)), &format!("C: le doy {o} por el golf")]);
                assert!(c.rebaja.is_none_or(|(_, m)| m >= minimo && dejado.is_none_or(|d| m <= d)), "{minimo} {dejado:?} {o}: {c:?}");
            }
        }
    }
}

/// Menos de $200 de margen, y una rebaja que se recuerda por carro (dueño, 25-dic).
#[test]
fn baja_solo_lo_que_alcanza_y_mantiene_lo_que_ya_dio() {
    let (_, v) = patio_grande();
    let (golf, mille) = (v.iter().find(|x| x.nombre.contains("Golf")).unwrap().id, v.iter().find(|x| x.nombre.contains("Mille")).unwrap().id);
    let con = |precio: i64, minimo: Option<i64>, dejado: Option<i64>, l: &[&str]| {
        let mut v = v.clone();
        let x = v.iter_mut().find(|x| x.id == golf).unwrap();
        (x.precio, x.minimo, x.dejado) = (Some(precio), minimo, dejado);
        let m = v.iter_mut().find(|x| x.id == mille).unwrap();
        (m.precio, m.minimo) = (Some(2100), Some(1800));
        let ficha = format!("O: Volkswagen Golf 1.8 1991 · ${}", catalogo::miles(precio));
        let todo: Vec<&str> = ["C: info del golf", ficha.as_str()].iter().chain(l).copied().collect();
        de_tarde(&todo, false, &[], &v, &[])
    };
    let pide = "C: me hace un descuento?";
    let c = con(1000, Some(900), None, &[pide]);
    assert!(c.texto.contains("$900") && !c.texto.contains("$800") && c.rebaja == Some((golf, 900)), "{c:?}");
    for minimo in [1000, 1200] {
        let c = con(1000, Some(minimo), None, &[pide]);
        assert!(c.texto.contains("$1.000") && !c.texto.contains("$800") && !c.texto.contains("$900") && !c.texto.contains("1.200") && c.rebaja.is_none(), "{minimo}: {c:?}");
    }
    // Ya se le dejó en $3.660, aunque en la charla ya no salga: ni vuelve a bajar ni vuelve al precio publicado.
    for m in [pide, "C: y lo último cuánto sería?", "C: y cuánto cuesta?"] {
        let c = con(3860, Some(3000), Some(3660), &[m]);
        assert!(c.texto.contains("$3.660") && !c.texto.contains("$3.460") && !c.texto.contains("$3.860") && c.rebaja.is_none() && !c.pausa, "{m}: {c:?}");
    }
    // La de uno no gasta la de otro.
    let c = con(3860, Some(3000), Some(3660), &[pide, "O: Te lo mantengo en $3.660. El precio final se habla en el patio.", "C: y el fiat mille, me hace un descuento por ese?"]);
    assert!(c.texto.contains("$1.900") && c.rebaja == Some((mille, 1900)) && !c.pausa, "{c:?}");
}

/// Una lista en un mensaje, quien vive lejos y pregunta cómo se hace, y quien solo dice para qué lo quiere (tanda Q, 25-dic).
#[test]
fn recuerda_la_lista_que_mando_y_no_manda_todo_a_quien_dice_para_que_lo_quiere() {
    let (_, v) = patio_grande();
    let dos: Vec<&Vehiculo> = v.iter().filter(|x| x.estado == "disponible" && x.anio.is_some() && x.precio.is_some_and(|p| p > 0)).take(2).collect();
    let (nuevo, barato) = (dos.iter().max_by_key(|x| x.anio).unwrap(), dos.iter().min_by_key(|x| x.precio).unwrap());
    let r = |x: &Vehiculo| format!("{} · ${}", catalogo::para_leer(x, &v), x.precio.unwrap());
    let lista = format!("O: {}\n{}", r(dos[0]), r(dos[1]));
    assert_eq!(hilo::mostrados(&historia(&["C: qué tiene?", &lista, "C: ok"])[1..], &v).len(), 2, "{lista}");
    for (t, uno) in [("el más nuevo de los dos", nuevo), ("el más barato de los dos", barato), ("cuál es más barato", barato)] {
        let c = de_tarde(&["C: qué tiene?", &lista, &format!("C: {t}")], false, &[], &v, &[]);
        assert!(!matches!(c.adjunto, Some(Adjunto::Opciones(_) | Adjunto::Todas | Adjunto::Catalogo)) && (c.adjunto == Some(Adjunto::Vehiculo(uno.id)) || c.texto.contains(&uno.nombre) || c.texto.contains(catalogo::hablado(uno).trim_start_matches("el "))), "{t}: {c:?}");
    }
    for t in ["y como hacemos entonces", "y ahí qué podemos hacer?"] {
        let c = de_tarde(&["C: info del Suzuki Forsa", "O: Suzuki Forsa 1989 · $2.900", "C: me encanta solo que vivo en Riobamba", "O: En bus son unas 4 horas", &format!("C: {t}")], false, &[("entregas", "si")], &v, &[]);
        assert!(!c.texto.contains("un ratito en la tarde") && !c.texto.contains("cuál te gustó") && c.texto.contains("ía podrías venir"), "{t}: {c:?}");
    }
    for t in ["necesito carro urgente para trabajar en taxi amigable", "busco un carro bueno para trabajar", "quiero un auto para uber"] {
        let c = de_tarde(&[&format!("C: {t}")], true, &[], &v, &[]);
        assert!(!matches!(c.adjunto, Some(Adjunto::Todas | Adjunto::Catalogo)) && c.texto.contains("asta cuánto"), "{t}: {c:?}");
    }
}

/// Lo dicho hace esas horas, del más viejo al más nuevo.
fn hace(l: &[(i64, &str)], ahora: i64) -> Vec<Linea> {
    let mut h = historia(&l.iter().map(|x| x.1).collect::<Vec<_>>());
    for (x, (horas, _)) in h.iter_mut().zip(l.iter().rev()) {
        x.fecha = ahora - horas * 3600 - 20;
    }
    h
}

/// La ubicación va con la visita, el mismo día no se repite, y otro día sí (dueño, 25-dic).
#[test]
fn la_ubicacion_va_con_la_visita_y_no_dos_veces_el_mismo_dia() {
    // Las 15:00 en el patio.
    let tres = AHORA.div_euclid(86_400) * 86_400 + 20 * 3600;
    let (_, v) = patio_grande();
    let con = |l: &[(i64, &str)], cita: Option<(i64, bool)>| contesta_h(tres, &hace(l, tres), 50, cita, &[], &v, &[], None, false);
    const CALLE: &str = "Calle Inventada";
    let dia = |c: &Contestacion| normalizar(&c.texto).contains("dia") || c.texto.contains("uándo");
    // Sin decir qué día: el sector y la pregunta.
    let c = con(&[(1, "C: info del golf"), (1, "O: Volkswagen Golf 1.8 1991 · $3.860"), (0, "C: dónde están ubicados?")], None);
    assert!(!c.texto.contains(CALLE) && c.texto.contains("norte") && dia(&c), "{c:?}");
    // Insiste: ahí va, con el intento de cita.
    let c = con(&[(1, "C: dónde están ubicados?"), (1, "O: Estamos en el norte"), (1, "O: ¿Qué día puedes venir?"), (0, "C: pero páseme la ubicación")], None);
    assert!(c.texto.contains(CALLE) && dia(&c), "{c:?}");
    // Con el día puesto, va.
    let c = con(&[(1, "C: dónde están ubicados?"), (1, "O: Estamos en el norte"), (1, "O: ¿Qué día puedes venir?"), (0, "C: mañana a las 10")], None);
    assert!(c.texto.contains(CALLE) && c.cita.is_some(), "{c:?}");
    // Dos veces el mismo día: no se repite.
    let ya = "O: Estamos en la Calle Inventada y Otra Calle.";
    let c = con(&[(3, "C: dónde es?"), (3, ya), (0, "C: dónde están ubicados?")], None);
    assert!(!c.texto.contains(CALLE) && !c.texto.is_empty() && dia(&c), "{c:?}");
    // A los tres días sí, y con la visita ya puesta va directo.
    let l = [(74, "C: dónde es?"), (73, ya), (0, "C: me recuerda la dirección?")];
    let c = con(&l, Some((tres + 86_400, true)));
    assert!(c.texto.contains(CALLE), "{c:?}");
    let c = con(&l, None);
    assert!(c.omitida.is_none() && dia(&c), "{c:?}");
    // La mandó y no hubo respuesta: lo que sigue es la visita.
    let h = hace(&[(30, "C: dónde es?"), (29, ya)], tres);
    let a = Ajustes { zona: -300, ..Default::default() };
    let suyas = [("direccion".to_owned(), "Estamos en la Calle Inventada y Otra Calle.".to_owned())];
    let s = Situacion { historia: &h, primero: false, abierto: true, ajustes: &a, reglas: &[], respuestas: &[], vehiculos: &v, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: tres, frases: &suyas, ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: true, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] };
    let r = recomendadas().into_iter().find(|r| r.cuando == "silencio").unwrap();
    let c = crate::flujos::insistir(&s, &r);
    assert!(!c.texto.contains(CALLE) && dia(&c), "{c:?}");
}

/// De noche se contesta todo lo que es información; ni rebajas, ni visitas confirmadas, ni silencio (dueño, 25-dic).
#[test]
fn de_noche_informa_y_no_cierra_nada() {
    let dos_am = AHORA.div_euclid(86_400) * 86_400 + 7 * 3600;
    let (_, mut v) = patio_grande();
    for x in &mut v {
        x.minimo = x.precio.map(|p| p - 500);
    }
    let con = |l: &[&str]| {
        let mut h = historia(l);
        h.iter_mut().enumerate().for_each(|(i, x)| x.fecha = dos_am - 20 * (i as i64 + 1));
        contesta_h(dos_am, &h, 50, None, &[], &v, &[], None, true)
    };
    let golf = ["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860"];
    for t in ["cuánto cuesta el golf?", "sigue disponible?", "tiene fotos del golf?", "dónde están ubicados?", "tiene papeles al día?", "me hace una rebaja?", "le doy 3500", "puedo ir mañana a verlo?", "a qué hora atienden?", "tiene airbag el golf?", "quién le hizo el último mantenimiento?"] {
        let c = con(&[&golf[..], &[&format!("C: {t}")]].concat());
        let l = limpiar(&c.texto);
        assert!(c.omitida.is_none() && !c.texto.is_empty(), "{t}: se queda sin respuesta {c:?}");
        assert!(c.rebaja.is_none() && !l.contains("te espero") && !l.contains("le espero") && !l.contains("te puedo dejar") && !l.contains("ven a verlo") && !c.texto.contains("Calle Inventada"), "{t}: {c:?}");
    }
    let c = con(&[&golf[..], &["C: me hace una rebaja?"]].concat());
    assert!(c.texto.contains("8:30") && c.texto.contains("17:30") && c.texto.contains("mañana") && !c.texto.contains("$3.6"), "{c:?}");
    let c = con(&[&golf[..], &["C: puedo ir mañana a verlo?"]].concat());
    assert!(c.cita.is_some() && c.texto.contains("te confirmo"), "se anota y se confirma en la mañana: {c:?}");
    assert_eq!(crate::horario::de_atencion(&Ajustes { dias: vec![1, 2, 3, 4, 5, 6], ..Default::default() }), "de lunes a sábado de 8:30 a 17:30");
    assert_eq!(crate::horario::de_atencion(&Ajustes { dias: vec![1, 3], ..Default::default() }), "lunes y miércoles de 8:30 a 17:30");
}

/// Quien quiere vender el suyo: solo lo que falta, que lo traiga, los papeles cuando esté vendido y el pago en ese momento (dueño, 25-dic).
#[test]
fn vende_el_suyo_de_principio_a_fin() {
    let (_, v) = patio_grande();
    let con = |l: &[&str]| de_tarde(l, false, &[], &v, &[]);
    for t in ["buenas quiero vender mi carro", "me ayuda a vender mi moto?", "tengo un carro para vender"] {
        let c = con(&["C: hola", "O: Hola, qué tal", &format!("C: {t}")]);
        for x in ["marca", "año", "kilometraje", "esperas por", "sector", "valoramos"] {
            assert!(c.texto.contains(x), "{t}: falta «{x}» {c:?}");
        }
    }
    // Lo que ya dijo no se le vuelve a pedir.
    let c = con(&["C: hola", "O: Hola, qué tal", "C: quiero vender mi Chevrolet Spark 2012 tiene 140000 km"]);
    assert!(c.texto.contains("esperas por") && c.texto.contains("sector") && !c.texto.contains("la marca") && !c.texto.contains("kilometraje") && !c.texto.contains("el año"), "{c:?}");
    let va = ["C: quiero vender mi Chevrolet Spark 2012 tiene 140000 km", "O: Te ayudo a venderlo aquí en el patio, y si buscas otro te lo recibo en parte de pago.\nMándame unas fotos y dime cuánto esperas por él y en qué sector estás."];
    let sigue = |t: &str| con(&[&va[..], &[&format!("C: {t}")]].concat());
    let c = sigue("y cuánto me dan por él?");
    assert!(c.omitida.is_none() && c.texto.contains("esperas por") && !c.texto.contains('$'), "{c:?}");
    for t in ["le mando los papeles?", "qué documentos necesita?", "le llevo la matrícula y los papeles de una vez"] {
        let c = sigue(t);
        assert!(c.texto.contains("cuando ya esté vendid"), "{t}: {c:?}");
    }
    for t in ["y cuándo me pagan?", "me pagan de una?", "cuánto se demoran en pagarme"] {
        let c = sigue(t);
        assert!(c.texto.contains("mismo momento") && !c.texto.contains("mañana te pag"), "{t}: {c:?}");
    }
}

/// Los 28 casos que corrigió el dueño (25-dic), con otras palabras y otros vehículos: se prueba la regla, no la frase.
#[test]
fn lo_que_corrigio_el_dueno_de_lo_suyo() {
    let (_, v) = patio_grande();
    let con = |l: &[&str]| de_tarde(l, false, &[], &v, &[]);
    let mut mal: Vec<String> = vec![];
    let mut mira = |que: &str, c: Contestacion, si: &[&str], no: &[&str], avisa: bool| {
        // Nunca un valor inventado, nunca un silencio.
        if c.omitida.is_some() || si.iter().any(|x| !c.texto.contains(x)) || no.iter().any(|x| c.texto.contains(x)) || (avisa && c.ayuda.is_none() && c.aviso.is_none()) {
            mal.push(format!("{que}: {c:?}"));
        }
    };
    let golf = ["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860"];
    let y = |a: &[&'static str], b: &[&'static str]| -> Vec<&'static str> { golf.iter().chain(a).chain(b).copied().collect() };
    let parte = ["C: recibe moto en parte de pago?", "O: Sí, qué moto tienes?"];
    // 1. El precio del nuestro, y lo suyo se evalúa.
    for t in ["C: y el carro cuánto cuesta?", "C: el precio del carro cuál es"] {
        mira(t, con(&y(&["C: recibe moto en parte de pago?", "O: Sí claro"], &[t])), &["3.860", "parte de pago"], &[], true);
    }
    // 6. Que la vean los que deciden: no se dice que ya la vieron.
    for t in ["C: indíqueles la moto a los jefes", "C: páseles el video de la moto por favor"] {
        mira(t, con(&y(&parte, &["C: una Bajaj 2020", t])), &["responsables", "te aviso"], &["aprob", "¿Qué moto"], true);
    }
    // 12 y 13. La marca y el año no se vuelven a pedir.
    mira("12", con(&y(&parte, &["C: Zongshen 200"])), &["fotos", "año", "kilometraje"], &["la marca", "no tengo", "no me queda"], true);
    mira("13", con(&y(&parte, &["C: Shineray 250", "O: Listo, ya la reviso y te confirmo.\n\nMándame unas fotos y cuéntame el año y el kilometraje.", "C: es 2022"])), &["fotos", "kilometraje"], &["el año", "la marca"], true);
    // 14. No tiene para la diferencia.
    for t in ["C: es que no tengo dinero para la diferencia", "C: no dispongo de efectivo para lo demás"] {
        mira(t, con(&y(&parte, &["C: una Yamaha 2019", "O: Buena moto", t])), &["llave a llave", "ayudar a vender", "ía puedes venir"], &["$"], true);
    }
    // 15 y 21. Las placas se reciben; no se dice que ya se vieron.
    mira("15", con(&y(&["C: tengo dos motos para dar en parte de pago", "O: Pásame las placas"], &["C: AB123C", "C: CD456E"])), &["las dos placas", "te confirmo"], &["ya verifiqué"], true);
    mira("21", con(&["C: quiero vender mi carro", "O: Aún tiene el carrito?", "C: si", "O: Me puede dictar la placa?", "C: ABC1234"]), &["ya recibí la placa", "fotitos"], &["¿Qué carrito"], true);
    // 20. Preguntamos por el suyo, no por uno nuestro.
    for t in ["C: Si", "C: sí todavía", "C: si aún"] {
        mira(t, con(&["C: quiero vender mi carro", "O: Le interesa dejarlo a comisión?", "C: déjeme pensar", "O: Buenas tardes, aún tiene el carrito?", t]), &["dictar la placa"], &["ía vienes", "disponible"], true);
    }
    // 16. Se repite lo que propuso, tal cual, y no se le acepta nada.
    mira("16", con(&y(&parte, &["C: una TVS 200", "O: Buena moto", "C: dígales que bajen un poquito, yo le encimo 250 porque toca pagar 90 de multa"])), &["$250", "$90", "te aviso"], &["te lo dejo", "te puedo dejar", "acepta"], true);
    // 18 y 28.
    mira("18", con(&["C: recibe moto?", "O: Sí claro", "C: es una apache 200 del año 2022", "O: Cuánto tiene de km", "C: 21.300 km no la ocupo mucho"]), &["bien cuidada", "esperas por ella"], &["$"], true);
    mira("28", con(&["C: tengo una moto para vender", "O: Qué año es?", "O: Haojue?", "C: Si es 2022"]), &["kilometraje", "fotos", "esperas por ella"], &["$", "el año"], true);
    // 19. Con la verdad, y sin ofrecerle dinero.
    for t in ["C: es un Ford Taurus del 91 pero tiene bastante deuda", "C: es un Lada 1988 y debe mucho"] {
        mira(t, con(&["C: ustedes compran carros?", "O: Sí compramos, a precio comercial", t]), &["Siendo sincero", "diferencia", "fotos"], &["$", "300"], true);
    }
    // 27. Si pregunta cuánto le dan, no se inventa.
    let swift = ["C: tengo un Suzuki Swift 2018 para vender", "O: Cuánto tiene de km?", "C: 35500"];
    let c = con(&swift);
    assert!(c.ayuda.as_deref().is_some_and(|a| a.contains("km por año")), "{c:?}");
    mira("27", c, &["reparado", "fotos", "esperas por"], &["$", "el kilometraje"], true);
    mira("27 cuánto", con(&[&swift[..], &["O: Listo", "C: y cuánto me darían?"]].concat()), &["cuánto te cotizan"], &["$"], true);
    // 5. La diferencia y el viaje largo: no se asegura.
    mira("5", con(&y(&["C: soy de Loja y doy mi moto en parte de pago", "O: Ya mi amigo"], &["C: cuánto se le encimaría? y aguanta viajes largos?"])), &["diferencia", "viajes largos", "mecánico"], &["qué ciudad", "$", "perfecto estado"], true);
    assert!(mal.is_empty(), "{} mal:\n{}", mal.len(), mal.join("\n\n"));
}

#[test]
fn lo_que_corrigio_el_dueno_al_vender() {
    let (_, v) = patio_grande();
    let con = |l: &[&str]| de_tarde(l, false, &[], &v, &[]);
    let golf = v.iter().find(|x| x.nombre.contains("Golf")).unwrap().id;
    // 3. Dos mensajes: cómo se paga y la pregunta.
    for t in ["C: me lo puede escribir por favor", "C: por escrito porfa, no puedo escuchar audios"] {
        let c = con(&["C: cómo es la forma de pago?", "I:", t]);
        let p: Vec<&str> = c.texto.split("\n\n").collect();
        assert!(p.len() == 2 && p[0].contains("transferencia") && p[0].contains("tarjeta") && p[1].contains("cómo haríamos negocio"), "{t}: {c:?}");
    }
    // 4. Por su número: solo esos, en el orden del catálogo.
    let mut l: Vec<&Vehiculo> = v.iter().filter(|x| !x.moto && x.estado == "disponible" && x.precio.is_some_and(|p| p > 0)).collect();
    l.sort_by_key(|x| (x.precio, x.id));
    for (t, n) in [("C: me interesa el vehículo 3, 4 y 6", vec![3, 4, 6]), ("C: información de los carros 2 y 5", vec![2, 5]), ("C: me ayuda con el número 1", vec![1])] {
        let c = con(&["C: me manda el catálogo?", "O: Ahí va el catálogo, cuál te gusta?", t]);
        let ids: Vec<i64> = n.iter().map(|i: &usize| l[i - 1].id).collect();
        assert!(c.adjunto == Some(if ids.len() == 1 { Adjunto::Vehiculo(ids[0]) } else { Adjunto::Opciones(ids.clone()) }), "{t}: {c:?}");
    }
    for t in ["C: tengo 3 mil", "C: voy el 3 de enero", "C: tiene de 5 puertas?", "C: vamos los 4"] {
        let c = con(&["C: me manda el catálogo?", "O: Ahí va el catálogo", t]);
        assert!(!c.texto.contains("los que me pides"), "{t}: {c:?}");
    }
    // 7, 8 y 9. Ya se sabe cuál: van sus fotos.
    for t in ["C: me puede enviar unas fotos", "C: no tiene fotitos?", "C: mándeme foto porfa"] {
        let c = con(&["C: sigue disponible el golf?", "O: Sí, todavía lo tengo", t]);
        assert!(matches!(&c.adjunto, Some(Adjunto::Fotos(x)) if x == &[golf]) || c.adjunto == Some(Adjunto::Vehiculo(golf)), "{t}: {c:?}");
        assert!(!c.texto.contains("e cuál"), "{t}: {c:?}");
    }
    // 10. Saluda y queda lo que se le preguntó.
    for t in ["C: que dice amigo como esta", "C: hola buenas tardes", "C: qué tal, cómo le va?"] {
        let c = con(&["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860", "O: Ya está en el patio amigo?", t]);
        assert!(c.texto.contains("en camino") && !c.texto.contains("carrito buscas"), "{t}: {c:?}");
    }
    // 11. Sin una reserva que conste, no se asegura.
    let c = con(&["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860", "C: me pagan a fin de mes, me puede esperar?"]);
    assert!(c.ayuda.is_some() && c.texto.contains("te confirmo") && !c.texto.contains("reservad"), "{c:?}");
    // 17. Solo dijo el color: si hay de ese color, esos y ninguno de otro (dueño, 25-dic, 23:23). Si no hay, qué tipo busca.
    let ese = |color: &str| con(&["C: tiene otro igualito a ese gris?", "O: Cuál?", &format!("C: el {color}")]);
    let c = ese("negro");
    let Some(Adjunto::Opciones(ids)) = &c.adjunto else { panic!("{c:?}") };
    assert!(c.texto.contains('?') && v.iter().filter(|x| ids.contains(&x.id)).all(|x| x.color.as_deref() == Some("Negro")), "{c:?}");
    let c = ese("dorado");
    assert!(c.texto.contains("dorado") && c.texto.contains('?') && c.adjunto.is_none(), "{c:?}");
    // 22. El nombre de quien le atiende.
    for t in ["C: ?", "C: quién es?"] {
        let c = con(&["C: gracias", "O: Pedro Prueba", t]);
        assert!(c.texto.contains("Es mi nombre") && c.adjunto.is_none(), "{t}: {c:?}");
    }
    // 23. Lo técnico que no se sabe se consulta: ni silencio ni inventos.
    for t in ["C: el golf sin servo usa freno de cable o hidráulico?", "C: de qué medida son las llantas del golf?", "C: qué compresión tiene el motor del golf?"] {
        let c = con(&["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860", t]);
        assert!(c.omitida.is_none() && (c.ayuda.is_some() || c.pregunta.is_some()) && !c.texto.is_empty(), "{t}: {c:?}");
    }
    // 24. Ofrece bastante menos y pide fotos: las dos cosas.
    for t in ["C: hay 2500 y me manda fotos porfa", "C: tengo 2.400, mándeme fotos"] {
        let c = con(&["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860", t]);
        assert!(c.adjunto == Some(Adjunto::Fotos(vec![golf])) && c.texto.contains("no me sale") && c.texto.contains("patio") && c.rebaja.is_none(), "{t}: {c:?}");
    }
    // 25 y 26. Ya compró: se le felicita y se le pregunta, una vez.
    for t in ["C: buenos días amigo ya compré gracias", "C: qué tal, ya conseguí amigo", "C: gracias, ya compré otro"] {
        let l = ["C: info del golf", "O: Volkswagen Golf 1.8 1991 · $3.860", "O: Ven a verlo", t];
        let c = con(&l);
        assert!(c.texto.contains("Felicitaciones") && c.texto.contains('?') && c.calma && c.etapa == Some("descartado"), "{t}: {c:?}");
        let otra = con(&[&l[..], &[&format!("O: {}", c.texto), "C: ya compré le digo"]].concat());
        assert!(!otra.texto.contains("Felicitaciones"), "{otra:?}");
    }
}
