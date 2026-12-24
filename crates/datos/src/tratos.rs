//! Los tratos: quién reserva o paga qué vehículo, cuánto lleva y qué falta. Órbita los abre por lo que se habla y guarda los comprobantes; que un
//! pago llegó lo dice siempre el dueño ([`confirmar`]). Cada cambio queda escrito, con quién lo hizo, y eso no se borra.

use sqlx::{FromRow, PgConnection, PgPool};

use crate::envios;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estado {
    /// Pregunta y nada más: todavía no hay trato. Solo sale en el historial, como el punto de partida.
    Consulta,
    /// Pidió reservar o pagar y se le pasó la cuenta.
    ReservaPedida,
    /// Mandó un comprobante: falta que el dueño vea si llegó.
    PorVerificar,
    /// El dueño dijo que llegó, y todavía no se sabe en cuánto quedaron.
    Pagado,
    SaldoPendiente,
    PapelesPendientes,
    PapelesPagados,
    Entregado,
    Cancelado,
}

impl Estado {
    pub fn texto(self) -> &'static str {
        match self {
            Self::Consulta => "consulta",
            Self::ReservaPedida => "reserva_pedida",
            Self::PorVerificar => "por_verificar",
            Self::Pagado => "pagado",
            Self::SaldoPendiente => "saldo_pendiente",
            Self::PapelesPendientes => "papeles_pendientes",
            Self::PapelesPagados => "papeles_pagados",
            Self::Entregado => "entregado",
            Self::Cancelado => "cancelado",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quien {
    Cliente,
    Orbita,
    Dueno,
}

impl Quien {
    fn texto(self) -> &'static str {
        match self {
            Self::Cliente => "cliente",
            Self::Orbita => "orbita",
            Self::Dueno => "dueno",
        }
    }
}

/// Sigue en pie: el vehículo no se ofrece a nadie más.
const ABIERTO: &str = "estado NOT IN ('entregado', 'cancelado')";

#[derive(Debug, Clone, Default, PartialEq, Eq, FromRow)]
pub struct Trato {
    pub id: i64,
    pub conversacion: i64,
    pub cliente: Option<String>,
    pub vehiculo: Option<i64>,
    pub nombre: String,
    pub estado: String,
    pub precio: Option<i32>,
    pub papeles_incluidos: bool,
    pub papeles_pagados: bool,
    /// En centavos: lo que el dueño dio por recibido, sin los papeles.
    pub recibido: i64,
    /// Comprobantes que esperan al dueño, y cuánto suman los que se pudieron leer.
    pub por_verificar: i64,
    pub en_revision: i64,
    pub motivo: Option<String>,
    /// El que tiene firmado: «reserva» o «compra».
    pub contrato: Option<String>,
    /// El vehículo todavía no está listo.
    pub en_arreglo: bool,
    pub moto: bool,
    /// Abierto por el dueño en su propio chat, para probar.
    pub prueba: bool,
    /// Milisegundos desde 1970.
    pub creado: i64,
    pub movido: i64,
}

impl Trato {
    /// Lo que falta por el vehículo, en centavos. `None`: nadie ha dicho en cuánto quedaron.
    pub fn saldo(&self) -> Option<i64> {
        self.precio.map(|p| (i64::from(p) * 100 - self.recibido).max(0))
    }

    pub fn papeles_listos(&self) -> bool {
        self.papeles_incluidos || self.papeles_pagados
    }

    /// En qué estado queda por lo que consta. Rechazar un comprobante es volver a mirar sin él: queda como estaba.
    fn le_toca(&self) -> Estado {
        if self.por_verificar > 0 {
            Estado::PorVerificar
        } else if self.recibido == 0 && !self.papeles_pagados {
            Estado::ReservaPedida
        } else {
            match self.saldo() {
                None => Estado::Pagado,
                Some(s) if s > 0 => Estado::SaldoPendiente,
                Some(_) if !self.papeles_listos() => Estado::PapelesPendientes,
                Some(_) => Estado::PapelesPagados,
            }
        }
    }

