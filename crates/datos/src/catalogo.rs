//! Los vehículos del negocio. Los que vienen de otro catálogo se corrigen allá; aquí solo se leen.

use sqlx::{FromRow, PgConnection, PgPool};

use crate::sesiones::Persona;

pub const ESTADOS: [&str; 3] = ["disponible", "reservado", "vendido"];
const MAXIMO: i64 = 2000;

#[derive(Debug, Clone, Default, PartialEq, Eq, FromRow)]
pub struct Vehiculo {
    pub id: i64,
    pub externo: Option<String>,
    pub nombre: String,
    pub anio: Option<i32>,
    pub precio: Option<i64>,
    pub kilometraje: Option<String>,
    pub color: Option<String>,
    pub transmision: Option<String>,
    pub combustible: Option<String>,
    pub detalle: Option<String>,
    /// Hasta cuándo está pagada y qué debe. Solo lo dice el catálogo conectado.
    pub matricula: Option<String>,
    pub estado: String,
    pub fotos: Vec<String>,
    /// La foto principal con el precio, como se publica. Solo si su precio es el de ahora.
    pub tarjeta: Option<String>,
    /// Moto (no carro): el catálogo y las sugerencias por presupuesto son de carros salvo que pidan motos.
    pub moto: bool,
    /// Lo dijo el dueño en un chat y el catálogo todavía no lo sabe.
    #[sqlx(default)]
    pub dicho_vendido: bool,
    /// El dueño marcó que de ese sí se puede decir que se vendió. Sin marcar, al cliente se le dice «reservado». `None`: el catálogo no lo trae.
    #[sqlx(default)]
    pub se_dice_vendido: Option<bool>,
    /// Cuándo dejó de estar disponible, en segundos desde 1970.
    #[sqlx(default)]
    pub salio_en: Option<i64>,
    /// Así consta en su catálogo, sin contar los tratos de aquí.
    #[sqlx(default)]
    pub fuera_de_venta: bool,
    /// Lo que el vendedor escribió a mano en la ficha: «motor 1.6 · 5 puertas · 4x4 · SUV». Manda sobre lo que diga el nombre.
    #[sqlx(default)]
    pub rasgos: Option<String>,
    /// Lo que se le notó, como «golpe: rayón en la puerta». `None`: su catálogo no lo dice, que no es lo mismo que no tener nada.
    #[sqlx(default)]
    pub detalles: Option<Vec<String>>,
    /// «patio», «cita» (nunca el mismo día) o «no» (todavía no se puede ver).
    #[sqlx(default)]
    pub visita: Option<String>,
    #[sqlx(default)]
    pub prueba_manejo: Option<bool>,
    #[sqlx(default)]
    pub solo_contado: Option<bool>,
    /// Cuándo se vendió, en segundos desde 1970: lo pone el catálogo.
    #[sqlx(default)]
    pub vendido_en: Option<i64>,
    /// Privado: hasta cuánto acepta bajar el dueño. Nunca se le dice a un cliente, ni que existe, ni sale en una pantalla.
    #[sqlx(default)]
    pub minimo: Option<i64>,
    /// En cuánto se le dejó ya a este cliente. No es del catálogo: se llena al mirar su conversación.
    #[sqlx(default)]
    pub dejado: Option<i64>,
    /// Ese precio lo puso una persona en el chat: Órbita no baja de ahí.
    #[sqlx(default)]
    pub dejado_por_persona: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)] // Se crea uno por petición.
