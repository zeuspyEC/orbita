//! Lo que se resuelve hablando: ofrece un precio, no puede el día que se le dijo, quiere apartarlo. Todo termina en una visita: por
//! chat no se cierra el precio (dueño, 22-dic).

use std::sync::LazyLock;

use orbita_datos::catalogo::Vehiculo;
use orbita_datos::flujos::Linea;
use orbita_intenciones::cuando::{cuando, decir_dia, decir_hora, dias_que_nombra};
use orbita_intenciones::plazos::plazo;
use orbita_intenciones::{Intencion, Regex, detectar, limpiar, normalizar, patron, quiere_apartarlo};

use crate::flujos::{Contestacion, Situacion, con_sondeo, dudar, frase, proximos_dias, ya_escrita};
use crate::{catalogo, directo, hilo, interes, promesas};

/// La única cifra del mensaje que puede ser dinero: «unos 3200», «3 mil 200», «$3.200». Texto normalizado.
pub(crate) fn monto(t: &str) -> Option<i64> {
    let p: Vec<&str> = t.split(|c: char| c.is_whitespace() || c == '$').map(|x| x.trim_matches(|c: char| !c.is_ascii_alphanumeric())).filter(|x| !x.is_empty()).collect();
    let cifra = |x: &str| x.starts_with(|c: char| c.is_ascii_digit()).then(|| x.replace(['.', ','], "").parse::<i64>().ok()).flatten();
    let mut v: Vec<i64> = vec![];
    let mut i = 0;
    while i < p.len() {
        let Some(n) = cifra(p[i]) else {
            i += 1;
            continue;
        };
        let sigue = p.get(i + 1).copied().unwrap_or_default();
        if sigue == "mil" {
            // «3 mil 200» y «3.5 mil».
            let base = p[i].replace(',', ".").parse::<f64>().map_or(n * 1000, |x| (x * 1000.0).round() as i64);
            let mas = p.get(i + 2).and_then(|x| cifra(x)).filter(|m| *m < 1000);
            v.push(base + mas.unwrap_or(0));
            i += if mas.is_some() { 3 } else { 2 };
            continue;
        }
        // Un año, unos kilómetros o una hora no son dinero.
        let otra = ["km", "kms", "kilometros", "puertas", "anos", "am", "pm", "cc"].contains(&sigue) || (i > 0 && ["del", "ano", "modelo", "las", "motor"].contains(&p[i - 1]));
        if !otra && (300..=99_999).contains(&n) && (n == 2000 || !(1950..=2035).contains(&n)) {
            v.push(n);
        }
        i += 1;
    }
    v.dedup();
    if let [m] = v[..] { Some(m) } else { None }
}

/// A cuánto se le puede bajar ese ahora: un paso de 200 dólares (o lo que haya escrito el dueño) desde lo último que se le ofreció, nunca por
/// debajo de su mínimo (dueño, 25-dic: negocia sola dentro del margen). `None`: sin mínimo anotado, ya está en él, o el precio lo puso una persona.
fn queda_en(s: &Situacion, v: &Vehiculo) -> Option<i64> {
    let (precio, minimo) = (v.precio?, v.minimo?);
    let baja: i64 = frase("rebaja_hasta", s, &[]).and_then(|x| x.0.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok()).unwrap_or(200);
    let va = v.dejado.map_or(precio, |d| d.min(precio));
    Some((va - baja.max(1)).max(minimo)).filter(|q| *q < va && !v.dejado_por_persona)
}

/// Ofrece menos de lo que se le bajaría en un paso, pero más que el mínimo: se parte la diferencia. Nunca bajo el mínimo ni bajo lo que ofrece.
fn a_medias(s: &Situacion, v: &Vehiculo, ofrece: i64) -> Option<i64> {
    let queda = queda_en(s, v)?;
    let va = v.dejado.or(v.precio)?;
    v.minimo.filter(|m| ofrece >= *m)?;
    Some((((va + ofrece) / 2 + 49) / 50 * 50).clamp(ofrece, queda.max(ofrece)))
}

/// Lo que ya se le contestó del precio en los últimos días: que ese es el precio, y que el final se habla en el patio.
fn ya_se_le_dijo(s: &Situacion) -> (bool, bool) {
    static FIRME: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(el precio es (de )?\$|el precio lo conversamos)"));
    static FINAL: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(precio|valor) final\b"));
    let mios: Vec<String> = s.historia.iter().filter(|l| l.propio && s.ahora - l.fecha < 3 * 86_400).take(60).filter_map(|l| l.texto.as_deref()).map(normalizar).collect();
    (mios.iter().any(|t| FIRME.is_match(t)), mios.iter().any(|t| FINAL.is_match(t)))
}

/// En esta charla ya se le bajó el precio de ese: a cuánto se le dejó («te lo dejo en $3.900»), o `i64::MAX` si solo se dijo cuánto menos
/// («ya te bajé $200»). Decirle otra vez «unos $200 menos» suena a otros $200 (un cliente real, 24-dic), y quien sabe de una rebaja llega
/// pidiendo la siguiente. Desde ahí, «hagamos un valor final acá en el patio» (dueño, el mismo día).
fn ya_se_le_dejo_en(s: &Situacion, suyo: Option<&Vehiculo>) -> Option<i64> {
    static BAJO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:te|se|le) (?:lo |la |los |las )?(?:dejo|deje|dejaria|dejamos|puedo dejar|baje|bajo|bajamos|queda|quedan|quedaria|pongo)\b.{0,40}?\$ ?([0-9][0-9.,]*)|\$ ?[0-9][0-9.,]* menos\b"));
    let de_otro = |t: &str| suyo.is_some_and(|v| { let nombra = catalogo::que_le_interesa(&[t], None, s.vehiculos); !nombra.is_empty() && nombra.iter().all(|x| x.0.id != v.id) });
    let propios = s.historia.iter().filter(|l| l.propio).take(60).filter_map(|l| l.texto.as_deref());
    propios
        .filter_map(|t| Some((t, BAJO.captures(&normalizar(t))?.get(1).map(|x| x.as_str().to_owned()))))
        .filter(|(t, _)| !de_otro(t))
        // «Ya te bajé $200» dice cuánto menos, no a cuánto.
        .map(|(_, cifra)| cifra.and_then(|c| c.replace(['.', ','], "").parse().ok()).filter(|n| *n >= 500).unwrap_or(i64::MAX))
        .min()
}

