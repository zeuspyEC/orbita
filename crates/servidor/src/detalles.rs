//! Lo que se dice a medias y se entiende por lo que ya se habló: «el del furgoncito», «algo así pero más viejito», «una foto de usted». Sale de una tanda nueva del
//! simulacro (26-dic): Órbita se callaba, o contestaba otra cosa.

use std::sync::LazyLock;

use orbita_datos::catalogo::Vehiculo;
use orbita_intenciones::{Intencion, Regex, modelos, normalizar, patron};

use crate::flujos::{Adjunto, Contestacion, Situacion, frase, saludando, ya_escrita};
use crate::{catalogo, hilo, lo_suyo, promesas, recomendar};

fn di(s: &Situacion, textos: &[&str], clave: &str, mas: &[(&str, &str)]) -> Option<Contestacion> {
    let datos: Vec<(&str, &str)> = std::iter::once(("{trato}", promesas::trato(s.historia).0)).chain(mas.iter().copied()).collect();
    let (texto, gancho) = frase(clave, s, &datos).filter(|x| !ya_escrita(&x.0, s))?;
    Some(Contestacion { texto: saludando(s, textos, &texto), gancho, etapa: Some("interesado"), ..Default::default() })
}

pub(crate) fn contestar(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    let t = normalizar(&textos.join(" "));
    if t.split_whitespace().count() > 25 {
        return None;
    }
    no_pudo_ir(s, textos, &t).or_else(|| por_video(s, textos, &t)).or_else(|| donde_entren(s, textos, &t)).or_else(|| si_sale_malo(s, textos, &t)).or_else(|| viene_con(s, textos, &t)).or_else(|| de_repuestos(s, textos, &t)).or_else(|| consume(s, textos, &t)).or_else(|| otra_foto(s, &t)).or_else(|| por_que_tanto(s, textos, &t)).or_else(|| juntos_serian(s, textos, &t)).or_else(|| primer_carro(s, textos, &t)).or_else(|| en_partes(s, textos, &t)).or_else(|| llevarlo_a_su_mecanico(s, textos, &t)).or_else(|| que_incluye(s, textos, &t)).or_else(|| crate::seguido::algo_mas_grande(s, textos).map(|c| Contestacion { texto: saludando(s, textos, &c.texto), ..c })).or_else(|| tambien_ese_dia(s, textos, &t)).or_else(|| en_vano(s, textos, &t)).or_else(|| si_o_no(s, textos, &t)).or_else(|| es_viejito(s, textos, &t)).or_else(|| vende_primero(s, textos, &t)).or_else(|| foto_de_la_persona(s, textos, &t)).or_else(|| mas_barato_que_ese(s, textos, &t)).or_else(|| senala_como_es(s, textos, &t, pide))
}

/// «Primero lo quiero revisar». Recibe el texto normalizado.
pub(crate) fn quiere_revisarlo(t: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b((quiero|quisiera|tengo que|tendria que|debo|necesito|hay que|me gustaria) (primero )?(\w+ )?(revisar|probar|chequear|manejar)(l[oa]s?)?|(l[oa] )(quiero|quisiera|tengo que|necesito) (revisar|probar|chequear|manejar)|primero (l[oa] )?(reviso|pruebo|revisar|probar|revisarl[oa]|probarl[oa]|verl[oa]))\b"));
    R.is_match(t)
}

/// «Primero quisiera verlo por videollamada»: se le contestaba «dígame qué día viene» (tanda W, 26-dic).
fn por_video(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(por|en|una|hacer|hacemos) (una )?(video ?llamada|videoconferencia)\b|\bver(lo|la|los)? por (video|camara)\b"));
    if !R.is_match(t) {
        return None;
    }
    Some(Contestacion { ayuda: Some("Quiere verlo por videollamada: dile a qué hora".into()), ..di(s, textos, "por_videollamada", &[])? })
}

/// «¿Y si después le sale algo malo?»: por el «después» se le contestaba «cualquier duda me escribes» (tanda W, 26-dic).
fn si_sale_malo(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\bsi (\w+ ){0,3}(se (me )?(dana|descompone|funde|arruina)|(le |me )?(sale|falla|pasa) (algo|mal[oa]?|con algo|una falla|un dano|fallando)|resulta mal[oa]?)\b"));
    if !R.is_match(t) || !textos.iter().any(|x| x.contains('?')) {
        return None;
    }
    Some(Contestacion { aviso: Some("Pregunta qué pasa si el carro sale con una falla".into()), ..di(s, textos, "si_sale_malo", &[])? })
}