pub enum Guardado {
    Hecho(Vehiculo),
    NoExiste,
    NoValido(&'static str),
}

/// Con un trato abierto está reservado para los demás, aunque el catálogo todavía no lo sepa; si ya se entregó, vendido.
const COLUMNAS: &str = "id, externo, nombre, anio, precio, kilometraje, color, transmision, combustible, detalle, matricula, rasgos, detalles, visita, prueba_manejo, solo_contado, minimo, extract(epoch FROM vendido_en)::bigint AS vendido_en, \
     CASE WHEN estado <> 'disponible' THEN estado WHEN dicho_vendido_en IS NOT NULL THEN 'vendido' \
          ELSE coalesce((SELECT CASE WHEN t.estado = 'entregado' THEN 'vendido' ELSE 'reservado' END FROM tratos t WHERE t.vehiculo_id = vehiculos.id AND NOT t.prueba AND t.estado <> 'cancelado' \
                         AND (t.estado <> 'entregado' OR t.movido_en > vehiculos.llego_en) ORDER BY t.id DESC LIMIT 1), estado) END AS estado, \
     fotos, tarjeta, moto, dicho_vendido_en IS NOT NULL AS dicho_vendido, estado <> 'disponible' AS fuera_de_venta, \
     se_dice_vendido, extract(epoch FROM CASE WHEN estado = 'vendido' AND externo = ANY (coalesce((SELECT k.recien_vendidos FROM catalogos k WHERE k.empresa_id = vehiculos.empresa_id), '{}')) \
               THEN greatest(coalesce(vendido_en, salio_en), now() - interval '47 hours') \
          WHEN estado = 'vendido' THEN coalesce(vendido_en, salio_en) WHEN estado <> 'disponible' THEN salio_en \
          ELSE coalesce(dicho_vendido_en, (SELECT max(t.creado_en) FROM tratos t WHERE t.vehiculo_id = vehiculos.id AND NOT t.prueba AND t.estado NOT IN ('cancelado', 'entregado'))) END)::bigint AS salio_en";

/// El dueño dijo en un chat que se vendió, o que se puede volver a ofrecer. `false`: ya estaba así o no existe.
pub async fn dicho_vendido(base: &PgPool, empresa: i64, id: i64, si: bool) -> sqlx::Result<bool> {
    let n = sqlx::query("UPDATE vehiculos SET dicho_vendido_en = CASE WHEN $3 THEN now() END WHERE empresa_id = $1 AND id = $2 AND (dicho_vendido_en IS NOT NULL) <> $3")
        .bind(empresa)
        .bind(id)
        .bind(si)
        .execute(base)
        .await?;
    Ok(n.rows_affected() > 0)
}

/// Se cayó la venta: vuelve a ofrecerse, como si acabara de llegar, y el casillero de «se vendió» se desmarca. `false`: ya estaba a la venta.
pub async fn volver(base: &PgPool, empresa: i64, id: i64) -> sqlx::Result<bool> {
    let n = sqlx::query(
        "UPDATE vehiculos SET estado = 'disponible', dicho_vendido_en = NULL, se_dice_vendido = false, salio_en = NULL, llego_en = now(), actualizado_en = now()
         WHERE empresa_id = $1 AND id = $2 AND estado <> 'retirado' AND (estado <> 'disponible' OR dicho_vendido_en IS NOT NULL OR se_dice_vendido)",
    )
    .bind(empresa)
    .bind(id)
    .execute(base)
    .await?;
    Ok(n.rows_affected() > 0)
}

/// Ya quedó reservado o vendido en el catálogo de donde viene: se anota sin esperar a volver a leerlo. Si salió por un trato, desde que se
/// abrió: para los demás ya no estaba.
pub async fn salio(base: &PgPool, empresa: i64, id: i64, estado: &str, dice: Option<bool>) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE vehiculos SET estado = $3, se_dice_vendido = $3 = 'vendido' AND coalesce($4, se_dice_vendido), actualizado_en = now(), dicho_vendido_en = NULL,
           salio_en = CASE WHEN estado = 'disponible' THEN coalesce(dicho_vendido_en, (SELECT max(t.creado_en) FROM tratos t WHERE t.vehiculo_id = vehiculos.id AND NOT t.prueba AND t.estado <> 'cancelado'), now()) ELSE salio_en END
         WHERE empresa_id = $1 AND id = $2 AND estado <> 'retirado'",
    )
    .bind(empresa)
    .bind(id)
    .bind(estado)
    .bind(dice)
    .execute(base)
    .await
    .map(|_| ())
}

/// ¿Consta fuera de venta en el catálogo? Se pregunta en el momento: pudo cambiar en esta misma vuelta.
pub async fn fuera_de_venta(base: &PgPool, empresa: i64, id: i64) -> sqlx::Result<bool> {
    let r: Option<bool> = sqlx::query_scalar("SELECT estado <> 'disponible' FROM vehiculos WHERE empresa_id = $1 AND id = $2").bind(empresa).bind(id).fetch_optional(base).await?;
    Ok(r.unwrap_or(false))
}

