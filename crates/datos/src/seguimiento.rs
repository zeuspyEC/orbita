//! Lo que hace falta saber para volver a escribirle a un cliente, y el turno para hacerlo. Qué, cuándo y a quién lo decide el
//! servidor (`seguimiento.rs`, `docs/SEGUIMIENTO.md`); aquí se lee, se anota y se garantiza que salga uno por vez.

use sqlx::{FromRow, PgConnection, PgPool};

use crate::envios::{self, Archivo};
use crate::flujos::Decision;
use crate::sesiones::{Persona, Rol};
use crate::voz::DICHO;

/// Un cliente al que tal vez toque escribirle.
#[derive(Debug, Clone, Default, PartialEq, Eq, FromRow)]
pub struct Posible {
    pub conversacion: i64,
    pub conexion: i64,
    pub cliente: Option<String>,
    /// El último mensaje de la conversación, de quién es y cuándo fue (segundos desde 1970).
    pub mensaje: i64,
    pub propio: bool,
    pub solo: bool,
    pub ultimo_en: i64,
    /// Lo último que escribió el cliente.
    pub suyo_en: Option<i64>,
    pub suyo: Option<String>,
    pub suyo_id: Option<i64>,
    /// El mensaje con que pidió algo que no hay.
    pub pedido: Option<i64>,
    /// Lo último nuestro llegó a su teléfono.
    pub llega: bool,
    /// Toques desde que escribió por última vez, y cuándo fue el último.
    pub toques: i64,
    pub toque_en: Option<i64>,
    /// Cuántas veces seguidas se le ha escrito sin que él escribiera, por lo que fuera menos una visita.
    pub seguidas: i64,
    /// Llevaba tiempo callado y le volvimos a escribir nosotros («Escribir a varios»): desde entonces no ha dicho nada.
    pub reabierto: bool,
    pub interes: i32,
    pub calma: bool,
    /// Espera a una persona.
    pub espera: bool,
    pub responde: bool,
    /// Minuto del día (hora universal) en que suele escribir.
    pub suele: Option<i32>,
    pub cita: Option<i64>,
    pub cita_para: Option<i64>,
    pub cita_estado: Option<String>,
    pub cita_sin_hora: bool,
    /// Ya se le recordó, o ya se le escribió después de esa visita.
    pub cita_hecha: bool,
    /// Ya se le ofreció otro día, después de no saberse de él.
    pub cita_segunda: bool,
    /// Ya se le recordó la noche anterior.
    pub cita_vispera: bool,
    /// Cuándo quedaron, en segundos desde 1970.
    pub cita_acordada: Option<i64>,
    pub desde: Option<i64>,
}

