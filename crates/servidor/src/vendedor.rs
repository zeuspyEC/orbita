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
        .or_else(|| las_manda_el(s, textos, pide))
        .or_else(|| foto_de_eso(s, textos))
        .or_else(|| mas_de_esas(s, textos))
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
        .or_else(|| por_dentro(s, textos, pide))
        .or_else(|| parecidos(s, textos, pide))
        .or_else(|| para_quien(s, textos, pide))
        .or_else(|| no_le_gusto(s, textos, pide))
        .or_else(|| ve_un_dano(s, textos, pide))
        .or_else(|| video(s, textos, pide))
        .or_else(|| quien_paga_la_matricula(s, textos, pide))
        // Si es su primer mensaje o saludó, primero se le saluda.
        .map(|c| Contestacion { texto: saludando(s, textos, &c.texto), ..c })
}

/// «¿Le mando fotos?», hablando de lo suyo: que sí, y lo que hace falta para decirle cuánto. Se entendía que pedía las del nuestro (simulacro del 24-dic).
fn las_manda_el(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Cambio, Fotos, Interes, Vende};
    if !alguno(textos, pregunta::las_manda_el) || !solo(pide, &[Cambio, Fotos, Interes, Vende]) {
        return None;
    }
    di(s, "manda_sus_fotos", &[]).map(|c| Contestacion { etapa: Some("negociando"), ..c })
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
    // «Trabajo de lunes a sábado, ¿los domingos atienden?»: pregunta por el domingo, no por los días en que trabaja (simulacro del 24-dic).
    let del_horario: Vec<&str> = t.split([',', ';', '.']).filter(|p| ["atien", "abre", "abier", "cierran", "horario", "trabajan", "labor"].iter().any(|x| p.contains(x))).collect();
    let t = if del_horario.iter().any(|p| !dias_que_nombra(p, hoy).is_empty()) { del_horario.join(", ") } else { t };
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
    if !solo(pide, &[Disponible, Estado, Garantia, Interes, Intencion::Queja, Papeles, Precio]) || pide.contains(&Intencion::Queja) && !alguno(textos, pregunta::desconfia) {
        return None;
    }
    if alguno(textos, pregunta::precio_real) {
        return di(s, "precio_real", &[]);
    }
    let c = di(s, "es_de_fiar", &[]).filter(|_| alguno(textos, pregunta::desconfia))?;
    // «Tengo más ventas por clientes que me han referido»: lo que da confianza de verdad, si el dueño lo escribió.
    let mas = frase("cliente_referido", s, &[]).filter(|x| !ya_escrita(&x.0, s));
    Some(Contestacion { texto: mas.map_or(c.texto.clone(), |m| format!("{}\n\n{}", m.0, c.texto)), ..c })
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
    let cierra = negociar::cierra_con(s, v, ofrece);
    let clave = if cierra { "oferta_y_viene" } else { "oferta_baja_y_viene" };
    let (primero, _) = frase(clave, s, &[("{trato}", promesas::trato(s.historia).0)])?;
    Some(Contestacion {
        texto: format!("{primero}\n\n{}", dia.texto),
        cita: dia.cita,
        etapa: Some("negociando"),
        aviso: Some(format!("Ofrece ${} por {}, que está en ${}, y quiere venir", catalogo::miles(ofrece), catalogo::hablado(v), catalogo::miles(precio))),
        rebaja: cierra.then_some((v.id, ofrece)).filter(|(_, m)| v.dejado.is_none_or(|d| *m < d)),
        ..Default::default()
    })
}

