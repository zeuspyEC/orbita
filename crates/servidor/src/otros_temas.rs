//! Lo que casi nadie pregunta, pero alguien pregunta en cada live: si hay parqueadero, si reciben transferencia, en qué parada del metro se baja, si dan factura, qué tiene que
//! llevar. Se contestaba con otra cosa: a «¿qué tengo que llevar?», el catálogo; a «me pasa el número del dueño», que los papeles están firmados (cuarta tanda del simulacro,
//! 24-dic).
//!
//! Cada tema se reconoce por sus palabras o por la red de las lecciones, y tiene una sola manera de resolverse: se le dice, o se le confirma y se le pregunta al dueño **una vez**;
//! lo que él conteste queda sabido para el siguiente.

use std::sync::LazyLock;

use orbita_datos::flujos::Linea;
use orbita_intenciones::{Intencion, Regex, limpiar, normalizar, patron};

use crate::flujos::{Adjunto, Contestacion, Situacion, frase, responder, saludando, todas, ya_escrita};
use crate::{directo, lectura, pedidos, promesas};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hace {
    /// Se le contesta con esa frase.
    Dice(&'static str),
    /// Lo sabe el dueño. Esto se le avisa, si no lo ha contestado nunca.
    Pregunta(&'static str),
}

struct Tema {
    nombre: &'static str,
    /// Las palabras que lo delatan.
    son: Regex,
    hace: Hace,
    /// Además de contestarle, conviene que el dueño lo sepa.
    aviso: Option<&'static str>,
}

static TEMAS: LazyLock<Vec<Tema>> = LazyLock::new(|| {
    use Hace::{Dice, Pregunta};
    let t = |nombre, son: &str, hace, aviso| Tema { nombre, son: patron(son), hace, aviso };
    vec![
        t("no_estaba", r"\b(no (estaba|habia|encontre|hubo|salio)) (a )?(nadie|quien|usted|ninguno|el (encargado|senor|dueno|vendedor))\b|\bnadie (me |nos )?(atendio|abrio|salio|recibio)\b|\b(fui|pase|estuve|llegue) .{0,40}\bno (me |nos )?(abrieron|atendieron|le encontre|estaba)\b", Dice("estaba_cerrado"), Some("Dice que vino y encontró cerrado, o que nadie lo atendió")),
        t("con_el_dueno", r"\b(numero|contacto|telefono|celular) (de el |del |de la |de su )(dueno|duena|propietari[oa]|jefe|senor|persona)\b|\b(hablar|tratar|negociar|comuni\w+|contactar\w*) (directo |directamente )?con (el|la) (dueno|duena|propietari[oa])\b|\bno quiero intermediarios\b", Dice("por_aqui_te_atiendo"), Some("Quiere tratar con el dueño del carro")),
        t("varios_carros", r"\b(compro|llevo|cojo|comprar\w*|llevar\w*|quiero) (los |las |de a )?(2|3|4|5|6|dos|tres|cuatro|cinco|varios|algunos) (carr|aut|vehicul|de una|de contado|y |si )|\b(mayorista|por mayor|al por mayor|para revender|revendedor\w*|por lote)\b|\b(soy|somos) comerciantes?\b", Dice("por_varios"), Some("Quiere comprar varios: atiéndelo tú")),
        t("otro_igual", r"\b(otro|otra|uno|una) (igual|asi mismo|identic[oa]|como ese|del mismo)\b", Dice("otro_igual"), None),
        t("que_llevo", r"\bque (cosas |papeles |documentos )?(tengo que|debo|hay que|necesito|me toca|he de) (llevar|presentar|tener)\b|\bque (papeles |documentos )?llevo\b|\b(con|basta) (solo )?la cedula\b", Pregunta("Pregunta qué documentos necesita para comprar"), None),
        t("se_lo_lleva_hoy", r"\b(me lo|me la|lo|la) (puedo )?(llevo|llevar\w*|traigo|entregan) (hoy|el|ese) (mismo|mismo dia|dia mismo)\b|\b(mismo dia|ese rato|al instante|de una) .{0,20}(me lo|me la|entregan|llevo)\b|\b(me lo|me la|melo|mela) (puedo |podria )?(llevo|llevar\w*|traigo|traer\w*|entregan) .{0,12}\b(ese (mismo )?(rato|momento|instante|dia)|en el momento|enseguida|al instante|de una|de inmediato|ahi mismo)\b|\b(cuanto|en cuanto tiempo) (se )?(demoran?|tardan?) (en )?(entregar\w*|la entrega)\b", Pregunta("Pregunta si se lo puede llevar el mismo día que paga"), None),
        t("parqueadero", r"\b(parque(o|ar|adero|aderos|arme|arse)|estacion(ar|arme|amiento|arse)|garaje para|donde (dejar|dejo|puedo dejar|se deja) (el|mi|la) (carro|auto|moto|camioneta))\b", Pregunta("Pregunta si hay parqueadero"), None),
        t("metro", r"\b(en|que|cual|a que) (parada|estacion)\b|\b(en|el|del) metro\b|\b(ecovia|trole|trolebus)\b|\bque bus (me |pasa|cojo|tomo|coge)", Dice("en_metro"), None),
        t("transferencia", r"\b(transferencias?|transferir(le|les)?|transfiero|depositar(le|les)?|deposito (bancario|en el banco)|con deposito|aceptan depositos?|banca movil|cheques? certificados?)\b", Dice("acepta_transferencia"), None),
        t("factura", r"\bfactura\w*\b|\b(contrato|recibo|respaldo) (de |notariado|por)|\b(firma\w*|hac\w+|dan|hay) (un |el |algun )?contrato\b", Pregunta("Pregunta si das factura o contrato"), None),
        t("demora_tramite", r"\b(cuanto|que tiempo|en que tiempo|cuantos dias|en cuantos dias|en cuanto tiempo) .{0,16}\b(demora\w*|tarda\w*|dura\w*|sale|salen|entregan|hacen|toma|esta|estan|tengo|ya tengo) .{0,20}\b(traspaso|tramite|papeles|matricula|a mi nombre|notaria|cambio de dueno)\b|\b(traspaso|tramite) .{0,14}(demora|tarda|rapido)\b", Pregunta("Pregunta cuánto se demora el traspaso"), None),
        t("cupo", r"\b(para|de|entran|caben|quepan|quepamos|entremos) (6|7|8|9|10|11|12|seis|siete|ocho|nueve|diez) ?(personas|pasajeros|asientos|puestos|plazas)?\b|\b(tercera fila|cuantos pasajeros|cuantas personas)\b", Pregunta("Pregunta cuál sirve para varias personas"), None),
        t("duda_km", r"\b(kilometraje|kilometros|recorrido|tablero|tacometro|km) .{0,30}\b(real|original|alterad[oa]|adulterad[oa]|movid[oa]|verdad|no puede ser|raro)\b|\b(movido|alterado|adulterado|bajado) (el |ese )?(kilometraje|recorrido|tablero|tacometro)\b|\beso no puede ser\b", Dice("duda_del_recorrido"), None),
        t("mala_fama", r"\b(me (han dicho|dijeron|aconsejaron)|dicen|he oido|mi mecanico (me )?(dijo|dice)) .{0,40}\b(dan\w*|mal[oa]s?|problemas?|no (compre|valen|sirven)|carisim\w+|recalient\w+|botan|delicad\w+|gastan)\b|\b(mala fama|dolor\w* de cabeza|salen malos)\b", Dice("mala_fama"), None),
        t("mecanico", r"\b(mi|un|el|con) (mecanico|maestro)\b.{0,30}|\b(escaner|escanear|escanearlo)\b|\b(hacer|hago|hacerle) (revisar|ver) (antes|primero|en un taller)\b", Dice("con_su_mecanico"), None),
        t("hay_interesados", r"\b(alguien|gente|otros?|quien) (mas )?(interesad[oa]s?|que l[oa] quier\w+|preguntando|viendo)\b|\b(si me demoro|antes de que yo|no vaya a|no lo vaya a) .{0,16}vend\w+\b|\bya (lo|la) tiene (apalabrad|comprometid)[oa]\b|\bque ya no este\b", Dice("hay_interesados"), None),
        t("redes", r"\b(facebook|instagram|pagina (web|de facebook)|red social|redes sociales|tik ?tok|canal)\b.{0,20}\?|\b(cual es|como se llama|tiene) (su |la )?(pagina|perfil|facebook|instagram|tik ?tok|canal)\b|\b(cuando|a que hora|que dias) .{0,16}\b(live|en vivo|transmit\w+)\b", Dice("mis_redes"), None),
        t("cuantos_tienen", r"\bcuantos (carr\w+|autos|vehiculos) (tiene\w*|hay|le quedan|les quedan|son|en total)\b", Dice("cuantos_tengo"), None),
        t("seguro", r"\b(con|tiene|incluye|sacar\w*|cuanto cuesta el) seguro\b( contra| todo| del carro| vehicular)?|\basegurad[oa]\b|\bsoat\b", Pregunta("Pregunta por el seguro del carro"), None),
        t("requisito_edad", r"\b(no tengo|sin|sacando la|todavia no saco) (la )?licencia\b|\bsoy menor\b|\btengo 1[4-7] anos\b", Pregunta("Pregunta si puede comprar sin licencia o siendo menor"), None),
        t("sin_compromiso", r"\b(y |que pasa )?(si|cuando) (al |despues de |cuando )?(ver(lo|la)|verl[oa]|lo (veo|vea)|la (veo|vea)|llego|voy|vaya)?.{0,12}\bno (me )?(gusta|gustara|convence|convenciera|parece|agrada)\b|\bsi no me (gusta|gustara|convence|convenciera|agrada)\b|\b(hay|es con|tengo|tiene) (algun |alguna )?(compromiso|obligacion)\b|\b(es|seria) sin compromiso\b", Dice("sin_compromiso"), None),
        t("confiable", r"\bque no (me |nos )?(deje|dejen|falle|fallen|de|den|moleste|molesten|se dane|se danen|salga|salgan)\b.{0,24}\b(botad\w*|problemas?|lata|molestias?|tirad\w*|mal[oa]s?|rato)\b|\bque no (me )?(falle|fallen|se dane|se danen)\b", Dice("mala_fama"), None),
        t("procedencia", r"\b(es |son |sera |no es |no sera )?(robad[oa]s?|choread[oa]s?|hurtad[oa]s?|clonad[oa]s?|remarcad[oa]s?)\b|\b(denuncias?|reporte) (de|por) robo\b|\bque no sea robad[oa]\b", Pregunta("Pregunta si el carro es robado"), None),
        t("gravamen", r"\b(embargad[oa]s?|embargos|(tiene|con|algun|por) embargo|prendad[oa]s?|prenda|gravamen\w*|hipotecad[oa]s?|reserva de dominio|prohibicion de enajenar)\b", Pregunta("Pregunta si tiene embargo, prenda o gravamen"), None),
        t("siniestro", r"\b(aseguradora|perdida total|siniestrad[oa]s?|de remate|rematad[oa]s?|volcad[oa]s?|reconstruid[oa]s?)\b", Pregunta("Pregunta si es de aseguradora o tuvo pérdida total"), None),
        t("antiguedad", r"\b(hace cuanto|cuanto tiempo|desde cuando|cuantos anos) .{0,16}\b(estan (ahi|en|aqui|vendiendo|trabajando)|tienen (el|con el) (patio|negocio|local)|venden|llevan)\b", Pregunta("Pregunta cuánto tiempo tiene el negocio"), None),
        t("taller", r"\b(arregl\w+|repar\w+|enderez\w+|pint(an|a)|dan mantenimiento|hacen mantenimiento|cambian (aceite|llantas|frenos)|venden repuestos)\b.{0,14}\b(carr\w+|autos?|vehiculos?|motos?|ahi|ustedes)\b|\b(es|son|tienen|hay) (un |una )?(taller|mecanica)\b|\bventa de repuestos\b", Dice("solo_compra_venta"), None),
        t("solo_mira", r"\b(solo|solamente|nada mas|nomas|apenas) (estoy |estaba |ando |vengo a |entre a )?(viendo|mirando|ver|mirar|curioseando|viendolo)\b.{0,24}$|\b(estoy|ando) (viendo|mirando) (el |su |tu |la )?(live|en vivo|transmision|directo) (nomas|gracias|no mas)\b", Dice("solo_mira"), None),
        t("felicita", r"\b(buen|excelente|bonito|chevere|muy buen[oa]?) (live|en vivo|transmision|servicio|video)s?\b|\b(siga|sigan) asi\b|\b(felicitaciones|felicidades|exitos) (por|en|con)\b", Dice("gracias_por_verme"), None),
    ]
    .into_iter()
    .collect()
});

/// De qué tema es por sus palabras, si es de estos. «Ya le hice la transferencia» no pregunta si la reciben.
fn por_sus_palabras(t: &str) -> Option<&'static Tema> {
    let n = normalizar(t);
    let ya_pago = orbita_intenciones::tratos::que_paga(t) == Some(orbita_intenciones::tratos::Paga::YaPago);
    // «Mi mecánico dice que tiene una fuga»: ya lo revisó. Eso se conversa en el precio, no se le ofrece que lo revise.
    let ya_lo_reviso = orbita_intenciones::vendedor::le_hallo_algo(t);
    TEMAS.iter().find(|x| x.son.is_match(&n)).filter(|x| !(ya_pago && x.nombre == "transferencia") && !(ya_lo_reviso && x.nombre == "mecanico"))
}

/// Lo que las palabras no dicen, lo dice la red, si está segura.
fn segun_la_red(t: &str) -> Option<&'static Tema> {
    TEMAS.iter().find(|x| lectura::dice(&[t], x.nombre))
}

