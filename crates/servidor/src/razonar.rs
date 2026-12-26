//! Lo que quiso decir, dicho claro. Quien se corrige («el corsa no, el accent»), niega («que no sea automático»), suma lo que tiene con lo que le van a pagar o señala lo
//! que ya se dijo escribe cosas que sueltas se leen al revés. Aquí se junta el mensaje con lo que se venía hablando y se deja escrito como si lo hubiera dicho completo,
//! antes de que nadie decida qué contestar (decimocuarta tanda, 25-dic).

use std::sync::LazyLock;

use orbita_datos::catalogo::Vehiculo;
use orbita_datos::flujos::Linea;
use orbita_intenciones::{Intencion, Regex, detectar, limpiar, modelos, normalizar, patron, presupuesto};

use crate::{catalogo, hilo};

type Paso = fn(&str, &[Linea], &[Vehiculo]) -> Option<String>;

/// Uno largo cuenta algo: no se toca.
const LARGO: usize = 30;

/// `antes`: lo que ya se habló, de lo más nuevo a lo más viejo. `None` si el mensaje ya era claro.
pub fn en_claro(t: &str, antes: &[Linea], vehiculos: &[Vehiculo]) -> Option<String> {
    const PASOS: [Paso; 22] = [bien_escrito, pregunta_por_otro, en_cifras, lo_que_alcance, ni_eso_ni_lo_otro, aun_asi, aprueba_y_pregunta, lo_que_importa, en_vez_de, lo_que_pide, por_donde_se_entra, que_gaste_poco, sin_el_que_no, al_reves, sumado, con_lo_que_tiene, en_miles, se_lo_guardan, es_de_ese_ano, mejor_otro_dia, la_verdad, ya_dijo_como_paga];
    if t.split_whitespace().count() > LARGO {
        return None;
    }
    let mut x = t.to_owned();
    for paso in PASOS {
        if let Some(y) = paso(&x, antes, vehiculos) {
            x = y;
        }
    }
    (x != t).then_some(x)
}

/// Los pedazos del mensaje donde nombra uno para decir que no: «el corsa no», «no me gusta el lada». Van con dónde empieza y dónde termina cada uno, y cuántos nombra en total.
fn negados(t: &str, vehiculos: &[Vehiculo]) -> (Vec<(usize, usize)>, usize) {
    let p: Vec<&str> = t.split_whitespace().collect();
    let l: Vec<String> = p.iter().map(|x| limpiar(x)).collect();
    let es = |i: usize, v: &[&str]| l.get(i).is_some_and(|x| v.contains(&x.as_str()));
    let corta = |i: usize| i + 1 >= p.len() || p[i].ends_with([',', '.', ';']);
    let nombra = |x: &str| x.len() > 1 && x != "no" && x != "uno" && (modelos::modelo(x).is_some() || !catalogo::que_le_interesa(&[x], None, vehiculos).is_empty());
    let (mut v, mut cuantos) = (vec![], 0);
    for i in 0..p.len() {
        if !nombra(&l[i]) || i > 0 && nombra(&l[i - 1]) {
            continue;
        }
        cuantos += 1;
        // «El chevrolet corsa»: el nombre puede llevar varias palabras.
        let mut fin = i;
        while fin + 1 < l.len() && nombra(&l[fin + 1]) {
            fin += 1;
        }
        let articulo = i > 0 && es(i - 1, &["el", "la", "ese", "esa", "un", "una", "los", "las", "del"]);
        let ini = if articulo { i - 1 } else { i };
        // «El corsa no», «el corsa no me gusta».
        if es(fin + 1, &["no"]) && !p[fin + 1].contains('?') && !p[fin].ends_with(['?', ',']) {
            if corta(fin + 1) || es(fin + 2, &["el", "la", "mejor", "sino", "quiero", "perdon", "prefiero"]) {
                v.push((ini, fin + 1));
                continue;
            }
            if es(fin + 2, &["me"]) && es(fin + 3, &["gusta", "gusto", "gustan", "convence", "interesa", "llama", "sirve"]) && (corta(fin + 3) || es(fin + 4, &["mejor", "mucho", "tanto"])) {
                v.push((ini, (fin + 3).min(p.len() - 1)));
                continue;
            }
        }
        // «No quiero el corsa», «en vez del corsa».
        let antes = |frase: &[&str]| ini >= frase.len() && frase.iter().enumerate().all(|(k, x)| l[ini - frase.len() + k] == *x);
        // «No el 206, el 306 le quería decir». «No, el corsa» contesta que ese sí, y «si no el corsa» lo ofrece como otra opción.
        let a_secas = articulo && ini > 0 && l[ini - 1] == "no" && !p[ini - 1].ends_with([',', '.']) && (ini == 1 || matches!(l[ini - 2].as_str(), "perdon" | "disculpe" | "disculpa" | "digo" | "ay" | "uy" | "pero")) && !p[fin].contains('?');
        if a_secas {
            v.push((ini - 1, fin));
            continue;
        }
        const NIEGAN: [&[&str]; 10] = [&["no", "quiero"], &["no", "me", "gusta"], &["no", "me", "gustan"], &["no", "me", "interesa"], &["no", "es"], &["no", "era"], &["en", "vez", "de"], &["en", "lugar", "de"], &["en", "vez"], &["en", "lugar"]];
        // «No es el corsa?» pregunta.
        if let Some(n) = NIEGAN.iter().find(|n| antes(n)).filter(|_| !p[fin].contains('?')) {
            v.push((ini - n.len(), fin));
        }
    }
    (v, cuantos)
}