/// «Llevo a mi esposa para que lo maneje», con la visita puesta.
fn viene_con(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(llevo|voy con|vamos con|ire con|llevare|voy a llevar|me acompana|va conmigo|viene conmigo) (a )?(mi|un|una|unos|el|la) (espos[oa]|mujer|marido|novi[oa]|papa|mama|padre|madre|hij[oa]s?|herman[oa]|prim[oa]|ti[oa]|suegr[oa]|cunad[oa]|yerno|amig[oa]|vecin[oa]|familia)\b"));
    if s.cita.is_none() || !R.is_match(t) || textos.iter().any(|x| x.contains('?')) || !orbita_intenciones::cuando::dias_que_nombra(t, 0).is_empty() {
        return None;
    }
    di(s, textos, "ven_acompanado", &[])
}

/// «Y de repuestos, ¿cuál es más barato?»: no pregunta el precio del carro. Eso lo sabe el dueño (tanda W, 26-dic).
fn de_repuestos(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\brepuestos? .{0,20}\b(cual|barat\w+|economic\w+|car[oa]s?)\b|\bcual .{0,25}\brepuestos?\b"));
    if !R.is_match(t) || hilo::mostrados(s.historia, s.vehiculos).is_empty() && hilo::el_de_ahora(s.historia, s.vehiculos).is_none() || t.contains("conviene") {
        return None;
    }
    crate::seguido::lo_confirma(s, None, textos, format!("Falta un dato de repuestos: «{}»", textos.join(" · ")))
}

/// Lo que otra regla entendería a medias: «quería ir hoy, pero me salió un trabajo» se anotaba como visita para hoy (tanda X, 26-dic).
pub(crate) fn antes_que_nada(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    let t = normalizar(&textos.join(" "));
    queria_ir(s, textos, &t).or_else(|| cuanto_demora(s, textos, &t)).or_else(|| queda_esperando(s, textos, &t)).or_else(|| en_cuantos_meses(s, textos, &t)).or_else(|| y_si_otro_lo_quiere(s, textos, &t)).or_else(|| el_suyo_no_camina(s, textos, &t))
}

fn queria_ir(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(queria|queriamos|iba a|ibamos a|pensaba|quise|tenia pensado) (ir|pasar|llegar|visitar\w*|caer\w*)\b.{0,60}\b(pero|y|lastima que)\b.{0,12}\b(me (salio|toco|toca|cayo|llamaron|surgio)|se me|no (puedo|pude|voy a poder|alcanzo|podre)|tengo que|ya no)\b"));
    if !R.is_match(t) || t.contains(" mejor ") {
        return None;
    }
    di(s, textos, "reagendar", &[])
}

/// «¿Cuántos días se demora eso?», recién hablando del traspaso.
fn cuanto_demora(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"^ ?(y |mas o menos |como )*(en )?(cuant[oa]s? (dias |tiempo |semanas )?|que tiempo )(se |me |les )?(demora\w*|tarda\w*|dura|sale|toma|lleva)( (eso|en salir|el tramite|en hacer\w*|todo eso|todo))?[ ?.!]*$"));
    let mio = s.historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).any(|x| ["traspaso", "papeles", "matricula", "notari"].iter().any(|p| normalizar(x).contains(p)));
    if !mio || !R.is_match(t) {
        return None;
    }
    crate::seguido::lo_confirma(s, None, textos, "Pregunta cuánto se demora el traspaso".into())
}

/// «Gracias, espero»: queda pendiente de lo que se le ofreció. No es algo que no se entienda.
fn queda_esperando(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"^ ?((ya|ok|listo|bueno|dale|perfecto|muchas|gracias|muy amable|entonces|aqui)[ ,.]*)*(quedo (en |a la )?esper\w*|espero|le espero|estare (pendiente|esperando|atent[oa])|quedo (atent[oa]|pendiente))( (su|el|la|sus) \w+)?[ ,.!]*(gracias)?[ .!]*$"));
    if s.primero || s.cita.is_some() || !R.is_match(t) {
        return None;
    }
    Some(Contestacion { calma: true, ..di(s, textos, "apenas_lo_tenga", &[])? })
}

