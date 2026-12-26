//! Lo que se pregunta a continuación, con pocas palabras y dando por sabido lo anterior: «¿en total cuánto me saldría?», «¿no es mucho?», «la más barata, ¿cuánto carga?».
//! Suelto no dice nada; con lo que se venía hablando se entiende. Se contestaba «no te entendí bien» (octava tanda del simulacro, 25-dic).

use std::sync::LazyLock;

use orbita_datos::catalogo::Vehiculo;
use orbita_intenciones::{Intencion, Regex, limpiar, lugares, normalizar, patron};

use crate::flujos::{Adjunto, Contestacion, Situacion, frase, saludando, todas, ya_escrita};
use crate::{catalogo, directo, frases, hilo, lo_suyo, promesas, recomendar, viaje};

fn di(s: &Situacion, clave: &str, mas: &[(&str, &str)]) -> Option<Contestacion> {
    let datos: Vec<(&str, &str)> = std::iter::once(("{trato}", promesas::trato(s.historia).0)).chain(mas.iter().copied()).collect();
    let (texto, gancho) = frase(clave, s, &datos).filter(|x| !ya_escrita(&x.0, s))?;
    Some(Contestacion { texto, gancho, etapa: Some("interesado"), ..Default::default() })
}

/// Lo sabe el dueño: se le confirma y se le pregunta a él, una vez.
pub(crate) fn lo_confirma(s: &Situacion, de: Option<i64>, textos: &[&str], aviso: String) -> Option<Contestacion> {
    let c = di(s, "dato_confirmo", &[]).or_else(|| di(s, "eso_tambien", &[]))?;
    Some(Contestacion { pregunta: Some((de, textos.join(" · "))), aviso: Some(aviso), ..c })
}

pub(crate) fn contestar(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    let t = normalizar(&textos.join(" "));
    // Un pago que se atrasa se cuenta con muchas palabras.
    if let Some(c) = no_le_pagan(s, &t) {
        return Some(c);
    }
    // Uno largo pide varias cosas: tiene su propio camino.
    if t.split_whitespace().count() > 25 {
        return None;
    }
    sin_ese(s, textos)
        .or_else(|| se_equivoco(s, &t, textos, pide))
        .or_else(|| ese_color_no(s, &t))
        .or_else(|| lo_piensa(s, &t, textos))
        .or_else(|| si_me_entiende(s, &t))
        .or_else(|| le_falta_poco(s, &t, textos))
        .or_else(|| en_otro_lado(s, &t))
        .or_else(|| cual_de_esos(s, &t))
        .or_else(|| cual_ese(s, textos).filter(|_| [" a ver ese ", " a ver esa ", " haber ese ", " ese ", " esa "].contains(&format!(" {} ", limpiar(&t)).as_str())))
        .or_else(|| queda_al_dia(s, &t))
        .or_else(|| caro_de_mantener(s, &t))
        .or_else(|| que_lo_piense(s, &t))
        .or_else(|| muy_viejo(s, &t, pide))
        .or_else(|| no_se_decide(s, &t))
        .or_else(|| por_numero(s, &t, textos))
        .or_else(|| fotos_de_uno_que_no_esta(s, textos, pide))
        .or_else(|| si_me_baja(s, &t, textos))
        .or_else(|| ya_tiene_la_plata(s, &t, pide))
        .or_else(|| cuanto_cobra(s, &t, pide))
        .or_else(|| cambia_por_otra_cosa(s, &t, textos))
        .or_else(|| si_se_dana(s, &t))
        .or_else(|| en_total(s, &t, textos))
        .or_else(|| es_mucho(s, &t))
        .or_else(|| cuanto_carga(s, &t, textos))
        .or_else(|| donde_se_baja(s, &t))
        .or_else(|| de_tamano(s, &t, textos, pide))
        .or_else(|| la_diferencia(s, &t, textos))
        .map(|c| Contestacion { texto: saludando(s, textos, &c.texto), ..c })
}

/// «Tengo un problema con el pago del miércoles, ¿me ayuda hasta fin de mes?»: de un trato ya hecho decide el dueño. Se le preguntaba qué carro busca (examen con chats reales, 25-dic).
fn no_le_pagan(s: &Situacion, t: &str) -> Option<Contestacion> {
    static PROBLEMA: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(problema|inconveniente|percance|atraso|retraso)\w* con (el|mi|un|lo del|los) (pago|deposito|saldo|abono|sueldo|dinero|plata)\w*\b|\b(no (me |nos )?(han pagado|pagan|pagaron|depositaron|han depositado)|(me|nos) (atrasaron|retrasaron) (el|mi) (pago|sueldo))\b.{0,120}\b(hasta|plazo|espera\w*|ayud\w*|aguant\w*)\b|\bno (voy a poder|puedo|podre|alcanzo a) (pagarle|completarle|depositarle|cancelarle)\b")
    });
    // «¿Y si no puedo pagarle?», antes de tener nada, es otra pregunta.
    if !PROBLEMA.is_match(t) || s.primero || t.contains(" si no ") {
        return None;
    }
    const AYUDA: &str = "Se le atrasa un pago y pide que lo esperes: contéstale tú";
    let c = di(s, "se_le_atrasa", &[])?;
    Some(Contestacion { ayuda: Some(AYUDA.into()), entrega: true, etapa: Some("negociando"), ..c })
}

/// «Ah, TSV, se me fue mal»: corrige lo que él mismo escribió. No pide nada, y se le preguntaba qué carrito busca (un cliente real, 25-dic).
fn se_equivoco(s: &Situacion, t: &str, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    static MAL: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(se me (envio|fue|mando|escribio|paso|puso) (mal|sin querer|por error)|(lo |la )?(escribi|mande|envie|puse|digite) mal|me equivoque( de| al| en)?|fue (un )?error (mio|de dedo|de tipeo)|error de dedo)\b")
    });
    if !MAL.is_match(t) || t.split_whitespace().count() > 12 || textos.iter().any(|x| x.contains('?')) || !pide.iter().all(|i| i.es_social()) {
        return None;
    }
    let v = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible" && s.cita.is_none())?;
    di(s, "se_equivoco", &[("{el_vehiculo}", catalogo::hablado(v).as_str())])
}

