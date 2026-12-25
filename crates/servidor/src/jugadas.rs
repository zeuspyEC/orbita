//! Qué deja callado al cliente y qué lo mantiene conversando. A uno que preguntó por un 4x4 se le preguntó cuatro veces cuánto dinero tenía, y se fue (23-dic). Al medirlo
//! en todas las charlas de ese negocio se vio que no era solo él: después de «¿cuánto tienes?» deja de escribir la mitad; si se le invita a venir, siguen ocho de cada diez.
//!
//! Órbita lo cuenta cada madrugada en las charlas de ese negocio, sin sacar nada de esa PC, y con eso escoge cómo cerrar cada respuesta. Lo que se probó poco también tiene
//! su oportunidad: puede que en otro patio sea al revés.

use std::collections::HashMap;

use orbita_datos::aprender as guardado;
use orbita_datos::flujos::Linea;
use orbita_datos::sqlx::{self, PgPool};
use orbita_intenciones::{detectar, normalizar};

use crate::aprender::{Ganchos, elegir};
use crate::flujos::Situacion;
use crate::natural;
use crate::sabido::{Que, de_que};

const DATO: &str = "#dato";
const INVITA: &str = "#invita";
const FOTOS: &str = "#fotos";
const DIA: &str = "#dia";
const VENIR: &str = "#venir";
const CIERRA: &str = "#cierra";
const OTRA: &str = "#otra";
const DINERO: &str = "#dinero";
const CUAL: &str = "#cual";

/// Cómo se le cuenta al dueño cada una.
pub(crate) const NOMBRES: [(&str, &str); 9] = [
    (DATO, "darle el dato y ya"),
    (INVITA, "invitarlo a venir, sin preguntarle nada"),
    (FOTOS, "mandarle solo fotos o el catálogo"),
    (DIA, "preguntarle qué día viene"),
    (VENIR, "preguntarle si quiere venir"),
    (CIERRA, "decirle «cualquier cosa me escribes»"),
    (OTRA, "preguntarle otra cosa"),
    (DINERO, "preguntarle cuánto tiene"),
    (CUAL, "preguntarle cuál le gusta"),
];

/// Con qué se empieza, hasta tener lo propio: medido el 24-dic-2026 en 530 respuestas de un patio de autos usados. Cuántas veces, y en cuántas el cliente siguió con
/// algo más que un «ok».
const DE_FABRICA: [(&str, i64, i64); 8] = [(DATO, 228, 194), (INVITA, 18, 15), (FOTOS, 103, 78), (DIA, 14, 9), (CIERRA, 15, 8), (OTRA, 68, 35), (DINERO, 33, 16), (CUAL, 51, 19)];

/// Días de charlas que se miran.
const DIAS: i32 = 120;
/// Con menos no se saca ninguna conclusión: siguen las de fábrica.
const MINIMO: i64 = 60;
/// Lo que se le da al cliente para contestar.
const PLAZO: i64 = 24 * 3600;
const CLASE: &str = "jugadas";

/// Con qué terminó una tanda de mensajes nuestros. `tanda`: del más viejo al más nuevo.
fn como_termina(tanda: &[Linea]) -> &'static str {
    const PUERTA: [&str; 12] = [
        "me escribe", "me avisa", "me confirma", "cualquier cosa", "cualquier duda", "quedo pendiente", "quedo atento", "quedo al pendiente", "estamos en contacto", "cuando tengas", "cuando tenga ", "cuando pueda",
    ];
    const VENGA: [&str; 12] = [" ven ", " venga ", " vengase", " vente ", " visit", " acerque", " acercate", " pase por", " pasa por", " vengan ", " te espero ", " le espero "];
    let archivo = tanda.iter().any(|l| matches!(l.tipo.as_str(), "imagen" | "documento" | "video"));
    let Some(t) = tanda.iter().rev().filter(|l| l.tipo == "texto").find_map(|l| l.texto.as_deref().filter(|t| !t.trim().is_empty())) else {
        return if archivo { FOTOS } else { DATO };
    };
    let n = format!(" {} ", orbita_intenciones::limpiar(t));
    if !t.contains('?') && PUERTA.iter().any(|x| n.contains(x)) {
        return CIERRA;
    }
    match natural::oraciones(t).iter().rev().find_map(|o| de_que(o)) {
        Some(Que::Dinero) => DINERO,
        Some(Que::Cual) => CUAL,
        Some(Que::Dia | Que::Hora) => DIA,
        Some(Que::Venir) => VENIR,
        Some(Que::Ciudad) => OTRA,
        None if t.contains('?') => OTRA,
        None if VENGA.iter().any(|x| n.contains(x)) => INVITA,
        None if archivo && tanda.last().is_some_and(|l| l.tipo != "texto") => FOTOS,
        None => DATO,
    }
}