/// «¿Cuál me recomienda?»: de los que vio, lo de cada uno; si no vio ninguno, los que le alcanzan; y si no se sabe, se le pregunta.
fn cual_recomienda(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Catalogo, Disponible, Interes, Tipo};
    // «Tengo 4 mil, mi esposa quiere automático y yo manual por los repuestos, ¿usted qué me aconseja?»: lo demás es lo que cuenta para que se le aconseje.
    let cuenta = |i: &Intencion| matches!(i, Intencion::Dato | Intencion::Presupuesto) && textos.iter().any(|t| ["aconsej", "recomien"].iter().any(|x| normalizar(t).contains(x)));
    let sin_eso: Vec<Intencion> = pide.iter().copied().filter(|i| !cuenta(i)).collect();
    if !(alguno(textos, pregunta::pide_consejo) || pide.is_empty() && crate::lectura::dice(textos, "consejo")) || !solo(&sin_eso, &[Catalogo, Disponible, Intencion::Estado, Interes, Intencion::Tecnico, Tipo]) {
        return None;
    }
    if let Some(c) = crate::seguido::algo_mas_grande(s, textos) {
        return Some(Contestacion { texto: crate::flujos::saludando(s, textos, &c.texto), ..c });
    }
    let mut vistos: Vec<&Vehiculo> = catalogo::que_le_interesa(&textos.iter().rev().copied().collect::<Vec<_>>(), None, s.vehiculos).into_iter().map(|x| x.0).collect();
    // «¿El Sentra es bueno?»: de ese, aunque se le acaben de mostrar otros. «¿O es mejor el Corsa?» sí compara con los que vio.
    let junto = normalizar(&textos.join(" "));
    let compara = ["mejor", "cual", " o ", "entre"].iter().any(|x| junto.contains(x));
    if vistos.is_empty() || vistos.len() == 1 && compara {
        vistos = hilo::mostrados(s.historia, s.vehiculos);
    }
    vistos.retain(|v| v.estado == "disponible");
    if vistos.is_empty() {
        vistos.extend(hilo::el_de_ahora(s.historia, s.vehiculos).filter(|v| v.estado == "disponible"));
    }
    let vistos = catalogo::cada_uno(textos, vistos);
    // «¿Qué opina de la vida?» no habla de un carro.
    let t = format!(" {} ", orbita_intenciones::limpiar(&textos.join(" ")));
    let de_carros = !catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty()
        || [" ese ", " esa ", " este ", " esta ", " esos ", " estos ", " carr", " auto", " vehiculo", " cual ", " que tal ", " recom", " aconsej", " opcion"].iter().any(|x| t.contains(x));
    if !de_carros {
        return None;
    }
    if let Some(c) = sincero(s, &vistos) {
        return Some(c);
    }
    // «¿Cuál me recomienda para uber?»: ya dijo para qué. Van los que se venden rápido, que son los comerciales.
    if vistos.is_empty()
        && let Some(que) = textos.iter().find_map(|t| pregunta::para_que_lo_quiere(t))
    {
        let mut van: Vec<&Vehiculo> = s.vehiculos.iter().filter(|v| v.estado == "disponible" && !v.moto && negociar::se_vende_rapido(s, &format!(" {} ", normalizar(&v.nombre)))).collect();
        van.sort_by_key(|v| std::cmp::Reverse(v.anio));
        van.truncate(4);
        if !van.is_empty()
            && que != "el campo"
            && let Some(c) = di(s, "para_que_lo_quiere", &[("{para_que}", que)])
        {
            return Some(Contestacion { adjunto: Some(Adjunto::Opciones(van.iter().map(|v| v.id).collect())), ..c });
        }
    }
    if (2..=3).contains(&vistos.len()) {
        let datos = vistos.iter().map(|v| crate::flujos::en_una_linea(v)).collect::<Vec<_>>().join("\n");
        return di(s, "cual_recomiendo", &[("{datos}", &datos)]);
    }
    let mut vistos = vistos;
    // Vio muchos: de esos, los dos más nuevos; con el mismo año, el que menos debe. Es una razón que él puede comprobar.
    if vistos.len() > 3 {
        let debe = |v: &Vehiculo| v.matricula.as_deref().and_then(|m| m.split_once("Debe $")).map_or(0, |x| x.1.chars().take_while(|c| c.is_ascii_digit() || *c == '.').filter(char::is_ascii_digit).collect::<String>().parse::<i64>().unwrap_or(0));
        vistos.sort_by_key(|v| (std::cmp::Reverse(v.anio), debe(v)));
        let datos = vistos.iter().take(2).map(|v| crate::flujos::en_una_linea(v)).collect::<Vec<_>>().join("\n");
        return di(s, "recomiendo_nuevos", &[("{datos}", &datos)]);
    }
    segun_presupuesto(s, "tengo_estos").or_else(|| di(s, "que_recomiendo", &[]))
}

