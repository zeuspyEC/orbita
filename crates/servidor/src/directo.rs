//! Preguntas concretas, respuestas concretas. «Q cilindraje», «mande fotos y q año es»: una respuesta corta por cada mensaje, citando el
//! suyo, con el dato y nada más (dueño, 22-dic: «le respondes a cada cosa», «a la gente le importa la información, basta»).

use orbita_datos::catalogo::Vehiculo;
use orbita_intenciones::campos::{Campo, campos};
use orbita_intenciones::{Intencion, detectar, normalizar};

use crate::flujos::{Adjunto, Contestacion, Situacion, frase, ya_escrita};
use crate::{catalogo, hilo, recomendar, saberes};

/// Con más vehículos a la vez ya no es un dato: es una lista.
const VARIOS: usize = 3;

/// Lo que se contesta a una pregunta.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Dato {
    texto: String,
    /// Lo que no se sabe: lo contesta el dueño.
    falta: bool,
    fotos: bool,
}

fn mayuscula(t: &str) -> String {
    let mut l = t.chars();
    l.next().map(|c| c.to_uppercase().chain(l).collect()).unwrap_or_default()
}

/// «Matrícula pagada hasta 2025. Debe $119, que se pagan aparte» → «matrícula pagada hasta 2025, debe $119».
fn matricula(v: &Vehiculo) -> Option<String> {
    let m = v.matricula.as_deref()?;
    let hasta = m.split_once("pagada hasta ").map(|x| x.1.chars().take_while(char::is_ascii_digit).collect::<String>()).filter(|a| a.len() == 4);
    let debe = m.split_once("Debe $").map(|x| x.1.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>()).filter(|n| !n.is_empty());
    match (hasta, debe) {
        (Some(a), Some(d)) => Some(format!("matrícula pagada hasta {a}, debe ${}", d.trim_end_matches('.'))),
        (Some(a), None) if m.contains("No tiene valores pendientes") => Some(format!("matrícula pagada hasta {a}, no debe nada")),
        _ => Some(m.to_lowercase()),
    }
}

/// Un dato de ese vehículo: (va detrás de «es», texto). `None`: el catálogo no lo dice.
fn del_vehiculo(c: Campo, v: &Vehiculo) -> Option<(bool, String)> {
    Some(match c {
        Campo::Anio => (true, v.anio?.to_string()),
        Campo::Motor => (true, recomendar::motor_dicho(v)?),
        Campo::Traccion => (true, recomendar::traccion(v)?.to_owned()),
        Campo::Color => (true, v.color.as_deref().map(str::to_lowercase)?),
        Campo::Caja => (true, normal_o_auto(v.transmision.as_deref().filter(|_| !catalogo::caja_dudosa(v))?)),
        Campo::Combustible => (true, format!("a {}", v.combustible.as_deref()?.to_lowercase())),
        Campo::Puertas => (true, format!("de {} puertas", recomendar::puertas(v)?)),
        Campo::Kilometraje => (false, format!("tiene {}", catalogo::kilometros(v)?)),
        Campo::Precio => (false, format!("está en ${} negociable", catalogo::miles(v.precio?))),
        Campo::Aire => {
            let n = format!(" {} ", v.nombre.to_uppercase());
            (n.contains(" A/C ") || n.contains(" AC ")).then(|| (false, "sí tiene aire acondicionado".to_owned()))?
        }
        Campo::Matricula => (false, matricula(v)?),
        Campo::Placa => {
            let (l, p) = crate::flujos::provincia(v.externo.as_deref()?)?;
            (true, format!("placa {l}, de {p}"))
        }
        Campo::Disponible => (false, "sí está disponible".to_owned()),
        _ => return None,
    })
}

fn normal_o_auto(t: &str) -> String {
    if normalizar(t).starts_with("autom") { "automático".into() } else { t.to_lowercase() }
}

/// El catálogo no dice eso de ese vehículo.
pub(crate) fn no_lo_trae(c: Campo, v: &Vehiculo) -> bool {
    matches!(c, Campo::Dato | Campo::Aire | Campo::Kilometraje | Campo::Motor | Campo::Traccion | Campo::Combustible | Campo::Puertas | Campo::Color) && del_vehiculo(c, v).is_none()
}