/// «Te lo dejo en 3.900», escrito por una persona en el chat: qué vehículo y en cuánto. Con varios o sin saber de cuál, no se adivina.
fn lo_dejo_una_persona(t: &str, antes: &[Linea], v: &[Vehiculo]) -> Option<(i64, i64)> {
    static DEJO: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(?:te|se|le) (?:l[oa]s? )?(?:puedo |podria |podemos )?(?:dejo|deje|dejaria|dejamos|dejar|bajo|baje|bajar|queda|quedaria|pongo)\b[^0-9?]{0,40}\b(?:en|a|hasta) ?\$? ?([0-9][0-9.,]*[0-9])\b")
    });
    // «Ahí le ofrezco los 3.200». Si es por el del cliente, no es el precio del nuestro.
    static OFREZCO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:te|se|le) (?:l[oa]s? )?(?:puedo |podria )?(?:ofrezco|ofreci|ofrecer|estoy ofreciendo)\b[^0-9?]{0,30}\$? ?([0-9][0-9.,]*[0-9])\b"));
    static POR_LO_SUYO: LazyLock<Regex> = LazyLock::new(|| patron(r"\bpor (su|tu|el suyo|la suya|el tuyo|la tuya)\b"));
    let n = normalizar(t);
    let monto: i64 = DEJO.captures(&n).or_else(|| OFREZCO.captures(&n).filter(|_| !POR_LO_SUYO.is_match(&n)))?.get(1)?.as_str().replace(['.', ','], "").parse().ok()?;
    let nombra = catalogo::que_le_interesa(&[t], None, v);
    let suyo = match nombra[..] {
        [(x, ..)] => x,
        [] => hilo::el_de_ahora(antes, v)?,
        _ => return None,
    };
    // «Te lo dejo en 2015» o «te bajo 200» no son el precio de ese.
    suyo.precio.filter(|p| monto < *p && monto * 2 >= *p).map(|_| (suyo.id, monto))
}

/// Una rebaja no se olvida: la que escribió una persona se guarda igual que la de Órbita, aunque esté tan atrás que ya no se lea (dueño, 25-dic).
pub(crate) async fn guardar_lo_dejado(base: &orbita_datos::sqlx::PgPool, conversacion: i64, historia: &[Linea], v: &[Vehiculo]) -> orbita_datos::sqlx::Result<()> {
    let mut dado: Vec<(i64, i64)> = historia.iter().enumerate().filter(|(_, l)| l.propio && l.tipo == "texto").filter_map(|(i, l)| lo_dejo_una_persona(l.texto.as_deref()?, &historia[i + 1..], v)).collect();
    for t in orbita_datos::flujos::precios_de_antes(base, conversacion).await? {
        dado.extend(lo_dejo_una_persona(&t, &[], v));
    }
    dado.sort_unstable();
    dado.dedup_by_key(|x| x.0);
    if dado.is_empty() {
        return Ok(());
    }
    let mut c = base.acquire().await?;
    for (vehiculo, monto) in dado {
        orbita_datos::flujos::anotar_rebaja(&mut c, conversacion, vehiculo, monto, "persona").await?;
    }
    Ok(())
}

/// El único del que está hablando, si se sabe cuál.
fn el_suyo<'a>(s: &Situacion<'a>, textos: &[&str]) -> Option<&'a Vehiculo> {
    match directo::de_cuales(s, textos)[..] {
        [v] => Some(v),
        _ => None,
    }
}

/// «¿Cuánto sería lo último?», «deme la manito», «le doy 3.200»: se le ayuda, en el patio. Si insiste, se le dice cuánto (lo que autorizó el
/// dueño), también en el patio. Órbita no se queda esperando a nadie: solo le avisa.
pub(crate) fn lo_ultimo(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Disponible, Interes, Negociable, Oferta, Precio, Presupuesto, Tipo};
    let regatea = |t: &str| detectar(t).iter().any(|i| matches!(i, Negociable | Oferta));
    // «Por el Golf le doy 1.500 en efectivo»: dice con qué paga, no pregunta cómo se paga (quinta tanda del simulacro, 24-dic).
    let con_que = |i: &Intencion| *i == Intencion::Contado && pide.contains(&Oferta) && !textos.iter().any(|t| t.contains('?'));
    if !pide.iter().any(|i| matches!(i, Negociable | Oferta)) || pide.iter().any(|i| !i.es_social() && !con_que(i) && !matches!(i, Negociable | Oferta | Precio | Disponible | Interes | Presupuesto | Tipo)) {
        return None;
    }
    let antes = &s.historia[hilo::de_ahora(s.historia).len()..];
    let insiste = antes.iter().filter(|l| !l.propio).take(40).filter_map(|l| l.texto.as_deref()).any(regatea);
    let suyo = el_suyo(s, textos);
    // «La Captiva, ¿a cuánto me la deja?», sin que se le haya dicho cuánto vale: primero el precio (duodécima tanda, 25-dic).
    static A_CUANTO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(a|en) (cuanto|como) (me |se |nos )?(lo |la )?(deja\w*|da\w*|vende\w*)\b"));
    let dicho = |v: &Vehiculo| v.precio.is_some_and(|p| s.historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).any(|t| t.contains(&catalogo::miles(p))));
    let pregunta_cuanto = !pide.contains(&Oferta) && !insiste && A_CUANTO.is_match(&normalizar(&textos.join(" "))) && !textos.iter().any(|t| { let t = normalizar(t); ["ultimo", "menos", "rebaj", "descuent"].iter().any(|x| t.contains(x)) });
    if pregunta_cuanto && suyo.is_some_and(|v| v.estado == "disponible" && v.precio.is_some_and(|p| p > 0) && !dicho(v)) {
        return Some(crate::flujos::responder(&Situacion { leido: Some(Precio), ..*s }));
    }
    // Sin nombrar ninguno y sin haber visto ninguno: falta saber de cuál.
    if suyo.is_none() && pregunta_cuanto && hilo::mostrados(s.historia, s.vehiculos).is_empty() && !s.historia.iter().any(|l| l.propio)
        && let Some((texto, gancho)) = frase("quiza_cual", s, &[("{trato}", promesas::trato(s.historia).0)])
    {
        return Some(Contestacion { texto: crate::flujos::saludando(s, textos, &texto), gancho, etapa: Some("interesado"), ..Default::default() });
    }
    let ofrece = pide.contains(&Oferta).then(|| monto(&normalizar(&textos.join(" ")))).flatten();
    con_precio(s, suyo, ofrece, insiste, pide.contains(&Oferta))
}