/// «¿A cuántos meses se puede diferir?»: depende de su banco, y se le repetía que sí se acepta tarjeta.
fn en_cuantos_meses(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(cuant[oa]s|que) (meses|cuotas|plazo)\b"));
    let de_tarjeta = t.contains("difer") || t.contains("tarjeta") || s.historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).any(|x| normalizar(x).contains("tarjeta") && normalizar(x).contains("difiere"));
    if !de_tarjeta || !R.is_match(t) || s.saberes.iter().any(|x| x.vehiculo.is_none() && orbita_intenciones::vendedor::difiere(&x.pregunta)) {
        return None;
    }
    crate::seguido::lo_confirma(s, None, textos, "Pregunta a cuántos meses se difiere con la tarjeta".into())
}

/// «¿Y si alguien más lo quiere antes?»
fn y_si_otro_lo_quiere(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\bsi (alguien( mas)?|otra persona|otro( cliente)?|viene (otro|alguien)|me lo (gana|ganan)) ?(mas )?(lo |la |se lo |se la )?(quiere|compra|lleva|gana|viene|llega|separa|reserva|ofrece|da)?\b.{0,20}\b(antes|primero|quiere|compra|lleva|gana)\b"));
    if !R.is_match(t) || !textos.iter().any(|x| x.contains('?')) {
        return None;
    }
    di(s, textos, "el_que_reserva", &[])
}

/// «No camina, habría que llevarlo en plataforma», hablando del suyo: se le contestaba «venga, le ayudo con su descuento».
fn el_suyo_no_camina(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\bno (camina|prende|anda|enciende|se mueve|rueda|esta operativ[oa]|esta caminando)\b|\b(en|una|con) (plataforma|grua|wincha)\b"));
    if !crate::flujos::habla_del_suyo(s) || !R.is_match(t) || !catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty() {
        return None;
    }
    Some(Contestacion { aviso: Some("El suyo no camina: hay que ver la grúa con él".into()), ..di(s, textos, "la_grua_para_el_suyo", &[])? })
}

/// «¿Tiene uno donde entren tres guaguas atrás?»
fn donde_entren(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(entr[ae]n?|quep[ao]n?|caben?|quepamos|entremos|alcanc\w+) (\w+ ){0,3}(tres|3|cuatro|4|cinco|5|ninos|guaguas|hijos|familia|todos|bebes|silla)\b"));
    if !R.is_match(t) {
        return None;
    }
    crate::seguido::de_tamano(s, "algo mas grande", &["algo mas grande"], &[]).or_else(|| crate::seguido::lo_confirma(s, None, textos, format!("Falta un dato: «{}»", textos.join(" · "))))
}

/// «¿Consume mucho?», del que se está hablando: con su motor, y sin pintarlo mejor de lo que es (tanda V, 26-dic).
fn consume(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(consum\w+|gasta\w*|trag\w+) (mucho|mucha|bastante|harto|harta|demasiado|poco|poca|muchisimo)\b|\b(que tal|como) (es |esta |va |anda )?(de |en |el )?(consumo|gasto|gasolina|consume|gasta)\b|\bes (muy )?(tragon|gaston|ahorrador|economico (en|de) (gasolina|combustible))\b"));
    if !R.is_match(t) || !textos.iter().any(|x| x.contains('?')) || [" cual ", " que carro", " algo ", " busco ", " quiero "].iter().any(|x| format!(" {t} ").contains(x)) {
        return None;
    }
    let v = match catalogo::que_le_interesa(textos, None, s.vehiculos)[..] {
        [(v, _)] => v,
        [] => hilo::el_de_ahora(s.historia, s.vehiculos)?,
        _ => return None,
    };
    if v.moto || v.estado != "disponible" || hilo::mostrados(s.historia, s.vehiculos).len() > 1 {
        return None;
    }
    let clave = match recomendar::motor(v)? {
        0..=14 => "gasta_poquito",
        15..=20 => "gasta_normal",
        _ => "gasta_bastante",
    };
    // «¿Gasta mucho? ¿y es full?»: si pregunta otra cosa además, lo ven los datos.
    if textos.join(" ").matches('?').count() > 1 || t.contains(" y tambien ") {
        return None;
    }
    di(s, textos, clave, &[("{motor}", &recomendar::motor_dicho(v)?)])
}

