//! Uso: ORBITA_BASE=… orbita-dataset CARPETA [--nunca ARCHIVO.json[l]]…
//! Solo lee la base. Escribe `estudio.jsonl` y `examen.jsonl` en dos carpetas de CARPETA, que no puede estar dentro del repositorio, y dice los números:
//! - `redactar`: para aprender cómo habla el dueño. Se reparte solo por charla: los exámenes de siempre no miden el estilo.
//! - `entender`: para aprender qué pide el cliente. Además, un turno que lleve una frase de `--nunca` no se estudia, sea de la charla que sea.

use orbita_dataset::{Autor, Turno, frases_de, nunca_estudiar, turnos};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

type Falla = Box<dyn std::error::Error>;

fn escribir(ruta: &std::path::Path, v: &[&Turno]) -> std::io::Result<()> {
    let mut f = std::io::BufWriter::new(std::fs::File::create(ruta)?);
    for t in v {
        let antes: Vec<_> = t.antes.iter().map(|(a, x)| serde_json::json!({ "de": a.nombre(), "t": x })).collect();
        let l = serde_json::json!({ "chat": t.chat, "antes": antes, "cliente": t.cliente, "de": t.autor.nombre(), "respuesta": t.respuesta, "tardo": t.tardo });
        writeln!(f, "{l}")?;
    }
    f.flush()
}

fn guardar(carpeta: &std::path::Path, para: &str, v: &[Turno]) -> Result<(), Falla> {
    let d = carpeta.join(para);
    std::fs::create_dir_all(&d)?;
    let (examen, estudio): (Vec<&Turno>, Vec<&Turno>) = v.iter().partition(|t| t.examen);
    for (nombre, v) in [("estudio", estudio), ("examen", examen)] {
        escribir(&d.join(format!("{nombre}.jsonl")), &v)?;
        let mut n: BTreeMap<&str, (usize, BTreeSet<i64>)> = BTreeMap::new();
        for t in v {
            let x = n.entry(t.autor.nombre()).or_default();
            x.0 += 1;
            x.1.insert(t.chat);
        }
        for (autor, (turnos, charlas)) in n {
            println!("{para}/{nombre}: {autor} {turnos} turnos en {} charlas", charlas.len());
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Falla> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let carpeta = std::path::PathBuf::from(args.first().filter(|a| !a.starts_with("--")).ok_or("Falta la carpeta de salida")?);
    std::fs::create_dir_all(&carpeta)?;
    let carpeta = carpeta.canonicalize()?;
    if carpeta.ancestors().any(|c| c.join(".git").exists()) {
        return Err("Esa carpeta está dentro de un repositorio, y esto lleva conversaciones reales".into());
    }
    let mut nunca = vec![];
    for (i, _) in args.iter().enumerate().filter(|(_, a)| *a == "--nunca") {
        let ruta = args.get(i + 1).ok_or("--nunca pide un archivo")?;
        let antes = nunca.len();
        nunca.extend(frases_de(&std::fs::read_to_string(ruta)?)?);
        if nunca.len() == antes {
            return Err(format!("{ruta} no trae ninguna frase: no se sabe qué hay que dejar fuera").into());
        }
    }
    let url = std::env::var("ORBITA_BASE").map_err(|_| "Falta ORBITA_BASE")?;
    let base = sqlx::PgPool::connect(&url).await?;
    let dichos = orbita_dataset::de_la_base(orbita_datos::aprender::para_estudiar(&base).await?);
    let mut v = turnos(&dichos);
    println!("{} mensajes, {} turnos", dichos.len(), v.len());
    guardar(&carpeta, "redactar", &v)?;
    println!("{} pasan al examen por estar en uno anterior", nunca_estudiar(&mut v, &nunca));
    guardar(&carpeta, "entender", &v)?;
    if !turnos(&dichos).iter().any(|t| !t.examen && t.autor == Autor::Dueno) {
        return Err("No hay ningún turno del dueño para estudiar".into());
    }
    Ok(())
}