/// «Mmm no sé la verdad», «está barato», «hecho», «ese entonces»: habla del que se le mostró sin pedir nada. Se quedaba sin respuesta, o se le mandaban otros
/// (decimoquinta tanda, 25-dic). Se concreta por ese; si duda, se le pregunta por qué.
fn lo_piensa(s: &Situacion, t: &str, textos: &[&str]) -> Option<Contestacion> {
    static DUDA: LazyLock<Regex> = LazyLock::new(|| patron(r"^((m+|uy|chuta|pues|bueno|a ver|eh|la verdad|amigo|sinceramente|yo) )*(no se|nose|estoy (dudando|indecis[oa])|no estoy segur[oa]|tengo mis dudas|lo dudo)( (la verdad|todavia|aun|que hacer|si me conviene|bien|amigo|mijo|pana))*$"));
    static DE_ACUERDO: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"^(m+|uy|bueno|ya|ok|listo|pues|si|a ver)? ?(hecho|de una|le creo|ese (entonces|mismo|nomas|sera)|a ver ese|esta (barato|bonito|lindo|bien|bueno|chevere|bacan|tentador)|ta (barato|bonito|lindo|bien|bueno|chevere|bacan)|me convence|me gusto|ya (le )?(entiendo|entendi)|entendido|me animo)( (el precio|ese|el carro|la verdad|amigo|pana|mijo))?$")
    });
    static ESPERA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(no me (falle|falles|quede mal|deje plantad[oa])|ahi (nos vemos|estare)|le llevo (la plata|el dinero|el efectivo|todo)|llevo (la plata|el dinero|el efectivo))\b"));
    let t = limpiar(t);
    if textos.iter().any(|x| x.contains('?')) || !s.tratos.is_empty() {
        return None;
    }
    if s.cita.is_some() {
        return if ESPERA.is_match(&t) && t.split_whitespace().count() <= 8 { di(s, "aqui_te_espero", &[]) } else { None };
    }
    static SE_ANIMA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(ya |si )?me (animo|animé|decidi)( por (ese|esa|el|ella))?$"));
    let clave = if DUDA.is_match(&t) { "lo_piensa" } else if DE_ACUERDO.is_match(&t) || SE_ANIMA.is_match(&t) && !t.contains(" si ") && !t.contains(" no ") { "concreta_ese" } else { return None };
    let v = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible")?;
    di(s, clave, &[("{el_vehiculo}", catalogo::hablado(v).as_str())])
}

/// Cuenta algo sin pedir nada («somos 6 en la casa», «es todo lo que tengo») y se viene hablando de uno: se le escucha y se sigue con ese, una vez. Callar era
/// dejarlo hablando solo. Lo personal lo ve el dueño: ahí no se le habla de carros.
/// Cuenta algo de su vida: una enfermedad, un robo, que está trabajando. Recibe el texto normalizado.
pub(crate) fn es_personal(t: &str) -> bool {
    static PERSONAL: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(enferm\w*|hospital\w*|clinica|operaron|fallec\w*|murio|muerte|velorio|luto|accident\w*|emergencia|robaron|asaltaron|reunion|trabajando|ocupad[oa]|manejando|en clases?|calamidad)\b")
    });
    PERSONAL.is_match(t)
}

pub(crate) fn comenta(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    let t = normalizar(&textos.join(" "));
    let ultimo = &s.historia[hilo::de_ahora(s.historia).len()..];
    // «No le entiendo»: a eso no se le contesta «le entiendo» (examen con chats reales, 25-dic). Lo ve una persona.
    static NO_ENTIENDE: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(no|ni|tampoco|nada) (se |le |te |les |me |lo |la )*(entiend\w*|entend\w+|comprend\w+|capt\w+)\b|\bentiendo nada\b|\b(no (me )?quedo claro|como asi)\b"));
    if NO_ENTIENDE.is_match(&t) {
        return None;
    }
    // Solo si lo último lo dijo Órbita: tras una persona, sigue ella.
    let seguia_ella = ultimo.first().is_some_and(|l| l.propio);
    if s.primero || !s.abierto || s.cita.is_some() || !s.tratos.is_empty() || !seguia_ella || es_personal(&t) || !(2..=15).contains(&t.split_whitespace().count()) || lo_suyo::lo_ve_una_persona(s) || hilo::queda_en_avisar(s.historia) {
        return None;
    }
    let v = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible")?;
    let c = di(s, "comenta_de_ese", &[("{el_vehiculo}", catalogo::hablado(v).as_str())])?;
    Some(Contestacion { aviso: Some(format!("Comentó algo de {}: «{}»", catalogo::hablado(v), textos.join(" · "))), ..c })
}

fn con_ese(s: &Situacion, clave: &str) -> Option<Contestacion> {
    let v = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible")?;
    let precio = v.precio.filter(|p| *p > 0).map(|p| format!("${}", catalogo::miles(p)));
    di(s, clave, &[("{el_vehiculo}", catalogo::hablado(v).as_str()), ("{precio}", precio.as_deref()?)])
}

/// «Ayer pasé por ahí pero no lo vi»: vino, y no vio el que buscaba. Se le contestaba «qué bueno que vino, ¿qué le pareció?».
pub(crate) fn no_lo_vio(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(pase|pasamos|fui|fuimos|estuve|estuvimos|vine|vinimos)\b.{0,40}\bno (lo|la|le) (vi|vimos|halle|encontre|encontramos)\b"));
    if s.primero || !R.is_match(&normalizar(&textos.join(" "))) {
        return None;
    }
    Some(Contestacion { aviso: Some("Vino al patio y no vio el que buscaba".into()), ..con_ese(s, "no_lo_vio")? })
}

/// «Ya me estafaron una vez comprando por internet», «no doy un dólar sin ver el carro»: tiene miedo, no se queja de aquí. Se quedaba callada.
pub(crate) fn desconfia(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\bme (estafaron|enganaron|robaron|vieron la cara)\b.{0,40}\b(vez|antes|internet|facebook|face|comprando|otr[oa]|por eso|marketplace)\b|\b(una vez|ya|antes|en otr[oa] \w+) me (estafaron|enganaron|vieron la cara)\b|\bno (le )?(doy|pago|deposito|mando|transfiero|suelto|adelanto) (ni )?(un|nada|dinero|plata|ningun)\b.{0,24}\b(sin|hasta|antes de) (que )?(ver|verlo|verla|probar\w*|revisar\w*|conocer\w*|vea)\b")
    });
    // Si lo dice de aquí, lo atiende una persona.
    let t = normalizar(&textos.join(" "));
    if !R.is_match(&t) || ["ustedes", "usted me", "denunci", "devuel"].iter().any(|x| t.contains(x)) || !s.tratos.is_empty() {
        return None;
    }
    di(s, "desconfia", &[])
}

