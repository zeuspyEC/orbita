//! Lo que el dueño le dice a Órbita en su propio chat, con sus palabras: qué días se atiende (`dias.rs`) y qué pasó con un carro («se vendió el
//! Sail», «del Sail di que se vendió»). Se le confirma ahí mismo lo que se entendió. Nada de esto se contesta como a un cliente.

use std::sync::LazyLock;

use orbita_datos::catalogo::{self as guardados, Vehiculo};
use orbita_datos::flujos::{self, Dicho};
use orbita_datos::sqlx::{self, PgPool};
use orbita_datos::cerebro;
use orbita_intenciones::{Regex, normalizar, patron};

use crate::catalogo::Alla;
use crate::flujos::{self as motor, Negocio};
use crate::{Carpetas, catalogo, dias, promesas, tratos};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Carro {
    /// «Se vendió el Sail», «ya reservaron el Corsa».
    Salio,
    /// «Del Sail di que se vendió»: a los clientes se les puede decir.
    DiVendido,
    /// «Del Sail di solo que está reservado».
    DiReservado,
    /// «El Sail sigue disponible», «se cayó la venta».
    Volvio,
}

/// Qué dice de un carro. Una pregunta nunca es una orden.
fn del_carro(texto: &str) -> Option<Carro> {
    static VENDIDO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(se puede|puedes?|podemos|di|dil[ea]s?|digal[ea]s?|decir(les?)?) (decir(les?)? )?(que )?(ya )?(se vendio|esta vendid[oa]|vendid[oa])\b"));
    static RESERVADO: LazyLock<Regex> = LazyLock::new(|| patron(r"\bno (les? )?(digas|diga|se puede decir) (que )?(ya )?se vendio\b|\b(di|dil[ea]s?|digal[ea]s?|decir(les?)?) (solo |solamente |nomas )?(que )?(esta |quedo )?reservad[oa]\b"));
    static VOLVIO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(sigue|todavia esta|aun esta|volvio a estar|vuelve a estar|esta otra vez|otra vez esta|ya esta) (disponible|a la venta)\b|\b(no se vendio|se cayo la venta|no lo compraron|no la compraron|al final no se vendio)\b"));
    static SALIO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(se vendio|se reservo|vendimos|vendi|reservaron|separaron|ya no esta|ya no lo tengo|ya no la tengo)\b"));
    if texto.contains('?') {
        return None;
    }
    let t = normalizar(texto);
    if RESERVADO.is_match(&t) {
        Some(Carro::DiReservado)
    } else if VENDIDO.is_match(&t) {
        Some(Carro::DiVendido)
    } else if VOLVIO.is_match(&t) {
        Some(Carro::Volvio)
    } else if SALIO.is_match(&t) || promesas::lo_vendio(&t) {
        Some(Carro::Salio)
    } else {
        None
    }
}

/// De qué carro habla: si se le puede decir vendido, primero entre los que ya salieron; si sale ahora, entre los que están.
fn de_cual<'a>(texto: &str, que: Carro, v: &'a [Vehiculo]) -> Vec<&'a Vehiculo> {
    let (salidos, libres): (Vec<Vehiculo>, Vec<Vehiculo>) = v.iter().cloned().partition(|x| x.estado != "disponible");
    let orden = if que == Carro::Salio { [libres, salidos] } else { [salidos, libres] };
    let ids: Vec<i64> = orden.iter().map(|lista| catalogo::que_le_interesa(&[texto], None, lista).iter().map(|x| x.0.id).collect::<Vec<_>>()).find(|x| !x.is_empty()).unwrap_or_default();
    v.iter().filter(|x| ids.contains(&x.id)).collect()
}

/// En su chat, esto es para Órbita y no de un cliente que pregunta.
pub(crate) fn es_para_orbita(texto: &str, hoy: i64, v: &[Vehiculo]) -> bool {
    dias::es_orden(texto, hoy) || del_carro(texto).is_some_and(|que| !de_cual(texto, que, v).is_empty())
}