    /// Qué impide entregarlo. El saldo, siempre. Los papeles, solo si van aparte: incluidos ya están en el precio y el trámite es del comprador.
    pub fn impide_entregar(&self) -> Option<String> {
        match self.saldo() {
            None => Some("no me has dicho en cuánto quedaron".into()),
            Some(s) if s > 0 && self.por_verificar > 0 => Some(format!("todavía debe ${} y tiene un comprobante que no has verificado", dinero(s))),
            Some(s) if s > 0 => Some(format!("todavía debe ${}", dinero(s))),
            Some(_) if !self.papeles_listos() => Some("faltan los papeles".into()),
            Some(_) => None,
        }
    }
}

/// Centavos como se escriben aquí: «300», «1.250,50».
pub fn dinero(centavos: i64) -> String {
    let entero = (centavos / 100).to_string();
    let miles: Vec<String> = entero.as_bytes().rchunks(3).rev().map(|c| String::from_utf8_lossy(c).into_owned()).collect();
    match centavos % 100 {
        0 => miles.join("."),
        c => format!("{},{c:02}", miles.join(".")),
    }
}

const LEER: &str = "SELECT t.id, t.conversacion_id AS conversacion, coalesce(k.nombre, c.nombre) AS cliente, t.vehiculo_id AS vehiculo, t.nombre, t.estado, t.precio, t.papeles_incluidos, t.papeles_pagados,
        coalesce((SELECT sum(p.centavos) FROM trato_pagos p WHERE p.trato_id = t.id AND p.estado = 'recibido' AND p.concepto = 'vehiculo'), 0)::bigint AS recibido,
        (SELECT count(*) FROM trato_pagos p WHERE p.trato_id = t.id AND p.estado = 'por_verificar') AS por_verificar,
        coalesce((SELECT sum(p.centavos) FROM trato_pagos p WHERE p.trato_id = t.id AND p.estado = 'por_verificar'), 0)::bigint AS en_revision,
        t.motivo, t.contrato, t.en_arreglo, coalesce((SELECT v.moto FROM vehiculos v WHERE v.id = t.vehiculo_id), false) AS moto, t.prueba, (extract(epoch FROM t.creado_en) * 1000)::bigint AS creado, (extract(epoch FROM t.movido_en) * 1000)::bigint AS movido
 FROM tratos t JOIN conversaciones c ON c.id = t.conversacion_id LEFT JOIN contactos k ON k.id = c.contacto_id";

/// Los que siguen en pie: primero los que esperan al dueño.
pub async fn abiertos(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Trato>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{LEER} WHERE t.empresa_id = $1 AND t.{ABIERTO} ORDER BY t.estado = 'por_verificar' DESC, t.movido_en DESC LIMIT 200")))
        .bind(empresa)
        .fetch_all(base)
        .await
}

pub async fn de_conversacion(base: &PgPool, conversacion: i64) -> sqlx::Result<Vec<Trato>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{LEER} WHERE t.conversacion_id = $1 AND t.{ABIERTO} ORDER BY t.id DESC"))).bind(conversacion).fetch_all(base).await
}

async fn uno(t: &mut PgConnection, id: i64) -> sqlx::Result<Trato> {
    // De a uno: dos confirmaciones a la vez se ponen en fila.
    sqlx::query("SELECT 1 FROM tratos WHERE id = $1 FOR UPDATE").bind(id).execute(&mut *t).await?;
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{LEER} WHERE t.id = $1"))).bind(id).fetch_one(t).await
}

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Movimiento {
    pub trato: i64,
    pub antes: String,
    pub estado: String,
    pub centavos: Option<i64>,
    pub quien: String,
    /// El mensaje con la foto del comprobante, si lo hay.
    pub comprobante: Option<i64>,
    pub medio: Option<String>,
    pub nota: Option<String>,
    /// Milisegundos desde 1970.
    pub fecha: i64,
}

/// Todo lo que les pasó a esos tratos, en orden.
pub async fn historial(base: &PgPool, tratos: &[i64]) -> sqlx::Result<Vec<Movimiento>> {
    sqlx::query_as(
        "SELECT m.trato_id AS trato, m.antes, m.estado, m.centavos, m.quien, p.mensaje_id AS comprobante, p.medio, m.nota, (extract(epoch FROM m.creado_en) * 1000)::bigint AS fecha
         FROM trato_movimientos m LEFT JOIN trato_pagos p ON p.id = m.pago_id WHERE m.trato_id = ANY ($1) ORDER BY m.id",
    )
    .bind(tratos)
    .fetch_all(base)
    .await
}

/// Qué se anota al moverlo.
#[derive(Debug, Clone, Copy, Default)]
struct Nota<'a> {
    centavos: Option<i64>,
    pago: Option<i64>,
    nota: Option<&'a str>,
}

async fn mover(t: &mut PgConnection, x: &Trato, a: &str, quien: Quien, n: Nota<'_>) -> sqlx::Result<()> {
    // Recién abierto no viene de ningún estado: solo preguntaba.
    let nuevo: bool = sqlx::query_scalar("SELECT NOT EXISTS (SELECT 1 FROM trato_movimientos WHERE trato_id = $1)").bind(x.id).fetch_one(&mut *t).await?;
    sqlx::query(
        "INSERT INTO trato_movimientos (empresa_id, trato_id, antes, estado, centavos, quien, pago_id, nota)
         SELECT empresa_id, id, $2, $3, $4, $5, $6, left(nullif(trim($7), ''), 300) FROM tratos WHERE id = $1",
    )
    .bind(x.id)
    .bind(if nuevo { Estado::Consulta.texto() } else { x.estado.as_str() })
    .bind(a)
    .bind(n.centavos)
    .bind(quien.texto())
    .bind(n.pago)
    .bind(n.nota)
    .execute(&mut *t)
    .await?;
    sqlx::query("UPDATE tratos SET estado = $2, movido_en = now() WHERE id = $1").bind(x.id).bind(a).execute(t).await.map(|_| ())
}