/// Los clientes con movimiento reciente que Órbita puede seguir. De los que solo están en el historial que entregó el
/// teléfono al vincular, ninguno: no se le escribe a la agenda entera.
pub async fn posibles(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Posible>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT c.id AS conversacion, c.conexion_id AS conexion, k.nombre AS cliente, u.id AS mensaje, u.propio, u.propio AND u.automatico AS solo,
                extract(epoch FROM u.enviado_en)::bigint AS ultimo_en, extract(epoch FROM s.enviado_en)::bigint AS suyo_en, s.texto AS suyo, s.id AS suyo_id,
                (SELECT max(p.mensaje_id) FROM pedidos p WHERE p.conversacion_id = c.id AND p.cerrado_en IS NULL) AS pedido,
                u.estado_entrega IS NULL OR u.estado_entrega IN ('entregado', 'leido')
                  OR EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = c.id AND m.propio AND m.estado_entrega IN ('entregado', 'leido')
                             AND m.enviado_en > now() - interval '7 days') AS llega,
                t.n AS toques, extract(epoch FROM t.en)::bigint AS toque_en, coalesce(c.interes, 50) AS interes, c.calma,
                (SELECT count(*) FROM toques q WHERE q.conversacion_id = c.id AND q.enviado AND q.clase IN ('silencio', 'retomar', 'apertura', 'llego', 'novedades')
                  AND q.creado_en > coalesce(s.enviado_en, 'epoch')) AS seguidas,
                EXISTS (SELECT 1 FROM campana_destinos d WHERE d.conversacion_id = c.id AND d.estado = 'enviado' AND d.hecho_en > coalesce(s.enviado_en, 'epoch')) AS reabierto,
                (c.ayuda IS NOT NULL AND NOT c.entregada AND coalesce(c.retomada_en, 'epoch') < c.ayuda_en
                  AND NOT EXISTS (SELECT 1 FROM mensajes h WHERE h.conversacion_id = c.id AND h.propio AND NOT h.automatico AND h.tipo <> 'aviso'
                                  AND h.recibido_en > c.ayuda_en)) AS espera,
                modo_chat(c.automatico, c.lista_id, f.modo) = 'respondiendo' AS responde,
                (SELECT percentile_disc(0.5) WITHIN GROUP (ORDER BY (extract(hour FROM m.enviado_en AT TIME ZONE 'UTC') * 60 + extract(minute FROM m.enviado_en))::int)
                 FROM mensajes m WHERE m.conversacion_id = c.id AND NOT m.propio AND m.tipo <> 'aviso' HAVING count(*) >= 3) AS suele,
                z.id AS cita, extract(epoch FROM z.para)::bigint AS cita_para, z.estado AS cita_estado, coalesce(z.sin_hora, false) AS cita_sin_hora,
                -- Antes de la visita, si ya se le recordó; después, si ya se le escribió por ella.
                CASE WHEN z.para > now() THEN z.recordada_en IS NOT NULL ELSE EXISTS (SELECT 1 FROM toques q WHERE q.conversacion_id = c.id AND q.clase IN ('no_vino', 'paso', 'despues')
                  AND q.creado_en > z.para) END AS cita_hecha,
                EXISTS (SELECT 1 FROM toques q WHERE q.conversacion_id = c.id AND q.clase = 'segunda' AND q.creado_en > z.para) AS cita_segunda,
                coalesce(z.vispera_en IS NOT NULL, false) AS cita_vispera, extract(epoch FROM z.acordada_en)::bigint AS cita_acordada, extract(epoch FROM c.seguir_desde)::bigint AS desde
         FROM conversaciones c JOIN flujos f ON f.empresa_id = c.empresa_id
         JOIN conexiones x ON x.id = c.conexion_id AND x.canal = 'whatsapp'
         LEFT JOIN contactos k ON k.id = c.contacto_id
         CROSS JOIN LATERAL (SELECT id, propio, automatico, origen, enviado_en, recibido_en, estado_entrega FROM mensajes m
            WHERE m.conversacion_id = c.id AND m.tipo <> 'aviso' ORDER BY enviado_en DESC NULLS LAST, id DESC LIMIT 1) u
         LEFT JOIN LATERAL (SELECT m.id, m.enviado_en, left({DICHO}, 400) AS texto FROM mensajes m LEFT JOIN archivos a ON a.mensaje_id = m.id
            WHERE m.conversacion_id = c.id AND NOT m.propio AND m.tipo <> 'aviso' ORDER BY m.enviado_en DESC NULLS LAST, m.id DESC LIMIT 1) s ON true
         LEFT JOIN LATERAL (SELECT count(*) AS n, max(q.creado_en) AS en FROM toques q
            WHERE q.conversacion_id = c.id AND q.clase IN ('silencio', 'retomar', 'apertura') AND q.creado_en > coalesce(s.enviado_en, 'epoch')) t ON true
         LEFT JOIN LATERAL (SELECT * FROM citas y WHERE y.conversacion_id = c.id AND y.estado <> 'cancelada' AND y.para > now() - interval '10 days'
            ORDER BY y.estado IN ('por_confirmar', 'confirmada') DESC, y.para DESC LIMIT 1) z ON true
         WHERE c.empresa_id = $1 AND c.tipo = 'individual' AND c.estado <> 'resuelta' AND k.ignorado IS NULL AND u.origen = 'en_vivo'
           AND (k.etapa IS NULL OR k.etapa IN ('interesado', 'negociando', 'sin_respuesta'))
           -- Quien ya está pagando uno no necesita que le pregunten si sigue interesado.
           AND NOT EXISTS (SELECT 1 FROM tratos t WHERE t.conversacion_id = c.id AND t.estado NOT IN ('entregado', 'cancelado'))
           AND coalesce(modo_chat(c.automatico, c.lista_id, f.modo) <> 'apagado', false)
           -- Encender para todos no despierta conversaciones viejas.
           AND (modo_chat(c.automatico, c.lista_id, NULL) = 'respondiendo' OR f.modo <> 'respondiendo' OR u.recibido_en > f.estrenado_en)
           -- «No le escribas» vale hasta que el cliente vuelva a escribir.
           AND (c.no_seguir_en IS NULL OR s.enviado_en > c.no_seguir_en)
           -- Quien espera un vehículo puntual, hasta un año: solo se le escribe cuando llega.
           AND (u.enviado_en > now() - interval '45 days' OR EXISTS (SELECT 1 FROM pedidos p WHERE p.conversacion_id = c.id AND p.cerrado_en IS NULL AND p.creado_en > now() - interval '1 year'))
         ORDER BY u.enviado_en DESC LIMIT 1000"
    )))
    .bind(empresa)
    .fetch_all(base)
    .await
}

