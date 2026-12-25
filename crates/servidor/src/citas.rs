//! La agenda de visitas: confirmarlas con un toque y anotar si el cliente vino. Recordárselas es parte del seguimiento
//! (`seguimiento.rs`).

use axum::Json;
use axum::extract::{Path, State};
use orbita_datos::catalogo::{self as vehiculos, Vehiculo};
use orbita_datos::citas::{self, Cita};
use orbita_datos::flujos;
use orbita_datos::sqlx::{self, PgPool};
use orbita_intenciones::cuando::{decir_dia, decir_hora};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Estado, Fallo, Yo, catalogo, flujos as motor, frases};

/// El texto para el cliente, con los datos de su visita. La primera versión que no pida un dato que falta.
async fn redactar(base: &PgPool, z: &Cita, clave: &str) -> sqlx::Result<Option<String>> {
    let a = flujos::ajustes(base, z.empresa).await?;
    let (hoy, _) = a.local(motor::ahora());
    let (dia, minuto) = a.local(z.para);
    // Sin hora, la frase que no la nombra; y si había dicho dos días, la que los nombra.
    let clave = match clave {
        "cita_recordatorio" if z.sin_hora && !z.otros.is_empty() => "cita_recordatorio_dos",
        "cita_recordatorio" if z.sin_hora => "cita_recordatorio_dia",
        "cita_confirmada" if z.sin_hora => "cita_abierta",
        c => c,
    };
    let cada_dia: Vec<String> = std::iter::once(z.para).chain(z.otros.iter().copied()).map(|p| decir_dia(a.local(p).0, hoy)).collect();
    let dias = motor::o_juntos(&cada_dia);
    let a_las = if z.sin_hora { String::new() } else { format!(" a las {}", decir_hora(minuto)) };
    let suyas = orbita_datos::frases::listar(base, z.empresa).await?;
    let v: Vec<Vehiculo> = vehiculos::listar(base, z.empresa).await?;
    // Si el suyo ya se vendió, no se lo nombra: «te espero para que veas el Corsa azul» sería mentirle, y decirle que se vendió es perder la visita (dueño, 24-dic).
    let uno = z.vehiculo.and_then(|id| v.iter().find(|x| x.id == id && x.estado == "disponible"));
    let texto = frases::de(clave, &suyas)
        .split("\n---")
        .map(|t| {
            let t = t.trim().replace("{trato}", "").replace("{dias}", &dias).replace("{dia}", &decir_dia(dia, hoy)).replace("{a_las}", &a_las).replace("{hora}", &decir_hora(minuto));
            match uno {
                Some(x) => t.replace("{el_vehiculo}", &catalogo::hablado(x)),
                // Sin saber cuál viene a ver, la frase termina antes.
                None => t.replace(" para que veas {el_vehiculo}", ""),
            }
        })
        .find(|t| !t.is_empty() && !t.contains("{el_vehiculo}"));
    let Some(t) = texto else { return Ok(None) };
    let historia = flujos::historia(base, z.conversacion).await?;
    motor::completar(base, z.empresa, Some(z.conversacion), &t, &historia, a.zona).await.map(Some)
}

/// Lo que se le diría de la visita que tiene por delante.
pub(crate) async fn vigente_con_texto(base: &PgPool, conversacion: i64, clave: &str) -> sqlx::Result<Option<String>> {
    match citas::vigente(base, conversacion).await? {
        Some(z) => redactar(base, &z, clave).await,
        None => Ok(None),
    }
}

/// Cada idea en su mensaje, con un identificador que no cambia: pulsar dos veces no lo manda dos veces.
fn partido(texto: &str, semilla: &str) -> Vec<(String, String)> {
    motor::en_piezas(texto, vec![]).into_iter().enumerate().map(|(n, p)| (motor::externo(&format!("{semilla}:{n}")), p.0)).collect()
}