/// Lo que quiso decir una línea suya de antes: «el corsa no, el accent» nombró el Accent, también tres mensajes después.
pub fn sin_lo_negado(t: &str, vehiculos: &[Vehiculo]) -> Option<String> {
    (t.split_whitespace().count() <= LARGO).then(|| sin_el_que_no(t, &[], vehiculos)).flatten()
}

/// «Perdón, el corsa no, el accent»: habla del Accent. Se le contestaba del Corsa.
fn sin_el_que_no(t: &str, _: &[Linea], vehiculos: &[Vehiculo]) -> Option<String> {
    let (no, cuantos) = negados(t, vehiculos);
    if no.is_empty() || no.len() >= cuantos {
        return None;
    }
    let quedan: Vec<&str> = t.split_whitespace().enumerate().filter(|(i, _)| !no.iter().any(|(a, b)| (*a..=*b).contains(i))).map(|x| x.1).collect();
    let sobra = |p: &str| matches!(limpiar(p).as_str(), "" | "perdon" | "disculpe" | "disculpa" | "y" | "pero" | "sino" | "mejor" | "ay" | "uy");
    let n = quedan.iter().take_while(|p| sobra(p)).count();
    Some(quedan[n..].join(" "))
}

/// Solo nombra uno, y es para decir que ese no: «lada no me gusta». Devuelve los que no quiere.
pub fn ese_no<'a>(t: &str, vehiculos: &'a [Vehiculo]) -> Vec<&'a Vehiculo> {
    let (no, cuantos) = negados(t, vehiculos);
    if no.is_empty() || no.len() < cuantos {
        return vec![];
    }
    let p: Vec<&str> = t.split_whitespace().collect();
    // Los de esa marca o ese modelo, aunque sean varios.
    no.iter().flat_map(|(a, b)| catalogo::que_le_interesa(&[&p[*a..=*b].join(" ")], None, vehiculos)).map(|x| x.0).collect()
}

/// «No me preocupa el papeleo sino que me salga malo», «no busco lo más barato, busco algo que no me deje botado»: lo que importa es lo segundo. Las reglas saltaban con
/// la palabra de lo primero, que es justo lo que dice que no (decimosexta tanda, 25-dic).
fn lo_que_importa(t: &str, _: &[Linea], _: &[Vehiculo]) -> Option<String> {
    static R: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\bno (?:es que |tanto )?(?:me (?:preocupa|importa|interesa|fijo|asusta|mand|pas|envi)\w*|busco|quiero|necesito|es por|es tanto|es) .{2,60}?(?:,? sino (?:que |mas bien )?|,? pero (?:si |que )+|, ?(?P<verbo>busco|quiero|necesito|lo que|solo|solamente|nomas|mejor) )(?P<si>.{8,})$")
    });
    let n = normalizar(t);
    let m = R.captures(&n)?;
    let si = &m["si"];
    (si.split_whitespace().count() >= 3).then(|| m.name("verbo").map_or_else(|| si.to_owned(), |v| format!("{} {si}", v.as_str())))
}

/// «Tres mil y pico», «dos mil quinientos»: en cifras. «Dos mil diez» es un año.
pub(crate) fn en_cifras(t: &str, _: &[Linea], _: &[Vehiculo]) -> Option<String> {
    const N: [&str; 15] = ["dos", "tres", "cuatro", "cinco", "seis", "siete", "ocho", "nueve", "diez", "once", "doce", "trece", "catorce", "quince", "veinte"];
    static R: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(?P<n>dos|tres|cuatro|cinco|seis|siete|ocho|nueve|diez|once|doce|trece|catorce|quince|veinte|\d{1,2}) mil(?P<mas> y pico| y algo| y medio| quinientos| doscientos| trescientos| ochocientos)?(?P<sigue> \w+)?")
    });
    let n = normalizar(t);
    let c = R.captures(&n)?;
    let anio = c.name("mas").is_none() && c.name("sigue").is_some_and(|x| matches!(x.as_str().trim(), "uno" | "dos" | "tres" | "cuatro" | "cinco" | "seis" | "siete" | "ocho" | "nueve" | "diez" | "once" | "doce" | "trece" | "catorce" | "quince" | "veinte") || x.as_str().trim().starts_with("dieci") || x.as_str().trim().starts_with("veinti"));
    let escrito = c["n"].parse::<u32>().ok();
    if anio || (escrito.is_some() && c.name("mas").is_none()) {
        return None;
    }
    let miles = escrito.or_else(|| N.iter().position(|x| *x == &c["n"]).map(|i| if i == 14 { 20 } else { i as u32 + 2 }))?;
    let mas = c.name("mas").map_or(0, |x| match x.as_str().trim() { "y pico" | "y algo" => 900, "y medio" | "quinientos" => 500, "doscientos" => 200, "trescientos" => 300, _ => 800 });
    let hasta = c.get_match();
    let sigue = c.name("sigue").map_or("", |x| x.as_str());
    Some(format!("{}{}{sigue}{}", &n[..hasta.start()], miles * 1000 + mas, &n[hasta.end()..]))
}

