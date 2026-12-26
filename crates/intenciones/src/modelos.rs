//! Marcas y modelos que la gente nombra, estén o no en el catálogo. Sirve para saber que «de repente tendrá vitara?» pide un
//! carro, y cuál, y para entender un nombre mal escrito o mal oído: después de «Chevrolet», «evou» solo puede ser el Aveo.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;

use crate::habla::raices;
use crate::{normalizar, sonido};

/// Marca; modelos que se reconocen solos; modelos que solo valen con su marca, porque sueltos son palabras corrientes.
#[rustfmt::skip]
const MARCAS: &[(&str, &str, &str)] = &[
    ("Chevrolet", "Aveo, Corsa, Sail, Spark, Optra, Cruze, Captiva, Tracker, D-Max, Luv, Blazer, Trailblazer, Esteem, Gemini, Onix, Cavalier, N300, N200, Silverado, Tahoe, Equinox, Trooper", "Joy, Beat, Groove, Colorado, Rodeo, Vitara, Grand Vitara, Forsa"),
    ("Kia", "Cerato, Sportage, Picanto, Sorento, Carnival, Carens, Pregio, Stonic, Seltos, Sonet", "Rio, Soul"),
    ("Hyundai", "Accent, Tucson, Elantra, Getz, Creta, i10, i20, Atos, HB20, Veloster, Verna", "Matrix, Santa Fe, Venue, Excel, H1"),
    ("Toyota", "Corolla, Yaris, Hilux, Fortuner, RAV4, Prado, 4Runner, Tacoma, Tundra, Land Cruiser, Camry, Starlet, Tercel", "Crown, Stout"),
    ("Nissan", "Sentra, Tiida, Versa, X-Trail, Qashqai, Kicks, Frontier, Navara, Pathfinder, Almera, Murano", "March, Note, Patrol"),
    ("Mazda", "BT-50, Allegro, Demio, CX-3, CX-5, CX-7, CX-9, CX-30", "2, 3, 5, 6, 323, 626"),
    ("Ford", "Ranger, EcoSport, Explorer, F-150, Festiva, Expedition, Bronco", "Escape, Fiesta, Focus, Fusion, Edge"),
    ("Honda", "Civic, CR-V, Accord, Odyssey", "Fit, Pilot, HR-V"),
    ("Volkswagen", "Golf, Jetta, Passat, Amarok, Tiguan, Saveiro, Voyage, Virtus, Nivus, T-Cross, Parati, CrossFox, SpaceFox", "Gol, Polo, Fox, Escarabajo"),
    ("Renault", "Logan, Sandero, Stepway, Duster, Kwid, Clio, Megane, Twingo, Koleos, Captur, Oroch, Scenic, Kangoo", "Symbol, Laguna"),
    ("Fiat", "Palio, Siena, Fiorino, Mobi, Argo, Cronos", "Uno, Punto, Toro, Strada, Mille"),
    ("Peugeot", "", "206, 207, 208, 301, 307, 308, 405, 2008, 3008, Partner"),
    ("Citroën", "Berlingo, Xsara", "C3, C4"),
    ("Mitsubishi", "Montero, Lancer, Outlander, L200, Nativa, ASX, Mirage, Galant", ""),
    ("Suzuki", "Vitara, Grand Vitara, Swift, Forsa, Jimny, Samurai, SX4, Baleno, Celerio, Ertiga, S-Presso, XL7, Gixxer", "Alto, Ignis"),
    ("Chery", "Tiggo, Arrizo", "QQ"),
    ("Great Wall", "Wingle, Haval, Poer, Jolion", "H3, H5"),
    ("Lada", "Niva", "Samara"),
    ("SsangYong", "Rexton, Actyon, Kyron, Korando, Musso, Tivoli", ""),
    ("Daewoo", "Matiz, Lanos, Nubira", "Racer, Cielo, Espero"),
    ("Daihatsu", "Terios", ""),
    ("Jeep", "Cherokee, Wrangler, Renegade", "Compass"),
    ("Subaru", "Forester, Impreza, Outback", "Legacy"),
    ("Dodge", "", "Journey, Durango"),
    ("Bajaj", "Pulsar", ""),
    ("JAC", "", ""), ("Skoda", "", ""), ("DFSK", "", ""), ("Changan", "", ""), ("Jetour", "", ""), ("Geely", "", ""), ("BYD", "", ""), ("BMW", "", ""),
    ("Mercedes", "", ""), ("Audi", "", ""), ("Volvo", "", ""), ("Isuzu", "", ""), ("Yamaha", "", ""), ("KTM", "", ""), ("Kawasaki", "", ""), ("TVS", "", ""), ("Shineray", "", ""),
    // De los que aquí casi nunca hay: «¿tiene un Ferrari?» se entiende igual, y se le dice que no (simulacro del 24-dic).
    ("Ferrari", "", ""), ("Lamborghini", "", ""), ("Porsche", "", ""), ("Tesla", "", ""), ("Maserati", "", ""), ("Land Rover", "Discovery, Freelander", ""), ("Lexus", "", ""),
];