/// Lo que sigue por lo que consta: pagado, después falta un saldo, después los papeles.
async fn acomodar(t: &mut PgConnection, id: i64) -> sqlx::Result<Trato> {
    let x = uno(t, id).await?;
    let toca = x.le_toca().texto();
    if matches!(x.estado.as_str(), "entregado" | "cancelado") || x.estado == toca {
        return Ok(x);
    }
    mover(t, &x, toca, Quien::Orbita, Nota::default()).await?;
    uno(t, id).await
}

/// Avisa a la pantalla y cierra.
async fn listo(mut t: sqlx::Transaction<'_, sqlx::Postgres>, trato: i64) -> sqlx::Result<Trato> {
    let x = uno(&mut t, trato).await?;
    let empresa: i64 = sqlx::query_scalar("SELECT empresa_id FROM tratos WHERE id = $1").bind(trato).fetch_one(&mut *t).await?;
    envios::avisar(&mut t, empresa, x.conversacion).await?;
    t.commit().await?;
    Ok(x)
}

/// El que se abre.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Nuevo {
    pub vehiculo: Option<i64>,
    pub nombre: String,
    /// En cuánto quedaron y si el traspaso va incluido, si ya se dijo.
    pub precio: Option<i32>,
    pub papeles_incluidos: bool,
    /// Lo que dijo para pedirlo.
    pub dijo: String,
}

/// Lo abre, o devuelve el que ese cliente ya tenía por ese vehículo. `None`: lo tiene otro cliente.
async fn abrir(t: &mut PgConnection, empresa: i64, conversacion: i64, n: &Nuevo, quien: Quien) -> sqlx::Result<Option<i64>> {
    let suyo: Option<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT id FROM tratos WHERE conversacion_id = $1 AND {ABIERTO} AND (vehiculo_id = $2 OR (vehiculo_id IS NULL AND lower(nombre) = lower($3))) ORDER BY id DESC LIMIT 1"
    )))
    .bind(conversacion)
    .bind(n.vehiculo)
    .bind(&n.nombre)
    .fetch_optional(&mut *t)
    .await?;
    if suyo.is_some() {
        return Ok(suyo);
    }
    let id: Option<i64> = sqlx::query_scalar(
        "INSERT INTO tratos (empresa_id, conversacion_id, vehiculo_id, nombre, estado, precio, papeles_incluidos, prueba)
         SELECT $1, $2, $3, left($4, 120), 'reserva_pedida', $5, $6, c.de_prueba FROM conversaciones c WHERE c.id = $2
         ON CONFLICT (empresa_id, vehiculo_id) WHERE vehiculo_id IS NOT NULL AND NOT prueba AND estado NOT IN ('entregado', 'cancelado') DO NOTHING RETURNING id",
    )
    .bind(empresa)
    .bind(conversacion)
    .bind(n.vehiculo)
    .bind(&n.nombre)
    .bind(n.precio)
    .bind(n.papeles_incluidos)
    .fetch_optional(&mut *t)
    .await?;
    let Some(id) = id else { return Ok(None) };
    let x = uno(t, id).await?;
    mover(t, &x, Estado::ReservaPedida.texto(), quien, Nota { nota: Some(&n.dijo), ..Default::default() }).await?;
    // Tiene algo pendiente con el negocio: deja de estar apartado.
    sqlx::query("UPDATE contactos k SET ignorado = NULL, ignorado_en = NULL FROM conversaciones c WHERE c.id = $1 AND k.empresa_id = c.empresa_id AND k.id = c.contacto_id AND k.ignorado IS NOT NULL")
        .bind(conversacion)
        .execute(t)
        .await?;
    Ok(Some(id))
}

/// Una foto que mandó: cuánto dice y su número, si se pudieron leer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comprobante {
    pub mensaje: i64,
    pub centavos: Option<i64>,
    pub numero: Option<String>,
    /// Ya lo había mandado, o fue a otra cuenta: lo que el dueño tiene que mirar con cuidado.
    pub ojo: Option<String>,
}

/// Queda guardado con el trato y espera al dueño. La misma foto no cuenta dos veces.
async fn guardar_comprobante(t: &mut PgConnection, trato: i64, c: &Comprobante) -> sqlx::Result<()> {
    let x = uno(t, trato).await?;
    let pago: Option<i64> = sqlx::query_scalar(
        "INSERT INTO trato_pagos (empresa_id, trato_id, medio, centavos, estado, mensaje_id, numero)
         SELECT m.empresa_id, $1, 'transferencia', $3, 'por_verificar', m.id, $4 FROM mensajes m WHERE m.id = $2 AND m.conversacion_id = $5 ON CONFLICT (mensaje_id) DO NOTHING RETURNING id",
    )
    .bind(trato)
    .bind(c.mensaje)
    .bind(c.centavos)
    .bind(&c.numero)
    .bind(x.conversacion)
    .fetch_optional(&mut *t)
    .await?;
    let Some(pago) = pago else { return Ok(()) };
    let a = if x.estado == "entregado" { "entregado" } else { Estado::PorVerificar.texto() };
    mover(t, &x, a, Quien::Cliente, Nota { centavos: c.centavos, pago: Some(pago), nota: c.ojo.as_deref() }).await
}

