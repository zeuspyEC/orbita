//! Entrena la red de fábrica y, si se le da un examen, dice cuánto entiende de mensajes que nunca vio.
//! `--ciego ARCHIVO`: mensajes escritos aparte, por tema, que nunca se estudian. `--sin-lecciones`: solo las semillas, para comparar.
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

/// Los que se contestan igual valen lo mismo: «¿lo prueba?» es una visita, y «voy el sábado» también.
fn vale(debia: &str, dijo: &str) -> bool {
    const IGUALES: [&[&str]; 13] = [
        &["visita", "dia", "prueba", "viene"], &["catalogo", "tipo"], &["negociable", "oferta"], &["precio", "disponible", "interes"], &["credito", "contado"], &["dato", "tecnico"], &["viaje", "terminal"], &["mira", "despues"],
        &["aplaza", "trabaja", "despues"], &["ubicacion", "terminal"], &["estado", "dano"], &["fotos", "interior"], &["consejo", "tipo"],
    ];
    debia == dijo || IGUALES.iter().any(|g| g.contains(&debia) && g.contains(&dijo))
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
    let solo_semillas = args.iter().any(|x| x == "--sin-lecciones");
    let mut v = if solo_semillas { semillas::ejemplos(semillas::DE_FABRICA, veces, &mut a) } else { semillas::todo(veces, &mut a) };
    println!("{} frases, {} ejemplos", semillas::frases(semillas::DE_FABRICA).len() + if solo_semillas { 0 } else { semillas::frases(semillas::LECCIONES).len() }, v.len());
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
            let ok = x.vale.iter().any(|v| vale(v, l[0].0));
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
    if let Some(f) = tras("--ciego") {
        let t = std::fs::read_to_string(f).expect("el examen ciego");
        let (mut n, mut exacto, mut sirve, mut segura, mut mal_segura) = (0, 0, 0, 0, 0);
        for (tema, frase) in semillas::frases(&t) {
            let l = r.leer(&orbita_intenciones::normalizar(frase));
            n += 1;
            exacto += usize::from(l[0].0 == tema);
            sirve += usize::from(vale(tema, l[0].0));
            segura += usize::from(l[0].1 >= 0.8);
            mal_segura += usize::from(l[0].1 >= 0.8 && !vale(tema, l[0].0));
            if args.iter().any(|a| a == "--ver") && !vale(tema, l[0].0) {
                println!("  {:.2} {:>10} era {:>10} | {frase}", l[0].1, l[0].0, tema);
            }
        }
        println!("examen ciego: {exacto} de {n} exactos ({:.0} %) · {sirve} contestan lo mismo ({:.0} %) · segura en {segura}, y de esas se equivoca en {mal_segura}", 100.0 * exacto as f32 / n as f32, 100.0 * sirve as f32 / n as f32);
    }
    // Las dos juntas, como en el programa: la de siempre manda si entiende; esta llena lo demás.
    if let Some(f) = tras("--con") {
        let antes = orbita_red::Red::abrir(&std::fs::read(f).expect("la de siempre")).expect("una red");
        let juntas = |t: &str| {
            let (a, b) = (antes.leer(t), r.leer(t));
            let de = if a[0].1 >= 0.5 || b[0].1 < 0.5 { &a } else { &b };
            (de[0].0.to_owned(), de[0].1)
        };
        let mide = |nombre: &str, v: Vec<(String, Vec<String>)>| {
            let (mut solas, mut dos, mut mal, mut mal_dos) = (0, 0, 0, 0);
            for (t, debia) in &v {
                let (a, (tema, certeza)) = (antes.leer(t), juntas(t));
                let (ok, ok_dos) = (debia.iter().any(|d| vale(d, a[0].0)), debia.iter().any(|d| vale(d, &tema)));
                // Lo que cuenta es lo que hace: con menos de 0,5 no contesta.
                solas += usize::from(ok && a[0].1 >= 0.5);
                mal += usize::from(!ok && a[0].1 >= 0.5);
                dos += usize::from(ok_dos && certeza >= 0.5);
                mal_dos += usize::from(!ok_dos && certeza >= 0.5);
            }
            println!("{nombre} ({}): la de siempre acierta {solas} y se equivoca en {mal}; las dos juntas aciertan {dos} y se equivocan en {mal_dos}", v.len());
        };
        mide("reales difíciles", reales.iter().filter(|x| x.dificil && x.vale[0] != "nada").map(|x| (x.texto.clone(), x.vale.clone())).collect());
        if let Some(c) = tras("--ciego") {
            let t = std::fs::read_to_string(c).expect("el examen ciego");
            mide("examen ciego", semillas::frases(&t).into_iter().map(|(tema, f)| (orbita_intenciones::normalizar(f), vec![tema.to_owned()])).collect());
        }
    }
    if let Some(d) = tras("--guardar") {
        std::fs::write(&d, r.guardar()).expect("guardar");
        println!("guardada en {d}: {} KB", std::fs::metadata(&d).map_or(0, |m| m.len() / 1024));
    }
}
