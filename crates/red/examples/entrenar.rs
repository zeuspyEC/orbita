//! Entrena la red de fábrica y, si se le da un examen, dice cuánto entiende de mensajes que nunca vio.
//! Uso: entrenar [--examen ARCHIVO.json] [--guardar base.red] [--con-reales] [--ver] [ancho vueltas veces]

use orbita_red::ruido::Azar;
use orbita_red::semillas;
use orbita_red::{Ejemplo, Opciones, entrenar};

struct Real {
    texto: String,
    vale: Vec<String>,
    /// Las reglas no lo entendían.
    dificil: bool,
    mitad: bool,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let tras = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    let cifras: Vec<usize> = args.iter().filter_map(|a| a.parse().ok()).collect();
    let o = Opciones { ancho: cifras.first().copied().unwrap_or(48), vueltas: cifras.get(1).copied().unwrap_or(14), ..Default::default() };
    let veces = cifras.get(2).copied().unwrap_or(14);
    let reales: Vec<Real> = tras("--examen").map_or(vec![], |a| {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(a).expect("el examen")).expect("JSON");
        v.as_array().expect("lista").iter().enumerate().map(|(n, x)| Real {
            texto: x["t"].as_str().unwrap_or_default().to_owned(),
            vale: x["e"].as_array().map(|e| e.iter().filter_map(|e| e.as_str().map(str::to_owned)).collect()).unwrap_or_default(),
            dificil: x["a"].as_bool().unwrap_or(false),
            mitad: (n * 2_654_435_761) >> 7 & 1 == 0,
        }).collect()
    });
    let t = std::time::Instant::now();
    let mut a = Azar::nuevo(11);
    let mut v = semillas::ejemplos(semillas::DE_FABRICA, veces, &mut a);
    println!("{} frases, {} ejemplos", semillas::frases(semillas::DE_FABRICA).len(), v.len());
    if args.iter().any(|x| x == "--con-reales") {
        // Aprende de la mitad; el examen vale solo en la otra.
        for r in reales.iter().filter(|r| r.mitad) {
            v.extend(semillas::variar(&Ejemplo { texto: r.texto.clone(), tema: r.vale[0].clone(), peso: 1.5 }, 6, &mut a));
        }
    }
    let r = entrenar(&v, o);
    println!("{} temas · {:.1} s", r.temas().len(), t.elapsed().as_secs_f32());
    for (nombre, cuales) in [("mitad guía", true), ("mitad examen", false)] {
        let (mut bien, mut n) = (0, 0);
        let mut certezas: Vec<(f32, bool)> = vec![];
        for x in reales.iter().filter(|r| r.mitad == cuales && r.dificil && r.vale[0] != "nada") {
            let l = r.leer(&x.texto);
            let ok = x.vale.iter().any(|v| v == l[0].0);
            (bien, n) = (bien + usize::from(ok), n + 1);
            certezas.push((l[0].1, ok));
            if !ok && args.iter().any(|a| a == "--ver") && cuales {
                println!("  {:.2} {:>10} {:>10} | {}", l[0].1, l[0].0, x.vale[0], x.texto.chars().take(90).collect::<String>());
            }
        }
        if n > 0 {
            let con = |u: f32| { let v: Vec<_> = certezas.iter().filter(|c| c.0 >= u).collect(); format!("{}: {}/{}", u, v.iter().filter(|c| c.1).count(), v.len()) };
            println!("{nombre}: entiende {bien} de {n} ({:.1} %) · con certeza {} · {} · {} · {}", 100.0 * bien as f32 / n as f32, con(0.5), con(0.7), con(0.8), con(0.9));
        }
    }
    let (mut inventa, mut charla) = (0, 0);
    for x in reales.iter().filter(|r| r.vale[0] == "nada") {
        charla += 1;
        let l = r.leer(&x.texto);
        inventa += usize::from(l[0].0 != "nada" && l[0].1 >= 0.8);
    }
    println!("charla sin pedido: {inventa} de {charla} las toma por un pedido con 0.8");
    let faciles: Vec<bool> = reales.iter().filter(|r| !r.dificil).map(|x| x.vale.iter().any(|v| v == r.leer(&x.texto)[0].0)).collect();
    println!("los que las reglas ya entienden: coincide en {} de {}", faciles.iter().filter(|x| **x).count(), faciles.len());
    if let Some(d) = tras("--guardar") {
        std::fs::write(&d, r.guardar()).expect("guardar");
        println!("guardada en {d}: {} KB", std::fs::metadata(&d).map_or(0, |m| m.len() / 1024));
    }
}
