//! El vehículo del cliente: el que quiere vender o dar en parte de pago. Cuánto vale lo dice una persona. Aquí se recibe lo que manda, se
//! le dice que ya se revisa y se avisa; y cuando el dueño ya lo está tratando, Órbita no adivina (examen con chats reales, 23-dic).

use std::sync::LazyLock;

use orbita_datos::flujos::Linea;
use orbita_intenciones::{Intencion, Regex, modelos, normalizar, patron};

use crate::flujos::{Adjunto, Contestacion, Situacion, dudar, frase, habla_del_suyo, omitir, saludando, ya_escrita};
use crate::{catalogo, hilo, promesas};

/// Se le pidió un dato de lo suyo.
static PEDIMOS: LazyLock<Regex> = LazyLock::new(|| {
    patron(
        r"\bplacas?\b|\bcuanto (tiene|marca|lleva) de (km|kilometraje|recorrido)\b|\bque (kilometraje|km|ano|motor) (tiene|es|marca|panita|amigo|mi)\b|\bque (kilometraje|ano|motor)[ ?]*$|\b(aun|todavia) (tiene|vende) (el|la|su|tu) (carr\w*|aut\w*|moto\w*|camionet\w*|vehiculo)\b|\ben cuanto (lo|la) (da|deja|vende|quiere|dejaria)\b|\bcuanto (pide|pides|quiere) por (el|la|su|tu)\b|^ ?(19|20)\d\d ?[?]+ ?$",
    )
});
/// Se está hablando de lo suyo: cuánto le dan, que lo traiga, si se lo compran.
static TRATAMOS: LazyLock<Regex> = LazyLock::new(|| {
    patron(
        r"\b(vender|traer|ver|veamos|valorar|revisar|recibir) (la|el|tu|su|las|esa|ese) (dos )?(moto\w*|carrito suyo|carro suyo)\b|\b(tu|su|sus) (moto\w*|carr\w*|auto|camioneta|vehiculo)\b|\b(te|le) (cogen|reciben|estan cogiendo)\b|\bpor parte de pago\b|\bhacer un cambio\b|\b(le|te) realizan la compra\b|\bgerencia\b|\bavaluo\b|\bcuanto le (pone|pones|ponemos)\b|\bhasta que me (respondan|confirmen|digan|avisen)\b|\bencimar\w*\b",
    )
});
/// «Me piden 500 encima», «la moto está 10 de 10»: sigue en lo de su vehículo.
static SIGUE: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(encima|encimo|encimar\w*|(la|de) diferencia|me (dan|darian|daria|cogen|reciben|ofrecen|pagan|piden)|(la|las|mi|mis|esa|esas|estas) motos?)\b"));
/// «Esa es la Suzuki que te digo»: enseña algo que ya había contado.
static LE_DIJE: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(es[ae]|est[ae]) (si )?(es|era) (la|el|mi) .{0,20}que (te|le) (digo|dije|conte|comente|mencione|hable)\b"));
/// «Mándeme unas fotos, el año, el kilometraje…», «también recibo su carro o moto»: lo dice Órbita sola, y no significa que una persona ya lo esté viendo.
fn pide_los_datos(t: &str) -> bool {
    t.contains("fotos, el ano") || t.contains("unas fotos y d") || t.contains("unas fotos y cuenta") || t.contains("unas fotos y cuente") || t.contains("ya lo reviso y te confirmo") || t.contains("ya la reviso y te confirmo") || t.contains("ya lo reviso y le confirmo") || t.contains("ya la reviso y le confirmo")
}
fn lo_dice_orbita(t: &str) -> bool {
    pide_los_datos(t) || ["carro o moto en parte de pago", "carros o motos en parte de pago", "con tu carro o moto", "con su carro o moto", "fotos y el ano del"].iter().any(|x| t.contains(x))
}

/// «¿Cuánto me dan?», «¿cuánto pagan?».
pub(crate) fn pregunta_cuanto(textos: &[&str]) -> bool {
    static CUANTO: LazyLock<Regex> = LazyLock::new(|| patron(r"\bcuanto (usted |ustedes |ud )?(me |nos |la |lo |me la |me lo )?(dan?|darian?|valoran?|valorarian?|reconocen?|reconocerian?|ofrecen?|pagan?|pagarian?|cog[ei]n?|coger[ii]an?|reciben?|recibirian?)\b"));
    textos.iter().any(|t| CUANTO.is_match(&normalizar(t)))
}