/// «¿Si pago eso ya queda limpio?»: pregunta si con lo que debe queda al día. Se quedaba callada, porque lo que debe ya se había dicho.
fn queda_al_dia(s: &Situacion, t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(pag\w+|cancel\w+|con) (eso|esa deuda|esos|esa plata|lo que debe|esos? valor\w*)\b.{0,30}\b(queda\w*|esta\w*|sale) (ya )?(limpi|al dia|sin deud|solvente|libre|todo)"));
    let v = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|_| R.is_match(t))?;
    let debe = v.matricula.as_deref()?.split_once("Debe $")?.1.split(|c: char| !(c.is_ascii_digit() || c == '.')).next()?.trim_end_matches('.').to_owned();
    di(s, "queda_al_dia", &[("{el_vehiculo}", catalogo::hablado(v).as_str()), ("{debe}", debe.as_str())])
}

/// «¿No me va a salir caro de mantener?»: miedo a los gastos. No se le promete nada: que lo revise su mecánico, que es quien se lo puede decir.
fn caro_de_mantener(s: &Situacion, t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(car[oa]s?|costos[oa]s?|barat[oa]s?|dificil) (de|para|en) (mantener\w*|mantenimiento|arreglar\w*|reparar\w*)\b|\b(mantenimiento|mantenerlo|mantenerla) (es |sale |no es |no sale )?(muy )?(car|costos|barat)\w+\b"));
    if !R.is_match(t) {
        return None;
    }
    let v = catalogo::que_le_interesa(&[t], None, s.vehiculos).into_iter().map(|x| x.0).next().or_else(|| hilo::el_de_ahora(s.historia, s.vehiculos)).filter(|v| v.estado == "disponible")?;
    di(s, "caro_de_mantener", &[("{el_vehiculo}", catalogo::hablado(v).as_str())])
}

/// «Piénselo y me avisa», después de ofrecer un precio: espera una respuesta. La da el dueño.
fn que_lo_piense(s: &Situacion, t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"^ ?(?:(?:bueno|ya|ok|entonces|si|dele|listo) )*(piens[ea]lo|analicelo|consultelo|conversel[oa]|preguntele|vealo|digame si si)\b.{0,40}$"));
    if s.primero || !R.is_match(t) {
        return None;
    }
    Some(Contestacion { aviso: Some("Espera que le digas si aceptas lo que ofreció".into()), calma: true, ..di(s, "que_lo_piense", &[])? })
}

/// «Es que no me decido», «estoy entre los dos»: se le ayuda a escoger. Se quedaba callada.
fn no_se_decide(s: &Situacion, t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(no (me|nos) (decid\w+|animo)|no (se|sabemos) (cual|por cual|que hacer|si)|indecis\w+|estoy (en duda|dudando|entre (los|las|el|la|ese|esos))|tengo dudas?)\b"));
    if s.primero || !R.is_match(t) {
        return None;
    }
    let uno = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible").map(catalogo::hablado);
    match uno {
        Some(v) => di(s, "no_se_decide_de_ese", &[("{el_vehiculo}", v.as_str())]),
        None => di(s, "no_se_decide", &[]),
    }
}

/// «No, muy viejito para mí»: no le gustó por el año. Se le despedía; se le ofrece buscar más nuevo.
pub(crate) fn muy_viejo(s: &Situacion, t: &str, pide: &[Intencion]) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(muy|demasiado|bien|bastante|esta) (viej|antigu|anej)\w+\b"));
    if s.primero || !pide.contains(&Intencion::Descarte) || !R.is_match(t) || orbita_intenciones::presupuesto(t).is_some() || t.contains(" compre ") {
        return None;
    }
    di(s, "muy_viejo", &[])
}

/// «¿De esos cuál tiene aire?», «¿alguno es automático?»: se mira en los que se le acaban de pasar. Se le preguntaba «¿de cuál?».
fn cual_de_esos(s: &Situacion, t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(cual|cuales|alguno|alguna|algun[oa]s?|hay) (de (esos|esas|estos|estas|ellos|los que) )?.{0,14}\b(aire|automatic\w+|manual\w*|mecanic[oa]s?|diesel|gasolina|4 ?(x|por) ?4)\b"));
    let c = R.captures(t)?;
    let que = c.name("que").map_or_else(|| c.get(0).map(|x| x.as_str().split_whitespace().last().unwrap_or_default()).unwrap_or_default().to_owned(), |x| x.as_str().to_owned());
    let vistos: Vec<&Vehiculo> = hilo::mostrados(s.historia, s.vehiculos).into_iter().filter(|v| v.estado == "disponible").collect();
    if vistos.len() < 2 || !catalogo::que_le_interesa(&[t], None, s.vehiculos).is_empty() {
        return None;
    }
    let es = |v: &Vehiculo| match que.as_str() {
        "aire" => recomendar::con_aire(v),
        "diesel" | "gasolina" => v.combustible.as_deref().is_some_and(|x| normalizar(x).contains(que.as_str())),
        q if q.starts_with("auto") => v.transmision.as_deref().is_some_and(|x| normalizar(x).contains("automatic")),
        q if q.starts_with("man") || q.starts_with("mec") => v.transmision.as_deref().is_some_and(|x| normalizar(x).contains("manual")),
        _ => recomendar::traccion(v) == Some("4x4"),
    };
    let si: Vec<&Vehiculo> = vistos.iter().copied().filter(|v| es(v)).collect();
    if si.is_empty() {
        // Del aire, el catálogo solo dice el que lo trae: que no lo diga no es que no tenga.
        return Some(Contestacion { aviso: Some(format!("Falta un dato: cuál de los que vio tiene «{que}»")), ..di(s, "de_esos_lo_averiguo", &[])? });
    }
    let datos = si.iter().take(5).map(|v| crate::flujos::en_una_linea(v)).collect::<Vec<_>>().join("\n");
    di(s, "de_esos_los_que", &[("{datos}", &datos)])
}

/// «A ver ese», después de pasarle dos o tres: no se sabe cuál, y se le pregunta entre esos en vez de callar.
pub(crate) fn cual_ese(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    let t = format!(" {} ", limpiar(&textos.join(" ")));
    let vistos: Vec<&Vehiculo> = hilo::mostrados(s.historia, s.vehiculos).into_iter().filter(|v| v.estado == "disponible").collect();
    if t.split_whitespace().count() > 6 || !(2..=3).contains(&vistos.len()) || ![" ese ", " esa ", " este ", " esta "].iter().any(|x| t.contains(x)) {
        return None;
    }
    let datos = vistos.iter().map(|v| crate::flujos::en_una_linea(v)).collect::<Vec<_>>().join("\n");
    di(s, "cual_ese", &[("{datos}", &datos)])
}