/// De ese se le puede decir al cliente que se vendió. Lo que traiga el catálogo manda después.
pub async fn se_puede_decir(base: &PgPool, empresa: i64, id: i64, si: bool) -> sqlx::Result<bool> {
    let n = sqlx::query("UPDATE vehiculos SET se_dice_vendido = $3 WHERE empresa_id = $1 AND id = $2 AND se_dice_vendido <> $3 AND (estado = 'vendido' OR dicho_vendido_en IS NOT NULL OR NOT $3)")
        .bind(empresa)
        .bind(id)
        .bind(si)
        .execute(base)
        .await?;
    Ok(n.rows_affected() > 0)
}

/// Todos menos los retirados: primero lo que se puede vender, y lo más nuevo arriba.
pub async fn listar(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Vehiculo>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNAS} FROM vehiculos WHERE empresa_id = $1 AND estado <> 'retirado'
         ORDER BY array_position(ARRAY['disponible', 'reservado', 'vendido'], estado), id DESC"
    )))
    .bind(empresa)
    .fetch_all(base)
    .await
}

fn limpio(t: Option<String>, largo: usize) -> Result<Option<String>, &'static str> {
    let t = t.map(|t| t.replace('\0', "").trim().to_owned()).filter(|t| !t.is_empty());
    if t.as_ref().is_some_and(|t| t.chars().count() > largo) { Err("Uno de los datos es demasiado largo") } else { Ok(t) }
}

/// Lo mismo que exige la base, dicho en palabras. Sirve también para lo que llega de fuera.
pub fn revisar(v: Vehiculo) -> Result<Vehiculo, &'static str> {
    if v.anio.is_some_and(|a| !(1900..=2100).contains(&a)) {
        return Err("Año no válido");
    }
    if v.precio.is_some_and(|p| !(1..=1_000_000_000).contains(&p)) {
        return Err("Precio no válido");
    }
    if !ESTADOS.contains(&v.estado.as_str()) {
        return Err("Estado no válido");
    }
    Ok(Vehiculo {
        nombre: limpio(Some(v.nombre), 120)?.ok_or("Escribe la marca y el modelo")?,
        kilometraje: limpio(v.kilometraje, 40)?,
        color: limpio(v.color, 40)?,
        transmision: limpio(v.transmision, 40)?,
        combustible: limpio(v.combustible, 40)?,
        detalle: limpio(v.detalle, 2000)?,
        matricula: limpio(v.matricula, 200)?,
        rasgos: limpio(v.rasgos, 120)?,
        ..v
    })
}

async fn anotar(t: &mut PgConnection, p: &Persona, accion: &str, entidad: &str, id: i64) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO auditoria (empresa_id, usuario_id, accion, entidad, entidad_id) VALUES ($1, $2, $3, $4, $5)")
        .bind(p.empresa)
        .bind(p.usuario)
        .bind(accion)
        .bind(entidad)
        .bind(id)
        .execute(t)
        .await
        .map(|_| ())
}

/// Crea un vehículo (`v.id == 0`) o cambia uno escrito aquí. Los de fuera no se tocan: la próxima lectura los pisaría.
pub async fn guardar(base: &PgPool, p: &Persona, v: Vehiculo) -> sqlx::Result<Guardado> {
    let v = match revisar(v) {
        Ok(v) => v,
        Err(m) => return Ok(Guardado::NoValido(m)),
    };
    let mut t = base.begin().await?;
    if v.id == 0 {
        sqlx::query("SELECT 1 FROM empresas WHERE id = $1 FOR UPDATE").bind(p.empresa).execute(&mut *t).await?;
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM vehiculos WHERE empresa_id = $1 AND estado <> 'retirado'")
            .bind(p.empresa)
            .fetch_one(&mut *t)
            .await?;
        if n >= MAXIMO {
            return Ok(Guardado::NoValido("El catálogo está lleno. Quita los que ya no ofreces"));
        }
    }
    let orden = if v.id == 0 {
        "INSERT INTO vehiculos (empresa_id, nombre, anio, precio, kilometraje, color, transmision, combustible, detalle, estado)
         SELECT $1, $3, $4, $5, $6, $7, $8, $9, $10, $11 WHERE $2::bigint = 0"
    } else {
        "UPDATE vehiculos SET nombre = $3, anio = $4, precio = $5, kilometraje = $6, color = $7, transmision = $8, combustible = $9,
                detalle = $10, estado = $11, actualizado_en = now(), se_dice_vendido = se_dice_vendido AND $11 = 'vendido',
                salio_en = CASE WHEN $11 = 'disponible' THEN NULL WHEN estado = 'disponible' THEN now() ELSE salio_en END
         WHERE empresa_id = $1 AND id = $2 AND externo IS NULL AND estado <> 'retirado'"
    };
    let r: Option<Vehiculo> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{orden} RETURNING {COLUMNAS}")))
        .bind(p.empresa)
        .bind(v.id)
        .bind(&v.nombre)
        .bind(v.anio)
        .bind(v.precio)
        .bind(&v.kilometraje)
        .bind(&v.color)
        .bind(&v.transmision)
        .bind(&v.combustible)
        .bind(&v.detalle)
        .bind(&v.estado)
        .fetch_optional(&mut *t)
        .await?;
    let Some(r) = r else { return Ok(Guardado::NoExiste) };
    anotar(&mut t, p, if v.id == 0 { "vehiculo_creado" } else { "vehiculo_cambiado" }, "vehiculo", r.id).await?;
    t.commit().await?;
    Ok(Guardado::Hecho(r))
}