/// Lo que falta saber del suyo para valorarlo. Lo que ya contó no se le vuelve a pedir (dueño, 25-dic).
fn falta(s: &Situacion) -> Vec<&'static str> {
    static ANIO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(19[6-9]\d|20[0-3]\d)\b|\bdel (ano|\d{2})\b"));
    static KM: LazyLock<Regex> = LazyLock::new(|| patron(r"\d[\d.,]* ?(mil )?(km|kms|kilometros?)\b|\b(km|kilometraje|recorrido|recorridos)\b.{0,14}\d"));
    static CUANTO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(pido|pidiendo|espero|quiero|quisiera|dejo|vendo|doy|dejaria|venderia|valor|precio)\b.{0,16}\b\d{1,2}[.,]?\d{3}\b|\$ ?\d{1,2}[.,]?\d{3}\b|\b\d[\d.,]* (dolares|negociables?)\b|\b(esta|estaria|cuesta|vale|sale|lo valoro|la valoro|tasad[oa]|avaluad[oa]) (en |a |por |unos |como )*(1?\d[.,]?[1-9]\d{2}|1?\d[.,]?\d00)\b"));
    static SECTOR: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(sector|vivo (en|por)|estoy (en|por) (el|la|los|las|quito|calderon)|soy de|en el (norte|sur|valle)|al (norte|sur) de|por el (norte|sur))\b"));
    let suyas: Vec<&str> = s.historia.iter().filter(|l| !l.propio).take(40).filter_map(|l| l.texto.as_deref()).collect();
    // Desde que habló del suyo: lo de antes era de uno nuestro.
    let desde = suyas.iter().rposition(|t| orbita_intenciones::tiene_uno(t) || crate::flujos::es_suyo(&normalizar(t)) || orbita_intenciones::detectar(t).iter().any(|i| matches!(i, Intencion::Vende | Intencion::Cambio)));
    let suyas = &suyas[..desde.map_or(suyas.len(), |n| n + 1)];
    let dijo = |f: &dyn Fn(&str) -> bool| suyas.iter().any(|t| f(t));
    [
        ("la marca y el modelo", dijo(&|t| t.contains(orbita_intenciones::EL_SUYO) || (modelos::modelo(t).is_some() && !(orbita_intenciones::vende_antes(&normalizar(t)) && !catalogo::que_le_interesa(&[t], None, s.vehiculos).is_empty())) || nombra_marca(&normalizar(t)))),
        ("el año", dijo(&|t| ANIO.is_match(&normalizar(t)))),
        ("el kilometraje", dijo(&|t| KM.is_match(&normalizar(t)))),
        (CUANTO_ESPERA, dijo(&|t| CUANTO.is_match(&normalizar(t)))),
        ("en qué sector estás", dijo(&|t| SECTOR.is_match(&normalizar(t)) || orbita_intenciones::lugares::donde_vive(t, None).is_some())),
    ]
    .into_iter()
    .filter(|x| !x.1)
    .map(|x| x.0)
    .collect()
}
/// Las motos que más se venden aquí, como se escriben de verdad: no todas están entre los modelos.
fn nombra_marca(t: &str) -> bool {
    static MARCA: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(bajaj|bajaja|zon[gs]?s?h?e?n?|zongshen|zonsen|zonse|sonsen|haojue|haojin|shineray|chineray|daytona|yamaha|honda|suzuki|kawasaki|ktm|tvs|hero|pulsar|gixxer|apache|dominar|benelli|keeway|loncin|lifan|dukare|axxo|igm|ranger|tundra|sukida|traxx|thunder|qmc|vespa|italika|motor uno|motor1|kymco|cfmoto|royal enfield|harley|ducati|bmw)\b")
    });
    MARCA.is_match(t)
}
/// Ya mandó fotos del suyo.
fn mando_fotos(s: &Situacion) -> bool {
    s.historia.iter().take(60).any(|l| !l.propio && matches!(l.tipo.as_str(), "imagen" | "video"))
}
/// Lo que falta, como se le pide: «Cuéntame el kilometraje y mándame unas fotos».
fn como_pedirlo(s: &Situacion, f: &[&'static str]) -> String {
    let fotos = !mando_fotos(s);
    match (f.is_empty(), fotos) {
        (true, false) => String::new(),
        (true, true) => "Mándame unas fotos".into(),
        (false, true) => format!("Mándame unas fotos y cuéntame {}", en_lista(f)),
        (false, false) => format!("Cuéntame {}", en_lista(f)),
    }
}
/// Cuánto ha recorrido por año, para que el dueño vea si es poco o mucho. Sale de lo que dijo el cliente.
fn por_ano(s: &Situacion) -> Option<(i64, i64, i64)> {
    static ANIO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(19[7-9]\d|20[0-3]\d)\b"));
    static KM: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(\d{1,3}(?:[.,]\d{3})|\d{4,6})(?: ?(?:km|kms|kilometros?))?\b"));
    let suyas: Vec<String> = s.historia.iter().filter(|l| !l.propio).take(20).filter_map(|l| l.texto.as_deref()).map(normalizar).collect();
    let anio: i64 = suyas.iter().find_map(|t| ANIO.captures(t)?.get(1)?.as_str().parse().ok())?;
    // «Tiene 140 mil km y quiero 7500»: los kilómetros son los que lo dicen; lo que pide no son kilómetros (tanda U, 26-dic).
    static DICE_KM: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(\d{1,3}) mil ?(?:km|kms|kilometros?|de recorrido)\b|\b(\d{1,3}(?:[.,]\d{3})|\d{4,6}) ?(?:km|kms|kilometros?|de recorrido)\b"));
    static PIDE: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:quiero|pido|pidiendo|espero|esperaba|vendo en|vendo por|doy en|dejo en|doy por|dejo por|valor|precio|unos|por|en) ?\$? ?(?:de |es |a |los |unos )?\d[\d.,]*(?: dolares)?|\$ ?\d[\d.,]*"));
    let dicho = suyas.iter().find_map(|t| {
        let m = DICE_KM.captures(t)?;
        m.get(1).and_then(|x| x.as_str().parse::<i64>().ok()).map(|n| n * 1000).or_else(|| m.get(2)?.as_str().replace(['.', ','], "").parse().ok())
    });
    let suyas: Vec<String> = suyas.iter().map(|t| PIDE.replace_all(t, " ").into_owned()).collect();
    let km: i64 = if let Some(n) = dicho { n } else { suyas.iter().find_map(|t| KM.captures_iter(t).filter_map(|c| c.get(1)?.as_str().replace(['.', ','], "").parse::<i64>().ok()).find(|n| *n != anio && (3_000..900_000).contains(n) && !(1950..=2040).contains(n)))? };
    let hoy = 1970 + s.ajustes.local(s.ahora).0 * 400 / 146_097;
    Some((km, anio, km / (hoy - anio).max(1)))
}
const CUANTO_ESPERA: &str = "cuánto esperas por él";

