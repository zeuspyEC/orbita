//! Las ganas de comprar que se notan en lo que escribe un cliente: que le urge, que lo necesita, que tiene el dinero, que
//! ya se decidió… o que solo está mirando. No dicen qué contestar (eso es [`crate::Intencion`]): dicen cómo llevarlo.

use std::sync::LazyLock;

use regex::Regex;

use crate::{normalizar, patron};

macro_rules! senales {
    ($($v:ident = $t:literal, $d:literal, $r:expr;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Senal { $($v),* }

        impl Senal {
            pub const TODAS: &[Self] = &[$(Self::$v),*];

            pub fn texto(self) -> &'static str {
                match self { $(Self::$v => $t),* }
            }

            /// Como se le explica al dueño.
            pub fn motivo(self) -> &'static str {
                match self { $(Self::$v => $d),* }
            }
        }

        static REGLAS: LazyLock<Vec<(Senal, Regex)>> = LazyLock::new(|| vec![$((Senal::$v, patron($r))),*]);
    };
}

senales! {
    Urgencia = "urgencia", "Le urge",
        r"\b(urgente\w*|urgencia|me urge|urge|lo antes posible|cuanto antes|lo mas (?:pronto|rapido)(?: posible)?|de inmediato|inmediatamente|hoy mismo|para (?:ya|hoy|hoy mismo|manana mismo|esta semana)|(?:necesito|quiero|busco) (?:un |una |el |la )?(?:\w+ )?(?:ya|urgente|esta semana)|estoy apurad[oa]|ando apurad[oa]|tengo apuro)\b";
    Necesidad = "necesidad", "Lo necesita para algo concreto",
        r"\b(me hace falta|me (?:quede|quedo) sin (?:carro|auto|vehiculo|moto)|se me (?:dano|danio|fundio|acabo|murio) (?:el|mi) (?:carro|auto|vehiculo|motor)|me (?:robaron|chocaron) (?:el|mi) (?:carro|auto|vehiculo)|vendi mi (?:carro|auto|vehiculo)|(?:necesito|necesitaria) (?:un|una|el|algun|comprar) ?(?:carr\w+|aut\w+|vehicul\w+|camionet\w+|movilizarme)?|para (?:el |mi |la |mis )?(?:trabaj\w+|negocio|uber|taxi|indrive|entregas|repartos|fletes|familia|espos[oa]|mujer|mama|papa|hij[oa]s?|universidad|emprendimiento|viajar)|mi primer (?:carro|auto|vehiculo))\b";
    Dinero = "dinero", "Tiene con qué pagar",
        r"\b((?:ya )?tengo (?:ya )?(?:la plata|el dinero|el efectivo|efectivo|el monto|completo|todo el dinero|lista la plata|listo el dinero)|(?:pago|pagaria|le pago|compro|seria|es) (?:de |al |en |todo al )?(?:contado|efectivo)|(?:se lo|te lo|le|lo) (?:transfiero|deposito|pago)(?: (?:hoy|ya|ahora|completo|todo))?|(?:dejar|dejarle|le dejo|puedo dejar|mandar|doy) (?:un |una |algo de )?(?:abono|sena|separacion|anticipo|adelanto)|(?:quiero|puedo|como|para|me lo puede|se puede) (?:separar\w*|reservar\w*|apartar\w*))\b";
    Decidido = "decidido", "Habla de llevárselo",
        r"\b(me (?:lo|la) llevo|(?:lo|la) quiero|quiero (?:comprar\w*|ese|esa|ese mismo)|(?:lo|la) compro|hagamos (?:negocio|trato)|hacemos (?:negocio|trato)|cerr(?:amos|emos) (?:el )?(?:trato|negocio)?|me interesa (?:mucho|bastante|full|de verdad)|me encant[ao]|estoy decidid[oa]|si me (?:gusta|convence) (?:me )?(?:lo|la) (?:llevo|compro)|(?:cuanto|en cuanto) (?:es|seria|me (?:lo|la) deja)(?: en)? ?(?:lo )?(?:ultimo|menos|minimo)|ultimo precio)\b";
    Acompanado = "acompanado", "Vendría con alguien que decide o revisa",
        r"\b(?:con|a|para que lo vea) (?:mi|el|un) (?:mecanico|maestro|espos[oa]|mujer|marido|papa|mama|herman[oa]|hij[oa]|soci[oa])\b";
    Mira = "mira", "Solo está mirando",
        r"\b(solo (?:pregunt\w+|estoy (?:viendo|mirando|preguntando|averiguando)|estaba (?:viendo|preguntando)|era (?:una )?(?:pregunta|consulta)|queria saber|viendo|mirando|consultaba)|por curiosidad|de curios[oa]|sin apuro|no hay apuro|no tengo apuro|mas adelante|(?:el )?(?:proximo|otro|siguiente) (?:mes|ano)|en unos meses|por (?:el momento|ahora) no|todavia no (?:compro|voy a comprar|estoy|tengo)|aun no (?:compro|estoy|tengo)|estoy (?:reuniendo|ahorrando|juntando)|cuando (?:reuna|tenga|junte))\b";
    SinDinero = "sin_dinero", "Hoy no tiene cómo pagar",
        r"\b(no (?:tengo|tendria|cuento con) (?:la plata|el dinero|el efectivo|efectivo|dinero|plata|todo|completo|esa cantidad)|no me alcanza|(?:a|con|dan|tienen|seria a|por) (?:credito|cuotas|plazos|financiamiento)|financia\w+|diferir\w*|cuanto (?:es|seria|sale) (?:la |de )?(?:entrada|cuota))\b";
}