/// «En otro lado me piden 4.200 por uno igual»: compara. Se le contestaba que no queda otro igual.
fn en_otro_lado(s: &Situacion, t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(en|por) (otr[oa]s? (lados?|lugar(es)?|patios?|partes?|sitios?)|marketplace|internet|olx|facebook)\b.{0,30}\b(piden|pide|vale|valen|cuesta|cuestan|dan|venden|ofrecen|encontre|vi|hay|sale|salen)\b|\b(piden|vi|encontre|ofrecen|venden)\b.{0,30}\ben otr[oa]s? (lados?|patios?|partes?)\b")
    });
    // «En otro lado me dan 3.000 por el mío» habla del suyo.
    if !R.is_match(t) || crate::flujos::habla_del_suyo(s) || [" el mio", " la mia", " por mi "].iter().any(|x| t.contains(x)) {
        return None;
    }
    con_ese(s, "en_otro_lado")
}

/// «¿Es el mismo que publicaron ayer?»: pregunta por el anuncio, no se queja de que se le repite.
pub(crate) fn mismo_anuncio(s: &Situacion, t: &str) -> Option<Contestacion> {
    static ANUNCIO: LazyLock<Regex> = LazyLock::new(|| patron(r"\bes (el|la) mism[oa]\b.*\b(public\w*|anunci\w*|marketplace|facebook|face|grupo|foto|vi|ayer)\b"));
    if !ANUNCIO.is_match(t) || s.cita.is_some() {
        return None;
    }
    hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible")?;
    di(s, "mismo_anuncio", &[])
}

/// «No sé si me entiende»: se preocupa de no haberse explicado. No es una queja.
fn si_me_entiende(s: &Situacion, t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"^(no se|nose|no c) si me (entiend\w+|explico|hago entender|doy a entender)$|^(si )?me (entiend\w+|explico)$"));
    let v = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible" && R.is_match(limpiar(t).as_str()))?;
    di(s, "si_te_entiendo", &[("{el_vehiculo}", catalogo::hablado(v).as_str())])
}

/// «Tengo 2.500 en la mano», hablando de uno de 2.800: le falta poco. Se le mandaban otros más baratos, y ya había escogido.
fn le_falta_poco(s: &Situacion, t: &str, textos: &[&str]) -> Option<Contestacion> {
    static TENGO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(tengo|cuento con|dispongo de|solo hay|me alcanza (para|hasta))\b.{0,12}\d"));
    if !TENGO.is_match(t) || t.contains(" km") || s.cita.is_some() || !s.tratos.is_empty() || crate::flujos::habla_del_suyo(s) || !catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty() {
        return None;
    }
    // Si se le preguntó cuánto tiene, lo que conteste es una oferta: tiene su propio camino, que avisa al dueño.
    if s.historia.iter().filter(|l| l.propio).take(4).filter_map(|l| l.texto.as_deref()).any(|t| { let t = normalizar(t); t.contains("presupuest") || t.contains("hasta cuanto") }) {
        return None;
    }
    let v = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible")?;
    let suyo = crate::recomendar::gusto(&s.historia[..hilo::de_ahora(s.historia).len()]).dinero.and_then(|d| d.max.or(d.min)).map(i64::from)?;
    let vale = v.precio.filter(|p| *p > 0)?;
    if suyo >= vale || suyo * 100 < vale * 80 {
        return None;
    }
    di(s, "subele_poquito", &[("{el_vehiculo}", catalogo::hablado(v).as_str())])
}

/// «Azul no tanto»: de los que se le mostraron, los de otro color. Se le mandaban todos los azules.
fn ese_color_no(s: &Situacion, t: &str) -> Option<Contestacion> {
    const C: &str = "rojo|roja|azul|blanco|blanca|negro|negra|gris|plomo|ploma|plateado|verde|amarillo|amarilla|dorado|beige|cafe|vino|celeste";
    static NO: LazyLock<Regex> = LazyLock::new(|| patron(&format!(r"\b(?:en |el |de color )?(?P<a>{C}) (no|tampoco)\b|\b(no (me gusta|quiero|sea)|menos|que no sea|excepto)( en| el| de color)* (?P<b>{C})\b")));
    let m = NO.captures(t)?;
    let color = m.name("a").or(m.name("b"))?.as_str();
    let antes = &s.historia[hilo::de_ahora(s.historia).len()..];
    let mias: Vec<&str> = antes.iter().take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).collect();
    let ids: Vec<i64> = s
        .vehiculos
        .iter()
        .filter(|v| v.estado == "disponible" && v.color.as_deref().is_some_and(|c| !catalogo::de_color(color, c)))
        .filter(|v| { let l = catalogo::linea(v); mias.iter().any(|m| m.contains(&l)) })
        .map(|v| v.id)
        .take(3)
        .collect();
    let adjunto = match ids[..] { [] => return None, [uno] => Adjunto::Vehiculo(uno), _ => Adjunto::Opciones(ids) };
    Some(Contestacion { adjunto: Some(adjunto), ..di(s, "de_otro_color", &[])? })
}

/// «Información del 3, 4, 5 y 12»: los números del catálogo en PDF, que aquí no se conocen. Se le piden los modelos en vez de mandarle todo otra vez.
fn por_numero(s: &Situacion, t: &str, textos: &[&str]) -> Option<Contestacion> {
    static NUMEROS: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(del?|los?|vehiculos?|carr\w+|numeros?|autos?|opcion(es)?)( los?| numeros?| el)*:? (\d{1,2})(( ?, ?| y | e | )(el )?\d{1,2})+\b"));
    let ya_lo_vio = s.historia.iter().any(|l| l.propio && matches!(l.tipo.as_str(), "documento" | "imagen"));
    if !ya_lo_vio || !NUMEROS.is_match(t) || [" mil", "km", " hora", " am", " pm", "puerta", "persona", ":", "$"].iter().any(|x| t.contains(x)) || !catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty() {
        return None;
    }
    let c = di(s, "por_numero", &[])?;
    Some(Contestacion { aviso: Some(format!("Pregunta por números del catálogo: «{}»", textos.join(" · "))), ..c })
}