/// «Usted como asesor, ¿es buen auto o es mejor el Corsa?» El dueño contestó: «siendo bien sincero, mejor el Corsa: es más comercial, cuando quiera venderlo se lo
/// compran, y aquí a un año me lo da en parte de pago» (24-dic). Se dice cuál y por qué, con una razón cierta; «depende para qué lo necesitas» no aconseja.
fn sincero(s: &Situacion, vistos: &[&Vehiculo]) -> Option<Contestacion> {
    if vistos.is_empty() || vistos.len() > 3 {
        return None;
    }
    let vuela = |v: &Vehiculo| negociar::se_vende_rapido(s, &format!(" {} ", normalizar(&v.nombre)));
    let debe = |v: &Vehiculo| v.matricula.as_deref().and_then(|m| m.split_once("Debe $")).map_or(0, |x| x.1.chars().take_while(|c| c.is_ascii_digit() || *c == '.').filter(char::is_ascii_digit).collect::<String>().parse::<i64>().unwrap_or(0));
    // Lo de recibírselo en un año solo si el dueño lo escribió, y solo con los que se venden rápido.
    let en_un_ano = |t: String, v: &Vehiculo| match frase("en_un_ano", s, &[]).filter(|x| vuela(v) && !ya_escrita(&x.0, s)) {
        Some((mas, _)) => format!("{t}\n\n{mas}"),
        None => t,
    };
    if let [uno] = vistos {
        let c = di(s, if vuela(uno) { "buen_carro" } else { "buen_carro_otro" }, &[])?;
        return Some(Contestacion { texto: en_un_ano(c.texto.clone(), uno), etapa: Some("negociando"), ..c });
    }
    let rapidos: Vec<&Vehiculo> = vistos.iter().copied().filter(|v| vuela(v)).collect();
    let otros: Vec<&Vehiculo> = s.vehiculos.iter().filter(|v| v.estado == "disponible").collect();
    let nombre = |v: &Vehiculo| catalogo::conversado(v, &otros);
    let lento = vistos.iter().find(|v| !vuela(v));
    if let (Some(otro), Some(mejor)) = (lento, rapidos.iter().copied().min_by_key(|v| (debe(v), v.precio))) {
        let c = di(s, "mejor_ese", &[("{el_vehiculo}", &nombre(mejor)), ("{el_otro}", &nombre(otro))])?;
        return Some(Contestacion { texto: en_un_ano(c.texto.clone(), mejor), etapa: Some("negociando"), ..c });
    }
    // Ninguno se vende más que el otro: el más nuevo, el que menos debe o el más barato, lo primero que los distinga.
    let mejor = vistos.iter().copied().max_by_key(|v| (v.anio, std::cmp::Reverse(debe(v)), std::cmp::Reverse(v.precio)))?;
    let resto: Vec<&Vehiculo> = vistos.iter().copied().filter(|v| v.id != mejor.id).collect();
    let razon = if resto.iter().all(|v| mejor.anio.unwrap_or(0) >= v.anio.unwrap_or(0) + 2) {
        "es más nuevo"
    } else if resto.iter().all(|v| debe(v) >= debe(mejor) + 80) {
        "debe menos de matrícula"
    } else if resto.iter().all(|v| v.precio.unwrap_or(0) >= mejor.precio.unwrap_or(i64::MAX)) {
        "te sale más económico"
    } else {
        return None;
    };
    di(s, "yo_me_iria", &[("{el_vehiculo}", &nombre(mejor)), ("{razon}", razon)]).map(|c| Contestacion { etapa: Some("negociando"), ..c })
}

/// «Una foto de lo interno»: la toma el dueño en ese momento, y se le dice que ya va (así lo hizo él, 24-dic).
fn por_dentro(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Disponible, Estado, Fotos, Interes, Tecnico, Visita};
    // «Quiero ver el Corsa por dentro» pide la foto; «voy a verlo por dentro» dice que viene.
    let viene = pide.contains(&Visita) && textos.iter().any(|t| { let t = format!(" {} ", orbita_intenciones::limpiar(t)); [" voy ", " ir ", " paso ", " pasar ", " vamos ", " iria ", " visit"].iter().any(|x| t.contains(x)) });
    if viene || !(alguno(textos, pregunta::pide_verlo_por_dentro) || pide.is_empty() && crate::lectura::dice(textos, "interior")) || !solo(pide, &[Disponible, Estado, Fotos, Interes, Tecnico, Visita]) {
        return None;
    }
    // Nombra un Corsa y de los dos que hubo queda uno: ese.
    let v = suyo(s, textos).filter(|v| v.estado == "disponible").or_else(|| {
        let van: Vec<&Vehiculo> = catalogo::que_le_interesa(textos, None, s.vehiculos).into_iter().map(|x| x.0).filter(|v| v.estado == "disponible").collect();
        if let [uno] = van[..] { Some(uno) } else { None }
    })?;
    se_las_tomo(s, format!("Quiere fotos de cómo está por dentro {}: tómalas y mándaselas", catalogo::sin_confundir(v, s.vehiculos)))
}

