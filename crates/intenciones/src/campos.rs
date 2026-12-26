//! Qué dato concreto pide un mensaje: «q año», «q cilindraje», «mande foto». A eso se contesta con el dato y nada más (dueño, 22-dic: «a
//! la gente le importa la información, basta»).

use std::sync::LazyLock;

use regex::Regex;

use crate::{Intencion, detectar, normalizar, patron};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Campo {
    Anio,
    Motor,
    Precio,
    Kilometraje,
    Color,
    Caja,
    Combustible,
    Puertas,
    Traccion,
    Aire,
    Matricula,
    Placa,
    Fotos,
    Disponible,
    /// Algo del vehículo que el catálogo no trae: si fue taxi, si tiene airbags.
    Dato,
    Negociable,
    Papeles,
    Traspaso,
    Donde,
    Horario,
    Credito,
    Contado,
}

impl Campo {
    /// Hay que saber de qué vehículo habla para contestarlo.
    pub fn es_del_vehiculo(self) -> bool {
        !matches!(self, Self::Negociable | Self::Papeles | Self::Traspaso | Self::Donde | Self::Horario | Self::Credito | Self::Contado)
    }

    /// La intención con que lo entienden las reglas.
    pub fn intencion(self) -> Intencion {
        match self {
            Self::Anio | Self::Motor | Self::Kilometraje | Self::Color | Self::Caja | Self::Combustible | Self::Puertas | Self::Traccion | Self::Aire => Intencion::Tecnico,
            Self::Precio => Intencion::Precio,
            Self::Matricula => Intencion::Deuda,
            Self::Fotos => Intencion::Fotos,
            Self::Disponible => Intencion::Disponible,
            Self::Dato => Intencion::Dato,
            Self::Negociable => Intencion::Negociable,
            Self::Papeles | Self::Traspaso | Self::Placa => Intencion::Papeles,
            Self::Donde => Intencion::Ubicacion,
            Self::Horario => Intencion::Horario,
            Self::Credito => Intencion::Credito,
            Self::Contado => Intencion::Contado,
        }
    }
}