/// `ofrece`: cuánto; `es_oferta`: puso un precio, aunque no se entienda cuál.
fn con_precio(s: &Situacion, suyo: Option<&Vehiculo>, ofrece: Option<i64>, insiste: bool, es_oferta: bool) -> Option<Contestacion> {
    let precio = suyo.and_then(|v| v.precio);
    let de_ese = suyo.map(|v| format!(" por {}", catalogo::hablado(v))).unwrap_or_default();
    let (como, _) = promesas::trato(s.historia);
    // Con el día ya acordado no se le propone otro.
    let (hoy, _) = s.ajustes.local(s.ahora);
    let acordado = s.cita.map(|(para, _)| decir_dia(s.ajustes.local(para).0, hoy));
    let dia = acordado.clone().unwrap_or_else(|| proximos_dias(s).0);
    let aviso = match (ofrece, precio) {
        (Some(m), Some(p)) => format!("Ofrece ${}{de_ese}, que está en ${}", catalogo::miles(m), catalogo::miles(p)),
        (Some(m), None) => format!("Ofrece ${}", catalogo::miles(m)),
        _ if es_oferta => format!("Ofrece un precio{de_ese}"),
        _ => format!("Quiere rebaja{de_ese}"),
    };
    let decir = |clave: &str, mas: &[(&str, &str)]| {
        let datos: Vec<(&str, &str)> = [("{trato}", como), ("{dia}", dia.as_str())].into_iter().chain(mas.iter().copied()).collect();
        frase(clave, s, &datos).filter(|x| !ya_escrita(&x.0, s)).map(|(texto, gancho)| Contestacion {
            texto,
            gancho,
            etapa: Some("negociando"),
            aviso: Some(aviso.clone()),
            ..Default::default()
        })
    };
    // Con lo que ofrece se cierra: llega a lo que se le puede dejar, o a lo que ya se le dejó.
    let dado = suyo.and_then(|v| v.dejado);
    let dejado = dado.or_else(|| ya_se_le_dejo_en(s, suyo));
    let buena = ofrece.is_some_and(|m| suyo.is_some_and(|v| cierra_con(s, v, m)) || dejado.is_some_and(|d| m >= d));
    // Se cierra por menos de lo publicado o de lo último que se le ofreció: se le dice en cuánto, y queda guardado.
    if buena
        && let (Some(m), Some(v)) = (ofrece, suyo)
        && let Some(va) = v.dejado.or(v.precio).filter(|va| m < *va)
        && let Some(c) = decir(if acordado.is_some() { "oferta_aceptada_con_cita" } else { "oferta_aceptada" }, &[("{monto}", &catalogo::miles(m))])
    {
        return Some(Contestacion { aviso: Some(format!("{aviso}. Se lo acepté en ${} (antes ${})", catalogo::miles(m), catalogo::miles(va))), rebaja: Some((v.id, m)), ..c });
    }
    if buena && let Some(c) = (if acordado.is_none() { decir("oferta_buena", &[]) } else { None }).or_else(|| decir("ultimo_precio_con_cita", &[])) {
        return Some(c);
    }
    let (firme, ya_final) = ya_se_le_dijo(s);
    // Quien viaja necesita saberlo antes de venir: el valor final se lo pone el dueño.
    let de_lejos = || crate::viaje::rebaja(s, suyo, es_oferta, &aviso);
    // Se le bajó una vez, se le dijo que el final es en el patio, y vuelve a insistir: sigue el dueño, y en este chat se le espera (dueño, 25-dic).
    // Mientras quede margen se le baja un paso más; pero si lo último se le dijo otro día, primero se le mantiene: volver no es otra rebaja.
    let recien = |d: i64| s.historia.iter().any(|l| l.propio && s.ahora - l.fecha < 86_400 && l.texto.as_deref().is_some_and(|t| {
        // «Ese te lo dejo en 3.900, como te dije»: recordarle el precio no es habérselo bajado hoy.
        let n = normalizar(t);
        t.contains(&catalogo::miles(d)) && !n.contains("como te dije") && !n.contains("como le dije")
    }));
    let baja = suyo.and_then(|v| Some((v, queda_en(s, v)?))).filter(|_| dado.map_or(dejado.is_none(), |d| ofrece.is_some() || recien(d)));
    let falta_bajarle = baja.is_some();
    if ya_final && !buena && !falta_bajarle {
        // Ya se le dijo que los negocios son presenciales: no se le repite. Se le contesta una vez con otras palabras y el dueño se entera.
        if s.historia.iter().any(|l| l.propio && s.ahora - l.fecha < 3 * 86_400 && l.texto.as_deref().is_some_and(|t| normalizar(t).contains(normalizar(&s.ajustes.respaldo_precio).trim_matches(['.', ' '])))) {
            let sigue = format!("Sigue insistiendo en el último precio{de_ese}: contéstale tú");
            // Una sola vez, con cualquiera de sus versiones: después ya es del dueño.
            let ya = ["no_por_aqui", "no_por_aqui_con_cita"].iter().any(|k| crate::frases::de(k, s.frases).split("\n---").any(|t| ya_escrita(t.trim().split("\n\n").next().unwrap_or("").replace("{trato}", como).as_str(), s)));
            let c = if ya { None } else { decir(if acordado.is_some() { "no_por_aqui_con_cita" } else { "no_por_aqui" }, &[]) }.map(|c| Contestacion { aviso: Some(sigue.clone()), ..c });
            return Some(c.unwrap_or_else(|| dudar(sigue)));
        }
        return Some(Contestacion { pausa: true, pausa_de: suyo.map(|v| v.id), ..dudar(format!("Insiste en el último precio{de_ese}: contéstale tú. Si en {} minutos nadie le escribe, le digo que venga al patio", s.ajustes.espera_precio)) });
    }
    if let Some((v, un_paso)) = baja {
        let queda = ofrece.and_then(|m| a_medias(s, v, m)).unwrap_or(un_paso);
        let monto = catalogo::miles(queda);
        // Por debajo de lo autorizado: se le dice que ese valor no, y el dueño decide.
        let muy_bajo = ofrece.is_some_and(|m| v.minimo.is_some_and(|x| m < x));
        let clave = match (muy_bajo, dado.is_some(), acordado.is_some()) {
            (true, ..) => "no_confirmo",
            (_, true, _) => "te_lo_bajo_mas",
            (_, _, true) => "te_lo_dejo_con_cita",
            _ => "te_lo_dejo",
        };
        if let Some(c) = decir(clave, &[("{el_vehiculo}", &catalogo::hablado(v)), ("{monto}", &monto)]) {
            let decide = if muy_bajo { ". Lo que ofrece está por debajo de lo que autorizaste: eso lo decides tú" } else { "" };
            return Some(Contestacion { aviso: Some(format!("{aviso}. Se lo dejé en ${monto}{decide}")), rebaja: Some((v.id, queda)), ..c });
        }
    }
    if dejado.is_some() || (firme && insiste) {
        // Ofrece menos de lo que se le puede dar: ese valor no se confirma, y lo decide el dueño.
        if let Some((d, m)) = dado.zip(ofrece).filter(|(d, m)| m < d)
            && let Some(c) = decir("no_confirmo_y_mantengo", &[("{monto}", &catalogo::miles(d))])
        {
            return Some(Contestacion { aviso: Some(format!("{aviso}. Le mantuve ${}. Si le aceptas ${}, díselo tú", catalogo::miles(d), catalogo::miles(m))), ..c });
        }
        // El precio que ya se le dio se mantiene, y no se le baja otra vez. Se le repite aunque ya se le haya dicho hace días.
        let mantiene = || {
            let m = dejado.filter(|d| *d < i64::MAX).map(|d| precio.map_or(d, |p| d.min(p)))?;
            let (texto, gancho) = frase("te_lo_mantengo", s, &[("{trato}", como), ("{monto}", &catalogo::miles(m))])?;
            Some(Contestacion { texto, gancho, etapa: Some("negociando"), ..Default::default() })
        };
        let c = if dado.is_some() { mantiene() } else { None };
        let c = c.or_else(de_lejos).or_else(|| if es_oferta { decir("final_con_oferta", &[]) } else { mantiene() }).or_else(|| decir("final_en_el_patio", &[]));
        return c.or_else(|| Some(dudar(format!("Insiste en el precio{de_ese}: contéstale tú")))).map(|c| if c.omitida.is_some() { c } else { Contestacion { aviso: Some(format!("{aviso}. Le dije que el precio final se habla en el patio")), ..c } });
    }
    if let Some(c) = de_lejos() {
        return Some(c);
    }
    // Sin mínimo anotado no se baja nada: se mantiene el precio y se le avisa al dueño.
    if let Some(p) = precio.filter(|_| suyo.is_some_and(|v| queda_en(s, v).is_none())) {
        let c = decir("precio_firme", &[("{monto}", &catalogo::miles(p))]);
        if let Some(c) = c {
            return Some(Contestacion { aviso: Some(format!("{aviso}. Mantuve el precio{}", if suyo.is_some_and(|v| v.minimo.is_none()) { ": no tiene mínimo anotado" } else { "" })), ..c });
        }
    }
    let c = (es_oferta && acordado.is_none()).then(|| decir("oferta", &[])).flatten();
    let c = c.or_else(|| decir(if acordado.is_some() { "ultimo_precio_con_cita" } else { "ultimo_precio" }, &[]));
    let c = c.map(|c| if insiste { Contestacion { texto: con_sondeo(c.texto, s), ..c } } else { c });
    // Ya se le dijo todo: sigue el dueño.
    c.or_else(|| Some(dudar(format!("Insiste en el precio{de_ese}: contéstale tú"))))
}

