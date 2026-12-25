//! Escribir por iniciativa propia (A-04, A-05): abrir conversación con números nuevos o retomar a los que se enfriaron.
//!
//! **Nunca a dos a la vez.** Sale de uno en uno, con minutos de por medio que cambian, un tope al día y dos frenos: si
//! WhatsApp limita el número o si casi nadie contesta, se detiene. No somos un envío masivo: es la regla principal.

use sqlx::{FromRow, PgPool};

use crate::contactos::{self, Alias};
use crate::envios::{self, Archivo};
use crate::flujos;
use crate::seguimiento::{LIBRE, gastar_turno};
use crate::sesiones::{Persona, Rol};

pub const MAXIMO: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Campana {
    pub id: i64,
    pub nombre: String,
    pub texto: String,
    pub catalogo: bool,
    pub sigue: bool,
    pub por_dia: i32,
    pub estado: String,
    pub total: i64,
    pub enviados: i64,
    pub omitidos: i64,
    pub contestaron: i64,
    /// Responder está encendido en ese número.
    pub envia: bool,
    /// Cada cliente lleva su propio mensaje.
    pub propia: bool,
    /// Por qué se detuvo sola.
    pub freno: Option<String>,
}

/// Un número al que se le abre conversación, con el mensaje que ya revisó el dueño.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Apertura {
    /// Teléfono completo, solo dígitos.
    pub telefono: String,
    pub nombre: Option<String>,
    /// La nota del dueño. No se envía.
    pub contexto: Option<String>,
    pub texto: String,
    /// De qué vehículos van las fotos y la ficha.
    pub vehiculos: Vec<i64>,
    pub gancho: Option<String>,
    pub puntos: Option<i32>,
    /// Después, Órbita sigue la conversación.
    pub sigue: bool,
}

pub struct Nueva<'a> {
    pub conexion: i64,
    pub nombre: &'a str,
    pub texto: &'a str,
    pub catalogo: bool,
    pub sigue: bool,
    pub por_dia: i32,
    /// Conversaciones que ya existen.
    pub clientes: &'a [i64],
    /// Teléfonos completos, solo dígitos, y el nombre si se sabe.
    pub telefonos: &'a [(String, Option<String>)],
    /// Con su mensaje cada uno.
    pub aperturas: &'a [Apertura],
}

pub async fn listar(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Campana>> {
    sqlx::query_as(
        "SELECT k.id, k.nombre, k.texto, k.catalogo, k.sigue, k.por_dia, k.estado, x.envia, k.propia, k.freno, count(d.id) AS total,
                count(*) FILTER (WHERE d.estado = 'enviado') AS enviados, count(*) FILTER (WHERE d.estado = 'omitido') AS omitidos,
                count(*) FILTER (WHERE d.estado = 'enviado' AND EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = d.conversacion_id
                  AND NOT m.propio AND m.tipo <> 'aviso' AND m.recibido_en > d.hecho_en)) AS contestaron
         FROM campanas k JOIN conexiones x ON x.id = k.conexion_id LEFT JOIN campana_destinos d ON d.campana_id = k.id
         WHERE k.empresa_id = $1 GROUP BY k.id, x.envia ORDER BY k.id DESC LIMIT 50",
    )
    .bind(empresa)
    .fetch_all(base)
    .await
}

/// A quién se le puede volver a escribir.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Candidato {
    pub conversacion: i64,
    pub conexion: i64,
    pub nombre: Option<String>,
    pub telefono: Option<String>,
    pub etapa: Option<String>,
    /// Escribió alguna vez.
    pub escribio: bool,
    /// Lo último lo dijimos nosotros.
    pub callado: bool,
    /// Ya nos compró o hizo negocio con nosotros: se le puede ofrecer otro, no preguntarle si todavía busca.
    pub nuestro: bool,
    /// Días desde el último mensaje.
    pub dias: i32,
}