/// Como los escribe la gente.
const ALIAS: [(&str, &str); 24] = [
    ("jip", "Jeep"), ("yip", "Jeep"), ("yeep", "Jeep"),
    // «Al Vitara», «el Vitara», dicho en un audio (un cliente real, 23-dic).
    ("albitara", "Vitara"), ("albitar", "Vitara"), ("elbitara", "Vitara"),
    // «d- Max», «x trail»: la «d» y la «x» sueltas se leen «de» y «por».
    ("de max", "D-Max"), ("por trail", "X-Trail"),
    ("forza", "Forsa"), ("acent", "Accent"), ("gran vitara", "Grand Vitara"), ("eco sport", "EcoSport"), ("chevy", "Chevrolet"), ("wolkswagen", "Volkswagen"),
    ("wosbaguem", "Volkswagen"), ("wosvagen", "Volkswagen"), ("bolsvagen", "Volkswagen"), ("volvaguen", "Volkswagen"), ("fliorino", "Fiorino"), ("ninva", "Niva"),
    ("volswagen", "Volkswagen"), ("hiundai", "Hyundai"), ("hyunday", "Hyundai"), ("mercedes benz", "Mercedes"),
];

/// «Un corsita», dictado al teléfono, sale «un cosita» (dueño y clientes, 22-dic). «Una cosita» sí es otra cosa: solo se cambia donde
/// la palabra corriente no cabe («el cosita gris», «cositas tiene»). Recibe y devuelve texto normalizado.
pub fn dictado(t: &str) -> Cow<'_, str> {
    const DE_HOMBRE: [&str; 13] = ["el", "un", "los", "unos", "ese", "esos", "este", "estos", "del", "al", "algun", "otro", "otros"];
    const DE_MUJER: [&str; 13] = ["la", "una", "las", "unas", "esa", "esas", "esta", "estas", "alguna", "algunas", "otra", "otras", "que"];
    const TIENE: [&str; 5] = ["tiene", "tienen", "tienes", "hay", "busco"];
    const COLORES: [&str; 16] = [
        "gris", "grises", "plomo", "plomito", "azul", "azules", "rojo", "rojos", "negro", "negros", "blanco", "verde", "plateado", "dorado", "wind", "evolution",
    ];
    // Un modelo que en un audio sale como una palabra corriente (clientes reales, 23-dic): «un guitarra», porque la guitarra es «una», y «el
    // cautiva», que con artículo no puede ser otra cosa.
    for (mal, bien, solo_de_hombre) in [("guitarra", "vitara", true), ("cautiva", "captiva", false)] {
        let con = |d: &&str| t.starts_with(&format!("{d} {mal}")) || t.contains(&format!(" {d} {mal}"));
        if t.contains(mal) && (DE_HOMBRE.iter().any(&con) || (!solo_de_hombre && DE_MUJER.iter().any(con))) {
            return Cow::Owned(t.replace(mal, bien));
        }
    }
    // «El peuyo 206»: así suena y así lo escriben.
    static COMO_SUENA: LazyLock<Vec<(crate::Regex, &str)>> = LazyLock::new(|| {
        [(r"\b(peuyos?|peujots?|peuyots?|pellots?|peyots?|peyos?|pegots?|peugots?|peugeos?|pejots?|pellos? (?:20|30))\b", "peugeot"), (r"\b(renol|renolt|renold|reno|renaul|renaol)\b", "renault"), (r"\b(chebrole|chevrole|shebrole|chebi|chevi)\b", "chevrolet"), (r"\b(jiunday|yundai|hiunday|jundai|hundai|hyunday)\b", "hyundai"), (r"\b(folsvagen|volsvagen|wolsvagen|folkswagen|bolsvagen|volvagen|volsguagen|wolkswagen)\b", "volkswagen"), (r"\b(sitroen|citroe|sitroe)\b", "citroen"), (r"\b(chanan|changam|shangan|changhan|changuan|chagan)\b", "changan"), (r"\b(acent|asent|axent|aksent|accen)\b", "accent")]
            .into_iter()
            .map(|(r, b)| (crate::patron(r), b))
            .collect()
    });
    if let Some((r, bien)) = COMO_SUENA.iter().find(|(r, _)| r.is_match(t)) {
        return Cow::Owned(r.replace_all(t, *bien).into_owned());
    }
    if !t.contains("cosita") {
        return Cow::Borrowed(t);
    }
    let sola = |p: &str| p.trim_matches(|c: char| !c.is_ascii_alphanumeric()).to_owned();
    let p: Vec<&str> = t.split(' ').collect();
    let limpias: Vec<String> = p.iter().map(|x| sola(x)).collect();
    let mut v: Vec<String> = Vec::with_capacity(p.len());
    for (i, x) in p.iter().enumerate() {
        let antes = i.checked_sub(1).map_or("", |n| limpias[n].as_str());
        let sigue = limpias.get(i + 1).map_or("", String::as_str);
        let numero = sigue.starts_with(|c: char| c.is_ascii_digit());
        let es = matches!(limpias[i].as_str(), "cosita" | "cositas")
            && !DE_MUJER.contains(&antes)
            && (DE_HOMBRE.contains(&antes)
                || TIENE.contains(&sigue)
                || COLORES.contains(&sigue)
                || numero
                || (TIENE.contains(&antes) && matches!(sigue, "" | "de" | "en" | "disponible" | "disponibles" | "a" | "amigo" | "mi")));
        v.push(if es { x.replace("cositas", "corsa").replace("cosita", "corsa") } else { (*x).to_owned() });
    }
    Cow::Owned(v.join(" "))
}

