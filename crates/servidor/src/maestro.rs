//! Las reglas del documento maestro del dueño (25-dic): situaciones que se repiten y en las que Órbita callaba o contestaba otra cosa. Cada una vale para cualquier
//! vehículo, no para una frase. Aquí no se pone ninguna cifra que no esté en el catálogo, en la reserva o en lo que dijo el cliente: cuánto se da por lo suyo, si se baja el
//! precio y si se recibe lo decide el dueño.

use std::sync::LazyLock;

use orbita_datos::catalogo::Vehiculo;
use orbita_datos::flujos::Linea;
use orbita_intenciones::{Intencion, Regex, limpiar, modelos, normalizar, patron};

use crate::flujos::{Adjunto, Contestacion, Situacion, frase, habla_del_suyo, saludando, ya_escrita};
use crate::{catalogo, hilo, lo_suyo, promesas};

/// Dice eso, y si hace falta le avisa al dueño. `None` si hoy ya se le dijo.
fn di(s: &Situacion, clave: &str, datos: &[(&str, &str)], ayuda: Option<&str>) -> Option<Contestacion> {
    let datos: Vec<(&str, &str)> = [("{trato}", promesas::trato(s.historia).0)].into_iter().chain(datos.iter().copied()).collect();
    let (texto, gancho) = frase(clave, s, &datos).filter(|x| !ya_escrita(&x.0, s) && !ya_escrita(&lo_suyo::en_femenino(&x.0), s))?;
    Some(Contestacion { texto, gancho, ayuda: ayuda.map(str::to_owned), etapa: Some("interesado"), ..Default::default() })
}

/// Lo que había antes de lo que falta contestar.
fn antes<'a>(s: &Situacion<'a>) -> &'a [Linea] {
    &s.historia[hilo::de_ahora(s.historia).len()..]
}

/// Lo último que se le escribió, seguido, del más nuevo al más viejo.
fn lo_ultimo(s: &Situacion) -> Vec<String> {
    antes(s).iter().take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).take(4).map(normalizar).collect()
}

/// Lo que va antes de mirar reservas y pagos.
pub(crate) fn primero(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    if !s.abierto {
        return None;
    }
    let junto = normalizar(&textos.join(" "));
    con_reserva(s, &junto).or_else(|| de_quien_es_el_nombre(s, textos)).or_else(|| ya_compro(s, textos)).or_else(|| saluda_y_quedo_algo(s, textos, pide))
}

/// Lo demás: ya se sabe que no es una queja, ni una despedida, ni un pago.
pub(crate) fn contestar(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    let junto = normalizar(&textos.join(" "));
    por_escrito(s, &junto)
        .or_else(|| por_su_numero(s, textos, &junto))
        .or_else(|| de_ese_color(s, &junto))
        .or_else(|| ofrece_menos_y_pide_fotos(s, &junto, pide))
        .or_else(|| del_suyo(s, textos, &junto, pide))
}

/// «Me pagan a fin de mes, ¿me espera?», con la reserva ya firmada: se le tranquiliza con lo que consta. Sin una reserva confirmada no se le asegura nada.
fn con_reserva(s: &Situacion, junto: &str) -> Option<Contestacion> {
    static ESPERA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(esper(a|as|an|ar|ame|eme|arme|enme|arian?|e)|aguant\w+)\b"));
    static COBRA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(fin(es)? de(l)? mes|quincena|decimo|cobro|cobrar|me (pagan|depositan|cancelan|van a (pagar|cancelar|depositar))|nos (pagan|van a (pagar|cancelar|depositar))|pago|dinero|plata)\b"));
    if !ESPERA.is_match(junto) || !COBRA.is_match(junto) {
        return None;
    }
    let firmada = s.tratos.iter().find(|t| t.contrato.as_deref() == Some("reserva"));
    if let Some(t) = firmada {
        let c = di(s, "reserva_firmada", &[], None)?;
        let texto = if t.moto { lo_suyo::en_femenino(&c.texto) } else { c.texto };
        return Some(Contestacion { texto, etapa: Some("negociando"), aviso: Some("Pide que se le espere para completar el pago: ya firmó la reserva".into()), ..c });
    }
    di(s, "espera_su_pago", &[], Some("Pide que se le espere hasta que le paguen: dile si se puede"))
}