pub async fn candidatos(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Candidato>> {
    sqlx::query_as(
        "SELECT c.id AS conversacion, c.conexion_id AS conexion, coalesce(k.nombre, c.nombre) AS nombre, k.etapa,
                (SELECT min(i.valor) FROM identidades i WHERE i.contacto_id = c.contacto_id AND i.tipo = 'telefono') AS telefono,
                EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = c.id AND NOT m.propio AND m.tipo <> 'aviso') AS escribio,
                coalesce((SELECT m.propio FROM mensajes m WHERE m.conversacion_id = c.id AND m.tipo <> 'aviso'
                          ORDER BY m.enviado_en DESC NULLS LAST, m.id DESC LIMIT 1), false) AS callado,
                k.ignorado IS NOT NULL OR coalesce(k.etapa = 'vendido', false) AS nuestro, extract(day FROM now() - c.ultimo_mensaje_en)::int AS dias
         FROM conversaciones c JOIN conexiones x ON x.id = c.conexion_id AND x.canal = 'whatsapp'
         LEFT JOIN contactos k ON k.id = c.contacto_id
         WHERE c.empresa_id = $1 AND c.tipo = 'individual' AND c.ultimo_mensaje_en IS NOT NULL AND c.automatico IS NOT FALSE
           AND NOT EXISTS (SELECT 1 FROM listas l WHERE l.id = c.lista_id AND l.modo = 'ignorar')
           -- Los que nos compraron, sí; a quien se dejó de tratar por lo demás, nunca.
           AND (k.ignorado IN ('ya_compro', 'hizo_negocio', 'hizo_cambio') OR (k.ignorado IS NULL AND (k.etapa IS NULL OR k.etapa <> 'descartado')))
         ORDER BY c.ultimo_mensaje_en DESC LIMIT 1000",
    )
    .bind(empresa)
    .fetch_all(base)
    .await
}

/// La prepara en pausa. Los teléfonos que ya se conocen caen en su misma conversación.
pub async fn crear(base: &PgPool, p: &Persona, n: &Nueva<'_>) -> sqlx::Result<Result<i64, &'static str>> {
    let (nombre, texto) = (n.nombre.replace('\0', ""), n.texto.replace('\0', ""));
    let (nombre, texto) = (nombre.trim(), texto.trim());
    let mal = if p.rol != Rol::Dueno {
        Some("Solo el dueño puede escribir a varios")
    } else if nombre.is_empty() || nombre.chars().count() > 80 {
        Some("Ponle un nombre corto")
    } else if texto.is_empty() || texto.chars().count() > 2000 {
        Some("Escribe el mensaje, de hasta 2000 letras")
    } else if !(1..=100).contains(&n.por_dia) {
        Some("Entre 1 y 100 al día")
    } else if n.clientes.is_empty() && n.telefonos.is_empty() && n.aperturas.is_empty() {
        Some("Elige al menos un cliente")
    } else if n.clientes.len() + n.telefonos.len() + n.aperturas.len() > MAXIMO {
        Some("Son demasiados: hasta 500 por envío")
    } else if n.aperturas.iter().any(|a| a.texto.trim().is_empty() || a.texto.chars().count() > 2000 || a.texto.contains('\0')) {
        Some("Cada mensaje va escrito y con menos de 2000 letras")
    } else {
        None
    };
    if let Some(m) = mal {
        return Ok(Err(m));
    }
    let vale: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM conexiones WHERE empresa_id = $1 AND id = $2 AND canal = 'whatsapp')")
        .bind(p.empresa)
        .bind(n.conexion)
        .fetch_one(base)
        .await?;
    if !vale {
        return Ok(Err("Esa conexión no existe"));
    }
    let mut destinos = n.clientes.to_vec();
    let nuevos = n.telefonos.iter().map(|(t, n)| (t, n)).chain(n.aperturas.iter().map(|a| (&a.telefono, &a.nombre)));
    for (numero, nombre) in nuevos {
        let alias = [Alias { tipo: "telefono".into(), valor: numero.clone() }];
        let chat = format!("{numero}@s.whatsapp.net");
        let a = contactos::conversacion_individual(base, p.empresa, n.conexion, &chat, &alias, nombre.as_deref()).await?;
        // Aún sin mensajes: que no aparezca entre los que esperan respuesta.
        sqlx::query("UPDATE conversaciones SET estado = 'resuelta' WHERE id = $1 AND ultimo_mensaje_en IS NULL AND estado = 'esperando'")
            .bind(a.conversacion)
            .execute(base)
            .await?;
        destinos.push(a.conversacion);
    }
    let mut t = base.begin().await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO campanas (empresa_id, conexion_id, nombre, texto, catalogo, sigue, por_dia, propia) VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(p.empresa)
    .bind(n.conexion)
    .bind(nombre)
    .bind(texto)
    .bind(n.catalogo)
    .bind(n.sigue)
    .bind(n.por_dia)
    .bind(!n.aperturas.is_empty())
    .fetch_one(&mut *t)
    .await?;
    let r = sqlx::query(
        "INSERT INTO campana_destinos (empresa_id, campana_id, conversacion_id)
         SELECT $1, $2, c.id FROM unnest($3::bigint[]) WITH ORDINALITY AS l (id, n) JOIN conversaciones c
           ON c.id = l.id AND c.empresa_id = $1 AND c.conexion_id = $4 AND c.tipo = 'individual'
         ORDER BY l.n ON CONFLICT DO NOTHING",
    )
    .bind(p.empresa)
    .bind(id)
    .bind(&destinos)
    .bind(n.conexion)
    .execute(&mut *t)
    .await?;
    if r.rows_affected() == 0 {
        return Ok(Err("Elige al menos un cliente"));
    }
    // Los de las aperturas quedaron al final de `destinos`, en su orden.
    for (a, c) in n.aperturas.iter().zip(destinos.iter().skip(n.clientes.len() + n.telefonos.len())) {
        sqlx::query(
            "UPDATE campana_destinos SET texto = $3, contexto = nullif(btrim($4), ''), vehiculos = $5, gancho = $6, puntos = $7, sigue = $8
             WHERE campana_id = $1 AND conversacion_id = $2",
        )
        .bind(id)
        .bind(c)
        .bind(a.texto.trim())
        .bind(a.contexto.as_deref().unwrap_or_default())
        .bind(&a.vehiculos)
        .bind(&a.gancho)
        .bind(a.puntos)
        .bind(a.sigue)
        .execute(&mut *t)
        .await?;
    }
    flujos::predeterminar(&mut t, p.empresa).await?;
    envios::anotar(&mut t, p.empresa, Some(p.usuario), "campana_creada", "campana", id).await?;
    t.commit().await?;
    Ok(Ok(id))
}

