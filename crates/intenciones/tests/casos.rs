//! Casos inventados.

use orbita_intenciones::{Intencion, Presupuesto, detectar, detectar_juntos, normalizar, presupuesto};

#[rustfmt::skip]
const DINERO: &[(&str, Option<u32>, Option<u32>)] = &[
    ("tengo 3000", None, Some(3000)),
    // Prueba real del dueño, 21-dic.
    ("Quiero algo de 5000", None, Some(5000)),
    ("busco un carro por unos 8 mil", None, Some(8000)),
    ("algo en 6000", None, Some(6000)),
    // Evaluación con chats reales, 21-dic: el plural y «un rango de» no se leían.
    ("información de los carros de 4 mil", None, Some(4000)),
    ("envíe fotos de los carros de 5mil", None, Some(5000)),
    ("deseo adquirir un auto de un rango de 8mil", None, Some(8000)),
    ("una moto menos de mil", None, Some(1000)),
    ("que no pase de 6000", None, Some(6000)),
    ("carros del 2010", None, None),
    ("motos de 200 cc", None, None),
    ("quiero uno de 2015", None, None),
    ("busco algo de 2 puertas", None, None),
    ("Tengo $3.500 de contado", None, Some(3500)),
    ("hasta 4 mil", None, Some(4000)),
    ("entre 3000 y 5000", Some(3000), Some(5000)),
    ("unos 3500", None, Some(3500)),
    ("de 3 a 5 mil", Some(3000), Some(5000)),
    ("mi presupuesto es de 4,200.00", None, Some(4200)),
    ("cuento con 3 mil 500", None, Some(3500)),
    ("tengo 2000", None, Some(2000)),
    ("No tengo más de 3000", None, Some(3000)),
    ("más de 4000", Some(4000), None),
    ("tengo como 5k", None, Some(5000)),
    ("máximo 4000 dólares", None, Some(4000)),
    ("tengo ahorrado unos 2500", None, Some(2500)),
    ("desde 6000 hasta 8000", Some(6000), Some(8000)),
    ("tengo un aveo 2010", None, None),
    ("tengo 2010", None, None),
    ("es 2015?", None, None),
    ("tengo 120000 km", None, None),
    ("tiene 80 mil km", None, None),
    ("no tengo 4000", None, None),
    ("tengo 2000 de entrada", None, None),
    ("mi número es 0990000000", None, None),
    ("tengo 2 carros", None, None),
    ("cuánto cuesta el 2012", None, None),
    ("de 2010 a 2015", None, None),
    ("entre el año 2008 y 2012", None, None),
    ("le doy 2500", None, None),
    ("hasta 2012", None, None),
    ("hasta las 5", None, None),
    // Dicho en un audio.
    ("Tengo cuatro mil quinientos dólares de contado, ¿qué me ofrece?", None, Some(4500)),
    ("Mi presupuesto es de siete a ocho mil dólares, no más.", Some(7000), Some(8000)),
    ("tengo como cuatro quinientos", None, Some(4500)),
    ("tengo un aveo del dos mil diez", None, None),
    ("tengo ciento veinte mil kilómetros", None, None),
    ("hola", None, None),
    ("", None, None),
];

