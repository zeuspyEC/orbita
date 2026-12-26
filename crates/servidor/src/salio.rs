//! El carro del que se hablaba dejó de estar disponible en plena charla (dueño, 23-dic): «sabe que mi estimado, mil disculpas, el vehículo lo
//! acaban de negociar». Se le dice una sola vez, pida lo que pida de ese carro, y se le muestran los parecidos.
//!
//! De fábrica se dice «reservado». «Ya se vendió», solo si el dueño marcó que de ese carro se puede decir.

use orbita_datos::catalogo::Vehiculo;
use orbita_datos::flujos::Linea;
use orbita_intenciones::cuando::decir_dia;
use orbita_intenciones::{Intencion, normalizar, vendedor as pregunta};

use crate::flujos::{Adjunto, Contestacion, Situacion, dudar, frase, saludando, ya_escrita, ya_viene};
use crate::{catalogo, hilo, promesas};

/// Hasta cuándo se dice que «lo acaban de» negociar.
const RECIEN: i64 = 48 * 3600;

/// De ese se le puede decir al cliente que se vendió.
pub(crate) fn se_dice_vendido(v: &Vehiculo) -> bool {
    v.estado == "vendido" && v.se_dice_vendido == Some(true)
}

pub(crate) fn recien(v: &Vehiculo, ahora: i64) -> bool {
    v.estado != "disponible" && v.salio_en.is_some_and(|t| ahora - t < RECIEN)
}

/// El carro del que se le hablaba y ya no está, si todavía no se le dijo; y si acaba de salir. `historia` va del más nuevo al más viejo.
pub(crate) fn el_que_salio<'a>(historia: &[Linea], vehiculos: &'a [Vehiculo], ahora: i64) -> Option<(&'a Vehiculo, bool)> {
    if vehiculos.iter().all(|v| v.estado == "disponible") {
        return None;
    }
    // Como estaba el patio cuando se hablaba: «el Sail» era ese, aunque hoy quede otro a la venta.
    let antes: Vec<Vehiculo> = vehiculos.iter().cloned().map(|v| if recien(&v, ahora) { Vehiculo { estado: "disponible".into(), ..v } } else { v }).collect();
    let id = hilo::el_de_ahora(historia, &antes)?.id;
    let v = vehiculos.iter().find(|v| v.id == id && v.estado != "disponible")?;
    // Si no consta cuándo salió, cuenta todo lo que se hablaron.
    let (antes_de, despues_de) = (|f: i64| v.salio_en.is_none_or(|s| f <= s), |f: i64| v.salio_en.is_none_or(|s| f >= s));
    let lo_nombra = |l: &Linea| l.texto.as_deref().is_some_and(|t| catalogo::que_le_interesa(&[t], None, &antes).iter().any(|x| x.0.id == id));
    // Se lo mostramos, o preguntó por él y algo se le contestó: unas fotos no llevan su nombre. A quien pregunta por primera vez cuando ya no
    // está se le contesta como siempre; y «tengo un Sail» habla del suyo.
    let suyo = |l: &Linea| l.texto.as_deref().is_some_and(|t| orbita_intenciones::tiene_uno(t) || orbita_intenciones::detectar(t).iter().any(|i| matches!(i, Intencion::Vende | Intencion::Cambio)));
    let se_hablo = historia.iter().enumerate().any(|(n, l)| {
        antes_de(l.fecha) && lo_nombra(l) && (l.propio || (!suyo(l) && historia[..n].iter().any(|x| x.propio && antes_de(x.fecha))))
    });
    let ya_lo_sabe = historia.iter().any(|l| l.propio && despues_de(l.fecha) && l.texto.as_deref().is_some_and(dice_que_no_esta));
    (se_hablo && !ya_lo_sabe).then(|| (v, recien(v, ahora)))
}

/// El de su visita, que ya no está, aunque se haya hablado de varios y no se sepa por cuál venía: así quedó anotado al poner el día (24-dic).
pub(crate) fn el_de_su_visita<'a>(historia: &[Linea], vehiculos: &'a [Vehiculo], ahora: i64, vehiculo: Option<i64>) -> Option<(&'a Vehiculo, bool)> {
    let v = vehiculos.iter().find(|v| Some(v.id) == vehiculo && recien(v, ahora))?;
    let ya_lo_sabe = historia.iter().any(|l| l.propio && v.salio_en.is_none_or(|s| l.fecha >= s) && l.texto.as_deref().is_some_and(dice_que_no_esta));
    (!ya_lo_sabe).then_some((v, true))
}