/// Empieza o pausa. En pausa no sale ninguno más, ni el que ya se estaba escribiendo.
pub async fn mover(base: &PgPool, p: &Persona, id: i64, enviar: bool) -> sqlx::Result<bool> {
    if p.rol != Rol::Dueno {
        return Ok(false);
    }
    let mut t = base.begin().await?;
    // Al seguir, el dueño ya vio por qué se detuvo: se cuenta desde ahora.
    let n = sqlx::query(
        "UPDATE campanas SET estado = $3, freno = NULL, revisada_en = CASE WHEN $3 = 'enviando' AND freno IS NOT NULL THEN now() ELSE revisada_en END
         WHERE empresa_id = $1 AND id = $2 AND estado <> 'terminada'",
    )
        .bind(p.empresa)
        .bind(id)
        .bind(if enviar { "enviando" } else { "pausada" })
        .execute(&mut *t)
        .await?;
    if n.rows_affected() == 0 {
        return Ok(false);
    }
    let accion = if enviar { "campana_enviando" } else { "campana_pausada" };
    envios::anotar(&mut t, p.empresa, Some(p.usuario), accion, "campana", id).await?;
    t.commit().await?;
    Ok(true)
}

/// A quién le toca ahora.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Turno {
    pub empresa: i64,
    pub campana: i64,
    pub destino: i64,
    pub conversacion: i64,
    pub texto: String,
    pub catalogo: bool,
    pub nombre: Option<String>,
    /// El suyo, si cada cliente lleva su mensaje.
    pub propio: Option<String>,
    pub vehiculos: Vec<i64>,
}

/// Un número conocido y qué se sabe de él.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Conocido {
    pub conversacion: i64,
    pub nombre: Option<String>,
    /// El nombre lo escribió alguien del negocio.
    pub escrito: bool,
    /// Nos escribió alguna vez.
    pub escribio: bool,
    /// Por qué no se le debe escribir ahora.
    pub impide: Option<String>,
}

/// `recien`: acaba de escribir en otra parte (Messenger): se le contesta aunque se haya hablado hoy, si no fue hace un momento.
pub async fn conocido(base: &PgPool, empresa: i64, conexion: i64, telefono: &str, recien: bool) -> sqlx::Result<Option<Conocido>> {
    sqlx::query_as(
        "SELECT c.id AS conversacion, k.nombre, coalesce(k.nombre_origen IN ('manual', 'agenda'), false) AS escrito,
                EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = c.id AND NOT m.propio AND m.tipo <> 'aviso') AS escribio,
                CASE WHEN k.ignorado NOT IN ('ya_compro', 'hizo_negocio', 'hizo_cambio') THEN 'Está en tu lista de ignorados'
                     WHEN modo_chat(c.automatico, c.lista_id, NULL) = 'apagado' THEN 'Órbita está apagada para este cliente o su grupo'
                     WHEN k.etapa = 'descartado' AND k.ignorado IS NULL THEN 'Su ficha dice que ya se cerró'
                     WHEN c.ultimo_mensaje_en > now() - CASE WHEN $4 THEN interval '30 minutes' ELSE interval '12 hours' END THEN 'Hablaron hace poco'
                     WHEN EXISTS (SELECT 1 FROM campana_destinos d JOIN campanas y ON y.id = d.campana_id
                                  WHERE d.conversacion_id = c.id AND d.estado = 'espera' AND y.estado <> 'terminada') THEN 'Ya está en otro envío' END AS impide
         FROM identidades i JOIN conversaciones c ON c.empresa_id = i.empresa_id AND c.contacto_id = i.contacto_id AND c.conexion_id = $2 AND c.tipo = 'individual'
         JOIN contactos k ON k.id = c.contacto_id
         WHERE i.empresa_id = $1 AND i.canal = 'whatsapp' AND i.ambito = '' AND i.tipo = 'telefono' AND i.valor = $3
         ORDER BY c.ultimo_mensaje_en DESC NULLS LAST LIMIT 1",
    )
    .bind(empresa)
    .bind(conexion)
    .bind(telefono)
    .bind(recien)
    .fetch_optional(base)
    .await
}

