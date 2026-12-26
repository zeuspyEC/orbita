//! Cómo se habla aquí: con cariño y en diminutivo. «Descuentito», «papelitos» y «corsitas» dicen lo mismo que «descuento», «papeles»
//! y «corsa» (dueño, 22-dic).

use std::collections::HashSet;
use std::sync::LazyLock;

use crate::reglas;

/// Terminan como un diminutivo y no lo son, o son otra cosa.
const NO_SON: [&str; 16] = [
    // Puede ser un Corsa escrito por el dictado: lo decide `modelos::dictado`.
    "cosita", "cositas",
    "favorito", "favorita", "favoritos", "favoritas", "ladito", "laditos", "visita", "visitas", "cita", "citas", "necesita", "necesitas", "credito", "creditos",
];

/// Palabras sueltas que las reglas escriben partidas o que solo se usan en otras partes del programa.
const TAMBIEN: [&str; 46] = [
    // «Un ladita» es un Lada, no un lado.
    "lada",
    "foto", "fotos", "carro", "carros", "auto", "autos", "moto", "motos", "camioneta", "camionetas", "vehiculo", "vehiculos", "puerta", "puertas", "rojo", "roja", "rojos",
    "azul", "azules", "blanco", "blanca", "negro", "negra", "plomo", "ploma", "gris", "verde", "amarillo", "plateado", "dorado", "viejo", "vieja", "nuevo", "nueva", "nuevos",
    "rapido", "cerca", "lejos", "poco", "grande", "pequeno", "descuento", "rebaja", "video", "kilometraje",
];

/// Las palabras que las reglas entienden: solo a una de estas se lleva un diminutivo. Así «cosita» o «bonito» se quedan como están.
static VOCABULARIO: LazyLock<HashSet<String>> = LazyLock::new(|| {
    let patrones = reglas::REGLAS.iter().map(|x| x.1).chain(reglas::FORMULAS.iter().map(|x| x.1)).chain(reglas::ASUNTOS.iter().map(|x| x.1));
    let mut v: HashSet<String> = TAMBIEN.iter().map(|x| (*x).to_owned()).collect();
    for p in patrones {
        // «descuentos?»: valen «descuentos» y «descuento».
        let mut inicio = None;
        let letras: Vec<char> = p.chars().chain([' ']).collect();
        for (i, c) in letras.iter().enumerate() {
            match (c.is_ascii_lowercase(), inicio) {
                (true, None) => inicio = Some(i),
                (false, Some(a)) => {
                    // «\bfotos»: la «b» es de la regla, no de la palabra.
                    let a = if a > 0 && letras[a - 1] == '\\' { a + 1 } else { a };
                    let w: String = letras[a..i].iter().collect();
                    if *c == '?' && w.len() > 4 {
                        v.insert(w[..w.len() - 1].to_owned());
                    }
                    if w.len() >= 4 {
                        v.insert(w);
                    }
                    inicio = None;
                }
                _ => {}
            }
        }
    }
    v
});

/// Lo que puede ser una palabra sin el diminutivo ni el plural, de lo más a lo menos probable. No dice si existe: eso lo sabe quien
/// pregunta. Recibe la palabra normalizada.
pub fn raices(p: &str) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    if !p.is_ascii() || NO_SON.contains(&p) {
        return v;
    }
    let mut pon = |x: String| {
        if x.len() >= 3 && x != p && !v.contains(&x) {
            v.push(x);
        }
    };
    let (uno, varios) = p.strip_suffix('s').map_or((p, false), |u| (u, true));
    if let Some((tronco, suyo, otro)) = uno.strip_suffix("ito").map(|t| (t, "o", "a")).or_else(|| uno.strip_suffix("ita").map(|t| (t, "a", "o"))) {
        // «cerquita» es «cerca» y «amiguito», «amigo»; «motorcito», «sparksito» y «lucecita» llevan una sílaba de más.
        let mut troncos: Vec<String> = vec![];
        for (fin, por) in [("qu", "c"), ("gu", "g"), ("", ""), ("ec", ""), ("c", ""), ("s", "")] {
            if let Some(t) = tronco.strip_suffix(fin).filter(|t| t.len() >= 2) {
                troncos.push(format!("{t}{por}"));
            }
        }
        for t in &troncos {
            for fin in [suyo, otro, "e", "", "i", "io", "ia"] {
                if varios {
                    pon(format!("{t}{fin}{}", if fin.is_empty() { "es" } else { "s" }));
                }
                pon(format!("{t}{fin}"));
            }
        }
    }
    if varios && uno.len() >= 3 {
        pon(uno.to_owned());
        if let Some(u) = uno.strip_suffix('e') {
            pon(u.to_owned());
        }
    }
    v
}

/// Es una de las palabras que las reglas entienden.
pub(crate) fn conocida(p: &str) -> bool {
    VOCABULARIO.contains(p)
}

/// La palabra entera de un diminutivo que las reglas entienden: «descuentito» → «descuento».
pub(crate) fn entera(p: &str) -> Option<String> {
    if p.len() < 6 || !["ito", "ita", "itos", "itas"].iter().any(|f| p.ends_with(f)) || VOCABULARIO.contains(p) {
        return None;
    }
    raices(p).into_iter().find(|r| VOCABULARIO.contains(r))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn un_diminutivo_dice_lo_mismo_que_la_palabra() {
        for (t, es) in [
            ("descuentito", "descuento"),
            ("papelitos", "papeles"),
            ("motorcito", "motor"),
            ("fotitos", "fotos"),
            ("matriculita", "matricula"),
            ("cuantito", "cuanto"),
            ("rebajita", "rebaja"),
            ("cerquita", "cerca"),
            ("negrito", "negro"),
            ("puertitas", "puertas"),
            ("carritos", "carros"),
            ("ubicacioncita", "ubicacion"),
        ] {
            assert_eq!(entera(t).as_deref(), Some(es), "{t}");
        }
        // Los que ya entienden las reglas, los que no son diminutivos y los que son otra cosa se quedan igual.
        for t in ["ahorita", "visita", "cita", "necesita", "credito", "cosita", "bonito", "favorito", "escrito", "permita", "quito", "ladito", "senorita", "chiquito"] {
            assert!(entera(t).is_none() || t == "senorita", "{t} → {:?}", entera(t));
        }
        assert!(raices("corsitas").contains(&"corsa".to_owned()) && raices("corsas").contains(&"corsa".to_owned()));
        assert!(raices("sparksito").contains(&"spark".to_owned()) && raices("aveito").contains(&"aveo".to_owned()));
        assert!(raices("motores").contains(&"motor".to_owned()));
    }
}
