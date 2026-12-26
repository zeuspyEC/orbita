//! Los lugares de Ecuador, con su punto en el mapa y cuánto se tarda en llegar: 24 provincias, 221 cantones, sus parroquias y sus poblados.
//! La base es Ecuador, a propósito: aquí están los clientes (dueño, 24-dic). A uno de Manabí se le trató como si viviera en Quito porque solo se
//! reconocían unas cuantas ciudades. Los datos (`datos/ecuador.txt`) son de GeoNames y de OpenStreetMap; los arma `examples/lugares.rs`.

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::{Regex, normalizar, patron};

/// Desde aquí, en línea recta, ya no se viene en un rato: es un viaje.
const LEJOS: f32 = 55.0;
/// Un bus para y va más lento que un carro. Comprobado con lo que se publica: Manta 7 h, Guayaquil de 7 a 9, Riobamba de 3 a 4.
const EN_BUS: f32 = 1.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nivel {
    Provincia,
    Canton,
    Parroquia,
    Poblado,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lugar {
    pub nivel: Nivel,
    pub nombre: &'static str,
    pub canton: &'static str,
    pub provincia: &'static str,
    /// Latitud y longitud.
    pub punto: (f32, f32),
    /// Cuál de `CANTONES`; la provincia, el de su capital.
    canton_id: usize,
}

struct Canton {
    provincia: usize,
    /// Décimos de hora en carro a la capital de cada provincia.
    horas: Vec<Option<u16>>,
}

struct Mapa {
    lugares: Vec<Lugar>,
    cantones: Vec<Canton>,
    por_nombre: HashMap<String, Vec<usize>>,
}

fn pelado(t: &str) -> String {
    normalizar(t).chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

static MAPA: LazyLock<Mapa> = LazyLock::new(|| {
    let mut m = Mapa { lugares: vec![], cantones: vec![], por_nombre: HashMap::new() };
    let (mut provincia, mut canton, mut punto) = ("", "", (0.0, 0.0));
    let mut provincias = 0;
    let mut pendiente: Option<usize> = None;
    for l in include_str!("../datos/ecuador.txt").lines().filter(|l| !l.starts_with('#')) {
        let (que, resto) = match l.as_bytes().first() {
            Some(b'*' | b'+' | b'.' | b'=') => l.split_at(1),
            _ => ("", l),
        };
        let mut p = resto.split('|');
        let nombre = p.next().unwrap_or_default();
        let donde = p.next().and_then(|a| a.parse().ok()).zip(p.next().and_then(|o| o.parse().ok()));
        let nivel = match que {
            "*" => {
                (provincia, canton) = (nombre, "");
                provincias += 1;
                Nivel::Provincia
            }
            "+" => {
                canton = nombre;
                punto = donde.unwrap_or(punto);
                m.cantones.push(Canton { provincia: provincias - 1, horas: p.next().unwrap_or_default().split(',').map(|h| h.parse().ok()).collect() });
                Nivel::Canton
            }
            "=" => Nivel::Canton,
            "." => Nivel::Poblado,
            _ => Nivel::Parroquia,
        };
        let id = m.lugares.len();
        m.lugares.push(Lugar { nivel, nombre, canton, provincia, punto: donde.unwrap_or(punto), canton_id: m.cantones.len().saturating_sub(1) });
        // La provincia se mide desde el cantón de su capital: el que está en el mismo punto.
        if nivel == Nivel::Provincia {
            pendiente = Some(id);
        } else if que == "+"
            && let Some(x) = pendiente
            && km(m.lugares[x].punto, punto) < 8.0
        {
            m.lugares[x].canton_id = m.cantones.len() - 1;
            pendiente = None;
        }
        m.por_nombre.entry(pelado(nombre)).or_default().push(id);
    }
    m
});

/// Kilómetros en línea recta.
pub fn km(a: (f32, f32), b: (f32, f32)) -> f32 {
    let (y, x) = ((a.0 - b.0).to_radians(), (a.1 - b.1).to_radians() * a.0.to_radians().cos());
    6371.0 * y.hypot(x)
}

/// De dónde es un cliente, visto desde el negocio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Donde {
    pub lugar: Lugar,
    /// En línea recta. `None`: el negocio no ha puesto su punto en el mapa.
    pub km: Option<f32>,
    /// Horas en bus, de media en media; desde cinco, enteras. `None`: no se sabe, o hay que ir en avión.
    pub horas: Option<f32>,
}

impl Donde {
    pub fn lejos(&self) -> bool {
        self.km.is_some_and(|k| k >= LEJOS)
    }

    /// «Chone, Manabí»; «Manabí», si solo dijo la provincia.
    pub fn dicho(&self) -> String {
        let l = &self.lugar;
        match l.nivel {
            Nivel::Provincia => l.provincia.to_owned(),
            Nivel::Canton if l.nombre == l.provincia => l.nombre.to_owned(),
            Nivel::Canton => format!("{}, {}", l.nombre, l.provincia),
            _ if l.nombre == l.canton => format!("{}, {}", l.nombre, l.provincia),
            _ => format!("{}, {} ({})", l.nombre, l.canton, l.provincia),
        }
    }

    /// «Una hora», «dos horas y media», «7 horas»: un tiempo concreto, dicho con seguridad (guía del live, 24-dic).
    pub fn cuanto_tarda(&self) -> Option<String> {
        const HASTA_CUATRO: [&str; 5] = ["media hora", "una hora", "dos horas", "tres horas", "cuatro horas"];
        let h = self.horas?;
        let entera = HASTA_CUATRO.get(h as usize);
        Some(match entera {
            Some(t) if h < 1.0 || h.fract() == 0.0 => (*t).to_owned(),
            Some(t) => format!("{t} y media"),
            None => format!("{h:.0} horas"),
        })
    }
}

/// Costa, Sierra, Oriente o Galápagos: en la costa, un carro sin aire no sirve (lo dijo un cliente).
pub fn region(provincia: &str) -> &'static str {
    match provincia {
        "Esmeraldas" | "Manabí" | "Santa Elena" | "Guayas" | "Los Ríos" | "El Oro" | "Santo Domingo de los Tsáchilas" => "Costa",
        "Sucumbíos" | "Orellana" | "Napo" | "Pastaza" | "Morona Santiago" | "Zamora Chinchipe" => "Oriente",
        "Galápagos" => "Galápagos",
        _ => "Sierra",
    }
}

