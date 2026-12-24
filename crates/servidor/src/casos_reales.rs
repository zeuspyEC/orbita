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

/// «C: …» lo escribió el cliente; «O: …», el negocio; «F:», una foto del cliente que no es de las nuestras. Del más viejo al más nuevo.
fn historia(l: &[&str]) -> Vec<Linea> {
    let n = l.len() as i64;
    let mut h: Vec<Linea> = l
        .iter()
        .enumerate()
        .rev()
        .map(|(i, x)| {
            let (quien, t) = x.split_once(':').expect("quién lo dijo");
            let foto = quien == "F";
            Linea { texto: (!foto).then(|| t.trim().to_owned()), propio: quien == "O", tipo: if foto { "imagen" } else { "texto" }.into(), fecha: AHORA - (n - i as i64) * 20 }
        })
        .collect();
    hilo::sin_lo_reenviado(&mut h);
    hilo::con_presupuesto(&mut h);
    h
}

fn contesta_con(l: &[&str], interes: i32, cita: Option<(i64, bool)>, frases: &[(&str, &str)]) -> Contestacion {
    contesta_en(l, interes, cita, frases, &patio(), &[])
}

fn contesta_en(l: &[&str], interes: i32, cita: Option<(i64, bool)>, frases: &[(&str, &str)], v: &[Vehiculo], saberes: &[Saber]) -> Contestacion {
    let suyas: Vec<(String, String)> =
        [("direccion", "Estamos en la Calle Inventada y Otra Calle.")].iter().chain(frases).map(|(a, b)| ((*a).into(), (*b).into())).collect();
    let respuestas: Vec<Respuesta> = [("horario", "Atiendo de 8:30 a 17:30"), ("ubicacion", "Estamos en el norte"), ("papeles", "Tengo los papeles firmados"), ("credito", "Solo de contado"), ("contado", "Efectivo o tarjeta")]
        .iter()
        .enumerate()
        .map(|(i, (tema, texto))| Respuesta { id: i as i64 + 1, tema: (*tema).into(), texto: (*texto).into() })
        .collect();
    let reglas: Vec<Regla> = recomendadas().into_iter().zip(1..).map(|(r, id)| Regla { id, ..r }).collect();
    let h = historia(l);
    let a = Ajustes { citas_solas: true, dias: vec![1, 2, 3, 4, 5, 6, 7], desde: 0, hasta: 1440, citas_desde: 510, citas_hasta: 1050, zona: -300, ..Default::default() };
    contestar(&Situacion {
        historia: &h,
        primero: false,
        abierto: true,
        ajustes: &a,
        reglas: &reglas,
        respuestas: &respuestas,
        vehiculos: v,
        dichos: &[],
        turno: 0,
        casos: &[],
        citas: false,
        ahora: AHORA,
        frases: &suyas,
        ganchos: &SIN_GANCHOS,
        interes,
        cita,
        catalogo_dado: true,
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
    let s = Situacion { historia: h, primero: false, abierto: true, ajustes: &a, reglas: &[], respuestas: &[], vehiculos: v, dichos: &[], turno: 0, casos: &[], citas: false, ahora: AHORA, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: true, saberes: &[], leido: None, tratos: &[], imagenes: &[] };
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
    dice(&contesta(&["C: dónde están ubicados?", "F:"]), &["Calle Inventada"], &[]);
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
    dice(&c, &["Súbale un poquito", "negocio"], &[]);
    assert!(c.aviso.as_deref().is_some_and(|a| a.contains("$4.600") && a.contains("$5.000")) && negociar::nivel(c.aviso.as_deref().unwrap()) == 3, "{c:?}");
    // Casi lo que cuesta: que venga y se cierra. Muy poco: también en el patio.
    dice(&contesta(&[&megane[..], &["C: le doy 4900"]].concat()), &["lo cerramos"], &["un poquito"]);
    dice(&contesta(&[&megane[..], &["C: le doy 2500"]].concat()), &["me queda bajo", "Venga mañana a verlo"], &[]);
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
    assert!(datos(&[&placas[..], &["C: AB123C", "C: Esa es la de la 200", "C: CD456E"]].concat(), "Q dice").contains("ya lo reviso"));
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
    assert!(c.texto.contains("Calle Inventada") && c.ayuda.is_none(), "{c:?}");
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
    assert!(c.texto.contains("Con eso conversamos") && c.texto.contains("te espero mañana") && c.cita.is_some() && c.aviso.as_deref().is_some_and(|a| a.contains("$4.900")), "{c:?}");
    // Ya casi se cierra por hoy: también se le contesta el precio.
    let c = de("4900 y voy hoy mismo");
    assert!(c.texto.contains("Con eso conversamos") && c.texto.contains("mañana"), "{c:?}");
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
    assert!(de("tengo ahorita dos mil y a fin de mes me pagan, me puede esperar?").texto.contains("reserva"));
    // Cuál le recomienda: de los que vio, lo de cada uno. Si no vio ninguno, primero con cuánto cuenta.
    let c = contesta(&[&LOS_CORSA[..], &["C: cuál me recomienda?"]].concat());
    assert!(c.texto.contains("Depende para qué") && c.texto.contains("$4.100") && c.texto.contains("$4.300") && c.adjunto.is_none(), "{c:?}");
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
        crate::flujos::insistir(&Situacion { historia: &h, primero: false, abierto: true, ajustes: &a, reglas: &[], respuestas: &[], vehiculos: &v, dichos: &[], turno: 0, casos: &[], citas: true, ahora: AHORA, frases: &[], ganchos: &SIN_GANCHOS, interes: 10, cita: None, catalogo_dado: vio, saberes: &[], leido: None, tratos: &[], imagenes: &[] }, &regla).texto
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
        ("asta cuanto me deja", "la manito"),
        ("si se puede bajar algo voy", "la manito"),
        ("me puede yamar", "te llamo"),
        ("me manda la ubi", "Calle Inventada"),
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
    assert!(!c.texto.contains("no me queda") && c.texto.contains("lo reviso"), "{c:?}");
    let c = tras(&moto, &["cuánto me dan"]);
    assert!(c.texto.contains("viéndola aquí en el patio") && c.ayuda.is_none() && c.aviso.is_some(), "{c:?}");
    // Vive lejos: no se le hace viajar sin saber cuánto. Y «¿cuánto valoran esa?», ante una nuestra, pregunta por la nuestra.
    assert!(tras(&[&moto[..], &["C: son 4 horas de viaje", "O: Ya mi amigo"]].concat(), &["cuánto me dan"]).ayuda.is_some());
    assert!(!tras(&["C: fotos de camionetas", "O: Chevrolet D-Max 2008 · $9.000"], &["y en cuánto valoran esa?"]).texto.contains("sin compromiso"));
    // Cuánto le dan ya lo sabe el dueño; lo que pide después se le contesta igual.
    let ya = [&moto[..], &["C: es una bajaj 2020, cuánto me dan", "O: Eso te lo digo viéndola aquí en el patio, sin compromiso", "O: ¿Qué día la traes?"]].concat();
    let c = tras(&ya, &["pero más o menos cuánto me dan", "puedo ir mañana?"]);
    assert!(c.cita.is_some() && c.ayuda.is_none() && c.aviso.is_some(), "{c:?}");
    assert!(tras(&ya, &["pero más o menos cuánto me dan"]).ayuda.is_some());
    // De lejos lo dijo antes.
    let c = tras(&["C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000", "C: soy de Loja", "O: No te preocupes"], &["me lo puede enviar?"]);
    assert!(c.aviso.as_deref().is_some_and(|a| a.contains("entregas")), "{c:?}");
    assert!(tras(&moto, &["cómo hacemos el pago"]).texto.contains("Efectivo"));
    // Le alcanza y dice que está caro: regatea.
    let c = tras(&["C: tengo 5500", "O: Listo", "C: el megane", "O: Renault Megane 1.6 M/T 2005 · $5.000"], &["está caro"]);
    assert!(c.texto.contains("manito"), "{c:?}");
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
    assert!(c.texto.contains("aquí en el patio") && c.ayuda.is_none(), "{c:?}");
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
        contestar(&Situacion { historia: &h, primero: false, abierto: true, ajustes: &a, reglas: &reglas, respuestas: &[], vehiculos: &v, dichos: &[], turno: 0, casos: &[], citas: true, ahora: 20_810 * 86_400 + 14 * 3600, frases: &[], ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: true, saberes: &[], leido: None, tratos: &[], imagenes: &[] })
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
    contestar(&Situacion { historia: &h, primero: false, abierto: true, ajustes: &a, reglas: &reglas, respuestas: &respuestas, vehiculos: &v, dichos: &[], turno: 0, casos: &[], citas, ahora, frases: &suyas, ganchos: &SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: true, saberes: &[], leido: None, tratos: &[], imagenes: &[] })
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
    assert!(c.texto.contains("Calle Inventada") && c.texto.contains("Hoy no atendemos, te espero mañana o el viernes 25"), "{c:?}");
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