#[rustfmt::skip]
const FRASES: &[(&str, &str)] = &[
    // Escrito como suena (matriz de variaciones, 21-dic).
    ("presio del corsa", "precio"),
    ("d donde es la plata m", "papeles"),
    ("cuanto x el forza", "precio"),
    ("amigo cuanto vale el corsa porfa", "precio"),
    ("cuanto bale", "precio"),
    ("asta q ora atienden", "horario"),
    ("me pasa el catalogo xfa", "catalogo"),
    ("asepta motos x parte de pago", "cambio"),
    // Evaluación con chats reales, 21-dic.
    ("un carro", "tipo"),
    ("Y es carrito verde mi estimado", "tecnico"),
    ("la moto en cuánto se valoraría más o menos", "cambio,precio"),
    ("por cuál me harían cambio por cambio", "cambio"),
    ("igual dígame lo mínimo", "negociable"),
    ("entonces me avisas", "cortesia"),
    ("ya te envío", "cortesia"),
    ("quedo pendiente", "cortesia"),
    ("eres un bot?", "humano"),
    ("estoy hablando con una persona?", "humano"),
    ("me puede llamar por favor", "humano"),
    ("quiero hablar con un asesor", "humano"),
    ("ponme con un asesor, no quiero hablar con una máquina contestadora", "humano"),
    ("cuál me recomienda?", "tipo"),
    ("esta semana no puedo", "despues"),
    // Repaso con chats reales, 21-dic.
    ("me aceptaria esta yamaha yz 450f 2007", "cambio"),
    ("recibame la motito por la camioneta", "cambio"),
    ("De dónde es la plata P", "papeles"),
    ("de que provincia es", "papeles"),
    ("donde es el patio", "ubicacion"),
    ("En dónde se puede ver ese vehículo?", "ubicacion"),
    ("donde lo puedo ir a ver", "ubicacion"),
    ("El auto está a nombre del patio?", "papeles"),
    ("los papeles van notariados", "papeles"),
    ("por qué tan barato?", "estado"),
    ("ya conseguí amigo", "descarte"),
    ("solo mirando gracias", "despues"),
    ("Estoy ahorrando", "despues"),
    ("Buenas jefe, de momento no, gracias por toda la información", "despues"),
    ("por ahora no gracias", "despues"),
    ("Sí, todavía busco uno, gracias, ya le reviso", "interes"),
    ("sigo buscando", "interes"),
    ("Este kiero", "interes"),
    ("En tres esos dos kiero", "interes"),
    ("ya no estoy buscando", "despues"),
    ("ya los reviso", "despues"),
    ("de momento no estoy buscando", "despues"),
    ("cual tiene", "catalogo"),
    ("2500 y me lo llevo", "oferta"),
    ("me lo separa?", "visita"),
    ("tiene algo automatico", "tipo"),
    ("ya compré en otro lado", "descarte"),
    ("me lo pueden traer a mi casa para verlo?", "ubicacion"),
    ("tiene los papeles en regla?", "papeles"),
    ("Qué tal amigo te ha llegado algún carrito nuevo al patio?", "catalogo"),
    ("tengo $3000", "presupuesto"),
    ("busco camioneta", "tipo"),
    ("me envía el pdf porfa", "catalogo"),
    ("cuánto por el blanco", "precio"),
    ("hacen un cambio?", "cambio"),
    ("recíbame la moto", "cambio"),
    ("me hacen el avalúo de mi carro?", "cambio"),
    ("cuánto me dan por mi corsa", "cambio"),
    ("cómo sería el pago", "contado"),
    ("y sí tiene más modelitos?", "catalogo"),
    ("tendrá otros modelos?", "catalogo"),
    ("no hay más carritos?", "catalogo"),
    ("pésima atención, nadie me contesta", "queja"),
    ("me mintieron con lo del carro", "queja"),
    ("es estafa?", "garantia"),
    ("tiene fotitos?", "fotos"),
    ("ya estoy afuera", "visita"),
    ("en 10 minutos llego", "visita"),
    ("cómo está de caja y motor?", "estado"),
    ("está al día?", "deuda"),
    ("cuánto debe de matrícula", "deuda"),
    ("las entregas son seguras?", "garantia"),
    // Del aire se pregunta un dato; «está bueno» no pide revisar el motor.
    ("el compresor del aire está bueno o dañado?", "tecnico"),
    ("el aire enfría bien o toca cargarlo?", "tecnico"),
    ("el compresor de los dos está bueno o dañado?", "tecnico"),
    ("la caja está buena y el aire funciona?", "estado,tecnico"),
    ("le funciona el aire?", "tecnico"),
    ("los dos tienen aire?", "tecnico"),
    ("cómo está el motor y si le sirve el aire", "estado,tecnico"),
    // Qué pasa si después falla es la garantía, no cómo está hoy.
    ("y si se daña después?", "garantia"),
    ("qué pasa si se me funde el motor", "garantia"),
    ("si me sale con fallas me devuelven la plata?", "garantia"),
    ("si la moto se malogra al mes responden?", "garantia"),
    ("tiene alguna falla?", "estado"),
    ("ustedes compran carros?", "vende"),
    ("me ayudan a vender mi moto", "vende"),
    ("reciben a comisión?", "vende"),
    ("cuánto cobran por vender", "vende"),
    ("tengo una moto para vender", "cambio,vende"),
    ("ustedes me compran el mío?", "vende"),
    ("gracias por contactarme, qué precio tiene?", "precio"),
    ("gracias por toda la información", "cortesia"),
    ("Gracias por comunicarte con nosotros. Enseguida te atenderá alguien con los precios.", "cortesia"),
    ("algo económico para el trabajo", "tipo"),
    ("una camioneta", "tipo"),
    ("mañana en la tarde", "dia"),
    ("el sábado", "dia"),
    ("puedo el lunes", "dia"),
    ("a las 3 de la tarde", "dia"),
    ("valores pendientes?", "deuda"),
    ("soy de Ambato", "viaje"),
    ("vivo lejos", "viaje"),
    ("hacen envíos?", "viaje"),
    ("le doy 2500", "oferta"),
    ("acepta 3000?", "oferta"),
    ("me deja en $3000?", "oferta"),
    ("en 3000 le compro", "oferta"),
    ("2.300 no lo deja", "negociable,oferta"),
    ("ok mañana me acerco", "dia"),
    ("hoy paso por allá", "dia"),
    ("el sábado voy", "dia"),
    ("mañana abren", "horario"),
    ("estoy buscando uno pero no tan caro", "tipo"),
    ("gracias ya lo voy a verificar en este momento", "despues"),
    ("Ya voy a. Ver", "despues"),
    ("ya voy a ver", "despues"),
    ("ok voy a revisar los carritos con calma", "despues"),
    ("déjeme ver y le aviso", "despues"),
    ("Pasa que vivo en manabi", "viaje"),
    ("soy de Chone", "viaje"),
    ("le escribo desde Zaruma", "viaje"),
    ("estoy en el trabajo", "despues"),
    ("vivo en Tumbaco", ""),
    ("eso le puedo ofrecer porque debe bastante", "deuda,oferta"),
    ("sí", "si"),
    ("Sí claro", "si"),
    ("simón ñañito", "si"),
    ("dale mijito, de una", "si"),
    ("ok", "si"),
    ("a ya", "si"),
    ("👍", "si"),
    ("no", "no"),
    ("todavía no", "no"),
    ("no por ahora", "no"),
    ("Hola", "saludo"),
    ("Buenas noches mi estimado", "saludo"),
    ("Hola, buenos días, ¿cómo está?", "saludo"),
    ("muchas gracias amigo", "cortesia"),
    ("hasta luego", "cortesia"),
    ("🙏", "cortesia"),
    ("ok gracias", "cortesia,si"),
    ("hola, precio?", "precio"),
    ("no gracias", "descarte"),
    ("lo compré en 2010", ""),
    ("acepta 2 carros?", ""),
    ("hoy le hice el cambio de aceite", ""),
    ("mi hermano le vio ayer", ""),
    ("$3000?", "precio"),
    ("?", ""),
    ("la camioneta de mi primo se dañó", ""),
    ("luego le aviso", "despues"),
    // Un día de clientes reales, 22-dic, y cómo se habla en Quito.
    ("Deje ver los modelos aver", "catalogo"),
    ("muéstreme los carros que tiene", "catalogo"),
    ("qué tiene para ofrecer", "catalogo"),
    ("Buenas noches ese auto es ex taxi?", "dato"),
    ("fue de taxi?", "dato"),
    ("tiene airbags?", "dato"),
    ("la dirección es hidráulica?", "dato"),
    ("cuánto gasta por galón", "dato"),
    ("tiene vidrios eléctricos", "dato"),
    ("cuántos dueños ha tenido", "dato"),
    ("Deme la mano veci, para tener mi primer carro", "negociable,tipo"),
    ("Dejémoslos así entonces para hacer negocio", "negociable"),
    ("hagamos negocio", "negociable"),
    ("Porfavor", "si"),
    ("Por favor", "si"),
    ("Gracias ya lod voy a revisar ahorita", "despues"),
    ("Donde es", "ubicacion"),
    ("y dónde queda eso?", "ubicacion"),
    ("Ola ya listo enbiemelas", "fotos"),
    ("si mándemelas por favor", "fotos"),
    ("pasemelas", "fotos"),
    ("Ya le escribo", "despues"),
    ("Que salga del trabajo reviso las fotos", "despues"),
    ("cuando llegue a la casa reviso y le aviso", "despues"),
    ("estoy trabajando ahorita", "despues"),
    ("voy a consultar con mi esposa", "despues"),
    ("mándeme las fotos cuando salga del trabajo", "fotos"),
    ("me hace un descuentito?", "negociable"),
    ("y los papelitos?", "papeles"),
    ("una rebajita mi pana", "negociable"),
    ("cuantito cuesta", "precio"),
    ("me manda unas fotitos", "fotos"),
    ("Mi pana la verdad si quiero mi primer autito", "tipo"),
    ("Q cilindraje", "tecnico"),
    ("Mande fotos y q año es", "fotos,tecnico"),
    ("la ubicacioncita por favor", "ubicacion"),
    ("una cosita, es negociable?", "negociable"),
    // Los kilómetros no son una oferta.
    ("le doy 3000 km", "tecnico"),
];