/// Deja de ofrecerse. No se borra.
pub async fn retirar(base: &PgPool, p: &Persona, id: i64) -> sqlx::Result<bool> {
    let mut t = base.begin().await?;
    let n = sqlx::query(
        "UPDATE vehiculos SET estado = 'retirado', actualizado_en = now()
         WHERE empresa_id = $1 AND id = $2 AND externo IS NULL AND estado <> 'retirado'",
    )
    .bind(p.empresa)
    .bind(id)
    .execute(&mut *t)
    .await?
    .rows_affected();
    if n == 0 {
        return Ok(false);
    }
    anotar(&mut t, p, "vehiculo_retirado", "vehiculo", id).await?;
    t.commit().await?;
    Ok(true)
}

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Fuente {
    pub empresa_id: i64,
    pub direccion: String,
    /// Milisegundos desde 1970 de la última lectura buena.
    pub leido: Option<i64>,
    pub motivo: Option<String>,
}

const FUENTE: &str = "SELECT empresa_id, direccion, (extract(epoch FROM leido_en) * 1000)::bigint AS leido, motivo FROM catalogos";

pub async fn fuente(base: &PgPool, empresa: i64) -> sqlx::Result<Option<Fuente>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{FUENTE} WHERE empresa_id = $1"))).bind(empresa).fetch_optional(base).await
}

pub async fn fuentes(base: &PgPool) -> sqlx::Result<Vec<Fuente>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{FUENTE} ORDER BY id"))).fetch_all(base).await
}

/// Se llama solo después de haberlo leído una vez: así nunca queda conectado algo que no funciona.
pub async fn conectar(base: &PgPool, p: &Persona, direccion: &str) -> sqlx::Result<()> {
    let mut t = base.begin().await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO catalogos (empresa_id, direccion) VALUES ($1, $2)
         ON CONFLICT (empresa_id) DO UPDATE SET direccion = $2, motivo = NULL RETURNING id",
    )
    .bind(p.empresa)
    .bind(direccion)
    .fetch_one(&mut *t)
    .await?;
    anotar(&mut t, p, "catalogo_conectado", "catalogo", id).await?;
    t.commit().await
}

/// Deja de leerlo y retira sus vehículos.
pub async fn desconectar(base: &PgPool, p: &Persona) -> sqlx::Result<bool> {
    let mut t = base.begin().await?;
    let id: Option<i64> = sqlx::query_scalar("DELETE FROM catalogos WHERE empresa_id = $1 RETURNING id")
        .bind(p.empresa)
        .fetch_optional(&mut *t)
        .await?;
    let Some(id) = id else { return Ok(false) };
    sqlx::query(
        "UPDATE vehiculos SET estado = 'retirado', actualizado_en = now()
         WHERE empresa_id = $1 AND externo IS NOT NULL AND estado <> 'retirado'",
    )
    .bind(p.empresa)
    .execute(&mut *t)
    .await?;
    anotar(&mut t, p, "catalogo_desconectado", "catalogo", id).await?;
    t.commit().await?;
    Ok(true)
}