/// «Hasta donde alcance con 5000», «para lo que me alcance con 5000»: es lo que tiene.
fn lo_que_alcance(t: &str, _: &[Linea], _: &[Vehiculo]) -> Option<String> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:hasta donde|para lo que|lo que|que|cual) (?:me |nos )?alcan\w+ (?:con|por) (?:unos |los )?(?P<n>\$? ?\d[\d.,]*(?: ?mil)?)"));
    let n = normalizar(t);
    R.captures(&n).map(|c| format!("tengo {} dolares, que me alcanza", c["n"].trim()))
}

/// «Algo que no sea ni moto ni camioneta»: descarta esos tipos; busca un auto. Se le mandaban todos, con las motos y las camionetas.
fn ni_eso_ni_lo_otro(t: &str, _: &[Linea], _: &[Vehiculo]) -> Option<String> {
    static R: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(?:(?:algo|uno|un carro|un vehiculo|carro|vehiculo) )?(?:pero )?(?:que )?no (?:sea|sean|quiero|busco|me interesan?)(?: ni)?(?: una?| las?)? (?:motos?|camionetas?|furgonetas?|camion)(?:(?:,| ni| o| y)+(?: una?| las?)? (?:motos?|camionetas?|furgonetas?|camion))*\b")
    });
    let n = normalizar(t);
    R.is_match(&n).then(|| R.replace(&n, "un carro liviano").into_owned())
}

/// «El precio está bien pero me preocupa lo que debe»: aprueba lo primero y pregunta por lo segundo. Lo que va detrás de «pero» es lo que quiere que se le conteste.
fn aprueba_y_pregunta(t: &str, _: &[Linea], vehiculos: &[Vehiculo]) -> Option<String> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"^(?P<bien>.{0,50}\b(?:esta bien|estan? buen\w*|me parece(?: bien)?|me gust\w+|de acuerdo|no hay problema|bonito|ok)\b.{0,14}?),? (?:pero|solo que|lo que si|el problema es que) (?P<pide>.{6,})$"));
    let n = normalizar(t);
    let c = R.captures(&n)?;
    let nombra = !catalogo::que_le_interesa(&[&c["bien"]], None, vehiculos).is_empty() || modelos::modelo(&c["bien"]).is_some();
    let toca = detectar(&c["bien"]).iter().any(|i| !i.es_social() && *i != Intencion::Interes);
    (!nombra && toca && pide_algo(&c["pide"])).then(|| c["pide"].to_owned())
}

/// «Aunque esté un poco golpeado me gusta»: le gusta. Lo que concede no es una queja ni un pedido.
fn aun_asi(t: &str, _: &[Linea], _: &[Vehiculo]) -> Option<String> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:aunque|a pesar de que|por mas que) .{3,60}?\b(?P<si>me (?:gusta|interesa|sirve|encanta|convence)|(?:igual )?lo quiero|igual (?:me|lo|voy|quiero)\b)"));
    let n = normalizar(t);
    R.is_match(&n).then(|| R.replace(&n, "$si").into_owned())
}