#[rustfmt::skip]
static CAMPOS: LazyLock<Vec<(Campo, Regex)>> = LazyLock::new(|| {
    [
        (Campo::Anio, r"\b((de |del )?que (ano|modelo)|cual es (el|su) (ano|modelo)|(y |el |su )(ano|modelo)|ano y)\b|\b(ano|modelo)( es| tiene| del (carro|auto))?[ ?!.]*$|^ ?(ano|modelo)\b"),
        (Campo::Motor, r"\b(cilindraje|cilindrada|cuantos (cilindros|cc|litros)|(que|de que|cual es el) motor|motor (que|cuanto|de cuanto|de cuantos)|de cuantos cc|motor (es|sera) (de |un )?[0-9])\b"),
        (Campo::Precio, r"\b(precios?|cuanto (cuesta|cuestan|vale|valen|es|esta|estan|sale|salen|pide|piden|pides|seria|por (el|la|ese|esa))|(que|cual es el) valor|valor (del?|de la)|en cuanto (esta|sale|lo (tiene|vende|da)|la (tiene|vende|da))|a como|costo)\b|^ ?(y )?(cuanto|valor)[ ?!.]*$"),
        (Campo::Kilometraje, r"\b(kilometraje|cuantos (km|kms|kilometros)|(que|cuanto) recorrido|kilometros|kms?)\b"),
        (Campo::Color, r"\b((de )?que color(es)?|(y |el |su )color)\b|\bcolor( es| tiene)?[ ?!.]*$|^ ?color\b"),
        (Campo::Caja, r"\b(transmision|manual o automatic[oa]|automatic[oa] o manual|(es|caja|sera) (manual|mecanic[oa]|automatic[oa])|caja (como|que tal|cual) es|(que|como es la) (tipo de )?caja( es| tiene| trae)?$)\b|^ ?(y |que )?(la )?caja( (de|del|tiene|trae)( (la|el|ese|esa))?( \w+){0,3})?[ ?.]*$|\bes de (cambios|marchas)\b"),
        (Campo::Combustible, r"\b((es )?(a )?(diesel|gasolina)|combustible)\b"),
        (Campo::Puertas, r"\b((de )?cuantas puertas|puertas tiene|(es|son|sera|seria|viene) (de |con |en )?\d puertas?)\b"),
        // «¿Es 4x4?» pregunta por ese; «busco un 4x4» pide que le muestren.
        (Campo::Traccion, r"\b(es|sera|seria|son|ese|este|esta) (un |una |el |la )?(carro |auto |camioneta |jeep )?4 ?(x|por) ?[24]\b|\b4 ?(x|por) ?[24] o 4 ?(x|por) ?[24]\b|\b(tiene|trae|que|cual es la) (doble )?traccion\b|\btraccion (es|delantera|trasera|tiene)\b|\bdoble (transmision|traccion)\b"),
        (Campo::Aire, r"\b(aire acondicionado|(con|tienen?|traen?|y el|y|el) aire|a/c|compresor)\b"),
        (Campo::Matricula, r"\b(matricul\w*|cuanto (debe|adeuda|se debe)|(tiene|que|cuantas) deudas?|deudas?|multas|valores pendientes|(esta |todo )?al dia|anos debe|debe (algo|mucho))\b"),
        (Campo::Placa, r"\b(placas?|que provincia|de donde es la plata)\b"),
        (Campo::Fotos, r"\b(fotos?|fotografias?|imagen\w*|videos?)\b"),
        (Campo::Disponible, r"\b(disponibles?|sigue en venta|(todavia|aun) (lo|la|esta|sigue)|ya (lo|la|se) vend\w+)\b"),
        (Campo::Negociable, r"\b(negociable|rebaj\w*|descuento|ultimo precio|precio (tope|final|ultimo)|(lo|el) (ultimo|minimo)|lo menos|en cuanto (me )?(lo|la) dej\w*|conversable)\b"),
        (Campo::Traspaso, r"\b(traspas\w*|notari\w*)\b"),
        (Campo::Papeles, r"\b(papeles|documentos|a nombre (del?|suyo|tuyo)|a mi nombre|de quien es)\b"),
        (Campo::Donde, r"\b(ubicacion|ubicad[oa]s?|direccion|donde (estan?|quedan?|es|se|lo|la|los|puedo|podemos|tienen?)|como (llego|llegar)|en que (sector|parte))\b"),
        (Campo::Horario, r"\b(horarios?|(a|hasta) que hora|que dias (atienden?|abren?|trabajan?)|atienden|abren)\b"),
        (Campo::Credito, r"\b(credito|financ\w*|cuotas?|a plazos)\b"),
        (Campo::Contado, r"\b(tarjetas?|transferencia|efectivo|formas? de pago|como (es|seria) el pago|diferir)\b"),
    ]
    .into_iter()
    .map(|(c, p)| (c, patron(p)))
    .collect()
});
/// «Cuánto es el traspaso», «cuánto debe», «cuánto gasta» no preguntan el precio del vehículo.
static CUANTO_DE_OTRA_COSA: LazyLock<Regex> = LazyLock::new(|| {
    patron(r"\b(cuanto|valor|costo|precio)( \w+){0,3} (traspaso|notaria|matricula|matriculado|multas|debe|adeuda|gasta|consume|rinde|envio|garantia|presupuest\w*|tiempo|galon)\b|\b(traspaso|notaria|matricula|envio|garantia)( \w+){0,2} (cuanto|que (precio|costo|valor))\b")
});
/// «Qué modelo tiene» pregunta qué hay; «muchos años» se queja de lo viejo.
static NO_ES_EL_ANIO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(que modelo (tiene\w*|tienes|hay|me|seria|busca)|(muchos|demasiados|varios|mas|menos|cuantos) anos)\b"));

