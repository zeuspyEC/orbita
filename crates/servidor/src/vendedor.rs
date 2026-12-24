//! Lo que un buen vendedor contesta aunque no lo diga el catálogo: quién vende, si es de fiar, cuál recomienda, si todavía lo tiene, si lo
//! espera, si lo llama. No se inventa nada: es lo que contesta el dueño, y cada frase se cambia en «Frases para llegar a la cita».

use std::sync::LazyLock;

use orbita_datos::catalogo::Vehiculo;
use orbita_datos::flujos::Linea;
use orbita_intenciones::cuando::{decir_dia, decir_hora, dias_que_nombra, fecha};
use orbita_intenciones::{Intencion, Regex, normalizar, patron, vendedor as pregunta};

use crate::flujos::{Adjunto, Contestacion, Situacion, frase, por_ofrecer, saludando, ya_escrita};
use crate::{catalogo, directo, hilo, negociar, promesas, recomendar};

/// Un caso, si es de estos. Va antes que las reglas: lo que aquí se reconoce es una pregunta concreta.
pub(crate) fn contestar(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    encontro_cerrado(s, textos)
        .or_else(|| como_esta(s, textos, pide))
        .or_else(|| paga(s, textos))
        .or_else(|| llegando(s, textos, pide))
        .or_else(|| cierra(s, textos, pide))
        .or_else(|| ya_lo_vio(s, textos, pide))
        .or_else(|| quien_es(s, textos, pide))
        .or_else(|| sigue_aqui(s, textos, pide))
        .or_else(|| atiende_esos_dias(s, textos, pide))
        .or_else(|| quien_vende(s, textos, pide))
        .or_else(|| es_de_fiar(s, textos, pide))
        .or_else(|| ofrece_y_viene(s, textos, pide))
        .or_else(|| cual_recomienda(s, textos, pide))
        .or_else(|| parecidos(s, textos, pide))
        .or_else(|| para_quien(s, textos, pide))
        .or_else(|| no_le_gusto(s, textos, pide))
        .or_else(|| video(s, textos, pide))
        .or_else(|| quien_paga_la_matricula(s, textos, pide))
        // Si es su primer mensaje o saludó, primero se le saluda.
        .map(|c| Contestacion { texto: saludando(s, textos, &c.texto), ..c })
}

fn alguno(textos: &[&str], es: fn(&str) -> bool) -> bool {
    textos.iter().any(|t| es(t))
}

/// Además de lo suyo, solo pide cosas de estas.
fn solo(pide: &[Intencion], v: &[Intencion]) -> bool {
    pide.iter().all(|i| i.es_social() || v.contains(i))
}

fn di(s: &Situacion, clave: &str, mas: &[(&str, &str)]) -> Option<Contestacion> {
    let datos: Vec<(&str, &str)> = std::iter::once(("{trato}", promesas::trato(s.historia).0)).chain(mas.iter().copied()).collect();
    let (texto, gancho) = frase(clave, s, &datos).filter(|x| !ya_escrita(&x.0, s))?;
    Some(Contestacion { texto, gancho, etapa: Some("interesado"), ..Default::default() })
}

/// El único del que se habla, si se sabe cuál.
fn suyo<'a>(s: &Situacion<'a>, textos: &[&str]) -> Option<&'a Vehiculo> {
    if let [v] = directo::de_cuales(s, textos)[..] { Some(v) } else { None }
}

/// El día de la visita, si todavía no pasa: cómo se dice y si es hoy.
fn dia_acordado(s: &Situacion) -> Option<(String, bool)> {
    let (hoy, _) = s.ajustes.local(s.ahora);
    let dia = s.ajustes.local(s.cita?.0).0;
    (dia >= hoy).then(|| (decir_dia(dia, hoy), dia == hoy))
}

/// «Ayer pasé y estaba cerrado»: se le pide disculpas y se le espera otro día. El dueño se entera enseguida.
fn encontro_cerrado(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    if !alguno(textos, pregunta::encontro_cerrado) {
        return None;
    }
    Some(Contestacion { etapa: Some("negociando"), aviso: Some("Dice que vino y encontró cerrado".into()), ..di(s, "estaba_cerrado", &[])? })
}

