//! Llena una base VACÍA con una empresa, personas y mensajes inventados, para ver y probar la interfaz.
//!   demostracion                         Clave de las tres cuentas: «clave de ejemplo»
//!   demostracion conexion conectada|caida  Cambia el estado del número de ejemplo
//!   demostracion canal acepta|rechaza   Finge el canal para lo que hay en la cola. No envía nada a nadie
//!   demostracion archivo                Finge que llegó lo que alguien pidió descargar
//!   demostracion vincular acepta|rechaza Finge el conector: toma el pedido, muestra un QR y un código inventados y termina
//!   demostracion trato CONVERSACION      Ese cliente reservó un vehículo y espera que se verifique un pago
//!   demostracion mensaje CONVERSACION    Simula mensajes recibidos: uno por cada línea de la entrada estándar

use orbita_datos::archivos::{self, Adjunto};
use orbita_datos::conexiones::{self, Estado};
use orbita_datos::contactos::{Alias, conversacion_individual};
use orbita_datos::grupos;
use orbita_datos::envios::{self, Tropiezo};
use orbita_datos::mensajes::{self, Identidad, Nuevo, Origen};
use orbita_datos::tratos;
use orbita_datos::sqlx::{self, PgPool};
use orbita_datos::vinculacion::{self, Clave};
use orbita_datos::{migrar, respuestas, sesiones, voz};
use orbita_servidor::acceso;

type Resultado<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

const NOMBRES: [&str; 12] = [
    "Lucía Benítez", "Marcos Duarte", "Sofía Ñandutí", "Tomás Ayala", "Elena Vera", "José Aquino", "Paula Ríos",
    "Andrés Cáceres", "Rosa Giménez", "Diego Martínez de la Fuente y Villalba", "Carla Ortiz", "Iván Rojas",
];

const CHARLA: [(&str, bool); 10] = [
    ("Hola, buenas tardes 👋", false),
    ("¿Tienen disponible el modelo de mesa redonda?", false),
    ("¡Hola! Sí, queda en roble y en blanco.", true),
    ("¿Cuánto sale con envío?", false),
    ("Te paso el detalle:\n• Mesa redonda de roble\n• Entrega en 48 horas", true),
    ("Perfecto, lo consulto en casa y te confirmo.", false),
    ("Claro, sin apuro. Cualquier duda me escribes.", true),
    ("Una pregunta más: ¿la superficie resiste el calor o conviene usar siempre un protector? Es para una familia con \
      niños y la usaríamos todos los días, también para cocinar.", false),
    ("Mira esta referencia: https://ejemplo.invalid/catalogo/mesas/roble-redonda-ciento-veinte-centimetros", true),
    ("Gracias 🙌", false),
];

fn nuevo(id: String, n: usize, autor: &str, en: i64) -> Nuevo {
    let (texto, propio) = CHARLA[n % CHARLA.len()];
    let (tipo, texto) = match n % 23 {
        11 => ("imagen", Some("Así queda en el comedor".to_owned())),
        17 => ("audio", None),
        _ => ("texto", Some(texto.to_owned())),
    };
    Nuevo {
        identidad: Identidad::Externa(id),
        autor: if propio { String::new() } else { autor.into() },
        propio,
        tipo: tipo.into(),
        texto,
        enviado_en: Some(en),
    }
}