/// Los datos que pide, en el orden en que los pide y sin repetir.
pub fn campos(texto: &str) -> Vec<Campo> {
    let t = normalizar(texto);
    let intenciones = detectar(texto);
    let mut v: Vec<(usize, Campo)> = CAMPOS.iter().filter_map(|(c, r)| r.find(&t).map(|m| (m.start(), *c))).collect();
    if intenciones.contains(&Intencion::Dato) {
        v.push((t.len(), Campo::Dato));
        // «¿Cuánta gasolina gasta?», «¿tiene bolsas de aire?»: el dato, no el combustible ni el aire.
        v.retain(|x| !matches!(x.1, Campo::Combustible | Campo::Aire | Campo::Donde | Campo::Motor | Campo::Caja));
    }
    // «¿Tiene doble transmisión?»: si es 4x4, no si es automático.
    if t.contains("doble transmision") {
        v.retain(|x| x.1 != Campo::Caja);
    }
    // «¿Se puede matricular a mi nombre?»: el traspaso, no lo que debe.
    if t.contains("a mi nombre") {
        v.retain(|x| x.1 != Campo::Matricula);
    }
    if CUANTO_DE_OTRA_COSA.is_match(&t) {
        v.retain(|x| x.1 != Campo::Precio);
    }
    if NO_ES_EL_ANIO.is_match(&t) {
        v.retain(|x| x.1 != Campo::Anio);
    }
    // «¿De dónde es la placa?» pregunta la provincia, no dónde queda el patio.
    if v.iter().any(|x| x.1 == Campo::Placa) {
        v.retain(|x| x.1 != Campo::Donde);
    }
    // «El último precio» pide rebaja, no el precio.
    if v.iter().any(|x| x.1 == Campo::Negociable) && !t.contains("cuanto cuesta") && !t.contains("cuanto vale") {
        v.retain(|x| x.1 != Campo::Precio);
    }
    // Quien verá las fotos más tarde no las pide.
    if intenciones.contains(&Intencion::Despues) && !intenciones.contains(&Intencion::Fotos) {
        v.retain(|x| x.1 != Campo::Fotos);
    }
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use Campo::*;

    #[test]
    fn sabe_que_dato_pide_cada_mensaje() {
        for (t, es) in [
            // Un cliente real, 22-dic.
            ("Q cilindraje", &[Motor][..]),
            ("Mande fotos y q año es", &[Fotos, Anio]),
            ("Q año es y q cilindraje", &[Anio, Motor]),
            ("Muchos años", &[]),
            ("qué modelo tiene?", &[]),
            ("precio?", &[Precio]),
            ("cuanto cuesta y de que color es", &[Precio, Color]),
            ("cuánto cuesta el traspaso", &[Traspaso]),
            ("cuánto debe de matrícula", &[Matricula]),
            ("está al día?", &[Matricula]),
            ("es manual o automático", &[Caja]),
            ("kilometraje", &[Kilometraje]),
            ("cuantas puertas", &[Puertas]),
            ("qué motor tiene?", &[Motor]),
            ("el motor es 1.6?", &[Motor]),
            ("ese es 4x4?", &[Traccion]),
            ("es 4x4 o 4x2", &[Traccion]),
            ("tiene doble tracción?", &[Traccion]),
            ("busco un 4x4", &[]),
            ("y ese tiene doble transmisión?", &[Traccion]),
            ("el twingo es de 3 puertas?", &[Puertas]),
            ("tiene aire?", &[Aire]),
            ("el compresor del aire está bueno o dañado?", &[Aire]),
            ("tiene aire acondicionado? funciona el aire? el compresor del aire está bueno o dañado?", &[Aire]),
            ("tiene bolsas de aire?", &[Dato]),
            ("este auto es ex taxi?", &[Dato]),
            ("cuánta gasolina gasta por galón", &[Dato]),
            ("lo último que vale?", &[Negociable]),
            ("dónde están y hasta qué hora atienden", &[Donde, Horario]),
            ("aceptan tarjeta?", &[Contado]),
            ("a crédito dan?", &[Credito]),
            ("los papeles están al día?", &[Papeles, Matricula]),
            ("de dónde es la placa", &[Placa]),
            ("que salga del trabajo reviso las fotos", &[]),
            ("hola buenas tardes", &[]),
            ("busco un carro económico", &[]),
        ] {
            assert_eq!(campos(t), es, "«{t}»");
        }
    }
}