/// Cómo se le dice hablando, sin el año: «el Chevrolet Corsa».
fn apodo(v: &Vehiculo) -> String {
    let n = catalogo::hablado(v);
    v.anio.map_or(n.clone(), |a| n.trim_end_matches(&format!(" {a}")).to_owned())
}

/// Los datos de un vehículo, juntos y cortos: «es 2008, motor 1.6, está en $3.990 negociable».
fn juntos(cs: &[Campo], v: &Vehiculo) -> (String, Vec<Campo>) {
    let (mut es, mut otras, mut faltan) = (vec![], vec![], vec![]);
    for c in cs {
        match del_vehiculo(*c, v) {
            Some((true, t)) => es.push(t),
            Some((false, t)) => otras.push(t),
            None => faltan.push(*c),
        }
    }
    let mut partes = vec![];
    if !es.is_empty() {
        partes.push(format!("es {}", es.join(", ")));
    }
    partes.extend(otras);
    (partes.join(", "), faltan)
}

/// Lo que no depende del vehículo.
fn general(c: Campo, s: &Situacion) -> Option<String> {
    let guardada = |tema: Intencion| {
        let v: Vec<_> = s.respuestas.iter().filter(|x| x.tema == tema.texto()).collect();
        v.get(s.turno % v.len().max(1)).map(|x| x.texto.clone())
    };
    match c {
        Campo::Negociable => frase("si_es_negociable", s, &[]).map(|x| x.0),
        Campo::Papeles => guardada(Intencion::Papeles),
        Campo::Traspaso => frase("traspaso_aparte", s, &[]).map(|x| x.0),
        Campo::Donde => frase("direccion", s, &[]).map(|x| x.0).or_else(|| guardada(Intencion::Ubicacion)),
        // «Todos los días», solo si es verdad.
        Campo::Horario if s.ajustes.dias.len() == 7 && s.ajustes.abre(s.ajustes.local(s.ahora).0) => frase("horario", s, &[]).map(|x| x.0),
        Campo::Horario => guardada(Intencion::Horario),
        Campo::Credito => frase("sin_credito", s, &[]).map(|x| x.0).or_else(|| guardada(Intencion::Credito)),
        Campo::Contado => guardada(Intencion::Contado),
        _ => None,
    }
}

/// De cuáles pregunta: los que nombra ahora; si no nombra ninguno, los que se le acaban de mostrar o el que se sabe que miraba.
pub(crate) fn de_cuales<'a>(s: &Situacion<'a>, textos: &[&str]) -> Vec<&'a Vehiculo> {
    let nuevos: Vec<&str> = textos.iter().rev().copied().collect();
    let libres = |v: Vec<&'a Vehiculo>| -> Vec<&'a Vehiculo> { v.into_iter().filter(|v| v.estado == "disponible").collect() };
    let nombrados = catalogo::que_le_interesa(&nuevos, None, s.vehiculos);
    if !nombrados.is_empty() {
        // «¿El corsa azul tiene aire?», con dos: habla de uno.
        return catalogo::por_senas(&nuevos, libres(nombrados.into_iter().map(|x| x.0).collect()));
    }
    if let Some(v) = crate::flujos::por_senas(s, textos) {
        return libres(vec![v]);
    }
    if let Some(v) = hilo::el_de_ahora(s.historia, s.vehiculos) {
        return libres(vec![v]);
    }
    let vistos = hilo::mostrados(s.historia, s.vehiculos);
    if !vistos.is_empty() {
        return libres(vistos);
    }
    libres(hilo::dudosos(s.historia, s.vehiculos))
}

