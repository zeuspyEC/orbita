//! Responder solo: las reglas del negocio, a quién le toca y qué se decidió con cada mensaje.
//!
//! Aquí no se decide qué decir. Solo se garantiza que un mensaje recibe una decisión, una vez, y que no sale nada si
//! mientras tanto escribió alguien o se apagó.

use sqlx::{FromRow, PgConnection, PgPool};

use crate::envios::{self, Archivo};
use crate::sesiones::{Persona, Rol};
use crate::voz::{DICHO, DUDOSO};

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Ajustes {
    pub modo: String,
    pub desde: i32,
    pub hasta: i32,
    pub dias: Vec<i32>,
    pub zona: i32,
    pub espera: i32,
    pub pausa: i32,
    pub tope: i32,
    pub reservado: String,
    pub disponibles: String,
    /// Horario de visitas en persona, en minutos del día locales: solo dentro de él se ofrece esperar al cliente.
    pub citas_desde: i32,
    pub citas_hasta: i32,
    /// Minutos que se espera a una persona antes de retomar a un cliente que insiste. 0: nunca.
    pub rescate: i32,
    /// Confirmar sola una visita que cae dentro del horario.
    pub citas_solas: bool,
    /// De cada 100 clientes que siguieron escribiendo, cuántos se quiere que lleguen a una cita.
    pub meta: i32,
    /// Horario para escribir por iniciativa propia: aperturas, seguimientos y recordatorios.
    pub iniciativa_desde: i32,
    pub iniciativa_hasta: i32,
    /// Minutos que se espera al dueño en el chat de quien insiste en el último precio. Después contesta Órbita.
    pub espera_precio: i32,
    /// Lo que se le dice entonces, palabra por palabra.
    pub respaldo_precio: String,
    /// Fuera del horario de atención también contesta, pero solo información.
    pub fuera_horario: bool,
    /// Lo que se le dice fuera de horario. `{horario}`: días y horas de atención.
    pub respaldo_noche: String,
    /// Segundos que se espera al catálogo para confirmar un vehículo antes de mandarlo.
    pub comprobacion: i32,
    /// Los días que no son como los demás, desde ayer.
    #[sqlx(skip)]
    pub especiales: Vec<Especial>,
}

/// Un día que no es como los demás: no se atiende, o se atiende con otro horario («hoy no se atiende, hay un programa», dueño, 23-dic).
#[derive(Debug, Clone, Default, PartialEq, Eq, FromRow)]
pub struct Especial {
    /// Días desde 1970, donde está el negocio.
    pub dia: i32,
    pub atiende: bool,
    /// Minutos del día. `None`: el horario de siempre.
    pub desde: Option<i32>,
    pub hasta: Option<i32>,
    /// Lo que se le dice al cliente.
    pub motivo: Option<String>,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            modo: "apagado".into(),
            desde: 8 * 60,
            hasta: 20 * 60,
            dias: (1..=7).collect(),
            zona: 0,
            espera: 12,
            pausa: 10,
            // Freno contra un bucle (otro sistema que contesta solo), no contra el cliente: lo que frena de verdad es no
            // repetirse y pasar a una persona cuando no hay una buena respuesta.
            tope: 50,
            reservado: "Ese ya está reservado, pero tengo otras opciones similares:".into(),
            disponibles: "Te paso todos los carritos que tengo. ¿Cuál te interesa?".into(),
            citas_desde: 8 * 60 + 30,
            citas_hasta: 17 * 60 + 30,
            rescate: 4,
            citas_solas: false,
            meta: 83,
            iniciativa_desde: 8 * 60 + 30,
            iniciativa_hasta: 20 * 60,
            espera_precio: 10,
            respaldo_precio: "Amigo, no le puedo dar esa respuesta. Tiene que venir al patio, los negocios son presenciales".into(),
            fuera_horario: true,
            respaldo_noche: "Atendemos {horario}. Escríbeme en la mañana y lo coordinamos.".into(),
            comprobacion: 5,
            especiales: vec![],
        }
    }
}

impl Ajustes {
    /// El día (contado desde 1970) y el minuto del día donde está el negocio.
    pub fn local(&self, ahora: i64) -> (i64, i32) {
        let local = ahora.div_euclid(60) + i64::from(self.zona);
        (local.div_euclid(1440), local.rem_euclid(1440) as i32)
    }

    /// El instante (segundos desde 1970) de ese día y minuto donde está el negocio.
    pub fn instante(&self, dia: i64, minuto: i32) -> i64 {
        (dia * 1440 + i64::from(minuto) - i64::from(self.zona)) * 60
    }

    pub fn especial(&self, dia: i64) -> Option<&Especial> {
        self.especiales.iter().find(|e| i64::from(e.dia) == dia)
    }

    /// Ese día no se atiende, y lo puso el dueño: no es que toque descanso.
    pub fn cerrado(&self, dia: i64) -> Option<&Especial> {
        self.especial(dia).filter(|e| !e.atiende)
    }

    /// ¿Se atiende ese día?
    pub fn abre(&self, dia: i64) -> bool {
        // El 1 de enero de 1970 fue jueves.
        self.especial(dia).map_or_else(|| self.dias.contains(&((dia + 3).rem_euclid(7) as i32 + 1)), |e| e.atiende)
    }

    /// De qué hora a qué hora se recibe gente ese día.
    pub fn visitas(&self, dia: i64) -> (i32, i32) {
        let e = self.especial(dia);
        (e.and_then(|e| e.desde).unwrap_or(self.citas_desde), e.and_then(|e| e.hasta).unwrap_or(self.citas_hasta))
    }

    /// ¿Se recibe gente ese día a esa hora?
    pub fn recibe(&self, dia: i64, minuto: i32) -> bool {
        let (abre, cierra) = self.visitas(dia);
        self.abre(dia) && (abre..cierra).contains(&minuto)
    }

    /// ¿Es hora de escribirle a alguien que no acaba de escribir? A las tres de la mañana, no.
    pub fn con_iniciativa(&self, ahora: i64) -> bool {
        self.abre(self.local(ahora).0) && (self.iniciativa_desde..self.iniciativa_hasta).contains(&self.local(ahora).1)
    }

    /// ¿Se puede recibir al cliente en persona en ese instante (segundos desde 1970)?
    pub fn en_citas(&self, ahora: i64) -> bool {
        let (dia, minuto) = self.local(ahora);
        self.recibe(dia, minuto)
    }
}

pub const MODOS: [&str; 3] = ["apagado", "observando", "respondiendo"];

pub async fn ajustes(base: &PgPool, empresa: i64) -> sqlx::Result<Ajustes> {
    let v: Option<Ajustes> = sqlx::query_as(
        "SELECT modo, desde, hasta, dias, zona, espera, pausa, tope, reservado, disponibles, citas_desde, citas_hasta, rescate, citas_solas, meta,
                iniciativa_desde, iniciativa_hasta, espera_precio, respaldo_precio, fuera_horario, respaldo_noche, comprobacion FROM flujos WHERE empresa_id = $1",
    )
    .bind(empresa)
    .fetch_optional(base)
    .await?;
    let mut a = v.unwrap_or_default();
    a.especiales = especiales(base, empresa).await?;
    Ok(a)
}

/// Los días especiales desde ayer, en orden.
pub async fn especiales(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Especial>> {
    sqlx::query_as("SELECT dia, atiende, desde, hasta, motivo FROM dias_especiales WHERE empresa_id = $1 AND dia >= extract(epoch FROM now())::bigint / 86400 - 2 ORDER BY dia")
        .bind(empresa)
        .fetch_all(base)
        .await
}

/// Ese día se atiende así, sea lo que sea lo que se había puesto antes.
pub async fn poner_especial(base: &PgPool, empresa: i64, e: &Especial) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO dias_especiales (empresa_id, dia, atiende, desde, hasta, motivo) VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (empresa_id, dia) DO UPDATE SET atiende = $3, desde = $4, hasta = $5, motivo = $6, creado_en = now()",
    )
    .bind(empresa)
    .bind(e.dia)
    .bind(e.atiende)
    .bind(e.desde)
    .bind(e.hasta)
    .bind(&e.motivo)
    .execute(base)
    .await
    .map(|_| ())
}

/// Vuelve a ser un día como los demás. `false`: ya lo era.
pub async fn quitar_especial(base: &PgPool, empresa: i64, dia: i32) -> sqlx::Result<bool> {
    let n = sqlx::query("DELETE FROM dias_especiales WHERE empresa_id = $1 AND dia = $2").bind(empresa).bind(dia).execute(base).await?;
    Ok(n.rows_affected() > 0)
}

fn frase(t: &str, largo: usize) -> Option<String> {
    let t = t.replace('\0', "").trim().to_owned();
    (!t.is_empty() && t.chars().count() <= largo).then_some(t)
}