/// «Está muy caro», «no me alcanza»: le interesa y lo frena el precio. Se le pregunta con cuánto cuenta; si ya lo dijo, van los que sí le
/// alcanzan; y si no hay, se conversa en el patio.
pub(crate) fn caro(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Contado, Despues, Disponible, Estado, Interes, Negociable, Precio};
    // «No tendría el efectivo» nombra el efectivo, pero no pregunta cómo se paga.
    let falta = |i: &Intencion| *i == Contado && !textos.iter().any(|t| t.contains('?'));
    if !textos.iter().any(|t| orbita_intenciones::vendedor::le_parece_caro(t)) || pide.iter().any(|i| !i.es_social() && !falta(i) && !matches!(i, Despues | Disponible | Estado | Interes | Negociable | Precio)) {
        return None;
    }
    let suyo = el_suyo(s, textos);
    let (como, _) = promesas::trato(s.historia);
    let tiene = crate::recomendar::gusto(s.historia).dinero.and_then(|d| d.max.or(d.min)).map(i64::from);
    let de = |clave: &str| frase(clave, s, &[("{trato}", como)]).filter(|x| !ya_escrita(&x.0, s));
    let di = |(texto, gancho): (String, Option<String>), adjunto| Contestacion {
        texto,
        gancho,
        adjunto,
        etapa: Some("negociando"),
        aviso: Some(format!("Le parece caro{}", suyo.map(|v| format!(" {}", catalogo::hablado(v))).unwrap_or_default())),
        ..Default::default()
    };
    if tiene.is_none()
        && let Some(x) = de("le_parece_caro")
    {
        return Some(di(x, None));
    }
    // Con lo que dijo que tiene le alcanza: está regateando.
    if tiene.zip(suyo.and_then(|v| v.precio)).is_some_and(|(t, p)| t >= p) {
        return con_precio(s, suyo, None, false, false);
    }
    // Lo que tope: lo que tiene, y siempre menos que el que le pareció caro.
    let tope = tiene.map(|t| t * 11 / 10).into_iter().chain(suyo.and_then(|v| v.precio).map(|p| p - 1)).min()?;
    let van = crate::flujos::por_ofrecer(s, tope, suyo.is_some_and(|x| x.moto));
    if !van.is_empty()
        && let Some(x) = de("mas_baratos")
    {
        return Some(di(x, Some(crate::flujos::Adjunto::Opciones(van))));
    }
    con_precio(s, suyo, None, false, false)
}