fn responde(texto: &str, cs: &[Campo], v: &[&Vehiculo], s: &Situacion) -> Option<Dato> {
    let mut d = Dato { fotos: cs.contains(&Campo::Fotos), ..Default::default() };
    let suyos: Vec<Campo> = cs.iter().copied().filter(|c| c.es_del_vehiculo() && !matches!(c, Campo::Fotos | Campo::Dato)).collect();
    let mut dice: Vec<String> = vec![];
    let mut sin_dato: Vec<String> = vec![];
    if !suyos.is_empty() {
        // «A/C» en el nombre dice que lo trae, no si enfría: si el dueño contó cómo está, se dice eso (un cliente iba a viajar por uno, 24-dic).
        let contado = |c: Campo, v: &Vehiculo| c == Campo::Aire && saberes::del_campo(c, v.id, s.saberes).is_some();
        let mut cada: Vec<(String, Vec<Campo>)> = v
            .iter()
            .map(|v| {
                let (de_el, del_catalogo): (Vec<Campo>, Vec<Campo>) = suyos.iter().copied().partition(|c| contado(*c, v));
                let (dicho, faltan) = juntos(&del_catalogo, v);
                (dicho, [faltan, de_el].concat())
            })
            .collect();
        // Lo que el catálogo no trae y el dueño ya dijo de ese mismo.
        for ((dicho, faltan), uno) in cada.iter_mut().zip(v) {
            faltan.retain(|c| match saberes::del_campo(*c, uno.id, s.saberes) {
                Some(x) => {
                    let r = x.respuesta.trim_end_matches('.');
                    *dicho = if dicho.is_empty() { r.to_owned() } else { format!("{dicho}. {}", mayuscula(r)) };
                    false
                }
                None => true,
            });
        }
        d.falta = cada.iter().any(|x| !x.1.is_empty());
        // De uno sí se sabe y del otro no: se dice de cuál se confirma. «Es 4x4. Ese dato te lo confirmo» se contradecía (tanda S, 26-dic).
        if cada.iter().any(|x| x.1.is_empty()) && v.len() > 1 {
            sin_dato = v.iter().zip(&cada).filter(|x| !x.1.1.is_empty()).map(|x| apodo(x.0)).collect();
        }
        let iguales = cada.windows(2).all(|w| w[0].0 == w[1].0);
        match &cada[..] {
            [] => return None,
            [(uno, _)] => dice.extend((!uno.is_empty()).then(|| mayuscula(uno))),
            // Dos Corsa del mismo año y motor: se dice una vez.
            [(uno, _), ..] if iguales => dice.extend((!uno.is_empty()).then(|| {
                let ellos = if v.len() == 2 { "Los dos" } else { "Los tres" };
                let son = uno.strip_prefix("es ").map(|r| format!("{ellos} son {r}"));
                let tienen = || uno.strip_prefix("sí tiene ").or_else(|| uno.strip_prefix("Sí tiene ")).map(|r| format!("{ellos} tienen {r}"));
                son.or_else(tienen).unwrap_or_else(|| mayuscula(uno))
            })),
            _ => {
                // Dos Corsa se distinguen por lo que cuestan.
                let como = |uno: &Vehiculo| match uno.precio.filter(|_| v.iter().filter(|x| apodo(x) == apodo(uno)).count() > 1) {
                    Some(p) => format!("El de ${}:", catalogo::miles(p)),
                    None => mayuscula(&apodo(uno)),
                };
                let lineas: Vec<String> = v.iter().zip(&cada).filter(|x| !x.1.0.is_empty()).map(|(v, x)| format!("{} {}", como(v), x.0)).collect();
                dice.extend((!lineas.is_empty()).then(|| lineas.join("\n")));
            }
        }
    }
    for c in cs.iter().filter(|c| !c.es_del_vehiculo()) {
        dice.extend(general(*c, s).map(|t| t.trim_end_matches('.').to_owned()));
    }
    if cs.contains(&Campo::Dato) {
        let uno = if let [v] = v { Some(v.id) } else { None };
        match saberes::el_que_responde(texto, uno, s.saberes) {
            Some(x) => dice.push(x.respuesta.trim_end_matches('.').to_owned()),
            None => d.falta = true,
        }
    }
    if d.falta {
        // Una sola vez por tanda: quien llama lo quita si ya se dijo.
        dice.push(match &sin_dato[..] {
            [] => frase("dato_confirmo", s, &[])?.0.trim_end_matches('.').to_owned(),
            de => format!("Lo {} te lo confirmo enseguida", de.iter().map(|x| format!("de {x}").replace("de el ", "del ")).collect::<Vec<_>>().join(" y ")),
        });
    }
    if d.fotos {
        let aqui = "aquí tienes las fotos:";
        dice = vec![if dice.is_empty() { mayuscula(aqui) } else { format!("{}, {aqui}", dice.join(". ")) }];
    }
    d.texto = dice.join(". ");
    (!d.texto.is_empty()).then_some(d)
}