/// «Es 2013, vale 13.900» … «¿me puede enviar unas fotos?»: habla del que una persona le acaba de contar, y no está en el catálogo.
fn fotos_de_uno_que_no_esta(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    if !pide.contains(&Intencion::Fotos) || !pide.iter().all(|i| i.es_social() || *i == Intencion::Fotos) || !catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty() || hilo::el_de_ahora(s.historia, s.vehiculos).is_some() {
        return None;
    }
    static CUENTA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(vale|cuesta|esta en|sale en|precio) \$?\d[\d.,]{2,}"));
    let antes = &s.historia[hilo::de_ahora(s.historia).len()..];
    let mias: Vec<&str> = antes.iter().take_while(|l| l.propio).take(4).filter_map(|l| l.texto.as_deref()).collect();
    if !mias.iter().any(|t| CUENTA.is_match(&normalizar(t))) || !catalogo::que_le_interesa(&mias, None, s.vehiculos).is_empty() {
        return None;
    }
    let c = di(s, "fotos_de_ese", &[])?;
    Some(Contestacion { ayuda: Some("Pide fotos del que le contaste, que no está en el catálogo: mándaselas tú".into()), ..c })
}

/// «Lada no me gusta»: otros que cuestan parecido, sin esos. Se le mandaban justamente los Lada (decimocuarta tanda, 25-dic).
fn sin_ese(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    let [t] = textos else { return None };
    let mut no = crate::razonar::ese_no(t, s.vehiculos);
    no.extend(crate::razonar::que_no_sea(t, s.vehiculos));
    if no.is_empty() || s.cita.is_some() || !s.tratos.is_empty() {
        return None;
    }
    let tope = crate::recomendar::gusto(s.historia).dinero.and_then(|d| d.max.or(d.min)).map(i64::from);
    // Lo que ya había descartado antes sigue descartado.
    no.extend(s.historia.iter().filter(|l| !l.propio).take(10).filter_map(|l| l.texto.as_deref()).flat_map(|t| crate::razonar::que_no_sea(t, s.vehiculos).into_iter().chain(crate::razonar::ese_no(t, s.vehiculos))));
    let meta = tope.or_else(|| no.iter().filter_map(|v| v.precio).max())?;
    let mut van: Vec<&Vehiculo> = todas(s.vehiculos).into_iter().filter(|v| !v.moto && !no.iter().any(|x| x.id == v.id) && v.precio.is_some_and(|p| p > 0 && p <= meta * 11 / 10)).collect();
    van.sort_by_key(|v| (v.precio.unwrap_or(0) - meta).abs());
    van.truncate(5);
    let c = di(s, "sin_ese", &[]).filter(|_| !van.is_empty())?;
    Some(Contestacion { adjunto: Some(Adjunto::Opciones(van.iter().map(|v| v.id).collect())), ..c })
}

/// «Si me baja unos 300 voy hoy mismo»: pone una condición. Contestarle «perfecto, le espero» era aceptarle la rebaja (tanda difícil, 25-dic).
fn si_me_baja(s: &Situacion, t: &str, textos: &[&str]) -> Option<Contestacion> {
    static SI: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\bsi (me |nos |le |se )?(l[oa] )?(baja\w*|rebaja\w*|descuenta\w*|mejora\w*|hace\w* (un |una |algun |alguna )?(descuento|rebaja|precio|atencion)|ayuda\w* con el precio)\b.{0,40}\b(voy|vamos|paso|llego|caigo|compro|llevo|cerramos|hacemos|cierro|negocio)\b|\b(voy|paso|llego|compro|llevo|cerramos|cierro)\b.{0,24}\bsi (me |nos )(l[oa] )?(baja|rebaja|descuenta|mejora|hace\w* (un |una |algun )?(descuento|rebaja|precio))\w*\b")
    });
    // «Si me lo baja a 3.500 voy»: pone un precio, y eso tiene su propio camino.
    static EN_TANTO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(a|en|por) \$? ?\d[\d.,]{2,}"));
    (SI.is_match(t) && !EN_TANTO.is_match(t) && s.cita.is_none()).then(|| crate::negociar::lo_ultimo(s, textos, &[Intencion::Negociable])).flatten()
}

/// «Ya me pagaron, ahora sí puedo»: ya no le falta nada para venir (tanda difícil, 25-dic).
fn ya_tiene_la_plata(s: &Situacion, t: &str, pide: &[Intencion]) -> Option<Contestacion> {
    static YA: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\bya (me |nos )?(pagaron|depositaron|cobre|cobramos|salio (el|mi) (prestamo|credito|sueldo)|aprobaron (el|mi) (prestamo|credito)|vendi (el mio|mi (carro|auto|moto|terreno)))\b|\bya (tengo|junte|complete|consegui|reuni) (toda )?(la plata|el dinero|el efectivo|la platita|lo que faltaba|el valor)\b|\bahora si (puedo|tengo|ya puedo|ya tengo)( comprar\w*| la plata| el dinero)?[ .!]*$")
    });
    if !YA.is_match(t) || t.contains('?') || s.cita.is_some() || !s.tratos.is_empty() || !pide.iter().all(|i| i.es_social() || matches!(i, Intencion::Interes | Intencion::Contado | Intencion::Cambio | Intencion::Credito | Intencion::Vende)) {
        return None;
    }
    let con_uno = hilo::el_de_ahora(s.historia, s.vehiculos).is_some_and(|v| v.estado == "disponible");
    let c = if con_uno { di(s, "si_le_interesa", &[]).or_else(|| di(s, "listo_para_comprar", &[])) } else { di(s, "quiza_todo", &[]) }?;
    Some(Contestacion { aviso: Some("Dice que ya tiene el dinero: escríbele pronto".into()), etapa: Some("negociando"), ..c })
}

/// «¿Cuánto cobran por venderlo?»: el valor es el que el dueño escribió en sus frases. Si no lo escribió, se le pregunta.
fn cuanto_cobra(s: &Situacion, t: &str, pide: &[Intencion]) -> Option<Contestacion> {
    static COBRA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(cuanto|que porcentaje|que comision|cual es la comision)\b.{0,24}\b(cobra\w*|comision|se lleva\w*|me descuenta\w*)\b"));
    static MONTO: LazyLock<Regex> = LazyLock::new(|| patron(r"\$ ?\d[\d.,]*\d"));
    if !COBRA.is_match(t) || !(pide.contains(&Intencion::Vende) || t.contains("vend") || crate::flujos::habla_del_suyo(s)) || ["traspaso", "matricula", "envio", "entrega"].iter().any(|x| t.contains(x)) {
        return None;
    }
    let monto = ["si_compramos", "vende_el_suyo"].iter().find_map(|k| frases::de(k, s.frases).split('\n').filter(|p| normalizar(p).contains("vend")).find_map(|p| MONTO.find(p).map(|m| m.as_str().to_owned())));
    let c = match monto {
        Some(m) => di(s, "cobro_por_vender", &[("{monto}", &m)])?,
        None => lo_confirma(s, None, &[t], "Pregunta cuánto cobras por vender el suyo".into())?,
    };
    Some(Contestacion { etapa: Some("negociando"), ..c })
}