/// «la marca y el modelo, el año y el kilometraje».
fn en_lista(v: &[&str]) -> String {
    match v {
        [] => String::new(),
        [x] => (*x).to_owned(),
        [antes @ .., x] => format!("{} y {x}", antes.join(", ")),
    }
}

/// Lo que falta saber del suyo, como se le pide.
pub(crate) fn lo_que_falta(s: &Situacion) -> String {
    let v = como_pedirlo(s, &falta(s));
    if v.is_empty() { "Tráelo y lo vemos juntos".into() } else { v }
}

/// Quiere vender el suyo: se le pide solo lo que falta y se le invita a traerlo.
pub(crate) fn lo_quiere_vender(s: &Situacion) -> Option<(String, Option<String>)> {
    let f = falta(s);
    let trato = ("{trato}", promesas::trato(s.historia).0);
    if f.is_empty() { frase("datos_del_suyo", s, &[trato]) } else { frase("vende_el_suyo", s, &[trato, ("{datos}", &en_lista(&f))]) }.filter(|x| !ya_escrita(&x.0, s))
}

/// «¿Le llevo los papeles?», «¿y cuándo me pagan?», de quien vende el suyo: los papeles se piden cuando ya está vendido, y el pago es en ese momento (dueño, 25-dic).
pub(crate) fn como_se_vende(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    static PAGO: LazyLock<Regex> = LazyLock::new(|| {
        patron(
            r"\b(cuando|al momento|enseguida|de una|en que momento|como|a los cuantos dias|que tiempo|cuanto tiempo|cuanto se demoran?)\b.{0,24}\b((me|nos|se me) (pagan?|cancelan?|depositan?|dan (la plata|el dinero)|entregan? (la plata|el dinero))|(en )?(pagarme|pagar|darme (la plata|el dinero)))\b|\b(me|nos) (pagan?|cancelan?|dan (la plata|el dinero)) (al momento|enseguida|de contado|en efectivo|ese rato|ahi mismo|de una)\b",
        )
    });
    static PAPELES: LazyLock<Regex> = LazyLock::new(|| {
        patron(
            r"\b(llev\w+|traig\w+|mand\w+|envi\w+|necesit\w+|pid[eo]\w*|hacen? falta|entreg\w+|le doy|te doy|le dejo|te dejo|que)\b.{0,24}\b(papel(es)?|documentos?|documentacion|matricula|copias?|titulo)\b|\b(papeles|documentos|matricula)\b.{0,24}\b(llevo|llevar|traigo|mando|enviar|mandar|necesitan?|piden|hacen? falta|entrego|le doy|te doy)\b",
        )
    });
    let vende = |t: &str| orbita_intenciones::detectar(t).contains(&Intencion::Vende);
    let de_eso = textos.iter().any(|t| vende(t)) || s.historia.iter().filter(|l| !l.propio).take(20).filter_map(|l| l.texto.as_deref()).any(vende) || s.historia.iter().filter(|l| l.propio).take(12).filter_map(|l| l.texto.as_deref()).any(|t| normalizar(t).contains("ayudo a vender"));
    if !de_eso || !s.tratos.is_empty() || !catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty() {
        return None;
    }
    let junto = normalizar(&textos.join(" "));
    let trato = [("{trato}", promesas::trato(s.historia).0)];
    let mut p: Vec<String> = vec![];
    if PAPELES.is_match(&junto) && !junto.contains("cuanto debe") {
        p.extend(frase("papeles_del_suyo", s, &trato).map(|x| x.0));
    }
    if PAGO.is_match(&junto) {
        p.extend(frase("pago_del_suyo", s, &trato).map(|x| x.0));
    }
    p.retain(|t| !ya_escrita(t, s));
    if p.is_empty() {
        return None;
    }
    // Y el paso que sigue: que lo traiga.
    if s.cita.is_none() {
        p.extend(frase("traelo_y_lo_valoramos", s, &trato).map(|x| x.0).filter(|t| !ya_escrita(t, s)));
    }
    Some(Contestacion { texto: saludando(s, textos, &p.join("\n\n")), etapa: Some("negociando"), aviso: Some("Quiere vender el suyo y pregunta por los papeles o el pago".into()), ..Default::default() })
}