/// «Voi el savado», «una camoineta»: la palabra que quiso escribir, si a una letra de distancia solo hay una de las que aquí importan. Un nombre del catálogo no se toca.
fn bien_escrito(t: &str, _: &[Linea], vehiculos: &[Vehiculo]) -> Option<String> {
    const CLAVES: [&str; 32] = [
        "camioneta", "camionetas", "furgoneta", "automatico", "automatica", "manual", "sabado", "domingo", "viernes", "jueves", "miercoles", "martes", "lunes", "catalogo", "direccion", "ubicacion",
        "matricula", "descuento", "kilometraje", "kilometros", "barato", "barata", "economico", "disponible", "mecanico", "mecanica", "efectivo", "transferencia", "carroceria", "gasolina", "repuestos", "negociable",
    ];
    const CORTAS: [(&str, &str); 9] = [("voi", "voy"), ("boy", "voy"), ("kiero", "quiero"), ("vueno", "bueno"), ("nesecito", "necesito"), ("nececito", "necesito"), ("ablar", "hablar"), ("ai", "hay"), ("aser", "hacer")];
    let n = normalizar(t);
    let mut cambio = false;
    let v: Vec<String> = n
        .split_whitespace()
        .map(|p| {
            let x = limpiar(p);
            let bien = CORTAS.iter().find(|c| c.0 == x).map(|c| c.1).or_else(|| {
                if x.len() < 5 || CLAVES.contains(&x.as_str()) || modelos::modelo(&x).is_some() || !catalogo::que_le_interesa(&[&x], None, vehiculos).is_empty() {
                    return None;
                }
                // En las cortas, solo un cambio de letra que suena igual: «martes» y «partes» no son lo mismo.
                let mut c = CLAVES.iter().filter(|c| if c.len() >= 8 { a_un_error(&x, c) } else { suena_igual(&x) == suena_igual(c) });
                c.next().filter(|_| c.next().is_none()).copied()
            });
            match bien {
                Some(b) if x != b => {
                    cambio = true;
                    p.replace(x.as_str(), b)
                }
                _ => p.to_owned(),
            }
        })
        .collect();
    cambio.then(|| v.join(" "))
}

/// Cómo suena aquí: la «v» y la «b», la «z» y la «s», la «k» y la «c».
fn suena_igual(p: &str) -> String {
    p.replace("ce", "se").replace("ci", "si").replace('v', "b").replace('z', "s").replace("qu", "c").replace('k', "c").replace('h', "")
}

/// Le falta, le sobra o le cambia una letra, o tiene dos volteadas.
fn a_un_error(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let igual = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (x, y) = (&a[igual..], &b[igual..]);
    match (x.len(), y.len()) {
        (0, 0) => false,
        (m, n) if m == n => x[1..] == y[1..] || m > 1 && x[0] == y[1] && x[1] == y[0] && x[2..] == y[2..],
        (m, n) if m == n + 1 => x[1..] == *y,
        (m, n) if n == m + 1 => *x == y[1..],
        _ => false,
    }
}

/// «Dice que si le aceptan verlo con su mecánico», «mi esposa pregunta si tiene aire»: lo que se pregunta es lo de después.
fn pregunta_por_otro(t: &str, _: &[Linea], _: &[Vehiculo]) -> Option<String> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"^ ?(?:(?:y|ya|ok|es que|bueno|ah) )*(?:(?:el|ella|mi|un|una|su) ?(?:\w+ )?)?(?:dice|pregunta|quiere saber|manda a preguntar|pregunto) (?:que )?(?P<que>si|cuanto|cual|donde|como|cuando) (?P<resto>.{4,})$"));
    let n = normalizar(t);
    let c = R.captures(&n)?;
    let que = if &c["que"] == "si" { String::new() } else { format!("{} ", &c["que"]) };
    Some(format!("{que}{}?", c["resto"].trim_end_matches(['?', '.', ' '])))
}

/// «Uno que no sea Lada», «menos los Peugeot», «cualquiera pero no Fiat»: los nombra para descartarlos. Se le mandaban justo esos.
pub fn que_no_sea<'a>(t: &str, vehiculos: &'a [Vehiculo]) -> Vec<&'a Vehiculo> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:que no (?:sea|sean|fuera)|menos|excepto|salvo|pero no|aparte de|fuera de)(?: de)?(?: un| una| el| la| los| las| ese| esa| esos)?(?: marca)? (?P<cual>[a-z][a-z0-9-]*)(?: (?:ni|o|y)(?: el| la| los| las)? (?P<otro>[a-z][a-z0-9-]*))?"));
    let n = normalizar(t);
    let Some(c) = R.captures(&n) else { return vec![] };
    ["cual", "otro"].iter().filter_map(|k| c.name(k)).flat_map(|x| catalogo::que_le_interesa(&[x.as_str()], None, vehiculos)).map(|x| x.0).collect()
}

/// «Prefiero ir a verlo en vez de que me mande fotos»: lo que va detrás de «en vez de» es lo que no quiere. Si nombra un carro, de eso se ocupa `sin_el_que_no`.
fn en_vez_de(t: &str, _: &[Linea], vehiculos: &[Vehiculo]) -> Option<String> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:en vez|en lugar|antes que) de (?P<no>[^,.;]+?)(?:[,;.] ?|$)"));
    let n = normalizar(t);
    // «En vez de fotos mándeme mejor la dirección»: sin coma, lo que no quiere termina donde empieza lo que sí.
    let p: Vec<&str> = n.split_whitespace().collect();
    let empieza = |x: &str| matches!(x, "mejor" | "deme" | "digame" | "quiero" | "prefiero" | "quisiera") || ["mande", "envie", "pase", "muestre", "ensene"].iter().any(|y| x.starts_with(y));
    let n = match (0..p.len().saturating_sub(3)).find(|i| p[*i] == "en" && matches!(p[i + 1], "vez" | "lugar") && p[i + 2] == "de" && p[i + 3] != "que") {
        Some(i) if !n.contains(',') => match (i + 4..p.len()).find(|j| empieza(p[*j])) {
            Some(j) => format!("{}, {}", p[..j].join(" "), p[j..].join(" ")),
            None => n,
        },
        _ => n,
    };
    let m = R.captures(&n)?;
    if !catalogo::que_le_interesa(&[&m["no"]], None, vehiculos).is_empty() || modelos::modelo(&m["no"]).is_some() {
        return None;
    }
    let queda = R.replace(&n, " ").split_whitespace().collect::<Vec<_>>().join(" ");
    pide_algo(&queda).then_some(queda)
}