/// «Fotitos del Forsa» … «¿y del motor?»: también quiere fotos. Se le contestaba «venga a revisarlo» (tanda V, 26-dic).
fn otra_foto(s: &Situacion, t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"^ ?(y |tambien |una |otra |alguna )*(de|del|de la|de las|de los|por) (motor|interior|tablero|asientos?|tapiceria|cajuela|maletero|dentro|atras|llantas?|ruedas|parte de (atras|abajo|adentro)|lado|costado|chasis|balde)( \w+)?[ ?.!]*$"));
    if !R.is_match(t) {
        return None;
    }
    let pidio = s.historia.iter().filter(|l| !l.propio).skip(1).take(2).filter_map(|l| l.texto.as_deref()).any(|t| orbita_intenciones::detectar(t).contains(&Intencion::Fotos));
    let v = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| pidio && v.estado == "disponible")?;
    Some(crate::vendedor::mas_fotos(s, v.id)).filter(|c| c.omitida.is_none())
}

/// «¿Por qué piden tanto por un carro del 90?», sin decir cuál.
fn por_que_tanto(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\bpor ?que (\w+ )?(piden?|cobran?|cuestan?|valen?|esta|estan|es|son|tan|tanto|venden?) (\w+ ){0,2}(tanto|tan car\w+|car\w+|precio|plata|dinero)\b|\bpor ?que tan (caro|cara|caros)\b"));
    if !R.is_match(t) || hilo::el_de_ahora(s.historia, s.vehiculos).is_some() || catalogo::que_le_interesa(textos, None, s.vehiculos).iter().any(|x| x.1 == "nombrado") {
        return None;
    }
    di(s, textos, "por_que_ese_precio", &[])
}

/// «Si me llevo el Mille y el Crown juntos, ¿cuánto me hace?»: cada uno y la suma. Se le preguntaba cuál le gusta más (tanda V, 26-dic).
fn juntos_serian(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(juntos|juntas|los (dos|2|tres|3)|ambos|las dos|l[oa]s (llevo|compro)|de una sola)\b"));
    static CUANTO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(cuanto|precio|en que me|rebaj\w+|descuento)\b"));
    static LLEVA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(llev\w+|compr\w+)\b"));
    if !R.is_match(t) || !CUANTO.is_match(t) || !LLEVA.is_match(t) {
        return None;
    }
    let van: Vec<&Vehiculo> = catalogo::que_le_interesa(textos, None, s.vehiculos).into_iter().filter(|x| x.1 == "nombrado").map(|x| x.0).collect();
    // Cada nombre tiene que ser uno solo: con dos Corsa no se sabe cuál suma.
    if van.len() != 2 || van.iter().any(|v| v.estado != "disponible" || v.precio.is_none_or(|p| p <= 0)) || catalogo::hablado(van[0]) == catalogo::hablado(van[1]) {
        return None;
    }
    let cada: Vec<String> = van.iter().map(|v| format!("{} está en ${}", catalogo::hablado(v), catalogo::miles(v.precio.unwrap_or_default()))).collect();
    let datos = cada.join(" y ");
    let datos = datos.chars().next().map(|c| c.to_uppercase().chain(datos.chars().skip(1)).collect::<String>()).unwrap_or_default();
    let total = catalogo::miles(van.iter().filter_map(|v| v.precio).sum());
    let c = di(s, textos, "juntos_serian", &[("{datos}", &datos), ("{total}", &total)])?;
    Some(Contestacion { adjunto: Some(varios(&van)), aviso: Some(format!("Quiere llevarse dos: {}", van.iter().map(|v| catalogo::corto(v)).collect::<Vec<_>>().join(" y "))), ..c })
}

/// «Sea sincero, por favor», después de preguntar por un golpe: lo sabe el dueño. Se le contestaba «le entiendo» (tanda V, 26-dic).
pub(crate) fn con_sinceridad(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    let t = &*normalizar(&textos.join(" "));
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(sea|se|siendo|seame|hableme|digame) (bien |muy )?(sincer[oa]|honest[oa]|franc[oa]|con sinceridad|con la verdad)\b|\b(digame|dime) la verdad\b"));
    if !R.is_match(t) || t.split_whitespace().count() > 8 || orbita_intenciones::vendedor::pide_consejo(t) && t.contains("cual") {
        return None;
    }
    let antes: Vec<&str> = s.historia.iter().filter(|l| !l.propio).skip(1).take(1).filter_map(|l| l.texto.as_deref()).collect();
    let que = antes.first()?;
    Some(Contestacion { ayuda: Some(format!("Te pide que seas sincero: preguntó «{que}»")), ..di(s, textos, "con_sinceridad", &[])? })
}