fn visible(z: &Cita, v: &[Vehiculo]) -> Value {
    json!({ "id": z.id, "conversacion": z.conversacion, "cliente": z.cliente, "para": z.para * 1000, "estado": z.estado, "sinHora": z.sin_hora, "otros": z.otros.iter().map(|x| x * 1000).collect::<Vec<_>>(),
            "vehiculo": z.vehiculo.and_then(|id| v.iter().find(|x| x.id == id)).map(catalogo::corto) })
}

pub(crate) async fn ver(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    let v = vehiculos::listar(&e.0.base, yo.persona.empresa).await?;
    let lista = citas::listar(&e.0.base, &yo.persona).await?;
    Ok(Json(json!(lista.iter().map(|z| visible(z, &v)).collect::<Vec<_>>())))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Movida {
    estado: String,
    /// Escribirle al cliente.
    avisar: bool,
}

pub(crate) async fn mover(State(e): State<Estado>, yo: Yo, Path(id): Path<i64>, Json(d): Json<Movida>) -> Result<Json<Value>, Fallo> {
    if !citas::ESTADOS.contains(&d.estado.as_str()) {
        return Err(Fallo::Invalido("Ese estado no existe"));
    }
    let b = &e.0.base;
    let z = citas::mover(b, &yo.persona, id, &d.estado).await?.ok_or(Fallo::NoExiste)?;
    let clave = match d.estado.as_str() {
        "confirmada" => Some("cita_confirmada"),
        "no_vino" => Some("cita_no_vino"),
        _ => None,
    };
    if let Some(clave) = clave.filter(|_| d.avisar)
        && let Some(t) = redactar(b, &z, clave).await?
    {
        citas::avisar(b, &yo.persona, &z, &partido(&t, &format!("{clave}:{}:{}", z.id, z.para))).await?.map_err(Fallo::Invalido)?;
    }
    ver(State(e), yo).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Escrita {
    conversacion: i64,
    /// Milisegundos desde 1970.
    para: i64,
    vehiculo: Option<i64>,
    avisar: bool,
    #[serde(default)]
    sin_hora: bool,
    /// Otros días en que tal vez venga.
    #[serde(default)]
    otros: Vec<i64>,
}

pub(crate) async fn anotar(State(e): State<Estado>, yo: Yo, Json(d): Json<Escrita>) -> Result<Json<Value>, Fallo> {
    let b = &e.0.base;
    let ahora = motor::ahora();
    let a = flujos::ajustes(b, yo.persona.empresa).await?;
    // Sin hora, vale hasta que se deja de recibir ese día.
    let al = |ms: i64| if d.sin_hora { a.instante(a.local(ms / 1000).0, a.citas_hasta) } else { ms / 1000 };
    let mut dias: Vec<i64> = std::iter::once(d.para).chain(d.otros.iter().copied()).map(al).collect();
    dias.sort_unstable();
    dias.dedup();
    if dias.len() > 5 || !dias.iter().all(|x| (ahora - 3600..ahora + 366 * 86_400).contains(x)) {
        return Err(Fallo::Invalido("Elige un día que todavía no pasó"));
    }
    if let Some(id) = d.vehiculo
        && !vehiculos::listar(b, yo.persona.empresa).await?.iter().any(|v| v.id == id)
    {
        return Err(Fallo::Invalido("Ese vehículo no está en tu catálogo"));
    }
    let z = citas::anotar(b, &yo.persona, d.conversacion, &citas::Nueva { vehiculo: d.vehiculo, para: dias[0], confirmada: true, sin_hora: d.sin_hora, otros: dias[1..].to_vec() }).await?.ok_or(Fallo::NoExiste)?;
    if d.avisar
        && let Some(t) = redactar(b, &z, "cita_confirmada").await?
    {
        citas::avisar(b, &yo.persona, &z, &partido(&t, &format!("cita_confirmada:{}:{}", z.id, z.para))).await?.map_err(Fallo::Invalido)?;
    }
    ver(State(e), yo).await
}