fn pide_algo(t: &str) -> bool {
    detectar(t).iter().any(|i| !i.es_social())
}

/// Los conectores dicen qué parte de la oración es el pedido y cuál lo acompaña: «porque», «ya que» y «es que» dan un motivo; «aunque» y «a pesar de» conceden algo.
/// «Mándeme fotos porque no tengo tiempo de ir hoy» pide fotos, no una visita. Las reglas miraban la oración como una bolsa de palabras y contestaban también lo del motivo.
/// El motivo se queda si trae un dato que hace falta (un carro, una cifra, de dónde es) o si pregunta algo. (Dueño, 25-dic.)
fn lo_que_pide(t: &str, _: &[Linea], vehiculos: &[Vehiculo]) -> Option<String> {
    static MEDIO: LazyLock<Regex> = LazyLock::new(|| patron(r"^(?P<pide>.{6,}?),? (?:porque|por que|ya que|puesto que|es que|aunque|a pesar de(?: que)?|por mas que) (?P<junto>.{4,})$"));
    static DELANTE: LazyLock<Regex> = LazyLock::new(|| patron(r"^(?:porque|ya que|puesto que|como|aunque|a pesar de(?: que)?|por mas que) (?P<junto>[^,?]{4,}), ?(?P<pide>.{6,})$"));
    let n = normalizar(t);
    let m = MEDIO.captures(&n).or_else(|| DELANTE.captures(&n))?;
    let (pide, junto) = (m["pide"].trim(), &m["junto"]);
    let dato = junto.contains('?')
        || junto.chars().any(|c| c.is_ascii_digit())
        || modelos::modelo(junto).is_some()
        || !catalogo::que_le_interesa(&[junto], None, vehiculos).is_empty()
        || orbita_intenciones::lugares::donde_vive(junto, None).is_some();
    // «¿Está barato porque tiene fallas?» pregunta por el motivo.
    let pregunta_eso = pide.ends_with(" es") || pide.ends_with(" saber") || pide.ends_with(" dice") || detectar(pide).iter().all(|i| matches!(i, Intencion::Interes | Intencion::Estado)) && t.contains('?');
    let suyas = detectar(pide);
    let sobra = detectar(junto).iter().any(|i| !i.es_social() && !suyas.contains(i));
    (!dato && !pregunta_eso && sobra && pide_algo(pide)).then(|| pide.to_owned())
}

/// «A la entrada del patio»: el lugar, no la cuota inicial. Se le contestaba que no hay crédito.
fn por_donde_se_entra(t: &str, _: &[Linea], _: &[Vehiculo]) -> Option<String> {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?P<a>a|por|desde) la entrada\b|\bla entrada (?P<de>del|al|de la|a la) (?P<que>patio|local|lugar|parque\w*|calle|cuadra)\b"));
    let n = normalizar(t);
    R.is_match(&n).then(|| R.replace_all(&n, |c: &orbita_intenciones::Captures| match c.name("a") { Some(a) => format!("{} el ingreso", a.as_str()), None => format!("el ingreso {} {}", &c["de"], &c["que"]) }).into_owned())
}

/// «Que no sea automático» busca uno manual.
fn al_reves(t: &str, _: &[Linea], _: &[Vehiculo]) -> Option<String> {
    static NO_SEA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(pero )?(que )?no (sea|sean|fuera|quiero|me gustan?)( de)?( un| uno| una| los| las| el)?( carros?| caja)? ?(automatic[oa]s?|manual(es)?|mecanic[oa]s?)\b"));
    let n = normalizar(t);
    let m = NO_SEA.captures(&n)?;
    let otro = if m[7].starts_with("auto") { "manual" } else { "automatico" };
    Some(NO_SEA.replace(&n, otro).into_owned())
}

/// «Gasolina que no trague mucho»: busca uno que gaste poco. «¿No gasta mucho?» pregunta por el que está viendo.
fn que_gaste_poco(t: &str, _: &[Linea], vehiculos: &[Vehiculo]) -> Option<String> {
    static TRAGA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(de |a )?(gasolina )?que no (sea |sean )?(trag|chup|gast|consum)\w*( mucha| mucho| tanta| tanto)?( de)?( gasolina| combustible)?\b"));
    let n = normalizar(t);
    (TRAGA.is_match(&n) && catalogo::que_le_interesa(&[t], None, vehiculos).is_empty()).then(|| TRAGA.replace(&n, "uno que gaste poco").into_owned())
}

