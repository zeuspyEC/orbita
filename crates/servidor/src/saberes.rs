//! Lo que una persona del negocio ya contestó y el catálogo no trae: «¿es ex taxi?» → «No, es de uso particular». La próxima vez que
//! alguien lo pregunte de ese vehículo, se contesta igual. Nunca se deduce: es lo que se escribió.

use orbita_datos::casos::Caso;
use orbita_datos::cerebro::Saber;

use crate::casos;
use orbita_intenciones::asunto;
use orbita_intenciones::campos::{Campo, campos};

/// Lo que se dijo de ese dato de ese vehículo, si el catálogo no lo trae: «¿qué kilometraje tiene?» → «183 mil».
pub fn del_campo(c: Campo, vehiculo: i64, v: &[Saber]) -> Option<&Saber> {
    v.iter().find(|x| x.vehiculo == Some(vehiculo) && c != Campo::Dato && campos(&x.pregunta) == [c])
}

/// El que contesta a esa pregunta, si hay uno claro. Primero los de ese vehículo; los que valen para todos, después.
pub fn el_que_responde<'a>(texto: &str, vehiculo: Option<i64>, v: &'a [Saber]) -> Option<&'a Saber> {
    let de_eso = asunto(texto);
    let entre = |de: Vec<&'a Saber>| -> Option<&'a Saber> {
        // «¿Es ex taxi?» y «¿fue de taxi?» preguntan lo mismo aunque no se parezcan. Van del más nuevo al más viejo: manda lo último.
        if let Some(a) = de_eso
            && let Some(x) = de.iter().find(|x| asunto(&x.pregunta) == Some(a))
        {
            return Some(x);
        }
        // Cada respuesta es un tema: si dos se parecen casi igual, no se elige ninguna.
        let lista: Vec<Caso> = de.iter().map(|x| Caso { id: x.id, frase: x.pregunta.clone(), tema: x.respuesta.clone(), origen: "chat".into(), usos: 0 }).collect();
        let c = casos::reconocer(texto, &lista)?;
        de.into_iter().find(|x| x.id == c.id)
    };
    vehiculo.and_then(|id| entre(v.iter().filter(|x| x.vehiculo == Some(id)).collect())).or_else(|| entre(v.iter().filter(|x| x.vehiculo.is_none()).collect()))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn s(id: i64, vehiculo: Option<i64>, pregunta: &str, respuesta: &str) -> Saber {
        Saber { id, vehiculo, pregunta: pregunta.into(), respuesta: respuesta.into(), ..Default::default() }
    }

    #[test]
    fn contesta_lo_que_ya_se_contesto_de_ese_vehiculo_y_de_ningun_otro() {
        let v = [s(1, Some(7), "Buenas noches ese auto es ex taxi?", "No, es de uso particular"), s(2, Some(8), "es ex taxi", "Sí, fue taxi"), s(3, None, "entregan factura?", "Sí, con factura")];
        let r = |t: &str, id| el_que_responde(t, id, &v).map(|x| x.id);
        assert_eq!(r("es ex taxi?", Some(7)), Some(1));
        assert_eq!(r("fue ex taxi", Some(8)), Some(2));
        assert_eq!(r("es ex taxi?", Some(9)), None, "de ese no se sabe");
        assert_eq!(r("es ex taxi?", None), None);
        assert_eq!(r("me entregan factura", Some(9)), Some(3), "vale para todos");
        assert_eq!((r("era de taxi?", Some(7)), r("tiene airbags?", Some(7))), (Some(1), None));
    }
}