/// Lo que pasa con un trato al contestarle a un cliente. Se guarda junto con la respuesta: las dos cosas o ninguna.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Paso {
    pub abre: Option<Nuevo>,
    /// El que ya estaba abierto, si las fotos son de ese.
    pub trato: Option<i64>,
    pub comprobantes: Vec<Comprobante>,
    /// Ya no lo quiere y no había dado nada: lo que dijo.
    pub cancela: Option<String>,
}

/// `false`: mientras se pensaba, ese vehículo lo apartó otro cliente.
pub(crate) async fn dar(t: &mut PgConnection, empresa: i64, conversacion: i64, p: &Paso) -> sqlx::Result<bool> {
    let mut trato = p.trato;
    if let Some(n) = &p.abre {
        let Some(id) = abrir(t, empresa, conversacion, n, Quien::Cliente).await? else { return Ok(false) };
        trato = Some(id);
    }
    let Some(trato) = trato else { return Ok(true) };
    for c in &p.comprobantes {
        guardar_comprobante(t, trato, c).await?;
    }
    if let Some(m) = &p.cancela {
        terminar(t, trato, Quien::Cliente, m).await?;
    }
    Ok(true)
}

/// Lo que el dueño dice que le llegó.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Llego {
    /// En centavos. `None`: «ya llegó», sin decir cuánto.
    pub centavos: Option<i64>,
    pub medio: Option<&'static str>,
    pub papeles: bool,
    /// La foto de su comprobante, si la mandó antes de que hubiera trato.
    pub foto: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)] // Se crea uno por cada orden del dueño.
pub enum Hecho {
    /// Cómo quedó, y las fotos de los comprobantes que se resolvieron: a ese cliente se le contesta.
    Listo(Trato, Vec<i64>),
    /// No se tocó nada, y por qué.
    No(String),
}

/// Un comprobante que espera: su pago, cuánto dice y la foto.
type Espera = (i64, Option<i64>, Option<i64>);

async fn esperan(t: &mut PgConnection, trato: i64) -> sqlx::Result<Vec<Espera>> {
    sqlx::query_as("SELECT id, centavos, mensaje_id FROM trato_pagos WHERE trato_id = $1 AND estado = 'por_verificar' ORDER BY id").bind(trato).fetch_all(t).await
}

/// El dueño confirma: es lo único que da un pago por recibido. Si hay un comprobante que dice eso, es ese; si no, se lo dieron en la mano.
/// Todo o nada: si uno de los pagos no cuadra, no se anota ninguno.
pub async fn confirmar(base: &PgPool, trato: i64, pagos: &[Llego]) -> sqlx::Result<Hecho> {
    let mut t = base.begin().await?;
    let mut fotos = vec![];
    for q in pagos {
        let x = uno(&mut t, trato).await?;
        if x.estado == "cancelado" {
            return Ok(Hecho::No("ese trato está cancelado".into()));
        }
        // Ya están en el precio: cobrarlos otra vez sería cobrarlos dos veces.
        if q.papeles && x.papeles_incluidos {
            return Ok(Hecho::No("en ese trato los papeles van incluidos en el precio y no se cobran aparte. Si te dio dinero, dime cuánto y lo sumo a lo que lleva".into()));
        }
        // En efectivo no hay comprobante que buscar.
        let hay = if q.medio == Some("efectivo") { vec![] } else { esperan(&mut t, trato).await? };
        let suyo = match q.centavos {
            Some(c) => hay.iter().find(|e| e.1 == Some(c)).or_else(|| hay.iter().find(|e| e.1.is_none())).copied(),
            None => match hay[..] {
                [uno] => Some(uno),
                [] => return Ok(Hecho::No("no hay ningún comprobante esperando: dime cuánto te llegó".into())),
                _ => return Ok(Hecho::No("hay varios comprobantes esperando: dime de cuánto es el que te llegó".into())),
            },
        };
        if suyo.is_none()
            && let (Some(c), [(_, Some(dice), _)]) = (q.centavos, &hay[..])
        {
            return Ok(Hecho::No(format!("el comprobante dice ${} y tú me dices ${}: ¿cuál registro?", dinero(*dice), dinero(c))));
        }
        let Some(centavos) = q.centavos.or(suyo.and_then(|e| e.1)) else {
            return Ok(Hecho::No("no pude leer cuánto dice el comprobante: dime de cuánto fue".into()));
        };
        let concepto = if q.papeles { "papeles" } else { "vehiculo" };
        let pago: i64 = if let Some((id, _, foto)) = suyo {
            fotos.extend(foto);
            sqlx::query("UPDATE trato_pagos SET estado = 'recibido', centavos = $2, concepto = $3, revisado_en = now() WHERE id = $1").bind(id).bind(centavos).bind(concepto).execute(&mut *t).await?;
            id
        } else {
            sqlx::query_scalar(
                "INSERT INTO trato_pagos (empresa_id, trato_id, concepto, medio, centavos, estado, revisado_en, mensaje_id)
                 SELECT empresa_id, id, $2, $3, $4, 'recibido', now(), CASE WHEN NOT EXISTS (SELECT 1 FROM trato_pagos p WHERE p.mensaje_id = $5) THEN $5 END FROM tratos WHERE id = $1 RETURNING id",
            )
            .bind(trato)
            .bind(concepto)
            .bind(q.medio)
            .bind(centavos)
            .bind(q.foto)
            .fetch_one(&mut *t)
            .await?
        };
        if q.papeles {
            sqlx::query("UPDATE tratos SET papeles_pagados = true WHERE id = $1").bind(trato).execute(&mut *t).await?;
        }
        let a = match (x.estado == "entregado", q.papeles) {
            (true, _) => Estado::Entregado,
            (_, true) => Estado::PapelesPagados,
            _ => Estado::Pagado,
        };
        mover(&mut t, &x, a.texto(), Quien::Dueno, Nota { centavos: Some(centavos), pago: Some(pago), nota: None }).await?;
    }
    acomodar(&mut t, trato).await?;
    Ok(Hecho::Listo(listo(t, trato).await?, fotos))
}