pub async fn guardar_ajustes(base: &PgPool, p: &Persona, a: &Ajustes) -> sqlx::Result<Result<(), &'static str>> {
    let mal = if p.rol != Rol::Dueno {
        Some("Solo el dueño puede cambiarlo")
    } else if !MODOS.contains(&a.modo.as_str()) {
        Some("Modo no válido")
    } else if !(0..1440).contains(&a.desde) || !(1..=1440).contains(&a.hasta) || a.desde == a.hasta || !(-900..=900).contains(&a.zona) {
        Some("Horario no válido")
    } else if a.dias.is_empty() || a.dias.len() > 7 || a.dias.iter().any(|d| !(1..=7).contains(d)) {
        Some("Elige al menos un día")
    } else if !(5..=300).contains(&a.espera) || !(0..=10080).contains(&a.pausa) || !(1..=50).contains(&a.tope) {
        Some("Uno de los números no es válido")
    } else if !(0..1440).contains(&a.citas_desde) || !(1..=1440).contains(&a.citas_hasta) || a.citas_desde >= a.citas_hasta {
        Some("El horario de visitas no es válido")
    } else if !(0..1440).contains(&a.iniciativa_desde) || !(1..=1440).contains(&a.iniciativa_hasta) || a.iniciativa_desde >= a.iniciativa_hasta {
        Some("El horario para escribir primero no es válido")
    } else if !(5..=120).contains(&a.espera_precio) {
        Some("La espera por el último precio va de 5 a 120 minutos")
    } else if !(1..=30).contains(&a.comprobacion) {
        Some("La comprobación antes de enviar va de 1 a 30 segundos")
    } else if !(0..=1440).contains(&a.rescate) || !(1..=100).contains(&a.meta) {
        Some("Uno de los números no es válido")
    } else {
        None
    };
    if let Some(m) = mal {
        return Ok(Err(m));
    }
    let (Some(reservado), Some(disponibles)) = (frase(&a.reservado, 500), frase(&a.disponibles, 500)) else {
        return Ok(Err("Escribe las dos frases, de hasta 500 letras"));
    };
    let (Some(respaldo_precio), Some(respaldo_noche)) = (frase(&a.respaldo_precio, 500), frase(&a.respaldo_noche, 500)) else {
        return Ok(Err("Escribe los dos textos de respaldo, de hasta 500 letras"));
    };
    let mut t = base.begin().await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO flujos (empresa_id, modo, desde, hasta, dias, zona, espera, pausa, tope, reservado, disponibles, citas_desde, citas_hasta,
                             rescate, citas_solas, meta, iniciativa_desde, iniciativa_hasta, espera_precio,
                             respaldo_precio, fuera_horario, respaldo_noche, comprobacion, encendido_en, estrenado_en)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, CASE WHEN $2 = 'respondiendo' THEN now() END,
                 CASE WHEN $2 = 'respondiendo' THEN now() END)
         ON CONFLICT (empresa_id) DO UPDATE SET modo = $2, desde = $3, hasta = $4, dias = $5, zona = $6, espera = $7, pausa = $8,
           tope = $9, reservado = $10, disponibles = $11, citas_desde = $12, citas_hasta = $13,
           rescate = $14, citas_solas = $15, meta = $16, iniciativa_desde = $17, iniciativa_hasta = $18, espera_precio = $19,
           respaldo_precio = $20, fuera_horario = $21, respaldo_noche = $22, comprobacion = $23,
           encendido_en = CASE WHEN flujos.modo = 'respondiendo' THEN flujos.encendido_en ELSE excluded.encendido_en END,
           estrenado_en = coalesce(flujos.estrenado_en, excluded.estrenado_en) RETURNING id",
    )
    .bind(p.empresa)
    .bind(&a.modo)
    .bind(a.desde)
    .bind(a.hasta)
    .bind(&a.dias)
    .bind(a.zona)
    .bind(a.espera)
    .bind(a.pausa)
    .bind(a.tope)
    .bind(reservado)
    .bind(disponibles)
    .bind(a.citas_desde)
    .bind(a.citas_hasta)
    .bind(a.rescate)
    .bind(a.citas_solas)
    .bind(a.meta)
    .bind(a.iniciativa_desde)
    .bind(a.iniciativa_hasta)
    .bind(a.espera_precio)
    .bind(respaldo_precio)
    .bind(a.fuera_horario)
    .bind(respaldo_noche)
    .bind(a.comprobacion)
    .fetch_one(&mut *t)
    .await?;
    envios::anotar(&mut t, p.empresa, Some(p.usuario), &format!("flujo_{}", a.modo), "flujo", id).await?;
    t.commit().await?;
    Ok(Ok(()))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, FromRow)]
pub struct Regla {
    /// Cero: nueva.
    pub id: i64,
    pub nombre: String,
    pub cuando: String,
    pub temas: Vec<String>,
    pub texto: Option<String>,
    pub adjunto: Option<String>,
    pub horas: Option<i32>,
    /// Después de contestar, llama a una persona.
    pub avisa: bool,
    pub activa: bool,
}

pub async fn reglas(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Regla>> {
    sqlx::query_as("SELECT id, nombre, cuando, temas, texto, adjunto, horas, avisa, activa FROM reglas WHERE empresa_id = $1 ORDER BY id")
        .bind(empresa)
        .fetch_all(base)
        .await
}

/// Los temas los comprueba quien llama, que conoce la lista. `None`: no existe.
pub async fn guardar_regla(base: &PgPool, p: &Persona, r: Regla) -> sqlx::Result<Result<Option<i64>, &'static str>> {
    if p.rol != Rol::Dueno {
        return Ok(Ok(None));
    }
    let Some(nombre) = frase(&r.nombre, 60) else { return Ok(Err("Ponle un nombre de hasta 60 letras")) };
    let dice = r.texto.as_deref().map(str::trim).filter(|t| !t.is_empty());
    let texto = match dice.map(|t| frase(t, 900).ok_or("El mensaje puede tener hasta 900 letras")).transpose() {
        Ok(t) => t,
        Err(m) => return Ok(Err(m)),
    };
    let mal = match r.cuando.as_str() {
        "tema" if r.temas.is_empty() => Some("Elige al menos un tema"),
        "tema" => None,
        "primero" | "fuera" | "silencio" | "retomar" if texto.is_none() => Some("Escribe el mensaje"),
        "silencio" | "retomar" if !r.horas.is_some_and(|h| (1..=720).contains(&h)) => Some("Escribe cuántas horas esperar, hasta 720"),
        "primero" | "fuera" | "silencio" | "retomar" => None,
        _ => Some("Elige cuándo se usa"),
    };
    if let Some(m) = mal {
        return Ok(Err(m));
    }
    if r.adjunto.as_ref().is_some_and(|a| !["catalogo", "ficha"].contains(&a.as_str())) {
        return Ok(Err("Adjunto no válido"));
    }
    let mut t = base.begin().await?;
    let orden = if r.id == 0 {
        // Con un límite: las reglas se leen todas con cada mensaje.
        "INSERT INTO reglas (empresa_id, nombre, cuando, temas, texto, adjunto, horas, activa, avisa)
         SELECT $1, $3, $4, $5, $6, $7, $8, $9, $10 WHERE $2::bigint = 0 AND (SELECT count(*) FROM reglas WHERE empresa_id = $1) < 100
         RETURNING id"
    } else {
        "UPDATE reglas SET nombre = $3, cuando = $4, temas = $5, texto = $6, adjunto = $7, horas = $8, activa = $9, avisa = $10
         WHERE empresa_id = $1 AND id = $2 RETURNING id"
    };
    let id: Option<i64> = sqlx::query_scalar(orden)
        .bind(p.empresa)
        .bind(r.id)
        .bind(nombre)
        .bind(&r.cuando)
        .bind(if r.cuando == "tema" { r.temas } else { vec![] })
        .bind(texto)
        .bind(&r.adjunto)
        .bind(r.horas.filter(|_| matches!(r.cuando.as_str(), "silencio" | "retomar")))
        .bind(r.activa)
        .bind(r.avisa)
        .fetch_optional(&mut *t)
        .await?;
    if let Some(id) = id {
        envios::anotar(&mut t, p.empresa, Some(p.usuario), "regla_guardada", "regla", id).await?;
        t.commit().await?;
    }
    Ok(Ok(id))
}

pub async fn quitar_regla(base: &PgPool, p: &Persona, id: i64) -> sqlx::Result<bool> {
    if p.rol != Rol::Dueno {
        return Ok(false);
    }
    let mut t = base.begin().await?;
    let n = sqlx::query("DELETE FROM reglas WHERE empresa_id = $1 AND id = $2").bind(p.empresa).bind(id).execute(&mut *t).await?;
    if n.rows_affected() == 0 {
        return Ok(false);
    }
    envios::anotar(&mut t, p.empresa, Some(p.usuario), "regla_quitada", "regla", id).await?;
    t.commit().await?;
    Ok(true)
}