/// «¿Me cambia por un terreno?», «¿recibe una lancha?»: eso no lo decide Órbita.
fn cambia_por_otra_cosa(s: &Situacion, t: &str, textos: &[&str]) -> Option<Contestacion> {
    static OTRA: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(cambi\w+|recib\w+|acept\w+|cog\w+|coj\w+|parte de pago|permut\w+|doy|le interesa)\b.{0,30}\b(terreno|solar|lote|casa|departamento|finca|lancha|bote|cuadron|cuatrimoto|ganado|vacas?|tractor|maquinaria|celular\w*|telefonos?|laptop|computadora|joyas?|oro|muebles|moto de agua)\b")
    });
    OTRA.is_match(t).then(|| lo_confirma(s, None, textos, "Ofrece algo que no es un vehículo en parte de pago: dile si lo recibes".into())).flatten().map(|c| Contestacion { etapa: Some("negociando"), ..c })
}

/// «¿O sea, si se me daña la caja no me responden?»: pregunta por después de la compra, no se queja de la atención. No se le promete nada: para eso lo revisa antes.
fn si_se_dana(s: &Situacion, t: &str) -> Option<Contestacion> {
    static DANA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(si|cuando) (despues |luego |a la semana |al mes )?(se |me |le |se me |se le )?(dan[ae]|danara|falla|fallara|rompe|malogra|funde|bota)\b"));
    if !DANA.is_match(t) {
        return None;
    }
    di(s, "si_se_dana", &[])
}

/// Lo que debe de matrícula, si el catálogo lo dice.
fn debe(v: &Vehiculo) -> Option<i64> {
    let m = v.matricula.as_deref()?;
    if m.contains("No tiene valores pendientes") {
        return Some(0);
    }
    let n: String = m.split_once("Debe $")?.1.chars().take_while(|c| c.is_ascii_digit() || *c == '.').filter(char::is_ascii_digit).collect();
    n.parse().ok()
}

/// «¿En total cuánto me saldría?»: lo que cuesta más lo que debe.
fn en_total(s: &Situacion, t: &str, textos: &[&str]) -> Option<Contestacion> {
    static TOTAL: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(en total|con todo|todo junto|todo incluido|sumado todo|ya con (la )?(deuda|matricula)|con (la )?(matricula|deuda) (y|o) sin( la| ella)?|sin (la )?(matricula|deuda) (y|o) con( la| ella)?|(incluid[oa]|incluyendo|contando|pagando) (la |lo de la |con la )?(matricula|deuda)|con (la )?matricula (pagada|al dia|incluida)|cuanto (me |nos |le )?(quedaria|queda|saldria|sale|seria|vendria|va)( a (quedar|salir|costar))? (todo|el total|completo))\b"));
    static CUANTO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(cuanto|a como|en cuanto|que precio|valor)\b"));
    // «¿Cuántos carros tienen en total?» cuenta carros.
    if !TOTAL.is_match(t) || !CUANTO.is_match(t) || t.contains("cuantos") || t.contains("traspaso") {
        return None;
    }
    let [v] = directo::de_cuales(s, textos)[..] else { return None };
    let (precio, debe) = (v.precio.filter(|p| *p > 0)?, debe(v)?);
    let mut l = catalogo::sin_confundir(v, s.vehiculos).chars().collect::<Vec<_>>();
    if let Some(p) = l.first_mut() {
        *p = p.to_ascii_uppercase();
    }
    let nombre: String = l.into_iter().collect();
    let m = catalogo::miles;
    if debe == 0 {
        return di(s, "en_total_sin_deuda", &[("{el_vehiculo}", &nombre), ("{precio}", &m(precio))]);
    }
    di(s, "en_total", &[("{el_vehiculo}", &nombre), ("{precio}", &m(precio)), ("{debe}", &m(debe)), ("{total}", &m(precio + debe))])
}

/// «¿No es mucho?», recién dicho el kilometraje. No se defiende el número: que lo revise.
fn es_mucho(s: &Situacion, t: &str) -> Option<Contestacion> {
    static MUCHO: LazyLock<Regex> = LazyLock::new(|| patron(r"^(uy |uff? |chuta |y |pero |eso |ya )*(no )?(es|esta|son|sera|seria) (eso )?(muy |demasiado |bastante )?(mucho|muchos|alto|recorrido|bastante|demasiado|harto)( kilometraje| recorrido| kilometros| km)?$|\b(muy|bastante|demasiado|mucho|harto) (recorrido|kilometraje|rodado)\b"));
    let ultimas = s.historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).take(4).filter_map(|l| l.texto.as_deref());
    let dijimos_km = ultimas.into_iter().any(|x| { let x = normalizar(x); x.chars().any(|c| c.is_ascii_digit()) && (x.contains(" km") || x.contains("kilomet")) });
    (dijimos_km && MUCHO.is_match(&limpiar(t))).then(|| di(s, "mucho_recorrido", &[])).flatten()
}

/// De los que se le acaban de enseñar, el que señala: «la más barata», «el más nuevo».
fn el_mas<'a>(s: &Situacion<'a>, t: &str) -> Option<&'a Vehiculo> {
    let vistos: Vec<&Vehiculo> = hilo::mostrados(s.historia, s.vehiculos).into_iter().filter(|v| v.estado == "disponible").collect();
    let dice = |v: &[&str]| v.iter().any(|x| t.contains(x));
    if dice(&["mas barat", "mas economic"]) {
        vistos.into_iter().filter(|v| v.precio.is_some_and(|p| p > 0)).min_by_key(|v| v.precio)
    } else if dice(&["mas car"]) {
        vistos.into_iter().max_by_key(|v| v.precio)
    } else if dice(&["mas nuev"]) {
        vistos.into_iter().max_by_key(|v| v.anio)
    } else {
        None
    }
}