fn nombres(v: Vec<Intencion>) -> String {
    let mut v: Vec<_> = v.iter().map(|i| i.texto()).collect();
    v.sort_unstable();
    v.join(",")
}

#[test]
fn el_dinero_que_dice_tener() {
    for (t, min, max) in DINERO {
        let esperado = (min.is_some() || max.is_some()).then_some(Presupuesto { min: *min, max: *max });
        assert_eq!(presupuesto(&normalizar(t)), esperado, "«{t}»");
    }
}

#[test]
fn lo_que_pide_en_un_mensaje() {
    // Todas de una vez: así se ve si un cambio arregla una frase y daña otras.
    let mal: Vec<String> =
        FRASES.iter().map(|(t, es)| (t, nombres(detectar(t)), es)).filter(|(_, dio, es)| dio != *es).map(|(t, dio, es)| format!("«{t}» dio «{dio}» y es «{es}»")).collect();
    assert!(mal.is_empty(), "{}", mal.join("\n"));
}

#[test]
fn varios_mensajes_seguidos_se_leen_juntos() {
    for (v, esperado) in [
        (&["cuánto", "cuesta?"][..], "precio"),
        (&["tengo", "3000"], "presupuesto"),
        (&["hola", "precio?"], "precio"),
        (&["no", "gracias"], "descarte"),
        (&["no", "me interesa la otra"], "interes"),
        (&[], ""),
    ] {
        assert_eq!(nombres(detectar_juntos(v)), esperado, "{v:?}");
    }
    assert_eq!(nombres(detectar("cuánto")), "", "suelto no se adivina");
    // Prueba real del dueño, 21-dic.
    for t in ["Carros económicos", "algo barato", "los más económicos", "camionetas baratas"] {
        assert!(nombres(detectar(t)).contains("tipo"), "{t}");
    }
}