/// Se preguntó y no había cambios: lo que hay sigue al día.
/// El catálogo contestó bien hace `hace` segundos: lo que se tiene es lo que hay.
pub async fn comprobado(base: &PgPool, empresa: i64, hace: f64) -> sqlx::Result<()> {
    sqlx::query("UPDATE catalogos SET comprobado_en = greatest(comprobado_en, clock_timestamp() - make_interval(secs => $2)) WHERE empresa_id = $1").bind(empresa).bind(hace).execute(base).await.map(|_| ())
}

/// De esos, los que no se puede asegurar que sigan a la venta para ese cliente: no están disponibles, constan entre los recién vendidos, o hace más
/// de `creible` que el catálogo no contesta. El que él mismo apartó sí es suyo.
pub(crate) async fn no_seguros(base: &PgPool, empresa: i64, conversacion: i64, ids: &[i64], creible: &str) -> sqlx::Result<Vec<(i64, String)>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT z.id, z.nombre FROM (SELECT {COLUMNAS} FROM vehiculos WHERE empresa_id = $1 AND id = ANY ($3)) z LEFT JOIN catalogos k ON k.empresa_id = $1
         WHERE NOT EXISTS (SELECT 1 FROM tratos t WHERE t.vehiculo_id = z.id AND t.conversacion_id = $2 AND t.estado <> 'cancelado')
           AND (z.estado <> 'disponible' OR coalesce(z.externo = ANY (k.recien_vendidos), false)
             OR (k.id IS NOT NULL AND z.externo IS NOT NULL AND coalesce(k.comprobado_en, k.leido_en, 'epoch') < now() - $4::interval))
         ORDER BY z.id"
    )))
    .bind(empresa)
    .bind(conversacion)
    .bind(ids)
    .bind(creible)
    .fetch_all(base)
    .await
}

pub async fn sin_cambios(base: &PgPool, empresa: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE catalogos SET leido_en = now() WHERE empresa_id = $1 AND leido_en < now() - interval '5 minutes'")
        .bind(empresa)
        .execute(base)
        .await
        .map(|_| ())
}