/// El comprobante no sirve: se conserva, marcado, y el trato vuelve a donde estaba.
pub async fn rechazar(base: &PgPool, trato: i64, centavos: Option<i64>, porque: &str) -> sqlx::Result<Hecho> {
    let mut t = base.begin().await?;
    let x = uno(&mut t, trato).await?;
    let hay = esperan(&mut t, trato).await?;
    let (pago, dice, foto) = match (&hay[..], centavos) {
        ([], _) => return Ok(Hecho::No("no hay ningún comprobante esperando".into())),
        ([uno], _) => *uno,
        (v, Some(c)) => match v.iter().find(|e| e.1 == Some(c)) {
            Some(e) => *e,
            None => return Ok(Hecho::No(format!("ningún comprobante dice ${}", dinero(c)))),
        },
        _ => return Ok(Hecho::No("hay varios comprobantes esperando: dime de cuánto es el que no sirve".into())),
    };
    sqlx::query("UPDATE trato_pagos SET estado = 'rechazado', revisado_en = now() WHERE id = $1").bind(pago).execute(&mut *t).await?;
    let vuelve = if x.estado == "entregado" { "entregado" } else { uno(&mut t, trato).await?.le_toca().texto() };
    mover(&mut t, &x, vuelve, Quien::Dueno, Nota { centavos: dice, pago: Some(pago), nota: Some(porque) }).await?;
    Ok(Hecho::Listo(listo(t, trato).await?, foto.into_iter().collect()))
}

/// En cuánto quedaron, y si el traspaso va incluido.
pub async fn acordar(base: &PgPool, trato: i64, precio: Option<i32>, incluidos: Option<bool>) -> sqlx::Result<Trato> {
    let mut t = base.begin().await?;
    let x = uno(&mut t, trato).await?;
    sqlx::query("UPDATE tratos SET precio = coalesce($2, precio), papeles_incluidos = coalesce($3, papeles_incluidos) WHERE id = $1").bind(trato).bind(precio).bind(incluidos).execute(&mut *t).await?;
    let partes = [precio.map(|p| format!("Quedó en ${}", dinero(i64::from(p) * 100))), incluidos.map(|i| (if i { "papeles incluidos" } else { "papeles aparte" }).to_owned())];
    let nota = partes.into_iter().flatten().collect::<Vec<_>>().join(", ");
    mover(&mut t, &x, &x.estado, Quien::Dueno, Nota { nota: Some(&nota), ..Default::default() }).await?;
    acomodar(&mut t, trato).await?;
    listo(t, trato).await
}

/// Algo que conviene que conste, sin mover nada: «los papeles se los di en blanco».
pub async fn anotar(base: &PgPool, trato: i64, nota: &str) -> sqlx::Result<Trato> {
    let mut t = base.begin().await?;
    let x = uno(&mut t, trato).await?;
    mover(&mut t, &x, &x.estado, Quien::Dueno, Nota { nota: Some(nota), ..Default::default() }).await?;
    listo(t, trato).await
}

/// Firmó un contrato: el de la reserva o, con todo pagado, el de la compra total.
pub async fn firmar(base: &PgPool, trato: i64, compra: bool) -> sqlx::Result<Trato> {
    let mut t = base.begin().await?;
    let x = uno(&mut t, trato).await?;
    let (cual, nota) = if compra { ("compra", "Firmó el contrato de la compra total") } else { ("reserva", "Firmó el contrato de la reserva") };
    sqlx::query("UPDATE tratos SET contrato = $2 WHERE id = $1").bind(trato).bind(cual).execute(&mut *t).await?;
    mover(&mut t, &x, &x.estado, Quien::Dueno, Nota { nota: Some(nota), ..Default::default() }).await?;
    listo(t, trato).await
}