/// Cómo se compara: sin espacios, guiones ni letras dobles, y como suena («bitara», «Vitara»; «d max», «dmax», «D-Max»).
fn clave(t: &str) -> String {
    let mut s = sonido(&normalizar(t).chars().filter(char::is_ascii_alphanumeric).collect::<String>());
    let mut antes = None;
    s.retain(|c| antes.replace(c) != Some(c) || c.is_ascii_digit());
    s
}

/// Lo que queda de un nombre al quitarle las vocales: lo que mejor sobrevive a un audio.
fn huesos(clave: &str) -> String {
    clave.chars().filter(|c| !"aeiou".contains(*c)).collect()
}

fn distancia(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut fila: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut esquina = std::mem::replace(&mut fila[0], i + 1);
        for (j, y) in b.iter().enumerate() {
            let nuevo = (esquina + usize::from(x != *y)).min(fila[j] + 1).min(fila[j + 1] + 1);
            esquina = std::mem::replace(&mut fila[j + 1], nuevo);
        }
    }
    fila[b.len()]
}

struct Nombre {
    /// Cómo se le dice a una persona: «Vitara», «Kia Rio».
    dicho: String,
    marca: &'static str,
    /// Solo el modelo y con su marca, para comparar.
    solo: String,
    entero: String,
}

struct Guia {
    modelos: Vec<Nombre>,
    /// Clave → modelo (posición) o marca.
    sueltos: HashMap<String, Result<usize, &'static str>>,
}