fn tema(t: &str) -> Option<&'static Tema> {
    por_sus_palabras(t).or_else(|| segun_la_red(t))
}

/// Lo que esos temas rozan. Si además pide otra cosa, eso se contesta también.
fn roza(i: Intencion) -> bool {
    use Intencion::{Contado, Dato, Dia, Disponible, Estado, Garantia, Humano, Interes, Papeles, Prueba, Queja, Tecnico, Tipo, Ubicacion, Visita};
    i.es_social() || matches!(i, Contado | Dato | Dia | Disponible | Estado | Garantia | Humano | Interes | Papeles | Prueba | Queja | Tecnico | Tipo | Ubicacion | Visita)
}

/// Por sus palabras va antes que lo demás; la red, solo cuando nada más lo entendió: así no se lleva lo que ya tenía su respuesta.
pub(crate) fn contestar(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    con(por_sus_palabras, s, textos, pide)
}

pub(crate) fn segun_la_leccion(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    con(segun_la_red, s, textos, pide)
}

fn con(tema: fn(&str) -> Option<&'static Tema>, s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    let (cual, t) = textos.iter().enumerate().rev().find_map(|(i, t)| Some((i, tema(t)?)))?;
    let texto = textos[cual];
    // «Buen live jefe» … «siga así»: ya se le agradeció. Preguntarle «¿qué carrito busca?» no viene al caso.
    if matches!(t.nombre, "felicita" | "solo_mira") && textos.len() == 1 && !texto.contains('?') && let Hace::Dice(clave) = t.hace && frase(clave, s, &[("{trato}", promesas::trato(s.historia).0)]).is_some_and(|x| ya_escrita(&x.0, s)) {
        return Some(Contestacion { calma: true, ..crate::flujos::omitir("Agradece o comenta, y ya se le contestó") });
    }
    // Uno largo que pide varias cosas tiene su propio camino.
    if texto.split_whitespace().count() > 25 || !orbita_intenciones::detectar(texto).into_iter().all(roza) || pide.contains(&Intencion::Cambio) || pide.contains(&Intencion::Vende) {
        return None;
    }
    // «Voy el 27 con mi mecánico»: pone el día, y eso va primero.
    if t.nombre != "no_estaba" && t.nombre != "redes" && t.nombre != "se_lo_lleva_hoy" && !orbita_intenciones::cuando::dias_que_nombra(&normalizar(texto), 0).is_empty() {
        return None;
    }
    let c = de_ese(s, texto, t)?;
    // Escribió además otra cosa: las dos, cada una en su mensaje.
    let demas: Vec<Linea> = s.historia.iter().filter(|l| l.propio || l.texto.as_deref() != Some(texto)).cloned().collect();
    let otros: Vec<&str> = textos.iter().enumerate().filter(|(i, _)| *i != cual).map(|x| *x.1).collect();
    if orbita_intenciones::detectar_juntos(&otros).iter().any(|i| !i.es_social()) && demas.first().is_some_and(|l| !l.propio) {
        let mas = responder(&Situacion { historia: &demas, primero: false, ..*s });
        if mas.omitida.is_none() && mas.ayuda.is_none() {
            return Some(Contestacion {
                texto: saludando(s, textos, &format!("{}\n\n{}", c.texto, mas.texto.replace("{saludo}{presentacion}. ", ""))),
                aviso: c.aviso.or(mas.aviso.clone()),
                pregunta: c.pregunta.or(mas.pregunta.clone()),
                citas: vec![],
                ..mas
            });
        }
    }
    Some(Contestacion { texto: saludando(s, textos, &c.texto), ..c })
}