/// «Muchas gracias por la información», y es lo primero que escribe: viene del anuncio. Se le ofrece ayuda; preguntarle qué busca suena a que no se le leyó (tanda V, 26-dic).
pub(crate) fn agradece_de_entrada(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"^ ?((hola|buen[oa]s? (dias?|tardes?|noches?)|ok|listo|ya|bueno|muy amable)[ ,.!]*)*(muchas |mil |muchisimas )?gracias( (por|x) (la |su |tu |toda la )?(informacion|info|ayuda|atencion|respuesta|datos?))?( amig[oa]| muy amable)?[ .!]*$"));
    if !s.primero || !R.is_match(&normalizar(&textos.join(" "))) {
        return None;
    }
    di(s, textos, "con_gusto_ayudo", &[])
}

/// «Es mi primer carro, no sé nada, ¿cuál me conviene?»: se le preguntaba «¿de cuál? dime el modelo» (tanda V, 26-dic).
fn primer_carro(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(primer (carr\w+|auto|vehiculo)|no (se|conozco|entiendo) (nada|mucho|casi nada) de (carr\w+|autos|mecanica|vehiculos))\b"));
    if !R.is_match(t) || !catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty() || hilo::el_de_ahora(s.historia, s.vehiculos).is_some() || recomendar::gusto(s.historia).dinero.is_some() {
        return None;
    }
    di(s, textos, "primer_carro", &[])
}

/// «No pude ir ayer, se me enfermó el niño»: no pasa nada, y se le pregunta qué día puede. Se quedaba sin respuesta (tanda U, 26-dic).
fn no_pudo_ir(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(no|ya no|nunca) (le |les |te |me |nos )?(pude|pudimos|alcance|alcanzamos|logre|logramos)( a)? (ir|pasar|llegar|asomar\w*|acercar\w*|visitar\w*|salir|caer\w*)\b"));
    if !R.is_match(t) || t.contains('?') || !orbita_intenciones::cuando::dias_que_nombra(t, 0).is_empty() || !catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty() {
        return None;
    }
    let (texto, gancho) = ["reagendar", "te_espero_otro_dia"].iter().find_map(|k| frase(k, s, &[("{trato}", promesas::trato(s.historia).0)]).filter(|x| !ya_escrita(&x.0, s)))?;
    Some(Contestacion { texto: saludando(s, textos, &texto), gancho, etapa: Some("negociando"), ..Default::default() })
}

/// «¿Puedo pagar una parte ahora y otra en enero?»: no hay pagos por partes; sí se aparta con una reserva. Se le decía «con gusto, aquí le espero», que suena a que sí (tanda U, 26-dic).
fn en_partes(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(una parte|la mitad|un abono|una cuota|algo|un poco|\d+)( \w+){0,3} (ahora|ahorita|hoy|primero|de una) (y|e)( \w+){0,2} (otra|otro|el resto|lo demas|la otra|el saldo|la diferencia|lo que falta)\b|\b(pagar\w*|pago|cancelar\w*|abonar\w*|doy|dar\w*) (\w+ )?(en|por|a) (partes|cuotas|plazos|pagos|\w+ (pagos|partes|cuotas)|mensualidades)\b|\b(el resto|la otra parte|la otra mitad|lo demas|el saldo) (en|a fin|para|el|la|despues|luego) (enero|febrero|marzo|abril|mayo|junio|julio|agosto|septiembre|octubre|noviembre|diciembre|fin|de mes|proxim\w+|otr[oa])\b"));
    // Con un trato abierto, los abonos los lleva `tratos`.
    if !R.is_match(t) || !s.tratos.is_empty() || t.contains("parte de pago") {
        return None;
    }
    Some(Contestacion { aviso: Some("Pregunta si puede pagar en partes: le dije que no hay financiamiento y que con una reserva se lo apartas".into()), ..di(s, textos, "en_partes", &[])? })
}