/// Cuánto vale lo suyo se dice viéndolo en el patio. Se le invita a traerlo, una vez, y el dueño se entera; después, le contesta él.
pub(crate) fn tasar(s: &Situacion, motivo: &str) -> Contestacion {
    let (trato, _) = promesas::trato(s.historia);
    // Ya se le dijo en cuánto: el mismo número, sin rodeos, y la salida de venderla él. Así recuperó el dueño a uno que se había enfriado: «solo por mil; mejor véndala y viene con
    // dinero en mano para hacer negocio» (24-dic).
    if let Some(valor) = lo_que_se_le_da(s)
        && let Some((texto, gancho)) = frase("te_lo_recibo_en", s, &[("{trato}", trato), ("{valor}", &catalogo::miles(valor))]).filter(|x| !ya_escrita(&x.0, s) && !ya_escrita(&en_femenino(&x.0), s))
    {
        let suyo = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible");
        let cuentas = suyo.and_then(|v| Some((v, v.precio.filter(|p| *p > valor)?))).and_then(|(v, p)| {
            let n = catalogo::sin_confundir(v, s.vehiculos);
            let mut l = n.chars();
            let n: String = l.next().map(|c| c.to_uppercase().chain(l).collect()).unwrap_or_default();
            frase("te_quedaria", s, &[("{el_vehiculo}", &n), ("{precio}", &catalogo::miles(p)), ("{valor}", &catalogo::miles(valor)), ("{queda}", &catalogo::miles(p - valor))])
        });
        let texto = cuentas.map(|x| x.0).filter(|t| !ya_escrita(t, s)).map_or(texto.clone(), |c| format!("{texto}\n\n{c}"));
        return Contestacion { texto, gancho, etapa: Some("negociando"), aviso: Some("Vuelve a preguntar cuánto le das por lo suyo: le repetí lo que le dijiste".into()), ..Default::default() };
    }
    // A quien vive lejos no se le hace viajar sin saber cuánto: eso se lo dice el dueño antes.
    let lejos = s.historia.iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).any(|t| {
        let n = normalizar(t);
        n.contains("viaj") || n.contains("horas de") || orbita_intenciones::detectar(t).contains(&Intencion::Viaje)
    });
    if lejos || lo_ve_una_persona(s) {
        // Se le dice que se está viendo: callar no (dueño, 25-dic).
        return match frase("veo_cuanto_cotizan", s, &[("{trato}", trato)]).filter(|x| !ya_escrita(&x.0, s)) {
            Some((texto, gancho)) => Contestacion { texto, gancho, ayuda: Some(motivo.into()), etapa: Some("negociando"), ..Default::default() },
            None => dudar(motivo),
        };
    }
    // Dicho de su moto va en femenino: es la misma frase.
    // Todavía no ha dicho cuánto espera: se le pregunta, y que lo traiga.
    let clave = if falta(s).contains(&CUANTO_ESPERA) { "cuanto_esperas" } else { "tasarlo_aqui" };
    match frase(clave, s, &[("{trato}", trato)]).filter(|x| !ya_escrita(&x.0, s) && !ya_escrita(&en_femenino(&x.0), s)) {
        Some((texto, gancho)) => Contestacion { texto, gancho, etapa: Some("negociando"), aviso: Some("Quiere saber cuánto le das por lo suyo en parte de pago".into()), ..Default::default() },
        None => dudar(motivo),
    }
}

/// En cuánto se le dijo que se le recibe lo suyo: «le podemos dar entre $900 y $1.100», «solo por mil, pana». El menor, para no prometer de más. Lo dijo una persona: Órbita
/// no lo pone.
pub(crate) fn lo_que_se_le_da(s: &Situacion) -> Option<i64> {
    // «¿En cuánto usted me la recibe?» … «solo por mil».
    let a_eso = || {
        let l = &s.historia[hilo::de_ahora(s.historia).len()..];
        l.iter().enumerate().filter(|(_, x)| x.propio).take(40).find_map(|(i, x)| {
            let t = normalizar(x.texto.as_deref()?);
            let le_preguntaba = l[i + 1..].iter().skip_while(|y| y.propio).take_while(|y| !y.propio).filter_map(|y| y.texto.as_deref()).any(|y| pregunta_cuanto(&[y]));
            // «Solo por mil», «mil quinientos»: dicho en palabras.
            static MIL: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(un )?mil( (?P<y>\d{3}))?\b"));
            let t = if t.contains(char::is_numeric) && !MIL.is_match(&t) { t } else { MIL.replace(&t, |c: &orbita_intenciones::Captures| (1000 + c.name("y").and_then(|y| y.as_str().parse::<i64>().ok()).unwrap_or(0)).to_string()).into_owned() };
            let dice = t.split_whitespace().count() <= 8 && ["solo por", "solo en", "maximo", "hasta", "en unos", "por unos", "le doy", "te doy"].iter().any(|k| t.contains(k));
            crate::negociar::monto(&t).filter(|_| le_preguntaba && dice)
        })
    };
    static DA: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(?:le|te) (?:podemos |puedo |podria |podriamos |podriamos |estamos )?(?:l[oa] )?(?:dar|damos|dando|doy|daria|dariamos|reconozco|reconocemos|reconocer|cojo|cogemos|recibo|recibimos|recibir)\b[^$?]{0,40}\$ ?([0-9][0-9.,]*)")
    });
    a_eso().or_else(|| s.historia.iter().filter(|l| l.propio).take(80).filter_map(|l| l.texto.as_deref()).filter_map(|t| DA.captures(&normalizar(t))?.get(1)?.as_str().replace(['.', ','], "").parse::<i64>().ok()).find(|n| (100..=60_000).contains(n)))
}