pub async fn fallo(base: &PgPool, empresa: i64, motivo: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE catalogos SET motivo = $2 WHERE empresa_id = $1")
        .bind(empresa)
        .bind(motivo)
        .execute(base)
        .await
        .map(|_| ())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cambios {
    pub nuevos: u64,
    pub cambiados: u64,
    pub retirados: u64,
}

/// Deja los vehículos de fuera como vienen en `lista`: agrega, corrige y retira los que faltan. Todo o nada.
pub async fn leido(base: &PgPool, empresa: i64, lista: &[Vehiculo]) -> sqlx::Result<Cambios> {
    let mut t = base.begin().await?;
    // Dos lecturas a la vez se ponen en fila.
    let sigue: Option<i32> = sqlx::query_scalar("SELECT 1 FROM catalogos WHERE empresa_id = $1 FOR UPDATE")
        .bind(empresa)
        .fetch_optional(&mut *t)
        .await?;
    let mut c = Cambios::default();
    if sigue.is_none() {
        // Lo desconectaron mientras se leía.
        return Ok(c);
    }
    for v in lista {
        let nuevo: Option<bool> = sqlx::query_scalar(
            "INSERT INTO vehiculos AS v
               (empresa_id, externo, nombre, anio, precio, kilometraje, color, transmision, combustible, detalle, estado, fotos, matricula, tarjeta, moto, se_dice_vendido, rasgos,
                detalles, visita, prueba_manejo, solo_contado, vendido_en, minimo)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, coalesce($16, false) AND $11 = 'vendido', $17, $18, $19, $20, $21, to_timestamp($22::double precision), $23)
             ON CONFLICT (empresa_id, externo) DO UPDATE SET nombre = $3, anio = $4, precio = $5, kilometraje = $6, color = $7,
               transmision = $8, combustible = $9, detalle = $10, estado = $11, fotos = $12, matricula = $13, tarjeta = $14, moto = $15, rasgos = $17, actualizado_en = now(),
               detalles = $18, visita = $19, prueba_manejo = $20, solo_contado = $21, vendido_en = to_timestamp($22::double precision), minimo = $23,
               -- Volvió a estar disponible: es como si llegara, para quien preguntó por él.
               llego_en = CASE WHEN v.estado <> 'disponible' AND $11 = 'disponible' THEN now() ELSE v.llego_en END,
               -- El catálogo ya lo sabe: lo que se dijo en el chat sobra.
               dicho_vendido_en = CASE WHEN $11 = 'disponible' THEN v.dicho_vendido_en END,
               salio_en = CASE WHEN $11 = 'disponible' THEN NULL WHEN v.estado = 'disponible' THEN coalesce(v.dicho_vendido_en, now()) ELSE v.salio_en END,
               -- Si el catálogo no trae el casillero, queda como estaba.
               se_dice_vendido = CASE WHEN $11 = 'vendido' THEN coalesce($16, v.se_dice_vendido) ELSE v.se_dice_vendido AND $11 = 'disponible' AND v.dicho_vendido_en IS NOT NULL END
             WHERE (v.nombre, v.anio, v.precio, v.kilometraje, v.color, v.transmision, v.combustible, v.detalle, v.estado, v.fotos, v.matricula, v.tarjeta, v.moto, v.rasgos,
                    v.detalles, v.visita, v.prueba_manejo, v.solo_contado, v.vendido_en, v.minimo)
               IS DISTINCT FROM ($3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $17, $18, $19, $20, $21, to_timestamp($22::double precision), $23)
               OR v.se_dice_vendido <> CASE WHEN $11 = 'vendido' THEN coalesce($16, v.se_dice_vendido) ELSE $11 = 'disponible' AND v.dicho_vendido_en IS NOT NULL AND v.se_dice_vendido END
             RETURNING xmax = 0",
        )
        .bind(empresa)
        .bind(&v.externo)
        .bind(&v.nombre)
        .bind(v.anio)
        .bind(v.precio)
        .bind(&v.kilometraje)
        .bind(&v.color)
        .bind(&v.transmision)
        .bind(&v.combustible)
        .bind(&v.detalle)
        .bind(&v.estado)
        .bind(&v.fotos)
        .bind(&v.matricula)
        .bind(&v.tarjeta)
        .bind(v.moto)
        .bind(v.se_dice_vendido)
        .bind(&v.rasgos)
        .bind(&v.detalles)
        .bind(&v.visita)
        .bind(v.prueba_manejo)
        .bind(v.solo_contado)
        .bind(v.vendido_en)
        .bind(v.minimo)
        .fetch_optional(&mut *t)
        .await?;
        match nuevo {
            Some(true) => c.nuevos += 1,
            Some(false) => c.cambiados += 1,
            None => {}
        }
    }
    let quedan: Vec<&str> = lista.iter().filter_map(|v| v.externo.as_deref()).collect();
    c.retirados = sqlx::query(
        "UPDATE vehiculos SET estado = 'retirado', actualizado_en = now()
         WHERE empresa_id = $1 AND externo <> ALL ($2) AND estado <> 'retirado'",
    )
    .bind(empresa)
    .bind(&quedan)
    .execute(&mut *t)
    .await?
    .rows_affected();
    sqlx::query("UPDATE catalogos SET leido_en = now(), motivo = NULL WHERE empresa_id = $1")
        .bind(empresa)
        .execute(&mut *t)
        .await?;
    t.commit().await?;
    Ok(c)
}

/// Las placas vendidas hace poco, según el catálogo. Cada lista reemplaza a la anterior entera.
pub async fn recien_vendidos(base: &PgPool, empresa: i64, placas: &[String]) -> sqlx::Result<()> {
    sqlx::query("UPDATE catalogos SET recien_vendidos = $2 WHERE empresa_id = $1 AND recien_vendidos IS DISTINCT FROM $2").bind(empresa).bind(placas).execute(base).await.map(|_| ())
}

/// La foto con precio, en lugar de una del vehículo.
pub const TARJETA: i32 = -1;

/// De dónde sacar la foto `n` ([`TARJETA`] para la foto con precio): la dirección del catálogo y la de la foto dentro de él.
pub async fn foto(base: &PgPool, empresa: i64, vehiculo: i64, n: i32) -> sqlx::Result<Option<(String, String)>> {
    sqlx::query_as(
        "SELECT c.direccion, f FROM vehiculos v JOIN catalogos c ON c.empresa_id = v.empresa_id,
           LATERAL (SELECT CASE WHEN $3 < 0 THEN v.tarjeta ELSE v.fotos[$3 + 1] END AS f) x
         WHERE v.empresa_id = $1 AND v.id = $2 AND f IS NOT NULL",
    )
    .bind(empresa)
    .bind(vehiculo)
    .bind(n)
    .fetch_optional(base)
    .await
}
