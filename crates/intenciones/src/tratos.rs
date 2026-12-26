//! El dinero de un trato, dicho por cada quien. El cliente: «quiero reservarlo», «le deposito 200», «ya le hice la transferencia», «¿cuánto me
//! falta?». El dueño, en su chat: «Carlos depositó los 200 de la moto», «el comprobante de Carlos no sirve», «ya le entregué la moto a Carlos».
//! Aquí solo se entiende qué dicen; de quién y de cuál trato hablan lo sabe el servidor.

use std::sync::LazyLock;

use crate::comprobante::centavos;
use crate::{Regex, normalizar, patron};

/// Una cifra de dinero dentro de una frase ya normalizada.
const CIFRA: &str = r"\d{1,3}(?:[.,]\d{3})+(?:[.,]\d{2})?|\d+(?:[.,]\d{2})?";

/// «1.100», «200 dólares», «2 mil» → centavos, con lo que ocupa en el texto.
fn cifras(t: &str) -> Vec<(usize, usize, i64)> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(&format!(r"(\$ ?)?\b({CIFRA})(?:( mil)\b(?: (\d{{1,3}})\b)?)?(?: ?(dolares|dolaritos|usd))?")));
    R.captures_iter(t)
        .filter_map(|m| {
            let todo = m.get_match();
            let c = con_miles(&m[2], m.get(3).is_some(), m.get(4).map(|x| x.as_str()))?;
            let marca = m.get(1).is_some() || m.get(3).is_some() || m.get(5).is_some();
            // «El Corsa 2002», «el 24», «a las 3»: eso no es dinero.
            let antes = t[..todo.start()].split_whitespace().next_back().unwrap_or_default();
            let anio = (195_000..=203_500).contains(&c) && !matches!(antes, "los" | "dio" | "deposito" | "pago" | "abono" | "por" | "en" | "son" | "de" | "unos" | "transfirio" | "completo" | "cancelo");
            let fecha = c < 5_000 && !marca;
            (!(anio && !marca) && !fecha).then_some((todo.start(), todo.end(), c))
        })
        .collect()
}

/// «Mil cien» llega como «1 mil 100»; «2 mil», como «2 mil».
fn con_miles(n: &str, mil: bool, resto: Option<&str>) -> Option<i64> {
    let resto: i64 = resto.and_then(|x| x.parse().ok()).unwrap_or(0);
    if mil { Some(centavos(n)? * 1000 + resto * 100) } else { centavos(n) }
}

/// La primera cifra de dinero que dice, en centavos.
pub fn monto(texto: &str) -> Option<i64> {
    cifras(&normalizar(texto)).first().map(|x| x.2)
}

// ───────────── El cliente ─────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paga {
    /// Lo quiere apartar.
    Reservar,
    /// Da una parte, completa o paga los papeles.
    Abonar,
    /// Pide a qué cuenta.
    Cuenta,
    /// Dice que ya pagó o que ahí va el comprobante.
    YaPago,
}