/// Los números que pueden escribir ahora por iniciativa propia: conectados, sin nada en la cola y con el turno libre.
pub async fn libres(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT x.id FROM conexiones x LEFT JOIN flujos f ON f.empresa_id = x.empresa_id WHERE x.empresa_id = $1 AND {LIBRE} ORDER BY x.id"
    )))
    .bind(empresa)
    .fetch_all(base)
    .await
}

/// Condición del turno sobre la conexión `x` y el ajuste `f`. Es la que impide escribirle a dos personas a la vez.
pub(crate) const LIBRE: &str = "x.canal = 'whatsapp' AND x.envia AND x.estado = 'conectada' AND x.iniciativa_en <= now()
     AND coalesce(f.frenado_hasta, 'epoch') < now()
     AND NOT EXISTS (SELECT 1 FROM mensajes p JOIN conversaciones q ON q.id = p.conversacion_id
                     WHERE q.conexion_id = x.id AND p.automatico AND p.estado_entrega = 'pendiente' AND p.recibido_en > now() - interval '30 minutes')";

/// Gasta el turno: lo siguiente sale entre 2 y 4 minutos después, sin parar, y siempre a una sola persona (dueño, 22-dic). Nadie
/// escribe con un cronómetro.
pub(crate) async fn gastar_turno(t: &mut PgConnection, conexion: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE conexiones SET iniciativa_en = now() + interval '2 minutes' + random() * interval '2 minutes' WHERE id = $1")
        .bind(conexion)
        .execute(t)
        .await
        .map(|_| ())
}

/// Qué se le va a escribir y por qué.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Toque<'a> {
    pub empresa: i64,
    pub conversacion: i64,
    pub clase: &'a str,
    pub regla: Option<i64>,
    pub vehiculo: Option<i64>,
    /// El último mensaje que se vio al decidir: si ya hay otro, la conversación cambió y no sale.
    pub mensaje: i64,
    pub cita: Option<i64>,
    /// Se envía de verdad; si no, solo se anota.
    pub responde: bool,
}