/// «¿Y cuánto cuesta?», del que ya se le rebajó: se le dice el precio que se le dio, no el publicado (dueño, 25-dic).
pub(crate) fn el_que_le_di(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Disponible, Interes, Precio};
    if !pide.contains(&Precio) || !pide.iter().all(|i| i.es_social() || matches!(i, Disponible | Interes | Precio)) {
        return None;
    }
    let v = el_suyo(s, textos).filter(|v| v.estado == "disponible")?;
    let monto = catalogo::miles(v.dejado.filter(|d| v.precio.is_none_or(|p| *d < p))?);
    let (hoy, _) = s.ajustes.local(s.ahora);
    let dia = s.cita.map(|(para, _)| decir_dia(s.ajustes.local(para).0, hoy));
    let (texto, gancho) = frase(if dia.is_some() { "te_lo_deje_con_cita" } else { "te_lo_deje" }, s, &[("{trato}", promesas::trato(s.historia).0), ("{monto}", &monto), ("{dia}", dia.as_deref().unwrap_or(""))])?;
    Some(Contestacion { texto, gancho, etapa: Some("negociando"), ..Default::default() })
}

/// Con lo que ofrece se cierra: llega a lo que se le bajaría ahora, o ya se le bajó una vez y sigue dentro de lo autorizado. Sin mínimo anotado,
/// o si el precio lo puso una persona, solo si llega a ese precio.
pub(crate) fn cierra_con(s: &Situacion, v: &Vehiculo, ofrece: i64) -> bool {
    let negociado = v.dejado.is_some() && !v.dejado_por_persona && v.minimo.is_some_and(|m| ofrece >= m);
    v.precio.is_some_and(|p| ofrece >= queda_en(s, v).unwrap_or(v.dejado.map_or(p, |d| d.min(p))) || negociado)
}

/// Se le preguntó cuánto tiene, y con eso casi alcanza: es una oferta.
pub(crate) fn casi_le_alcanza(s: &Situacion, v: &Vehiculo, tiene: i64) -> Option<Contestacion> {
    let precio = v.precio?;
    if tiene >= precio {
        let (como, _) = promesas::trato(s.historia);
        let (texto, gancho) = frase("presupuesto_cerca", s, &[("{el_vehiculo}", &catalogo::hablado(v)), ("{trato}", como)]).filter(|x| !ya_escrita(&x.0, s))?;
        return Some(Contestacion { texto, gancho, etapa: Some("negociando"), ..Default::default() });
    }
    con_precio(s, Some(v), Some(tiene), false, true)
}

/// En lo último que se le dijo se le propuso venir.
pub(crate) fn se_le_invito(s: &Situacion) -> bool {
    let mios = s.historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).filter_map(|l| l.texto.as_deref());
    mios.map(|t| format!(" {} ", limpiar(t))).any(|t| {
        [" venir ", " venga ", " ven ", " vengas ", " vienes ", " viene ", " visit", " espero ", " verlo ", " verla ", " verlos ", " verlas ", " que dia ", " pasar ", " pase por ", " acercar"].iter().any(|x| t.contains(x))
    })
}

/// A quien por ahora no puede comprar se le vuelve a escribir después de estos días.
const POR_AHORA_NO: i64 = 15;

/// «Sí me interesaba la camioneta, pero por el momento no puedo»: se le agradece y se le deja tranquilo. Ofrecerle otros es no haberlo
/// escuchado (un cliente real, 23-dic; así contesta el dueño: «Listo amigo, no hay problema. Cualquier cosa me escribes por aquí»).
pub(crate) fn por_ahora_no(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Despues, Dia, Disponible, Interes, Visita};
    static NO_PUEDE: LazyLock<Regex> = LazyLock::new(|| {
        patron(
            r"\b(por (el |este |lo )?(momento|ahora|pronto)|de momento)\b.{0,25}\bno\b|\bno\b.{0,35}\b(por (el |este )?(momento|ahora)|de momento)\b|\bno (puedo|voy a|podria|podre) comprar\b|\bno (tengo|cuento con|dispongo de|me completo) (aun |todavia |ahorita )?(el |la |con el |con la )?(dinero|plata|platita|efectivo|presupuesto)\b|\b(estoy|sigo|ando) (ahorrando|reuniendo|juntando)\b|\bmas adelante\b|\bcuando (tenga|reuna|junte|consiga|complete) (el |la |un |ya el |ya la )?(dinero|plata|platita|efectivo)\b|\bme (toca|falta) (esperar|reunir|juntar|completar)\b|\b(estoy|ando|quede|me quede) (chir[oa]|sin (plata|billete|dinero|un centavo|un dolar|ni medio))\b|\bno (hay|tengo) (plata|billete)[ .!]*$",
        )
    });
    let t = normalizar(&textos.join(" "));
    // «Por ahora no puedo ir», «hasta el sábado no puedo»: habla de la visita, no de la compra.
    // «Ahorita ando chiro» no: habla del dinero.
    let sin_dinero = ["chir", "plata", "platita", "billete", "dinero", "efectivo"].iter().any(|x| t.contains(x));
    let de_la_visita = !sin_dinero && (cuando(&t, 0).is_some_and(|c| c.dia.is_some()) || t.split(|c: char| !c.is_alphanumeric()).any(|p| matches!(p, "ir" | "pasar" | "llegar" | "venir" | "visitar" | "visitarle" | "acercarme")));
    // «Esos por el momento no… una camioneta es lo que busco»: dice qué quiere. No se le despide (un cliente real, 23-dic).
    if ["necesito", "busco", "buscando", "prefiero", "quiero un"].iter().any(|x| t.contains(x)) {
        return None;
    }
    // «No tengo el dinero completo»: algo tiene. Se le pregunta cuánto, no se le despide.
    let algo_tiene = t.contains("complet");
    if !NO_PUEDE.is_match(&t) || algo_tiene || de_la_visita || t.contains('?') || !pide.iter().all(|i| i.es_social() || matches!(i, Despues | Dia | Disponible | Interes | Visita)) {
        return None;
    }
    let (trato, _) = promesas::trato(s.historia);
    let (hoy, _) = s.ajustes.local(s.ahora);
    let (texto, gancho) = frase("por_ahora_no", s, &[("{trato}", trato)]).filter(|x| !ya_escrita(&x.0, s))?;
    Some(Contestacion { texto, gancho, calma: true, etapa: Some("interesado"), seguir: Some(hoy + POR_AHORA_NO), ..Default::default() })
}

