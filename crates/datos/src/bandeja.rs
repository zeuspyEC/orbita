//! Lo que ve cada persona en la bandeja. Solo lectura.
//!
//! El dueño ve todo. Un vendedor ve lo suyo y lo que nadie ha tomado (provisional: decisión N5).

use sqlx::{AssertSqlSafe, FromRow, PgPool};

use crate::sesiones::Persona;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vista {
    /// Nadie los atiende y les toca respuesta.
    Esperando,
    /// Nadie los atiende, pero la última palabra fue nuestra.
    Contestadas,
    Atendiendo,
    Resueltas,
    Grupos,
    /// Alguien anotó volver a escribirles hoy, o antes y no se hizo.
    Seguir,
    /// Clientes con los que ya no se quiere tratar.
    Ignoradas,
    /// Se les notan ganas de comprar, los atienda quien los atienda.
    Listos,
}

impl Vista {
    pub fn leer(t: &str) -> Option<Self> {
        Some(match t {
            "esperando" => Self::Esperando,
            "contestadas" => Self::Contestadas,
            "atendiendo" => Self::Atendiendo,
            "resueltas" => Self::Resueltas,
            "grupos" => Self::Grupos,
            "seguir" => Self::Seguir,
            "ignoradas" => Self::Ignoradas,
            "listos" => Self::Listos,
            _ => return None,
        })
    }

    fn filtro(self) -> (&'static str, Option<&'static str>) {
        match self {
            Self::Esperando | Self::Contestadas => ("individual", Some("esperando")),
            Self::Atendiendo => ("individual", Some("atendiendo")),
            Self::Resueltas => ("individual", Some("resuelta")),
            Self::Grupos => ("grupo", None),
            Self::Seguir | Self::Ignoradas | Self::Listos => ("individual", None),
        }
    }
}

/// Lo último que cuenta en la conversación `c` es nuestro y no falló. Un aviso del sistema no es una respuesta.
/// Mientras pida una persona, sigue sin contestar aunque Órbita le haya dicho algo.
const CONTESTADA: &str = "(c.ayuda IS NULL OR EXISTS (SELECT 1 FROM mensajes h WHERE h.conversacion_id = c.id AND h.propio
      AND NOT h.automatico AND h.tipo <> 'aviso' AND h.recibido_en > c.ayuda_en)) AND coalesce((SELECT u.propio AND u.estado_entrega IS DISTINCT FROM 'fallido' FROM mensajes u
    WHERE u.conversacion_id = c.id AND u.eliminado_en IS NULL AND u.tipo <> 'aviso'
    ORDER BY u.enviado_en DESC NULLS LAST, u.id DESC LIMIT 1), false)";
/// Se le notan ganas de comprar (`interes::LISTO`) y nadie dio la conversación por terminada.
const LISTO: &str = "coalesce(c.interes >= 65 AND c.estado <> 'resuelta', false)";
/// Nadie del negocio le ha escrito desde que Órbita pidió ayuda con esa conversación.
pub(crate) const NECESITA: &str = "(c.ayuda IS NOT NULL AND NOT EXISTS (SELECT 1 FROM mensajes h WHERE h.conversacion_id = c.id AND h.propio
    AND NOT h.automatico AND h.tipo <> 'aviso' AND h.recibido_en > c.ayuda_en))";

/// Qué conversaciones se piden.
#[derive(Debug, Clone, Copy)]
pub enum Filtro<'a> {
    Vista(Vista),
    /// Por nombre, teléfono, etiqueta o lo que busca, en todas las vistas. Sin distinguir tildes ni mayúsculas.
    Buscar(&'a str),
    Una(i64),
}