/// Lo anota y lo pone en la cola: las dos cosas o ninguna. `false`: ya no vale, porque algo cambió mientras se pensaba.
pub async fn escribir(base: &PgPool, q: &Toque<'_>, d: &Decision, ids: &[String], piezas: &[(String, Option<Archivo>)]) -> sqlx::Result<bool> {
    let mut t = base.begin().await?;
    let fila: Option<(i64, bool, Option<i64>)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT x.id, coalesce(modo_chat(c.automatico, c.lista_id, f.modo) = 'respondiendo', false) AND {LIBRE},
                (SELECT m.id FROM mensajes m WHERE m.conversacion_id = c.id AND m.tipo <> 'aviso' ORDER BY enviado_en DESC NULLS LAST, id DESC LIMIT 1)
         FROM conversaciones c JOIN conexiones x ON x.id = c.conexion_id JOIN flujos f ON f.empresa_id = c.empresa_id
         WHERE c.empresa_id = $1 AND c.id = $2 FOR UPDATE OF c, x"
    )))
    .bind(q.empresa)
    .bind(q.conversacion)
    .fetch_optional(&mut *t)
    .await?;
    let Some((conexion, puede, ultimo)) = fila else { return Ok(false) };
    if ultimo != Some(q.mensaje) || (q.responde && !puede) {
        return Ok(false);
    }
    let enviado = q.responde && d.omitida.is_none();
    sqlx::query(
        "INSERT INTO toques (empresa_id, conversacion_id, clase, regla_id, vehiculo_id, gancho, texto, adjunto, puntos, enviado, motivo)
         VALUES ($1, $2, $3, $4, $5, $6, nullif($7, ''), $8, $9, $10, $11)",
    )
    .bind(q.empresa)
    .bind(q.conversacion)
    .bind(q.clase)
    .bind(q.regla)
    .bind(q.vehiculo)
    .bind(&d.gancho)
    .bind(&d.texto)
    .bind(&d.adjunto)
    .bind(d.puntos)
    .bind(enviado)
    .bind(&d.omitida)
    .execute(&mut *t)
    .await?;
    if enviado {
        for (n, ((texto, archivo), id)) in piezas.iter().zip(ids).enumerate() {
            let mensaje = envios::poner(&mut t, q.empresa, q.conversacion, conexion, id, texto, None, archivo.as_ref()).await?;
            envios::ofrece(&mut t, mensaje, d.ofrece.get(n)).await?;
        }
        gastar_turno(&mut t, conexion).await?;
        sqlx::query("UPDATE conversaciones SET seguir_desde = NULL, calma = $2 WHERE id = $1").bind(q.conversacion).bind(d.calma).execute(&mut *t).await?;
    }
    if q.responde && matches!(q.clase, "recordar" | "vispera") {
        let cual = if q.clase == "vispera" { "UPDATE citas SET vispera_en = now() WHERE id = $1" } else { "UPDATE citas SET recordada_en = now() WHERE id = $1" };
        sqlx::query(cual).bind(q.cita).execute(&mut *t).await?;
    }
    // Ya se le dijo que ese día no se atiende: esa visita no va; la nueva la pone él.
    if enviado && q.clase == "cerrado" {
        sqlx::query("UPDATE citas SET estado = 'cancelada' WHERE id = $1").bind(q.cita).execute(&mut *t).await?;
    }
    // Venía por ese carro o esperaba un dato de él, y ya sabe que no está.
    if enviado && q.clase == "negociado" {
        sqlx::query("UPDATE citas SET estado = 'cancelada' WHERE id = $1").bind(q.cita).execute(&mut *t).await?;
        sqlx::query("UPDATE preguntas SET respondida_en = now() WHERE conversacion_id = $1 AND vehiculo_id = $2 AND respondida_en IS NULL").bind(q.conversacion).bind(q.vehiculo).execute(&mut *t).await?;
    }
    envios::avisar(&mut t, q.empresa, q.conversacion).await?;
    t.commit().await?;
    Ok(true)
}

/// Conversaciones que esperan algo de un carro: tienen visita por delante, o preguntaron un dato que nadie ha contestado.
pub async fn esperan_uno(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar(
        "SELECT conversacion_id FROM citas WHERE empresa_id = $1 AND estado IN ('por_confirmar', 'confirmada') AND para > now()
         UNION SELECT conversacion_id FROM preguntas WHERE empresa_id = $1 AND respondida_en IS NULL AND vehiculo_id IS NOT NULL AND creada_en > now() - interval '7 days'",
    )
    .bind(empresa)
    .fetch_all(base)
    .await
}

/// Más tarde (`desde`, en segundos desde 1970) o, sin fecha, no escribirle hasta que él lo haga. `false`: no existe o no
/// la puede ver.
pub async fn aplazar(base: &PgPool, p: &Persona, conversacion: i64, desde: Option<i64>) -> sqlx::Result<bool> {
    let mut t = base.begin().await?;
    let n = sqlx::query(
        "UPDATE conversaciones SET seguir_desde = to_timestamp($3), no_seguir_en = CASE WHEN $3::float8 IS NULL THEN
                -- Hasta su último mensaje, no «ahora»: la hora del cliente viene en segundos enteros y de otro reloj.
                coalesce((SELECT max(m.enviado_en) FROM mensajes m WHERE m.conversacion_id = conversaciones.id AND NOT m.propio AND m.tipo <> 'aviso'), 'epoch') END
         WHERE empresa_id = $1 AND id = $2 AND ($4 OR responsable_id IS NULL OR responsable_id = $5)",
    )
    .bind(p.empresa)
    .bind(conversacion)
    .bind(desde.map(|d| d as f64))
    .bind(p.rol == Rol::Dueno)
    .bind(p.usuario)
    .execute(&mut *t)
    .await?;
    if n.rows_affected() == 0 {
        return Ok(false);
    }
    let accion = if desde.is_some() { "seguimiento_aplazado" } else { "seguimiento_quitado" };
    envios::anotar(&mut t, p.empresa, Some(p.usuario), accion, "conversacion", conversacion).await?;
    t.commit().await?;
    Ok(true)
}