/// Elige para un cliente: `Some(true)` responder solo, `Some(false)` nunca, `None` como el ajuste general. Puede hacerlo
/// cualquiera que lo vea. Salvo al apagar, Órbita retoma la conversación desde donde está.
pub async fn con_cliente(base: &PgPool, p: &Persona, conversacion: i64, quiere: Option<bool>) -> sqlx::Result<bool> {
    let mut t = base.begin().await?;
    let n = sqlx::query(
        "UPDATE conversaciones SET automatico = $3, ayuda = CASE WHEN $3 IS FALSE THEN ayuda END, entregada = entregada AND $3 IS FALSE,
                retomada_en = CASE WHEN $3 IS FALSE THEN retomada_en ELSE now() END
         WHERE empresa_id = $1 AND id = $2 AND tipo = 'individual' AND ($4 OR responsable_id IS NULL OR responsable_id = $5)",
    )
    .bind(p.empresa)
    .bind(conversacion)
    .bind(quiere)
    .bind(p.rol == Rol::Dueno)
    .bind(p.usuario)
    .execute(&mut *t)
    .await?;
    if n.rows_affected() == 0 {
        return Ok(false);
    }
    if quiere != Some(false) {
        // Si se quedó callado con su último mensaje, que lo vuelva a mirar.
        sqlx::query(
            "DELETE FROM decisiones WHERE resultado <> 'enviada' AND mensaje_id = (SELECT m.id FROM mensajes m
               WHERE m.conversacion_id = $1 AND m.tipo <> 'aviso' ORDER BY enviado_en DESC NULLS LAST, id DESC LIMIT 1)",
        )
        .bind(conversacion)
        .execute(&mut *t)
        .await?;
        predeterminar(&mut t, p.empresa).await?;
    }
    let accion = match quiere {
        Some(true) => "automatico_encendido",
        Some(false) => "automatico_apagado",
        None => "automatico_general",
    };
    envios::anotar(&mut t, p.empresa, Some(p.usuario), accion, "conversacion", conversacion).await?;
    envios::avisar(&mut t, p.empresa, conversacion).await?;
    t.commit().await?;
    Ok(true)
}

/// Encenderlo con un solo cliente necesita horario y frases: los de fábrica, con lo general apagado.
pub(crate) async fn predeterminar(t: &mut PgConnection, empresa: i64) -> sqlx::Result<()> {
    let a = Ajustes::default();
    sqlx::query(
        "INSERT INTO flujos (empresa_id, desde, hasta, dias, zona, espera, pausa, tope, reservado, disponibles)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) ON CONFLICT (empresa_id) DO NOTHING",
    )
    .bind(empresa)
    .bind(a.desde)
    .bind(a.hasta)
    .bind(a.dias)
    .bind(a.zona)
    .bind(a.espera)
    .bind(a.pausa)
    .bind(a.tope)
    .bind(a.reservado)
    .bind(a.disponibles)
    .execute(t)
    .await
    .map(|_| ())
}

/// Lo que vale para la conversación `c`: lo elegido para ese cliente o, si no, el ajuste general `f`.
/// Lo elegido en el chat manda; si no, lo de su grupo de clientes; si no, lo general.
const MODO: &str = "modo_chat(c.automatico, c.lista_id, f.modo)";

/// Un mensaje que espera una decisión.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Caso {
    pub empresa_id: i64,
    pub conversacion_id: i64,
    /// El último de la conversación: del cliente, o nuestro si lo que pasa es que no contesta.
    pub mensaje_id: i64,
    /// El negocio nunca le ha escrito.
    pub primero: bool,
    /// Hace poco le escribió una persona del negocio.
    pub atendido: bool,
    /// Respuestas automáticas en las últimas 24 horas.
    pub hoy: i64,
    pub etapa: Option<String>,
    /// Se responde de verdad; si no, solo se anota lo que se diría.
    pub responde: bool,
    /// Le tocaba a una persona y no apareció: Órbita retoma para que el cliente no se quede sin respuesta.
    pub rescate: bool,
    /// Segundos desde que llegó ese mensaje.
    pub edad: i64,
    /// Es el chat del dueño: ahí también le habla a Órbita.
    pub de_prueba: bool,
    /// Contesta, citándola, algo que Órbita le preguntó.
    pub contesta_pregunta: bool,
    /// Segundos desde lo último que le escribió una persona del negocio. `None`: no le ha escrito ninguna en estas horas.
    pub persona_hace: Option<i64>,
    /// Insistió en el último precio, se esperó al dueño y no contestó: le contesta Órbita.
    #[sqlx(default)]
    pub vencida: bool,
}

/// Por qué se calló con un cliente que ya atendía alguien. Si esa persona no vuelve, se retoma.
pub const ATENDIDO: &str = "Lo está atendiendo una persona";

pub(crate) const DATOS: &str = "NOT EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = c.id AND m.propio AND m.tipo <> 'aviso') AS primero,
     -- Un mensaje en blanco del teléfono no es nadie atendiendo.
     EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = c.id AND m.propio AND NOT m.automatico AND m.tipo <> 'aviso' AND NOT (m.propio AND m.tipo = 'texto' AND en_blanco(m.texto))
             AND m.enviado_en > now() - make_interval(mins => f.pausa)
             -- Con la hora de esta PC: la de WhatsApp viene en segundos enteros.
             AND m.recibido_en > coalesce(c.retomada_en, 'epoch')) AS atendido,
     -- Respuestas, no mensajes: una ficha con sus fotos es una sola.
     (SELECT count(*) FROM decisiones d WHERE d.conversacion_id = c.id AND d.resultado = 'enviada'
             AND d.creada_en > now() - interval '1 day') AS hoy,
     k.etapa, coalesce(modo_chat(c.automatico, c.lista_id, f.modo) = 'respondiendo', false) AS responde,
     extract(epoch FROM now() - u.recibido_en)::bigint AS edad, c.de_prueba,
     c.de_prueba AND u.cita_a IS NOT NULL AND (EXISTS (SELECT 1 FROM preguntas p WHERE p.empresa_id = c.empresa_id AND p.aviso = u.cita_a)
       OR EXISTS (SELECT 1 FROM trato_pagos p WHERE p.empresa_id = c.empresa_id AND p.aviso = u.cita_a)) AS contesta_pregunta,
     (SELECT extract(epoch FROM now() - max(m.recibido_en))::bigint FROM mensajes m WHERE m.conversacion_id = c.id AND m.propio AND NOT m.automatico AND m.tipo <> 'aviso' AND NOT (m.propio AND m.tipo = 'texto' AND en_blanco(m.texto))
             AND m.enviado_en > now() - interval '12 hours') AS persona_hace";
/// Espera a una persona, salvo que Órbita ya haya retomado la conversación después de pedirla.
const ESPERA_PERSONA: &str = "(c.ayuda IS NOT NULL AND coalesce(c.retomada_en, 'epoch') < c.ayuda_en
     AND NOT EXISTS (SELECT 1 FROM mensajes h WHERE h.conversacion_id = c.id AND h.propio
       AND NOT h.automatico AND h.tipo <> 'aviso' AND NOT (h.tipo = 'texto' AND en_blanco(h.texto)) AND h.recibido_en > c.ayuda_en))";
/// Con menos de esto ni la pregunta más clara se contesta: puede venir otra línea.
const MINIMO: &str = "least(f.espera, 5)";
pub(crate) const DE_QUIEN: &str = "FROM flujos f JOIN conversaciones c ON c.empresa_id = f.empresa_id
     JOIN conexiones x ON x.empresa_id = c.empresa_id AND x.id = c.conexion_id
     LEFT JOIN contactos k ON k.empresa_id = c.empresa_id AND k.id = c.contacto_id
     CROSS JOIN LATERAL (SELECT id, propio, automatico, origen, enviado_en, recibido_en, estado_entrega, reaccion, cita_a FROM mensajes m
        WHERE m.conversacion_id = c.id AND m.tipo <> 'aviso' AND NOT (m.propio AND m.tipo = 'texto' AND en_blanco(m.texto)) ORDER BY enviado_en DESC NULLS LAST, id DESC LIMIT 1) u";
const VALE: &str = "coalesce(modo_chat(c.automatico, c.lista_id, f.modo) <> 'apagado', false) AND c.tipo = 'individual' AND x.canal = 'whatsapp'
     -- A quien solo buscaba crédito se le dijo «cuando cuentes con el efectivo me escribes»: si vuelve a escribir, se le lee.
     AND (k.ignorado IS NULL OR (k.ignorado = 'solo_credito' AND u.recibido_en > k.ignorado_en))
     AND NOT EXISTS (SELECT 1 FROM decisiones d WHERE d.mensaje_id = u.id)";