/// Se cayó la venta: vuelve a ofrecerse aquí y en AutoPublicador, y el casillero de «se vendió» se desmarca. Devuelve lo que se le dice.
pub(crate) async fn devuelto(base: &PgPool, c: &Carpetas, empresa: i64, v: &Vehiculo) -> sqlx::Result<String> {
    let nombre = catalogo::hablado(v);
    Ok(match catalogo::vuelve_a_la_venta(base, c, empresa, v).await? {
        Alla::NoSePudo => format!("No pude cambiar {nombre} en AutoPublicador, ahí sigue como {}: cámbialo tú y yo lo ofrezco enseguida.", v.estado),
        alla => format!("{} vuelve a estar a la venta{}.", crate::natural::a_mano(&nombre), if alla == Alla::Cambio { ", también en AutoPublicador" } else { "" }),
    })
}

/// Cómo quedó en AutoPublicador, para añadirlo a lo que se le contesta. Vacío: no hacía falta cambiarlo.
pub(crate) fn como_quedo_alla(alla: Alla, estado: &str) -> String {
    match alla {
        Alla::Cambio => format!("\n\nEn AutoPublicador también quedó como {estado}."),
        Alla::NoSePudo => format!("\n\nNo pude cambiarlo en AutoPublicador: ponlo tú como {estado}."),
        Alla::Igual => String::new(),
    }
}

/// «Me reservaron el Corsa», «ya lo separaron»: todavía no se vendió.
fn reservado(texto: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(reserv\w*|(separ|apart)(aron|o|ad[oa]))\b"));
    R.is_match(&normalizar(texto))
}

fn casillero(alla: Alla) -> &'static str {
    match alla {
        Alla::Cambio => "\n\nEl casillero de AutoPublicador también quedó así.",
        Alla::NoSePudo => "\n\nNo pude cambiar el casillero en AutoPublicador: cámbialo tú, porque lo que diga ahí manda.",
        Alla::Igual => "",
    }
}

async fn carro(base: &PgPool, c: &Carpetas, n: &Negocio, d: &Dicho) -> sqlx::Result<Option<String>> {
    let Some(que) = del_carro(&d.texto) else { return Ok(None) };
    let v = match de_cual(&d.texto, que, &n.vehiculos)[..] {
        [] => return Ok(None),
        [uno] => uno,
        ref varios => {
            let cuales: Vec<String> = varios.iter().map(|x| format!("• {}", catalogo::distinto(x, varios))).collect();
            return Ok(Some(format!("De cuál me hablas?\n{}\n\nEscríbemelo con el año o el color.", cuales.join("\n"))));
        }
    };
    let nombre = catalogo::hablado(v);
    let de = format!("de {nombre}").replace("de el ", "del ");
    Ok(Some(match que {
        Carro::Salio => {
            guardados::dicho_vendido(base, d.empresa, v.id, true).await?;
            let estado = if reservado(&d.texto) { "reservado" } else { "vendido" };
            let alla = como_quedo_alla(catalogo::sale_de_la_venta(base, c, d.empresa, v, estado, None).await?, estado);
            format!("Listo, {nombre} ya no lo ofrezco. A quien pregunte le digo que está reservado y le muestro parecidos.{alla}\n\nSi puedo decir que se vendió, escríbeme «{de} di que se vendió».")
        }
        Carro::DiVendido => {
            // Si todavía constaba a la venta, también deja de ofrecerse.
            if v.estado == "disponible" {
                guardados::dicho_vendido(base, d.empresa, v.id, true).await?;
            }
            guardados::se_puede_decir(base, d.empresa, v.id, true).await?;
            // Lo que diga el casillero de AutoPublicador manda en la próxima lectura: se marca allá también.
            let alla = catalogo::sale_de_la_venta(base, c, d.empresa, v, "vendido", Some(true)).await?;
            format!("Listo, {de} ya puedo decir que se vendió.{}", casillero(alla))
        }
        Carro::DiReservado => {
            guardados::se_puede_decir(base, d.empresa, v.id, false).await?;
            let alla = if v.estado == "vendido" { catalogo::sale_de_la_venta(base, c, d.empresa, v, "vendido", Some(false)).await? } else { Alla::Igual };
            format!("Listo, {de} digo solo que está reservado.{}", casillero(alla))
        }
        Carro::Volvio => devuelto(base, c, d.empresa, v).await?,
    }))
}

