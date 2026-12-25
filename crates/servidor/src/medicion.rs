//! La nota de cada cinco días (dueño, 23-dic): los números de siempre puestos de 0 a 100, al lado de los cinco días de antes, con la lista de lo
//! que falló para corregirlo. Todo queda en esta PC, junto a lo demás del cerebro; al dueño se le cuenta en su chat.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use orbita_datos::cerebro::{self, Fallo};
use orbita_datos::sqlx::{self, PgPool};
use orbita_intenciones::cuando::fecha;
use serde_json::{Value, json};

use crate::cerebro::medir_dias;
use crate::flujos::{self as motor, Negocio};

/// Cada cuántos días se mide.
const CADA: i64 = 5;
/// La meta del dueño: de cada cien que escriben, cuántos quedan en venir.
const META: i64 = 83;
/// Cuántos fallos se escriben uno por uno: los que alcanza a corregir una persona de una sentada.
const LISTA: usize = 60;

/// Una cosa que se mide: cuántas veces salió bien, de cuántas.
struct Nota {
    que: &'static str,
    bien: i64,
    de: i64,
}

impl Nota {
    /// De 0 a 100. Sin nada que medir, no hay nota.
    fn vale(&self) -> Option<i64> {
        (self.de > 0).then(|| 100 * self.bien.clamp(0, self.de) / self.de)
    }
}

fn numero(d: &Value, ruta: &str) -> i64 {
    d.pointer(ruta).and_then(Value::as_i64).unwrap_or(0)
}

/// Siempre las mismas seis, para poder comparar.
fn notas(d: &Value) -> [Nota; 6] {
    let n = |ruta: &str| numero(d, ruta);
    let (piden, solas) = (n("/piden"), n("/orbita/respuestas"));
    [
        Nota { que: "Contesta sola", bien: solas, de: piden },
        Nota { que: "Nadie se queda sin respuesta", bien: piden - n("/sin_respuesta"), de: piden },
        Nota { que: "Entiende lo que le piden", bien: piden - n("/no_entendio") - n("/callo_de_mas"), de: piden },
        Nota { que: "Contesta a tiempo", bien: piden - n("/demoras"), de: piden },
        Nota { que: "No hace falta completarla", bien: solas - n("/corregidas"), de: solas },
        Nota { que: "Le siguen conversando", bien: n("/orbita/siguieron"), de: solas },
    ]
}

/// La nota entera: el promedio de las que se pudieron medir.
fn promedio(v: &[Nota]) -> Option<i64> {
    let v: Vec<i64> = v.iter().filter_map(Nota::vale).collect();
    (!v.is_empty()).then(|| v.iter().sum::<i64>() / v.len() as i64)
}

fn clase(c: &str) -> &str {
    match c {
        "no_entendio" => "No entendió",
        "no_contesto_eso" => "Tenía qué decir y calló",
        "demora" => "Tardó más de diez minutos",
        "muchos" => "Mandó demasiados mensajes seguidos",
        "corregida" => "La completó una persona",
        "reclama" => "El cliente reclamó",
        "insiste" => "Le volvieron a preguntar lo mismo",
        otra => otra,
    }
}

/// Cuántos de cada clase, primero los que más.
fn por_clase(v: &[Fallo]) -> Vec<(&str, usize)> {
    let mut m: BTreeMap<&str, usize> = BTreeMap::new();
    v.iter().for_each(|f| *m.entry(clase(&f.clase)).or_default() += 1);
    let mut m: Vec<_> = m.into_iter().collect();
    m.sort_by_key(|x| std::cmp::Reverse(x.1));
    m
}

fn dia_corto(dia: i64) -> String {
    let (_, m, d) = fecha(dia);
    format!("{d:02}/{m:02}")
}

/// De cada cien que escribieron, cuántos quedaron en venir.
fn a_la_cita(d: &Value) -> Option<i64> {
    Nota { que: "", bien: numero(d, "/citas"), de: numero(d, "/clientes") }.vale()
}

