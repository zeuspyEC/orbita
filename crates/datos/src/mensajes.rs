//! Guardar mensajes sin duplicar (W-05, D-03). Repetir un lote no cambia nada.

use sqlx::{PgPool, Row};

/// Canal de PostgreSQL con los cambios: «empresa:conversación», sin contenido. Termina en
/// «:estado» si además cambió su estado o responsable.
pub const CANAL_AVISOS: &str = "orbita_cambios";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origen {
    EnVivo,
    Historial,
    PorPedido,
    Importado,
    Migrado,
}

impl Origen {
    fn texto(self) -> &'static str {
        match self {
            Self::EnVivo => "en_vivo",
            Self::Historial => "historial",
            Self::PorPedido => "por_pedido",
            Self::Importado => "importado",
            Self::Migrado => "migrado",
        }
    }
}

/// Llegó, pero no se pudo leer. Ocupa su lugar en la conversación y, si el contenido llega después, se cambia por él.
pub const SIN_DESCIFRAR: &str = "sin_descifrar";
/// Foto o video de una sola vez: WhatsApp solo lo entrega al teléfono.
pub const UNA_VEZ: &str = "una_vez";

/// Lo que queda en la conversación cuando un cliente llama y nadie alcanza a contestar.
pub const LLAMADA_PERDIDA: &str = "Llamada perdida";