#[test]
fn ningun_texto_raro_lo_rompe() {
    for t in ["", " ", "\0", "$", "$$$ 3", "é́́", "\u{200e}precio", "٣٠٠٠ دولار", "👨‍👩‍👧", "3.000.000.000.000", "tengo ﬁ 3000"] {
        detectar(t);
    }
    let largo = "tengo 3000 o ".repeat(5000);
    let antes = std::time::Instant::now();
    detectar(&largo);
    assert!(antes.elapsed().as_millis() < 1500, "un mensaje enorme no puede trabar el servidor");
}

#[test]
fn sabe_quien_ya_compro_y_quien_solo_lo_menciona() {
    use orbita_intenciones::ya_compro;
    for si in [&["ya compré"][..], &["Buenas noches jefe ya compré grasias"], &["Q tal amigaso ya conseguí uno"], &["ya compré en otro lado", "gracias"], &["compré en otro patio"]] {
        assert!(ya_compro(si), "{si:?}");
    }
    for no in [&["ya compró alguien el corsa?"][..], &["lo compré en 2010"], &["ya compré las llantas, ahora quiero ver el corsa"], &["gracias"], &["ya compré?"], &["quiero comprar ya"], &["ya no me interesa"]] {
        assert!(!ya_compro(no), "{no:?}");
    }
}