/// «Mañana trabajo temprano, ¿cómo podemos hacer?»: ese día no puede. Se le da otra salida, sin insistir (dueño, 22-dic).
pub(crate) fn no_puede_ese_dia(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Despues, Dia, Horario, Interes, Visita};
    if pide.iter().any(|i| !i.es_social() && !matches!(i, Dia | Visita | Despues | Horario | Interes)) || !(se_le_invito(s) || s.cita.is_some() || crate::viaje::vive_lejos(s) || crate::lectura::dice(textos, "aplaza")) {
        return None;
    }
    let t = format!(" {} ", limpiar(&textos.join(" ")));
    let hay = |v: &[&str]| v.iter().any(|x| t.contains(x));
    // «Si salgo temprano del trabajo, el sábado paso»: pone el día, con una condición.
    static SI_PUEDE: LazyLock<Regex> = LazyLock::new(|| patron(r"\bsi (salgo|puedo|termino|alcanzo|tengo tiempo|me da tiempo|me desocupo|no llueve|me pagan|no trabajo|me dan permiso)\b.{0,60}\b(paso|voy|vamos|llego|caigo|le visito|me acerco)\b|\b(paso|voy|vamos|caigo)\b.{0,30}\bsi (salgo|puedo|termino|alcanzo|tengo tiempo|me da tiempo|me desocupo)\b"));
    if SI_PUEDE.is_match(&t) && !dias_que_nombra(&normalizar(&textos.join(" ")), 0).is_empty() && !hay(&[" no puedo ", " no voy "]) {
        return None;
    }
    let no_puede = hay(&[
        " trabajo temprano ", " manana trabajo ", " trabajo manana ", " trabajo hasta ", " trabajo todo ", " tengo que trabajar ", " salgo tarde ", " salgo a las ", " salgo del trabajo ", " no puedo ", " no podria ",
        " no alcanzo ", " no voy a poder ", " no podre ", " no me da tiempo ", " no tengo tiempo ", " ocupado ", " ocupada ", " tengo turno ", " tengo clases ", " un compromiso ", " se me complica ", " por mi trabajo ", " por el trabajo ",
        " voy a trabajar ", " me toca trabajar ", " voy al trabajo ", " voy a viajar ", " manana viajo ", " me voy de viaje ", " salgo de viaje ", " tengo un viaje ", " tengo reunion ", " tengo una reunion ", " tengo que salir ", " tengo cosas que hacer ",
        " tengo cita medica ", " tengo que ir a ", " no estoy en la ciudad ", " no estoy en quito ", " estoy fuera de la ciudad ", " no va a poder ser ", " imposible ",
    ]);
    let como = hay(&[" como hacemos ", " como podemos hacer ", " como podriamos hacer ", " como haria ", " que hacemos ", " que podemos hacer ", " como le hacemos "]);
    if !(no_puede || como || crate::lectura::dice(textos, "aplaza")) || hay(&[" pagar ", " precio ", " dinero ", " plata ", " alcanza "]) {
        return None;
    }
    // «No puedo, pero el sábado estoy ahí»: ese día manda. «Para la otra semana»: se le espera.
    let (hoy, _) = s.ajustes.local(s.ahora);
    let dias = dias_que_nombra(&normalizar(&textos.join(" ")), hoy);
    // «Se me hizo tarde, ¿puedo ir mañana temprano?», quien venía hoy: ya puso otro día.
    let el_de_antes = s.cita.map_or(hoy, |(para, _)| s.ajustes.local(para).0);
    let mueve = dias.iter().any(|x| *x > el_de_antes) && hay(&[" puedo ir ", " podria ir ", " voy manana ", " paso manana ", " ire ", " mejor manana ", " podria pasar ", " puedo pasar "]) && !hay(&[" no puedo ir ", " no podria ir ", " no puedo pasar ", " no podria pasar "]);
    if mueve || dias.iter().any(|d| *d > hoy + 1) || plazo(&t, hoy).is_some_and(|d| d > hoy + 2) {
        return None;
    }
    let (trato, _) = promesas::trato(s.historia);
    // «Vivo en Riobamba» … «¿y cómo hacemos?»: no es por la hora. «Ven un ratito en la tarde» no le sirve (tanda Q, 25-dic).
    if como && !no_puede && s.cita.is_none() && crate::viaje::vive_lejos(s) {
        let (texto, gancho) = ["lejos_que_dia", "lejos_tranquilo", "lejos_cual"].iter().find_map(|k| frase(k, s, &[("{trato}", trato)]).filter(|x| !ya_escrita(&x.0, s)))?;
        return Some(Contestacion { texto, gancho, calma: true, etapa: Some("negociando"), ..Default::default() });
    }
    // Ya había quedado en venir ese día: se le pregunta por otro. «Ven un ratito en la tarde» es para quien todavía no pone ninguno.
    let clave = if s.cita.is_some() { "reagendar" } else { "no_puede_ese_dia" };
    let (texto, gancho) = frase(clave, s, &[("{trato}", trato)]).filter(|x| !ya_escrita(&x.0, s))?;
    Some(Contestacion { texto, gancho, calma: true, etapa: Some("negociando"), ..Default::default() })
}

/// Con cuánto y cómo se aparta lo sabe el dueño: se le dice que sí, se le pregunta el día, y él confirma.
pub(crate) fn aparta(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Contado, Dato, Dia, Disponible, Interes, Precio, Visita};
    // «¿Me puede esperar hasta que me paguen?»: lo mismo, con sus palabras. Cuenta de su dinero y de que será después.
    let espere = textos.iter().any(|t| orbita_intenciones::vendedor::pide_que_lo_espere(t));
    if !(espere || textos.iter().any(|t| quiere_apartarlo(t)) || (pide.is_empty() && crate::lectura::dice(textos, "reserva")))
        || !pide.iter().all(|i| i.es_social() || matches!(i, Contado | Dato | Dia | Disponible | Interes | Precio | Visita) || (espere && matches!(i, Intencion::Despues | Intencion::Presupuesto)))
    {
        return None;
    }
    let (trato, _) = promesas::trato(s.historia);
    let suyo = el_suyo(s, textos);
    // Hay dos de ese modelo: antes de apartar se sabe cuál.
    if suyo.is_none()
        && let Some(c) = crate::tratos::de_cual_de_esos(s, textos)
    {
        return Some(Contestacion { aviso: Some("Quiere reservar y hay más de uno así: le pregunté cuál".into()), ..c });
    }
    let de_ese = suyo.map(|v| format!(" {}", catalogo::hablado(v))).unwrap_or_default();
    let (hoy, _) = s.ajustes.local(s.ahora);
    let clave = if s.cita.is_some() { "reservar_con_cita" } else { "reservar" };
    let dia = s.cita.map(|(para, _)| decir_dia(s.ajustes.local(para).0, hoy)).unwrap_or_default();
    let (texto, gancho) = frase(clave, s, &[("{trato}", trato), ("{dia}", &dia)]).filter(|x| !ya_escrita(&x.0, s))?;
    // Si ya contestó con cuánto se aparta, se le dice; si no, se le pregunta una vez.
    let sabido = s.saberes.iter().find(|x| quiere_apartarlo(&x.pregunta)).map(|x| x.respuesta.trim_end_matches('.').to_owned());
    let pregunta = sabido.is_none().then(|| (None, textos.iter().find(|t| quiere_apartarlo(t)).or(textos.last()).map_or_else(String::new, |t| (*t).to_owned())));
    let texto = sabido.map_or(texto.clone(), |r| format!("{r}\n\n{texto}"));
    Some(Contestacion { texto, gancho, etapa: Some("negociando"), aviso: Some(format!("Quiere reservar{de_ese}: dile con cuánto y cómo")), pregunta, ..Default::default() })
}