/// Quien recibió todos sus toques y un día después sigue callado pasa a «no respondió»; quien volvió a escribir deja de
/// estarlo.
pub async fn ordenar(base: &PgPool, agotados: &[i64]) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE contactos k SET etapa = 'sin_respuesta', ficha_version = ficha_version + 1 FROM conversaciones c
         WHERE c.id = ANY ($1) AND c.empresa_id = k.empresa_id AND c.contacto_id = k.id
           AND (k.etapa IS NULL OR k.etapa = 'interesado' OR (c.calma AND k.etapa = 'negociando'))",
    )
    .bind(agotados)
    .execute(base)
    .await?;
    sqlx::query(
        "UPDATE contactos k SET etapa = NULL, ficha_version = ficha_version + 1 FROM conversaciones c
         WHERE k.etapa = 'sin_respuesta' AND c.empresa_id = k.empresa_id AND c.contacto_id = k.id
           AND EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = c.id AND NOT m.propio AND m.tipo <> 'aviso'
                       AND m.recibido_en > (SELECT max(q.creado_en) FROM toques q WHERE q.conversacion_id = c.id))",
    )
    .execute(base)
    .await
    .map(|_| ())
}

/// Quien escribió antes de que llegara un vehículo y todavía no recibió el aviso.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Buscaba {
    pub conversacion: i64,
    pub dijo: String,
}

/// Vehículos que llegaron en los últimos tres días.
pub async fn recien_llegados(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar(
        "SELECT id FROM vehiculos v WHERE empresa_id = $1 AND estado = 'disponible' AND dicho_vendido_en IS NULL AND NOT EXISTS (SELECT 1 FROM tratos t WHERE t.vehiculo_id = v.id AND NOT t.prueba AND t.estado <> 'cancelado' AND (t.estado <> 'entregado' OR t.movido_en > v.llego_en)) AND llego_en > now() - interval '3 days'
           -- Muchos a la vez no son novedad: es el catálogo que se cargó entero.
           AND (SELECT count(*) FROM vehiculos w WHERE w.empresa_id = $1 AND w.llego_en BETWEEN v.llego_en - interval '1 minute' AND v.llego_en + interval '1 minute') <= 5
         ORDER BY llego_en DESC LIMIT 20",
    )
    .bind(empresa)
    .fetch_all(base)
    .await
}

pub async fn buscaban(base: &PgPool, empresa: i64, vehiculo: i64) -> sqlx::Result<Vec<Buscaba>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT c.id AS conversacion, left(string_agg({DICHO}, E'\\n' ORDER BY m.enviado_en DESC), 4000) AS dijo
         FROM conversaciones c JOIN mensajes m ON m.conversacion_id = c.id AND NOT m.propio AND m.tipo <> 'aviso' LEFT JOIN archivos a ON a.mensaje_id = m.id
         WHERE c.empresa_id = $1 AND c.tipo = 'individual' AND (c.ultimo_mensaje_en > now() - interval '60 days' OR EXISTS (SELECT 1 FROM pedidos p WHERE p.conversacion_id = c.id AND p.cerrado_en IS NULL))
           AND m.recibido_en < (SELECT llego_en FROM vehiculos v WHERE v.id = $2)
           AND NOT EXISTS (SELECT 1 FROM toques q WHERE q.conversacion_id = c.id AND q.vehiculo_id = $2)
         GROUP BY c.id HAVING string_agg({DICHO}, '') IS NOT NULL"
    )))
    .bind(empresa)
    .bind(vehiculo)
    .fetch_all(base)
    .await
}