/// «El Captiva me gusta, ¿lo último?», «¿y a crédito? doy la moto y una parte»: en vez de preguntarle otra vez cuánto tiene, se le hacen las cuentas. Lo que vale, lo que
/// se le da por el suyo y cuánto le quedaría (un cliente real que se enfrió por lo contrario, 23-dic; dueño: «el cerebro debe evitar que ya no esté interesado»).
pub(crate) fn hacer_cuentas(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Cambio, Contado, Credito, Disponible, Interes, Negociable, Oferta, Precio, Tecnico};
    let pregunta_el_dinero = pide.iter().any(|i| matches!(i, Credito | Negociable)) || (pide.contains(&Precio) && pide.contains(&Cambio));
    if !pregunta_el_dinero || !pide.iter().all(|i| i.es_social() || matches!(i, Cambio | Contado | Credito | Disponible | Interes | Negociable | Oferta | Precio | Tecnico)) || !(pide.contains(&Cambio) || habla_del_suyo(s)) {
        return None;
    }
    let (trato, _) = promesas::trato(s.historia);
    let lejos = crate::viaje::vive_lejos(s);
    let suyo = match crate::directo::de_cuales(s, textos)[..] { [v] => Some(v), _ => None };
    let nombre = suyo.map(|v| catalogo::sin_confundir(v, s.vehiculos)).unwrap_or_default();
    let di = |clave: &str, mas: &[(&str, &str)]| {
        let datos: Vec<(&str, &str)> = [("{trato}", trato), ("{el_vehiculo}", nombre.as_str())].into_iter().chain(mas.iter().copied()).collect();
        frase(clave, s, &datos).map(|x| x.0).filter(|t| !ya_escrita(t, s))
    };
    let mut partes: Vec<String> = vec![];
    if pide.contains(&Credito) {
        partes.extend(di("credito_con_lo_suyo", &[]));
        // Con tarjeta se puede, si el dueño lo contó.
        partes.extend(s.saberes.iter().find(|x| x.vehiculo.is_none() && orbita_intenciones::vendedor::difiere(&x.pregunta)).map(|x| x.respuesta.trim_end_matches('.').to_owned()).filter(|t| !ya_escrita(t, s)));
    }
    let cuentas = suyo.and_then(|v| v.precio).zip(lo_que_se_le_da(s)).filter(|(p, v)| p > v).and_then(|(precio, valor)| {
        let m = catalogo::miles;
        di("te_quedaria", &[("{precio}", &m(precio)), ("{valor}", &m(valor)), ("{queda}", &m(precio - valor))])
    });
    // Todavía no lo ha visto: van sus fotos, que ya dicen cuánto cuesta. Si ya lo vio y no hay con qué sacar la cuenta, su precio.
    let ensena = suyo.filter(|v| v.estado == "disponible" && !crate::flujos::ya_lo_vio(s, v) && (v.tarjeta.is_some() || !v.fotos.is_empty()));
    if ensena.is_none() && cuentas.is_none() && pide.iter().any(|i| matches!(i, Precio | Negociable)) {
        partes.extend(suyo.map(|v| format!("{} negociable", crate::flujos::en_una_linea(v))));
    }
    let con_mayuscula = |t: String| { let mut l = t.chars(); l.next().map(|c| c.to_uppercase().chain(l).collect::<String>()).unwrap_or_default() };
    partes.extend(cuentas.map(con_mayuscula).or_else(|| di(if lejos { "manda_lo_tuyo" } else { "trae_lo_tuyo" }, &[])));
    // El paso que sigue: con quien vive lejos se cierra por aquí; el de la ciudad, que venga.
    if suyo.is_some() {
        partes.extend(di(if lejos { "lejos_ese" } else { "invita_uno" }, &[]));
    }
    if partes.is_empty() {
        return None;
    }
    let que = suyo.map(|v| format!(" {}", catalogo::hablado(v))).unwrap_or_default();
    if ensena.is_some() {
        partes.insert(0, "Ahí van los datos:".into());
    }
    Some(Contestacion {
        texto: saludando(s, textos, &partes.join("\n\n")),
        adjunto: ensena.map(|v| Adjunto::Vehiculo(v.id)),
        etapa: Some("negociando"),
        aviso: Some(format!("Quiere{que} dando el suyo en parte de pago{}", if pide.contains(&Credito) { ", y preguntó por crédito" } else { "" })),
        ..Default::default()
    })
}

/// «ABC123», «PBX-1234», «AB123C».
pub(crate) fn placa(textos: &[&str]) -> bool {
    static SUELTA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b([a-z]{3}-?\d{3,4}|[a-z]{2}-?\d{3}[a-z])\b"));
    static SEPARADA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b[A-Z]{3} (\d{3,4})\b"));
    // «RIO 2018» es un modelo y su año.
    let separada = |t: &str| SEPARADA.captures(t).and_then(|c| c[1].parse::<u32>().ok()).is_some_and(|n| !(1950..=2035).contains(&n));
    textos.iter().any(|t| modelos::modelo(t).is_none() && (SUELTA.is_match(&normalizar(t)) || separada(t)))
}

/// Cuántas placas distintas mandó.
fn placas(textos: &[&str]) -> usize {
    static UNA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b([a-z]{3}-?\d{3,4}|[a-z]{2}-?\d{3}[a-z])\b"));
    let v: std::collections::BTreeSet<String> = textos.iter().flat_map(|t| UNA.find_iter(&normalizar(t)).map(|m| m.as_str().replace('-', "")).collect::<Vec<_>>()).collect();
    v.len().max(1)
}

/// «Las fotos de su Peugeot», «trae tu Vitara»: el suyo, dicho con su nombre. Recibe el texto normalizado.
pub(crate) fn lo_nombra(t: &str) -> bool {
    let p: Vec<&str> = t.split(|c: char| !c.is_ascii_alphanumeric()).filter(|p| !p.is_empty()).collect();
    p.windows(2).any(|w| matches!(w[0], "su" | "tu") && modelos::modelo(w[1]).is_some())
}

fn mias(l: &[Linea]) -> impl Iterator<Item = String> {
    l.iter().filter(|l| l.propio && l.tipo == "texto").filter_map(|l| l.texto.as_deref()).map(normalizar)
}