/// Último elemento de la página anterior. Las fechas van en microsegundos desde 1970.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub fecha: Option<i64>,
    pub id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Conversacion {
    pub id: i64,
    pub canal: String,
    pub tipo: String,
    pub estado: String,
    pub nombre: Option<String>,
    /// Solo dígitos, con el código del país.
    pub telefono: Option<String>,
    pub responsable: Option<String>,
    /// La atiende quien pregunta.
    pub mia: bool,
    pub fecha: Option<i64>,
    pub ultimo_texto: Option<String>,
    pub ultimo_tipo: Option<String>,
    pub ultimo_propio: Option<bool>,
    pub ultimo_fallido: Option<bool>,
    pub conexion: i64,
    /// Una persona permitió responder por ese número.
    pub envia: bool,
    /// Órbita le responde sola a este cliente.
    pub automatico: bool,
    /// Lo eligió una persona para este cliente. Nulo: como diga el ajuste general.
    pub automatico_propio: Option<bool>,
    /// El chat donde el dueño prueba.
    pub de_prueba: bool,
    /// En qué punto va: su etiqueta en WhatsApp.
    pub marca: Option<String>,
    /// Su grupo de clientes, con el nombre y el modo que tiene.
    pub lista: Option<i64>,
    pub lista_nombre: Option<String>,
    pub lista_modo: Option<String>,
    /// 1 alta, 2 media, 3 baja.
    pub prioridad: Option<i16>,
    /// Órbita la dejó en manos de una persona.
    pub entregada: bool,
    /// Por qué necesita a una persona.
    pub ayuda: Option<String>,
    /// Por qué ya no se trata con él.
    pub ignorado: Option<String>,
    pub etapa: Option<String>,
    /// Qué día hay que volver a escribirle: AAAA-MM-DD.
    pub seguir_el: Option<String>,
    pub seguir_motivo: Option<String>,
    /// Qué tantas ganas de comprar se le notan (0 a 100) y por qué. `None`: todavía no se midió.
    pub interes: Option<i32>,
    pub interes_por: Vec<String>,
    /// El vehículo del que se viene hablando, si no hay duda de cuál es.
    pub quiere: Option<String>,
    /// En pausa por el último precio: cuándo contesta Órbita si nadie lo hace, en milisegundos desde 1970.
    pub pausa_hasta: Option<i64>,
    /// La visita que tiene por delante, en milisegundos desde 1970.
    pub cita: Option<i64>,
    pub cita_id: Option<i64>,
    pub cita_estado: Option<String>,
    pub cita_sin_hora: Option<bool>,
    pub cita_otros: Option<Vec<i64>>,
}

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Mensaje {
    pub id: i64,
    pub autor: String,
    /// En un grupo, el nombre de quien escribe: el que tiene como contacto o, si no, el de su perfil.
    pub autor_nombre: Option<String>,
    pub propio: bool,
    pub tipo: String,
    pub texto: Option<String>,
    pub fecha: Option<i64>,
    pub origen: String,
    pub estado_entrega: Option<String>,
    pub motivo_fallo: Option<String>,
    /// Lo mandó una regla.
    pub automatico: bool,
    pub eliminado: bool,
    /// Su estado. Vacío si el mensaje no lleva archivo.
    pub archivo: Option<String>,
    pub archivo_nombre: Option<String>,
    pub archivo_bytes: Option<i64>,
    pub archivo_motivo: Option<String>,
    pub archivo_pedido: bool,
    /// Lo que se dice en la nota de voz, y con qué certeza, de 0 a 100.
    pub oido: Option<String>,
    pub certeza: Option<i16>,
    pub oido_falla: Option<String>,
    /// Se está escuchando.
    pub oyendo: bool,
    pub ancho: Option<i32>,
    pub alto: Option<i32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, FromRow)]
pub struct Contadores {
    pub esperando: i64,
    pub contestadas: i64,
    pub atendiendo: i64,
    pub resueltas: i64,
    pub grupos: i64,
    pub seguir: i64,
    pub ignoradas: i64,
    pub listos: i64,
    pub ayuda: i64,
}

/// Qué día es para quien mira, según sus minutos de diferencia con la hora universal. La base no lo sabe: en Ecuador,
/// desde las 7 de la tarde, para ella ya es mañana.
fn hoy(desfase: i32) -> String {
    format!("(now() AT TIME ZONE 'UTC' + interval '{} minutes')::date", desfase.clamp(-840, 840))
}