fn de_ese(s: &Situacion, texto: &str, t: &Tema) -> Option<Contestacion> {
    let (trato, _) = promesas::trato(s.historia);
    let suyo = match directo::de_cuales(s, &[texto])[..] { [v] => Some(v), _ => None };
    let base = Contestacion { etapa: Some("interesado"), aviso: t.aviso.map(str::to_owned), ..Default::default() };
    let n = todas(s.vehiculos).len().to_string();
    let di = |clave: &str| frase(clave, s, &[("{trato}", trato), ("{n}", &n)]).filter(|x| !ya_escrita(&x.0, s));
    // Lo que el dueño ya contó sobre eso, aunque se lo hayan preguntado con otras palabras.
    let sabido = || {
        let del_tema = |p: &str| tema(p).is_some_and(|x| x.nombre == t.nombre) || (t.nombre == "que_llevo" && orbita_intenciones::vendedor::pide_requisitos(p));
        s.saberes.iter().find(|x| (x.vehiculo.is_none() || x.vehiculo == suyo.map(|v| v.id)) && del_tema(&x.pregunta)).map(|x| x.respuesta.trim_end_matches('.').to_owned())
    };
    let confirma = |aviso: &str| {
        let (dicho, gancho) = di("dato_confirmo").or_else(|| di("eso_tambien"))?;
        Some(Contestacion { texto: dicho, gancho, pregunta: Some((None, texto.to_owned())), aviso: Some(aviso.to_owned()), ..base.clone() })
    };
    match t.hace {
        Hace::Pregunta(aviso) => match sabido() {
            Some(r) => Some(Contestacion { texto: r, aviso: None, ..base }),
            None => confirma(aviso),
        },
        // Sin una cuenta puesta no se sabe si acepta.
        Hace::Dice("acepta_transferencia") if crate::tratos::cuenta(s.frases).is_none() => sabido().map(|r| Contestacion { texto: r, ..base.clone() }).or_else(|| confirma("Pregunta si puede pagar por transferencia")),
        Hace::Dice("mis_redes") if frase("mis_redes", s, &[]).is_none() => sabido().map(|r| Contestacion { texto: r, ..base.clone() }).or_else(|| confirma("Pregunta por tus redes o por el próximo live")),
        // Quien viene de otra ciudad pregunta por el terminal y el bus: eso tiene su camino (`viaje.rs`).
        Hace::Dice("en_metro") if crate::viaje::vive_lejos(s) => None,
        // Sin saber en qué parada se baja, la dirección con su mapa.
        Hace::Dice("en_metro") if frase("en_metro", s, &[]).is_none() => frase("direccion", s, &[]).map(|(texto, gancho)| Contestacion { texto, gancho, ..base }),
        // Habla de uno que sigue ahí: que lo aparte. De uno que ya no está no se dice que sigue.
        Hace::Dice("hay_interesados") if suyo.is_none_or(|v| v.estado != "disponible") => None,
        Hace::Dice("otro_igual") => {
            let (texto, gancho) = di("otro_igual")?;
            Some(Contestacion { texto, gancho, calma: true, pedido: pedidos::que_busca(s, &[texto_del_que_queria(s).as_str()]), ..base })
        }
        Hace::Dice("cuantos_tengo") => {
            let (texto, gancho) = di("cuantos_tengo")?;
            Some(Contestacion { texto, gancho, adjunto: s.visto.is_none().then_some(Adjunto::Todas), ..base })
        }
        Hace::Dice(clave) => di(clave).map(|(texto, gancho)| Contestacion { texto, gancho, ..base }),
    }
}