/// Viene, y el carro por el que venía ya no está: cómo se llama. Para que el dueño le tenga listo otro; al cliente no se le dice.
pub(crate) fn el_suyo_ya_no_esta(s: &Situacion) -> Option<String> {
    el_que_salio(s.historia, s.vehiculos, s.ahora).map(|(v, _)| catalogo::sin_confundir(v, s.vehiculos))
}

/// Pregunta por primera vez por uno que ya no está: eso es lo primero que tiene que saber, pregunte lo que pregunte de él. Por la matrícula de uno vendido se llamaba al
/// dueño, y el cliente se quedaba esperando (simulacro del 24-dic). Si ya se le dijo y vuelve a preguntar, se le recuerda con otras palabras.
pub(crate) fn el_que_ya_no_esta(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Cambio, Catalogo, Descarte, Humano, Queja, Tipo, Vende};
    // «Esa es la Suzuki que le dije»: habla de la suya, aunque aquí hubo otra de esa marca.
    if pide.iter().any(|i| matches!(i, Cambio | Catalogo | Descarte | Humano | Queja | Tipo | Vende)) || crate::flujos::habla_del_suyo(s) {
        return None;
    }
    let nuevos: Vec<&str> = textos.iter().rev().copied().collect();
    // De dos que se llamaban igual y ya no están, el último que salió.
    let mut van: Vec<&Vehiculo> = catalogo::que_le_interesa(&nuevos, None, s.vehiculos).into_iter().map(|x| x.0).collect();
    van.sort_by_key(|v| std::cmp::Reverse(v.salio_en));
    if van.iter().any(|v| v.estado == "disponible") {
        return None;
    }
    let v = *van.first()?;
    if quiza_es_suyo(s.historia, v.salio_en.unwrap_or(s.ahora)) || textos.iter().any(|t| orbita_intenciones::tiene_uno(t)) {
        return None;
    }
    let (trato, _) = promesas::trato(s.historia);
    let texto = catalogo::reservado(v, s.vehiculos, &s.ajustes.reservado);
    let otros: Vec<i64> = catalogo::similares(v, s.vehiculos).iter().map(|x| x.id).collect();
    if s.historia.iter().any(|l| l.propio && l.texto.as_deref().is_some_and(dice_que_no_esta)) {
        let (texto, gancho) = frase("sigue_sin_estar", s, &[("{trato}", trato)]).filter(|x| !ya_escrita(&x.0, s))?;
        return Some(Contestacion { texto, gancho, etapa: Some("interesado"), ..Default::default() });
    }
    let hay = s.vehiculos.iter().any(|x| x.estado == "disponible" && !x.moto);
    let adjunto = if otros.is_empty() { (hay && !v.moto).then_some(Adjunto::Catalogo) } else { Some(Adjunto::Opciones(otros)) };
    Some(Contestacion { texto: saludando(s, textos, &texto), adjunto, etapa: Some("interesado"), ..Default::default() })
}

fn dice_que_no_esta(t: &str) -> bool {
    let t = normalizar(t);
    ["acaban de", "reservad", "se vendio", "vendimos", "ya no esta", "ya no lo tengo", "ya no la tengo"].iter().any(|x| t.contains(x))
}

/// Puede ser quien lo reservó o lo compró: decirle «lo acaban de reservar» sería un disparate. Lo ve el dueño. `salio`: cuándo dejó de estar.
pub(crate) fn quiza_es_suyo(historia: &[Linea], salio: i64) -> bool {
    const PAGO: [&str; 15] = ["deposit", "transferenc", "transferi", "abono", "abone", "le aparte", "lo aparte", "lo separe", "separemelo", "reserve", "reservemelo", "ya lo compre", "le compre", "que compre", "mi carro nuevo"];
    // Dicho antes de que saliera, pudo ser él; dicho después, es que todavía no sabe que ya no está.
    const DECIDIDO: [&str; 8] = ["me lo llevo", "me la llevo", "trato hecho", "retirar el", "retirarlo", "contrato", "a mi nombre", "ya llegue"];
    const NOSOTROS: [&str; 14] = [
        "felicidades", "felicitaciones", "su compra", "tu compra", "su nuevo", "tu nuevo", "queda separado", "queda reservado", "le reservo", "te reservo", "se lo reservo", "te lo reservo", "recibi su", "saludarle hoy en el patio",
    ];
    historia.iter().take(40).filter_map(|l| Some((l, normalizar(l.texto.as_deref()?)))).any(|(l, t)| {
        let hay = |v: &[&str]| v.iter().any(|x| t.contains(x));
        if l.propio { hay(&NOSOTROS) } else { hay(&PAGO) || (l.fecha <= salio && hay(&DECIDIDO)) }
    })
}