async fn llenar(b: &PgPool) -> Resultado<()> {
    let clave = acceso::cifrar("clave de ejemplo")?;
    let empresa = sesiones::crear_empresa(b, "Empresa inventada", "Dueña de ejemplo", "duena@ejemplo", &clave).await?;
    let mut vendedores = vec![];
    for (nombre, correo) in [("Vende Uno", "uno@ejemplo"), ("Vende Dos", "dos@ejemplo")] {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO usuarios (empresa_id, nombre, correo, clave_hash, rol) VALUES ($1, $2, $3, $4, 'vendedor')
             RETURNING id",
        )
        .bind(empresa)
        .bind(nombre)
        .bind(correo)
        .bind(&clave)
        .fetch_one(b)
        .await?;
        vendedores.push(id);
    }
    let conexion: i64 = sqlx::query_scalar(
        "INSERT INTO conexiones (empresa_id, canal, nombre, estado, latido_en)
         VALUES ($1, 'whatsapp', 'Ejemplo', 'conectada', 'infinity') RETURNING id",
    )
    .bind(empresa)
    .fetch_one(b)
    .await?;
    let ahora: i64 = sqlx::query_scalar("SELECT extract(epoch FROM now())::bigint").fetch_one(b).await?;
    let respuestas = [
        ("precio", "La mesa redonda está en $380 con la entrega incluida."),
        ("precio", "Son $380, y el precio ya incluye la entrega en la ciudad."),
        ("negociable", "Pagando en efectivo lo conversamos."),
        ("ubicacion", "Estamos en la calle inventada 123."),
    ]
    .map(|(t, x)| (t.to_owned(), x.to_owned()));
    respuestas::importar(b, empresa, &respuestas).await?;

    sqlx::query(
        "INSERT INTO vehiculos (empresa_id, nombre, anio, precio, kilometraje, color, transmision, combustible, detalle, estado) VALUES
           ($1, 'Marca Cometa GT', 2016, 8900, '78000', 'Azul', 'Manual', 'Gasolina', 'Llantas nuevas', 'disponible'),
           ($1, 'Marca Lucero', 2012, 4300, '121000', 'Gris', 'Manual', 'Gasolina', NULL, 'disponible'),
           ($1, 'Marca Nébula 4x4', 2019, 21500, '45000', 'Blanco', 'Automática', 'Diésel', NULL, 'vendido')",
    )
    .bind(empresa)
    .execute(b)
    .await?;

    for i in 0..260usize {
        // Prefijo 999: no es de ningún país, así que no puede ser el teléfono de nadie.
        let telefono = format!("999000{:06}", 1000 + i * 37);
        let chat = format!("{telefono}@s.whatsapp.net");
        let alias = [Alias { tipo: "telefono".into(), valor: telefono }];
        // Una de cada siete no tiene nombre, como pasa con los clientes nuevos.
        let nombre = (i % 7 != 5).then(|| match i / NOMBRES.len() {
            0 => NOMBRES[i].to_owned(),
            v => format!("{} {}", NOMBRES[i % NOMBRES.len()], v + 1),
        });
        let c = conversacion_individual(b, empresa, conexion, &chat, &alias, nombre.as_deref()).await?.conversacion;
        let (cuantos, paso) = if i == 0 { (400, 4 * 3600) } else { (1 + i % 12, 900) };
        let fin = ahora - 60 - (i as i64) * (i as i64) * 400;
        let lote: Vec<_> =
            (0..cuantos).map(|n| nuevo(format!("M{n}"), n, "", fin - (cuantos - 1 - n) as i64 * paso)).collect();
        mensajes::guardar(b, empresa, c, Origen::Historial, &lote).await?;
        if i == 0 {
            adjuntar(b, empresa, c, &lote).await?;
        }
        let (estado, quien) = match i % 5 {
            0 | 1 => ("esperando", None),
            2 => ("atendiendo", Some(vendedores[i % 2])),
            _ => ("resuelta", Some(vendedores[i % 2])),
        };
        sqlx::query("UPDATE conversaciones SET estado = $2, responsable_id = $3 WHERE id = $1")
            .bind(c)
            .bind(estado)
            .bind(quien)
            .execute(b)
            .await?;
    }
    let g = mensajes::conversacion(b, empresa, conexion, "999000@g.us", true).await?;
    let lote: Vec<_> = (0..30)
        .map(|n| nuevo(format!("G{n}"), n, &format!("99900000{}@s.whatsapp.net", 1000 + n / 2 % 3), ahora - 9000 + n as i64 * 60))
        .collect();
    mensajes::guardar(b, empresa, g, Origen::Historial, &lote).await?;
    grupos::nombrar(b, empresa, conexion, &[("999000@g.us".into(), "Proveedores de madera".into())]).await?;
    sqlx::query("UPDATE mensajes SET eliminado_en = now() WHERE id_externo = 'M395'").execute(b).await?;
    Ok(())
}