/// Una persona del negocio ya está viendo lo de su vehículo.
pub(crate) fn lo_ve_una_persona(s: &Situacion) -> bool {
    let antes = &s.historia[hilo::de_ahora(s.historia).len()..];
    mias(&antes[..antes.len().min(16)]).any(|t| !lo_dice_orbita(&t) && (PEDIMOS.is_match(&t) || TRATAMOS.is_match(&t) || lo_nombra(&t)))
}

/// Se le acaban de pedir las fotos, el año y el kilometraje del suyo.
pub(crate) fn se_los_pedimos(s: &Situacion) -> bool {
    let antes = &s.historia[hilo::de_ahora(s.historia).len()..];
    // Quince fotos no son quince cosas dichas: lo que cuenta es lo escrito.
    let dichas: Vec<Linea> = antes.iter().take_while(|l| l.propio).filter(|l| l.tipo == "texto").take(8).cloned().collect();
    mias(&dichas).any(|t| pide_los_datos(&t))
}

/// Contesta a lo que se le preguntó de su vehículo, o sigue tratando con una persona cuánto vale.
pub(crate) fn trata(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Cambio, Catalogo, Cortesia, Descarte, Deuda, Dia, Disponible, Estado, Horario, Interes, No, Papeles, Precio, Si, Tecnico, Ubicacion, Vende, Visita};
    let antes = &s.historia[hilo::de_ahora(s.historia).len()..];
    // Vuelve a preguntar cuánto le dan, y ya se le había dicho: el mismo número y la salida. Antes se quedaba esperando a una persona (24-dic).
    if pregunta_cuanto(textos) && lo_que_se_le_da(s).is_some() {
        let c = tasar(s, "Vuelve a preguntar cuánto le das por lo suyo");
        if c.omitida.is_none() {
            return Some(c);
        }
    }
    let dichas: Vec<Linea> = antes.iter().take_while(|l| l.propio).filter(|l| l.tipo == "texto").take(8).cloned().collect();
    let ultimas: Vec<String> = mias(&dichas).collect();
    let pregunta = textos.iter().any(|t| t.contains('?'));
    let junto = normalizar(&textos.join(" "));
    // «Cuál se compró?» … «el Volkswagen»: lo cuenta, no lo está buscando.
    let cual_compro = ultimas.iter().any(|t| [" se compro", " te compraste", " compro al final", " se llevo"].iter().any(|x| t.contains(x)));
    if cual_compro && !pregunta && pide.iter().all(|i| i.es_social() || matches!(i, Disponible | Interes | Descarte)) {
        return Some(Contestacion { etapa: Some("descartado"), ..omitir("Contó cuál se compró") });
    }
    // «El Peugeot verde es el que vendo»: aunque en el patio haya otro de esa marca, habla del suyo.
    let es_el_suyo = pide.contains(&Vende) || textos.iter().any(|t| crate::flujos::es_suyo(&normalizar(t)));
    let nuestro = !es_el_suyo && !catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty();
    // «¿Puede revisar cuánto debe de matrícula?», cuando se trata del suyo: no se le da la deuda de uno nuestro (un cliente real, 23-dic).
    static ADEUDA: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(adeud\w+|cuanto (se )?deb[eo]n?|cuanto (esta|hay|falta|seria|toca) (de |por |que )?pagar|(la|que|cual|cuanta) deudas?|valor(es)? (pendientes?|de la matricula)|(revis|averigu|consult|verific)\w+ .{0,24}(matricula|placa))\b")
    });
    // Nombrar su matrícula mientras negocia no es preguntar cuánto debe (examen con chats reales).
    if !nuestro && ADEUDA.is_match(&junto) && !pide.iter().any(|i| matches!(i, Catalogo | Visita | Dia)) && (es_el_suyo || lo_ve_una_persona(s)) {
        let (trato, _) = promesas::trato(s.historia);
        const REVISA: &str = "Quiere saber cuánto debe de matrícula el suyo: con la placa lo ves en AutoPublicador";
        return Some(match frase("deuda_del_suyo", s, &[("{trato}", trato)]).filter(|x| !ya_escrita(&x.0, s)) {
            Some((texto, gancho)) => Contestacion { texto, gancho, etapa: Some("negociando"), aviso: Some(REVISA.into()), ..Default::default() },
            None => dudar(REVISA),
        });
    }
    let trae_placa = placa(textos) && !nuestro;
    if LE_DIJE.is_match(&junto) && !pregunta {
        return Some(dudar("Te muestra lo que ya te había contado: míralo tú"));
    }
    // Se le acaban de pedir las fotos, el año y el kilometraje: «es una Bajaj 2020» es la suya, no una que busca.
    let se_los_pedimos = ultimas.iter().any(|t| pide_los_datos(t));
    let solo_datos = pide.iter().all(|i| i.es_social() || matches!(i, Cambio | Vende | Deuda | Estado | Papeles | Tecnico | Precio) || (se_los_pedimos && matches!(i, Disponible | Interes | Intencion::Dato | Intencion::Tipo | Intencion::Presupuesto)));
    // Un «sí» contesta solo a lo último que se le preguntó; «bueno, gracias» no trae ningún dato.
    let con_cifras = textos.iter().any(|t| t.chars().any(|c| c.is_ascii_digit())) && (se_los_pedimos || ultimas.iter().any(|t| PEDIMOS.is_match(t)));
    // «Sí todavía», «si aún»: contesta que lo tiene. No pregunta si el nuestro está disponible (caso 20 del dueño, 25-dic).
    static SI_AUN: LazyLock<Regex> = LazyLock::new(|| patron(r"^ ?(si+|claro|aja)( si)?( amig\w+| senor)?,? ?(todavia|aun|lo tengo|la tengo|esta|sigo|ahi)( lo tengo| la tengo)?[ .!]*$"));
    let dice_que_si = (pide.contains(&Si) || pide.contains(&No) || SI_AUN.is_match(&junto)) && !pide.contains(&Cortesia) && ultimas.first().is_some_and(|t| PEDIMOS.is_match(t));
    // «¿Compran carros?» … «es un Ford Taurus del 92, pero tiene bastante deuda»: cuenta cómo es el suyo.
    // Lo contó antes: en su primer mensaje («tengo una moto y 1.500, ¿para qué me alcanza?») todavía no se le ha pedido nada (sexta tanda del simulacro, 24-dic).
    let ya_hablaban = habla_del_suyo(&Situacion { historia: antes, ..*s });
    // «Pido 6.500», del suyo.
    static PIDE: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(pido|estoy pidiendo|quiero|lo (dejo|vendo|doy) (en|a|por)|la (dejo|vendo|doy) (en|a|por))\b.{0,14}\d{3,}"));
    let pone_precio = !pregunta && ya_hablaban && textos.iter().any(|t| PIDE.is_match(&normalizar(t)) && modelos::modelo(t).is_none());
    let lo_describe = !pregunta && ya_hablaban && textos.iter().any(|t| modelos::modelo(t).is_some() || t.chars().any(|c| c.is_ascii_digit())) && ["es un ", "es una ", "tengo un ", "tengo una ", "seria un "].iter().any(|x| format!(" {junto} ").contains(x));
    // «¿Qué moto tienes?» … «Es del año»: es la suya y es nueva; no pregunta por una nuestra.
    let del_ano = !pregunta && habla_del_suyo(s) && [" es del ano ", " es nueva ", " es nuevo ", " esta nueva ", " esta nuevo ", " es de este ano "].iter().any(|x| format!(" {junto} ").contains(x));
    // «¿Qué moto tienes?», y dos mensajes después «Zonsen 250»: contesta a eso.
    let que_tiene = |t: &str| ["que moto tiene", "que carro tiene", "que auto tiene", "que modelo es", "que marca es", "cual tiene"].iter().any(|x| t.contains(x));
    let la_nombra = !pregunta && ya_hablaban && junto.split_whitespace().count() <= 4 && junto.chars().any(|c| c.is_ascii_digit()) && junto.chars().any(char::is_alphabetic) && !junto.contains(" mil") && mias(&antes[..antes.len().min(8)]).any(|t| que_tiene(&t));
    if trae_placa || (pone_precio && !nuestro) || ((con_cifras || dice_que_si || crate::seguido::describe_el_suyo(s, textos) || lo_describe || del_ano || la_nombra) && solo_datos && !nuestro && !pregunta) {
        let ayuda = match por_ano(s) {
            Some((km, anio, cada)) => format!("Mandó los datos de su vehículo: dile cuánto. {} km en uno del {anio}: unos {} km por año", catalogo::miles(km), catalogo::miles(cada)),
            None => "Mandó los datos de su vehículo: dile cuánto".to_owned(),
        };
        let trato = ("{trato}", promesas::trato(s.historia).0);
        let di = |clave: &str, mas: &[(&str, &str)]| {
            let datos: Vec<(&str, &str)> = [trato].into_iter().chain(mas.iter().copied()).collect();
            frase(clave, s, &datos).filter(|x| !ya_escrita(&x.0, s) && !ya_escrita(&en_femenino(&x.0), s))
        };
        // «Aún tiene el carrito?» … «Sí»: hablan del suyo. Falta la placa.
        static AUN: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(aun|todavia) (tiene|tienes|vende|vendes)\b"));
        let dijo = if dice_que_si && !con_cifras && !trae_placa && ultimas.first().is_some_and(|t| AUN.is_match(t)) {
            di("dame_la_placa", &[])
        } else if trae_placa {
            let n = placas(textos);
            if n == 1 && !mando_fotos(s) { di("placa_y_fotos", &[]) } else { di("placa_recibida", &[("{datos}", if n > 1 { if n == 2 { "las dos placas" } else { "las placas" } } else { "la placa" })]) }
        } else {
            let mut f = falta(s);
            let moto = es_ella(s) || nombra_marca(&normalizar(&s.historia.iter().take(30).filter_map(|l| l.texto.as_deref()).collect::<Vec<_>>().join(" ")));
            let poco = por_ano(s).is_some_and(|x| x.2 < 12_000);
            // En un carro con poco recorrido, si ya lo repararon y cuándo.
            let hablo = s.historia.iter().take(40).filter_map(|l| l.texto.as_deref()).any(|t| { let t = normalizar(t); t.contains("repar") || t.contains("mantenimiento") });
            let dio_km = textos.iter().any(|t| { let t = normalizar(t); t.contains("km") || t.contains("kilom") || t.trim().replace(['.', ','], "").parse::<i64>().is_ok_and(|n| (3_000..900_000).contains(&n)) });
            if dio_km {
                f.retain(|x| *x != "el kilometraje");
            }
            let no_lo_usa = [" no la ocupo", " no lo ocupo", " casi no", " no la uso", " no lo uso", " poco uso", " bien cuidad"].iter().any(|x| format!(" {junto}").contains(x));
            let cuidado = (no_lo_usa || (moto && poco && dio_km)).then(|| di("bien_cuidado", &[])).flatten().filter(|_| f.contains(&CUANTO_ESPERA));
            if dio_km && !moto && !hablo {
                f.insert(0, "si ya ha sido reparado y cuándo fue la última vez");
            }
            // Lo mismo no se le pide más de dos veces.
            let veces = s.historia.iter().take(60).filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).filter(|t| { let t = normalizar(t); t.contains("cuentame el") || t.contains("cuentame la") || t.contains("cuentame cuanto") || t.contains("cuenteme el") || t.contains("cuenteme la") || t.contains("cuenteme cuanto") }).count();
            let pide = como_pedirlo(s, &f);
            cuidado.or_else(|| (veces < 2 && !pide.is_empty()).then(|| di("datos_que_faltan", &[("{datos}", &pide)])).flatten()).or_else(|| di("datos_del_suyo", &[]))
        };
        return Some(match dijo {
            Some((texto, gancho)) => Contestacion { texto, gancho, ayuda: Some(ayuda), entrega: !s.ajustes.citas_solas, etapa: Some("negociando"), ..Default::default() },
            None => dudar(ayuda),
        });
    }
    let sigue_en_eso = pide.iter().any(|i| matches!(i, Cambio | Vende)) || (SIGUE.is_match(&junto) && pide.iter().all(|i| i.es_social() || !matches!(i, Catalogo | Ubicacion | Horario | Dia | Visita)));
    // «¿Y cuánto me darían?», mientras lo ve una persona: se le dice que se está viendo. Callar no (caso 27 del dueño, 25-dic).
    if !nuestro && sigue_en_eso && lo_ve_una_persona(s) && pregunta_cuanto(textos) && !pide.iter().any(|i| matches!(i, Intencion::Dia | Intencion::Visita)) {
        return Some(tasar(s, "Pregunta cuánto le das por lo suyo: díselo tú"));
    }
    (!nuestro && sigue_en_eso && lo_ve_una_persona(s)).then(|| dudar("Están tratando lo de su vehículo: contéstale tú"))
}

