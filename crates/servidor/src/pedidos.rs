//! Qué busca exactamente quien no encontró lo suyo: «Corsa de 3 puertas». Se guarda dicho así, y cuando llega un vehículo se compara
//! con eso. A quien solo quiere ese no se le pregunta cuándo viene: se le escribe cuando haya uno (dueño, 22-dic).

use axum::Json;
use axum::extract::{Path, State};
use orbita_datos::catalogo::Vehiculo;
use orbita_datos::flujos::Linea;
use orbita_datos::pedidos;
use orbita_datos::sesiones::Rol;
use orbita_intenciones::{modelos, normalizar};
use serde_json::{Value, json};

use crate::flujos::Situacion;
use crate::{Estado, Fallo, Yo, catalogo, recomendar};

/// Lo que se habló antes de esto ya es otra búsqueda.
const VIGENTE: i64 = 3 * 86_400;

/// «¿No tiene uno más económico?», hablando de un Fiat, no pide el Fiat Uno. Se quita el «uno» que no es un nombre: el nombre lleva
/// «el», «un» o la marca delante.
fn sin_pronombre(t: &str) -> String {
    let n = orbita_intenciones::limpiar(t);
    let p: Vec<&str> = n.split(' ').collect();
    let nombre = |i: usize| i > 0 && matches!(p[i - 1], "el" | "un" | "del" | "al" | "fiat" | "este" | "ese" | "los" | "unos" | "tipo" | "modelo");
    // «Uno», y nada más, contesta a «¿qué modelo busca?».
    p.iter().enumerate().filter(|(i, w)| **w != "uno" || p.len() == 1 || nombre(*i)).map(|x| *x.1).collect::<Vec<_>>().join(" ")
}

/// El modelo que nombra; si solo dice «208», el de la marca de la que se venía hablando.
pub(crate) fn modelo_que_nombra(historia: &[Linea], textos: &[&str]) -> Option<String> {
    let solo_marca = |m: &String| modelos::marca(m) == Some(m.as_str());
    let dicho = textos.iter().rev().find_map(|t| modelos::modelo(t));
    if dicho.as_ref().is_some_and(|m| !solo_marca(m)) {
        return dicho;
    }
    let mut marcas: Vec<&str> = historia.iter().take(20).filter_map(|l| l.texto.as_deref()).filter_map(modelos::marca).collect();
    marcas.dedup();
    marcas.iter().find_map(|m| textos.iter().rev().find_map(|t| modelos::modelo_de(&sin_pronombre(t), m))).or(dicho)
}

/// Cómo se anota lo que busca, con las palabras de siempre: el modelo y sus señas. `None`: no dijo nada preciso.
pub(crate) fn que_busca(s: &Situacion, textos: &[&str]) -> Option<String> {
    let ahora = s.historia.first().map_or(0, |l| l.fecha);
    let hasta = s.historia.iter().position(|l| ahora > 0 && l.fecha > 0 && ahora - l.fecha > VIGENTE).unwrap_or(s.historia.len());
    let reciente = &s.historia[..hasta];
    let suyos: Vec<&str> = reciente.iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).collect();
    let nombrado = modelo_que_nombra(reciente, textos).or_else(|| suyos.iter().take(12).find_map(|t| modelos::modelo(t)));
    // «3 puertas», después de enseñarle los Corsa: habla de un Corsa.
    let modelo = nombrado.or_else(|| {
        let mut v: Vec<String> = crate::hilo::mostrados(reciente, s.vehiculos).iter().filter_map(|v| modelos::modelo(&v.nombre)).collect();
        v.dedup();
        if v.len() == 1 { v.pop() } else { None }
    });
    let g = recomendar::gusto(reciente);
    let senas = g.dicho(modelo.is_none());
    match (modelo, senas.is_empty()) {
        (Some(m), true) => Some(m),
        (Some(m), false) => Some(format!("{m} {senas}")),
        // «Algo económico» o «una camioneta» es casi todo lo que llega: no es un pedido.
        (None, false) if g.cuanto_precisa() >= 2 => Some(senas),
        _ => None,
    }
}