/// «¿Puedo llevar el carro donde mi mecánico?»: aquí lo revisa con calma; sacarlo hasta otro taller lo decide el dueño (tanda U, 26-dic).
fn llevarlo_a_su_mecanico(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(llev\w+|sacar\w*|saco)( \w+){0,4} (donde|a donde|adonde|a|al|hasta) (mi|un|otro|el|la|una|otra) (mecanic\w+|taller|tecnic\w+|electromecanic\w+)( mio| de confianza)?\b"));
    if !R.is_match(t) || t.contains("llevo a mi mecanic") || t.contains("llevar a mi mecanic") {
        return None;
    }
    let de = hilo::el_de_ahora(s.historia, s.vehiculos).or_else(|| catalogo::que_le_interesa(textos, None, s.vehiculos).into_iter().map(|x| x.0).next()).map(|v| format!(" {}", catalogo::corto(v))).unwrap_or_default();
    Some(Contestacion { ayuda: Some(format!("Quiere llevar{de} donde su mecánico: dile si se puede")), ..di(s, textos, "llevarlo_al_mecanico", &[])? })
}

/// «¿Qué incluye ese precio?»: el carro; la matrícula que deba y el traspaso van aparte. Se le volvía a mandar la ficha (tanda U, 26-dic).
fn que_incluye(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\bque (me )?(incluye|cubre|viene incluid\w+|esta incluid\w+|entra)\b.{0,24}\b(precio|valor|costo)\b|\b(precio|valor|costo)\b.{0,16}\bque (me )?(incluye|cubre|trae)\b"));
    if !R.is_match(t) {
        return None;
    }
    let v = catalogo::que_le_interesa(textos, None, s.vehiculos).into_iter().map(|x| x.0).next().or_else(|| hilo::el_de_ahora(s.historia, s.vehiculos)).filter(|v| v.estado == "disponible")?;
    let aparte = frase("traspaso_aparte", s, &[]).map(|x| format!(". {}", x.0.trim_end_matches('.'))).unwrap_or_default();
    di(s, textos, "que_incluye", &[("{datos}", &format!("{}{aparte}", crate::flujos::en_una_linea(v)))])
}

/// Con la visita puesta: «y de paso me enseña la Captiva». Se le decía «venga a verlo hoy», y venía el martes (tanda T, 26-dic).
fn tambien_ese_dia(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static OTRO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(de paso|tambien|ademas|ese (mismo )?dia|ahi mismo|aprovech\w+|de una vez)\b"));
    static VER: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(ensen\w+|muestr\w+|mostr\w+|ver(lo|la)?|veo|vemos|miro|mirar|reviso|revisar|probar|pruebo)\b"));
    let (para, _) = s.cita?;
    if !OTRO.is_match(t) || !VER.is_match(t) || !orbita_intenciones::cuando::dias_que_nombra(t, 0).is_empty() {
        return None;
    }
    let [(v, _)] = catalogo::que_le_interesa(textos, None, s.vehiculos)[..] else { return None };
    if v.estado != "disponible" {
        return None;
    }
    let dia = orbita_intenciones::cuando::decir_dia(s.ajustes.local(para).0, s.ajustes.local(s.ahora).0);
    let c = di(s, textos, "tambien_ese_dia", &[("{dia}", &dia), ("{el_vehiculo}", &catalogo::sin_confundir(v, s.vehiculos))])?;
    Some(Contestacion { adjunto: Some(Adjunto::Vehiculo(v.id)), aviso: Some(format!("En la visita quiere ver también {}", catalogo::corto(v))), ..c })
}

/// «No quiero viajar en vano, ¿está en buenas condiciones?»: necesita saberlo antes. «No hay ningún problema, son 13 horas» no le servía (tanda T, 26-dic).
fn en_vano(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(viaj\w+|ir|venir|vaya|vuelta|viaje|irme|llegar)( \w+){0,3} (en vano|de gana|por gusto|de balde|por nada)\b"));
    // «¿Todavía lo tiene? Para no ir en vano»: lo que quiere saber es si sigue.
    static SIGUE: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(todavia|aun|sigue|disponible|vendi\w+|lo tiene|la tiene|esta ahi)\b"));
    if !R.is_match(t) || SIGUE.is_match(t) {
        return None;
    }
    let v = catalogo::que_le_interesa(textos, None, s.vehiculos).into_iter().map(|x| x.0).next().or_else(|| hilo::el_de_ahora(s.historia, s.vehiculos)).filter(|v| v.estado == "disponible")?;
    let c = di(s, textos, "no_viajes_en_vano", &[("{el_vehiculo}", &catalogo::sin_confundir(v, s.vehiculos))])?;
    // Si todavía no lo ha visto, van sus fotos.
    let visto = hilo::el_de_ahora(s.historia, s.vehiculos).is_some_and(|x| x.id == v.id) && s.historia.iter().any(|l| l.propio);
    Some(Contestacion { adjunto: (!visto).then_some(Adjunto::Vehiculo(v.id)), ayuda: Some(format!("No quiere viajar en vano: cuéntale cómo está {} o mándale un video", catalogo::corto(v))), ..c })
}