static GUIA: LazyLock<Guia> = LazyLock::new(|| {
    let lista = |t: &'static str| t.split(',').map(str::trim).filter(|x| !x.is_empty());
    let mut g = Guia { modelos: vec![], sueltos: HashMap::new() };
    for (marca, solos, con_marca) in MARCAS {
        g.sueltos.insert(clave(marca), Err(marca));
        for (m, solo) in lista(solos).map(|m| (m, true)).chain(lista(con_marca).map(|m| (m, false))) {
            let entero = clave(&format!("{marca} {m}"));
            // La hache no suena: «HR-V» o «H1», solos, quedarían en casi nada y se confundirían con cualquier cosa.
            if solo && clave(m).len() >= 3 {
                g.sueltos.insert(clave(m), Ok(g.modelos.len()));
            }
            g.sueltos.insert(entero.clone(), Ok(g.modelos.len()));
            g.modelos.push(Nombre { dicho: if solo { m.to_owned() } else { format!("{marca} {m}") }, marca, solo: clave(m), entero });
        }
    }
    for (escrito, es) in ALIAS {
        let destino = g.sueltos[&clave(es)];
        g.sueltos.insert(clave(escrito), destino);
    }
    g
});

/// El único modelo que cumple; con dos posibles, ninguno.
fn unico(cumple: impl Fn(&Nombre) -> bool) -> Option<&'static Nombre> {
    let mut v = GUIA.modelos.iter().filter(|m| cumple(m));
    v.next().filter(|_| v.next().is_none())
}

/// El modelo que nombra un mensaje; si solo dice la marca, la marca. Lo más preciso gana: «kia rio» es el Rio, no «Kia».
pub fn modelo(texto: &str) -> Option<String> {
    let normal = normalizar(texto);
    let normal = dictado(&normal);
    let p: Vec<&str> =
        normal.split(|c: char| !c.is_ascii_alphanumeric()).filter(|x| !x.is_empty()).map(|x| if x == "vw" { "volkswagen" } else { x }).collect();
    // «Qué onda»: saluda. No pide un Honda.
    let p: Vec<&str> = p.iter().enumerate().filter(|(i, w)| **w != "onda" || *i == 0 || !matches!(p[i - 1], "que" | "q" | "k" | "ke" | "buena" | "mala" | "esa")).filter(|(_, w)| !SUENAN_A_MARCA.contains(w)).map(|x| *x.1).collect();
    let mut marca = None;
    // De a tres palabras, de a dos y sueltas: «toyota land cruiser», «x trail», «vitara».
    for n in [3, 2, 1] {
        for w in p.windows(n) {
            match GUIA.sueltos.get(&clave(&w.concat())) {
                Some(Ok(i)) => return Some(GUIA.modelos[*i].dicho.clone()),
                Some(Err(m)) => marca = marca.or(Some(*m)),
                None => {}
            }
        }
    }
    // «Corsas», «corsita», «sparksito»: el mismo modelo, en plural o con cariño.
    for w in p.iter().filter(|w| w.len() >= 4 && !CORRIENTES.contains(w)) {
        for r in raices(w) {
            match GUIA.sueltos.get(&clave(&r)) {
                Some(Ok(i)) => return Some(GUIA.modelos[*i].dicho.clone()),
                Some(Err(m)) => marca = marca.or(Some(*m)),
                None => {}
            }
        }
    }
    // Un nombre a medio decir se busca solo entre los de la marca que lo acompaña, y solo si no hay dos que encajen.
    if let Some(m) = marca {
        let donde = p.iter().position(|x| GUIA.sueltos.get(&clave(x)) == Some(&Err(m)));
        let siguen = donde.map_or(&[][..], |i| &p[i + 1..]);
        for n in [2, 1] {
            let Some(w) = siguen.get(..n) else { continue };
            let dicho = clave(&w.concat());
            if dicho.len() < 3 || dicho.chars().any(|c| c.is_ascii_digit()) {
                continue;
            }
            let casi = unico(|x| x.marca == m && x.solo.len() >= 3 && distancia(&dicho, &x.solo) == 1);
            let hueso = huesos(&dicho);
            let igual = unico(|x| x.marca == m && huesos(&x.solo) == hueso && x.solo.len().abs_diff(dicho.len()) <= 1);
            if let Some(x) = casi.or(igual.filter(|_| n == 1 && !hueso.is_empty() && !CORRIENTES.contains(&w[0]))) {
                return Some(x.dicho.clone());
            }
        }
        return Some(m.to_owned());
    }
    // La marca y el modelo pegados o partidos en un audio: «kiarri», «hyundatu san».
    for n in [2, 1] {
        for w in p.windows(n) {
            let dicho = clave(&w.concat());
            let margen = match dicho.len() {
                0..=4 => continue,
                5..=9 => 1,
                l => l.div_ceil(4),
            };
            // Con un nombre largo se perdona más, si al menos empieza igual.
            let empieza = |m: &Nombre| dicho.len() < 10 || m.entero.get(..3) == dicho.get(..3);
            let mejor = GUIA.modelos.iter().filter(|m| empieza(m)).map(|m| distancia(&dicho, &m.entero)).min().filter(|d| *d <= margen);
            if let Some(d) = mejor
                && let Some(x) = unico(|m| empieza(m) && distancia(&dicho, &m.entero) == d)
            {
                return Some(x.dicho.clone());
            }
        }
    }
    None
}