/// Ese vehículo es lo que pidió: es el modelo y nada de lo que se sabe de él lo contradice.
pub(crate) fn cumple(busca: &str, v: &Vehiculo) -> bool {
    let uno = std::slice::from_ref(v);
    let modelo = modelos::modelo(busca);
    // Las señas aparte: «Corsa motor 1.4» nombra el modelo y además dice cómo lo quiere.
    let senas = modelo.as_ref().and_then(|m| busca.strip_prefix(m.as_str())).unwrap_or(busca);
    let linea = Linea { texto: Some(format!("busco uno {senas}")), propio: false, tipo: "texto".into(), fecha: 0 };
    let es_el = match &modelo {
        // Solo la marca: cualquiera de esa marca.
        Some(m) if modelos::marca(m) == Some(m.as_str()) => normalizar(&v.nombre).contains(&normalizar(m)),
        Some(m) => !catalogo::que_le_interesa(&[m.as_str()], None, uno).is_empty(),
        None => true,
    };
    let g = recomendar::gusto(&[linea]);
    es_el && (modelo.is_some() || g.cuanto_precisa() > 0) && g.admite(v)
}

/// Lo que busca ese cliente, para su ficha.
pub(crate) async fn ver(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    let b = &e.0.base;
    if !orbita_datos::bandeja::puede_ver(b, &yo.persona, id).await? {
        return Err(Fallo::NoExiste);
    }
    let v = pedidos::de_la_conversacion(b, yo.persona.empresa, id).await?;
    Ok(Json(json!(v.iter().map(|p| json!({ "id": p.id, "busca": p.busca, "desde": p.creado * 1000 })).collect::<Vec<_>>())))
}

pub(crate) async fn quitar(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    if !pedidos::cerrar(&e.0.base, &yo.persona, id).await? {
        return Err(Fallo::NoExiste);
    }
    Ok(Json(json!({ "quitado": id })))
}

/// Lo que más piden y no hay, para saber qué conviene conseguir.
pub(crate) async fn mas_pedidos(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    if yo.persona.rol != Rol::Dueno {
        return Err(Fallo::NoExiste);
    }
    let v = pedidos::abiertos(&e.0.base, yo.persona.empresa).await?;
    let mut cuentas: std::collections::BTreeMap<String, Vec<(i64, String)>> = Default::default();
    for p in &v {
        let que = modelos::modelo(&p.busca).unwrap_or_else(|| p.busca.clone());
        cuentas.entry(que).or_default().push((p.conversacion, p.busca.clone()));
    }
    let mut v: Vec<_> = cuentas.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1.len()));
    Ok(Json(json!(v.iter().take(50).map(|(que, de)| json!({ "que": que, "cuantos": de.len(), "quienes": de.iter().map(|x| json!({ "conversacion": x.0, "busca": x.1 })).collect::<Vec<_>>() })).collect::<Vec<_>>())))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn v(nombre: &str, anio: i32, precio: i64) -> Vehiculo {
        Vehiculo { nombre: nombre.into(), anio: Some(anio), precio: Some(precio), estado: "disponible".into(), ..Default::default() }
    }

    #[test]
    fn solo_avisa_si_es_lo_que_pidio() {
        let (cinco, tres, sin_decir) = (v("Chevrolet Corsa 5P A/C 1.4L", 2004, 4300), v("Chevrolet Corsa 3P 1.6L", 2003, 3800), v("Chevrolet Corsa Evolution", 2005, 4600));
        for (busca, a, b, c) in [("Corsa de 3 puertas", false, true, true), ("Corsa", true, true, true), ("Corsa hasta $3.800", false, true, false), ("Corsa motor 1.4", true, false, true), ("Vitara", false, false, false), ("Chevrolet del 2005 en adelante", false, false, true)] {
            assert_eq!((cumple(busca, &cinco), cumple(busca, &tres), cumple(busca, &sin_decir)), (a, b, c), "{busca}");
        }
        assert!(cumple("Vitara 4x4 de 3 puertas", &v("Suzuki Vitara 3P 4X4", 1998, 7000)) && !cumple("Vitara 4x4", &v("Suzuki Vitara 5P 4X2", 1998, 7000)));
    }

    #[test]
    fn entiende_el_modelo_por_la_marca_de_la_que_se_hablaba() {
        let l = |propio, t: &str| Linea { texto: Some(t.into()), propio, tipo: "texto".into(), fecha: 0 };
        let h = [l(false, "208"), l(true, "Cuál le gusta más?"), l(true, "Peugeot Berlina 206 XT 2010 · $4.600")];
        assert_eq!(modelo_que_nombra(&h, &["208"]).as_deref(), Some("Peugeot 208"));
        assert_eq!(modelo_que_nombra(&h, &["un vitara"]).as_deref(), Some("Vitara"));
        assert_eq!(modelo_que_nombra(&[l(false, "208")], &["208"]), None);
    }
}