pub async fn contadores(base: &PgPool, p: &Persona, desfase: i32) -> sqlx::Result<Contadores> {
    let hoy = hoy(desfase);
    sqlx::query_as(AssertSqlSafe(format!(
        "SELECT count(*) FILTER (WHERE tipo = 'individual' AND estado = 'esperando' AND NOT contestada) AS esperando,
                count(*) FILTER (WHERE tipo = 'individual' AND estado = 'esperando' AND contestada) AS contestadas,
                count(*) FILTER (WHERE tipo = 'individual' AND estado = 'atendiendo') AS atendiendo,
                count(*) FILTER (WHERE tipo = 'individual' AND estado = 'resuelta') AS resueltas,
                count(*) FILTER (WHERE tipo = 'grupo') AS grupos,
                count(*) FILTER (WHERE tipo = 'individual' AND contacto_id IN
                  (SELECT id FROM contactos WHERE empresa_id = $1 AND seguir_el <= {hoy})) AS seguir,
                count(*) FILTER (WHERE tipo = 'ignorado') AS ignoradas, count(*) FILTER (WHERE necesita AND tipo = 'individual') AS ayuda,
                count(*) FILTER (WHERE listo AND tipo = 'individual') AS listos
         FROM (SELECT CASE WHEN EXISTS (SELECT 1 FROM contactos k WHERE k.id = c.contacto_id AND k.ignorado IS NOT NULL) THEN 'ignorado' ELSE c.tipo END AS tipo,
                      c.estado, c.contacto_id, {LISTO} AND NOT EXISTS (SELECT 1 FROM contactos k WHERE k.id = c.contacto_id AND k.etapa IN ('vendido', 'descartado')) AS listo,
                      CASE WHEN c.tipo = 'individual' AND c.estado = 'esperando' THEN {CONTESTADA} END AS contestada,
                      {NECESITA} AS necesita
               FROM conversaciones c
               WHERE c.empresa_id = $1 AND ($2 = 'dueno' OR c.responsable_id IS NULL OR c.responsable_id = $3)) v"
    )))
    .bind(p.empresa)
    .bind(p.rol.texto())
    .bind(p.usuario)
    .fetch_one(base)
    .await
}