/// Qué quiere hacer con su dinero, si habla de eso. Preguntar cómo se paga («¿aceptan tarjeta?») no es pagar.
pub fn que_paga(texto: &str) -> Option<Paga> {
    static YA: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(le |te )?(hice|realice|mande|envie|envio|mando|adjunto) (ya )?(la |el |un |una |mi )?(transferencia|deposito|pago|abono|comprobante)\b|\bya (le |te )?(deposite|transferi|pague|abone|cancele|complete)\b|\b(aqui|ahi) (esta|le va|va|le envio|le mando) (el |mi )?comprobante\b|\bes (el |mi )?comprobante\b|\bya esta (hecha |hecho |la |el )?(transferencia|deposito)\b")
    });
    static CUENTA: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(numero|datos) de (la |su )?cuenta\b|\b(a|en) (que|cual) (numero de )?cuenta\b|\bcual es (la|su) (numero de )?cuenta\b|\b(su|la) cuenta (para (depositar|transferir|el pago|el deposito|abonar)|del banco|de ahorros|bancaria)\b|\bcuenta (bancaria|del banco|de ahorros|corriente)\b|\b(pasa|pase|paseme|pasame|mande|mandeme|mandame|deme|dame) (su |la |el |una )?(numero de )?cuenta\b|\b(donde|a donde|a que numero) (le |te |se |lo |la )?(deposito|transfiero|abono)\b")
    });
    static ABONO: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(le|te) (deposito|transfiero|abono|completo)\b|\b(puedo|podria|quiero|quisiera|voy a|vamos a|listo para) (\w+ )?(abonar|depositar|transferir)\w*\b|\b(dar|dejar|doy|dejo|mandar|mando|enviar|envio|hacer|hago|pasar|paso)(le|te|lo|la)? (un |una |de |el |algo de )?(abono|adelanto|sena|anticipo)\b|\b(le|te) (cancelo|pago|completo|doy|dejo) (el (resto|saldo)|lo que (falta|me falta|resta|debo)|los (otros )?\$? ?\d)|\b(cancelar|pagar|completar)(le|te)? (el (resto|saldo|pago|valor)|lo que (falta|me falta|resta|debo)|los papeles|el traspaso)\b|\b((le|te) dejo|(puedo|quiero|quisiera|voy a) dejar(le|te)?) (los |unos )?\$? ?\d{3,}")
    });
    let t = normalizar(texto);
    // «La cuenta de Facebook» no es de un banco; «se da cuenta» tampoco. Quien habla de cuotas pregunta por crédito, no paga.
    static OTRA_COSA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(facebook|instagram|tiktok|marketplace|me doy cuenta|se da cuenta|en cuenta que|tomar en cuenta|haga de cuenta|credito|cuotas?|mensual\w*|al mes|letras|a plazos|financi\w+)\b|\b(pague|cancele|pagando) (la |el |las |los )?(matricula|multas?|impuestos?|prestamo|arriendo|cita)\b"));
    if OTRA_COSA.is_match(&t) {
        return None;
    }
    if YA.is_match(&t) {
        Some(Paga::YaPago)
    } else if CUENTA.is_match(&t) {
        // «Quiero separar el azul, ¿a dónde deposito?»: reserva, y se le dice con cuánto.
        Some(if crate::quiere_apartarlo(texto) || ["separ", "apart", "reserv"].iter().any(|x| t.contains(x)) { Paga::Reservar } else { Paga::Cuenta })
    } else if ABONO.is_match(&t) && !["reserv", "apart", "separ"].iter().any(|x| t.contains(x)) {
        // «¿Le puedo mandar un adelanto para que no lo venda?»: quiere reservarlo.
        Some(if ["que no lo vend", "que no la vend", "que no se vend"].iter().any(|x| t.contains(x)) { Paga::Reservar } else { Paga::Abonar })
    } else {
        (crate::quiere_apartarlo(texto) || pregunta_como_se_reserva(texto)).then_some(Paga::Reservar)
    }
}

/// «¿Con cuánto se reserva?», «¿se puede apartar?»: pregunta cómo es. Todavía no lo está pidiendo.
pub fn pregunta_como_se_reserva(texto: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(con cuanto|cuanto (es|cuesta|toca|hay que|tengo que)|como (es|funciona|seria|hago)|se puede|es posible|dan|aceptan|hacen) .{0,24}(reserv|apart|separ)\w*"));
    R.is_match(&normalizar(texto))
}

/// «¿Cuánto me falta?», «¿cuánto le debo?», «¿cuál es el saldo?».
pub fn pregunta_el_saldo(texto: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\bcuanto (es lo que )?(me |le |nos )?(falta|resta|queda|debo|debemos|estoy debiendo)\w*\b|\b(cual|que) (es|seria) (el|mi) (saldo|resto)\b|\bmi saldo\b"));
    R.is_match(&normalizar(texto))
}