/// Mensajes de clientes sin contestar. Solo los recientes: lo que llegó con Órbita apagada lo ve una persona.
pub async fn pendientes(base: &PgPool) -> sqlx::Result<Vec<Caso>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT c.empresa_id, c.id AS conversacion_id, u.id AS mensaje_id, false AS rescate, {DATOS} {DE_QUIEN}
         -- Se pidió ayuda por un mensaje anterior: este es otro y se mira igual. Una sola pregunta sin respuesta dejaba muda toda la charla (simulacro del 24-dic).
         WHERE {VALE} AND c.pausa_precio_en IS NULL AND NOT c.entregada AND NOT ({ESPERA_PERSONA} AND u.recibido_en <= c.ayuda_en) AND c.ultimo_mensaje_en > now() - interval '1 day' AND NOT u.propio AND u.origen = 'en_vivo' AND u.reaccion IS NULL
           -- Encender para todos no contesta lo que ya estaba ahí.
           AND (modo_chat(c.automatico, c.lista_id, NULL) = 'respondiendo' OR f.modo <> 'respondiendo' OR u.recibido_en > f.encendido_en OR c.retomada_en > f.encendido_en)
           -- O de hoy, si una persona acaba de pedir que Órbita siga.
           AND (u.enviado_en > now() - interval '10 minutes'
                OR (c.retomada_en > now() - interval '10 minutes' AND u.enviado_en > now() - interval '1 day')) AND u.recibido_en <= now() - make_interval(secs => {MINIMO})
           -- Si hay una nota de voz por escuchar, se espera a saber qué dice.
           AND NOT EXISTS (SELECT 1 FROM mensajes m JOIN archivos a ON a.mensaje_id = m.id
                WHERE m.conversacion_id = c.id AND NOT m.propio AND m.tipo = 'audio' AND a.oido_en > now() - interval '8 minutes'
                  AND a.oido IS NULL AND a.oido_falla IS NULL AND a.estado <> 'no_recuperable')
         ORDER BY u.id LIMIT 20"
    )))
    .fetch_all(base)
    .await
}

/// Lo que escribió o dijo una persona del negocio y todavía no se leyó para aprender.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Dicho {
    pub empresa: i64,
    pub conversacion: i64,
    pub mensaje: i64,
    pub texto: String,
    /// El mensaje que citó al decirlo.
    pub cita: Option<String>,
}

/// Con quién se conversa y cómo se llama, de lo más nuevo a lo más viejo.
pub async fn nombres_de_chats(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<(i64, String)>> {
    sqlx::query_as(
        "SELECT c.id, k.nombre FROM conversaciones c JOIN contactos k ON k.id = c.contacto_id
         WHERE c.empresa_id = $1 AND c.tipo = 'individual' AND NOT c.de_prueba AND k.nombre IS NOT NULL ORDER BY c.ultimo_mensaje_en DESC NULLS LAST LIMIT 5000",
    )
    .bind(empresa)
    .fetch_all(base)
    .await
}

pub async fn dichos_del_negocio(base: &PgPool) -> sqlx::Result<Vec<Dicho>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT m.empresa_id AS empresa, m.conversacion_id AS conversacion, m.id AS mensaje, coalesce({DICHO}, a.oido) AS texto, m.cita_a AS cita
         FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id LEFT JOIN archivos a ON a.mensaje_id = m.id
         WHERE m.propio AND NOT m.automatico AND m.origen = 'en_vivo' AND m.tipo IN ('texto', 'audio') AND m.enviado_en > now() - interval '3 hours' AND c.tipo = 'individual' AND NOT c.de_prueba
           AND coalesce({DICHO}, CASE WHEN a.certeza >= {DUDOSO} THEN a.oido END, '') <> '' AND NOT EXISTS (SELECT 1 FROM lo_dicho d WHERE d.mensaje_id = m.id)
         ORDER BY m.id LIMIT 50"
    )))
    .fetch_all(base)
    .await
}

/// Lo que el dueño le escribe o le dice a Órbita en su propio chat y todavía no se leyó.
pub async fn dichos_del_dueno(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Dicho>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT m.empresa_id AS empresa, m.conversacion_id AS conversacion, m.id AS mensaje, {DICHO} AS texto, m.cita_a AS cita
         FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id LEFT JOIN archivos a ON a.mensaje_id = m.id
         WHERE m.empresa_id = $1 AND c.de_prueba AND NOT m.propio AND m.origen = 'en_vivo' AND m.tipo IN ('texto', 'audio') AND m.enviado_en > now() - interval '3 hours'
           AND {DICHO} IS NOT NULL AND NOT EXISTS (SELECT 1 FROM lo_dicho d WHERE d.mensaje_id = m.id)
         ORDER BY m.id LIMIT 50"
    )))
    .bind(empresa)
    .fetch_all(base)
    .await
}

pub async fn dicho_leido(base: &PgPool, mensaje: i64) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO lo_dicho (mensaje_id) VALUES ($1) ON CONFLICT DO NOTHING").bind(mensaje).execute(base).await.map(|_| ())
}

/// Chats donde una persona escribió lo último a mano y no siguió: pasaron unos segundos y el cliente tampoco escribió. Si había
/// anunciado algo que no mandó, lo decide el servidor (`promesas.rs`).
pub async fn a_medias(base: &PgPool) -> sqlx::Result<Vec<Caso>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT c.empresa_id, c.id AS conversacion_id, u.id AS mensaje_id, true AS rescate, {DATOS} {DE_QUIEN}
         WHERE {VALE} AND f.rescate > 0 AND modo_chat(c.automatico, c.lista_id, f.modo) = 'respondiendo' AND NOT c.de_prueba
           AND u.propio AND NOT u.automatico AND u.origen = 'en_vivo'
           AND u.enviado_en BETWEEN now() - interval '6 hours' AND now() - interval '10 seconds'
           -- Una nota de voz se espera a oírla: ahí suele estar lo que se prometió.
           AND NOT EXISTS (SELECT 1 FROM archivos a JOIN mensajes t ON t.id = a.mensaje_id WHERE t.id = u.id AND t.tipo = 'audio' AND a.oido_en > now() - interval '8 minutes'
             AND a.oido IS NULL AND a.oido_falla IS NULL AND a.estado <> 'no_recuperable')
         ORDER BY u.id LIMIT 20"
    )))
    .fetch_all(base)
    .await
}

/// Clientes que esperan a una persona que no aparece: Órbita pidió ayuda, la conversación la llevaba alguien o quedó
/// entregada, y pasó el tiempo de `rescate` sin que nadie contestara. Con lo automático apagado en ese chat, nunca.
pub async fn olvidados(base: &PgPool) -> sqlx::Result<Vec<Caso>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT * FROM (SELECT c.empresa_id, c.id AS conversacion_id, u.id AS mensaje_id, true AS rescate, {DATOS} {DE_QUIEN}
         WHERE f.rescate > 0 AND coalesce(modo_chat(c.automatico, c.lista_id, f.modo) = 'respondiendo', false)
           AND c.tipo = 'individual' AND x.canal = 'whatsapp' AND k.ignorado IS NULL AND c.pausa_precio_en IS NULL
           AND NOT u.propio AND u.origen = 'en_vivo' AND u.reaccion IS NULL AND u.enviado_en > now() - interval '12 hours'
           AND u.recibido_en <= now() - make_interval(secs => least(f.rescate * 60, 25))
           AND (c.entregada OR {ESPERA_PERSONA} OR EXISTS (SELECT 1 FROM decisiones d WHERE d.mensaje_id = u.id AND d.motivo = $1))
           -- Cada mensaje se retoma una vez, y por cada pedido de ayuda se sostiene una sola.
           AND NOT EXISTS (SELECT 1 FROM decisiones d WHERE d.mensaje_id = u.id
             AND NOT (d.resultado = 'omitida' AND NOT d.rescate AND (d.motivo = $1 OR coalesce(c.sostenida_en, 'epoch') < c.ayuda_en)))
         ORDER BY u.id LIMIT 10) o
         -- Si una persona lo atendió hace poco, quien decide si conviene ayudar es el motor (`relevo`).
         WHERE o.atendido OR o.edad >= (SELECT f.rescate * 60 FROM flujos f WHERE f.empresa_id = o.empresa_id)"
    )))
    .bind(ATENDIDO)
    .fetch_all(base)
    .await
}

/// En cuánto se le dejó ya cada vehículo a ese cliente, escriba al número que escriba, y si lo puso una persona: `(vehículo, monto, persona)`.
pub async fn rebajas(base: &PgPool, conversacion: i64) -> sqlx::Result<Vec<(i64, i64, bool)>> {
    sqlx::query_as(
        "SELECT DISTINCT ON (v.id) v.id, r.monto, r.de = 'persona' FROM conversaciones c JOIN conversaciones o ON o.empresa_id = c.empresa_id AND (o.id = c.id OR o.contacto_id = c.contacto_id)
         JOIN rebajas r ON r.conversacion_id = o.id JOIN vehiculos v ON v.empresa_id = c.empresa_id AND coalesce(v.externo, 'v' || v.id) = r.placa
         WHERE c.id = $1 ORDER BY v.id, r.monto, r.de DESC",
    )
    .bind(conversacion)
    .fetch_all(base)
    .await
}