/// Lo último que nombró, para anotar qué busca: «el Sail» … «¿no le queda otro igual?».
fn texto_del_que_queria(s: &Situacion) -> String {
    s.historia
        .iter()
        .filter(|l| !l.propio)
        .take(20)
        .filter_map(|l| l.texto.as_deref())
        .find(|t| orbita_intenciones::modelos::modelo(t).is_some())
        .map(limpiar)
        .unwrap_or_default()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn reconoce_lo_que_casi_nadie_pregunta() {
        for (t, es) in [
            ("y hay parqueadero?", "parqueadero"), ("dónde me puedo estacionar cuando vaya", "parqueadero"), ("en que parada del metro me bajo", "metro"), ("y con transferencia?", "transferencia"),
            ("me pasa el numero del dueño", "con_el_dueno"), ("que tengo que llevar", "que_llevo"), ("si voy hoy me lo puedo llevar hoy mismo?", "se_lo_lleva_hoy"), ("soy comerciante, si le compro 3 carros cuanto me hace", "varios_carros"),
            ("que lastima, tiene otro igual", "otro_igual"), ("es que me han dicho que esos dañan mucho", "mala_fama"), ("el golf 32 mil km? eso no puede ser", "duda_km"), ("ayer fui a ver el golf y no estaba el encargado", "no_estaba"),
            ("necesito un carro para 7 personas", "cupo"), ("cuanto demora el traspaso", "demora_tramite"), ("ok, y si no me gusta al verlo?", "sin_compromiso"), ("y si voy y no me gusta?", "sin_compromiso"), ("arreglan carros ahi?", "taller"), ("quiero uno que no me deje botado", "confiable"), ("y hace cuanto estan ahi", "antiguedad"), ("solo estoy viendo el live gracias", "solo_mira"), ("dan factura?", "factura"), ("buen live jefe", "felicita"), ("puedo ir con mi mecánico", "mecanico"),
            ("hay más gente interesada en ese?", "hay_interesados"), ("cuántos carros tienen", "cuantos_tienen"), ("tiene página de facebook?", "redes"), ("viene con seguro?", "seguro"), ("no tengo licencia todavía, igual me lo vende?", "requisito_edad"),
            ("no será robado?", "procedencia"), ("ese no es choreado?", "procedencia"), ("está embargado o prendado?", "gravamen"), ("tiene algún gravamen?", "gravamen"), ("es de aseguradora?", "siniestro"), ("fue pérdida total?", "siniestro"),
        ] {
            assert_eq!(tema(t).map(|x| x.nombre), Some(es), "{t}");
        }
    }

    /// Lo de todos los días no cae aquí.
    #[test]
    fn no_se_lleva_lo_de_siempre() {
        for t in [
            "precio del corsa", "dónde están ubicados?", "dan crédito?", "me gusta el megane", "puedo ir el sábado?", "ya le hice la transferencia", "manda fotos", "cuánto debe de matrícula?", "tiene los papeles en regla?",
            "cuántos kilómetros tiene?", "vengo del live de tiktok", "es seguro comprar ahí?", "quiero separar el azul", "tengo un carro para dar en parte de pago", "qué más tiene?", "ya voy", "cuál me recomienda?", "está bueno?",
            "cuánto sería lo último?", "tiene otro?", "busco uno del 2010", "mi hermano también quiere ir", "sin embargo me gusta más el rojo", "tengo una denuncia que poner", "hola", "gracias",
        ] {
            assert_eq!(por_sus_palabras(t).map(|x| x.nombre), None, "{t}");
        }
    }
}
