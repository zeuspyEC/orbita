//! Cuentas sobre los lotes de historial que entrega un canal.
//!
//! No conoce WhatsApp ni la red: recibe referencias a mensajes y responde cuántos hay, desde cuándo
//! y cuáles son nuevos. Los resúmenes no llevan textos, nombres ni teléfonos.

pub mod exportado;

use std::collections::{HashMap, HashSet};

/// Lo mínimo para identificar un mensaje y situarlo en el tiempo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Referencia {
    pub chat: String,
    pub id: String,
    /// En un grupo, quién lo escribió. Forma parte de la identidad del mensaje.
    pub autor: Option<String>,
    pub propio: bool,
    /// Segundos desde 1970. `None` si el canal no lo informó: nunca se inventa una fecha.
    pub fecha: Option<u64>,
}

type Clave = (String, String, Option<String>, bool);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResumenLote {
    pub chats: usize,
    pub mensajes: usize,
    pub nuevos: usize,
    pub repetidos: usize,
    pub sin_fecha: usize,
    pub desde: Option<u64>,
    pub hasta: Option<u64>,
}

/// Memoria de todo lo recibido en una sesión.
#[derive(Debug, Default)]
pub struct Acumulado {
    vistos: HashSet<Clave>,
    mas_antiguo: HashMap<String, Referencia>,
    por_chat: HashMap<String, usize>,
}

impl Acumulado {
    /// Suma un lote. `chats` cuenta también los que llegan sin mensajes.
    pub fn sumar(&mut self, chats: usize, mensajes: &[Referencia]) -> ResumenLote {
        let mut r = ResumenLote { chats, mensajes: mensajes.len(), ..Default::default() };
        for m in mensajes {
            match m.fecha {
                Some(f) => {
                    r.desde = Some(r.desde.map_or(f, |d| d.min(f)));
                    r.hasta = Some(r.hasta.map_or(f, |h| h.max(f)));
                }
                None => r.sin_fecha += 1,
            }
            let clave = (m.chat.clone(), m.id.clone(), m.autor.clone(), m.propio);
            if !self.vistos.insert(clave) {
                r.repetidos += 1;
                continue;
            }
            r.nuevos += 1;
            *self.por_chat.entry(m.chat.clone()).or_default() += 1;
            if let Some(f) = m.fecha {
                let anterior = self.mas_antiguo.get(&m.chat).and_then(|a| a.fecha);
                if anterior.is_none_or(|a| f < a) {
                    self.mas_antiguo.insert(m.chat.clone(), m.clone());
                }
            }
        }
        r
    }

    pub fn total(&self) -> usize {
        self.vistos.len()
    }

    /// Fecha más antigua de todo lo recibido.
    pub fn desde(&self) -> Option<u64> {
        self.mas_antiguo.values().filter_map(|m| m.fecha).min()
    }

    /// Mensaje desde el que hay que pedir hacia atrás en un chat.
    pub fn mas_antiguo(&self, chat: &str) -> Option<&Referencia> {
        self.mas_antiguo.get(chat)
    }

    /// Chat con más mensajes entre los que cumplen el filtro. A igual cantidad, el de menor
    /// identificador, para que la elección sea siempre la misma.
    pub fn chat_mas_activo(&self, filtro: impl Fn(&str) -> bool) -> Option<&str> {
        self.por_chat
            .iter()
            .filter(|(c, _)| filtro(c) && self.mas_antiguo.contains_key(*c))
            .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
            .map(|(c, _)| c.as_str())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn msj(chat: &str, id: &str, fecha: Option<u64>) -> Referencia {
        Referencia { chat: chat.into(), id: id.into(), autor: None, propio: false, fecha }
    }

    #[test]
    fn un_lote_vacio_no_inventa_fechas() {
        let r = Acumulado::default().sumar(0, &[]);
        assert_eq!(r, ResumenLote::default());
    }

    #[test]
    fn repetir_un_lote_no_duplica() {
        let mut a = Acumulado::default();
        let lote = [msj("a", "1", Some(10)), msj("a", "2", Some(20))];
        assert_eq!(a.sumar(1, &lote).nuevos, 2);
        let otra = a.sumar(1, &lote);
        assert_eq!((otra.nuevos, otra.repetidos, a.total()), (0, 2, 2));
    }

    #[test]
    fn el_mismo_id_en_otro_chat_o_de_otro_autor_es_otro_mensaje() {
        let mut a = Acumulado::default();
        let mut de_ana = msj("grupo", "1", Some(10));
        de_ana.autor = Some("ana".into());
        let mut de_luis = de_ana.clone();
        de_luis.autor = Some("luis".into());
        assert_eq!(a.sumar(2, &[msj("a", "1", Some(10)), de_ana, de_luis]).nuevos, 3);
    }

    #[test]
    fn la_fecha_mas_antigua_retrocede_aunque_llegue_desordenada() {
        let mut a = Acumulado::default();
        a.sumar(1, &[msj("a", "2", Some(20)), msj("a", "3", Some(30))]);
        assert_eq!(a.mas_antiguo("a").unwrap().id, "2");
        a.sumar(1, &[msj("a", "1", Some(5)), msj("a", "4", Some(40))]);
        assert_eq!((a.mas_antiguo("a").unwrap().id.as_str(), a.desde()), ("1", Some(5)));
    }

    #[test]
    fn un_mensaje_sin_fecha_se_cuenta_pero_no_marca_el_inicio() {
        let mut a = Acumulado::default();
        let r = a.sumar(1, &[msj("a", "1", None)]);
        assert_eq!((r.sin_fecha, r.desde, a.total()), (1, None, 1));
        assert!(a.mas_antiguo("a").is_none());
        assert!(a.chat_mas_activo(|_| true).is_none());
    }

    #[test]
    fn elige_el_chat_mas_activo_que_pasa_el_filtro() {
        let mut a = Acumulado::default();
        a.sumar(3, &[
            msj("g@g.us", "1", Some(1)), msj("g@g.us", "2", Some(2)), msj("g@g.us", "3", Some(3)),
            msj("b", "1", Some(1)), msj("b", "2", Some(2)), msj("a", "1", Some(1)), msj("a", "2", Some(2)),
        ]);
        assert_eq!(a.chat_mas_activo(|c| !c.ends_with("@g.us")), Some("a"));
    }
}
