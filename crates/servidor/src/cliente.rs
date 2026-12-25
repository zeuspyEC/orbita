//! Quién es el cliente que se tiene al frente, de un vistazo: cómo se llama, qué carro quiere, cuánto tiene, qué tantas ganas se le notan y
//! qué sigue con él. Para que, al entrar a un chat, el dueño sepa con quién habla sin leerlo entero (22-dic).

use axum::Json;
use axum::extract::{Path, State};
use orbita_datos::catalogo::Vehiculo;
use orbita_datos::flujos::Linea;
use orbita_datos::sqlx::{self, PgPool};
use orbita_datos::{avisos, bandeja, pedidos};
use orbita_intenciones::{Intencion, detectar, lugares, normalizar};
use serde_json::{Value, json};

use crate::{Estado, Fallo, Yo, catalogo, flujos as motor, hilo, interes, negociar, perfiles, recomendar, seguimiento, viaje};

/// Más vehículos que estos ya no dicen cuál quiere.
const VARIOS: usize = 3;

/// Los que nombró él, del más reciente al más viejo; si ninguno, los pocos que se le mostraron.
fn le_interesan<'a>(historia: &[Linea], v: &'a [Vehiculo]) -> Vec<&'a Vehiculo> {
    let mut suyos: Vec<&Vehiculo> = vec![];
    for t in historia.iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()) {
        for (x, por) in catalogo::que_le_interesa(&[t], None, v) {
            if por == "nombrado" && !suyos.iter().any(|y| y.id == x.id) {
                suyos.push(x);
            }
        }
        if suyos.len() >= VARIOS {
            break;
        }
    }
    if suyos.is_empty() {
        let vistos = hilo::mostrados(historia, v);
        if vistos.len() <= VARIOS {
            suyos = vistos;
        }
    }
    suyos.truncate(VARIOS);
    suyos
}

/// Lo último que ofreció por un carro.
fn ofrecio(historia: &[Linea]) -> Option<i64> {
    historia.iter().filter(|l| !l.propio).take(40).filter_map(|l| l.texto.as_deref()).find(|t| detectar(t).contains(&Intencion::Oferta)).and_then(|t| negociar::monto(&normalizar(t)))
}

/// Cuánto tarda en contestar por lo general, en segundos. Lo de un día para otro no cuenta: estaba durmiendo.
fn tarda(historia: &[Linea]) -> Option<i64> {
    let mut v: Vec<i64> = historia.windows(2).filter(|w| w[1].propio && !w[0].propio && w[1].fecha > 0).map(|w| w[0].fecha - w[1].fecha).filter(|s| (0..6 * 3600).contains(s)).collect();
    v.sort_unstable();
    v.get(v.len() / 2).copied()
}

/// En dos palabras, para ordenar la vista.
fn temple(ganas: i32) -> &'static str {
    if ganas >= interes::LISTO {
        "Listo para comprar"
    } else if ganas >= 50 {
        "Interesado"
    } else if ganas >= interes::MIRANDO {
        "Tibio"
    } else {
        "Solo mira"
    }
}

/// Se marcó en su ficha que se llevó el carro: se le agradece una vez, si la conversación es de estos días (guía del dueño, 23-dic).
pub(crate) async fn agradecer_la_compra(b: &PgPool, empresa: i64, id: i64) -> sqlx::Result<bool> {
    let hace = orbita_datos::cerebro::etapa(b, empresa, id).await?.and_then(|x| x.1);
    if hace.is_none_or(|d| d > 10) {
        return Ok(false);
    }
    let n = motor::negocio(b, empresa).await?;
    let e = motor::escena(b, &n, id, false).await?;
    let (como, _) = crate::promesas::trato(&e.historia);
    let texto = crate::frases::de("compra_cerrada", &n.frases).split("\n---").next().unwrap_or_default().trim().replace("{trato}", como);
    if texto.is_empty() {
        return Ok(false);
    }
    let texto = motor::completar(b, empresa, Some(id), &texto, &e.historia, n.ajustes.zona).await?;
    orbita_datos::cerebro::mandar_una_vez(b, empresa, id, &crate::natural::a_mano(&crate::natural::sin_punto(&texto)), &motor::externo(&format!("compra:{empresa}:{id}"))).await
}