/// Con al menos tantos envíos se juzga si vale la pena seguir.
const JUICIO: i64 = 12;

/// Detiene los envíos que casi nadie contesta: insistir con algo que no funciona es lo que WhatsApp castiga. Solo cuentan los
/// que ya tuvieron un día para contestar.
pub async fn frenar_las_malas(base: &PgPool) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE campanas k SET estado = 'pausada', freno = 'Contestaron ' || v.si || ' de los últimos ' || v.n || '. Revisa el mensaje antes de seguir'
         FROM (SELECT d.campana_id, count(*) AS n, count(*) FILTER (WHERE EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = d.conversacion_id
                        AND NOT m.propio AND m.tipo <> 'aviso' AND m.recibido_en > d.hecho_en)) AS si
               FROM campana_destinos d JOIN campanas y ON y.id = d.campana_id
               WHERE d.estado = 'enviado' AND y.estado = 'enviando' AND d.hecho_en < now() - interval '1 day' AND d.hecho_en > coalesce(y.revisada_en, 'epoch')
               GROUP BY 1) v
         WHERE v.campana_id = k.id AND k.estado = 'enviando' AND v.n >= $1 AND v.si * 10 < v.n",
    )
    .bind(JUICIO)
    .execute(base)
    .await
    .map(|_| ())
}