/// «Dile a Ana que…», «avísale que…»: quiere que el cliente lo sepa ahora.
pub fn pide_que_le_diga(texto: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(dile|diles|digale|avisale|avisele|cuentale|cuentele|comentale|comentele|informale|informele|escribele|escribale|respondele|contestale)\b"));
    R.is_match(&normalizar(texto))
}

/// «¿Y los papeles cuánto son?», «¿el traspaso va aparte?»: qué le toca pagar por ellos.
pub fn pregunta_por_los_papeles(texto: &str) -> bool {
    static DE: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(papeles|traspaso|notaria|tramites?)\b"));
    static CUANTO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(cuanto|cuestan?|vale|valen|valor|aparte|inclu\w+|pagar|pago|cobran?|costo|precio|adicional|sale|salen)\b"));
    let t = normalizar(texto);
    DE.is_match(&t) && CUANTO.is_match(&t)
}

/// «¿Ya le llegó?», «¿ya lo revisó?», «me confirma si le cayó»: espera que se le confirme su pago.
pub fn pregunta_si_llego(texto: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(le|te) (llego|cayo|entro|aparecio|aparece|consta|reflejo|refleja)\b|\b(ya )?(lo |la )?(reviso|revisaste|verifico|verificaste|confirmo|confirmaste)\b.{0,24}\?|\bme (confirma|confirmas|avisa|avisas) (si|cuando) (le|te|ya)\b"));
    R.is_match(&normalizar(texto))
}

/// «¿Ya puedo retirar la moto?», «voy a sacar el carro»: se lo quiere llevar.
pub fn se_lo_quiere_llevar(texto: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(retirar|retiro|retiramos|sacar|saco|sacamos|llevar|llevarme|llevarnos|llevo|recoger|recojo)(lo|la|melo|mela)? ?(ya |ahi mismo |hoy |manana )?(la moto|el carro|el carrito|el auto|el vehiculo|la camioneta|mi (moto|carro|auto))\b|\b(paso|pasa|pasar|pasamos|ir|voy|vamos) (a |por )?(retirando|retirar|sacando|sacar|recogiendo|recoger)\w*\b|\b(retirarlo|retirarla|sacarlo|sacarla)\b|\bme (entrega|entregan|dan) (ya )?(la moto|el carro|el auto|el vehiculo|la camioneta)\b"));
    R.is_match(&normalizar(texto))
}

/// «¿Y si me arrepiento me devuelve?»: qué pasa con lo que dio.
pub fn pregunta_por_devolucion(texto: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(devuelv\w+|devolver\w*|devolucion|reembols\w+|regres(a|an|e|en)) .{0,24}(dinero|plata|abono|reserva|deposito|adelanto|lo que (di|deposite|pague))\b|\bpierdo (el|la|lo|mi) (abono|reserva|dinero|plata|que di|adelanto)\b|\bsi (me arrepiento|desisto|ya no lo quiero|al final no lo compro)\b|\bsi (despues |luego |al final |ya )?no me (gusta|convence|sirve)\b.{0,20}\b(devuelv|reembols|regresa)\w*|\bsi .{0,24}\bno (puedo|podemos|alcanzo|compro|lo compro|lo llevo|voy|junto|consigo)\b.{0,16}\b(devuelv|reembols|regresa)\w*|^ ?(y |pero |entonces |eso |el abono |la reserva )*(me |se |nos )(lo |la )?(devuelv|reembols)\w*( despues| luego)?[ ?.!]*$"));
    // «¿Si sale con fallas me devuelven el dinero?» pregunta por la garantía.
    static FALLA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(falla\w*|dan[ae]\w*|se dana|problemas?|sale mal|garantia|no sirve)\b"));
    let t = normalizar(texto);
    R.is_match(&t) && !FALLA.is_match(&t)
}

/// «De la reserva», «es el abono», «del pago»: dice que algo es dinero, sin decir qué quiere hacer.
pub fn habla_de_un_pago(texto: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(reserva|abono|pago|comprobante|deposito|transferencia|adelanto|sena|anticipo|entrada|saldo)\b"));
    R.is_match(&normalizar(texto))
}