/// «Erick Alejandro» … «?»: no entiende de quién es el nombre. No pregunta por un vehículo.
fn de_quien_es_el_nombre(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    if !textos.iter().all(|t| matches!(t.trim(), "?" | "??" | "???" | "¿?") || matches!(limpiar(t).as_str(), "quien" | "quien es" | "y ese quien es" | "quien es ese")) {
        return None;
    }
    let ultimo = antes(s).first().filter(|l| l.propio)?.texto.as_deref()?.trim();
    let p: Vec<&str> = ultimo.split_whitespace().collect();
    let un_nombre = (1..=4).contains(&p.len()) && p.iter().all(|x| x.chars().next().is_some_and(char::is_uppercase) && x.chars().all(char::is_alphabetic)) && modelos::modelo(ultimo).is_none() && orbita_intenciones::detectar(ultimo).is_empty();
    un_nombre.then(|| di(s, "es_mi_nombre", &[], None)).flatten()
}

/// «Ya compré, gracias»: se le felicita y se le pregunta, una vez. No se le vuelve a escribir por iniciativa propia.
pub(crate) fn ya_compro(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    if !s.abierto || !s.tratos.is_empty() || !antes(s).iter().any(|l| l.propio) || !(orbita_intenciones::ya_compro(textos) || textos.last().is_some_and(|t| orbita_intenciones::ya_compro(&[t]))) {
        return None;
    }
    // Ya se le preguntó alguna vez, aunque fuera con la otra versión.
    if s.historia.iter().any(|l| l.propio && l.texto.as_deref().is_some_and(|t| normalizar(t).contains("felicitaciones por tu compra") || normalizar(t).contains("felicitaciones por su compra"))) {
        return None;
    }
    di(s, "felicita_su_compra", &[], None).map(|c| Contestacion { calma: true, etapa: Some("descartado"), aviso: Some("Dice que ya compró: le pregunté cuál o dónde".into()), ..c })
}

/// «¿Ya está en camino?» … «Hola, ¿cómo está?»: se le saluda y se sigue en lo que quedó pendiente.
fn saluda_y_quedo_algo(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    static LLEGA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(ya (esta|estas|viene|vienes|llego|llegaste|salio|saliste) ?(en (el patio|camino|la puerta)|por aqui|aqui|amigo|pana|panita|mi)?|esta(s)? afuera|por donde (esta|viene|vienes)|a que hora (llega|llegas))\b"));
    static SALUDO: LazyLock<Regex> = LazyLock::new(|| patron(r"^((hola|buen[oa]?s?|dias?|tardes?|noches?|amig[oa]|pana|panita|mi|estimad[oa]|que|tal|dice|hay|mas|hace|como|esta|estas|le|te|va|se|encuentra|todo|bien|y|usted|tu)[ ,.!?]*)+$"));
    let pregunta = antes(s).first().filter(|l| l.propio && (l.fecha == 0 || s.historia[0].fecha - l.fecha < 12 * 3600))?.texto.as_deref()?;
    if !LLEGA.is_match(&normalizar(pregunta)) || !pregunta.contains('?') || !pide.iter().all(|i| i.es_social()) || !SALUDO.is_match(&normalizar(&textos.join(" "))) {
        return None;
    }
    di(s, "saludo_y_ya_viene", &[], None)
}

/// «No le escuché, ¿me lo puede escribir?», después de un audio.
fn por_escrito(s: &Situacion, junto: &str) -> Option<Contestacion> {
    static ESCRITO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b((por|es|en|de forma|mejor) escrito|escrito por favor|(me lo |me )?(puede|puedes|podria|podrias) (escribir(me|melo)?)|escriba(me|melo)|escribe(me|melo)|no (puedo|pude) (oir|escuchar|abrir) (el |los |su |sus |tu |tus )?audios?|no (escucho|oigo) (el |los |su |sus )?audios?|en texto)\b"));
    let mando_audio = antes(s).iter().take_while(|l| l.propio).take(6).any(|l| l.tipo != "texto");
    if !mando_audio || !ESCRITO.is_match(junto) {
        return None;
    }
    di(s, "por_escrito", &[], None).map(|c| Contestacion { aviso: Some("Pidió por escrito lo que le mandaste en audio".into()), ..c })
}