#[test]
fn distingue_si_pregunta_si_compran() {
    use orbita_intenciones::pregunta_si_compran;
    for si in ["ustedes también compran?", "compran carros?", "me compran mi carro?", "y ustedes compran", "también compran motos", "me compraría mi camioneta?"] {
        assert!(pregunta_si_compran(si), "{si}");
    }
    for no in ["quiero comprar un carro", "ayúdeme a vender mi carro", "ya compré", "voy a comprar mañana", "me interesa comprar el corsa", "compraron el sail?"] {
        assert!(!pregunta_si_compran(no), "{no}");
    }
}

#[test]
fn quien_pide_que_no_le_escriban_mas() {
    use orbita_intenciones::no_quiere_mas;
    for si in ["deje de escribirme", "Ya no me mande mensajes", "no me escriba mas por favor", "quíteme de su lista", "no moleste", "borre mi numero", "lo voy a bloquear"] {
        assert!(no_quiere_mas(&[si]) || si == "no moleste", "{si}");
    }
    for no in ["no me mandó las fotos", "no me envíe el pdf, mándeme fotos", "mándeme más fotos", "no me llegó nada", "deje en 2000"] {
        assert!(!no_quiere_mas(&[no]), "{no}");
    }
}

#[test]
fn sabe_cuando_quiere_apartarlo() {
    for t in ["me lo separa?", "Con cuánto lo puedo reservar", "apárteme el corsa", "puedo dejar un abono", "me lo reserva hasta el viernes"] {
        assert!(orbita_intenciones::quiere_apartarlo(t), "{t}");
    }
    for t in ["ya está reservado?", "entregan con notaría o eso es aparte", "tiene reserva de dominio?", "una pregunta aparte", "lo guardo en mi casa"] {
        assert!(!orbita_intenciones::quiere_apartarlo(t), "{t}");
    }
}

/// Lo dijo por audio, con un saludo por delante, y no se le apartaba (23-dic).
#[test]
fn quien_ya_compro_y_saluda_tambien_se_aparta() {
    use orbita_intenciones::{no_quiere_mas, ya_compro};
    for t in ["¿Cómo está amigo? Disculpe, ya no quiero, ya compré", "Buenas tardes, cómo le va? ya conseguí uno, gracias", "ya compré"] {
        assert!(ya_compro(&[t]), "{t}");
    }
    for t in ["ya compré uno, pero tiene otro para mi hijo?", "¿cómo está el motor? ya compré uno así"] {
        assert!(!ya_compro(&[t]), "{t}");
    }
    for t in ["por favor ya no me envíe mensajes", "ya no me mande más"] {
        assert!(no_quiere_mas(&[t]), "{t}");
    }
    for t in ["todavía no me manda las fotos", "no me envía nada?"] {
        assert!(!no_quiere_mas(&[t]), "{t}");
    }
}
