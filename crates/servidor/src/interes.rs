//! Qué tantas ganas de comprar tiene cada cliente, de 0 a 100, y por qué. Sirve para saber cómo llevarlo: con quien está
//! listo se va directo a la cita; a quien solo mira no se le insiste.
//!
//! Empieza con pesos de sentido común y los corrige con lo que pasó de verdad (`aprender.rs`): con pocos clientes manda
//! la experiencia; con muchos, los resultados.

use std::collections::HashSet;

use orbita_datos::catalogo::Vehiculo;
use orbita_datos::flujos::Linea;
use orbita_intenciones::{Intencion, detectar, normalizar, presupuesto, senales};

use crate::catalogo;

/// Rasgo, cuánto empuja de entrada (en logaritmo de probabilidades) y cómo se le explica al dueño.
pub const RASGOS: [(&str, f64, &str); 23] = [
    ("base", -1.7, ""),
    ("urgencia", 1.6, "Le urge"),
    ("necesidad", 0.9, "Lo necesita para algo concreto"),
    ("dinero", 1.3, "Tiene con qué pagar"),
    ("decidido", 1.2, "Habla de llevárselo"),
    ("acompanado", 0.6, "Vendría con alguien que decide o revisa"),
    ("mira", -1.3, "Dice que solo está mirando"),
    ("sin_dinero", -0.7, "Hoy no tiene cómo pagar"),
    ("lugar", 1.0, "Preguntó dónde queda o el horario"),
    ("visita", 1.3, "Habló de venir"),
    ("negocia", 0.8, "Está negociando el precio"),
    ("a_fondo", 0.6, "Pregunta por papeles, estado o deudas"),
    ("precio", 0.2, "Preguntó el precio"),
    ("fotos", 0.2, "Pidió fotos"),
    ("cambio", 0.4, "Daría su vehículo en parte de pago"),
    ("uno", 0.6, "Sabe qué vehículo quiere"),
    ("presupuesto", 0.4, "Dijo cuánto tiene"),
    ("solo_catalogo", -0.5, "Solo pidió el catálogo"),
    ("vueltas", 0.5, "Sigue conversando"),
    ("rapido", 0.4, "Contesta enseguida"),
    ("despues", -0.9, "Quedó en avisar"),
    ("descarta", -3.0, "Dijo que ya no"),
    ("silencio", -0.45, "Lleva días sin escribir"),
];
pub const N: usize = RASGOS.len();
pub type Rasgos = [f64; N];

pub fn de_partida() -> Rasgos {
    RASGOS.map(|r| r.1)
}

fn lugar_de(nombre: &str) -> usize {
    RASGOS.iter().position(|r| r.0 == nombre).expect("rasgo de la lista")
}