/// Es de los que el dueño dijo que se van rápido: más comercial, y el día que lo quiera vender se lo compran. `nombre`: normalizado, con un espacio a cada lado.
pub(crate) fn se_vende_rapido(s: &Situacion, nombre: &str) -> bool {
    let rapidos = frase("se_venden_rapido", s, &[]).map(|x| normalizar(&x.0)).unwrap_or_default();
    rapidos.split([',', '\n']).map(str::trim).filter(|x| !x.is_empty()).any(|x| nombre.contains(&format!(" {x} ")))
}

/// Quedó en venir dentro de varios días y el carro se puede ir antes: se le ofrece apartarlo. Es la excepción (dueño, 22-dic): solo si se
/// le notan muchas ganas o es de los que se venden rápido, y una vez.
pub(crate) fn con_reserva(mut c: Contestacion, s: &Situacion) -> Contestacion {
    let Some((dia, _)) = c.cita else { return c };
    let (hoy, _) = s.ajustes.local(s.ahora);
    if dia - hoy < 2 || c.omitida.is_some() || s.historia.iter().filter_map(|l| l.texto.as_deref()).any(quiere_apartarlo) {
        return c;
    }
    let suyo = hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible");
    // El del que se habla o, si hay dos que se llaman igual, lo que se dijo de ellos.
    let nombre = suyo.map_or_else(|| s.historia.iter().take(12).filter_map(|l| l.texto.as_deref()).map(|t| format!(" {} ", normalizar(t))).collect(), |v| format!(" {} ", normalizar(&v.nombre)));
    let vuela = se_vende_rapido(s, &nombre);
    let de_lejos = crate::viaje::vive_lejos(s) || s.historia.iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).any(|t| detectar(t).contains(&Intencion::Viaje));
    if !(vuela || (suyo.is_some() && (s.interes >= interes::LISTO || de_lejos))) {
        return c;
    }
    if let Some((t, _)) = frase("ofrece_reserva", s, &[]) {
        c.texto = format!("{}\n\n{t}", c.texto);
    }
    c
}

/// «No, es automático», después de decirle que es manual: puede que el catálogo esté mal. Ni se discute ni se afirma: lo confirma el dueño.
pub(crate) fn nos_corrige(s: &Situacion) -> Option<Contestacion> {
    let suyos: Vec<&str> = hilo::de_ahora(s.historia).iter().rev().filter_map(|l| l.texto.as_deref()).collect();
    let t = format!(" {} ", limpiar(&suyos.join(" ")));
    let corto = t.split_whitespace().count() <= 7 && !suyos.iter().any(|t| t.contains('?'));
    let pide_otro = [" tiene ", " busco ", " quiero ", " alguno ", " algun ", " otro ", " hay ", " prefiero "].iter().any(|x| t.contains(x));
    if !corto || pide_otro {
        return None;
    }
    let dijimos: String = s.historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).map(|t| format!(" {} ", normalizar(t))).collect();
    let (manual, auto) = (dijimos.contains("manual"), dijimos.contains("automatic"));
    // «¿Automática o manual?», sin el signo: pregunta, no corrige.
    if t.contains(" automatic") && (t.contains(" manual") || t.contains(" mecanic")) {
        return None;
    }
    let dice = if manual && !auto && t.contains(" automatic") {
        ("automático", "manual")
    } else if auto && !manual && (t.contains(" manual") || t.contains(" mecanic")) {
        ("manual", "automático")
    } else {
        return None;
    };
    let v = hilo::el_de_ahora(s.historia, s.vehiculos)?;
    let (trato, _) = promesas::trato(s.historia);
    let (texto, gancho) = frase("nos_corrige", s, &[("{trato}", trato)]).filter(|x| !ya_escrita(&x.0, s))?;
    Some(Contestacion {
        texto,
        gancho,
        etapa: Some("interesado"),
        aviso: Some(format!("Falta un dato: dice que {} es {} y el catálogo dice {}", catalogo::hablado(v), dice.0, dice.1)),
        pregunta: Some((Some(v.id), format!("es {} o {}?", dice.0, dice.1))),
        ..Default::default()
    })
}