/// La medición completa, para corregir con ella delante.
fn en_palabras(hasta: i64, d: &Value, antes: Option<&Value>, fallos: &[Fallo], hora: impl Fn(i64) -> String) -> String {
    let (ahora, previas) = (notas(d), antes.map(notas));
    let de = |x: Option<i64>| x.map_or("—".to_owned(), |x| x.to_string());
    let mut t = format!(
        "Medición de Órbita, del {} al {}\n\nNota: {} de 100. Los cinco días de antes: {}.\n\n",
        dia_corto(hasta - CADA + 1),
        dia_corto(hasta),
        de(promedio(&ahora)),
        de(previas.as_ref().and_then(|v| promedio(v)))
    );
    for (i, x) in ahora.iter().enumerate() {
        t += &format!("  {:<32}{:>4}   antes {:>3}   ({} de {})\n", x.que, de(x.vale()), de(previas.as_ref().and_then(|v| v[i].vale())), x.bien.max(0), x.de);
    }
    t += &format!(
        "\nClientes que escribieron: {}. Quedaron en venir: {} ({} de cada 100; la meta es {META}). Vinieron {}, faltaron {}. Reclamos: {}.\n",
        numero(d, "/clientes"),
        numero(d, "/citas"),
        de(a_la_cita(d)),
        numero(d, "/vinieron"),
        numero(d, "/faltaron"),
        numero(d, "/reclamos")
    );
    if fallos.is_empty() {
        return t + "\nNo quedó nada por corregir.\n";
    }
    t += "\nLo que más falló\n";
    for (c, n) in por_clase(fallos) {
        t += &format!("  {c}: {n}\n");
    }
    t += "\nUno por uno, para corregirlo\n";
    let una = |t: &Option<String>| t.as_deref().unwrap_or("(nada)").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(240).collect::<String>();
    for f in fallos.iter().take(LISTA) {
        t += &format!("\n  [{}] chat {} · {}\n    Cliente: {}\n    Se hizo: {}\n", clase(&f.clase), f.conversacion, hora(f.creado), una(&f.dijo), una(&f.hizo));
    }
    if fallos.len() > LISTA {
        t += &format!("\n  Y {} más.\n", fallos.len() - LISTA);
    }
    t
}

/// Lo mismo en corto, para leerlo en el teléfono.
fn en_corto(hasta: i64, d: &Value, antes: Option<&Value>, fallos: &[Fallo], archivo: &str) -> Option<String> {
    let ahora = notas(d);
    let nota = promedio(&ahora)?;
    let antes = antes.and_then(|x| promedio(&notas(x))).map(|x| format!(", y los cinco de antes {x}")).unwrap_or_default();
    let mut t = format!("Cómo me fue del {} al {}: {nota} de 100{antes}.\n", dia_corto(hasta - CADA + 1), dia_corto(hasta));
    for x in &ahora {
        if let Some(v) = x.vale() {
            t += &format!("\n• {}: {v}", x.que);
        }
    }
    if let Some(c) = a_la_cita(d) {
        t += &format!("\n\nDe cada 100 que escribieron, {c} quedaron en venir. La meta es {META}.");
    }
    if let Some((c, n)) = por_clase(fallos).first() {
        t += &format!("\n\nLo que más falló: {}, {n} {}. Todo está en {archivo}, para corregirlo.", c.to_lowercase(), if *n == 1 { "vez" } else { "veces" });
    }
    Some(t)
}

/// ¿Ya pasaron los cinco días? Se cuentan desde la medición anterior o, la primera vez, desde el primer día medido.
fn toca(ultima: Option<i64>, primero: Option<i64>, ayer: i64) -> bool {
    match (ultima, primero) {
        (Some(u), _) => ayer - u >= CADA,
        (None, Some(p)) => ayer - p + 1 >= CADA,
        (None, None) => false,
    }
}

/// La última: hasta qué día y lo que se le dice al dueño.
fn ultima(d: &Path) -> Option<(i64, String)> {
    let t = std::fs::read_to_string(d.join("mediciones.jsonl")).ok()?;
    let x: Value = t.lines().rev().find_map(|l| serde_json::from_str(l).ok())?;
    Some((x.get("hasta")?.as_i64()?, x.get("dicho")?.as_str()?.to_owned()))
}

/// Si ya tocaba, mide los cinco días que terminaron ayer y lo deja escrito. `primero`: el primer día que se midió. `true`: hubo medición.
pub(crate) async fn cerrar(base: &PgPool, d: &Path, n: &Negocio, empresa: i64, primero: Option<i64>, ayer: i64) -> sqlx::Result<bool> {
    if !toca(ultima(d).map(|x| x.0), primero, ayer) {
        return Ok(false);
    }
    let datos = medir_dias(base, n, empresa, ayer - CADA + 1, CADA).await?;
    let antes = medir_dias(base, n, empresa, ayer - 2 * CADA + 1, CADA).await?;
    let antes = Some(&antes).filter(|x| numero(x, "/piden") > 0);
    let desde = n.ajustes.instante(ayer - CADA + 1, 0);
    let hasta = n.ajustes.instante(ayer + 1, 0);
    let fallos: Vec<Fallo> = cerebro::sin_arreglar(base, empresa, CADA as i32 + 2).await?.into_iter().filter(|f| (desde..hasta).contains(&f.creado)).collect();
    let hora = |t: i64| {
        let (dia, minuto) = n.ajustes.local(t);
        format!("{} {:02}:{:02}", dia_corto(dia), minuto / 60, minuto % 60)
    };
    let (a, m, dd) = fecha(ayer);
    let archivo = format!("medicion-{a}-{m:02}-{dd:02}.txt");
    let entera = en_palabras(ayer, &datos, antes, &fallos, hora);
    let dicho = en_corto(ayer, &datos, antes, &fallos, &archivo).unwrap_or_default();
    let nota = promedio(&notas(&datos));
    let escrito = || -> std::io::Result<()> {
        std::fs::create_dir_all(d)?;
        std::fs::write(d.join(&archivo), entera)?;
        // Se acumulan: un renglón por medición.
        writeln!(std::fs::OpenOptions::new().create(true).append(true).open(d.join("mediciones.jsonl"))?, "{}", json!({ "hasta": ayer, "nota": nota, "datos": datos, "dicho": dicho }))
    };
    if let Err(e) = escrito() {
        eprintln!("medición: no se pudo guardar: {e}");
        return Ok(false);
    }
    println!("medición: {} de 100", nota.unwrap_or(0));
    Ok(true)
}