/// Le queda guardada para siempre. Si ya tenía una, vale la menor: al cliente no se le sube lo que se le dijo. Cada paso queda anotado, con el
/// precio publicado, el descuento y el mensaje del cliente que lo motivó.
pub async fn anotar_rebaja(c: &mut PgConnection, conversacion: i64, vehiculo: i64, monto: i64, de: &str) -> sqlx::Result<()> {
    sqlx::query(
        "WITH nueva AS (INSERT INTO rebajas AS r (empresa_id, conversacion_id, placa, monto, de)
         SELECT c.empresa_id, c.id, coalesce(v.externo, 'v' || v.id), $3, $4 FROM conversaciones c JOIN vehiculos v ON v.empresa_id = c.empresa_id AND v.id = $2 WHERE c.id = $1
         ON CONFLICT (conversacion_id, placa) DO UPDATE SET monto = excluded.monto, de = excluded.de WHERE excluded.monto < r.monto
             RETURNING empresa_id, conversacion_id, placa, monto, de)
         INSERT INTO rebaja_pasos (empresa_id, conversacion_id, placa, precio, monto, de, mensaje_id)
         SELECT n.empresa_id, n.conversacion_id, n.placa, (SELECT precio FROM vehiculos WHERE id = $2), n.monto, n.de,
                (SELECT max(id) FROM mensajes WHERE conversacion_id = n.conversacion_id AND NOT propio AND tipo <> 'aviso') FROM nueva n",
    )
    .bind(conversacion)
    .bind(vehiculo)
    .bind(monto)
    .bind(de)
    .execute(c)
    .await
    .map(|_| ())
}

/// Precios que se le dijeron hace tanto que ya no caben en lo que se lee de la charla: «te lo dejo en $3.900».
pub async fn precios_de_antes(base: &PgPool, conversacion: i64) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT z.texto FROM (SELECT m.texto, m.enviado_en, m.id FROM mensajes m WHERE m.conversacion_id = $1 AND m.tipo <> 'aviso' ORDER BY m.enviado_en DESC NULLS LAST, m.id DESC OFFSET 80) z
         JOIN mensajes m ON m.id = z.id WHERE m.propio AND m.eliminado_en IS NULL AND m.estado_entrega IS DISTINCT FROM 'fallido' AND z.texto ~* '(dej|baj|qued|pong).{0,60}[0-9]'
         ORDER BY z.enviado_en DESC NULLS LAST, z.id DESC LIMIT 60",
    )
    .bind(conversacion)
    .fetch_all(base)
    .await
}

/// De qué vehículo hablaban cuando ese chat quedó en pausa por el precio.
pub async fn pausa_de(base: &PgPool, conversacion: i64) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar("SELECT pausa_precio_de FROM conversaciones WHERE id = $1").bind(conversacion).fetch_one(base).await
}

/// Chats en pausa por el último precio en los que ya pasó el tiempo y nadie contestó. Los que contestó una persona dejan de estar en pausa.
pub async fn pausas_vencidas(base: &PgPool) -> sqlx::Result<Vec<Caso>> {
    sqlx::query(
        // Ninguna se queda puesta: también se levanta si ya se le contestó, si ese chat se apagó, o si pasó tanto que ya no viene al caso.
        "UPDATE conversaciones c SET pausa_precio_en = NULL FROM flujos f WHERE f.empresa_id = c.empresa_id AND c.pausa_precio_en IS NOT NULL
           AND (c.pausa_precio_en < now() - interval '3 days'
             OR (c.pausa_precio_en <= now() - make_interval(mins => f.espera_precio)
                 AND (NOT coalesce(modo_chat(c.automatico, c.lista_id, f.modo) = 'respondiendo', false)
                      OR coalesce((SELECT u.propio FROM mensajes u WHERE u.conversacion_id = c.id AND u.tipo <> 'aviso' AND NOT (u.propio AND u.tipo = 'texto' AND en_blanco(u.texto))
                                   ORDER BY u.enviado_en DESC NULLS LAST, u.id DESC LIMIT 1), true)))
             OR EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = c.id AND m.propio AND NOT m.automatico AND m.tipo <> 'aviso' AND m.recibido_en > c.pausa_precio_en
                         AND NOT (m.tipo = 'texto' AND en_blanco(m.texto))))",
    )
    .execute(base)
    .await?;
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT c.empresa_id, c.id AS conversacion_id, u.id AS mensaje_id, true AS rescate, true AS vencida, {DATOS} {DE_QUIEN}
         WHERE c.pausa_precio_en <= now() - make_interval(mins => f.espera_precio) AND coalesce(modo_chat(c.automatico, c.lista_id, f.modo) = 'respondiendo', false)
           AND c.tipo = 'individual' AND x.canal = 'whatsapp' AND k.ignorado IS NULL AND NOT u.propio
         ORDER BY c.pausa_precio_en LIMIT 10"
    )))
    .fetch_all(base)
    .await
}

#[derive(Debug, Clone, Default, PartialEq, Eq, FromRow)]
pub struct Linea {
    pub texto: Option<String>,
    pub propio: bool,
    pub tipo: String,
    /// Segundos desde 1970; 0 si no se sabe.
    pub fecha: i64,
}

/// Lo último que se hablaron, del más nuevo al más viejo.
///
/// Si el cliente contestó tocando una foto o una ficha, o devuelve una foto nuestra («este quiero»), el vehículo que enseña cuenta
/// como nombrado. WhatsApp conserva la huella de la foto al reenviarla: es la misma, no una parecida.
pub async fn historia(base: &PgPool, conversacion: i64) -> sqlx::Result<Vec<Linea>> {
    type Fila = (Option<String>, bool, String, i64, Option<String>, Option<String>);
    let v: Vec<Fila> = sqlx::query_as(
        // Una nota de voz que se entendió bien cuenta como escrita. La que se oyó a medias trae lo oído, pero sigue siendo un audio.
        sqlx::AssertSqlSafe(format!(
            "SELECT coalesce({DICHO}, CASE WHEN a.certeza >= {DUDOSO} AND a.oido <> '' THEN a.oido END) AS texto, m.propio, CASE WHEN m.tipo = 'audio' AND {DICHO} IS NOT NULL THEN 'texto' ELSE m.tipo END AS tipo,
                    coalesce(extract(epoch FROM m.enviado_en)::bigint, 0) AS fecha,
                    CASE WHEN NOT m.propio AND m.cita_a IS NOT NULL THEN
                      (SELECT CASE WHEN q.texto LIKE '% · %' THEN split_part(split_part(q.texto, E'\\n', 1), ' · ', 1)
                                   WHEN z.nombre !~* '^(foto|cat|ubicaci)' THEN regexp_replace(z.nombre, '^Ficha |[.][a-z0-9]+$', '', 'gi') END
                       FROM mensajes q LEFT JOIN archivos z ON z.mensaje_id = q.id
                       WHERE q.conversacion_id = m.conversacion_id AND q.id_externo = m.cita_a AND q.propio LIMIT 1) END,
                    CASE WHEN NOT m.propio AND m.tipo = 'imagen' AND a.sha256 IS NOT NULL THEN
                      (SELECT regexp_replace(z.nombre, '[.][a-z0-9]+$', '') FROM archivos z JOIN mensajes q ON q.id = z.mensaje_id
                       WHERE z.empresa_id = m.empresa_id AND z.sha256 = a.sha256 AND q.propio AND z.nombre !~* '^(foto|cat|ubicaci)' ORDER BY z.id DESC LIMIT 1) END
             FROM mensajes m LEFT JOIN archivos a ON a.mensaje_id = m.id
             WHERE m.conversacion_id = $1 AND m.tipo <> 'aviso' AND m.eliminado_en IS NULL AND NOT (m.propio AND m.tipo = 'texto' AND en_blanco(m.texto))
             ORDER BY m.enviado_en DESC NULLS LAST, m.id DESC LIMIT 90"
        )),
    )
    .bind(conversacion)
    .fetch_all(base)
    .await?;
    let mut h = Vec::with_capacity(v.len() + 1);
    for (texto, propio, tipo, fecha, sobre, nuestra) in v {
        if let Some(n) = nuestra {
            // No es una foto que haya que mirar: es decir cuál.
            if let Some(t) = texto {
                h.push(Linea { texto: Some(t), propio, tipo: "texto".into(), fecha });
            }
            h.push(Linea { texto: Some(n), propio, tipo: "texto".into(), fecha });
            continue;
        }
        h.push(Linea { texto, propio, tipo, fecha });
        // Del más nuevo al más viejo: lo que va detrás se dijo antes.
        if let Some(t) = sobre.filter(|t| !t.trim().is_empty()) {
            h.push(Linea { texto: Some(t), propio: false, tipo: "texto".into(), fecha });
        }
    }
    Ok(h)
}

/// Ya se le mandó el catálogo en PDF alguna vez, desde aquí o desde el teléfono.
pub async fn catalogo_dado(base: &PgPool, conversacion: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM mensajes m LEFT JOIN archivos a ON a.mensaje_id = m.id
         WHERE m.conversacion_id = $1 AND m.propio AND m.tipo = 'documento' AND m.eliminado_en IS NULL
           AND m.estado_entrega IS DISTINCT FROM 'fallido' AND coalesce(m.texto, a.nombre, '') !~* '^ficha')",
    )
    .bind(conversacion)
    .fetch_one(base)
    .await
}

