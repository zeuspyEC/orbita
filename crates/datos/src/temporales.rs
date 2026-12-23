//! Chats con mensajes temporales: cuáles los tienen puestos y cuáles ya se apagaron.

use sqlx::PgPool;

/// Se vio que ese chat los tiene (`segundos` > 0) o que ya no.
pub async fn anotar(base: &PgPool, conversacion: i64, segundos: i32) -> sqlx::Result<()> {
    sqlx::query("UPDATE conversaciones SET temporal_s = $2 WHERE id = $1 AND temporal_s IS DISTINCT FROM $2").bind(conversacion).bind(segundos).execute(base).await.map(|_| ())
}

/// El siguiente por apagar y su dirección. Si el cliente los vuelve a poner, se insiste cada seis horas, no más.
/// Los que lleva solo una persona no se tocan.
pub async fn por_apagar(base: &PgPool, conexion: i64) -> sqlx::Result<Option<(i64, String)>> {
    sqlx::query_as(
        "SELECT c.id, c.id_externo FROM conversaciones c LEFT JOIN contactos k ON k.id = c.contacto_id
         WHERE c.conexion_id = $1 AND c.tipo = 'individual' AND c.temporal_s > 0 AND k.ignorado IS NULL AND c.automatico IS NOT FALSE
           AND coalesce(c.temporal_en, 'epoch') < now() - interval '6 hours' ORDER BY c.ultimo_mensaje_en DESC NULLS LAST LIMIT 1",
    )
    .bind(conexion)
    .fetch_optional(base)
    .await
}

/// Se intentó apagarlos. `bien`: WhatsApp lo aceptó.
pub async fn hecho(base: &PgPool, conversacion: i64, bien: bool) -> sqlx::Result<()> {
    sqlx::query("UPDATE conversaciones SET temporal_en = now(), temporal_s = CASE WHEN $2 THEN 0 ELSE temporal_s END WHERE id = $1").bind(conversacion).bind(bien).execute(base).await.map(|_| ())
}

/// La conversación de ese mensaje, si la abrimos nosotros y todavía no se sabe si tiene temporales: se apagan antes de escribir.
pub async fn antes_de_abrir(base: &PgPool, mensaje: i64) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT c.id FROM mensajes m JOIN conversaciones c ON c.id = m.conversacion_id
         WHERE m.id = $1 AND c.tipo = 'individual' AND c.temporal_s IS NULL
           AND NOT EXISTS (SELECT 1 FROM mensajes q WHERE q.conversacion_id = c.id AND NOT q.propio AND q.tipo <> 'aviso')",
    )
    .bind(mensaje)
    .fetch_optional(base)
    .await
}

/// Lo que dice el historial que entregó el teléfono al vincular: (dirección, segundos). Solo llena lo que no se sabía.
pub async fn del_historial(base: &PgPool, conexion: i64, chats: &[(String, i32)]) -> sqlx::Result<u64> {
    let (dir, seg): (Vec<&str>, Vec<i32>) = chats.iter().map(|c| (c.0.as_str(), c.1)).unzip();
    sqlx::query(
        "UPDATE conversaciones c SET temporal_s = l.s FROM unnest($2::text[], $3::int[]) AS l (d, s)
         WHERE c.conexion_id = $1 AND c.temporal_s IS NULL AND (c.id_externo = l.d OR EXISTS (
           SELECT 1 FROM identidades i WHERE i.empresa_id = c.empresa_id AND i.contacto_id = c.contacto_id AND i.canal = 'whatsapp' AND i.valor = split_part(l.d, '@', 1)
             AND i.tipo = CASE WHEN l.d LIKE '%@lid' THEN 'lid' ELSE 'telefono' END))",
    )
    .bind(conexion)
    .bind(dir)
    .bind(seg)
    .execute(base)
    .await
    .map(|r| r.rows_affected())
}

/// Todavía no se ha mirado el historial de ese número.
pub async fn sin_mirar(base: &PgPool, conexion: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT NOT EXISTS (SELECT 1 FROM conversaciones WHERE conexion_id = $1 AND temporal_s IS NOT NULL)").bind(conexion).fetch_one(base).await
}