/// Cómo se reconoce un mensaje que vuelve a llegar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Identidad {
    /// Identificador del canal.
    Externa(String),
    /// Huella del contenido, para fuentes sin identificador (un chat exportado).
    Huella(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nuevo {
    pub identidad: Identidad,
    /// En un grupo, quién lo escribió. Vacío en un chat individual.
    pub autor: String,
    pub propio: bool,
    pub tipo: String,
    pub texto: Option<String>,
    /// Segundos desde 1970. `None` si el canal no lo informó.
    pub enviado_en: Option<i64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Guardados {
    pub nuevos: u64,
    pub repetidos: u64,
}

/// Una persona del negocio reaccionó a ese mensaje; vacío, quitó la reacción.
pub async fn reaccion(base: &PgPool, conversacion: i64, id: &str, emoji: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE mensajes SET reaccion = nullif($3, '') WHERE conversacion_id = $1 AND id_externo = $2 AND NOT propio")
        .bind(conversacion)
        .bind(id)
        .bind(emoji)
        .execute(base)
        .await
        .map(|_| ())
}

/// Anota a qué mensaje contesta este.
pub async fn cita(base: &PgPool, conversacion: i64, id: &str, citado: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE mensajes SET cita_a = $3 WHERE conversacion_id = $1 AND id_externo = $2 AND cita_a IS NULL")
        .bind(conversacion)
        .bind(id)
        .bind(citado)
        .execute(base)
        .await
        .map(|_| ())
}

/// Devuelve la conversación de ese chat y la crea si no existe. No le asigna contacto.
pub async fn conversacion(
    base: &PgPool,
    empresa: i64,
    conexion: i64,
    id_externo: &str,
    grupo: bool,
) -> sqlx::Result<i64> {
    sqlx::query(
        "INSERT INTO conversaciones (empresa_id, conexion_id, id_externo, tipo) VALUES ($1, $2, $3, $4)
         ON CONFLICT (conexion_id, id_externo) DO NOTHING",
    )
    .bind(empresa)
    .bind(conexion)
    .bind(id_externo)
    .bind(if grupo { "grupo" } else { "individual" })
    .execute(base)
    .await?;
    // Con la empresa en el filtro: la conexión de otra empresa da «no encontrada».
    sqlx::query_scalar("SELECT id FROM conversaciones WHERE empresa_id = $1 AND conexion_id = $2 AND id_externo = $3")
        .bind(empresa)
        .bind(conexion)
        .bind(id_externo)
        .fetch_one(base)
        .await
}

/// Guarda un lote entero o nada.
pub async fn guardar(
    base: &PgPool,
    empresa: i64,
    conversacion: i64,
    origen: Origen,
    lote: &[Nuevo],
) -> sqlx::Result<Guardados> {
    let mut t = base.begin().await?;
    // Un lote a la vez por conversación: dos lotes que se solapan no se bloquean entre sí.
    sqlx::query("SELECT id FROM conversaciones WHERE empresa_id = $1 AND id = $2 FOR UPDATE")
        .bind(empresa)
        .bind(conversacion)
        .fetch_one(&mut *t)
        .await?;

    let (mut ids, mut huellas) = (vec![], vec![]);
    for m in lote {
        let (id, huella) = match &m.identidad {
            Identidad::Externa(id) => (Some(id.clone()), None),
            Identidad::Huella(h) => (None, Some(h.clone())),
        };
        ids.push(id);
        huellas.push(huella);
    }
    let autores: Vec<&str> = lote.iter().map(|m| m.autor.as_str()).collect();
    let propios: Vec<bool> = lote.iter().map(|m| m.propio).collect();
    let tipos: Vec<&str> = lote.iter().map(|m| m.tipo.as_str()).collect();
    // PostgreSQL no admite el carácter nulo: uno solo haría fallar el lote entero.
    let textos: Vec<Option<String>> = lote.iter().map(|m| m.texto.as_ref().map(|t| t.replace('\0', ""))).collect();
    let fechas: Vec<Option<i64>> = lote.iter().map(|m| m.enviado_en).collect();

    // El contenido de uno que no se había podido leer.
    sqlx::query(
        "DELETE FROM mensajes m USING unnest($2::text[], $3::text[], $4::bool[], $5::text[]) AS l (id, autor, propio, tipo)
         WHERE m.conversacion_id = $1 AND m.id_externo = l.id AND m.autor_externo = l.autor AND m.propio = l.propio
           AND m.tipo = ANY ($6) AND l.tipo <> ALL ($6)",
    )
    .bind(conversacion)
    .bind(&ids)
    .bind(&autores)
    .bind(&propios)
    .bind(&tipos)
    .bind([SIN_DESCIFRAR, UNA_VEZ].as_slice())
    .execute(&mut *t)
    .await?;

    // WhatsApp da la hora en segundos enteros, y el reloj de esta PC puede ir algo adelantado: lo que un cliente contesta
    // enseguida quedaría antes que lo que contesta, y parecería ya atendido.
    let fila = sqlx::query(
        "WITH nuevos AS (
           INSERT INTO mensajes (empresa_id, conversacion_id, origen, id_externo, huella, autor_externo, propio,
                                 tipo, texto, enviado_en)
           SELECT $1, $2, $3, l.id, l.huella, l.autor, l.propio, l.tipo, l.texto,
                  CASE WHEN l.propio OR $3 <> 'en_vivo' THEN to_timestamp(l.fecha) ELSE
                    greatest(to_timestamp(l.fecha), (SELECT max(m.enviado_en) + interval '1 microsecond' FROM mensajes m
                      WHERE m.conversacion_id = $2 AND m.propio AND m.estado_entrega IS NOT NULL
                        AND m.enviado_en BETWEEN to_timestamp(l.fecha) AND to_timestamp(l.fecha) + interval '2 minutes')) END
           FROM unnest($4::text[], $5::bytea[], $6::text[], $7::bool[], $8::text[], $9::text[], $10::bigint[])
                WITH ORDINALITY AS l (id, huella, autor, propio, tipo, texto, fecha, orden)
           ORDER BY l.orden
           ON CONFLICT DO NOTHING
           RETURNING enviado_en, propio, tipo)
         SELECT count(*) AS nuevos, count(*) FILTER (WHERE NOT propio AND tipo <> 'aviso') AS del_cliente,
                extract(epoch FROM max(enviado_en))::bigint AS ultima FROM nuevos",
    )
    .bind(empresa)
    .bind(conversacion)
    .bind(origen.texto())
    .bind(ids)
    .bind(huellas)
    .bind(autores)
    .bind(propios)
    .bind(tipos)
    .bind(textos)
    .bind(fechas)
    .fetch_one(&mut *t)
    .await?;
    let nuevos = fila.try_get::<i64, _>("nuevos")? as u64;

    // Un historial antiguo no puede hacer retroceder la bandeja.
    sqlx::query(
        // La hora de WhatsApp viene en segundos y puede llegar atrasada: comparada con la de la medida, lo nuevo parecía ya medido (26-dic).
        "UPDATE conversaciones SET ultimo_mensaje_en = greatest(ultimo_mensaje_en, to_timestamp($3::bigint)),
                interes_en = CASE WHEN $4 THEN NULL ELSE interes_en END
         WHERE empresa_id = $1 AND id = $2 AND $3 IS NOT NULL",
    )
    .bind(empresa)
    .bind(conversacion)
    .bind(fila.try_get::<Option<i64>, _>("ultima")?)
    .bind(nuevos > 0 && origen == Origen::EnVivo)
    .execute(&mut *t)
    .await?;
    // Solo lo que llega ahora: cargar un historial no reabre nada.
    if origen == Origen::EnVivo && fila.try_get::<i64, _>("del_cliente")? > 0 {
        crate::atencion::volvio_a_escribir(&mut t, empresa, conversacion).await?;
    }
    // Sale al confirmar la transacción: nadie recibe el aviso de algo que no quedó guardado.
    if nuevos > 0 {
        sqlx::query("SELECT pg_notify($1, $2)")
            .bind(CANAL_AVISOS)
            .bind(format!("{empresa}:{conversacion}"))
            .execute(&mut *t)
            .await?;
    }
    t.commit().await?;
    Ok(Guardados { nuevos, repetidos: lote.len() as u64 - nuevos })
}

/// Cuántas veces está ya cada texto, por minuto, entre lo recibido con identificador del canal.
/// Sirve para no repetir al importar un chat exportado, que no trae identificadores ni segundos.
pub async fn textos_por_minuto(
    base: &PgPool,
    empresa: i64,
    conversacion: i64,
    desde: i64,
    hasta: i64,
) -> sqlx::Result<Vec<(i64, bool, String, i64)>> {
    sqlx::query_as(
        "SELECT floor(extract(epoch FROM enviado_en) / 60)::bigint, propio, texto, count(*)
         FROM mensajes
         WHERE empresa_id = $1 AND conversacion_id = $2 AND id_externo IS NOT NULL AND texto IS NOT NULL
           AND enviado_en >= to_timestamp($3) AND enviado_en < to_timestamp($4)
         GROUP BY 1, 2, 3",
    )
    .bind(empresa)
    .bind(conversacion)
    .bind(desde)
    .bind(hasta)
    .fetch_all(base)
    .await
}

pub async fn existe(base: &PgPool, conversacion: i64, id: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mensajes WHERE conversacion_id = $1 AND id_externo = $2)")
        .bind(conversacion)
        .bind(id)
        .fetch_one(base)
        .await
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Correccion {
    Editar(String),
    /// El texto sigue en la base, pero deja de mostrarse.
    Eliminar,
}

/// A qué mensaje se refiere un cambio. `autor` en `None`: no se comprueba (lo borró un administrador).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Referencia {
    pub id: String,
    pub propio: bool,
    pub autor: Option<String>,
}