/// Los carros que llegaron después de lo último que vio cada cliente, desde dos. Lo último que vio es el catálogo en PDF, las
/// fotos de todos o las novedades de antes; si no vio nada de eso, cuenta desde que empezó a hablar. A quien no contestó dos
/// veces a las novedades no se le mandan más, y no salen más de veinte al día.
pub async fn novedades(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<(i64, Vec<i64>)>> {
    sqlx::query_as(
        "WITH nuevos AS (SELECT id, llego_en FROM vehiculos v WHERE empresa_id = $1 AND estado = 'disponible' AND dicho_vendido_en IS NULL AND NOT EXISTS (SELECT 1 FROM tratos t WHERE t.vehiculo_id = v.id AND NOT t.prueba AND t.estado <> 'cancelado' AND (t.estado <> 'entregado' OR t.movido_en > v.llego_en)) AND NOT moto AND llego_en > now() - interval '30 days'
             AND (tarjeta IS NOT NULL OR cardinality(fotos) > 0)
             AND (SELECT count(*) FROM vehiculos w WHERE w.empresa_id = $1 AND w.llego_en BETWEEN v.llego_en - interval '1 minute' AND v.llego_en + interval '1 minute') <= 5)
         SELECT c.id, (array_agg(n.id ORDER BY n.llego_en DESC))[1:8]
         FROM conversaciones c
         CROSS JOIN LATERAL (SELECT max(m.enviado_en) FILTER (WHERE NOT m.propio) AS suyo, min(m.enviado_en) AS primero,
              max(m.enviado_en) FILTER (WHERE m.propio AND m.tipo = 'documento' AND coalesce(m.texto, a.nombre, '') !~* '^ficha') AS pdf
            FROM mensajes m LEFT JOIN archivos a ON a.mensaje_id = m.id WHERE m.conversacion_id = c.id AND m.tipo <> 'aviso') h
         CROSS JOIN LATERAL (SELECT greatest(h.primero, h.pdf,
              (SELECT max(hecho_en) FROM campana_destinos d WHERE d.conversacion_id = c.id AND d.estado = 'enviado' AND cardinality(d.vehiculos) > 3),
              (SELECT max(creada_en) FROM decisiones d WHERE d.conversacion_id = c.id AND d.resultado = 'enviada' AND d.adjunto = 'Todas las fotos con precio'),
              (SELECT max(creado_en) FROM toques q WHERE q.conversacion_id = c.id AND q.clase = 'novedades' AND q.enviado)) AS en) visto
         JOIN nuevos n ON n.llego_en > visto.en
         WHERE c.empresa_id = $1 AND c.tipo = 'individual' AND NOT c.de_prueba AND h.suyo IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM tratos t WHERE t.conversacion_id = c.id AND t.estado NOT IN ('entregado', 'cancelado'))
           AND c.ultimo_mensaje_en < now() - interval '20 hours'
           AND NOT EXISTS (SELECT 1 FROM toques q WHERE q.conversacion_id = c.id AND (q.vehiculo_id = n.id OR (q.enviado AND q.creado_en > now() - interval '3 days')))
           AND (SELECT count(*) FROM toques q WHERE q.conversacion_id = c.id AND q.clase = 'novedades' AND q.enviado AND q.creado_en > h.suyo) < 2
           AND (SELECT count(*) FROM toques q WHERE q.empresa_id = $1 AND q.clase = 'novedades' AND q.enviado AND q.creado_en > now() - interval '1 day') < 20
         GROUP BY c.id HAVING count(*) >= 2",
    )
    .bind(empresa)
    .fetch_all(base)
    .await
}

/// De cada clase de toque, cuántos salieron y a cuántos contestaron dentro de un día. Solo los que ya tuvieron su día.
pub async fn resultados(base: &PgPool, empresa: i64, dias: i32) -> sqlx::Result<Vec<(String, i64, i64)>> {
    sqlx::query_as(
        "SELECT q.clase, count(*), count(*) FILTER (WHERE EXISTS (SELECT 1 FROM mensajes m WHERE m.conversacion_id = q.conversacion_id AND NOT m.propio
                AND m.tipo <> 'aviso' AND m.recibido_en > q.creado_en AND m.recibido_en < q.creado_en + interval '1 day'))
         FROM toques q WHERE q.empresa_id = $1 AND q.enviado AND q.creado_en BETWEEN now() - make_interval(days => $2) AND now() - interval '1 day'
         GROUP BY 1 ORDER BY 2 DESC",
    )
    .bind(empresa)
    .bind(dias)
    .fetch_all(base)
    .await
}