/// Deja un archivo en la carpeta común, como el conector.
async fn entregar(b: &PgPool, id: i64, tipo: &str) -> Resultado<()> {
    let datos = if tipo == "audio" { pitido() } else { include_bytes!("../../../docs/capturas/telefono.webp").to_vec() };
    let carpeta = std::path::PathBuf::from(std::env::var("ORBITA_ARCHIVOS").map_err(|_| "Falta ORBITA_ARCHIVOS")?);
    std::fs::create_dir_all(&carpeta)?;
    std::fs::write(carpeta.join(tipo), &datos)?;
    Ok(archivos::listo(b, id, tipo, datos.len() as i64).await?)
}

/// Un segundo de tono, en WAV.
fn pitido() -> Vec<u8> {
    const N: u32 = 8000;
    let mut v = b"RIFF".to_vec();
    v.extend((36 + N).to_le_bytes());
    v.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    v.extend(N.to_le_bytes());
    v.extend(N.to_le_bytes());
    v.extend(b"\x01\0\x08\0data");
    v.extend(N.to_le_bytes());
    v.extend((0..N).map(|i| 128 + (i / 9 % 2) as u8 * 20));
    v
}

/// La última imagen queda sin bajar; la anterior y los audios ya están.
async fn adjuntar(b: &PgPool, empresa: i64, conversacion: i64, lote: &[Nuevo]) -> Resultado<()> {
    let con: Vec<_> = lote
        .iter()
        .filter(|m| m.tipo != "texto")
        .map(|m| {
            let mime = if m.tipo == "audio" { "audio/wav" } else { "image/webp" };
            let a = Adjunto {
                mime: Some(mime.into()),
                nombre: None,
                bytes: Some(31_000),
                sha256: vec![0; 32],
                ruta_canal: "/inventada".into(),
                clave: vec![0; 32],
                huella_canal: vec![0; 32],
                medida: (m.tipo == "imagen").then_some((390, 844)),
            };
            (m, a)
        })
        .collect();
    archivos::anotar(b, empresa, conversacion, &con).await?;
    let ultima = lote.iter().rposition(|m| m.tipo == "imagen").and_then(|i| match &lote[i].identidad {
        Identidad::Externa(x) => Some(x.clone()),
        _ => None,
    });
    let listos: Vec<(i64, String)> = sqlx::query_as(
        "SELECT a.id, m.tipo FROM archivos a JOIN mensajes m ON m.id = a.mensaje_id WHERE m.id_externo IS DISTINCT FROM $1",
    )
    .bind(ultima)
    .fetch_all(b)
    .await?;
    for (id, tipo) in listos {
        entregar(b, id, &tipo).await?;
    }
    // Uno bien oído y otro no tanto: cada uno se enseña de una forma.
    let audios: Vec<i64> = sqlx::query_scalar("SELECT a.id FROM archivos a JOIN mensajes m ON m.id = a.mensaje_id WHERE m.tipo = 'audio' ORDER BY a.id DESC LIMIT 2")
        .fetch_all(b)
        .await?;
    for (id, oido) in audios.into_iter().zip([("Buenas, quería saber si la mesa de roble la entregan armada.", 98), ("la mesa para el sábado", 41)]) {
        voz::anotar(b, id, Ok(oido)).await?;
    }
    Ok(())
}

async fn recibir(b: &PgPool, conversacion: i64) -> Resultado<()> {
    let empresa: i64 =
        sqlx::query_scalar("SELECT empresa_id FROM conversaciones WHERE id = $1").bind(conversacion).fetch_one(b).await?;
    for linea in std::io::stdin().lines() {
        let texto = linea?;
        let ahora: i64 = sqlx::query_scalar("SELECT extract(epoch FROM now())::bigint").fetch_one(b).await?;
        let m = Nuevo {
            identidad: Identidad::Externa(format!("V{texto}")),
            autor: String::new(),
            propio: false,
            tipo: "texto".into(),
            texto: Some(texto),
            enviado_en: Some(ahora),
        };
        mensajes::guardar(b, empresa, conversacion, Origen::EnVivo, &[m]).await?;
        println!("guardado");
    }
    Ok(())
}