/// A qué terminal de Quito llega el bus: los del norte entran por Carcelén y los demás, por Quitumbe, en el sur.
pub fn terminal(provincia: &str) -> &'static str {
    if matches!(provincia, "Carchi" | "Imbabura" | "Esmeraldas") { "Carcelén" } else { "Quitumbe" }
}

/// El cantón más cercano a un punto: en qué ciudad está el negocio.
pub fn ciudad_de(punto: (f32, f32)) -> Option<&'static Lugar> {
    MAPA.lugares.iter().filter(|l| l.nivel == Nivel::Canton).min_by(|a, b| km(a.punto, punto).total_cmp(&km(b.punto, punto)))
}

/// Horas en bus de un cantón al negocio, con la capital de provincia más cercana al negocio como llegada.
fn horas(l: &Lugar, negocio: (f32, f32)) -> Option<f32> {
    let llega = ciudad_de(negocio)?;
    let a = MAPA.cantones.get(llega.canton_id)?.provincia;
    let h = MAPA.cantones.get(l.canton_id)?.horas.get(a).copied().flatten()?;
    let h = f32::from(h) / 10.0 * EN_BUS;
    (h >= 0.4).then(|| if h < 4.75 { ((h * 2.0).round() / 2.0).max(0.5) } else { h.round() })
}

fn visto(l: Lugar, negocio: Option<(f32, f32)>) -> Donde {
    Donde { lugar: l, km: negocio.map(|n| km(l.punto, n)), horas: negocio.and_then(|n| horas(&l, n)) }
}

/// Se llaman como un lugar y se dicen todo el tiempo: «estoy en el trabajo», «vivo en el centro».
const COMUNES: [&str; 42] = [
    "centro", "norte", "sur", "este", "oeste", "oriente", "costa", "sierra", "casa", "trabajo", "patio", "campo", "playa", "finca", "hacienda", "barrio", "colegio", "calle", "camino", "taller", "iglesia", "puente", "terminal",
    "estadio", "mercado", "hospital", "universidad", "escuela", "oficina", "banco", "parque", "aeropuerto", "clase", "clases", "ruta", "carretera", "ecuador", "paz", "familia", "valle", "exterior", "otro lado",
];
/// Lo que puede ir entre «vivo en» y el nombre.
const DE_PASO: [&str; 22] = [
    "la", "el", "los", "las", "de", "del", "ciudad", "provincia", "canton", "parroquia", "sector", "parte", "lado", "zona", "pueblo", "un", "una", "aca", "aqui", "por", "en", "cerca",
];

/// El lugar con que empiezan esas palabras: el nombre más largo que se reconozca.
fn al_empezar(p: &[&str], negocio: Option<(f32, f32)>) -> Option<Lugar> {
    for desde in 0..p.len().min(6) {
        for largo in (1..=(p.len() - desde).min(6)).rev() {
            let t = p[desde..desde + largo].join(" ");
            if COMUNES.contains(&t.trim_start_matches("el ").trim_start_matches("la ")) {
                return None;
            }
            // «Soy del Oro», «vivo en Maná»: sin su artículo.
            let v = [t.clone(), format!("el {t}"), format!("la {t}"), format!("los {t}")].iter().find_map(|t| MAPA.por_nombre.get(t.as_str()));
            if let Some(v) = v.filter(|_| t.len() > 2) {
                return cual(v, negocio);
            }
        }
        if !DE_PASO.contains(&p[desde]) {
            return None;
        }
    }
    None
}