/// Aplica una edición o eliminación del propio autor. `false` si ese mensaje no está o ya estaba así.
pub async fn corregir(
    base: &PgPool,
    empresa: i64,
    conversacion: i64,
    r: &Referencia,
    que: &Correccion,
) -> sqlx::Result<bool> {
    let texto = match que {
        Correccion::Editar(t) => Some(t.replace('\0', "")),
        Correccion::Eliminar => None,
    };
    let n: i64 = sqlx::query_scalar(
        "WITH m AS (
           UPDATE mensajes SET texto = coalesce($6, texto),
                               editado_en = CASE WHEN $6 IS NULL THEN editado_en ELSE now() END,
                               eliminado_en = CASE WHEN $6 IS NULL THEN now() END
           WHERE empresa_id = $1 AND conversacion_id = $2 AND id_externo = $3 AND eliminado_en IS NULL
             AND ($5::text IS NULL OR (propio = $4 AND autor_externo = $5))
             AND ($6::text IS NULL OR texto IS DISTINCT FROM $6)
           RETURNING 1),
         aviso AS (SELECT pg_notify($7, $1 || ':' || $2) WHERE EXISTS (SELECT 1 FROM m))
         SELECT count(*) + 0 * (SELECT count(*) FROM aviso) FROM m",
    )
    .bind(empresa)
    .bind(conversacion)
    .bind(&r.id)
    .bind(r.propio)
    .bind(&r.autor)
    .bind(texto)
    .bind(CANAL_AVISOS)
    .fetch_one(base)
    .await?;
    Ok(n > 0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entrega {
    Enviado,
    Entregado,
    Leido,
}

/// Solo avanza: un «entregado» que llega tarde no borra un «leído».
pub async fn anotar_entrega(
    base: &PgPool,
    empresa: i64,
    conversacion: i64,
    ids: &[String],
    entrega: Entrega,
) -> sqlx::Result<u64> {
    let texto = match entrega {
        Entrega::Enviado => "enviado",
        Entrega::Entregado => "entregado",
        Entrega::Leido => "leido",
    };
    let n: i64 = sqlx::query_scalar(
        "WITH m AS (
           UPDATE mensajes SET estado_entrega = $4
           WHERE empresa_id = $1 AND conversacion_id = $2 AND id_externo = ANY ($3) AND propio
             AND coalesce(array_position(ARRAY['fallido', 'pendiente', 'enviado', 'entregado', 'leido'], estado_entrega), 0)
                 < array_position(ARRAY['fallido', 'pendiente', 'enviado', 'entregado', 'leido'], $4)
           RETURNING 1),
         aviso AS (SELECT pg_notify($5, $1 || ':' || $2) WHERE EXISTS (SELECT 1 FROM m))
         SELECT count(*) + 0 * (SELECT count(*) FROM aviso) FROM m",
    )
    .bind(empresa)
    .bind(conversacion)
    .bind(ids)
    .bind(texto)
    .bind(CANAL_AVISOS)
    .fetch_one(base)
    .await?;
    Ok(n as u64)
}