/// «Pero usted me dijo que tenía fuga»: lo que el dueño contó de un carro no se tapa ni se discute. Si ya consta, se dice, a él y a quien pregunte
/// cómo está; si no, se le da la razón y se le pregunta al dueño. Antes se le repetía la ficha (un cliente real, 23-dic).
fn como_esta(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    let recuerda = textos.iter().find(|t| pregunta::nos_recuerda(t)).copied();
    if recuerda.is_none() && !pide.contains(&Intencion::Estado) && !alguno(textos, pregunta::de_fallas) {
        return None;
    }
    let v = suyo(s, textos);
    if let Some(r) = v.and_then(|v| s.saberes.iter().find(|x| x.vehiculo == Some(v.id) && (pregunta::de_fallas(&x.pregunta) || pregunta::de_fallas(&x.respuesta)))) {
        return di(s, "estado_sabido", &[("{dato}", r.respuesta.trim().trim_end_matches('.'))]);
    }
    // Lo recordó hace un momento y sigue preguntando por lo mismo, si nadie se lo ha explicado todavía: un audio, o algo más que un par de palabras.
    let explicado = |l: &Linea| l.propio && (l.tipo == "audio" || l.texto.as_deref().is_some_and(|t| t.split_whitespace().count() > 12 && !t.contains('?')));
    let hace_poco = || {
        let hasta = s.historia.iter().take(16).take_while(|l| !explicado(l));
        hasta.filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).any(pregunta::nos_recuerda).then(|| textos.join(" · "))
    };
    let que = recuerda.map(str::to_owned).or_else(hace_poco)?;
    let c = di(s, "nos_recuerda", &[]).unwrap_or_else(|| crate::flujos::omitir("Ya se le dijo que se le confirma"));
    Some(Contestacion { aviso: Some(format!("Te recuerda algo que le dijiste: «{que}»")), pregunta: Some((v.map(|v| v.id), que)), ..c })
}

/// Pide una cuenta o dice que ya pagó. Por chat no se dan cuentas ni se confirma un pago: se le dice que lo ve el dueño y se le avisa ya.
fn paga(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    const AYUDA: &str = "Habla de un pago o de una cuenta: contéstale tú";
    if !alguno(textos, pregunta::habla_de_pago) {
        return None;
    }
    Some(di(s, "pago_lo_veo", &[]).map_or_else(|| crate::flujos::dudar(AYUDA), |c| Contestacion { ayuda: Some(AYUDA.into()), entrega: true, etapa: Some("negociando"), ..c }))
}

/// «Me lo llevo»: se decidió. Se le espera en el patio, con los papeles, y el dueño se entera enseguida.
fn cierra(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Contado, Dia, Disponible, Interes, Negociable, Oferta, Visita};
    if !alguno(textos, pregunta::se_lo_lleva) || !solo(pide, &[Contado, Dia, Disponible, Interes, Negociable, Oferta, Visita]) {
        return None;
    }
    let de_cual = suyo(s, textos).map(|v| format!(" {}", catalogo::hablado(v))).unwrap_or_default();
    let dia = crate::flujos::poner_dia(s, textos).filter(|d| d.cita.is_some());
    let c = di(s, if dia.is_some() || s.cita.is_some() { "se_lo_lleva_ese_dia" } else { "se_lo_lleva" }, &[])?;
    let texto = dia.as_ref().map_or_else(|| c.texto.clone(), |d| format!("{}\n\n{}", c.texto, d.texto));
    Some(Contestacion { texto, cita: dia.and_then(|d| d.cita), etapa: Some("negociando"), aviso: Some(format!("Dice que se lo lleva{de_cual}: atiéndelo tú")), ..c })
}

/// «Ayer fui a ver el Forsa»: ya estuvo aquí. No se le presenta el carro otra vez: qué le pareció. Y si su mecánico le halló algo, eso se
/// conversa en el precio.
fn ya_lo_vio(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Disponible, Estado, Interes, Negociable, Precio, Tecnico, Visita};
    if alguno(textos, pregunta::le_hallo_algo) && solo(pide, &[Disponible, Estado, Interes, Negociable, Precio, Tecnico]) {
        let que = textos.iter().find(|t| pregunta::le_hallo_algo(t)).copied().unwrap_or_default();
        return Some(Contestacion { etapa: Some("negociando"), aviso: Some(format!("Le halló algo al carro: «{que}»")), ..di(s, "le_hallo_algo", &[])? });
    }
    if !alguno(textos, pregunta::ya_lo_vio) || !solo(pide, &[Disponible, Interes, Visita]) || textos.iter().any(|t| t.contains('?')) {
        return None;
    }
    Some(Contestacion { etapa: Some("negociando"), vino: true, aviso: Some("Dice que ya vino al patio: revisa quién lo atendió".into()), ..di(s, "ya_vino", &[])? })
}