/// En el orden del catálogo en PDF: los carros, del más barato al más caro. Los que se fueron después de mandárselo también cuentan: ocupaban su puesto.
fn del_catalogo(v: &[Vehiculo], enviado: i64) -> Vec<&Vehiculo> {
    let mut l: Vec<&Vehiculo> = v.iter().filter(|x| !x.moto && x.precio.is_some_and(|p| p > 0) && (x.estado == "disponible" || (enviado > 0 && x.salio_en.is_some_and(|f| f > enviado)))).collect();
    l.sort_by_key(|x| (x.precio, x.id));
    l
}

/// «Me interesa el 3, 4, 5 y 12», después del catálogo: son los puestos de esa lista. Van solo esos, cada uno con su nombre.
fn por_su_numero(s: &Situacion, textos: &[&str], junto: &str) -> Option<Contestacion> {
    static NUMEROS: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(vehiculos?|carr(o|os|ito|itos)|autos?|numeros?|nro|num|opcion(es)?|puestos?|los|n)[ .:°º#]{1,3}(?:(?:numeros?|numero) )?#?(?P<n>\d{1,2}(?:(?: ?, ?| y | e | |, y | ?- ?)#?\d{1,2})*)\b(?: (?P<sigue>[a-z]+))?"));
    static SUELTOS: LazyLock<Regex> = LazyLock::new(|| patron(r"^(el |la |del )?#?(?P<n>\d{1,2})( por favor| porfa)?[ .?!]*$"));
    let mando = |l: &&Linea| l.propio && matches!(l.tipo.as_str(), "archivo" | "documento") || l.propio && l.texto.as_deref().is_some_and(|t| normalizar(t).contains("catalogo"));
    let enviado = s.historia.iter().take(60).find(mando)?;
    let c = NUMEROS.captures(junto).filter(|c| !c.name("sigue").is_some_and(|x| matches!(x.as_str(), "mil" | "km" | "kilometros" | "dolares" | "de" | "anos" | "puertas" | "pasajeros" | "personas" | "meses" | "dias" | "am" | "pm"))).or_else(|| {
        // «El 12», solo, cuando se le acababa de preguntar cuál.
        lo_ultimo(s).iter().any(|t| t.contains("cual")).then(|| SUELTOS.captures(junto)).flatten()
    })?;
    // «Los 15» de un día, o «los 80»: con «los» hacen falta dos o más.
    let n: Vec<usize> = c.name("n")?.as_str().split(|x: char| !x.is_ascii_digit()).filter_map(|x| x.parse().ok()).collect();
    if c.get(1).is_some_and(|x| x.as_str() == "los") && n.len() < 2 {
        return None;
    }
    let lista = del_catalogo(s.vehiculos, enviado.fecha);
    let suyos: Vec<(usize, &Vehiculo)> = n.iter().filter_map(|i| Some((*i, *lista.get(i.checked_sub(1)?)?))).collect();
    if suyos.is_empty() || suyos.len() != n.len() || suyos.len() > 8 {
        return None;
    }
    let (hay, ya_no): (Vec<_>, Vec<_>) = suyos.into_iter().partition(|x| x.1.estado == "disponible");
    if hay.is_empty() {
        return None;
    }
    let mut datos: Vec<String> = hay.iter().map(|(i, v)| format!("{i}. {}", crate::flujos::en_una_linea(v))).collect();
    datos.extend(ya_no.iter().map(|(i, v)| format!("{i}. {}: ya no lo tengo", catalogo::corto(v))));
    let ids: Vec<i64> = hay.iter().map(|x| x.1.id).collect();
    let c = di(s, "los_del_catalogo", &[("{datos}", &datos.join("\n"))], None)?;
    Some(Contestacion { texto: saludando(s, textos, &c.texto), adjunto: Some(if ids.len() == 1 { Adjunto::Vehiculo(ids[0]) } else { Adjunto::Opciones(ids) }), ..c })
}

/// «Otro igualito a ese gris» … «¿Cuál?» … «El negro»: solo dijo el color. Se le pregunta de qué tipo, no se le manda uno de otro color.
fn de_ese_color(s: &Situacion, junto: &str) -> Option<Contestacion> {
    static SOLO: LazyLock<Regex> = LazyLock::new(|| patron(r"^(el |la |uno |una |en |de color |color |quiero |busco |un |que sea )*(?P<c>negr[oa]|blanc[oa]|gris|plom[oa]|roj[oa]|azul|verde|amarill[oa]|platead[oa]|plata|dorad[oa]|beige|vino|celeste)( amigo| por favor| porfa| mi amigo)?[ .!]*$"));
    let color = SOLO.captures(junto)?.name("c")?.as_str().to_owned();
    if !lo_ultimo(s).iter().any(|t| t.contains("cual") || t.contains("que color")) {
        return None;
    }
    // Uno de ese color de los que se le acaban de mostrar: es ese, y lo contesta lo de siempre.
    if hilo::mostrados(antes(s), s.vehiculos).iter().any(|v| v.color.as_deref().is_some_and(|c| catalogo::de_color(&color, c))) {
        return None;
    }
    // Si hay de ese color, se le muestran; el tipo se pregunta cuando no hay ninguno (dueño, 25-dic, 23:23; afina el caso 17).
    if s.vehiculos.iter().any(|v| v.estado == "disponible" && v.color.as_deref().is_some_and(|c| catalogo::de_color(&color, c))) {
        return None;
    }
    di(s, "que_tipo_en_ese_color", &[("{datos}", &color)], None)
}

/// «Tengo 1.500, ¿me manda fotos?», por uno de 2.290: van las fotos y se le contesta lo del precio.
fn ofrece_menos_y_pide_fotos(s: &Situacion, junto: &str, pide: &[Intencion]) -> Option<Contestacion> {
    // «Quiero algo de 8.000, ¿tiene fotos?»: busca otro, no ofrece por el que vio.
    let busca = pide.contains(&Intencion::Tipo) || pide.contains(&Intencion::Catalogo) || [" algo ", " alguno ", " otro ", " que tiene"].iter().any(|x| format!(" {junto} ").contains(x));
    if !pide.contains(&Intencion::Fotos) || busca || habla_del_suyo(s) {
        return None;
    }
    let v = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible" && !v.fotos.is_empty())?;
    let (precio, tiene) = (v.dejado.or(v.precio)?, crate::negociar::monto(junto)?);
    // Con poca diferencia lo ve la negociación de siempre.
    if tiene * 100 >= precio * 90 || tiene * 100 < precio * 30 {
        return None;
    }
    let c = di(s, "fotos_y_que_suba", &[("{valor}", &catalogo::miles(tiene))], None)?;
    Some(Contestacion { adjunto: Some(Adjunto::Fotos(vec![v.id])), etapa: Some("negociando"), aviso: Some(format!("Ofrece ${} por {}", catalogo::miles(tiene), catalogo::hablado(v))), ..c })
}

/// Lo que se trata cuando da el suyo en parte de pago o lo quiere vender.
fn del_suyo(s: &Situacion, textos: &[&str], junto: &str, pide: &[Intencion]) -> Option<Contestacion> {
    if !s.tratos.is_empty() || !habla_del_suyo(s) {
        return None;
    }
    let negocia = |c: Contestacion| Contestacion { etapa: Some("negociando"), ..c };
    // «Indíqueles la moto»: que la vean los que deciden.
    static PRESENTA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(indique(les|le|lo)?|ensene(les|le)?|muestre(les|le|la)?|presente(les|la|lo)?|hableles|digales|dile a|pase(les|le)|mande(les|le))\b.{0,30}\b(la moto|el carro|el auto|mi moto|mi carro|la camioneta|el video|las fotos)\b"));
    // «Que se bajen un poquito, yo le encimo 300».
    static PONE: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:encim\w+|pong\w+|doy|daria|aument\w+|(?:de|la) diferencia)\b.{0,14}?\b(\d{2,5})\b|\b(\d{2,5}) (?:dolares )?(?:de diferencia|encima|adicional\w*|mas)\b"));
    static MULTA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(\d{2,5})\b.{0,12}\bmultas?\b|\bmultas? (de|por)( unos)? \$?(\d{2,5})\b"));
    static BAJA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(baj(e|en|ar|a|an)|ajust\w+|rebaj\w+|descuent\w+|descont\w+)\b"));
    if BAJA.is_match(junto) && let Some(c) = PONE.captures(junto) {
        let mut que = format!("los ${} de diferencia", catalogo::miles(c.get(1).or_else(|| c.get(2))?.as_str().parse().ok()?));
        let multa = MULTA.captures(junto).and_then(|c| c.get(1).or_else(|| c.get(4)).map(|x| x.as_str().to_owned()));
        if let Some(m) = &multa {
            que.push_str(&format!(" y la multa de ${m}"));
        }
        let pedido = format!("Pide que le bajen un poco: pone {que}. Dile si se puede");
        return di(s, "consulto_su_propuesta", &[("{datos}", &que)], Some(&pedido)).map(negocia);
    }
    if PRESENTA.is_match(junto) {
        return di(s, "lo_presento", &[], Some("Pide que presentes lo suyo a los responsables: avísale qué dicen")).map(negocia);
    }
    // «No tendría el efectivo para lo demás».
    static SIN_MAS: LazyLock<Regex> = LazyLock::new(|| patron(r"\bno (tengo|tendria|dispongo|cuento con|me alcanza|puedo (dar|poner))\b.{0,26}\b(efectivo|dinero|plata|diferencia|encima|adicional|para lo demas|lo demas|el resto|nada mas)\b"));
    if SIN_MAS.is_match(junto) {
        return di(s, "sin_diferencia", &[], None).map(|c| Contestacion { aviso: Some("No tiene para la diferencia: le dije que venga a ver qué se puede hacer".into()), ..negocia(c) });
    }
    // «Es un Taurus del 92 y tiene bastante deuda»: con la verdad por delante.
    static DEBE: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(bastante|mucha|harta|full|grande|alta|unos|como|debe|tiene)\b.{0,12}\b(deudas?|debe|adeuda|multas)\b|\bdebe (bastante|mucho|harto|\d)"));
    static VIEJO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(19[5-9]\d|del? (ano )?([5-9]\d))\b"));
    if DEBE.is_match(junto) && VIEJO.is_match(junto) && !textos.iter().any(|t| t.contains('?')) {
        return di(s, "viejo_y_debe", &[], Some("Ofrece su vehículo, antiguo y con deuda: mira si te conviene")).map(negocia);
    }
    // «¿Cuánto habría que encimarle?», «¿y aguanta un viaje largo?».
    static DIFERENCIA: LazyLock<Regex> = LazyLock::new(|| patron(r"\bcuanto\b.{0,24}\b(encim\w+|diferencia|aument\w+|pon(er|go|dria)|dar encima|de mas)\b"));
    static LEJOS: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(viajes? largos?|largo viaje|perder el viaje|viajar de gana|aguanta (el |un )?viaje|segur[oa] para viajar)\b"));
    let (cuanto, viaje) = (DIFERENCIA.is_match(junto), LEJOS.is_match(junto));
    if cuanto || viaje {
        let mut p: Vec<String> = vec![];
        if cuanto {
            p.extend(di(s, "veo_la_diferencia", &[], None).map(|c| c.texto));
        }
        if viaje {
            p.extend(di(s, "para_viajes_largos", &[], None).map(|c| c.texto));
        }
        // También pidió fotos de por dentro: van las que hay de ese.
        let v = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| pide.contains(&Intencion::Fotos) && v.estado == "disponible" && !v.fotos.is_empty());
        if v.is_some() {
            p.insert(0, "Ahí te van las fotos.".into());
        }
        if !p.is_empty() {
            let ayuda = match (cuanto, viaje) {
                (true, true) => "Quiere saber cuánto pondría de diferencia y si aguanta viajes largos: díselo antes de que viaje",
                (true, false) => "Quiere saber cuánto pondría de diferencia: díselo tú",
                _ => "Pregunta si aguanta un viaje largo: confírmale cómo está antes de que venga",
            };
            return Some(Contestacion { texto: p.join("\n\n"), adjunto: v.map(|v| Adjunto::Fotos(vec![v.id])), ayuda: Some(ayuda.into()), etapa: Some("negociando"), ..Default::default() });
        }
    }
    // «¿Y el precio del carro?»: el del nuestro, y cómo se ve lo suyo.
    // Si ya se le dijo en cuánto se le recibe lo suyo, van las cuentas (`lo_suyo::hacer_cuentas`).
    let del_carro = lo_suyo::lo_que_se_le_da(s).is_none() && pide.contains(&Intencion::Precio) && !lo_suyo::pregunta_cuanto(textos) && !textos.iter().any(|t| orbita_intenciones::tiene_uno(t)) && !["mi moto", "mi carro", "la mia", "el mio", "valoraria", "valoran"].iter().any(|x| junto.contains(x));
    if del_carro
        && let Some(v) = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible" && v.solo_contado != Some(true))
        && let Some(precio) = v.dejado.or(v.precio)
    {
        let n = catalogo::sin_confundir(v, s.vehiculos);
        let mut l = n.chars();
        let n: String = l.next().map(|c| c.to_uppercase().chain(l).collect()).unwrap_or_default();
        return di(s, "precio_y_lo_suyo", &[("{el_vehiculo}", &n), ("{valor}", &catalogo::miles(precio))], None).map(|c| Contestacion {
            // La primera vez que pregunta por él, con su foto.
            adjunto: (!crate::flujos::ya_lo_vio(s, v) && (v.tarjeta.is_some() || !v.fotos.is_empty())).then_some(Adjunto::Vehiculo(v.id)),
            aviso: Some(format!("Quiere {} dando el suyo", catalogo::hablado(v))),
            ..negocia(c)
        });
    }
    None
}