/// «¿Cuánto carga?»: el catálogo no lo trae. Se le pregunta al dueño, diciéndole de cuál.
fn cuanto_carga(s: &Situacion, t: &str, textos: &[&str]) -> Option<Contestacion> {
    static CARGA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(cuant[oa]s?|que) (peso |toneladas? |quintales |kilos |libras )?(de peso )?(carga|cargan|aguanta|aguantan|soporta|soportan|levanta)\b|\bcapacidad de carga\b"));
    if !CARGA.is_match(t) {
        return None;
    }
    let v = el_mas(s, t).or_else(|| match directo::de_cuales(s, textos)[..] { [v] => Some(v), _ => None });
    if let Some(v) = v
        && let Some(x) = s.saberes.iter().find(|x| x.vehiculo == Some(v.id) && CARGA.is_match(&normalizar(&x.pregunta)))
    {
        return Some(Contestacion { texto: x.respuesta.clone(), etapa: Some("interesado"), ..Default::default() });
    }
    lo_confirma(s, v.map(|v| v.id), textos, format!("Pregunta cuánto carga{}", v.map(|v| format!(" {}", catalogo::sin_confundir(v, s.vehiculos))).unwrap_or_default()))
}

/// «¿Qué diferencia hay entre el 206 y el C3?»: los dos, y en qué gana cada uno. Se le mandaba la ficha de uno solo (decimotercera tanda, 25-dic).
fn la_diferencia(s: &Situacion, t: &str, textos: &[&str]) -> Option<Contestacion> {
    static CUAL: LazyLock<Regex> = LazyLock::new(|| patron(r"\bdiferencia (hay |tiene\w* )?(entre|del|de los|de las|con)\b|\ben que se diferencia\w*\b|\b(compar[ae]\w*|comparacion)\b"));
    if !CUAL.is_match(t) {
        return None;
    }
    let mut van: Vec<&Vehiculo> = catalogo::que_le_interesa(textos, None, s.vehiculos).into_iter().map(|x| x.0).filter(|v| v.estado == "disponible").collect();
    if van.len() < 2 {
        van = hilo::mostrados(s.historia, s.vehiculos).into_iter().filter(|v| v.estado == "disponible").collect();
    }
    if !(2..=3).contains(&van.len()) {
        return None;
    }
    let nombre = |v: &Vehiculo| catalogo::conversado(v, &van);
    let unico = |por: &dyn Fn(&Vehiculo) -> Option<i64>| {
        let m = van.iter().filter_map(|v| por(v)).max()?;
        let mut son = van.iter().filter(|v| por(v) == Some(m));
        son.next().filter(|_| son.next().is_none() && van.iter().all(|v| por(v).is_some())).copied()
    };
    let mut gana: Vec<String> = vec![];
    let nuevo = unico(&|v| v.anio.map(i64::from));
    let barato = unico(&|v| v.precio.filter(|p| *p > 0).map(|p| -p));
    match (nuevo, barato) {
        (Some(a), Some(b)) if a.id == b.id => gana.push(format!("{} es más nuevo y más económico", nombre(a))),
        (a, b) => {
            gana.extend(a.map(|v| format!("{} es más nuevo", nombre(v))));
            gana.extend(b.map(|v| format!("{} es más económico", nombre(v))));
        }
    }
    let caja = |v: &Vehiculo| v.transmision.as_deref().map(normalizar);
    if let [a, b] = van[..] && let (Some(x), Some(y)) = (caja(a), caja(b)) && x != y {
        gana.push(format!("{} es {x} y {} es {y}", nombre(a), nombre(b)));
    }
    if gana.is_empty() {
        return None;
    }
    let datos = van.iter().map(|v| crate::flujos::en_una_linea(v)).collect::<Vec<_>>().join("\n");
    let gana = gana.into_iter().map(|g| { let mut l = g.chars(); l.next().map(|c| c.to_uppercase().chain(l).collect::<String>()).unwrap_or_default() }).collect::<Vec<_>>().join(". ");
    di(s, "la_diferencia", &[("{datos}", &datos), ("{gana}", &gana)])
}

/// «Mi esposa quiere el Twingo y yo algo más grande»: se le enseñan los grandes. Se le decía que el Twingo sí vale la pena (tanda U, 26-dic).
pub(crate) fn algo_mas_grande(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(algo|uno|una|otro|otra) (un (poco|poquito) |bastante |mucho )?mas (grande|amplio|amplia|espacios[oa]|familiar)\b"));
    if !textos.iter().any(|t| R.is_match(&normalizar(t))) {
        return None;
    }
    de_tamano(s, "algo mas grande", &["algo mas grande"], &[])
}

/// «Un carro pequeño», «algo familiar grande»: el catálogo no trae el tamaño, pero todo el mundo sabe que un Twingo es chico y un Captiva, grande. Se le mandaban los
/// veintiocho (cimientos, 25-dic).
pub(crate) fn de_tamano(s: &Situacion, t: &str, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    static CHICO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(pequen[oa]s?|chiquit[oa]s?|chic[oa]s?|compact[oa]s?|que (no )?ocupe poco)\b"));
    static GRANDE: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(grandes?|amplios?|amplias?|espacios[oa]s?|familiar(es)?|(7|siete|8|ocho) (pasajeros|puestos|asientos|personas)|familia (grande|numerosa|de (6|7|8|seis|siete|ocho))|(somos|vamos|para) (como |unos |unas |los )?(6|7|8|seis|siete|ocho)( personas| en (la |mi )?(casa|familia))?)\b"));
    const CHICOS: [&str; 24] = ["twingo", "forsa", "mille", "uno", "corsa", "spark", "206", "207", "c3", "picanto", "i10", "alto", "celerio", "swift", "march", "ka", "fiesta", "gol", "golf", "clio", "sandero", "matiz", "tico", "escarabajo"];
    const GRANDES: [&str; 28] = [
        "captiva", "safari", "patriot", "santa fe", "sorento", "grand vitara", "carnival", "h1", "trooper", "rodeo", "montero", "prado", "fortuner", "pathfinder", "journey", "xl7", "explorer", "durango", "trailblazer", "orlando", "vivant", "zafira", "sportage", "tucson", "outlander", "break",
        "pregio", "fx35",
    ];
    use Intencion::{Disponible, Interes, Presupuesto, Tipo};
    // «Nada grande», «que no sea muy grande»: busca uno chico. Se le mandaban los jeeps (tanda S, 26-dic).
    static NIEGA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(nada( muy| tan)?|ni( muy| tan)?|no (muy|tan)|no (lo |la )?(sea|quiero|quisiera|necesito|busco)( un[oa]?)?( muy| tan)?) (grand|ampli|pequen|chiquit|chic[oa]\b)"));
    let (chico, grande) = (CHICO.is_match(t), GRANDE.is_match(t));
    let (chico, grande) = if NIEGA.is_match(t) { (grande, chico) } else { (chico, grande) };
    // «Jaja, qué pequeñito»: lo comenta, no busca otro así.
    static COMENTA: LazyLock<Regex> = LazyLock::new(|| patron(r"\bque (pequen|chiquit|grand|ampli)\w+[ !.]*$|\b(es|esta|se ve|parece) (muy |bien |medio |un poco )?(pequen|chiquit|grand)\w+[ !.]*$"));
    if COMENTA.is_match(t) {
        return None;
    }
    if chico == grande || t.contains('?') && t.contains(" es ") || t.split_whitespace().count() > 14 || !pide.iter().all(|i| i.es_social() || matches!(i, Disponible | Interes | Presupuesto | Tipo) || *i == Intencion::Dato && grande) || !catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty() {
        return None;
    }
    // «Una camioneta grande» busca una camioneta.
    if ["camioneta", "moto", "furgoneta", "camion", "jeep", "4x4", "descuento", "problema", "favor"].iter().any(|x| t.replace("por favor", "").contains(x)) {
        return None;
    }
    let tope = crate::recomendar::gusto(s.historia).dinero.and_then(|d| d.max.or(d.min)).map(|x| i64::from(x) * 11 / 10);
    let es = |v: &Vehiculo| {
        let n = format!(" {} ", limpiar(&v.nombre));
        let hay = |l: &[&str]| l.iter().any(|x| n.contains(&format!(" {x} ")));
        if chico { hay(&CHICOS) } else { hay(&GRANDES) }
    };
    let mut van: Vec<&Vehiculo> = todas(s.vehiculos).into_iter().filter(|v| !v.moto && es(v) && tope.is_none_or(|m| v.precio.is_some_and(|p| p <= m))).collect();
    van.sort_by_key(|v| v.precio);
    van.truncate(5);
    if van.is_empty() {
        return None;
    }
    let c = di(s, if tope.is_some() { "de_ese_tamano" } else { "de_ese_tamano_cuanto" }, &[])?;
    Some(Contestacion { adjunto: Some(Adjunto::Opciones(van.iter().map(|v| v.id).collect())), ..c })
}