/// «No recuerdo haber escrito»: de qué se le escribe. «Número equivocado»: se le pide disculpas y no se insiste.
fn quien_es(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    if !solo(pide, &[Intencion::Descarte]) {
        return None;
    }
    if alguno(textos, pregunta::equivocado) {
        return Some(Contestacion { calma: true, etapa: Some("descartado"), ..di(s, "equivocado", &[])? });
    }
    if alguno(textos, pregunta::no_se_acuerda) { di(s, "aclara", &[]) } else { None }
}

/// «Ya lo vi, está muy oxidado»: ese no. Y lo que se contesta con una línea: si son usados, y que su esposo le escribe.
fn no_le_gusto(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Despues, Disponible, Estado, Interes, Prueba, Tecnico, Tipo};
    if !solo(pide, &[Despues, Disponible, Estado, Interes, Prueba, Tecnico, Tipo]) {
        return None;
    }
    // «No me convencen, una camioneta necesito»: ya dijo qué quiere; se le enseña.
    if alguno(textos, pregunta::no_le_gusto) && !pide.contains(&Tipo) {
        return di(s, "no_le_interesa", &[]);
    }
    if alguno(textos, pregunta::pregunta_si_es_usado) {
        return di(s, "son_usados", &[]);
    }
    if alguno(textos, pregunta::quiere_probarlo) {
        return di(s, "se_puede_probar", &[]);
    }
    if alguno(textos, pregunta::le_escribe_otro) {
        return Some(Contestacion { calma: true, ..di(s, "agradece", &[])? });
    }
    // «El segundo», entre muchas fotos: no se adivina cuál.
    let perdido = pide.is_empty() && hilo::el_de_ahora(s.historia, s.vehiculos).is_none() && hilo::mostrados(s.historia, s.vehiculos).len() != 2;
    if perdido && textos.last().is_some_and(|t| pregunta::senala_uno(t)) { di(s, "cual_dices", &[]) } else { None }
}

/// «Voy a llegar un poquito tarde», el día que quedó en venir. Repetirle la dirección no contesta.
fn llegando(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    let (_, hoy) = dia_acordado(s)?;
    if !hoy || !alguno(textos, pregunta::llega_tarde) || !solo(pide, &[Intencion::Dia, Intencion::Visita, Intencion::Despues, Intencion::Horario]) {
        return None;
    }
    Some(Contestacion { etapa: Some("negociando"), aviso: Some("Viene hoy y avisa que llega un poco tarde".into()), ..di(s, "llega_tarde", &[])? })
}

/// «¿Seguro lo tiene todavía? Para no ir en vano»: ya quedó en venir. Se le confirma, sin mandarle todo de nuevo.
fn sigue_aqui(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    if !alguno(textos, pregunta::sigue_ahi) || !solo(pide, &[Intencion::Disponible, Intencion::Dia, Intencion::Visita, Intencion::Interes]) {
        return None;
    }
    // Si ya no está, lo que sigue es ofrecerle otro: eso lo dice el camino de siempre.
    hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible")?;
    let (dia, _) = dia_acordado(s)?;
    di(s, "sigue_aqui", &[("{dia}", &dia)])
}