/// «Dígame sí o no», después de que ofreció y se le mantuvo el precio (tanda T, 26-dic).
fn si_o_no(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(si o no|sin (tanta |mucha )?vueltas?|no me haga (dar|ir|perder|venir|viajar)|para no (ir|dar la vuelta|perder))\b"));
    if !R.is_match(t) {
        return None;
    }
    let v = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible")?;
    let monto = v.dejado.or(v.precio).filter(|p| *p > 0)?;
    let regateo = s.historia.iter().filter(|l| !l.propio).take(8).filter_map(|l| l.texto.as_deref()).any(|t| orbita_intenciones::detectar(t).iter().any(|i| matches!(i, Intencion::Oferta | Intencion::Negociable)));
    if !regateo {
        return None;
    }
    Some(Contestacion { aviso: Some(format!("Quiere un sí o un no a lo que ofreció por {}: le mantuve ${}", catalogo::corto(v), catalogo::miles(monto))), ..di(s, textos, "si_o_no", &[("{monto}", &catalogo::miles(monto))])? })
}

/// «¿No es muy viejo ya?»: le preocupa el año. Se le mandaba la ficha sin decirle nada (tanda T, 26-dic).
fn es_viejito(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(es|esta|esta?ria|seria|son|no es|parece|se me hace) (como |ya |un poco |medio |algo )*(muy|bien|medio|bastante|demasiado|algo|un poco)? ?(viej[oa]|viejit[oa]|antigu[oa]|antiguit[oa]|pasad[oa] de anos)\b"));
    if !R.is_match(t) || t.contains(" mas viej") || orbita_intenciones::tiene_uno(t) || crate::flujos::es_suyo(t) {
        return None;
    }
    let v = match catalogo::que_le_interesa(textos, None, s.vehiculos)[..] {
        [(v, _)] => v,
        [] => hilo::el_de_ahora(s.historia, s.vehiculos)?,
        _ => return None,
    };
    let anio = v.anio.filter(|_| v.estado == "disponible")?.to_string();
    di(s, textos, "es_viejito", &[("{el_vehiculo}", catalogo::hablado(v).trim_end_matches(&anio).trim_end()), ("{anio}", &anio)])
}

/// «Me interesa el Fiorino, pero primero tengo que vender el mío»: se le mandaba la ficha y nada de lo suyo, que es lo que lo frena.
fn vende_primero(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    if !orbita_intenciones::vende_antes(t) || t.contains('?') {
        return None;
    }
    let v = hilo::el_de_ahora(s.historia, s.vehiculos).or_else(|| catalogo::que_le_interesa(textos, None, s.vehiculos).into_iter().map(|x| x.0).next()).filter(|v| v.estado == "disponible")?;
    di(s, textos, "vende_primero", &[("{el_vehiculo}", &catalogo::sin_confundir(v, s.vehiculos)), ("{datos}", &lo_suyo::lo_que_falta(s))])
}

/// «Mándeme una foto de usted», «una foto del patio»: quiere saber con quién trata. La toma una persona; se le preguntaba de qué carro.
fn foto_de_la_persona(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    if !orbita_intenciones::foto_de_la_persona(t) {
        return None;
    }
    Some(Contestacion { aviso: Some("Quiere una foto tuya en el patio: mándasela tú".into()), ..di(s, textos, "foto_de_la_persona", &[])? })
}