/// Siguió la charla: dijo algo más que «ok», «listo» o «gracias». Un audio o una foto también es seguir.
fn siguio(suyos: &[Linea]) -> bool {
    suyos.iter().any(|l| {
        matches!(l.tipo.as_str(), "audio" | "imagen" | "video" | "ubicacion")
            || l.texto.as_deref().is_some_and(|t| {
                let i = detectar(t);
                i.iter().any(|i| !i.es_social()) || (i.is_empty() && normalizar(t).split_whitespace().count() > 2)
            })
    })
}

/// Una charla entera, del mensaje más viejo al más nuevo: con qué terminó cada tanda nuestra y si el cliente siguió. Solo cuentan las que contestan a algo que él había
/// escrito y ya tuvieron su día para que conteste.
pub(crate) fn contar(charla: &[Linea], ahora: i64) -> Vec<(&'static str, bool)> {
    let mut v = vec![];
    let mut i = 0;
    let mut el_escribio = false;
    while i < charla.len() {
        if !charla[i].propio {
            el_escribio = true;
            i += 1;
            continue;
        }
        let fin = charla[i..].iter().position(|l| !l.propio).map_or(charla.len(), |n| i + n);
        let ultima = charla[fin - 1].fecha;
        if el_escribio && ahora - ultima > PLAZO {
            let suyos: Vec<Linea> = charla[fin..].iter().take_while(|l| !l.propio && l.fecha - ultima < PLAZO).cloned().collect();
            v.push((como_termina(&charla[i..fin]), siguio(&suyos)));
        }
        i = fin;
    }
    v
}

fn escribir(v: &HashMap<&'static str, (i64, i64)>) -> String {
    let mut v: Vec<String> = v.iter().map(|(k, (n, si))| format!("{k} {n} {si}")).collect();
    v.sort();
    v.join("\n")
}

fn leer(t: &str) -> Ganchos {
    t.lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.split(' ').collect();
            let [k, n, si] = p[..] else { return None };
            Some((k.to_owned(), (n.parse().ok()?, si.parse().ok()?)))
        })
        .collect()
}

/// De madrugada: vuelve a contar las charlas de ese negocio y lo guarda.
pub async fn estudiar(base: &PgPool, empresa: i64, ahora: i64) -> sqlx::Result<()> {
    let mut suma: HashMap<&'static str, (i64, i64)> = HashMap::new();
    let mut charla: Vec<Linea> = vec![];
    let mut de = 0;
    let mut cierra = |charla: &mut Vec<Linea>| {
        for (k, si) in contar(charla, ahora) {
            let x = suma.entry(k).or_default();
            *x = (x.0 + 1, x.1 + i64::from(si));
        }
        charla.clear();
    };
    for (chat, propio, tipo, texto, fecha) in guardado::charlas_enteras(base, empresa, DIAS).await? {
        if chat != de {
            cierra(&mut charla);
            de = chat;
        }
        charla.push(Linea { propio, tipo, texto, fecha });
    }
    cierra(&mut charla);
    let total: i64 = suma.values().map(|x| x.0).sum();
    let si: i64 = suma.values().map(|x| x.1).sum();
    if total >= MINIMO {
        guardado::guardar_modelo(base, empresa, CLASE, &escribir(&suma), si as f64 / total as f64, total as i32, true).await?;
    }
    Ok(())
}

/// Lo último que se midió ahí o, si todavía no hay, lo de fábrica.
pub(crate) async fn sabidas(base: &PgPool, empresa: i64) -> sqlx::Result<Ganchos> {
    Ok(guardado::vigente(base, empresa, CLASE).await?.map(|m| leer(&m.pesos)).filter(|g| !g.is_empty()).unwrap_or_else(de_fabrica))
}

fn de_fabrica() -> Ganchos {
    DE_FABRICA.iter().map(|(k, n, si)| ((*k).to_owned(), (*n, *si))).collect()
}