/// Los carros que llegaron después de la última vez que vio todo lo que hay: el PDF o las fotos de todos. `None`: nunca lo ha visto entero.
pub async fn visto_todo(base: &PgPool, conversacion: i64) -> sqlx::Result<Option<Vec<i64>>> {
    sqlx::query_scalar(
        "WITH visto AS (SELECT greatest(
              (SELECT max(m.enviado_en) FROM mensajes m LEFT JOIN archivos a ON a.mensaje_id = m.id WHERE m.conversacion_id = $1 AND m.propio AND m.tipo = 'documento'
                 AND m.eliminado_en IS NULL AND m.estado_entrega IS DISTINCT FROM 'fallido' AND coalesce(m.texto, a.nombre, '') !~* '^ficha'),
              (SELECT max(hecho_en) FROM campana_destinos WHERE conversacion_id = $1 AND estado = 'enviado' AND cardinality(vehiculos) > 12),
              (SELECT max(creada_en) FROM decisiones WHERE conversacion_id = $1 AND resultado = 'enviada' AND adjunto IN ('Todas las fotos con precio', 'Catálogo en PDF')),
              (SELECT max(creado_en) FROM toques WHERE conversacion_id = $1 AND enviado AND adjunto IN ('Todas las fotos con precio', 'Catálogo en PDF'))) AS en)
         SELECT ARRAY(SELECT v.id FROM vehiculos v JOIN conversaciones c ON c.id = $1 AND c.empresa_id = v.empresa_id
             WHERE v.estado = 'disponible' AND v.dicho_vendido_en IS NULL AND v.llego_en > visto.en AND (v.tarjeta IS NOT NULL OR cardinality(v.fotos) > 0)
               -- Muchos a la vez no son novedad: es el catálogo que se cargó entero.
               AND (SELECT count(*) FROM vehiculos w WHERE w.empresa_id = v.empresa_id AND w.llego_en BETWEEN v.llego_en - interval '1 minute' AND v.llego_en + interval '1 minute') <= 5
             ORDER BY v.llego_en DESC LIMIT 8)
         FROM visto WHERE visto.en IS NOT NULL",
    )
    .bind(conversacion)
    .fetch_optional(base)
    .await
}

/// Lo que ya se le dijo solo en el último día, y lo que se le mandó con ello: no se repite. Lo que solo se anotó al
/// observar no se le dijo.
pub async fn dichos(base: &PgPool, conversacion: i64, responde: bool) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT x FROM decisiones, unnest(ARRAY[texto, adjunto]) x WHERE conversacion_id = $1 AND x IS NOT NULL
         AND (resultado = 'enviada' OR (resultado = 'observada' AND NOT $2)) AND creada_en > now() - interval '1 day'
         UNION ALL
         -- Los seguimientos no repiten la misma frase aunque pasen semanas.
         SELECT x FROM toques, unnest(ARRAY[texto, adjunto]) x WHERE conversacion_id = $1 AND x IS NOT NULL
         AND (enviado OR (motivo IS NULL AND NOT $2)) AND creado_en > now() - interval '60 days'
         UNION ALL
         -- Al retomarlo ya le llegaron las fotos de todos: un «sí» no las manda otra vez.
         SELECT 'Todas las fotos con precio' FROM campana_destinos WHERE conversacion_id = $1 AND estado = 'enviado' AND cardinality(vehiculos) > 3
         AND hecho_en > now() - interval '3 days'",
    )
    .bind(conversacion)
    .bind(responde)
    .fetch_all(base)
    .await
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decision {
    pub regla: Option<i64>,
    /// Por qué no se respondió.
    pub omitida: Option<String>,
    pub texto: String,
    /// Qué lo acompaña, dicho en palabras.
    pub adjunto: Option<String>,
    /// Por qué hace falta una persona. Órbita no vuelve a contestarle hasta que alguien lo haga o se lo pida.
    pub ayuda: Option<String>,
    /// La venta está madura: desde aquí la lleva una persona, aunque ya haya escrito.
    pub entrega: bool,
    /// Si se enfría, retomar a los días.
    pub calma: bool,
    /// En qué etapa queda, si no tenía una puesta por una persona.
    pub etapa: Option<&'static str>,
    /// Qué tan natural suena, y por qué perdió puntos.
    pub puntos: Option<i32>,
    pub peros: Vec<String>,
    /// La versión de la frase que se usó.
    pub gancho: Option<String>,
    /// El cliente puso día y hora: segundos desde 1970, el vehículo y si queda confirmada.
    pub cita: Option<crate::citas::Nueva>,
    /// Cuáles de los mensajes que salen citan uno del cliente: su posición y lo que decía.
    pub citar: Vec<(usize, String)>,
    /// Preguntó algo que no se sabe: de qué vehículo y qué.
    pub pregunta: Option<(Option<i64>, String)>,
    /// Algo que le conviene saber al dueño, sin que Órbita deje de encargarse.
    pub aviso: Option<String>,
    /// Contó que sí vino: la visita queda cumplida.
    pub vino: bool,
    /// Lo que busca y no hay.
    pub pedido: Option<String>,
    /// Antes de este momento (segundos desde 1970) no se le insiste: lo dejó para después.
    pub seguir: Option<i64>,
    /// Reserva, paga o manda un comprobante: se registra junto con la respuesta (`tratos.rs`).
    pub trato: Option<crate::tratos::Paso>,
    /// Qué tan urgente es para el dueño lo que dice `ayuda` o `aviso`: de 1 a 3.
    pub nivel: i16,
    /// Insiste en el último precio: este chat queda en pausa hasta que conteste una persona o pase el tiempo.
    pub pausa: bool,
    /// De qué vehículo insiste.
    pub pausa_de: Option<i64>,
    /// La única rebaja que se le hace de un vehículo: cuál y en cuánto se le dejó.
    pub rebaja: Option<(i64, i64)>,
    /// Qué vehículos ofrece cada mensaje de la respuesta, en el mismo orden, y lo que va en su lugar si al mandarlo alguno ya no está seguro.
    pub ofrece: Vec<(Vec<i64>, String)>,
}

