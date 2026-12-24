//! El vehículo del cliente: el que quiere vender o dar en parte de pago. Cuánto vale lo dice una persona. Aquí se recibe lo que manda, se
//! le dice que ya se revisa y se avisa; y cuando el dueño ya lo está tratando, Órbita no adivina (examen con chats reales, 23-dic).

use std::sync::LazyLock;

use orbita_datos::flujos::Linea;
use orbita_intenciones::{Intencion, Regex, modelos, normalizar, patron};

use crate::flujos::{Contestacion, Situacion, dudar, frase, habla_del_suyo, omitir, ya_escrita};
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
/// «Mándeme unas fotos, el año, el kilometraje…»: lo dice Órbita sola, y no significa que una persona ya lo esté viendo.
const DE_ORBITA: &str = "fotos, el ano";

/// «¿Cuánto me dan?», «¿cuánto pagan?».
pub(crate) fn pregunta_cuanto(textos: &[&str]) -> bool {
    static CUANTO: LazyLock<Regex> = LazyLock::new(|| patron(r"\bcuanto (me |nos |la |lo |me la |me lo )?(dan|darian|daria|valoran|valorarian|valoraria|reconocen|reconoceria|ofrecen|pagan|pagarian|cogen|reciben)\b"));
    textos.iter().any(|t| CUANTO.is_match(&normalizar(t)))
}

/// Cuánto vale lo suyo se dice viéndolo en el patio. Se le invita a traerlo, una vez, y el dueño se entera; después, le contesta él.
pub(crate) fn tasar(s: &Situacion, motivo: &str) -> Contestacion {
    let (trato, _) = promesas::trato(s.historia);
    // A quien vive lejos no se le hace viajar sin saber cuánto: eso se lo dice el dueño antes.
    let lejos = s.historia.iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).any(|t| {
        let n = normalizar(t);
        n.contains("viaj") || n.contains("horas de") || orbita_intenciones::detectar(t).contains(&Intencion::Viaje)
    });
    if lejos || lo_ve_una_persona(s) {
        return dudar(motivo);
    }
    // Dicho de su moto va en femenino: es la misma frase.
    match frase("tasarlo_aqui", s, &[("{trato}", trato)]).filter(|x| !ya_escrita(&x.0, s) && !ya_escrita(&en_femenino(&x.0), s)) {
        Some((texto, gancho)) => Contestacion { texto, gancho, etapa: Some("negociando"), aviso: Some("Quiere saber cuánto le das por lo suyo en parte de pago".into()), ..Default::default() },
        None => dudar(motivo),
    }
}

/// «ABC123», «PBX-1234», «AB123C».
fn placa(textos: &[&str]) -> bool {
    static SUELTA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b([a-z]{3}-?\d{3,4}|[a-z]{2}-?\d{3}[a-z])\b"));
    static SEPARADA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b[A-Z]{3} (\d{3,4})\b"));
    // «RIO 2018» es un modelo y su año.
    let separada = |t: &str| SEPARADA.captures(t).and_then(|c| c[1].parse::<u32>().ok()).is_some_and(|n| !(1950..=2035).contains(&n));
    textos.iter().any(|t| modelos::modelo(t).is_none() && (SUELTA.is_match(&normalizar(t)) || separada(t)))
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
    mias(&antes[..antes.len().min(16)]).any(|t| !t.contains(DE_ORBITA) && (PEDIMOS.is_match(&t) || TRATAMOS.is_match(&t) || lo_nombra(&t)))
}

/// Contesta a lo que se le preguntó de su vehículo, o sigue tratando con una persona cuánto vale.
pub(crate) fn trata(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Cambio, Catalogo, Cortesia, Descarte, Deuda, Dia, Disponible, Estado, Horario, Interes, No, Papeles, Precio, Si, Tecnico, Ubicacion, Vende, Visita};
    let antes = &s.historia[hilo::de_ahora(s.historia).len()..];
    let ultimas: Vec<String> = mias(&antes[..antes.iter().take_while(|l| l.propio).count().min(6)]).collect();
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
    let se_los_pedimos = ultimas.iter().any(|t| t.contains(DE_ORBITA));
    let solo_datos = pide.iter().all(|i| i.es_social() || matches!(i, Cambio | Vende | Deuda | Estado | Papeles | Tecnico | Precio) || (se_los_pedimos && matches!(i, Disponible | Interes | Intencion::Tipo | Intencion::Presupuesto)));
    // Un «sí» contesta solo a lo último que se le preguntó; «bueno, gracias» no trae ningún dato.
    let con_cifras = textos.iter().any(|t| t.chars().any(|c| c.is_ascii_digit())) && (se_los_pedimos || ultimas.iter().any(|t| PEDIMOS.is_match(t)));
    let dice_que_si = (pide.contains(&Si) || pide.contains(&No)) && !pide.contains(&Cortesia) && ultimas.first().is_some_and(|t| PEDIMOS.is_match(t));
    // «¿Compran carros?» … «es un Ford Taurus del 92, pero tiene bastante deuda»: cuenta cómo es el suyo.
    let lo_describe = !pregunta && habla_del_suyo(s) && textos.iter().any(|t| modelos::modelo(t).is_some() || t.chars().any(|c| c.is_ascii_digit())) && ["es un ", "es una ", "tengo un ", "tengo una ", "seria un "].iter().any(|x| format!(" {junto} ").contains(x));
    if trae_placa || ((con_cifras || dice_que_si || lo_describe) && solo_datos && !nuestro && !pregunta) {
        const AYUDA: &str = "Mandó los datos de su vehículo: dile cuánto";
        let (trato, _) = promesas::trato(s.historia);
        return Some(match frase("datos_del_suyo", s, &[("{trato}", trato)]).filter(|x| !ya_escrita(&x.0, s)) {
            Some((texto, gancho)) => Contestacion { texto, gancho, ayuda: Some(AYUDA.into()), entrega: true, etapa: Some("negociando"), ..Default::default() },
            None => dudar(AYUDA),
        });
    }
    let sigue_en_eso = pide.iter().any(|i| matches!(i, Cambio | Vende)) || (SIGUE.is_match(&junto) && pide.iter().all(|i| i.es_social() || !matches!(i, Catalogo | Ubicacion | Horario | Dia | Visita)));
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
    [("te lo recibo", "te la recibo"), ("se lo recibo", "se la recibo"), ("venderlo", "venderla"), ("lo quieres dejar", "la quieres dejar"), ("¿Lo das", "¿La das"), ("Lo tuyo lo revisamos", "La tuya la revisamos"), ("lo traes", "la traes"), ("digo viéndolo", "digo viéndola"), ("te lo compramos", "te la compramos"), ("te lo vendemos", "te la vendemos"), ("lo revisamos", "la revisamos"), ("irlo revisando", "irla revisando"),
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