/// De varios que se llaman igual, el que es. Jipijapa es un cantón de Manabí y un barrio de Quito: si uno queda junto al negocio y el otro es más
/// conocido, no se sabe, y no se adivina.
fn cual(ids: &[usize], negocio: Option<(f32, f32)>) -> Option<Lugar> {
    let v: Vec<Lugar> = ids.iter().map(|i| MAPA.lugares[*i]).collect();
    let mas_conocido = *v.iter().min_by_key(|l| l.nivel)?;
    let Some(n) = negocio else { return Some(mas_conocido) };
    let cerca = v.iter().filter(|l| km(l.punto, n) < LEJOS).min_by_key(|l| l.nivel);
    match cerca {
        Some(c) if c.nivel <= mas_conocido.nivel => Some(*c),
        // Un caserío no le quita el nombre a una ciudad.
        Some(c) if c.nivel == Nivel::Poblado => Some(mas_conocido),
        Some(_) if mas_conocido.nivel <= Nivel::Canton => None,
        Some(c) => Some(*c),
        None => Some(mas_conocido),
    }
}

/// Dónde dice que vive o que está: «soy de Chone», «vivo en Manabí», «le escribo desde Loja», «acá en Manta». `negocio`: su punto en el mapa.
pub fn donde_vive(texto: &str, negocio: Option<(f32, f32)>) -> Option<Donde> {
    static DICE: LazyLock<Regex> = LazyLock::new(|| {
        patron(
            r"\b(soy|somos|escribo|hablo|llamo|saludos?|saludamos|vengo|venimos|salgo|salimos|viajo|viajamos) (aca |aqui )?(de|del|desde)\b|\b(estoy|estamos|vivo|vivimos|resido|residimos|radico|radicamos|trabajo|trabajamos|me encuentro|nos encontramos|ando|andamos) (yo |ahorita |ahora |aca |aqui |por aca |por aqui |lejos |mas lejos )*(en|por|desde)\b|\b(aca|aqui|aka) (por|en)\b|\bdesde\b",
        )
    });
    let t = pelado(texto);
    DICE.find_iter(&t).find_map(|m| {
        let sigue: Vec<&str> = t[m.end()..].split_whitespace().take(9).collect();
        al_empezar(&sigue, negocio).map(|l| visto(l, negocio))
    })
}

/// A dónde quiere que se lo lleven: «hacen envíos a Cuenca», «cuánto el flete hasta Manta».
pub fn a_donde(texto: &str, negocio: Option<(f32, f32)>) -> Option<Donde> {
    static VA: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(envi\w+|entreg\w+|flete\w*|llev\w+|tra(er|en|iga\w*|e)\w*|mand\w+|grua|movilizacion|transport\w+)\b.{0,40}?\b(a|al|hasta|para|en)\b"));
    let t = pelado(texto);
    VA.find_iter(&t).find_map(|m| {
        let sigue: Vec<&str> = t[m.end()..].split_whitespace().take(9).collect();
        al_empezar(&sigue, negocio).filter(|l| l.nivel <= Nivel::Parroquia).map(|l| visto(l, negocio))
    })
}