pub async fn conversaciones(
    base: &PgPool,
    p: &Persona,
    desfase: i32,
    filtro: Filtro<'_>,
    despues_de: Option<Cursor>,
    cantidad: i64,
) -> sqlx::Result<Vec<Conversacion>> {
    let (condicion, a, b) = match filtro {
        Filtro::Vista(v) => {
            let (tipo, estado) = v.filtro();
            let condicion = match v {
                Vista::Seguir => format!("c.tipo = $4 AND $5::text IS NULL AND k.seguir_el <= {}", hoy(desfase)),
                Vista::Esperando => format!("c.tipo = $4 AND c.estado = $5 AND NOT ({CONTESTADA})"),
                Vista::Contestadas => format!("c.tipo = $4 AND c.estado = $5 AND {CONTESTADA}"),
                Vista::Ignoradas => "c.tipo = $4 AND $5::text IS NULL AND k.ignorado IS NOT NULL".to_owned(),
                Vista::Listos => format!("c.tipo = $4 AND $5::text IS NULL AND {LISTO} AND (k.etapa IS NULL OR k.etapa NOT IN ('vendido', 'descartado'))"),
                _ => "c.tipo = $4 AND ($5::text IS NULL OR c.estado = $5)".to_owned(),
            };
            let condicion = if v == Vista::Ignoradas { condicion } else { format!("{condicion} AND k.ignorado IS NULL") };
            (condicion, tipo.to_owned(), estado.map(str::to_owned))
        }
        Filtro::Buscar(t) => {
            let digitos: String = t.chars().filter(char::is_ascii_digit).collect();
            // «translate» incluye las mayúsculas con tilde: lower() no las cambia si la base usa la regla «C».
            let condicion = "(strpos(translate(lower(concat_ws(' ', k.nombre, c.nombre, k.busca, array_to_string(k.etiquetas, ' '))), 'áéíóúüñÁÉÍÓÚÜÑ', 'aeiouunaeiouun'),
                                     translate(lower($4), 'áéíóúüñÁÉÍÓÚÜÑ', 'aeiouunaeiouun')) > 0
                 OR EXISTS (SELECT 1 FROM identidades i WHERE i.empresa_id = c.empresa_id AND i.contacto_id = c.contacto_id
                            AND i.tipo = 'telefono' AND strpos(i.valor, $5) > 0))";
            (condicion.to_owned(), t.to_owned(), (digitos.len() >= 3).then_some(digitos))
        }
        Filtro::Una(id) => ("c.id = $4::text::bigint AND $5::text IS NULL".to_owned(), id.to_string(), None),
    };
    let consulta = format!(
        "SELECT c.id, x.canal, c.tipo, c.estado, coalesce(k.nombre, c.nombre) AS nombre, u.nombre AS responsable,
                coalesce(c.responsable_id = $3, false) AS mia,
                (SELECT min(i.valor) FROM identidades i WHERE i.empresa_id = c.empresa_id
                 AND i.contacto_id = c.contacto_id AND i.tipo = 'telefono') AS telefono,
                (extract(epoch FROM c.ultimo_mensaje_en) * 1000000)::bigint AS fecha,
                left(coalesce(m.texto, 'Audio: ' || nullif(m.oido, '')), 200) AS ultimo_texto, m.tipo AS ultimo_tipo, m.propio AS ultimo_propio,
                m.estado_entrega = 'fallido' AS ultimo_fallido, x.id AS conexion, x.envia,
                coalesce(modo_chat(c.automatico, c.lista_id, (SELECT f.modo FROM flujos f WHERE f.empresa_id = c.empresa_id)) = 'respondiendo', false) AS automatico,
                c.automatico AS automatico_propio, c.de_prueba, c.marca, c.entregada, c.lista_id AS lista, l.nombre AS lista_nombre, l.modo AS lista_modo, c.prioridad,
                CASE WHEN {NECESITA} THEN c.ayuda END AS ayuda, k.ignorado, c.interes, c.interes_por, c.quiere,
                (extract(epoch FROM c.pausa_precio_en + make_interval(mins => coalesce((SELECT f.espera_precio FROM flujos f WHERE f.empresa_id = c.empresa_id), 10))) * 1000)::bigint AS pausa_hasta,
                (extract(epoch FROM z.para) * 1000)::bigint AS cita, z.id AS cita_id, z.estado AS cita_estado, z.sin_hora AS cita_sin_hora,
                ARRAY(SELECT (extract(epoch FROM o) * 1000)::bigint FROM unnest(z.otros) o ORDER BY o) AS cita_otros,
                k.etapa, k.seguir_el::text AS seguir_el, k.seguir_motivo
         FROM conversaciones c
         JOIN conexiones x ON x.empresa_id = c.empresa_id AND x.id = c.conexion_id
         LEFT JOIN contactos k ON k.empresa_id = c.empresa_id AND k.id = c.contacto_id
         LEFT JOIN usuarios u ON u.empresa_id = c.empresa_id AND u.id = c.responsable_id
         LEFT JOIN listas l ON l.id = c.lista_id
         LEFT JOIN citas z ON z.conversacion_id = c.id AND z.estado IN ('por_confirmar', 'confirmada')
         LEFT JOIN LATERAL (SELECT n.texto, n.tipo, n.propio, n.estado_entrega, a.oido FROM mensajes n LEFT JOIN archivos a ON a.mensaje_id = n.id
                            WHERE n.conversacion_id = c.id AND n.eliminado_en IS NULL
                            ORDER BY n.enviado_en DESC NULLS LAST, n.id DESC LIMIT 1) m ON true
         WHERE c.empresa_id = $1 AND ($2 = 'dueno' OR c.responsable_id IS NULL OR c.responsable_id = $3)
           AND {condicion}
           AND ($7::bigint IS NULL
                OR ($6::bigint IS NULL AND c.ultimo_mensaje_en IS NULL AND c.id < $7)
                OR ($6 IS NOT NULL AND (c.ultimo_mensaje_en IS NULL
                    OR (c.ultimo_mensaje_en, c.id) < (timestamptz 'epoch' + $6 * interval '1 microsecond', $7))))
         ORDER BY c.ultimo_mensaje_en DESC NULLS LAST, c.id DESC LIMIT $8"
    );
    // Solo se arma con los textos fijos de arriba; lo que escribe la persona va siempre como parámetro.
    sqlx::query_as(AssertSqlSafe(consulta))
    .bind(p.empresa)
    .bind(p.rol.texto())
    .bind(p.usuario)
    .bind(a)
    .bind(b)
    .bind(despues_de.and_then(|c| c.fecha))
    .bind(despues_de.map(|c| c.id))
    .bind(cantidad)
    .fetch_all(base)
    .await
}