/// Uno por número como mucho: jamás se le escribe a dos a la vez.
pub async fn turnos(base: &PgPool) -> sqlx::Result<Vec<Turno>> {
    sqlx::query_as(
        sqlx::AssertSqlSafe(format!("SELECT DISTINCT ON (k.conexion_id) k.empresa_id AS empresa, k.id AS campana, d.id AS destino, d.conversacion_id AS conversacion,
                k.texto, k.catalogo, o.nombre, d.texto AS propio, d.vehiculos
         FROM campanas k JOIN conexiones x ON x.id = k.conexion_id LEFT JOIN flujos f ON f.empresa_id = k.empresa_id
         JOIN campana_destinos d ON d.campana_id = k.id AND d.estado = 'espera'
         JOIN conversaciones c ON c.id = d.conversacion_id LEFT JOIN contactos o ON o.id = c.contacto_id
         WHERE k.estado = 'enviando' AND {LIBRE}
           AND (SELECT count(*) FROM campana_destinos e JOIN campanas y ON y.id = e.campana_id
                WHERE y.conexion_id = k.conexion_id AND e.estado = 'enviado'
                  -- Por día es desde la medianoche de aquí. Contando 24 horas, lo de ayer en la tarde no dejaba salir a nadie esta mañana (23-dic).
                  AND e.hecho_en AT TIME ZONE 'UTC' + make_interval(mins => coalesce(f.zona, 0)) >= date_trunc('day', now() AT TIME ZONE 'UTC' + make_interval(mins => coalesce(f.zona, 0)))) < k.por_dia
         -- Con dos envíos a la vez se turnan: sigue el que hace más rato no manda.
         ORDER BY k.conexion_id, (SELECT max(e.hecho_en) FROM campana_destinos e WHERE e.campana_id = k.id) NULLS FIRST, k.id, d.id")),
    )
    .fetch_all(base)
    .await
}

/// Lo saca de la fila sin escribirle, diciendo por qué.
pub async fn saltar(base: &PgPool, u: &Turno, motivo: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE campana_destinos SET estado = 'omitido', motivo = $2, hecho_en = now() WHERE id = $1 AND estado = 'espera'")
        .bind(u.destino)
        .bind(motivo)
        .execute(base)
        .await?;
    sqlx::query(
        "UPDATE campanas SET estado = 'terminada'
         WHERE id = $1 AND NOT EXISTS (SELECT 1 FROM campana_destinos WHERE campana_id = $1 AND estado = 'espera')",
    )
    .bind(u.campana)
    .execute(base)
    .await
    .map(|_| ())
}

/// Pone en la cola lo de ese turno (`piezas`, en orden, cada una con su identificador), o lo salta diciendo por qué.
/// Todo o nada.
pub async fn enviar(base: &PgPool, u: &Turno, piezas: &[(String, Option<Archivo>)], ids: &[String]) -> sqlx::Result<bool> {
    let mut t = base.begin().await?;
    type Fila = (i64, bool, Option<bool>, Option<String>, bool, bool);
    let fila: Option<Fila> = sqlx::query_as(
        "SELECT c.conexion_id, coalesce(d.sigue, k.sigue), modo_chat(c.automatico, c.lista_id, NULL) = 'apagado', CASE WHEN o.ignorado IS NULL THEN o.etapa END, coalesce(c.ultimo_mensaje_en > now() - CASE WHEN d.contexto ~* 'escribi[oó]' THEN interval '30 minutes' ELSE interval '12 hours' END, false),
                coalesce(o.ignorado NOT IN ('ya_compro', 'hizo_negocio', 'hizo_cambio'), false)
         FROM campana_destinos d JOIN campanas k ON k.id = d.campana_id JOIN conversaciones c ON c.id = d.conversacion_id
         JOIN conexiones x ON x.id = c.conexion_id LEFT JOIN contactos o ON o.id = c.contacto_id
         WHERE d.id = $1 AND d.estado = 'espera' AND k.estado = 'enviando' AND x.envia FOR UPDATE OF d, k, c",
    )
    .bind(u.destino)
    .fetch_optional(&mut *t)
    .await?;
    let Some((conexion, sigue, apagada, etapa, hablando, ignorado)) = fila else { return Ok(false) };
    let motivo = if ignorado {
        Some("Está en tu lista de ignorados")
    } else if apagada == Some(true) {
        Some("Órbita está apagada para este cliente o su grupo")
    } else if etapa.as_deref() == Some("descartado") {
        Some("Su ficha dice que ya se cerró")
    } else if hablando {
        Some("Hablaron hace poco")
    } else {
        None
    };
    let mut mensajes = vec![];
    if motivo.is_none() {
        for ((texto, archivo), id) in piezas.iter().zip(ids) {
            mensajes.push(envios::poner(&mut t, u.empresa, u.conversacion, conexion, id, texto, None, archivo.as_ref()).await?);
        }
        sqlx::query(
            "UPDATE conversaciones SET estado = CASE WHEN estado = 'resuelta' THEN 'esperando' ELSE estado END,
                    automatico = CASE WHEN $2 THEN true ELSE automatico END, ayuda = CASE WHEN $2 THEN NULL ELSE ayuda END,
                    entregada = entregada AND NOT $2, retomada_en = CASE WHEN $2 THEN now() ELSE retomada_en END
             WHERE id = $1",
        )
        .bind(u.conversacion)
        .bind(sigue)
        .execute(&mut *t)
        .await?;
        // Nos había comprado y se le ofrece otro: si contesta, se le atiende como a cualquiera. Sigue constando que compró, y no se le insiste.
        sqlx::query(
            "UPDATE contactos k SET ignorado = NULL, ignorado_en = NULL, etapa = 'vendido', ficha_version = ficha_version + 1 FROM conversaciones c
             WHERE c.id = $1 AND k.id = c.contacto_id AND k.ignorado IN ('ya_compro', 'hizo_negocio', 'hizo_cambio')",
        )
        .bind(u.conversacion)
        .execute(&mut *t)
        .await?;
        // Gasta el turno del número: lo comparten las aperturas y los seguimientos.
        gastar_turno(&mut t, conexion).await?;
    }
    sqlx::query("UPDATE campana_destinos SET estado = $2, motivo = $3, hecho_en = now(), mensajes = $4 WHERE id = $1")
        .bind(u.destino)
        .bind(if motivo.is_some() { "omitido" } else { "enviado" })
        .bind(motivo)
        .bind(&mensajes)
        .execute(&mut *t)
        .await?;
    sqlx::query(
        "UPDATE campanas SET estado = 'terminada'
         WHERE id = $1 AND NOT EXISTS (SELECT 1 FROM campana_destinos WHERE campana_id = $1 AND estado = 'espera')",
    )
    .bind(u.campana)
    .execute(&mut *t)
    .await?;
    envios::avisar(&mut t, u.empresa, u.conversacion).await?;
    t.commit().await?;
    Ok(true)
}