pub(crate) async fn ver(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>) -> Result<Json<Value>, Fallo> {
    let (b, empresa) = (&e.0.base, yo.persona.empresa);
    if !bandeja::puede_ver(b, &yo.persona, id).await? {
        return Err(Fallo::NoExiste);
    }
    let n = motor::negocio(b, empresa).await?;
    let s = motor::escena(b, &n, id, false).await?;
    let h = &s.historia;
    let g = interes::medir(h, &n.vehiculos, s.ahora, &n.pesos);
    let gusto = recomendar::gusto(h);
    let quien = orbita_datos::flujos::a_quien(b, id).await?;
    let (perfil, escrito) = quien.unwrap_or_default();
    // Lo que escribió una persona manda; si no, se lee de su usuario.
    let nombre = if escrito { Some(perfil.clone()) } else { perfiles::completo(&perfil) };
    let vistos: Vec<Value> = le_interesan(h, &n.vehiculos)
        .into_iter()
        .map(|v| json!({ "nombre": catalogo::corto(v), "precio": v.precio, "estado": v.estado, "id": v.id }))
        .collect();
    let dinero = gusto.dinero.map(|d| json!({ "min": d.min, "max": d.max }));
    // De dónde es y cuánto tarda en venir: con quien viaja se cierra por chat.
    let vive = viaje::de_donde_es(h, viaje::negocio(&n.frases)).map(|d| json!({ "donde": d.dicho(), "region": lugares::region(d.lugar.provincia), "lejos": d.lejos(), "tarda": d.cuanto_tarda() }));
    let suyos = h.iter().filter(|l| !l.propio).count();
    let ultimo = h.iter().find(|l| !l.propio).map(|l| l.fecha * 1000);
    let sigue = seguimiento::agenda(b, empresa, &n).await?;
    let plan = sigue.sigue.iter().find(|p| p.conversacion == id).map(|p| json!({ "para": p.para * 1000, "por": p.por }));
    let detenido = sigue.detenidos.iter().find(|d| d.0 == id).map(|d| d.1);
    let ojo: Vec<String> = avisos::de_la_conversacion(b, empresa, id).await?;
    Ok(Json(json!({
        "nombre": nombre, "perfil": (!perfil.is_empty()).then_some(perfil),
        "ganas": g.puntos, "temple": temple(g.puntos), "porque": g.motivos,
        "vehiculos": vistos,
        "pedidos": pedidos::de_la_conversacion(b, empresa, id).await?.iter().map(|p| json!({ "id": p.id, "busca": p.busca })).collect::<Vec<_>>(),
        "dinero": dinero, "ofrecio": ofrecio(h), "vive": vive,
        "daCambio": h.iter().filter(|l| !l.propio).filter_map(|l| l.texto.as_deref()).any(|t| detectar(t).contains(&Intencion::Cambio)),
        "tarda": tarda(h), "mensajes": suyos, "ultimo": ultimo,
        "sigue": plan, "detenido": detenido, "ojo": ojo,
    })))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn l(propio: bool, t: &str, fecha: i64) -> Linea {
        Linea { texto: Some(t.into()), propio, tipo: "texto".into(), fecha }
    }

    #[test]
    fn resume_a_un_cliente() {
        let v = |id, nombre: &str| Vehiculo { id, nombre: nombre.into(), anio: Some(2005), precio: Some(5000), estado: "disponible".into(), ..Default::default() };
        let patio = [v(1, "Renault Megane"), v(2, "Fiat Mille"), v(3, "Lada Niva")];
        let h = [l(false, "le doy 4600", 500), l(true, "Está en $5.000", 400), l(false, "y el megane?", 390), l(true, "Fiat Mille 2005 · $5.000", 100), l(false, "hola", 90)];
        assert_eq!(le_interesan(&h, &patio).iter().map(|v| v.id).collect::<Vec<_>>(), [1]);
        assert_eq!((ofrecio(&h), tarda(&h)), (Some(4600), Some(290)));
        assert_eq!((temple(90), temple(5)), ("Listo para comprar", "Solo mira"));
    }
}