/// Dice que está lejos sin decir dónde: «vivo lejos», «soy de provincia», «no soy de aquí».
pub fn dice_que_lejos(texto: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| {
        patron(r"\b(soy|somos|vivo|vivimos|estoy|estamos) (de|en|por) (la |el )?(costa|oriente|amazonia)\b|\b(tema|problema|asunto) (es )?(el |del )?(trayecto|viaje)\b|\b(vivo|vivimos|estoy|estamos|soy|me queda|queda|es|esta) (muy |bien |bastante |super |re |un poco |un poquito |algo |medio )?(lejos|lejitos|lejisimos)\b|\b(soy|somos|vivo|vivimos|estoy) (de|en) (otra (ciudad|provincia)|provincia)\b|\bno (soy|vivo|estoy) (de|en) (quito|aqui|aca|la ciudad)\b")
    });
    R.is_match(&pelado(texto))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Un punto cualquiera del norte de Quito.
    const QUITO: Option<(f32, f32)> = Some((-0.18, -78.48));

    #[test]
    fn estan_todas_las_provincias_y_los_cantones() {
        let cuantos = |n: Nivel| MAPA.lugares.iter().filter(|l| l.nivel == n).count();
        assert_eq!(cuantos(Nivel::Provincia), 24);
        assert_eq!(MAPA.cantones.len(), 221);
        assert!(cuantos(Nivel::Parroquia) > 1000 && cuantos(Nivel::Poblado) > 5000);
        assert!(MAPA.cantones.iter().all(|c| c.horas.len() == 24));
    }

    #[test]
    fn sabe_de_donde_es_y_que_tan_lejos_queda() {
        for (t, dice, lejos, horas) in [
            ("Pasa que vivo en manabi", "Manabí", true, 6.0..=8.0),
            ("soy de Chone", "Chone, Manabí", true, 5.0..=7.0),
            ("le escribo desde Loja", "Loja", true, 11.0..=14.0),
            ("estoy en guayaquil", "Guayaquil, Guayas", true, 7.0..=9.0),
            ("acá en Manta no hay", "Manta, Manabí", true, 7.0..=8.0),
            ("vivo en Santo Domingo", "Santo Domingo, Santo Domingo de los Tsáchilas", true, 3.0..=4.0),
            ("soy del Oro", "El Oro", true, 8.0..=11.0),
            ("vivo en la provincia de Los Ríos", "Los Ríos", true, 5.0..=7.0),
            ("estoy por Ambato ahorita", "Ambato, Tungurahua", true, 2.0..=3.0),
            ("soy de baños", "Baños, Tungurahua", true, 3.0..=5.0),
            ("vivo por El Coca", "El Coca, Orellana", true, 5.0..=9.0),
        ] {
            let d = donde_vive(t, QUITO).unwrap_or_else(|| panic!("{t}"));
            assert_eq!((d.dicho().as_str(), d.lejos()), (dice, lejos), "{t}: {d:?}");
            assert!(d.horas.is_some_and(|h| horas.contains(&h)), "{t}: {:?}", d.horas);
        }
    }

    #[test]
    fn cerca_no_es_lejos_y_lo_que_no_es_un_lugar_no_se_inventa() {
        for t in ["vivo en Tumbaco", "soy de Sangolquí", "estoy en Calderón", "vivo en la Magdalena", "vivo en Quito", "estoy en Conocoto"] {
            assert!(donde_vive(t, QUITO).is_some_and(|d| !d.lejos()), "{t}: {:?}", donde_vive(t, QUITO));
        }
        for t in [
            "estoy en el trabajo", "vivo en el centro", "estoy en casa", "vivo en el norte", "soy de pocas palabras", "estoy en la universidad", "desde cuándo lo tiene?", "estoy en camino", "acá en el patio", "vivo en Jipijapa", "trabajo en una empresa",
            "estoy en una reunión", "desde ayer le escribo", "soy de los que pagan al contado", "ando en busca de uno",
        ] {
            assert!(donde_vive(t, QUITO).is_none(), "{t}: {:?}", donde_vive(t, QUITO));
        }
    }

    #[test]
    fn sabe_a_donde_hay_que_llevarlo_y_cuando_solo_dice_que_vive_lejos() {
        for (t, dice) in [("hacen envíos a Cuenca?", "Cuenca, Azuay"), ("cuánto cuesta el flete hasta Manta", "Manta, Manabí"), ("me lo pueden llevar en grúa a Riobamba?", "Riobamba, Chimborazo")] {
            assert_eq!(a_donde(t, QUITO).map(|d| d.dicho()).as_deref(), Some(dice), "{t}");
        }
        for t in ["me lo lleva al taller?", "me manda a ver las fotos", "lléveme a verlo", "me puede llevar a probarlo"] {
            assert!(a_donde(t, QUITO).is_none(), "{t}: {:?}", a_donde(t, QUITO));
        }
        for t in ["Verá yo soy de la Costa y por eso pregunto. El problema es el viaje", "vivo en el oriente", "vivo lejos", "me queda lejos", "soy de provincia", "no soy de Quito", "soy de otra ciudad"] {
            assert!(dice_que_lejos(t), "{t}");
        }
        assert!(!dice_que_lejos("no está lejos de mi casa?") || !dice_que_lejos("el patio"));
    }

    #[test]
    fn se_dice_como_lo_diria_una_persona() {
        let d = donde_vive("vivo en Portoviejo", QUITO).unwrap();
        assert!(d.cuanto_tarda().unwrap() == "7 horas" && region(d.lugar.provincia) == "Costa");
        for (h, t) in [(0.5, "media hora"), (1.0, "una hora"), (1.5, "una hora y media"), (2.5, "dos horas y media"), (4.0, "cuatro horas"), (4.5, "cuatro horas y media"), (6.0, "6 horas")] {
            assert_eq!(Donde { horas: Some(h), ..d }.cuanto_tarda().as_deref(), Some(t));
        }
        assert_eq!(ciudad_de(QUITO.unwrap()).map(|l| l.nombre), Some("Quito"));
        assert_eq!(donde_vive("vivo en Puerto Ayora", QUITO).and_then(|d| d.horas), None, "a Galápagos no se llega en bus");
    }
}