/// Las cifras de dinero que trae, en dólares.
fn cifras(n: &str) -> Vec<(usize, usize, u32)> {
    static CIFRA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(\d{1,3}(?:[.,]\d{3})+|\d{1,6})( ?mil)?\b|\bmil\b"));
    CIFRA
        .captures_iter(n)
        .filter_map(|c| {
            let m = c.get_match();
            let valor = match c.get(1) {
                None => 1000,
                Some(x) => x.as_str().replace(['.', ','], "").parse::<u32>().ok()?.checked_mul(if c.get(2).is_some() { 1000 } else { 1 })?,
            };
            Some((m.start(), m.end(), valor))
        })
        .collect()
}

/// «Tengo 2 mil y en enero me pagan otros mil»: cuenta con 3.000. Se le ofrecía hasta 2.000.
fn sumado(t: &str, _: &[Linea], _: &[Vehiculo]) -> Option<String> {
    static MAS: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(otros?|mas|me (pagan?|presta\w*|da|dan|pone|llegan?|depositan?|cae|deben?)|pone|cobro|junto|consigo|completo)\b"));
    let n = normalizar(t);
    if !["tengo ", "cuento con ", "ando con "].iter().any(|x| n.contains(x)) || ["entrada", "cuota", "plazo", "mensual", "al mes", " km", "kilometr", "o mas", "mas o menos"].iter().any(|x| n.contains(x)) {
        return None;
    }
    let [(_, fin, a), (ini, _, b)] = cifras(&n)[..] else { return None };
    let anio = |x: u32| (1950..=2035).contains(&x) && x != 2000;
    let junta = &n[fin..ini];
    ((300..=50_000).contains(&a) && (200..=50_000).contains(&b) && !anio(a) && !anio(b) && MAS.is_match(junta) && !junta.contains(" o ")).then(|| format!("tengo {} dolares", a + b))
}

/// «¿Entonces cuál me alcanza?»: con lo que ya dijo que tiene.
fn con_lo_que_tiene(t: &str, antes: &[Linea], _: &[Vehiculo]) -> Option<String> {
    static ALCANZA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(cual|cuales|que|que carr\w+|que autos?|para (cual|que)) (si )?(me |nos )?alcanza\w*\b|\b(con|para) (eso|lo que tengo|ese dinero|esa plata) (que|cual|cuales)\b|\b(que|cual|cuales) .{0,18}\bcon (eso|lo que tengo|ese dinero|esa plata)\b"));
    let n = normalizar(t);
    if !ALCANZA.is_match(&n) || n.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let d = antes.iter().filter(|l| !l.propio).take(20).filter_map(|l| l.texto.as_deref()).find_map(|x| presupuesto(&normalizar(x)))?;
    Some(format!("busco algo de hasta {} dolares", d.max.or(d.min)?))
}

/// «Hasta 5»: cinco mil. Nadie busca un carro de cinco dólares.
fn en_miles(t: &str, antes: &[Linea], _: &[Vehiculo]) -> Option<String> {
    static CORTA: LazyLock<Regex> = LazyLock::new(|| patron(r"^ ?(?:hasta|maximo|tengo|unos|hasta unos|tengo unos|tengo como|tengo hasta) (\d{1,2})(?: nomas| maximo| mas o menos)?[ .!]*$"));
    let n = normalizar(t);
    let c = CORTA.captures(&n)?;
    let miles = c[1].parse::<u32>().ok().filter(|x| (1..=40).contains(x))?;
    // Contesta a otra cosa: a qué hora, cuántas personas.
    let de_otra = antes.iter().take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).any(|x| ["hora", "cuantos", "cuantas", "puerta"].iter().any(|y| normalizar(x).contains(y)));
    (!de_otra).then(|| format!("hasta {miles} mil"))
}

/// «¿Y mientras me lo pueden guardar?»: quiere separarlo.
fn se_lo_guardan(t: &str, _: &[Linea], _: &[Vehiculo]) -> Option<String> {
    static GUARDAR: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(me |nos )?(lo |la )?(puede[ns]?|podrian?|podrias) (guardar|separar|apartar|reservar)(me|melo|mela|lo|la)?\b"));
    let n = normalizar(t);
    GUARDAR.is_match(&n).then(|| GUARDAR.replace(&n, "me lo separa").into_owned())
}