/// Lo están arreglando, o ya está listo.
pub async fn en_arreglo(base: &PgPool, trato: i64, si: bool) -> sqlx::Result<Trato> {
    let mut t = base.begin().await?;
    let x = uno(&mut t, trato).await?;
    sqlx::query("UPDATE tratos SET en_arreglo = $2 WHERE id = $1").bind(trato).bind(si).execute(&mut *t).await?;
    mover(&mut t, &x, &x.estado, Quien::Dueno, Nota { nota: Some(if si { "Todavía lo están arreglando" } else { "Ya está listo para entregarlo" }), ..Default::default() }).await?;
    listo(t, trato).await
}

/// Se lo llevó. Debiendo no se puede, sin excepción; con los papeles aparte y pendientes, tampoco.
pub async fn entregar(base: &PgPool, trato: i64) -> sqlx::Result<Hecho> {
    let mut t = base.begin().await?;
    let x = uno(&mut t, trato).await?;
    if let Some(m) = x.impide_entregar() {
        return Ok(Hecho::No(m));
    }
    if matches!(x.estado.as_str(), "entregado" | "cancelado") {
        return Ok(Hecho::No(format!("ya consta como {}", x.estado)));
    }
    mover(&mut t, &x, Estado::Entregado.texto(), Quien::Dueno, Nota::default()).await?;
    // Ya compró: no se le vuelve a preguntar si sigue buscando.
    sqlx::query("UPDATE tratos SET en_arreglo = false WHERE id = $1").bind(trato).execute(&mut *t).await?;
    sqlx::query(
        "UPDATE contactos k SET etapa = 'vendido', ficha_version = ficha_version + 1 FROM conversaciones c
         WHERE c.id = $1 AND NOT c.de_prueba AND k.empresa_id = c.empresa_id AND k.id = c.contacto_id AND k.etapa IS DISTINCT FROM 'vendido'",
    )
    .bind(x.conversacion)
    .execute(&mut *t)
    .await?;
    Ok(Hecho::Listo(listo(t, trato).await?, vec![]))
}

async fn terminar(t: &mut PgConnection, trato: i64, quien: Quien, motivo: &str) -> sqlx::Result<()> {
    let x = uno(t, trato).await?;
    if matches!(x.estado.as_str(), "entregado" | "cancelado") {
        return Ok(());
    }
    sqlx::query("UPDATE tratos SET motivo = left(nullif(trim($2), ''), 300) WHERE id = $1").bind(trato).bind(motivo).execute(&mut *t).await?;
    mover(t, &x, Estado::Cancelado.texto(), quien, Nota { nota: Some(motivo), ..Default::default() }).await
}

/// Se cayó. El vehículo queda libre, si no se vendió por otro lado; los comprobantes y el historial se conservan.
pub async fn cancelar(base: &PgPool, trato: i64, motivo: &str) -> sqlx::Result<Hecho> {
    let mut t = base.begin().await?;
    if uno(&mut t, trato).await?.estado == "entregado" {
        return Ok(Hecho::No("ya está entregado".into()));
    }
    terminar(&mut t, trato, Quien::Dueno, motivo).await?;
    Ok(Hecho::Listo(listo(t, trato).await?, vec![]))
}

/// El dueño lo abre desde su chat. `None`: ese vehículo lo tiene otro cliente.
pub async fn abrir_del_dueno(base: &PgPool, empresa: i64, conversacion: i64, n: &Nuevo) -> sqlx::Result<Option<i64>> {
    let mut t = base.begin().await?;
    let id = abrir(&mut t, empresa, conversacion, n, Quien::Dueno).await?;
    t.commit().await?;
    Ok(id)
}

/// Un comprobante del que el dueño todavía no se entera.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct PorContar {
    pub pago: i64,
    pub trato: i64,
    pub centavos: Option<i64>,
    pub ojo: Option<String>,
}

pub async fn por_contar(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<PorContar>> {
    sqlx::query_as(
        "SELECT p.id AS pago, p.trato_id AS trato, p.centavos, (SELECT m.nota FROM trato_movimientos m WHERE m.pago_id = p.id ORDER BY m.id LIMIT 1) AS ojo
         FROM trato_pagos p WHERE p.empresa_id = $1 AND p.estado = 'por_verificar' AND p.aviso IS NULL ORDER BY p.id LIMIT 20",
    )
    .bind(empresa)
    .fetch_all(base)
    .await
}

pub async fn contado(base: &PgPool, pago: i64, aviso: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE trato_pagos SET aviso = $2 WHERE id = $1 AND aviso IS NULL").bind(pago).bind(aviso).execute(base).await.map(|_| ())
}

/// De qué trato hablaba el aviso que el dueño citó, y cuánto decía ese comprobante.
pub async fn del_aviso(base: &PgPool, empresa: i64, aviso: &str) -> sqlx::Result<Option<(i64, Option<i64>)>> {
    sqlx::query_as("SELECT trato_id, centavos FROM trato_pagos WHERE empresa_id = $1 AND aviso = $2").bind(empresa).bind(aviso).fetch_optional(base).await
}

/// Ese número de comprobante ya se había mandado, en cualquier trato.
pub async fn repetido(base: &PgPool, empresa: i64, numero: &str, mensaje: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM trato_pagos WHERE empresa_id = $1 AND numero = $2 AND mensaje_id IS DISTINCT FROM $3)")
        .bind(empresa)
        .bind(numero)
        .bind(mensaje)
        .fetch_one(base)
        .await
}