/// «¿Qué horario tienen el sábado y el domingo?», «¿atienden el domingo?»: se le contesta de esos días y se le espera. Un feriado lo
/// decide el dueño.
fn atiende_esos_dias(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Dia, Disponible, Horario, Interes, Visita};
    let t = normalizar(&textos.join(" "));
    if !pide.contains(&Horario) || !solo(pide, &[Dia, Disponible, Horario, Interes, Visita]) || crate::flujos::piensa_venir(&t) {
        return None;
    }
    let (hoy, ahora) = s.ajustes.local(s.ahora);
    let dias = dias_que_nombra(&t, hoy);
    // Un día que el dueño cerró, o preguntar el horario justo hoy que no se atiende.
    if let Some((texto, gancho)) = dias.iter().copied().chain(dias.is_empty().then_some(hoy)).find_map(|d| crate::flujos::cerrado(s, d)).filter(|x| !ya_escrita(&x.0, s)) {
        return Some(Contestacion { texto, gancho, etapa: Some("interesado"), ..Default::default() });
    }
    if dias.is_empty() || dias.iter().any(|d| !s.ajustes.abre(*d) || (*d == hoy && ahora + 60 >= s.ajustes.visitas(*d).1)) {
        return None;
    }
    // Un feriado que todavía no dijo si atiende.
    if let Some(d) = dias.iter().find(|d| s.ajustes.especial(**d).is_none() && matches!(fecha(**d), (_, 12, 24 | 25 | 31) | (_, 1, 1))) {
        // Con su fecha: «mañana», guardado hoy, sería otro día mañana.
        let (_, mes, n) = fecha(*d);
        let ese = format!("{n} de {}", if mes == 1 { "enero" } else { "diciembre" });
        // Si ya dijo si atiende ese día, se contesta eso.
        if let Some(x) = s.saberes.iter().find(|x| x.vehiculo.is_none() && x.pregunta.contains(&ese)) {
            return Some(Contestacion { texto: x.respuesta.clone(), etapa: Some("interesado"), ..Default::default() });
        }
        return Some(Contestacion { pregunta: Some((None, format!("Atienden el {ese}?"))), aviso: Some(format!("Pregunta si atiendes el {ese}, que es feriado")), ..di(s, "dato_confirmo", &[])? });
    }
    let dichos: Vec<String> = dias.iter().map(|d| decir_dia(*d, hoy)).collect();
    let dias = match dichos.split_last() {
        Some((ultimo, antes)) if !antes.is_empty() => format!("{} y {ultimo}", antes.join(", ")),
        _ => dichos.concat(),
    };
    // Si uno cierra antes, la hora de ese día.
    let (abre, cierra) = dias_que_nombra(&t, hoy).iter().map(|d| s.ajustes.visitas(*d)).reduce(|a, b| (a.0.max(b.0), a.1.min(b.1))).unwrap_or((s.ajustes.citas_desde, s.ajustes.citas_hasta));
    di(s, if dichos.len() == 1 { "atiendo_ese_dia" } else { "atiendo_esos_dias" }, &[("{dias}", &dias), ("{abre}", &decir_hora(abre)), ("{cierra}", &decir_hora(cierra))])
}

/// «¿Usted es el dueño o es patio?», «¿por qué lo vende?».
fn quien_vende(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Disponible, Interes, Papeles, Vende};
    if !alguno(textos, pregunta::quien_vende) || !solo(pide, &[Papeles, Interes, Disponible, Vende]) {
        return None;
    }
    di(s, "es_patio", &[])
}

/// «¿No es estafa?», «¿los precios son de verdad?».
fn es_de_fiar(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Disponible, Estado, Garantia, Interes, Papeles, Precio};
    if !solo(pide, &[Disponible, Estado, Garantia, Interes, Papeles, Precio]) {
        return None;
    }
    if alguno(textos, pregunta::precio_real) {
        return di(s, "precio_real", &[]);
    }
    if alguno(textos, pregunta::desconfia) { di(s, "es_de_fiar", &[]) } else { None }
}

/// «2.700 y voy hoy mismo»: pone precio y día. Contestarle solo el día parecería que se acepta el precio.
fn ofrece_y_viene(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Dia, Interes, Negociable, Oferta, Precio, Presupuesto, Visita};
    // «Le doy 2.500 y me lo llevo hoy» también pone día.
    let pone_dia = pide.iter().any(|i| matches!(i, Dia | Visita)) || (normalizar(&textos.join(" ")).contains("me lo llevo") && !dias_que_nombra(&normalizar(&textos.join(" ")), 0).is_empty());
    if s.cita.is_some() || !pone_dia || !solo(pide, &[Dia, Interes, Negociable, Oferta, Precio, Presupuesto, Visita]) {
        return None;
    }
    let v = suyo(s, textos)?;
    let precio = v.precio?;
    let ofrece = negociar::monto(&normalizar(&textos.join(" "))).filter(|m| m * 2 >= precio && *m < precio)?;
    let dia = crate::flujos::poner_dia(s, textos)?;
    let clave = if negociar::cierra_con(s, precio, ofrece) { "oferta_y_viene" } else { "oferta_baja_y_viene" };
    let (primero, _) = frase(clave, s, &[("{trato}", promesas::trato(s.historia).0)])?;
    Some(Contestacion {
        texto: format!("{primero}\n\n{}", dia.texto),
        cita: dia.cita,
        etapa: Some("negociando"),
        aviso: Some(format!("Ofrece ${} por {}, que está en ${}, y quiere venir", catalogo::miles(ofrece), catalogo::hablado(v), catalogo::miles(precio))),
        ..Default::default()
    })
}