/// «¿Tiene más?», justo después de las fotos de uno: más fotos de ese. Se le proponía un descuento (séptima tanda del simulacro, 24-dic).
fn mas_de_esas(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    static MAS: LazyLock<Regex> = LazyLock::new(|| patron(r"^ ?(y |no |si |me |le |por favor )*(tiene\w*|hay|mand[ae]\w*|pas[ae]\w*|envi[ae]\w*|quiero|quisiera)? ?(ver )?(mas|otras)( fotos)?( por favor| de ese| de eso)?[ .!?]*$"));
    let ultimas = || s.historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio);
    if textos.len() != 1 || !MAS.is_match(&normalizar(textos[0])) || ultimas().filter(|l| l.tipo == "imagen").count() < 2 {
        return None;
    }
    let v = suyo(s, textos).filter(|v| v.estado == "disponible")?;
    let c = mas_fotos(s, v.id);
    c.omitida.is_none().then_some(c)
}

/// «Mande más fotos» … «ya le tomo unas fotitos» … «del motor»: dice de qué las quiere (cuarta tanda del simulacro, 24-dic).
fn foto_de_eso(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    static PARTE: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"^ ?(y |tambien |mas |si |pero |por favor )*(una |unas |fotos? |foto )*(de |del |de la |de los |de las |por |la parte de )+(el |la |los |las )?(\w+ )?(motor|tablero|asientos?|tapiceria|interior|adentro|dentro|atras|adelante|frente|maletero|cajuela|balde|llantas|aros|chasis|puertas?|techo|piso|lado|costados?|kilometraje)\b[ .!?]*$")
    });
    let se_las_tomamos = s.historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).any(|t| normalizar(t).contains("tomo una"));
    let parte = textos.iter().find(|t| PARTE.is_match(&normalizar(t)))?;
    if !se_las_tomamos {
        return None;
    }
    let de = suyo(s, textos).map(|v| format!(" de {}", catalogo::sin_confundir(v, s.vehiculos))).unwrap_or_default();
    di(s, "foto_de_eso", &[]).map(|c| Contestacion { aviso: Some(format!("Quiere fotos{de}: «{parte}»")), ..c })
}

fn se_las_tomo(s: &Situacion, aviso: String) -> Option<Contestacion> {
    let (hoy, minuto) = s.ajustes.local(s.ahora);
    let ahorita = s.ajustes.abre(hoy) && (s.ajustes.citas_desde..s.ajustes.citas_hasta).contains(&minuto);
    let c = di(s, if ahorita { "por_dentro" } else { "por_dentro_manana" }, &[])?;
    Some(Contestacion { aviso: Some(aviso), ..c })
}

/// Ya tiene todas las fotos y pide más: se le toman unas ahorita. Se quedaba sin respuesta (simulacro del 24-dic).
pub(crate) fn mas_fotos(s: &Situacion, id: i64) -> Contestacion {
    let de = s.vehiculos.iter().find(|v| v.id == id).map(|v| catalogo::sin_confundir(v, s.vehiculos)).unwrap_or_default();
    let aviso = format!("Quiere más fotos de {de}: tómalas y mándaselas");
    se_las_tomo(s, aviso.clone()).unwrap_or_else(|| crate::flujos::dudar(aviso))
}