/// Lee lo que dijo en su chat, lo aplica y le confirma. `true`: algo cambió, y lo demás de esta vuelta tiene que saberlo.
pub(crate) async fn escuchar(base: &PgPool, c: &Carpetas, n: &Negocio, empresa: i64) -> sqlx::Result<bool> {
    let mut cambio = false;
    for d in flujos::dichos_del_dueno(base, empresa).await? {
        let dicho = match dias::orden(base, n, &d).await? {
            Some(t) => Some(t),
            // «Se cayó la venta del Sail»: si había un trato, es de ese; si no, solo del carro.
            None => match tratos::orden(base, c, n, &d).await? {
                Some(t) => Some(t),
                None => carro(base, c, n, &d).await?,
            },
        };
        if let Some(t) = dicho {
            cerebro::decir_al_dueno(base, empresa, &t, &motor::externo(&format!("dueno:{empresa}:{}", d.mensaje))).await?;
            cambio = true;
        }
        flujos::dicho_leido(base, d.mensaje).await?;
    }
    Ok(cambio)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn entiende_que_paso_con_un_carro() {
        for (t, es) in [
            ("se vendió el sail", Some(Carro::Salio)),
            ("ya vendimos el forsa", Some(Carro::Salio)),
            ("me reservaron el corsa gris", Some(Carro::Salio)),
            ("del sail di que se vendió", Some(Carro::DiVendido)),
            ("del sail sí se puede decir que ya se vendió", Some(Carro::DiVendido)),
            ("del sail no digas que se vendió", Some(Carro::DiReservado)),
            ("del sail diles que está reservado", Some(Carro::DiReservado)),
            ("el sail sigue disponible", Some(Carro::Volvio)),
            ("se cayó la venta del sail", Some(Carro::Volvio)),
            ("se vendió el sail?", None),
            ("tiene el sail", None),
        ] {
            assert_eq!(del_carro(t), es, "{t}");
        }
        for (t, es) in [("me reservaron el corsa gris", true), ("ya lo separaron", true), ("ese ya está apartado", true), ("se vendió el sail", false), ("aparte de eso, se vendió el sail", false)] {
            assert_eq!(reservado(t), es, "{t}");
        }
    }

    #[test]
    fn sabe_de_cual_le_habla() {
        let v = |id, nombre: &str, anio, estado: &str| Vehiculo { id, nombre: nombre.into(), anio: Some(anio), estado: estado.into(), precio: Some(5000), ..Default::default() };
        let patio = [v(1, "Marca Cometa", 2013, "vendido"), v(2, "Marca Cometa", 2015, "disponible"), v(3, "Marca Faro", 2001, "disponible")];
        let de = |t: &str, que| de_cual(t, que, &patio).iter().map(|x| x.id).collect::<Vec<_>>();
        assert_eq!(de("se vendió el cometa", Carro::Salio), [2], "el que estaba a la venta");
        assert_eq!(de("del cometa di que se vendió", Carro::DiVendido), [1], "el que ya salió");
        assert_eq!(de("del faro di que se vendió", Carro::DiVendido), [3], "aunque todavía conste a la venta");
        assert!(es_para_orbita("se vendió el faro", 0, &patio) && !es_para_orbita("ya se vendió", 0, &patio) && !es_para_orbita("quiero el faro", 0, &patio));
    }
}