/// «Pero el suyo es 2009», y es 2009: se le da la razón con el dato, en vez de preguntarle de cuál habla.
fn es_de_ese_ano(t: &str, antes: &[Linea], vehiculos: &[Vehiculo]) -> Option<String> {
    static ES: LazyLock<Regex> = LazyLock::new(|| patron(r"^ ?(?:(?:pero|y|o sea|ya|ok|es que) )*(?:(?:el suyo|el tuyo|el de ustedes|el de uds|el que tiene|ese|este|ese carro) )?(?:es|sale)(?: del?| modelo| ano| del ano)* ((?:19|20)\d\d)(?:,? (?:no|si|verdad|cierto|o no|no es cierto))?[ .?!]*$"));
    let n = normalizar(t);
    let anio: i32 = ES.captures(&n)?[1].parse().ok()?;
    hilo::el_de_ahora(antes, vehiculos).filter(|v| v.anio.is_some_and(|a| i64::from(a) == i64::from(anio))).map(|_| "que año es".to_owned())
}

/// «Uy, me salió algo, mejor el lunes»: cambia el día.
fn mejor_otro_dia(t: &str, _: &[Linea], _: &[Vehiculo]) -> Option<String> {
    static MEJOR: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(me salio|salio algo|surgio|se me (complic|dano|hizo|presento)\w*|no (puedo|alcanzo|podre|voy a (poder|alcanzar))|imposible)\b.{0,40}\b(?:mejor|puede ser|podria ser|puedo ir|que tal|pasemos\w* (?:para|a)|dejemos\w* (?:para|a)) (?:voy |paso |seria |para |que sea )*(?P<dia>(?:el |este |pasado |la )?(?:lunes|martes|miercoles|jueves|viernes|sabado|domingo|manana|otra semana|proxima semana)\b.{0,24}?)(?: mejor)?[ ?.!]*$")
    });
    let n = normalizar(t);
    MEJOR.captures(&n).map(|c| format!("mejor voy {}", &c["dia"]))
}

/// «Dígame la verdad», cuando se habla de cómo está uno: que lo revise su mecánico es la respuesta honesta.
fn la_verdad(t: &str, antes: &[Linea], vehiculos: &[Vehiculo]) -> Option<String> {
    static VERDAD: LazyLock<Regex> = LazyLock::new(|| patron(r"^ ?(?:(?:ya|pero|y|a ver|bueno|oiga|amigo) )*(?:digame|dime|diganme|sea|se|hableme|hable|sean)(?: con)?(?: la)?(?: mas)? (?:verdad|sincer\w*|honest\w*|francos?)[ .!?]*$"));
    // Si ya se le habló del mecánico, repetírselo no le contesta (tanda V, 26-dic): eso lo ve `detalles::con_sinceridad`.
    let ya = antes.iter().filter(|l| l.propio).take(4).filter_map(|l| l.texto.as_deref()).any(|t| normalizar(t).contains("mecanico"));
    (!ya && VERDAD.is_match(&normalizar(t)) && hilo::el_de_ahora(antes, vehiculos).is_some()).then(|| "puedo llevar a mi mecanico?".to_owned())
}