/// «¿Cuál me recomienda?»: de los que vio, lo de cada uno; si no vio ninguno, los que le alcanzan; y si no se sabe, se le pregunta.
fn cual_recomienda(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Catalogo, Disponible, Interes, Tipo};
    if !alguno(textos, pregunta::pide_consejo) || !solo(pide, &[Catalogo, Disponible, Interes, Tipo]) {
        return None;
    }
    let mut vistos: Vec<&Vehiculo> = catalogo::que_le_interesa(textos, None, s.vehiculos).into_iter().map(|x| x.0).collect();
    if vistos.len() < 2 {
        vistos = hilo::mostrados(s.historia, s.vehiculos);
    }
    vistos.retain(|v| v.estado == "disponible");
    if (2..=3).contains(&vistos.len()) {
        let datos = vistos.iter().map(|v| crate::flujos::en_una_linea(v)).collect::<Vec<_>>().join("\n");
        return di(s, "cual_recomiendo", &[("{datos}", &datos)]);
    }
    // Vio muchos: de esos, los dos más nuevos; con el mismo año, el que menos debe. Es una razón que él puede comprobar.
    if vistos.len() > 3 {
        let debe = |v: &Vehiculo| v.matricula.as_deref().and_then(|m| m.split_once("Debe $")).map_or(0, |x| x.1.chars().take_while(|c| c.is_ascii_digit() || *c == '.').filter(char::is_ascii_digit).collect::<String>().parse::<i64>().unwrap_or(0));
        vistos.sort_by_key(|v| (std::cmp::Reverse(v.anio), debe(v)));
        let datos = vistos.iter().take(2).map(|v| crate::flujos::en_una_linea(v)).collect::<Vec<_>>().join("\n");
        return di(s, "recomiendo_nuevos", &[("{datos}", &datos)]);
    }
    segun_presupuesto(s, "tengo_estos").or_else(|| di(s, "que_recomiendo", &[]))
}

/// Los que le alcanzan con lo que ya dijo que tiene.
fn segun_presupuesto(s: &Situacion, clave: &str) -> Option<Contestacion> {
    let tiene = recomendar::gusto(s.historia).dinero.and_then(|d| d.max.or(d.min)).map(i64::from)?;
    let van = por_ofrecer(s, tiene * 11 / 10, false);
    (!van.is_empty()).then(|| di(s, clave, &[]).map(|c| Contestacion { adjunto: Some(Adjunto::Opciones(van)), ..c }))?
}

/// «¿Qué otro tiene parecido?»: los que se parecen al que mira, no el catálogo entero.
fn parecidos(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Catalogo, Disponible, Interes, Precio, Tipo};
    if !alguno(textos, pregunta::pide_parecidos) || !solo(pide, &[Catalogo, Disponible, Interes, Precio, Tipo]) {
        return None;
    }
    let de = catalogo::que_le_interesa(textos, None, s.vehiculos).first().map(|x| x.0).or_else(|| hilo::el_de_ahora(s.historia, s.vehiculos))?;
    let van: Vec<i64> = catalogo::similares(de, s.vehiculos).iter().map(|v| v.id).collect();
    if van.is_empty() {
        return None;
    }
    Some(Contestacion { adjunto: Some(Adjunto::Opciones(van)), ..di(s, "parecidos", &[])? })
}

/// «Es para mi hija que está aprendiendo», «algo para trabajar»: cuenta para qué lo quiere y falta saber con cuánto cuenta.
fn para_quien(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Catalogo, Interes, Prueba, Tipo};
    // «Está aprendiendo a manejar» no pide una prueba de manejo.
    if !alguno(textos, pregunta::para_quien) || !solo(pide, &[Catalogo, Interes, Prueba, Tipo]) || orbita_intenciones::presupuesto(&normalizar(&textos.join(" "))).is_some() {
        return None;
    }
    if catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty() && hilo::el_de_ahora(s.historia, s.vehiculos).is_none() {
        return segun_presupuesto(s, "tengo_estos").or_else(|| di(s, "para_que", &[]));
    }
    if s.cita.is_some() { None } else { di(s, "para_alguien", &[]) }
}