/// Lo que ofrece es una moto o una camioneta: «se la recibo», no «se lo recibo».
pub(crate) fn es_ella(s: &Situacion) -> bool {
    static ELLA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(mi|una|esa|esta|la|a[cs]ept\w+|re[cs]i[bv]\w+|coj\w+|cog\w+) (moto|motos|motito|motocicleta|camioneta|furgoneta)\b"));
    let pide = |t: &str| orbita_intenciones::detectar(t).iter().any(|i| matches!(i, Intencion::Cambio | Intencion::Vende)) || orbita_intenciones::tiene_uno(t);
    // Lo último que dijo de lo suyo, aunque fuera hace unos mensajes: «¿reciben moto?» … «¿cuánto me dan?».
    s.historia.iter().filter(|l| !l.propio).take(12).filter_map(|l| l.texto.as_deref()).find(|t| pide(t) && (ELLA.is_match(&normalizar(t)) || normalizar(t).contains("carr") || normalizar(t).contains("aut"))).is_some_and(|t| ELLA.is_match(&normalizar(t)))
}

pub(crate) fn en_femenino(t: &str) -> String {
    [("venderlo", "venderla"), ("Está bien cuidado", "Está bien cuidada"), ("ha sido reparado", "ha sido reparada"), ("valorarlo", "valorarla"), ("revisarlo mejor", "revisarla mejor"), ("se lo paso a los", "se la paso a los"), ("está guardado y reservado", "está guardada y reservada"), ("y te lo llevas", "y te la llevas"), ("tráelo", "tráela"), ("vender el tuyo", "vender la tuya"), ("esperas por él", "esperas por ella"), ("espera por él", "espera por ella"), ("Tráelo", "Tráela"), ("Tráigalo", "Tráigala"), ("lo valoramos", "la valoramos"), ("lo reviso", "la reviso"), ("esté vendido", "esté vendida"), ("Te lo recibo", "Te la recibo"), ("Se lo recibo", "Se la recibo"), ("véndelo", "véndela"), ("véndalo", "véndala"), ("Tráela y lo vemos", "Tráela y la vemos"), ("Tráigala y lo vemos", "Tráigala y la vemos"), ("te lo recibo", "te la recibo"), ("se lo recibo", "se la recibo"), ("venderlo", "venderla"), ("lo quieres dejar", "la quieres dejar"), ("¿Lo das", "¿La das"), ("Lo tuyo lo revisamos", "La tuya la revisamos"), ("lo traes", "la traes"), ("digo viéndolo", "digo viéndola"), ("te lo compramos", "te la compramos"), ("te lo vendemos", "te la vendemos"), ("lo revisamos", "la revisamos"), ("irlo revisando", "irla revisando"),
        ("te lo reservo", "te la reservo"), ("lo completes te lo llevas", "lo completes te la llevas"), ("la compra y te lo llevas", "la compra y te la llevas"), ("no está listo", "no está lista"), ("Ya está listo", "Ya está lista"), ("lo están arreglando", "la están arreglando"), ("venir a retirarlo", "venir a retirarla"), ("para que lo retires", "para que la retires"), ("El vehículo ya está pagado", "La moto ya está pagada")].iter().fold(t.to_owned(), |t, (a, b)| t.replace(a, b))
}

#[cfg(test)]
mod pruebas {
    use super::placa;

    #[test]
    fn reconoce_una_placa_y_no_un_modelo() {
        for t in ["ABC123", "Es la PBX-1234", "AB123C", "pbx1234", "GSA 7654"] {
            assert!(placa(&[t]), "{t}");
        }
        for t in ["RIO 2018", "la bt50 2015", "KIA 2015", "np300", "tengo 5000", "a las 10", "los 2800", "cx5", "DMAX 2008"] {
            assert!(!placa(&[t]), "{t}");
        }
    }
}