/// «¿Cuál es el que menos gasolina gasta?», sin haber visto ninguno: el de motor más pequeño, que es la razón que se puede comprobar.
pub(crate) fn gasta_menos(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    let t = normalizar(&textos.join(" "));
    static GASTA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(cual|cuales|que carr\w+)\b.{0,24}\b(menos|poca|poco|ahorra\w*|economic\w+)\b.{0,16}\b(gasolina|combustible|gast\w+|consum\w+)\b|\b(cual|cuales)\b.{0,16}\b(gast\w+|consum\w+) (menos|poc[oa])\b"));
    // Venía preguntando por dos: es entre esos.
    let nombro_alguno = s.historia.iter().filter(|l| !l.propio).take(6).filter_map(|l| l.texto.as_deref()).any(|t| !catalogo::que_le_interesa(&[t], None, s.vehiculos).is_empty());
    if nombro_alguno || !GASTA.is_match(&t) || !catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty() || hilo::mostrados(s.historia, s.vehiculos).len() > 1 || hilo::el_de_ahora(s.historia, s.vehiculos).is_some() {
        return None;
    }
    let mut van: Vec<(&Vehiculo, u16)> = todas(s.vehiculos).into_iter().filter(|v| !v.moto).filter_map(|v| Some((v, crate::recomendar::motor(v)?))).collect();
    van.sort_by_key(|(v, m)| (*m, std::cmp::Reverse(v.anio)));
    van.truncate(3);
    if van.is_empty() {
        return None;
    }
    let ids = van.iter().map(|x| x.0.id).collect();
    di(s, "gastan_menos", &[]).map(|c| Contestacion { texto: saludando(s, textos, &c.texto), adjunto: Some(Adjunto::Opciones(ids)), ..c })
}

/// «Vengo de Ibarra en bus, ¿dónde me bajo?», «¿y de ahí cómo llego?»: el terminal al que entra ese bus y, si el dueño no escribió cómo se llega, en taxi con la dirección.
fn donde_se_baja(s: &Situacion, t: &str) -> Option<Contestacion> {
    static BAJO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(donde|en que (terminal|parte|parada)) (me |nos )?(bajo|bajamos|quedo|quedamos|deja|toca bajar\w*)\b|\ba que terminal\b"));
    static DE_AHI: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(de|desde) (ahi|alli|el terminal|carcelen|quitumbe)\b.{0,16}\b(como|que|en que|por donde)\b.{0,14}\b(llego|llegar|voy|me voy|cojo|tomo|hago)\b"));
    let negocio = viaje::negocio(s.frases)?;
    let d = viaje::de_donde_es(s.historia, Some(negocio)).filter(|d| d.lejos())?;
    if lugares::ciudad_de(negocio).is_none_or(|c| c.nombre != "Quito") {
        return None;
    }
    let como = |terminal: &str| {
        frases::de("como_llegar", s.frases).lines().filter_map(|l| l.split_once(':')).find(|x| normalizar(x.0.trim()) == normalizar(terminal)).map(|x| x.1.trim().trim_end_matches('.').to_owned())
    };
    let terminal = lugares::terminal(d.lugar.provincia);
    let c = if BAJO.is_match(t) {
        match como(terminal) {
            Some(c) => di(s, "al_terminal", &[("{terminal}", terminal), ("{como}", &c)])?,
            None => di(s, "te_bajas_en", &[("{terminal}", terminal)])?,
        }
    } else if DE_AHI.is_match(t) {
        match como(terminal) {
            Some(c) => di(s, "desde_el_terminal", &[("{terminal}", terminal), ("{como}", &c)]).or_else(|| di(s, "del_terminal_en_taxi", &[]))?,
            None => di(s, "del_terminal_en_taxi", &[])?,
        }
    } else {
        return None;
    };
    Some(Contestacion { texto: crate::flujos::con_direccion(c.texto.clone(), s), etapa: Some("negociando"), aviso: Some(format!("Viene de {}: llega al terminal {terminal}", d.lugar.nombre)), ..c })
}

/// Se le acaban de pedir los datos del suyo: lo que cuenta («210 mil km, matriculada al día», «está al día y sin multas») es de ese, no de uno nuestro.
pub(crate) fn describe_el_suyo(s: &Situacion, textos: &[&str]) -> bool {
    lo_suyo::se_los_pedimos(s) && !textos.iter().any(|t| t.contains('?')) && catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty() && {
        let t = format!(" {} ", limpiar(&textos.join(" ")));
        [" km ", " kilometr", " al dia ", " matricul", " multas ", " deuda", " debe ", " papeles ", " unico dueno ", " motor ", " chocad", " buen estado ", " original "].iter().any(|x| t.contains(x))
    }
}