/// Cómo se le dice: `clave` con «_vendido» o «_reservado», según lo que se pueda decir de ese carro.
fn dicho(clave: &str, s: &Situacion, v: &Vehiculo) -> Option<(String, Option<String>)> {
    let (como, _) = promesas::trato(s.historia);
    let (texto, gancho) = frase(&format!("{clave}_{}", if se_dice_vendido(v) { "vendido" } else { "reservado" }), s, &[("{trato}", como), ("{el_vehiculo}", &catalogo::sin_confundir(v, s.vehiculos))])?;
    // «La moto … la acaban de negociar». Sin saber cómo decirle: «sabe que mil disculpas», sin la coma.
    let texto = if como.is_empty() { texto.replace(" que, mil disculpas", " que mil disculpas") } else { texto };
    Some((if v.moto { texto.replace(" lo acaban", " la acaban").replace(" está reservado", " está reservada") } else { texto }, gancho))
}

/// Lo que se le muestra en su lugar, con sus fotos con precio.
fn en_su_lugar(s: &Situacion, v: &Vehiculo) -> (String, Option<Adjunto>) {
    let otros: Vec<i64> = catalogo::similares(v, s.vehiculos).iter().filter(|x| x.tarjeta.is_some() || !x.fotos.is_empty()).map(|x| x.id).collect();
    let clave = match otros.len() {
        0 => "salio_sin_parecidos",
        1 => "salio_un_parecido",
        _ => "salio_parecidos",
    };
    (frase(clave, s, &[]).map(|x| x.0).unwrap_or_default(), (!otros.is_empty()).then_some(Adjunto::Opciones(otros)))
}