/// Se lo cuenta al dueño en su chat, una vez y a la hora de abrir: se mide de madrugada. Si no está conectado, en la próxima vuelta.
pub(crate) async fn contar(base: &PgPool, d: &Path, n: &Negocio, empresa: i64, ahora: i64) -> sqlx::Result<bool> {
    let (hoy, minuto) = n.ajustes.local(ahora);
    if !(n.ajustes.citas_desde..20 * 60).contains(&minuto) {
        return Ok(false);
    }
    let Some((hasta, dicho)) = ultima(d).filter(|x| (1..=2).contains(&(hoy - x.0)) && !x.1.is_empty()) else { return Ok(false) };
    cerebro::decir_al_dueno(base, empresa, &dicho, &motor::externo(&format!("medicion:{empresa}:{hasta}"))).await
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn d(piden: i64, solas: i64, siguieron: i64, fallas: i64) -> Value {
        json!({ "clientes": 20, "piden": piden, "orbita": { "respuestas": solas, "siguieron": siguieron }, "sin_respuesta": fallas, "no_entendio": fallas, "callo_de_mas": 0, "demoras": fallas, "corregidas": fallas, "reclamos": 0, "citas": 9, "vinieron": 3, "faltaron": 1 })
    }

    fn f(id: i64, clase: &str) -> Fallo {
        Fallo { id, conversacion: 7, mensaje: id, cliente: None, clase: clase.into(), dijo: Some("una pregunta\ninventada".into()), hizo: None, creado: 0, como: None }
    }

    #[test]
    fn la_nota_es_el_promedio_y_sin_nada_que_medir_no_hay() {
        let v = notas(&d(50, 40, 30, 5));
        assert_eq!(v.iter().map(Nota::vale).collect::<Vec<_>>(), [Some(80), Some(90), Some(90), Some(90), Some(87), Some(75)]);
        assert_eq!(promedio(&v), Some(85));
        assert_eq!(promedio(&notas(&json!({}))), None);
        assert!(en_corto(20_810, &json!({}), None, &[], "x").is_none(), "nadie escribió: no se inventa una nota");
        // Más fallas que preguntas no da menos de cero.
        assert_eq!(notas(&d(2, 2, 2, 9))[1].vale(), Some(0));
    }

    #[test]
    fn se_mide_cada_cinco_dias_aunque_falte_alguno() {
        assert!(!toca(None, None, 100) && !toca(None, Some(97), 100) && toca(None, Some(96), 100));
        assert!(!toca(Some(96), Some(1), 100) && toca(Some(95), Some(1), 100) && toca(Some(80), Some(1), 100));
    }

    #[test]
    fn lo_cuenta_en_corto_y_lo_deja_entero_para_corregir() {
        let fallos = [f(1, "demora"), f(2, "corregida"), f(3, "corregida")];
        let (ahora, antes) = (d(50, 40, 30, 5), d(50, 30, 15, 10));
        let t = en_corto(20_812, &ahora, Some(&antes), &fallos, "medicion.txt").unwrap();
        assert!(t.contains("del 21/12 al 25/12: 85 de 100, y los cinco de antes") && t.contains("• Contesta sola: 80") && t.contains("45 quedaron en venir. La meta es 83") && t.contains("la completó una persona, 2 veces"), "{t}");
        let t = en_palabras(20_812, &ahora, Some(&antes), &fallos, |_| "25/12 09:00".into());
        assert!(t.contains("Nota: 85 de 100") && t.contains("Tardó más de diez minutos: 1") && t.contains("chat 7 · 25/12 09:00") && t.contains("Cliente: una pregunta inventada") && t.contains("Se hizo: (nada)"), "{t}");
        assert!(en_palabras(20_812, &ahora, None, &[], |_| String::new()).contains("No quedó nada por corregir"));
    }
}