/// Ese cliente reservó el segundo vehículo: ya se le confirmó un pago y mandó otro comprobante.
async fn reservar(b: &PgPool, conversacion: i64) -> Resultado<()> {
    let (empresa, vehiculo): (i64, i64) =
        sqlx::query_as("SELECT c.empresa_id, v.id FROM conversaciones c JOIN vehiculos v ON v.empresa_id = c.empresa_id AND v.nombre = 'Marca Lucero' WHERE c.id = $1").bind(conversacion).fetch_one(b).await?;
    let nuevo = tratos::Nuevo { vehiculo: Some(vehiculo), nombre: "Marca Lucero 2012".into(), precio: Some(4100), papeles_incluidos: true, dijo: "quiero reservarlo".into() };
    let id = tratos::abrir_del_dueno(b, empresa, conversacion, &nuevo).await?.ok_or("Ya está reservado")?;
    tratos::confirmar(b, id, &[tratos::Llego { centavos: Some(50_000), medio: Some("efectivo"), ..Default::default() }]).await?;
    let mensaje: i64 = sqlx::query_scalar("SELECT id FROM mensajes WHERE conversacion_id = $1 AND NOT propio ORDER BY id DESC LIMIT 1").bind(conversacion).fetch_one(b).await?;
    tratos::recoger(b, id, &tratos::Comprobante { mensaje, centavos: Some(30_000), numero: Some("55667788".into()), ojo: None }).await?;
    Ok(())
}

#[tokio::main]
async fn main() -> Resultado<()> {
    let url = std::env::var("ORBITA_BASE").map_err(|_| "Falta ORBITA_BASE")?;
    let b = PgPool::connect(&url).await?;
    migrar(&b).await?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [orden, c] = args.as_slice()
        && orden == "mensaje"
    {
        return recibir(&b, c.parse()?).await;
    }
    if let [orden, c] = args.as_slice()
        && orden == "trato"
    {
        return reservar(&b, c.parse()?).await;
    }
    if args == ["archivo"] {
        let p = archivos::siguiente(&b, 1, true).await?.ok_or("Nadie pidió un archivo")?;
        return entregar(&b, p.id, &p.tipo).await;
    }
    if let [orden, como] = args.as_slice()
        && orden == "canal"
    {
        let r = || if como == "acepta" { Ok(()) } else { Err(Tropiezo::Rechazado("Rechazo de ejemplo".into())) };
        for solo in [false, true] {
            while envios::despachar(&b, 1, solo, async |_| r()).await? {}
        }
        return Ok(());
    }
    if let [orden, como] = args.as_slice()
        && orden == "vincular"
    {
        let pausa = |ms| tokio::time::sleep(std::time::Duration::from_millis(ms));
        for _ in 0..100 {
            for (c, _) in conexiones::del_canal(&b, "whatsapp").await? {
                let Some(i) = vinculacion::tomar(&b, c).await? else { continue };
                vinculacion::publicar(&b, i.intento, Clave::Qr("2@un,codigo,inventado,que,no,sirve,para,entrar"), 60).await?;
                if i.telefono.is_some() {
                    vinculacion::publicar(&b, i.intento, Clave::Codigo("ABCD1234"), 160).await?;
                }
                pausa(4000).await;
                let r = if como == "acepta" { Ok(()) } else { Err("Rechazo de ejemplo") };
                return Ok(vinculacion::terminar(&b, i.intento, r).await?);
            }
            pausa(100).await;
        }
        return Err("Nadie pidió entrar".into());
    }
    if let [orden, como] = args.as_slice()
        && orden == "conexion"
    {
        let estado = if como == "caida" { Estado::Desconectada } else { Estado::Conectada };
        return Ok(conexiones::latir(&b, 1, estado, None).await?);
    }
    let empresas: i64 = sqlx::query_scalar("SELECT count(*) FROM empresas").fetch_one(&b).await?;
    if empresas > 0 {
        return Err("Esta base ya tiene datos: la demostración solo se carga en una vacía".into());
    }
    llenar(&b).await?;
    println!("Demostración cargada.");
    Ok(())
}