/// Pide algo del carro del que se hablaba, y acaba de salir: eso es lo primero que tiene que saber.
pub(crate) fn contestar(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Contado, Dato, Deuda, Dia, Disponible, Estado, Fotos, Garantia, Horario, Interes, Negociable, Oferta, Papeles, Precio, Presupuesto, Prueba, Si, Tecnico, Tipo, Ubicacion, Viaje, Visita};
    let viene = textos.iter().any(|t| ya_viene(&normalizar(t)));
    let de_ese = |i: &Intencion| matches!(i, Contado | Dato | Deuda | Dia | Disponible | Estado | Fotos | Garantia | Horario | Interes | Negociable | Oferta | Papeles | Precio | Prueba | Si | Tecnico | Ubicacion | Viaje | Visita);
    // «Tengo 4.500, ¿le sirve?» ofrece por ese; «algo hasta 4.000» ya busca otro.
    let ofrece = pide.contains(&Presupuesto) && !pide.contains(&Tipo) && !textos.iter().any(|t| [" algo ", " algun", " otr", " que tiene"].iter().any(|x| format!(" {} ", normalizar(t)).contains(x)));
    let dichos: [fn(&str) -> bool; 7] = [pregunta::se_lo_lleva, pregunta::sigue_ahi, pregunta::quiere_probarlo, pregunta::pide_video, pregunta::precio_real, pregunta::pide_que_lo_espere, pregunta::le_parece_caro];
    let del_carro = |t: &&str| !orbita_intenciones::campos::campos(t).is_empty() || dichos.iter().any(|es| es(t));
    if !viene && !ofrece && !pide.iter().any(de_ese) && !textos.iter().any(del_carro) {
        return None;
    }
    // Cuenta cómo es el suyo, aunque aquí hubo otro de esa marca.
    if crate::seguido::describe_el_suyo(s, textos) {
        return None;
    }
    let (v, recien) = el_que_salio(s.historia, s.vehiculos, s.ahora)?;
    // Con la visita puesta no se le adelanta que se vendió: «no hay problema, que venga y se lleve el otro; si se le dice, puede que ya no venga ni al patio» (dueño, 24-dic). Si es él
    // quien pregunta por ese carro, sí se le dice la verdad.
    let pregunta_por_el = pide.iter().any(|i| matches!(i, Dato | Deuda | Disponible | Estado | Fotos | Garantia | Negociable | Oferta | Papeles | Precio | Tecnico)) || textos.iter().any(del_carro);
    if s.cita.is_some() && !pregunta_por_el {
        return None;
    }
    let suyo = catalogo::hablado(v);
    if quiza_es_suyo(s.historia, v.salio_en.unwrap_or(s.ahora)) {
        return Some(dudar(format!("Pregunta por {suyo}, que ya no está disponible, y puede ser quien lo reservó o lo compró: contéstale tú")));
    }
    let (texto, gancho) = dicho(if recien { "recien" } else { "ya_salio" }, s, v)?;
    let (sigue, adjunto) = en_su_lugar(s, v);
    let (hoy, _) = s.ajustes.local(s.ahora);
    // La visita sigue en pie: que venga a ver los otros.
    let igual = s.cita.map(|(para, _)| decir_dia(s.ajustes.local(para).0, hoy)).and_then(|dia| frase(if adjunto.is_some() { "igual_te_espero" } else { "igual_te_espero_otros" }, s, &[("{trato}", promesas::trato(s.historia).0), ("{dia}", &dia)]));
    let sigue = match igual {
        Some((t, _)) if adjunto.is_some() => format!("{}\n\n{t}", sigue.split("\n\n").next().unwrap_or_default()),
        Some((t, _)) => t,
        None => sigue,
    };
    let aviso = if viene {
        Some(format!("Viene ahora por {suyo}, que ya no está disponible: ya se lo dije"))
    } else {
        s.cita.map(|(para, _)| format!("Quería venir {} por {suyo}, que ya no está disponible: ya se lo dije", decir_dia(s.ajustes.local(para).0, hoy)))
    };
    Some(Contestacion { texto: saludando(s, textos, &format!("{texto}\n\n{sigue}")), gancho, adjunto, aviso, etapa: Some("interesado"), ..Default::default() })
}

/// Quiere apartar o pagar uno que ya es de otra persona.
pub(crate) fn no_esta(s: &Situacion, textos: &[&str], v: &Vehiculo) -> Option<Contestacion> {
    let (texto, gancho) = dicho(if recien(v, s.ahora) { "recien" } else { "ya_salio" }, s, v)?;
    let (sigue, adjunto) = en_su_lugar(s, v);
    Some(Contestacion { texto: saludando(s, textos, &format!("{texto}\n\n{sigue}")), gancho, adjunto, etapa: Some("interesado"), ..Default::default() })
}

/// Lo mismo, escribiéndole nosotros: tenía visita por ese carro, esperaba un dato o le tocaba un seguimiento.
pub(crate) fn avisar(s: &Situacion, v: &Vehiculo) -> Option<Contestacion> {
    if quiza_es_suyo(s.historia, v.salio_en.unwrap_or(s.ahora)) {
        return None;
    }
    let (mut texto, gancho) = dicho("aviso", s, v)?;
    // Miraba dos y se vendieron los dos: se le dice de una vez, no que venga por el otro.
    let hablo_de = |x: &Vehiculo| s.historia.iter().take(40).filter_map(|l| l.texto.as_deref()).any(|t| catalogo::que_le_interesa(&[t], None, s.vehiculos).iter().any(|y| y.0.id == x.id));
    let tambien: Vec<&Vehiculo> = s.vehiculos.iter().filter(|x| x.id != v.id && !x.moto && !v.moto && recien(x, s.ahora) && se_dice_vendido(x) == se_dice_vendido(v) && hablo_de(x)).collect();
    if let [otro] = tambien[..] {
        let uno = catalogo::sin_confundir(v, s.vehiculos);
        texto = texto.replacen(&uno, &format!("{uno} y {}", catalogo::sin_confundir(otro, s.vehiculos)), 1).replace(" lo acaban", " los acaban").replace("ya se vendió", "ya se vendieron");
    }
    let (sigue, adjunto) = en_su_lugar(s, v);
    Some(Contestacion { texto: format!("{texto}\n\n{sigue}"), gancho, adjunto, ..Default::default() })
}