/// «¿Si le llevo 4.900 en efectivo me baja algo?»: pide rebaja. No pregunta cómo se paga.
fn ya_dijo_como_paga(t: &str, _: &[Linea], _: &[Vehiculo]) -> Option<String> {
    static EFECTIVO: LazyLock<Regex> = LazyLock::new(|| patron(r"(\d[\d.,]*(?: mil)?(?: dolares)?) (?:en efectivo|de contado|en billete|en cash)\b"));
    let n = normalizar(t);
    (["me baja", "me rebaja", "descuento", "me deja", "me hace precio"].iter().any(|x| n.contains(x)) && EFECTIVO.is_match(&n)).then(|| EFECTIVO.replace(&n, "$1").into_owned())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn patio() -> Vec<Vehiculo> {
        let v = |id, nombre: &str, anio, precio| Vehiculo { id, nombre: nombre.into(), anio: Some(anio), precio: Some(precio), estado: "disponible".into(), ..Default::default() };
        vec![v(1, "Chevrolet Corsa 5P A/C 1.4L", 2002, 3690), v(2, "Hyundai Accent Verna", 2004, 3890), v(3, "Lada 21043", 1993, 2790), v(4, "Lada 115 GL", 2006, 2900), v(5, "Nissan Sentra 1.6", 2009, 4900)]
    }
    fn l(propio: bool, t: &str) -> Linea {
        Linea { texto: Some(t.into()), propio, tipo: "texto".into(), fecha: 0 }
    }

    #[test]
    fn quien_se_corrige_habla_del_ultimo() {
        for (t, queda) in [
            ("perdon el corsa no, el accent", "el accent"),
            ("el corsa no mejor el accent", "el accent"),
            ("no quiero el corsa, quiero el accent", "quiero el accent"),
            ("en vez del corsa el accent", "el accent"),
            ("no es el corsa, es el sentra", "es el sentra"),
        ] {
            assert_eq!(en_claro(t, &[], &patio()).as_deref(), Some(queda), "{t}");
        }
        // Lo que no se corrige se queda igual.
        for t in ["el corsa no tiene aire?", "no tiene el corsa?", "el corsa y el accent", "por qué no me gusta el color del corsa", "el corsa no?", "no mejor el accent", "el corsa no debe nada?"] {
            assert_eq!(en_claro(t, &[], &patio()), None, "{t}");
        }
        assert_eq!(ese_no("lada no me gusta", &patio()).len(), 2);
        assert_eq!(ese_no("no me gusta el corsa", &patio()).len(), 1);
        assert!(ese_no("el corsa no tiene aire?", &patio()).is_empty() && ese_no("el accent", &patio()).is_empty());
    }

    #[test]
    fn suma_lo_que_tiene_y_lo_que_le_llega() {
        for (t, n) in [("tengo 2 mil ahorita y en enero me pagan otros mil", 3000), ("tengo 1500 y mi hermano me presta 1000", 2500), ("cuento con 3.000 y consigo 500 mas", 3500)] {
            assert_eq!(en_claro(t, &[], &patio()), Some(format!("tengo {n} dolares")), "{t}");
        }
        for t in ["tengo 2 mil de entrada y otros mil a plazos", "tengo un corsa 2002 y 1000 mas", "tengo 3 mil o 4 mil", "tengo 3000", "tengo 2000 mas o menos"] {
            assert!(en_claro(t, &[], &patio()).is_none_or(|x| !x.contains("dolares")), "{t}");
        }
        let h = [l(true, "¿Hasta cuánto tienes pensado?"), l(false, "tengo 3000 dolares")];
        assert_eq!(en_claro("entonces cual me alcanza en enero", &h, &patio()).as_deref(), Some("busco algo de hasta 3000 dolares"));
        assert_eq!(en_claro("hasta 5", &h, &patio()).as_deref(), Some("hasta 5 mil"));
        assert_eq!(en_claro("hasta 5", &[l(true, "¿A qué hora vienes?")], &patio()), None);
    }

    #[test]
    fn junta_el_mensaje_con_lo_que_se_hablaba() {
        let h = [l(true, "El precio lo conversamos viéndolo"), l(false, "me interesa el sentra")];
        assert_eq!(en_claro("pero el suyo es 2009", &h, &patio()).as_deref(), Some("que año es"));
        assert_eq!(en_claro("pero el suyo es 2012", &h, &patio()), None);
        assert_eq!(en_claro("digame la verdad", &h, &patio()).as_deref(), Some("puedo llevar a mi mecanico?"));
        let ya = [l(true, "Ven a revisarlo con tu mecánico"), l(false, "me interesa el sentra")];
        assert_eq!(en_claro("digame la verdad", &ya, &patio()), None);
        assert_eq!(en_claro("busco carro pero que no sea automatico", &[], &patio()).as_deref(), Some("busco carro manual"));
        assert_eq!(en_claro("gasolina que no trague mucho", &[], &patio()).as_deref(), Some("uno que gaste poco"));
        assert_eq!(en_claro("no gasta mucho?", &h, &patio()), None);
        assert_eq!(en_claro("uy me salio algo mejor el lunes", &h, &patio()).as_deref(), Some("mejor voy el lunes"));
        assert_eq!(en_claro("y mientras me lo pueden guardar?", &h, &patio()).as_deref(), Some("y mientras me lo separa?"));
        assert_eq!(en_claro("si le llevo los 4900 en efectivo me baja algo", &h, &patio()).as_deref(), Some("si le llevo los 4900 me baja algo"));
        for t in ["quiero uno automatico", "el lunes voy", "me gusta el sentra", "mejor el lunes le escribo"] {
            assert_eq!(en_claro(t, &h, &patio()), None, "{t}");
        }
    }

    /// Los conectores separan lo que pide de lo que lo acompaña (dueño, 25-dic).
    #[test]
    fn los_conectores_dicen_que_parte_es_el_pedido() {
        for (t, queda) in [
            ("mándeme fotos porque no puedo ir a verlo hoy", "mandeme fotos"),
            ("deme la ubicación ya que quiero ir con mi mecánico a revisar el motor", "deme la ubicacion"),
            ("como no puedo ir a verlo, mándeme fotos", "mandeme fotos"),
            ("aunque no tenga los papeles al día, cuál es el último precio", "cual es el ultimo precio"),
            ("quiero ir a verlo en vez de que me mande fotos", "quiero ir a verlo"),
            ("no me importa el trámite sino que tenga buen motor", "tenga buen motor"),
            ("no quiero fotos, solo la ubicación del patio", "solo la ubicacion del patio"),
        ] {
            assert_eq!(en_claro(t, &[], &patio()).as_deref(), Some(queda), "{t}");
        }
        // El motivo se queda si trae un dato, si pregunta algo o si no pide otra cosa.
        for t in [
            "mándeme fotos porque vivo en Loja", "rebájeme porque solo tengo 2500", "por qué está tan barato?", "está barato porque tiene fallas?", "me interesa aunque sea el corsa",
            "quiero el sentra pero cuánto debe", "como está el motor", "me gusta porque es bonito",
        ] {
            assert_eq!(en_claro(t, &[], &patio()), None, "{t}");
        }
    }
}