/// Los datos sueltos que pregunta junto con la visita: «¿tiene aire y puedo verlo hoy a las 4?». El año, el precio y el color ya van en la ficha.
pub(crate) fn de_paso(s: &Situacion, textos: &[&str]) -> Option<String> {
    let cs: Vec<Campo> = textos.iter().flat_map(|t| campos(t)).filter(|c| matches!(c, Campo::Aire | Campo::Motor | Campo::Traccion | Campo::Puertas | Campo::Combustible | Campo::Kilometraje)).collect();
    let v = de_cuales(s, textos);
    if cs.is_empty() || v.len() != 1 {
        return None;
    }
    responde(&textos.join(" "), &cs, &v, s).map(|d| d.texto).filter(|t| !ya_escrita(t, s))
}

/// Contesta dato por dato. `None`: no son preguntas concretas, o no se sabe de qué vehículo habla; lo sigue el camino de siempre.
pub(crate) fn contestar(s: &Situacion, textos: &[&str], pide: &[Intencion]) -> Option<Contestacion> {
    use Intencion::{Contado, Credito, Deuda, Disponible, Fotos, Horario, Interes, Negociable, Papeles, Precio, Tecnico, Ubicacion};
    // Quien quiere venir, vender, ofrecer o se queja no está pidiendo un dato: eso tiene su propio camino.
    if !pide.iter().all(|i| i.es_social() || matches!(i, Contado | Credito | Deuda | Disponible | Fotos | Horario | Interes | Negociable | Papeles | Precio | Tecnico | Ubicacion | Intencion::Dato)) {
        return None;
    }
    let preguntas: Vec<(&str, Vec<Campo>)> = textos.iter().map(|t| (*t, campos(t))).filter(|x| !x.1.is_empty()).collect();
    let todos: Vec<Campo> = preguntas.iter().flat_map(|x| x.1.iter().copied()).collect();
    // Todo lo que las reglas entienden que pide tiene su dato; si no, contestar solo una parte parecería no haber leído.
    let falta_uno = |i: &Intencion| !i.es_social() && !matches!(i, Interes | Disponible) && !todos.iter().any(|c| c.intencion() == *i);
    if todos.is_empty() || pide.iter().any(falta_uno) || textos.iter().any(|t| t.split_whitespace().count() > 25) {
        return None;
    }
    let v = if todos.iter().any(|c| c.es_del_vehiculo()) { de_cuales(s, textos) } else { vec![] };
    if todos.iter().any(|c| c.es_del_vehiculo()) && !(1..=VARIOS).contains(&v.len()) {
        return None;
    }
    // Dónde es, a qué hora, cómo se paga: eso ya tiene su respuesta, con el mapa y la invitación.
    if v.is_empty() && preguntas.len() < 2 {
        return None;
    }
    let ids: Vec<i64> = v.iter().map(|x| x.id).collect();
    // Ya vio su foto, en esta conversación o en lo que se le mandó hoy.
    let dadas = |id: i64| [Adjunto::Vehiculo(id), Adjunto::Fotos(vec![id])].iter().any(|a| s.dichos.contains(&crate::flujos::nombre(a, s.vehiculos)));
    let visto = |id: i64| {
        let uno = |t: &str| catalogo::que_le_interesa(&[t], None, s.vehiculos).iter().any(|x| x.0.id == id);
        dadas(id) || s.historia.iter().filter(|l| l.propio && matches!(l.tipo.as_str(), "imagen" | "documento")).filter_map(|l| l.texto.as_deref()).any(uno)
    };
    let conocidos = ids.iter().all(|id| visto(*id));
    // «¿Precio del Corsa?», la primera vez que lo nombra: va todo lo suyo (foto con precio, las demás, la ficha).
    // Si nombra «el Corsa» y hay dos, van las fotos con precio de los dos para que escoja.
    let basicos = todos.iter().all(|c| matches!(c, Campo::Precio | Campo::Disponible | Campo::Fotos));
    let los_nombra = !catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty();
    if basicos && !conocidos && (ids.len() == 1 || los_nombra) {
        return None;
    }
    // «Fotos de los dos»: todas las de cada uno.
    if todos.contains(&Campo::Fotos) && textos.iter().any(|t| crate::flujos::de_todos(&normalizar(t))) {
        return None;
    }
    // Ya tiene las fotos y pide más: de uno solo, lo ve una persona; de varios, se le pregunta de cuál.
    if todos.contains(&Campo::Fotos) && if ids.len() == 1 { dadas(ids[0]) } else { conocidos } {
        return None;
    }

    let mut citas: Vec<String> = vec![];
    let mut dichos: Vec<String> = vec![];
    let (mut falta, mut fotos) = (vec![], false);
    let confirmo = frase("dato_confirmo", s, &[]).map(|x| x.0.trim_end_matches('.').to_owned()).unwrap_or_default();
    for (t, cs) in &preguntas {
        let mut d = responde(t, cs, &v, s)?;
        if d.falta {
            // «Eso se lo confirmo», una vez aunque falten dos cosas.
            if !falta.is_empty() {
                d.texto = d.texto.replace(&confirmo, "").trim_end_matches(['.', ' ']).to_owned();
            }
            falta.push((*t).to_owned());
        }
        fotos |= d.fotos;
        // Preguntó dos veces lo mismo: se contesta una.
        if d.texto.is_empty() || dichos.contains(&d.texto) {
            continue;
        }
        citas.push((*t).to_owned());
        dichos.push(d.texto);
    }
    // Solo falta el dato y ya se le dijo que se le confirma: repetirlo cansa.
    if dichos.iter().all(|d| *d == confirmo) && ya_escrita(&confirmo, s) {
        // Pregunta otra cosa que tampoco se sabe: «eso también se lo averiguo». Callado, parecía que nadie lo leyó (cuarta tanda del simulacro, 24-dic).
        if let Some((texto, gancho)) = frase("eso_tambien", s, &[("{trato}", crate::promesas::trato(s.historia).0)]).filter(|x| !ya_escrita(&x.0, s)) {
            return Some(Contestacion {
                texto,
                gancho,
                etapa: Some("interesado"),
                aviso: Some(format!("Falta un dato: «{}»", falta.join(" · "))),
                pregunta: Some((if let [v] = ids[..] { Some(v) } else { None }, falta.join(" · "))),
                ..Default::default()
            });
        }
        return Some(Contestacion {
            aviso: Some(format!("Falta un dato: «{}»", falta.join(" · "))),
            pregunta: Some((if let [v] = ids[..] { Some(v) } else { None }, falta.join(" · "))),
            ..crate::flujos::omitir("Ya se le dijo que se le confirma ese dato")
        });
    }
    let adjunto = match &ids[..] {
        [] => None,
        [uno] if fotos => Some(Adjunto::Fotos(vec![*uno])),
        // De varios y sin saber el dato, las fotos no lo contestan.
        v if fotos || (!conocidos && (falta.is_empty() || v.len() == 1)) => Some(Adjunto::Opciones(v.to_vec())),
        _ => None,
    };
    let regla = s.reglas.iter().find(|r| r.activa && r.cuando == "tema" && r.temas.iter().any(|t| todos.iter().any(|c| c.intencion().texto() == t))).map(|r| r.id);
    // Se le invita una vez en la conversación; después, solo el dato.
    let ya_invitado = s.cita.is_some() || s.historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).any(invita);
    if falta.is_empty()
        && !ya_invitado
        && !ids.is_empty()
        && let Some((t, _)) = frase(if ids.len() == 1 { "invita_uno" } else { "invita_varios" }, s, &[])
    {
        dichos.push(t);
    }
    // Si es su primer mensaje o saludó, primero el saludo; no contesta a ninguna pregunta.
    if s.primero || textos.iter().any(|t| detectar(t).contains(&Intencion::Saludo)) {
        dichos.insert(0, "{saludo}{presentacion}.".into());
        citas.insert(0, String::new());
    }
    let pregunta = (!falta.is_empty()).then(|| (if let [v] = ids[..] { Some(v) } else { None }, falta.join(" · ")));
    Some(Contestacion {
        regla,
        texto: dichos.join("\n\n"),
        // Un solo mensaje suyo se contesta sin citar: ya se ve a qué se responde.
        citas: if textos.len() > 1 { citas } else { vec![] },
        adjunto,
        etapa: Some("interesado"),
        // Órbita sigue encargándose: el dato se lo pregunta al dueño aparte.
        aviso: pregunta.as_ref().map(|p| format!("Falta un dato: «{}»", p.1)),
        pregunta,
        ..Default::default()
    })
}

/// Ya se le propuso venir, con las palabras que sea.
fn invita(t: &str) -> bool {
    let t = normalizar(t);
    ["venir", "visitar", "visitarme", "verlo", "verla", "verlos", "que dia", "le espero", "te espero"].iter().any(|x| t.contains(x))
}