/// Anota lo decidido y, si corresponde, lo pone en la cola de salida: las dos cosas o ninguna.
/// `false`: ya no vale, porque la conversación siguió o se apagó mientras se pensaba.
/// `ids`: uno para el texto y uno por archivo, en ese orden.
/// `piezas` son los mensajes de la respuesta, en orden: un texto, un archivo con su pie, o un archivo solo.
pub async fn decidir(base: &PgPool, c: &Caso, d: &Decision, ids: &[String], piezas: &[(String, Option<Archivo>)]) -> sqlx::Result<bool> {
    let mut t = base.begin().await?;
    let fila: Option<(i64, bool, String, Option<i64>)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT c.conexion_id, x.envia, {MODO},
                -- Lo mismo que mira `DE_QUIEN`: con un mensaje en blanco detrás, la respuesta se descartaba.
                (SELECT m.id FROM mensajes m WHERE m.conversacion_id = c.id AND m.tipo <> 'aviso' AND NOT (m.propio AND m.tipo = 'texto' AND en_blanco(m.texto))
                 ORDER BY enviado_en DESC NULLS LAST, id DESC LIMIT 1)
         FROM conversaciones c JOIN conexiones x ON x.id = c.conexion_id JOIN flujos f ON f.empresa_id = c.empresa_id
         WHERE c.empresa_id = $1 AND c.id = $2 FOR UPDATE OF c",
    )))
    .bind(c.empresa_id)
    .bind(c.conversacion_id)
    .fetch_optional(&mut *t)
    .await?;
    let Some((conexion, envia, modo, ultimo)) = fila else { return Ok(false) };
    if ultimo != Some(c.mensaje_id) || modo == "apagado" {
        return Ok(false);
    }
    let (resultado, motivo) = match (&d.omitida, modo == "respondiendo", envia) {
        (Some(m), ..) => ("omitida", Some(m.as_str())),
        (None, false, _) => ("observada", None),
        (None, true, false) => ("observada", Some("Responder desde Órbita está apagado para este número")),
        (None, true, true) => ("enviada", None),
    };
    let n = sqlx::query(
        "INSERT INTO decisiones (empresa_id, conversacion_id, mensaje_id, regla_id, resultado, motivo, texto, adjunto, puntos, peros, gancho, rescate, aviso)
         VALUES ($1, $2, $3, $4, $5, $6, nullif($7, ''), $8, $9, $10, $11, $12, $13)
         -- Al retomar, lo que se había callado se decide de nuevo.
         ON CONFLICT (mensaje_id) DO UPDATE SET regla_id = excluded.regla_id, resultado = excluded.resultado, motivo = excluded.motivo,
           texto = excluded.texto, adjunto = excluded.adjunto, puntos = excluded.puntos, peros = excluded.peros, gancho = excluded.gancho,
           aviso = excluded.aviso, rescate = true, creada_en = now()
         WHERE excluded.rescate AND decisiones.resultado = 'omitida' AND (NOT decisiones.rescate OR $14)",
    )
    .bind(c.empresa_id)
    .bind(c.conversacion_id)
    .bind(c.mensaje_id)
    .bind(d.regla)
    .bind(resultado)
    .bind(motivo)
    .bind(&d.texto)
    .bind(&d.adjunto)
    .bind(d.puntos)
    .bind(&d.peros)
    .bind(&d.gancho)
    .bind(c.rescate)
    .bind(&d.aviso)
    .bind(c.vencida)
    .execute(&mut *t)
    .await?;
    if n.rows_affected() == 0 {
        return Ok(false);
    }
    // Mientras se pensaba, otro cliente apartó ese vehículo: no se guarda nada y se decide de nuevo, ya sabiéndolo.
    if modo == "respondiendo"
        && let Some(p) = &d.trato
        && !crate::tratos::dar(&mut t, c.empresa_id, c.conversacion_id, p).await?
    {
        return Ok(false);
    }
    if resultado == "enviada" {
        // Sigue «esperando»: que haya contestado sola no significa que alguien la esté atendiendo.
        // Cada pieza es un mensaje, en el orden en que lo mandaría una persona.
        for (n, ((texto, archivo), id)) in piezas.iter().zip(ids).enumerate() {
            let mensaje = envios::poner(&mut t, c.empresa_id, c.conversacion_id, conexion, id, texto, None, archivo.as_ref()).await?;
            envios::ofrece(&mut t, mensaje, d.ofrece.get(n)).await?;
        }
    }
    // Observando no cambia nada: solo se anota lo que se habría hecho.
    if modo == "respondiendo" {
        sqlx::query("UPDATE conversaciones SET calma = $2 WHERE id = $1 AND calma <> $2")
            .bind(c.conversacion_id)
            .bind(d.calma)
            .execute(&mut *t)
            .await?;
        if let Some((vehiculo, monto)) = d.rebaja.filter(|_| resultado == "enviada") {
            anotar_rebaja(&mut t, c.conversacion_id, vehiculo, monto, "orbita").await?;
        }
        if d.pausa || c.vencida {
            sqlx::query("UPDATE conversaciones SET pausa_precio_en = CASE WHEN $2 THEN now() END, pausa_precio_de = CASE WHEN $2 THEN $3 ELSE pausa_precio_de END WHERE id = $1")
                .bind(c.conversacion_id)
                .bind(d.pausa)
                .bind(d.pausa_de)
                .execute(&mut *t)
                .await?;
        }
        if c.rescate {
            // El aviso a la persona sigue puesto. Si Órbita supo contestar, vuelve a encargarse hasta que haga falta de nuevo.
            sqlx::query(
                "UPDATE conversaciones SET sostenida_en = now(), entregada = entregada AND NOT $2,
                        ayuda = CASE WHEN $2 THEN ayuda ELSE coalesce(ayuda, $3) END, ayuda_en = CASE WHEN $2 THEN ayuda_en ELSE coalesce(ayuda_en, now()) END,
                        retomada_en = CASE WHEN $2 THEN now() ELSE retomada_en END WHERE id = $1",
            )
            .bind(c.conversacion_id)
            .bind(resultado == "enviada" && d.ayuda.is_none())
            .bind(&d.ayuda)
            .execute(&mut *t)
            .await?;
        } else if let Some(m) = &d.ayuda {
            sqlx::query("UPDATE conversaciones SET ayuda = $2, ayuda_en = now(), entregada = entregada OR $3 WHERE id = $1")
                .bind(c.conversacion_id)
                .bind(m)
                .bind(d.entrega)
                .execute(&mut *t)
                .await?;
        }
        if let Some(n) = &d.cita
            && resultado == "enviada"
        {
            crate::citas::proponer(&mut t, c.empresa_id, c.conversacion_id, n).await?;
        }
        for (n, dijo) in d.citar.iter().filter(|_| resultado == "enviada") {
            let Some(id) = ids.get(*n) else { continue };
            sqlx::query(
                "UPDATE mensajes SET cita_a = (SELECT q.id_externo FROM mensajes q LEFT JOIN archivos a ON a.mensaje_id = q.id
                   WHERE q.conversacion_id = $1 AND NOT q.propio AND coalesce(q.texto, a.oido) = $3
                   ORDER BY q.enviado_en DESC NULLS LAST, q.id DESC LIMIT 1) WHERE conversacion_id = $1 AND id_externo = $2 AND tipo = 'texto'",
            )
            .bind(c.conversacion_id)
            .bind(id)
            .bind(dijo)
            .execute(&mut *t)
            .await?;
        }
        if d.vino && resultado == "enviada" {
            sqlx::query("UPDATE citas SET estado = 'cumplida' WHERE conversacion_id = $1 AND (estado IN ('por_confirmar', 'confirmada')
                 -- Se había anotado que no vino, y él cuenta que sí.
                 OR (estado = 'no_vino' AND para BETWEEN now() - interval '20 days' AND now()))").bind(c.conversacion_id).execute(&mut *t).await?;
        }
        if let Some(que) = d.pedido.as_ref().filter(|_| resultado == "enviada") {
            crate::pedidos::anotar(&mut t, c.empresa_id, c.conversacion_id, c.mensaje_id, que).await?;
        }
        if let Some(desde) = d.seguir {
            sqlx::query("UPDATE conversaciones SET seguir_desde = to_timestamp($2) WHERE id = $1").bind(c.conversacion_id).bind(desde as f64).execute(&mut *t).await?;
        }
        if let Some(que) = d.ayuda.as_ref().or(d.aviso.as_ref()) {
            crate::avisos::anotar(&mut t, c.empresa_id, c.conversacion_id, c.mensaje_id, d.nivel.clamp(1, 3), que, d.ayuda.is_some()).await?;
        }
        if let Some((vehiculo, que)) = &d.pregunta {
            crate::cerebro::preguntar(&mut t, c.empresa_id, c.conversacion_id, c.mensaje_id, *vehiculo, que).await?;
        }
        if let Some(e) = d.etapa {
            sqlx::query(
                "UPDATE contactos k SET etapa = $2, ficha_version = ficha_version + 1 FROM conversaciones c
                 WHERE c.id = $1 AND k.empresa_id = c.empresa_id AND k.id = c.contacto_id
                   AND (k.etapa IS NULL OR k.etapa = 'sin_respuesta' OR ($2 IN ('descartado', 'negociando') AND k.etapa = 'interesado'))",
            )
            .bind(c.conversacion_id)
            .bind(e)
            .execute(&mut *t)
            .await?;
        }
    }
    envios::avisar(&mut t, c.empresa_id, c.conversacion_id).await?;
    t.commit().await?;
    Ok(true)
}

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Hecha {
    pub id: i64,
    pub conversacion: i64,
    pub cliente: Option<String>,
    pub escribio: Option<String>,
    pub resultado: String,
    pub motivo: Option<String>,
    pub texto: Option<String>,
    pub adjunto: Option<String>,
    pub regla: Option<String>,
    /// Milisegundos desde 1970.
    pub fecha: i64,
    pub puntos: Option<i32>,
    pub peros: Vec<String>,
    pub rescate: bool,
    /// Si escribió primero, por qué (`seguimiento.rs`).
    pub toque: Option<String>,
}

/// Las últimas, para revisar cómo lo está haciendo. Solo de las conversaciones que esa persona puede ver.
pub async fn hechas(base: &PgPool, p: &Persona) -> sqlx::Result<Vec<Hecha>> {
    sqlx::query_as(
        "SELECT d.id, d.conversacion_id AS conversacion, k.nombre AS cliente, CASE WHEN m.propio THEN NULL ELSE left(coalesce(m.texto, 'Audio: ' || nullif(v.oido, '')), 300) END AS escribio,
                d.resultado, d.motivo, d.texto, d.adjunto, r.nombre AS regla, (extract(epoch FROM d.creada_en) * 1000)::bigint AS fecha,
                d.puntos, d.peros, d.rescate, NULL::text AS toque
         FROM decisiones d JOIN conversaciones c ON c.id = d.conversacion_id JOIN mensajes m ON m.id = d.mensaje_id LEFT JOIN archivos v ON v.mensaje_id = m.id
         LEFT JOIN contactos k ON k.id = c.contacto_id LEFT JOIN reglas r ON r.id = d.regla_id
         WHERE d.empresa_id = $1 AND ($2 OR c.responsable_id IS NULL OR c.responsable_id = $3)
         UNION ALL
         SELECT -q.id, q.conversacion_id, k.nombre, NULL, CASE WHEN q.enviado THEN 'enviada' WHEN q.motivo IS NULL THEN 'observada' ELSE 'omitida' END,
                q.motivo, q.texto, q.adjunto, r.nombre, (extract(epoch FROM q.creado_en) * 1000)::bigint, q.puntos, '{}', false, q.clase
         FROM toques q JOIN conversaciones c ON c.id = q.conversacion_id LEFT JOIN contactos k ON k.id = c.contacto_id LEFT JOIN reglas r ON r.id = q.regla_id
         WHERE q.empresa_id = $1 AND ($2 OR c.responsable_id IS NULL OR c.responsable_id = $3)
         ORDER BY fecha DESC, id DESC LIMIT 60",
    )
    .bind(p.empresa)
    .bind(p.rol == Rol::Dueno)
    .bind(p.usuario)
    .fetch_all(base)
    .await
}