/// «¿Tiene un videíto?»: lo graba el dueño. Las fotos van enseguida, si no las tiene ya.
fn video(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Disponible, Estado, Fotos, Interes};
    if !alguno(textos, pregunta::pide_video) || !solo(pide, &[Disponible, Estado, Fotos, Interes]) {
        return None;
    }
    let v = suyo(s, textos).filter(|v| v.estado == "disponible")?;
    let (_, minuto) = s.ajustes.local(s.ahora);
    let cuando = match minuto {
        m if m < s.ajustes.citas_desde => "en la mañana",
        m if m < s.ajustes.citas_hasta => "ahorita",
        _ => "mañana temprano",
    };
    let c = di(s, "video", &[("{cuando}", cuando)])?;
    let dado = [Adjunto::Vehiculo(v.id), Adjunto::Fotos(vec![v.id])].iter().any(|a| s.dichos.contains(&crate::flujos::nombre(a, s.vehiculos)));
    let con_fotos = !dado && !v.fotos.is_empty();
    let texto = if con_fotos { c.texto } else { c.texto.split("\n\n").next().unwrap_or_default().to_owned() };
    Some(Contestacion {
        texto,
        adjunto: con_fotos.then(|| Adjunto::Fotos(vec![v.id])),
        aviso: Some(format!("Quiere un video de {}: grábalo y mándaselo", catalogo::hablado(v))),
        ..c
    })
}

/// «¿Y la matrícula quién la paga?»: lo que debe ese y que va aparte, como lo dice su ficha.
fn quien_paga_la_matricula(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    static QUIEN: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\bquien (la |lo |las |los |me la )?(paga|pagaria|cubre|cancela|asume)\b|\b(la|lo|las|los) (pago|pagaria|cancelo) yo\b|\b(la|lo|las|los) (paga|pagan|cubren) (usted|ustedes|ud)\b|\b(me toca|tengo que|tendria que|debo) (pagar|cancelar)\b|\b(dan|da|entregan|entrega|vende|venden) (el (carr\w+|auto|vehiculo) )?al dia\b|\bcorre por (mi|su|cuenta)\b")
    });
    let t = normalizar(&textos.join(" "));
    if !pide.contains(&Intencion::Deuda) || !QUIEN.is_match(&t) || !solo(pide, &[Intencion::Deuda, Intencion::Papeles, Intencion::Precio]) {
        return None;
    }
    let m = suyo(s, textos)?.matricula.as_deref()?.trim().trim_end_matches('.').to_owned();
    // «Matrícula pagada hasta 2025. Debe $119, que se pagan aparte»: su ficha ya contesta quién.
    let clave = if m.contains("No tiene valores pendientes") { "matricula_al_dia" } else if m.contains("aparte") { "matricula_aparte" } else { return None };
    di(s, clave, &[("{matricula}", &m)])
}

/// «¿Me puede llamar?», «¿a qué número le llamo?»: se le contesta enseguida y se le avisa al dueño con urgencia.
pub(crate) fn llamada(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    if alguno(textos, pregunta::a_que_numero) {
        return Some(Contestacion { aviso: Some("Te va a llamar: ya viene interesado".into()), ..di(s, "este_numero", &[])? });
    }
    if !alguno(textos, pregunta::pide_llamada) {
        return None;
    }
    let (_, minuto) = s.ajustes.local(s.ahora);
    let cuando = match minuto / 60 {
        0..8 => "en la mañana",
        8..20 => "en un momento",
        _ => "mañana temprano",
    };
    Some(Contestacion { etapa: Some("negociando"), aviso: Some("Pide que lo llames: ofrécele la llamada".into()), ..di(s, "te_llamo", &[("{cuando}", cuando)])? })
}

/// «Lo converso con mi esposa»: se le da su tiempo y se invita a los dos, una vez.
pub(crate) fn lo_consulta(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    if !alguno(textos, pregunta::lo_consulta) || !solo(pide, &[Intencion::Despues, Intencion::Interes]) || textos.iter().any(|t| t.contains('?')) {
        return None;
    }
    Some(Contestacion { calma: true, ..di(s, "lo_consulta", &[])? })
}