/// «Le deposito todo», «el valor completo»: lo paga entero.
pub fn paga_todo(texto: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(todo|completo|completa|total|totalidad|entero|de una|de contado)\b"));
    R.is_match(&normalizar(texto))
}

/// «Ya no lo quiero», «mejor no lo reservo»: se echa atrás.
pub fn se_echa_atras(texto: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\bya no (lo |la )?(quiero|voy a (comprar|reservar|querer)|compro|reservo)\b|\bmejor (ya )?no (lo |la )?(reserv|compr|quier)\w*\b|\b(cancele|cancelar|anule|anular) (la |mi )?(reserva|compra)\b|\bme arrepenti\b|\bconsegui (otro|uno en otro)\b"));
    let t = normalizar(texto);
    R.is_match(&t) && !t.contains('?')
}

// ───────────── El dueño ─────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Medio {
    Transferencia,
    Efectivo,
    Tarjeta,
}

impl Medio {
    pub fn texto(self) -> &'static str {
        match self {
            Self::Transferencia => "transferencia",
            Self::Efectivo => "efectivo",
            Self::Tarjeta => "tarjeta",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Orden {
    /// Le llegó, o se lo dieron en la mano: cuánto (en centavos) y cómo. Vacío: «ya llegó», sin decir cuánto.
    Recibio(Vec<(i64, Option<Medio>)>),
    NoSirve(Option<i64>),
    PagoPapeles,
    /// Le dio los papeles, y cómo: «en blanco», «con solicitud». Queda escrito; ni cobra ni mueve nada.
    EntregoPapeles(Option<&'static str>),
    /// Todavía lo están arreglando (`true`), o ya está listo para entregarlo.
    Arreglo(bool),
    /// Firmó: `true`, el de la compra total; `false`, el de la reserva. `None`: no dijo cuál.
    Contrato(Option<bool>),
    /// El traspaso va en el precio, o no.
    Papeles(bool),
    /// En cuánto quedaron, en dólares.
    Precio(i32),
    Entregado,
    Cancela(String),
}

fn medio(t: &str) -> Option<Medio> {
    let hay = |v: &[&str]| v.iter().any(|x| t.contains(x));
    if hay(&["efectivo", "en la mano", "en billetes", "cash"]) {
        Some(Medio::Efectivo)
    } else if hay(&["transfer", "transfiri", "deposit", "al banco", "a la cuenta"]) {
        Some(Medio::Transferencia)
    } else if hay(&["tarjeta"]) {
        Some(Medio::Tarjeta)
    } else {
        None
    }
}

/// Lo que dice de un trato, si dice algo. Una pregunta nunca es una orden.
pub fn ordenes(texto: &str) -> Vec<Orden> {
    static NO_SIRVE: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(comprobante|transferencia|deposito|pago)\b.{0,40}\b(no (me )?(sirve|vale|es valido|corresponde|aparece|consta|ha (llegado|caido|entrado))|no (me )?(llego|cayo|entro)|(es|esta|era) (falso|falsa|trucho|editado|repetido|vencido)|rechaz\w+)\b|\bno (me )?(ha )?(llegado|llego|caido|cayo|entrado|entro)\b.{0,30}\b(deposito|transferencia|pago|comprobante|plata|dinero|lo de|nada)\b|\brechaz(a|e|o|ado|ale|ar)\b")
    });
    static PAPELES_SI: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(con |los )?papeles (ya |van |estan )?inclu\w+|\binclu\w+ (los |con )?(papeles|traspaso)\b|\bcon todo y papeles\b"));
    static PAPELES_NO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(sin papeles|papeles (van |son )?aparte|papeles no inclu\w+|no inclu\w+ (los )?papeles|traspaso (va |es )?aparte)\b"));
    static PAGO_PAPELES: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(pago|pagaron|cancelo|dio|deposito|transfirio|completo|recibi) .{0,24}\b(papeles|traspaso|notaria)\b|\b(papeles|traspaso) .{0,24}\b(pagad[oa]s?|cancelad[oa]s?|listos?)\b"));
    static PRECIO: LazyLock<Regex> = LazyLock::new(|| patron(&format!(r"\b(quedo|quedamos|queda|cerramos|acordamos|acordado|precio|total|vale|sale|le deje|se la deje|se lo deje|le dejamos)\b[^,.;]{{0,30}}?\b(en|es|de|por|a|son) (unos |los )?\$? ?({CIFRA})(?:( mil)\b(?: (\d{{1,3}})\b)?)?")));
    static LE_DI_PAPELES: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(entregue|entregamos|di|dimos|llevo|entregad[oa]s) .{0,24}\bpapeles\b|\bpapeles\b.{0,24}\b(entregad[oa]s|en blanco|con solicitud)\b"));
    static ARREGLANDO: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\bno (esta|queda|quedo|va a estar) (list[oa]|arreglad[oa]|terminad[oa])\b|\b(la|lo|le) (estan|estamos|esta|siguen) (arreglando|reparando|terminando|revisando|pintando)\b|\b(esta|sigue|anda) en (el |la )?(taller|mecanica|mecanico|arreglo|reparacion)\b")
    });
    static YA_ESTA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(ya|por fin) (esta|quedo|la tengo|lo tengo) (list[oa]|arreglad[oa]|terminad[oa]|reparad[oa])\b|\bya (la|lo) (arreglaron|repararon|terminaron)\b"));
    static CONTRATO: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(firmo|firmaron|firmamos|firmado|firmada|firme|tiene|hice|hicimos|le hice|esta hecho|esta hecha)\b.{0,40}\b(contrato|constancia|compraventa|compra venta)\b|\b(contrato|constancia|compraventa|compra venta)\b.{0,40}\b(firmo|firmado|firmada|firmamos|hech[oa]|list[oa])\b")
    });
    static ENTREGADO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(ya )?(le |se )?(lo |la )?(entregue|entregamos)\b|\bentregad[oa]\b|\b(ya )?se (lo |la )?llevo\b|\bya (retiro|se lo llevaron|se la llevaron)\b"));
    // Aquí «cancelar» es pagar: «Ana ya tiene cancelada la reserva» no anula nada. Anula si es una orden, al empezar, o si no cabe duda.
    static CANCELA: LazyLock<Regex> = LazyLock::new(|| patron(r"(^|[.,;] ?)(por favor |oye |orbita |ya |entonces |mejor )*(cancel(a|e|ar|emos|ale|alo|ala))\b.{0,24}\b(trato|reserva|negocio|venta|lo de|lo del|compra|moto|carro)\b|\b(anul(a|e|ar|ado|ada|ale|alo|ala)|deshaz|suelta|sueltalo|sueltala)\b.{0,24}\b(trato|reserva|negocio|venta|lo de|lo del|compra|moto|carro)\b|\bse (cayo|dano|echo atras)\b.{0,24}\b(trato|reserva|negocio|venta|lo de|compra)\b|\bya no (la |lo )?(quiere|compra|va a comprar|va a querer)\b|\bse arrepintio\b|\bdesistio\b"));
    static LLEGO: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(deposito|depositaron|transfirio|transfirieron|abono|abonaron|pago|pagaron|cancelo|cancelaron|completo|completaron|dio|dieron|entrego|dejo|dejaron|mando|reservo|aparto|separo|(ha|tiene|lleva) (ya )?(depositad[oa]|dado|dada|pagad[oa]|abonad[oa]|cancelad[oa])s?)\b|\b(ya )?(me )?(llego|llegaron|cayo|cayeron|entro|entraron)\b|\b(recibi|recibimos|recibido|confirmo|confirmado|confirmada|confirma|verificado|verificada|si sirve|esta bien el comprobante)\b")
    });
    let v = vec![];
    if texto.contains(['?', '¿']) {
        return v;
    }
    let mut v: Vec<Orden> = v;
    let t = normalizar(texto).replace('\n', ", ");
    if NO_SIRVE.is_match(&t) {
        return vec![Orden::NoSirve(cifras(&t).first().map(|x| x.2))];
    }
    if CANCELA.is_match(&t) {
        // El motivo, si lo dijo: «cancela lo de Carlos porque se arrepintió».
        let bajo = texto.trim().trim_end_matches('.');
        let porque = ["porque ", "por que ", "ya que ", ", "].iter().find_map(|p| bajo.to_lowercase().find(p).and_then(|i| bajo.get(i + p.len()..))).map(str::trim).filter(|x| x.chars().count() > 3);
        return vec![Orden::Cancela(porque.unwrap_or(bajo).to_owned())];
    }
    // En cuánto quedaron, y lo que ocupa esa cifra: no es un pago.
    let mut del_precio = 0..0;
    if let Some(m) = PRECIO.captures(&t)
        && let Some(c) = con_miles(&m[4], m.get(5).is_some(), m.get(6).map(|x| x.as_str())).filter(|c| *c >= 30_000)
    {
        del_precio = m.get_match().range();
        v.push(Orden::Precio((c / 100) as i32));
    }
    if PAPELES_NO.is_match(&t) {
        v.push(Orden::Papeles(false));
    } else if PAPELES_SI.is_match(&t) {
        v.push(Orden::Papeles(true));
    } else if PAGO_PAPELES.is_match(&t) {
        v.push(Orden::PagoPapeles);
        return v;
    }
    // «Aún la están arreglando», «ya está lista la moto de Ana».
    if ARREGLANDO.is_match(&t) {
        return vec![Orden::Arreglo(true)];
    }
    if YA_ESTA.is_match(&t) && !["papeles", "traspaso", "contrato"].iter().any(|x| t.contains(x)) {
        return vec![Orden::Arreglo(false)];
    }
    // «Ya firmó el contrato de la reserva», junto con lo demás o solo.
    let firma = CONTRATO.is_match(&t).then(|| {
        let total = ["compra total", "total", "completa", "final", "definitiv"].iter().any(|x| t.contains(x));
        Orden::Contrato(if total { Some(true) } else if t.contains("reserva") { Some(false) } else { None })
    });
    // «Le entregué los papeles» no es entregarle el vehículo.
    if let Some(m) = LE_DI_PAPELES.find(&t) {
        let resto = &t[m.start()..];
        v.push(Orden::EntregoPapeles(if resto.contains("en blanco") { Some("en blanco") } else if resto.contains("solicitud") { Some("con solicitud") } else { None }));
        return v;
    }
    if ENTREGADO.is_match(&t) && !["efectivo", "transferencia", "$"].iter().any(|x| t.contains(x)) {
        v.push(Orden::Entregado);
        return v;
    }
    if let Some(primero) = LLEGO.find(&t) {
        let mut pagos: Vec<(i64, Option<Medio>)> = vec![];
        let sueltas: Vec<_> = cifras(&t).into_iter().filter(|x| !del_precio.contains(&x.0)).collect();
        for (n, (ini, fin, c)) in sueltas.iter().enumerate() {
            // Cómo lo dio, dicho al lado: «300 en transferencia y 400 en efectivo». Si no, el verbo: «depositó 200».
            let hasta = sueltas.get(n + 1).map_or(t.len(), |x| x.0);
            let desde = if n == 0 { primero.start().min(*ini) } else { sueltas[n - 1].1 };
            let cerca = t[*fin..hasta].split([',', ';', '.']).next().unwrap_or_default();
            pagos.push((*c, medio(cerca).or_else(|| medio(&t[desde..*ini]))));
        }
        // «Dio $700: 300 en transferencia y 400 en efectivo»: la primera es la suma.
        if pagos.len() > 2 && pagos[0].0 == pagos[1..].iter().map(|x| x.0).sum::<i64>() {
            pagos.remove(0);
        }
        // «Ya firmó el contrato»: si no dice ninguna cifra, no habla de un pago.
        if firma.is_none() || !pagos.is_empty() {
            v.push(Orden::Recibio(pagos));
        }
    }
    v.extend(firma);
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn entiende_que_quiere_hacer_el_cliente_con_su_dinero() {
        for (t, es) in [
            ("quiero reservarlo", Some(Paga::Reservar)),
            ("me lo puede apartar?", Some(Paga::Reservar)),
            ("a qué cuenta le deposito?", Some(Paga::Cuenta)),
            ("me pasa el número de cuenta por favor", Some(Paga::Cuenta)),
            ("le deposito 200 más y el resto el treinta", Some(Paga::Abonar)),
            ("quiero dar un abono", Some(Paga::Abonar)),
            ("voy a completar el pago", Some(Paga::Abonar)),
            ("quiero pagar los papeles", Some(Paga::Abonar)),
            ("ya le hice la transferencia", Some(Paga::YaPago)),
            ("ahí le mando el comprobante", Some(Paga::YaPago)),
            ("aceptan tarjeta?", None),
            ("cuánto cuesta el corsa?", None),
            ("no me doy cuenta cuál es", None),
            ("vi su cuenta de facebook", None),
            // Saludos, ofertas, créditos y cosas que ya pagó de lo suyo.
            ("qué cuenta amigo, cómo le va", None),
            ("haga de cuenta que ya es suyo", None),
            ("me lo puede dejar 3500", None),
            ("llevo 3000 en efectivo y cerramos", None),
            ("le doy 3000 por el corsa", None),
            ("voy a completar la plata y le aviso", None),
            ("quiero dar un abono y el resto en cuotas", None),
            ("ya pagué la matrícula", None),
            ("puedo dejarle 100 para que me lo guarde", Some(Paga::Abonar)),
            ("en qué cuenta le hago el depósito?", Some(Paga::Cuenta)),
        ] {
            assert_eq!(que_paga(t), es, "{t}");
        }
        assert!(pregunta_como_se_reserva("con cuánto lo reservo?") && pregunta_como_se_reserva("se puede separar?") && !pregunta_como_se_reserva("quiero reservarlo"));
        assert!(pregunta_el_saldo("cuánto me falta para completar?") && pregunta_el_saldo("cuánto le debo") && !pregunta_el_saldo("cuánto cuesta?"));
        assert!(pregunta_si_llego("ya le llegó el depósito?") && pregunta_si_llego("ya lo revisó?") && !pregunta_si_llego("ya llego en 10 minutos"));
        assert!(pide_que_le_diga("a Ana dile que aún no está") && !pide_que_le_diga("Ana me dijo que viene"));
        assert!(pregunta_por_los_papeles("y los papeles cuánto son?") && pregunta_por_los_papeles("el traspaso va aparte?") && !pregunta_por_los_papeles("qué papeles necesito llevar?"));
        assert!(se_lo_quiere_llevar("ya puedo retirar la moto?") && se_lo_quiere_llevar("paso retirando ahí mismo la moto") && !se_lo_quiere_llevar("puedo llevar mecánico?"));
        assert!(pregunta_por_devolucion("y si me arrepiento me devuelve el abono?") && !pregunta_por_devolucion("le devuelvo la llamada") && !pregunta_por_devolucion("si sale con fallas me devuelven el dinero?"));
        assert!(habla_de_un_pago("de la reserva") && !habla_de_un_pago("es mi carro") && paga_todo("le transfiero todo") && !paga_todo("le deposito 200"));
        assert!(se_echa_atras("ya no lo quiero, gracias") && !se_echa_atras("ya no lo tiene?"));
        assert_eq!([monto("le deposito 200 más"), monto("le doy $1.250,50"), monto("dos mil dólares"), monto("el corsa 2002"), monto("voy el 24")], [Some(20_000), Some(125_050), Some(200_000), None, None]);
    }

    #[test]
    fn entiende_lo_que_el_dueno_dice_de_un_trato() {
        use Medio::{Efectivo, Transferencia};
        for (t, es) in [
            ("Ana depositó los 200 de la moto", vec![Orden::Recibio(vec![(20_000, Some(Transferencia))])]),
            ("Ana me dio 500 en efectivo por el corsa 2002", vec![Orden::Recibio(vec![(50_000, Some(Efectivo))])]),
            ("Ana dio $700, dio $300 en transferencia y dio 400 en efectivo", vec![Orden::Recibio(vec![(30_000, Some(Transferencia)), (40_000, Some(Efectivo))])]),
            ("ya me llegó lo de Ana", vec![Orden::Recibio(vec![])]),
            ("la moto de Ana quedó en 1100 con papeles incluidos", vec![Orden::Precio(1100), Orden::Papeles(true)]),
            (
                "Ana quedó en $1.100 con papeles incluidos por la moto. Dio 300 en transferencia y 400 en efectivo",
                vec![Orden::Precio(1100), Orden::Papeles(true), Orden::Recibio(vec![(30_000, Some(Transferencia)), (40_000, Some(Efectivo))])],
            ),
            ("el comprobante de Ana no sirve", vec![Orden::NoSirve(None)]),
            ("no me ha llegado el depósito de Ana", vec![Orden::NoSirve(None)]),
            ("Ana ya pagó los papeles", vec![Orden::PagoPapeles]),
            ("ya le entregué los papeles a Ana", vec![Orden::EntregoPapeles(None)]),
            ("a Ana le di los papeles en blanco", vec![Orden::EntregoPapeles(Some("en blanco"))]),
            ("los papeles de Ana van con solicitud", vec![Orden::EntregoPapeles(Some("con solicitud"))]),
            ("ya le entregué la moto a Ana", vec![Orden::Entregado]),
            ("cancela lo de Ana porque se arrepintió", vec![Orden::Cancela("se arrepintió".into())]),
            ("se cayó el trato de Ana", vec![Orden::Cancela("se cayó el trato de Ana".into())]),
            ("a Ana dile que aún no está lista la moto, la están arreglando", vec![Orden::Arreglo(true)]),
            ("la moto de Ana sigue en el taller", vec![Orden::Arreglo(true)]),
            ("ya está lista la moto de Ana", vec![Orden::Arreglo(false)]),
            // Cancelar es pagar.
            ("Ana ya canceló la reserva, 300", vec![Orden::Recibio(vec![(30_000, None)])]),
            ("Ana ya tiene cancelada la reserva", vec![Orden::Recibio(vec![])]),
            ("Ana ha cancelado 400 del carro en efectivo", vec![Orden::Recibio(vec![(40_000, Some(Efectivo))])]),
            // El contrato: el de la reserva y, al final, el de la compra total.
            ("Ana ya firmó el contrato de la reserva", vec![Orden::Contrato(Some(false))]),
            ("Ana firmó el contrato de la compra total", vec![Orden::Contrato(Some(true))]),
            (
                "Ana quedó en 1100 con papeles incluidos. Dio 300 en transferencia y 400 en efectivo, y ya firmó el contrato de la reserva",
                vec![Orden::Precio(1100), Orden::Papeles(true), Orden::Recibio(vec![(30_000, Some(Transferencia)), (40_000, Some(Efectivo))]), Orden::Contrato(Some(false))],
            ),
            ("Ana ya depositó?", vec![]),
            // Dictado: las cifras llegan en letras.
            ("Ana depositó los trescientos cincuenta de la moto", vec![Orden::Recibio(vec![(35_000, Some(Transferencia))])]),
            ("quedó en mil cien con papeles incluidos", vec![Orden::Precio(1100), Orden::Papeles(true)]),
            ("mañana atendemos hasta las 2", vec![]),
            ("hola, me interesa el corsa", vec![]),
        ] {
            assert_eq!(ordenes(t), es, "{t}");
        }
    }
}