/// La marca de lo que nombra: «Corsa» es Chevrolet.
pub fn marca(texto: &str) -> Option<&'static str> {
    let m = modelo(texto)?;
    MARCAS.iter().find(|x| x.0 == m).map(|x| x.0).or_else(|| GUIA.modelos.iter().find(|x| x.dicho == m).map(|x| x.marca))
}

/// «208», a secas, hablando de Peugeot: un modelo que solo se entiende con su marca. Las cifras cortas («el 3») no se adivinan.
pub fn modelo_de(texto: &str, marca: &str) -> Option<String> {
    let t = normalizar(texto);
    let p: Vec<&str> = t.split(|c: char| !c.is_ascii_alphanumeric()).filter(|x| !x.is_empty()).collect();
    if p.len() > 6 {
        return None;
    }
    let vale = |w: &&&str| w.len() >= 3 || (w.len() == 2 && w.starts_with(|c: char| c.is_ascii_alphabetic()) && w.ends_with(|c: char| c.is_ascii_digit()));
    p.iter().filter(vale).filter(|w| !CORRIENTES.contains(w)).find_map(|w| {
        // Con sus letras tal cual: «una» no es el Uno.
        let entero = clave(&format!("{marca} {w}"));
        GUIA.modelos.iter().find(|m| m.marca == marca && m.entero == entero && normalizar(&m.dicho).ends_with(*w)).map(|m| m.dicho.clone())
    })
}

/// Modelos que sueltos son palabras corrientes («uno», «punto», «alto»): en plural o en diminutivo no se toman por el vehículo.
pub fn es_corriente(p: &str) -> bool {
    static SOLO_CON_MARCA: LazyLock<Vec<String>> =
        LazyLock::new(|| MARCAS.iter().flat_map(|m| m.2.split(',')).map(|x| normalizar(x.trim())).filter(|x| !x.is_empty()).collect());
    SOLO_CON_MARCA.iter().any(|x| x == p) || CORRIENTES.contains(&p)
}

/// Lo que suele seguir a una marca sin ser un modelo.
/// Palabras de todos los días que suenan como una marca: «me llama la atención» se leía «Yamaha» y «a diario al trabajo», «Kia Rio». Salió de pasar por aquí todas las palabras
/// de las conversaciones del negocio (25-dic).
const SUENAN_A_MARCA: [&str; 9] = ["llama", "llamas", "llaman", "llamo", "llame", "llamar", "diario", "diaria", "diarios"];