/// Lo que se nota de un cliente. `historia` va del más nuevo al más viejo; `ahora`, en segundos desde 1970.
pub fn rasgos(historia: &[Linea], vehiculos: &[Vehiculo], ahora: i64) -> Rasgos {
    let mut r = [0.0; N];
    r[0] = 1.0;
    let mut pon = |n: &str, v: f64| {
        let i = lugar_de(n);
        r[i] = f64::max(r[i], v);
    };
    let suyos: Vec<&Linea> = historia.iter().filter(|l| !l.propio).collect();
    let mut temas: HashSet<&'static str> = HashSet::new();
    for l in &suyos {
        let Some(t) = l.texto.as_deref() else { continue };
        for s in senales(t) {
            pon(s.texto(), 1.0);
        }
        for i in detectar(t).into_iter().filter(|i| !i.es_social()) {
            temas.insert(i.texto());
            match i {
                Intencion::Ubicacion | Intencion::Horario | Intencion::Viaje => pon("lugar", 1.0),
                Intencion::Visita | Intencion::Dia | Intencion::Prueba => pon("visita", 1.0),
                Intencion::Negociable | Intencion::Oferta => pon("negocia", 1.0),
                Intencion::Papeles | Intencion::Estado | Intencion::Deuda | Intencion::Tecnico | Intencion::Garantia => pon("a_fondo", 1.0),
                Intencion::Precio => pon("precio", 1.0),
                Intencion::Fotos => pon("fotos", 1.0),
                Intencion::Cambio => pon("cambio", 1.0),
                Intencion::Despues => pon("despues", 1.0),
                Intencion::Descarte => pon("descarta", 1.0),
                _ => {}
            }
        }
        if presupuesto(&normalizar(t)).is_some() {
            pon("presupuesto", 1.0);
        }
        if matches!(catalogo::que_le_interesa(&[t], None, vehiculos)[..], [(_, "nombrado")]) {
            pon("uno", 1.0);
        }
    }
    if !temas.is_empty() && temas.iter().all(|t| matches!(*t, "catalogo" | "tipo" | "interes")) {
        pon("solo_catalogo", 1.0);
    }
    // Cuántas veces volvió a escribir después de que le contestaran.
    let vueltas = historia.windows(2).filter(|w| w[1].propio && !w[0].propio).count();
    pon("vueltas", (vueltas as f64).ln_1p());
    let mut tardo: Vec<i64> =
        historia.windows(2).filter(|w| w[1].propio && !w[0].propio && w[1].fecha > 0).map(|w| w[0].fecha - w[1].fecha).collect();
    tardo.sort_unstable();
    if tardo.get(tardo.len() / 2).is_some_and(|t| *t < 10 * 60) {
        pon("rapido", 1.0);
    }
    let ultimo = suyos.iter().map(|l| l.fecha).max().unwrap_or(0);
    if ultimo > 0 {
        pon("silencio", ((ahora - ultimo).max(0) as f64 / 86_400.0).ln_1p());
    }
    r
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interes {
    /// 0 a 100.
    pub puntos: i32,
    /// Lo que más pesó, para el dueño.
    pub motivos: Vec<String>,
}

/// Desde aquí se va directo a poner el día.
pub const LISTO: i32 = 65;
/// Hasta aquí solo está mirando: se le pregunta qué necesita antes de invitarlo.
pub const MIRANDO: i32 = 35;

pub fn probabilidad(r: &Rasgos, pesos: &Rasgos) -> f64 {
    let z: f64 = r.iter().zip(pesos).map(|(a, b)| a * b).sum();
    1.0 / (1.0 + (-z.clamp(-30.0, 30.0)).exp())
}

pub fn medir(historia: &[Linea], vehiculos: &[Vehiculo], ahora: i64, pesos: &Rasgos) -> Interes {
    let r = rasgos(historia, vehiculos, ahora);
    let mut v: Vec<(f64, &str)> = (1..N).filter(|i| r[*i] != 0.0).map(|i| (r[i] * pesos[i], RASGOS[i].2)).collect();
    v.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
    Interes {
        puntos: (probabilidad(&r, pesos) * 100.0).round() as i32,
        motivos: v.into_iter().filter(|x| x.0.abs() >= 0.3).take(4).map(|x| x.1.to_owned()).collect(),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use orbita_intenciones::Senal;

    const AHORA: i64 = 1_800_000_000;

    /// Del más viejo al más nuevo, cada minuto: `true` es nuestro.
    fn charla(l: &[(bool, &str)]) -> Vec<Linea> {
        let n = l.len() as i64;
        l.iter()
            .enumerate()
            .rev()
            .map(|(i, (propio, t))| Linea { texto: Some((*t).into()), propio: *propio, tipo: "texto".into(), fecha: AHORA - (n - i as i64) * 60 })
            .collect()
    }

    #[test]
    fn todas_las_senales_tienen_su_rasgo() {
        for s in Senal::TODAS {
            assert!(RASGOS.iter().any(|r| r.0 == s.texto()), "{}", s.texto());
        }
    }

    #[test]
    fn distingue_al_que_va_a_comprar_del_curioso() {
        let v = [Vehiculo { id: 1, nombre: "Marca Cometa".into(), anio: Some(2016), precio: Some(8900), estado: "disponible".into(), ..Default::default() }];
        let mide = |l: &[(bool, &str)]| medir(&charla(l), &v, AHORA, &de_partida());
        let listo = mide(&[
            (false, "hola, necesito un carro urgente para trabajar"),
            (true, "Hola, ¿cuál te interesa?"),
            (false, "el cometa, ya tengo la plata"),
            (true, "Claro, te paso los datos"),
            (false, "dónde quedan? puedo ir hoy"),
        ]);
        let curioso = mide(&[(false, "me pasa el catálogo"), (true, "Te paso el catálogo"), (false, "solo preguntaba, más adelante le aviso")]);
        let normal = mide(&[(false, "precio del cometa?"), (true, "$8.900"), (false, "tiene fotos?")]);
        assert!(listo.puntos >= 85 && listo.motivos.contains(&"Le urge".to_owned()), "{listo:?}");
        assert!(curioso.puntos <= 15, "{curioso:?}");
        assert!((MIRANDO..LISTO).contains(&normal.puntos), "{normal:?}");
        // El mismo cliente, dos semanas callado, vale menos.
        let viejo = medir(&charla(&[(false, "precio del cometa?"), (true, "$8.900"), (false, "tiene fotos?")]), &v, AHORA + 14 * 86_400, &de_partida());
        assert!(viejo.puntos < normal.puntos, "{viejo:?} {normal:?}");
    }
}