/// «Está muy arriba, algo así mismo pero más viejito»: los de la misma clase que cuestan menos. Se le ofrecía un descuento del mismo.
fn mas_barato_que_ese(s: &Situacion, textos: &[&str], t: &str) -> Option<Contestacion> {
    static OTRO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(algo|alg\w+ otr[oa]|otr[oa]s?|uno|una|parecid[oa]s?|similar(es)?|igual(es)?|asi mismo|de esos|de esas)\b"));
    static MENOS: LazyLock<Regex> = LazyLock::new(|| patron(r"\bmas (viej\w+|antigu\w+|barat\w+|economic\w+|accesible\w*|baj(o|a|ito|ita)( de precio)?|comod[oa]s?)\b|\bmenos (car\w+|precio)\b|\bno (tan|muy) car\w+\b"));
    if !OTRO.is_match(t) || !MENOS.is_match(t) || modelos::modelo(t).is_some() || orbita_intenciones::presupuesto(t).is_some() {
        return None;
    }
    let ese = hilo::el_de_ahora(s.historia, s.vehiculos)?;
    let tope = ese.precio.filter(|p| *p > 0)?;
    let clase = recomendar::clase(ese);
    let mut van: Vec<&Vehiculo> =
        s.vehiculos.iter().filter(|v| v.estado == "disponible" && v.id != ese.id && v.moto == ese.moto && recomendar::clase(v) == clase && v.precio.is_some_and(|p| p > 0 && p * 100 <= tope * 95)).collect();
    // El que más se le acerca primero: quien vio uno de quince mil no busca el de dos mil.
    van.sort_by_key(|v| std::cmp::Reverse(v.precio));
    let van: Vec<&Vehiculo> = van.into_iter().take(4).collect();
    if van.is_empty() {
        return None;
    }
    Some(Contestacion { adjunto: Some(varios(&van)), ..di(s, textos, "mas_baratos_que_ese", &[])? })
}

fn varios(v: &[&Vehiculo]) -> Adjunto {
    match v {
        [uno] => Adjunto::Vehiculo(uno.id),
        _ => Adjunto::Opciones(v.iter().map(|v| v.id).collect()),
    }
}

/// «Ese del furgoncito», «el carro blanco que tiene en la foto, ¿todavía está?»: no dice el nombre, dice cómo es. Si es uno, ese; si son pocos, se le enseñan.
fn senala_como_es(s: &Situacion, textos: &[&str], t: &str, pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Dato, Disponible, Estado, Fotos, Interes, Precio, Tecnico, Tipo};
    static DE_COLOR: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:el|la|ese|esa|este|esta|del) (?:carr\w+|auto|autito|vehiculo|camioneta|jeep|furgon\w*) (?:de color |color )?(\w+)\b"));
    static DEL_TIPO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:el|la|ese|esa|este|esta|del) (?:de la |del |de )?(\w+)\b"));
    let suyo = s.historia.iter().filter(|l| !l.propio).take(6).filter_map(|l| l.texto.as_deref()).any(|t| orbita_intenciones::tiene_uno(t) || crate::flujos::es_suyo(&normalizar(t)));
    if suyo
        || !pide.iter().all(|i| i.es_social() || matches!(i, Dato | Disponible | Estado | Fotos | Interes | Precio | Tecnico | Tipo))
        || !catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty()
        || orbita_intenciones::presupuesto(t).is_some()
    {
        return None;
    }
    let hay = |f: &dyn Fn(&Vehiculo) -> bool| s.vehiculos.iter().filter(|v| v.estado == "disponible" && f(v)).collect::<Vec<_>>();
    let mut van: Vec<&Vehiculo> = DE_COLOR.captures_iter(t).filter_map(|m| recomendar::color_que_dice(m.get(1)?.as_str())).next().map(|c| hay(&|v| !v.moto && recomendar::es_de_color(v, c))).unwrap_or_default();
    // Con uno ya elegido, «¿y esa camioneta?» habla de ese.
    if van.is_empty() && t.split_whitespace().count() <= 8 && DEL_TIPO.is_match(t) {
        let clase = DEL_TIPO.captures_iter(t).filter_map(|m| recomendar::clase_que_dice(m.get(1)?.as_str())).next();
        let ya = hilo::el_de_ahora(s.historia, s.vehiculos).is_some_and(|v| recomendar::clase(v) == clase);
        van = clase.filter(|_| !ya).map(|c| hay(&|v| recomendar::clase(v) == Some(c))).unwrap_or_default();
    }
    // De los que acaba de ver, si alguno es así.
    let vistos: Vec<i64> = hilo::mostrados(s.historia, s.vehiculos).iter().map(|v| v.id).collect();
    if van.iter().any(|v| vistos.contains(&v.id)) {
        van.retain(|v| vistos.contains(&v.id));
    }
    if van.is_empty() || van.len() > 6 {
        return None;
    }
    Some(Contestacion { adjunto: Some(varios(&van)), ..di(s, textos, if van.len() == 1 { "es_este" } else { "cual_de_estos" }, &[])? })
}