const CORRIENTES: [&str; 24] = [
    "que", "del", "de", "el", "la", "los", "las", "un", "una", "en", "por", "para", "con", "y", "o", "si", "no", "mas", "muy", "hay", "es", "ya", "tiene", "tienen",
];

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn reconoce_modelos_como_los_escribe_la_gente() {
        for (t, m) in [
            ("De repente tendrá vitara ?", Some("Vitara")),
            ("tienes la bitara", Some("Vitara")),
            ("vi una camioneta d- Max del 2008", Some("D-Max")),
            ("tiene la dmax", Some("D-Max")),
            ("El x trail cuánto", Some("X-Trail")),
            ("busco un kia rio", Some("Kia Rio")),
            ("algo en Toyota", Some("Toyota")),
            ("toyota corolla 2010", Some("Corolla")),
            ("un volkswagen gol", Some("Volkswagen Gol")),
            ("vw gol del 2015", Some("Volkswagen Gol")),
            ("un suzuki forza 1", Some("Forsa")),
            ("tiene mazda 3?", Some("Mazda 3")),
            ("hyundai santa fe", Some("Hyundai Santa Fe")),
            // En plural, con cariño y como los escribe el dictado.
            ("Corsas tiene", Some("Corsa")),
            ("tiene corsitas?", Some("Corsa")),
            ("un sparksito", Some("Spark")),
            ("el aveito", Some("Aveo")),
            ("vitaritas hay", Some("Vitara")),
            ("tengo un cosita, el cosita gris", Some("Corsa")),
            ("cositas tiene", Some("Corsa")),
            ("tiene cositas?", Some("Corsa")),
            ("los cositas cuánto", Some("Corsa")),
            ("una cosita más, a qué hora atienden", None),
            ("le pregunto una cosita", None),
            ("esa cosita que suena", None),
            ("tiene cositas que arreglar", None),
            ("unos puntos más", None),
            ("a un ladito", None),
            ("me hace un descuentito", None),
            // Palabras corrientes, no modelos.
            ("mañana voy al rio con mi familia", None),
            ("es una fiesta en el punto de siempre", None),
            ("tal vez uno 3 puertas", None),
            ("tiene el 1?", None),
            ("me da un alto valor", None),
            ("espero su respuesta", None),
            ("la parte central del motor", None),
            ("me alegro mucho", None),
            ("gracias amigo", None),
            ("", None),
        ] {
            assert_eq!(modelo(t).as_deref(), m, "{t}");
        }
    }

    /// Seis de los siete errores de marca del oído elegido, en las 25 frases con que se midió (docs/VOZ.md).
    #[test]
    fn reconoce_los_nombres_mal_oidos() {
        for (t, m) in [
            ("cuánto sería lo último por el kiarri", "Kia Rio"),
            ("el hyundatu san tiene la matrícula al día", "Tucson"),
            ("me interesa el suzuki gran vitara", "Grand Vitara"),
            ("todavía tiene disponible el chevrolet evou del 2010", "Aveo"),
            ("cuánto debe de multas ese renon logan", "Logan"),
            ("cuántos kilómetros tiene recorridos el toyota ilux", "Hilux"),
            // Tan cerca del Gol como del Golf: no se adivina.
            ("reciben un volkswagen gold del 2008", "Volkswagen"),
        ] {
            assert_eq!(modelo(t).as_deref(), Some(m), "{t}");
        }
        // El número solo vale con su marca a la vista.
        for (t, m, es) in [("208", "Peugeot", Some("Peugeot 208")), ("y el 2008?", "Peugeot", Some("Peugeot 2008")), ("un c4", "Citroën", Some("Citroën C4")), ("208", "Chevrolet", None), ("el 3", "Mazda", None), ("una foto", "Fiat", None)] {
            assert_eq!(modelo_de(t, m).as_deref(), es, "{t}");
        }
        assert_eq!((marca("tiene corsa?"), marca("algo en Peugeot"), marca("hola")), (Some("Chevrolet"), Some("Peugeot"), None));
        assert_eq!((modelo("El wosbaguem").as_deref(), modelo("Lada ninva").as_deref(), modelo("Y el Fiat fliorino Fire").as_deref()), (Some("Volkswagen"), Some("Niva"), Some("Fiorino")));
        // Con la marca sola, no se inventa el modelo.
        for (t, m) in [("tiene algo en chevrolet del 2010", "Chevrolet"), ("un kia que no sea muy caro", "Kia"), ("busco toyota o nissan", "Toyota")] {
            assert_eq!(modelo(t).as_deref(), Some(m), "{t}");
        }
    }
}