/// `false` tanto si no existe como si es de otra empresa o de otro vendedor: no se distingue.
pub async fn puede_ver(base: &PgPool, p: &Persona, conversacion: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM conversaciones WHERE empresa_id = $1 AND id = $4
                        AND ($2 = 'dueno' OR responsable_id IS NULL OR responsable_id = $3))",
    )
    .bind(p.empresa)
    .bind(p.rol.texto())
    .bind(p.usuario)
    .bind(conversacion)
    .fetch_one(base)
    .await
}

/// Del más nuevo al más antiguo. `None` si no puede ver esa conversación.
pub async fn mensajes(
    base: &PgPool,
    p: &Persona,
    conversacion: i64,
    antes_de: Option<Cursor>,
    cantidad: i64,
) -> sqlx::Result<Option<Vec<Mensaje>>> {
    if !puede_ver(base, p, conversacion).await? {
        return Ok(None);
    }
    // El texto de un mensaje eliminado no sale de la base.
    sqlx::query_as(
        "SELECT m.id, autor_externo AS autor, propio, tipo, CASE WHEN eliminado_en IS NULL THEN texto END AS texto,
                (extract(epoch FROM enviado_en) * 1000000)::bigint AS fecha, origen, estado_entrega, motivo_fallo, automatico,
                eliminado_en IS NOT NULL AS eliminado, a.estado AS archivo, a.nombre AS archivo_nombre, a.bytes AS archivo_bytes,
                a.motivo AS archivo_motivo, a.pedido_en IS NOT NULL AS archivo_pedido, a.oido, a.certeza, a.oido_falla,
                coalesce(a.oido_en > now() - interval '8 minutes' AND a.oido IS NULL AND a.oido_falla IS NULL, false) AS oyendo, a.ancho, a.alto,
                CASE WHEN autor_externo <> '' THEN coalesce(
                  (SELECT k.nombre FROM identidades i JOIN contactos k ON k.id = i.contacto_id
                   WHERE i.empresa_id = $1 AND i.ambito = '' AND i.valor = split_part(autor_externo, '@', 1)
                     AND i.tipo = CASE split_part(autor_externo, '@', 2) WHEN 'lid' THEN 'lid' ELSE 'telefono' END
                     AND k.nombre IS NOT NULL LIMIT 1),
                  (SELECT p.nombre FROM perfiles p JOIN conversaciones c ON c.conexion_id = p.conexion_id
                   WHERE c.id = $2 AND p.direccion = autor_externo)) END AS autor_nombre
         FROM mensajes m LEFT JOIN archivos a ON a.mensaje_id = m.id AND m.eliminado_en IS NULL
         WHERE m.empresa_id = $1 AND conversacion_id = $2
           AND ($4::bigint IS NULL
                OR ($3::bigint IS NULL AND enviado_en IS NULL AND m.id < $4)
                OR ($3 IS NOT NULL AND (enviado_en IS NULL
                    OR (enviado_en, m.id) < (timestamptz 'epoch' + $3 * interval '1 microsecond', $4))))
         ORDER BY enviado_en DESC NULLS LAST, m.id DESC LIMIT $5",
    )
    .bind(p.empresa)
    .bind(conversacion)
    .bind(antes_de.and_then(|c| c.fecha))
    .bind(antes_de.map(|c| c.id))
    .bind(cantidad)
    .fetch_all(base)
    .await
    .map(Some)
}