/// Con qué se cierra después de enseñarle uno: invitarlo o preguntarle cuánto tiene. Manda lo que más deja conversando.
pub(crate) fn cierre(s: &Situacion) -> &'static str {
    const COMO: [(&str, &str); 2] = [(INVITA, "invita_uno"), (DINERO, "cuanto_presupuesta")];
    let mut g = de_fabrica();
    g.extend(COMO.iter().filter_map(|(k, _)| Some(((*k).to_owned(), *s.ganchos.get(*k)?))));
    COMO[elegir(&COMO.map(|x| x.0), &g, s.turno)].1
}

/// «Lo que más mantiene conversando: … Lo que más enfría: …», para el informe del dueño.
pub(crate) fn en_palabras(g: &Ganchos) -> Option<String> {
    let mut v: Vec<(&str, i64, i64)> = NOMBRES.iter().filter_map(|(k, n)| g.get(*k).filter(|x| x.0 >= 10).map(|x| (*n, x.1 * 100 / x.0, x.0))).collect();
    v.sort_by_key(|x| -x.1);
    let (mejor, peor) = (v.first()?, v.last()?);
    (v.len() > 1).then(|| format!("Lo que más los mantiene conversando: {} (siguen {} de cada 100). Lo que más los enfría: {} (siguen {}).", mejor.0, mejor.1, peor.0, peor.1))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const H: i64 = 3600;

    /// «C: …» el cliente, «O: …» el negocio, «F:» una foto nuestra. Un mensaje por minuto, desde el segundo 0.
    fn charla(l: &[&str]) -> Vec<Linea> {
        l.iter()
            .enumerate()
            .map(|(i, x)| {
                let (q, t) = x.split_once(':').unwrap();
                Linea { propio: q != "C", tipo: if q == "F" { "imagen" } else { "texto" }.into(), texto: Some(t.trim().to_owned()).filter(|t| !t.is_empty()), fecha: i as i64 * 60 }
            })
            .collect()
    }

    #[test]
    fn cuenta_con_que_termino_cada_tanda_y_si_el_cliente_siguio() {
        let c = charla(&[
            "C: hola, precio del cometa",
            "O: Está en $8.900 negociable",
            "C: y qué año es?",
            "O: Es del 2016",
            "O: Aparte de tu moto, hasta cuánto podrías completar?",
            "C: listo",
            "O: Cuando tengas claro con cuánto cuentas me escribes",
        ]);
        assert_eq!(contar(&c, 100 * H), [(DATO, true), (DINERO, false), (CIERRA, false)]);
        // Sin su día todavía, no se juzga. Y lo primero que se escribe sin que él haya hablado tampoco cuenta.
        assert_eq!(contar(&c, 2 * H), []);
        assert_eq!(contar(&charla(&["O: Buenas tardes, le interesa un carro?", "C: no"]), 100 * H), []);
    }

    #[test]
    fn reconoce_cada_forma_de_terminar() {
        for (l, es) in [
            (vec!["O: Ven a verlo mañana sin compromiso, lo probamos"], INVITA),
            (vec!["O: Qué día le queda bien para venir a verlo?"], DIA),
            (vec!["O: Lo viene a ver o le cuento más?"], VENIR),
            (vec!["O: Estos son todos los carritos", "F:", "F:"], FOTOS),
            (vec!["F: Marca Cometa 2016", "O: Cuál le gustó más?"], CUAL),
            (vec!["O: Lo prefiere manual o automático?"], OTRA),
            (vec!["O: Con gusto, cualquier duda me escribe"], CIERRA),
        ] {
            assert_eq!(como_termina(&charla(&l)), es, "{l:?}");
        }
    }

    #[test]
    fn se_guarda_y_se_lee_igual_y_se_cuenta_en_palabras() {
        let v: HashMap<&'static str, (i64, i64)> = [(INVITA, (18, 15)), (DINERO, (33, 16)), (CUAL, (4, 0))].into();
        let g = leer(&escribir(&v));
        assert_eq!((g[INVITA], g[DINERO], g[CUAL]), ((18, 15), (33, 16), (4, 0)));
        let t = en_palabras(&g).unwrap();
        assert!(t.contains("invitarlo a venir") && t.contains("siguen 83") && t.contains("cuánto tiene (siguen 48)"), "{t}");
        assert!(leer("basura\n#dia x 3").is_empty());
    }
}