/// Preguntó algo del vehículo que no se sabe: se le dice que se consulta, y el dueño recibe la pregunta. Callar no (dueño, 25-dic).
pub(crate) fn lo_averiguo(s: &Situacion, c: Contestacion) -> Contestacion {
    static TECNICO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(frenos?|servo|hidraulic\w+|motor|caja|embrague|suspension|compresion|valvulas?|aceite|bujias?|inyec\w+|carburador|correa|cadena|direccion hidraulica|bateria|alternador|radiador|traccion|4x4|llantas?|rin|cilindraje|matricula|deudas?|multas?|traspaso|placa|repuestos?|consumo|gasta|torque|caballos)\b"));
    if c.omitida.is_none() || c.ayuda.is_none() || c.pausa || !s.abierto || lo_suyo::lo_ve_una_persona(s) {
        return c;
    }
    let pendientes = hilo::de_ahora(s.historia);
    let textos: Vec<String> = pendientes.iter().rev().filter(|l| l.tipo == "texto").filter_map(|l| l.texto.as_deref()).map(normalizar).collect();
    let pregunta = |t: &str| t.contains('?') || ["pregunt", " tiene ", " es ", " esta ", "cuanto", "como ", "que ", "sirve", "por que"].iter().any(|x| format!(" {t} ").contains(x));
    if textos.len() != pendientes.len() || !textos.iter().any(|t| TECNICO.is_match(t) && pregunta(t)) {
        return c;
    }
    match di(s, "lo_consulto_y_te_digo", &[], c.ayuda.as_deref()) {
        Some(x) => Contestacion { texto: x.texto, gancho: x.gancho, omitida: None, etapa: c.etapa.or(x.etapa), ..c },
        None => c,
    }
}