/// Una foto o un archivo que mandó un cliente.
#[derive(Debug, Clone, Default, PartialEq, Eq, FromRow)]
pub struct Imagen {
    pub mensaje: i64,
    /// El trato en el que ya quedó registrada como comprobante.
    pub trato: Option<i64>,
    /// Lo que dice, ya leída. `None`: todavía no se ha mirado, o no se pudo.
    pub letras: Option<String>,
    /// Segundos desde 1970.
    pub fecha: i64,
}

/// Las de esa conversación en los últimos tres días, de la más nueva a la más vieja.
pub async fn imagenes(base: &PgPool, conversacion: i64) -> sqlx::Result<Vec<Imagen>> {
    sqlx::query_as(
        "SELECT m.id AS mensaje, p.trato_id AS trato, a.letras, coalesce(extract(epoch FROM m.enviado_en)::bigint, 0) AS fecha
         FROM mensajes m LEFT JOIN archivos a ON a.mensaje_id = m.id LEFT JOIN trato_pagos p ON p.mensaje_id = m.id
         WHERE m.conversacion_id = $1 AND NOT m.propio AND m.tipo IN ('imagen', 'documento') AND m.eliminado_en IS NULL AND m.enviado_en > now() - interval '3 days'
           -- Una foto nuestra que devuelve no es suya.
           AND NOT EXISTS (SELECT 1 FROM archivos z JOIN mensajes q ON q.id = z.mensaje_id WHERE z.empresa_id = m.empresa_id AND z.sha256 = a.sha256 AND q.propio)
         ORDER BY m.enviado_en DESC, m.id DESC LIMIT 12",
    )
    .bind(conversacion)
    .fetch_all(base)
    .await
}

/// Las que faltan por mirar de esa conversación: el mensaje y dónde está el archivo.
pub async fn por_mirar(base: &PgPool, conversacion: i64) -> sqlx::Result<Vec<(i64, Option<String>)>> {
    sqlx::query_as(
        "SELECT a.id, CASE WHEN a.estado = 'disponible' THEN a.ruta END FROM mensajes m JOIN archivos a ON a.mensaje_id = m.id
         WHERE m.conversacion_id = $1 AND NOT m.propio AND m.tipo = 'imagen' AND m.eliminado_en IS NULL AND a.letras IS NULL AND a.estado <> 'no_recuperable' AND m.enviado_en > now() - interval '1 day'
           AND NOT EXISTS (SELECT 1 FROM archivos z JOIN mensajes q ON q.id = z.mensaje_id WHERE z.empresa_id = m.empresa_id AND z.sha256 = a.sha256 AND q.propio)
         ORDER BY m.id LIMIT 12",
    )
    .bind(conversacion)
    .fetch_all(base)
    .await
}

/// Las que mandó hace días y nadie ha leído: para encontrar el comprobante de una transferencia que el dueño nombra.
pub async fn sin_mirar(base: &PgPool, conversacion: i64) -> sqlx::Result<Vec<(i64, String)>> {
    sqlx::query_as(
        "SELECT a.id, a.ruta FROM mensajes m JOIN archivos a ON a.mensaje_id = m.id WHERE m.conversacion_id = $1 AND NOT m.propio AND m.tipo = 'imagen' AND m.eliminado_en IS NULL
           AND a.letras IS NULL AND a.estado = 'disponible' AND a.ruta IS NOT NULL AND m.enviado_en > now() - interval '90 days' ORDER BY m.id DESC LIMIT 30",
    )
    .bind(conversacion)
    .fetch_all(base)
    .await
}

/// Las leídas de esa conversación que no son de ningún pago, de la más nueva a la más vieja.
pub async fn guardadas(base: &PgPool, conversacion: i64) -> sqlx::Result<Vec<Imagen>> {
    sqlx::query_as(
        "SELECT m.id AS mensaje, NULL::bigint AS trato, a.letras, coalesce(extract(epoch FROM m.enviado_en)::bigint, 0) AS fecha FROM mensajes m JOIN archivos a ON a.mensaje_id = m.id
         WHERE m.conversacion_id = $1 AND NOT m.propio AND a.letras <> '' AND NOT EXISTS (SELECT 1 FROM trato_pagos p WHERE p.mensaje_id = m.id) AND m.enviado_en > now() - interval '90 days'
         ORDER BY m.enviado_en DESC, m.id DESC LIMIT 60",
    )
    .bind(conversacion)
    .fetch_all(base)
    .await
}

/// Una foto que mandó quien tiene un trato abierto, y que nadie registró: lo atendía una persona, o Órbita esperaba ayuda.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct PorRecoger {
    pub trato: i64,
    pub conversacion: i64,
    pub mensaje: i64,
    pub letras: Option<String>,
}