/// «Si ve uno por ahí me avisa», «cuando le llegue uno me escribe».
pub(crate) fn pide_que_le_avisen(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    let t = format!(" {} ", limpiar(&textos.join(" ")));
    let hay = |v: &[&str]| v.iter().any(|x| t.contains(x));
    let avise = hay(&[" me avisa", " me avise", " me escribe", " me escriba", " aviseme", " avisame", " me comunica", " me dice "]);
    let cuando_haya = hay(&[" le llegue", " te llegue", " llega ", " llegue ", " ves uno", " ve uno", " vea uno", " veas uno", " tenga uno", " tengas uno", " consiga", " haya uno", " salga uno", " aparezca", " uno asi ", " sepa de uno"]);
    // «Si ves alguno por ahí me avisas», «cuando tengas otro así me escribe».
    static CUANDO_HAYA: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(si|cuando|apenas|en cuanto)\b.{0,20}\b(ves|ve|vea|veas|llega|llegue|llegan|lleguen|tiene|tenga|tengas|hay|haya|sale|salga|consigue|consiga|consigas|aparece|sepa|sabe|trae|traiga)\b.{0,20}\b(uno|una|alguno|alguna|algun|otro|otra|algo|mas|asi)\b")
    });
    let cuando_haya = cuando_haya || CUANDO_HAYA.is_match(&t);
    if !((avise && cuando_haya) || (pide.is_empty() && crate::lectura::dice(textos, "avisa"))) || pide.iter().any(|i| matches!(i, Intencion::Cambio | Intencion::Vende | Intencion::Ubicacion | Intencion::Visita)) {
        return None;
    }
    let (trato, _) = promesas::trato(s.historia);
    let busca = crate::pedidos::que_busca(s, textos);
    let (texto, gancho) = match &busca {
        Some(b) => frase("te_aviso", s, &[("{modelo}", b), ("{trato}", trato)])?,
        None => frase("que_te_aviso", s, &[("{trato}", trato)])?,
    };
    Some(Contestacion { texto, gancho, calma: true, etapa: Some("interesado"), pedido: busca, ..Default::default() })
}

/// Mandó la foto de uno que no es de los nuestros. No se dice cuál es: se le dice que ese no está, y se le enseña lo que hay.
pub(crate) fn foto_ajena(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Dato, Disponible, Estado, Fotos, Interes, Negociable, Precio, Tecnico, Tipo};
    let claros = |i: &Intencion| matches!(i, Dato | Disponible | Estado | Fotos | Interes | Negociable | Precio | Tecnico | Tipo);
    if !pide.iter().any(claros) || !pide.iter().all(|i| i.es_social() || claros(i)) {
        return None;
    }
    let (trato, _) = promesas::trato(s.historia);
    let parecidos: Vec<i64> = catalogo::que_le_interesa(textos, None, s.vehiculos).into_iter().map(|x| x.0).filter(|v| v.estado == "disponible").take(3).map(|v| v.id).collect();
    // De ese modelo hay uno solo: puede ser justo ese, visto en un anuncio. Decirle «ese no lo tengo» era falso (un cliente real, 25-dic).
    let clave = match parecidos.len() { 0 => "foto_ajena", 1 => "foto_de_ese_modelo", _ => "foto_ajena_parecidos" };
    let (texto, gancho) = frase(clave, s, &[("{trato}", trato)]).filter(|x| !ya_escrita(&x.0, s))?;
    Some(Contestacion {
        texto,
        gancho,
        adjunto: (!parecidos.is_empty()).then_some(crate::flujos::Adjunto::Opciones(parecidos)),
        etapa: Some("interesado"),
        aviso: Some("Mandó la foto de un carro que no reconozco: revisa si es nuestro".into()),
        pedido: crate::pedidos::que_busca(s, textos).filter(|_| clave == "foto_ajena"),
        ..Default::default()
    })
}

/// Qué tan urgente es para el dueño: 3, vibra enseguida; 2, importante; 1, cuando pueda.
pub fn nivel(texto: &str) -> i16 {
    let t = normalizar(texto);
    let hay = |v: &[&str]| v.iter().any(|x| t.contains(x));
    if hay(&["viene ahora", "quiere venir hoy", "ya viene", "ya llego", "ofrece", "reservar", "molesto", "hablar con una persona", "fuera del horario de visitas", "que lo llames", "te va a llamar", "devuelvele la llamada", "encontro cerrado", "habla de un pago", "se lo lleva", "nadie le contesta", "comprobante", "le pase la cuenta", "se quiere llevar", "por llevarselo", "abonados", "el abono", "cuanto le falta"]) {
        3
    } else if hay(&["quiere venir", "vendra", "falta un dato", "rebaja", "insiste en el precio", "ya vino", "fotos del vehiculo", "parte de pago", "para el cambio", "quiere vender", "foto de un carro", "navidad", "feriado", "quiere un video", "parece caro", "llega un poco tarde", "le hallo algo"]) {
        2
    } else {
        1
    }
}

/// Cómo se le cuenta al dueño una visita acordada.
pub(crate) fn aviso_de_cita(s: &Situacion, dia: i64, minuto: Option<i32>, otros: &[i64]) -> String {
    let (hoy, _) = s.ajustes.local(s.ahora);
    let dias: Vec<String> = std::iter::once(&dia).chain(otros).map(|d| decir_dia(*d, hoy)).collect();
    let hora = minuto.map(|m| format!(" a las {}", decir_hora(m))).unwrap_or_default();
    // Los feriados de fecha fija: conviene que diga si ese día atiende.
    let feriado = std::iter::once(&dia).chain(otros).filter(|d| s.ajustes.especial(**d).is_none()).find_map(|d| match orbita_intenciones::cuando::fecha(*d) {
        (_, 12, 25) => Some("Navidad"),
        (_, 1, 1) => Some("Año Nuevo"),
        (_, 12, 24) => Some("Nochebuena"),
        (_, 12, 31) => Some("fin de año"),
        _ => None,
    });
    let confirmada = if s.ajustes.citas_solas { ", ya se lo confirmé" } else { "" };
    format!("Quiere venir {}{hora}{confirmada}{}", crate::flujos::o_juntos(&dias), feriado.map(|f| format!(". Es {f}: ¿atiendes ese día?")).unwrap_or_default())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_cuanto_ofrece() {
        for (t, es) in [
            ("la verdad unos 2700 mi estima que dice", Some(2700)),
            ("le doy 3 mil 200", Some(3200)),
            ("$3.500 en efectivo", Some(3500)),
            ("2.5 mil", Some(2500)),
            ("hay 1500", Some(1500)),
            ("tengo 2000", Some(2000)),
            ("el del 2010", None),
            ("189000 km", None),
            ("a las 10", None),
            ("3000 o 3500", None),
            ("hola", None),
        ] {
            assert_eq!(monto(t), es, "{t}");
        }
    }

    #[test]
    fn avisa_segun_la_urgencia() {
        for (t, n) in [("Viene ahora mismo: atiéndelo", 3), ("Ofrece $3.200 por el Megane", 3), ("Quiere venir el viernes 25", 2), ("Falta un dato: «es ex taxi?»", 2), ("No queda claro qué pide", 1)] {
            assert_eq!(nivel(t), n, "{t}");
        }
    }
}