/// Lo que se nota en un mensaje suelto.
pub fn senales(texto: &str) -> Vec<Senal> {
    let t = normalizar(texto);
    let mut v: Vec<Senal> = REGLAS.iter().filter(|(_, r)| r.is_match(&t)).map(|x| x.0).collect();
    // «No es urgente», «no me urge»: lo contrario de tener prisa.
    if v.contains(&Senal::Urgencia) && NIEGA.is_match(&t) {
        v.retain(|s| *s != Senal::Urgencia);
        if !v.contains(&Senal::Mira) {
            v.push(Senal::Mira);
        }
    }
    // «No tendría el efectivo» no es tener con qué pagar.
    if v.contains(&Senal::SinDinero) {
        v.retain(|s| *s != Senal::Dinero);
    }
    v
}

static NIEGA: LazyLock<Regex> = LazyLock::new(|| patron(r"\bno (?:es |me |tengo |hay |estoy )?(?:\w+ )?(?:urge\w*|urgencia|apuro|apurad[oa])\b"));

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_nota_a_quien_le_urge_y_a_quien_solo_mira() {
        use Senal::*;
        for (t, s) in [
            ("Necesito un carro urgente para trabajar", vec![Urgencia, Necesidad]),
            ("es de urgencia amigo", vec![Urgencia]),
            ("lo necesito lo antes posible", vec![Urgencia]),
            ("se me dañó el carro y me hace falta uno", vec![Necesidad]),
            ("busco algo para mi familia", vec![Necesidad]),
            ("ya tengo la plata, pago de contado", vec![Dinero]),
            ("¿puedo separarlo con un abono?", vec![Dinero]),
            ("si me gusta me lo llevo", vec![Decidido]),
            ("cuánto sería lo último", vec![Decidido]),
            ("voy con mi mecánico", vec![Acompanado]),
            ("solo preguntaba gracias", vec![Mira]),
            ("más adelante le aviso", vec![Mira]),
            ("no es urgente, estoy viendo", vec![Mira]),
            ("Es q no tendría el efectivo", vec![SinDinero]),
            ("dan a crédito?", vec![SinDinero]),
            ("buenas tardes, precio del corsa", vec![]),
            ("gracias", vec![]),
        ] {
            assert_eq!(senales(t), s, "{t}");
        }
    }
}