/// Solo de quien tiene un único trato: con dos no se adivina de cuál es. Pasados dos minutos: antes le toca a la respuesta.
pub async fn por_recoger(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<PorRecoger>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT t.id AS trato, t.conversacion_id AS conversacion, m.id AS mensaje, a.letras FROM tratos t JOIN mensajes m ON m.conversacion_id = t.conversacion_id JOIN archivos a ON a.mensaje_id = m.id
         WHERE t.empresa_id = $1 AND t.{ABIERTO} AND NOT m.propio AND m.tipo = 'imagen' AND m.eliminado_en IS NULL AND a.estado = 'disponible' AND a.letras IS DISTINCT FROM ''
           AND m.recibido_en BETWEEN greatest(t.creado_en, now() - interval '3 days') AND now() - interval '2 minutes'
           AND NOT EXISTS (SELECT 1 FROM tratos o WHERE o.conversacion_id = t.conversacion_id AND o.id <> t.id AND o.{ABIERTO})
           AND NOT EXISTS (SELECT 1 FROM trato_pagos p WHERE p.mensaje_id = m.id) ORDER BY m.id LIMIT 20"
    )))
    .bind(empresa)
    .fetch_all(base)
    .await
}

pub async fn recoger(base: &PgPool, trato: i64, c: &Comprobante) -> sqlx::Result<()> {
    let mut t = base.begin().await?;
    guardar_comprobante(&mut t, trato, c).await?;
    listo(t, trato).await.map(|_| ())
}

/// Pidió apartarlo hace un día y no ha mandado nada, o mandó el comprobante hace tres horas y el dueño no ha dicho si llegó.
pub async fn quietos(base: &PgPool, empresa: i64) -> sqlx::Result<Vec<Trato>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{LEER} WHERE t.empresa_id = $1 AND NOT t.prueba AND (t.estado = 'reserva_pedida' AND t.movido_en < now() - interval '1 day' OR t.estado = 'por_verificar' AND t.movido_en < now() - interval '3 hours') ORDER BY t.id LIMIT 20")))
        .bind(empresa)
        .fetch_all(base)
        .await
}

/// Cuánto se dio por recibido con esa foto.
pub async fn de_esa_foto(base: &PgPool, mensaje: i64) -> sqlx::Result<Option<i64>> {
    Ok(sqlx::query_scalar::<_, Option<i64>>("SELECT centavos FROM trato_pagos WHERE mensaje_id = $1").bind(mensaje).fetch_optional(base).await?.flatten())
}

pub async fn mirada(base: &PgPool, archivo: i64, letras: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE archivos SET letras = left($2, 4000) WHERE id = $1").bind(archivo).bind(letras.replace('\0', "")).execute(base).await.map(|_| ())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn t(precio: Option<i32>, recibido: i64, por_verificar: i64, incluidos: bool, pagados: bool) -> Trato {
        Trato { precio, recibido, por_verificar, papeles_incluidos: incluidos, papeles_pagados: pagados, ..Default::default() }
    }

    #[test]
    fn cada_cosa_en_su_estado() {
        for (x, es) in [
            (t(None, 0, 0, false, false), Estado::ReservaPedida),
            (t(Some(1100), 0, 1, true, false), Estado::PorVerificar),
            // Con saldo y otro comprobante esperando, primero se mira ese.
            (t(Some(1100), 70_000, 1, true, false), Estado::PorVerificar),
            (t(None, 30_000, 0, false, false), Estado::Pagado),
            (t(Some(1100), 70_000, 0, true, false), Estado::SaldoPendiente),
            (t(Some(1100), 110_000, 0, false, false), Estado::PapelesPendientes),
            (t(Some(1100), 110_000, 0, false, true), Estado::PapelesPagados),
            // Incluidos: nacen resueltos.
            (t(Some(1100), 110_000, 0, true, false), Estado::PapelesPagados),
        ] {
            assert_eq!(x.le_toca(), es, "{x:?}");
        }
    }

    #[test]
    fn debiendo_o_sin_papeles_no_se_entrega() {
        let no = |x: Trato, dice: &str| assert!(x.impide_entregar().is_some_and(|m| m.contains(dice)), "{x:?}: {:?}", x.impide_entregar());
        no(t(Some(1100), 70_000, 0, true, false), "todavía debe $400");
        no(t(Some(1100), 110_000, 0, false, false), "faltan los papeles");
        no(t(Some(1100), 70_000, 1, true, false), "todavía debe $400 y tiene un comprobante que no has verificado");
        assert_eq!(t(Some(1100), 110_000, 1, true, false).impide_entregar(), None, "con los papeles incluidos solo lo bloquea el saldo");
        no(t(None, 70_000, 0, true, false), "en cuánto quedaron");
        assert_eq!(t(Some(1100), 110_000, 0, true, false).impide_entregar(), None);
        assert_eq!(t(Some(1100), 110_000, 0, false, true).impide_entregar(), None);
    }

    #[test]
    fn escribe_el_dinero_como_aqui() {
        assert_eq!([dinero(40_000), dinero(125_050), dinero(110_000), dinero(41), dinero(12_345_600)], ["400", "1.250,50", "1.100", "0,41", "123.456"]);
    }
}