/// Nombre del negocio y fecha de hoy donde está.
/// Cómo se presentan el negocio (en el catálogo, por ejemplo) y quien atiende (por quién preguntar al llegar).
/// Sin `persona`, el dueño: así lo deja al día el catálogo conectado, que es de donde salen estos datos.
pub async fn renombrar(base: &PgPool, empresa: i64, persona: Option<i64>, negocio: Option<&str>, asesor: Option<&str>) -> sqlx::Result<()> {
    let mut t = base.begin().await?;
    if let Some(n) = negocio {
        sqlx::query("UPDATE empresas SET nombre = $2 WHERE id = $1").bind(empresa).bind(n).execute(&mut *t).await?;
    }
    if let Some(n) = asesor {
        sqlx::query(
            "UPDATE usuarios SET nombre = $3 WHERE empresa_id = $1 AND id = coalesce($2,
               (SELECT id FROM usuarios WHERE empresa_id = $1 AND rol = 'dueno' AND activo ORDER BY id LIMIT 1))",
        )
        .bind(empresa)
        .bind(persona)
        .bind(n)
        .execute(&mut *t)
        .await?;
    }
    t.commit().await
}

/// El nombre del negocio y el del dueño, para completar `{negocio}` y `{asesor}` en lo que se le dice al cliente.
pub async fn quienes(base: &PgPool, empresa: i64) -> sqlx::Result<(String, String)> {
    sqlx::query_as(
        "SELECT e.nombre, coalesce((SELECT u.nombre FROM usuarios u WHERE u.empresa_id = e.id AND u.rol = 'dueno' AND u.activo ORDER BY u.id LIMIT 1), '')
         FROM empresas e WHERE e.id = $1",
    )
    .bind(empresa)
    .fetch_one(base)
    .await
}

/// Quién atiende esa conversación y el teléfono por el que se le escribe: para la etiqueta de la ubicación. Si nadie la tomó, el
/// dueño.
pub async fn asesor(base: &PgPool, conversacion: i64) -> sqlx::Result<Option<(String, Option<String>)>> {
    sqlx::query_as(
        "SELECT coalesce((SELECT u.nombre FROM usuarios u WHERE u.empresa_id = c.empresa_id AND u.id = c.responsable_id AND u.activo),
                         (SELECT u.nombre FROM usuarios u WHERE u.empresa_id = c.empresa_id AND u.rol = 'dueno' AND u.activo ORDER BY u.id LIMIT 1), ''),
                x.cuenta
         FROM conversaciones c JOIN conexiones x ON x.id = c.conexion_id WHERE c.id = $1",
    )
    .bind(conversacion)
    .fetch_optional(base)
    .await
}

pub async fn negocio(base: &PgPool, empresa: i64) -> sqlx::Result<(String, String)> {
    sqlx::query_as(
        "SELECT e.nombre, to_char(now() AT TIME ZONE 'UTC' + make_interval(mins => coalesce(f.zona, 0)), 'DD-MM-YYYY')
         FROM empresas e LEFT JOIN flujos f ON f.empresa_id = e.id WHERE e.id = $1",
    )
    .bind(empresa)
    .fetch_one(base)
    .await
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
fn horario_con_zona_y_dias() {
        // Lunes 5 de enero de 1970, 00:00 universal.
        let lunes = 4 * 86400;
        let a = Ajustes { dias: vec![1], zona: -300, citas_desde: 8 * 60, citas_hasta: 18 * 60, ..Default::default() };
        assert!(!a.en_citas(lunes + 12 * 3600), "son las 7 de la mañana");
        assert!(a.en_citas(lunes + 13 * 3600));
        assert!(!a.en_citas(lunes + 25 * 3600), "20:00 ya es cerrado");
        assert!(!a.en_citas(lunes + 86400 + 15 * 3600), "martes");
    }
}

/// WhatsApp limitó el número: durante un día no se escribe por iniciativa propia. Contestar a quien escribe sigue igual.
pub async fn frenar(base: &PgPool, conexion: i64) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE flujos f SET frenado_hasta = now() + interval '24 hours' FROM conexiones x
         WHERE x.id = $1 AND f.empresa_id = x.empresa_id AND coalesce(f.frenado_hasta, 'epoch') < now() + interval '23 hours'",
    )
    .bind(conexion)
    .execute(base)
    .await
    .map(|_| ())
}

/// Hasta cuándo está frenada la iniciativa propia, en segundos desde 1970, si lo está.
pub async fn frenado(base: &PgPool, empresa: i64) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar("SELECT extract(epoch FROM frenado_hasta)::bigint FROM flujos WHERE empresa_id = $1 AND frenado_hasta > now()")
        .bind(empresa)
        .fetch_optional(base)
        .await
}

/// Las empresas que usan las respuestas automáticas, encendidas o no.
pub async fn empresas(base: &PgPool) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar("SELECT empresa_id FROM flujos ORDER BY empresa_id").fetch_all(base).await
}

/// El nombre del cliente de esa conversación y si lo escribió una persona del negocio.
pub async fn a_quien(base: &PgPool, conversacion: i64) -> sqlx::Result<Option<(String, bool)>> {
    sqlx::query_as(
        "SELECT k.nombre, k.nombre_origen IN ('manual', 'agenda', 'chat') FROM conversaciones c JOIN contactos k ON k.id = c.contacto_id
         WHERE c.id = $1 AND k.nombre IS NOT NULL",
    )
    .bind(conversacion)
    .fetch_optional(base)
    .await
}

/// Lo último decidido y lo último que no salió: desde ahí se vigila.
pub async fn ultimos(base: &PgPool, empresa: i64) -> sqlx::Result<(i64, i64)> {
    sqlx::query_as(
        "SELECT coalesce((SELECT max(id) FROM decisiones WHERE empresa_id = $1), 0),
                coalesce((SELECT max(id) FROM mensajes WHERE empresa_id = $1 AND estado_entrega = 'fallido'), 0)",
    )
    .bind(empresa)
    .fetch_one(base)
    .await
}

/// Lo decidido después de `desde`, sin lo que se dijo.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Novedad {
    pub id: i64,
    pub conversacion: i64,
    pub resultado: String,
    pub motivo: Option<String>,
    pub puntos: Option<i32>,
    pub rescate: bool,
    pub interes: Option<i32>,
    pub ayuda: bool,
}

pub async fn novedades(base: &PgPool, empresa: i64, desde: i64) -> sqlx::Result<Vec<Novedad>> {
    sqlx::query_as(
        "SELECT d.id, d.conversacion_id AS conversacion, d.resultado, d.motivo, d.puntos, d.rescate, c.interes,
                coalesce(c.ayuda = d.motivo, false) AS ayuda
         FROM decisiones d JOIN conversaciones c ON c.id = d.conversacion_id WHERE d.empresa_id = $1 AND d.id > $2 ORDER BY d.id LIMIT 100",
    )
    .bind(empresa)
    .bind(desde)
    .fetch_all(base)
    .await
}

/// Mensajes que no salieron después de `desde`, y por qué.
pub async fn fallidos(base: &PgPool, empresa: i64, desde: i64) -> sqlx::Result<Vec<(i64, i64, String)>> {
    sqlx::query_as(
        "SELECT id, conversacion_id, coalesce(motivo_fallo, 'sin motivo') FROM mensajes
         WHERE empresa_id = $1 AND id > $2 AND estado_entrega = 'fallido' ORDER BY id LIMIT 100",
    )
    .bind(empresa)
    .bind(desde)
    .fetch_all(base)
    .await
}

/// Clientes que escribieron hoy, donde Órbita contesta sola, y llevan más de `minutos` esperando.
pub async fn esperando(base: &PgPool, empresa: i64, minutos: i32) -> sqlx::Result<Vec<(i64, i64)>> {
    sqlx::query_as(
        "SELECT c.id, (extract(epoch FROM now() - u.recibido_en) / 60)::bigint
         FROM conversaciones c JOIN flujos f ON f.empresa_id = c.empresa_id LEFT JOIN contactos k ON k.id = c.contacto_id
         CROSS JOIN LATERAL (SELECT id, propio, recibido_en FROM mensajes m WHERE m.conversacion_id = c.id AND m.tipo <> 'aviso'
                             ORDER BY enviado_en DESC NULLS LAST, id DESC LIMIT 1) u
         WHERE c.empresa_id = $1 AND c.tipo = 'individual' AND k.ignorado IS NULL AND NOT u.propio
           AND modo_chat(c.automatico, c.lista_id, f.modo) = 'respondiendo'
           AND u.recibido_en BETWEEN now() - interval '12 hours' AND now() - make_interval(mins => $2)
           -- A las gracias no se les contesta: eso no es esperar.
           AND NOT EXISTS (SELECT 1 FROM decisiones d WHERE d.mensaje_id = u.id AND d.motivo IN ('Solo saluda o agradece', 'Solo un signo', 'Dice que avisa después'))",
    )
    .bind(empresa)
    .bind(minutos)
    .fetch_all(base)
    .await
}