/// «Ese tiene un golpe de aquel lado»: por eso el precio. Ni se tapa ni se discute (así contestó el dueño, 24-dic).
fn ve_un_dano(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Disponible, Estado, Interes, Precio, Tecnico};
    if !(alguno(textos, pregunta::ve_un_dano) || pide.is_empty() && crate::lectura::dice(textos, "dano") && !alguno(textos, pregunta::pregunta_por_un_dano)) || !solo(pide, &[Disponible, Estado, Interes, Precio, Tecnico]) || textos.iter().any(|t| t.contains('?')) || crate::flujos::habla_del_suyo(s) {
        return None;
    }
    di(s, "por_eso_el_precio", &[]).map(|c| Contestacion { etapa: Some("negociando"), ..c })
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
    let de = catalogo::que_le_interesa(textos, None, s.vehiculos).first().map(|x| x.0).or_else(|| hilo::el_de_ahora(s.historia, s.vehiculos)).or_else(|| {
        // «¿Todavía tiene el Sail?» … «chuta, ¿y qué tiene parecido?»: al Sail, que ya no está, aunque después se le enseñaran otros (octava tanda del simulacro, 25-dic).
        s.historia.iter().filter(|l| !l.propio).take(6).filter_map(|l| l.texto.as_deref()).find_map(|t| match catalogo::que_le_interesa(&[t], None, s.vehiculos)[..] { [(v, _), ..] => Some(v), [] => None })
    })?;
    let mut van: Vec<i64> = catalogo::similares(de, s.vehiculos).iter().map(|v| v.id).collect();
    // Los que se le acaban de enseñar ya los tiene: otros de un precio cercano.
    let vistos: Vec<i64> = hilo::mostrados(s.historia, s.vehiculos).iter().map(|v| v.id).collect();
    if !van.is_empty() && van.iter().all(|x| vistos.contains(x)) && let Some(p) = de.precio {
        let mut otros: Vec<&Vehiculo> = s.vehiculos.iter().filter(|v| v.estado == "disponible" && v.moto == de.moto && !vistos.contains(&v.id) && v.precio.is_some_and(|x| x > 0)).collect();
        otros.sort_by_key(|v| (v.precio.unwrap_or(0) - p).abs());
        van = otros.iter().take(3).map(|v| v.id).collect();
    }
    if van.is_empty() {
        return None;
    }
    Some(Contestacion { adjunto: Some(Adjunto::Opciones(van)), ..di(s, "parecidos", &[])? })
}

/// «Es para mi hija que está aprendiendo», «algo para trabajar»: cuenta para qué lo quiere y falta saber con cuánto cuenta.
fn para_quien(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Catalogo, Disponible, Interes, Prueba, Tipo};
    // «Está aprendiendo a manejar» no pide una prueba de manejo.
    // «Es para mi mamá, quiere uno automático»: ya dijo cómo lo quiere. Se le enseñan.
    if !alguno(textos, pregunta::para_quien) || recomendar::pide_uno_asi(textos) || !solo(pide, &[Catalogo, Disponible, Interes, Prueba, Tipo]) || orbita_intenciones::presupuesto(&normalizar(&textos.join(" "))).is_some() {
        return None;
    }
    if catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty() && hilo::el_de_ahora(s.historia, s.vehiculos).is_none() {
        return segun_presupuesto(s, "tengo_estos").or_else(|| di(s, if crate::sabido::no_quiso_decir_cuanto(s) { "para_que_como" } else { "para_que" }, &[]));
    }
    if s.cita.is_some() { None } else { di(s, "para_alguien", &[]) }
}

/// «¿Tiene un videíto?»: lo graba el dueño. Las fotos van enseguida, si no las tiene ya.
fn video(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Disponible, Estado, Fotos, Interes};
    if !alguno(textos, pregunta::pide_video) || !solo(pide, &[Disponible, Estado, Fotos, Interes, Intencion::Tecnico, Intencion::Tipo]) {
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
    // Ya escogió uno: después de las fotos, el cierre. A quien vive lejos, para qué ciudad sería la entrega (guía del live, 24-dic).
    let cierre = frase("cierra_con_ese", s, &[]).map(|x| x.0).filter(|t| !crate::flujos::ya_escrita(t, s));
    let texto = cierre.map_or(texto.clone(), |t| format!("{texto}\n\n{t}"));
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
    // «Debe $907» … «¿y eso quién paga?»: habla de la matrícula, aunque no la nombre (séptima tanda del simulacro, 24-dic).
    let de_eso = pide.iter().all(|i| i.es_social()) && s.historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).any(|t| { let t = normalizar(t); t.contains("matricula") || t.contains("debe $") });
    if !(pide.contains(&Intencion::Deuda) || de_eso) || !QUIEN.is_match(&t) || !solo(pide, &[Intencion::Deuda, Intencion::Papeles, Intencion::Precio]) {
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
