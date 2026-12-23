//! Cuándo conviene volver a escribirle a quien lo dejó para después: «creo que ya es para la otra semana», «a fin de mes», «cuando me
//! paguen». Antes de ese día no se le insiste.

use crate::cuando::{MESES, dia_de, dia_de_semana, fecha};

/// El día para volver a escribirle, contado desde 1970. Texto ya normalizado. `None`: no lo dejó para otro momento.
pub fn plazo(t: &str, hoy: i64) -> Option<i64> {
    let p: Vec<&str> = t.split(|c: char| !c.is_ascii_alphanumeric()).filter(|p| !p.is_empty()).collect();
    let t = format!(" {} ", p.join(" "));
    let hay = |v: &[&str]| v.iter().any(|x| t.contains(x));
    let (anio, mes, dia) = fecha(hoy);
    let del_mes = |m: u32, d: u32| dia_de(if m < mes || (m == mes && d < dia) { anio + 1 } else { anio }, m, d);
    let mes_que_viene = if mes == 12 { 1 } else { mes + 1 };
    let lunes = hoy + 7 - dia_de_semana(hoy) as i64;
    // «En 2 semanas», «en 15 días», «en un mes».
    let en_cuanto = p.windows(3).find_map(|w| {
        if !matches!(w[0], "en" | "dentro") {
            return None;
        }
        let n = match w[1] {
            "un" | "una" => 1,
            "unos" | "unas" => 2,
            n => n.parse::<i64>().ok().filter(|n| (1..=60).contains(n))?,
        };
        Some(hoy + if w[2].starts_with("dia") { n } else if w[2].starts_with("semana") { n * 7 } else if w[2].starts_with("mes") { n * 30 } else { return None })
    });
    if en_cuanto.is_some() {
        return en_cuanto;
    }
    if hay(&[" despues de navidad", " despues de ano nuevo", " despues de fin de ano", " despues de las fiestas", " despues de fiestas", " pasando las fiestas", " pasando navidad", " pasadas las fiestas", " pasando ano nuevo", " proximo ano ", " otro ano ", " siguiente ano ", " ano que viene ", " ano nuevo "]) {
        return Some(del_mes(1, 4));
    }
    if hay(&[" fin de mes ", " fines de mes ", " final de mes ", " finales de mes ", " ultimo de mes ", " ultimos de mes "]) {
        let ultimo = if mes == 2 { 28 } else { 30 };
        return Some(if dia >= ultimo { hoy + 2 } else { dia_de(anio, mes, ultimo) });
    }
    if hay(&[" otro mes ", " proximo mes ", " mes que viene ", " siguiente mes ", " mes entrante "]) {
        return Some(del_mes(mes_que_viene, 2));
    }
    if hay(&[" otra semana ", " proxima semana ", " semana que viene ", " siguiente semana ", " semana entrante "]) {
        return Some(lunes);
    }
    // «En enero», «para febrero»: el mes entero, no «el 5 de enero», que es un día.
    if let Some(w) = p.windows(2).find(|w| matches!(w[0], "en" | "para" | "hasta" | "por") && MESES.contains(&w[1])) {
        let m = MESES.iter().position(|x| *x == w[1])? as u32 + 1;
        return (m != mes).then(|| del_mes(m, 3));
    }
    if hay(&[" me paguen ", " me pagan ", " cobre ", " cobro ", " me depositen ", " me depositan ", " quincena ", " decimo ", " mi sueldo ", " me liquiden ", " me salga ", " me salgan "]) {
        // «El 15 me pagan»: ese día. Si no dice cuál, en una semana.
        let del_dia = p.windows(2).find(|w| w[0] == "el").and_then(|w| w[1].parse::<u32>().ok()).filter(|d| (1..=31).contains(d));
        return Some(match del_dia {
            Some(d) if d > dia => dia_de(anio, mes, d.min(if mes == 2 { 28 } else { 30 })),
            Some(d) => del_mes(mes_que_viene, d.min(28)),
            None => hoy + 7,
        });
    }
    if hay(&[" ahorrando ", " reuniendo ", " juntando ", " reuna ", " complete la plata ", " complete el dinero ", " venda mi ", " venda el mio ", " se me venda ", " tenga la plata ", " tenga el dinero ", " no tengo la plata "]) {
        return Some(hoy + 15);
    }
    if hay(&[" manana hablamos ", " manana le aviso ", " manana te aviso ", " manana le escribo ", " manana te escribo ", " manana le confirmo ", " manana te confirmo ", " manana le digo ", " manana te digo ", " manana me comunico "]) {
        return Some(hoy + 2);
    }
    hay(&[" en la noche ", " a la noche ", " del trabajo ", " de trabajar ", " a la casa ", " en la casa ", " mas tarde ", " al rato ", " en un rato ", " me desocupe ", " tenga tiempo ", " tenga chance "]).then_some(hoy + 1)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::normalizar;

    #[test]
    fn sabe_cuando_volver_a_escribirle() {
        // Martes 22 de diciembre de 2026.
        let hoy = dia_de(2026, 12, 22);
        for (t, es) in [
            ("Creo que ya es para la otra semana", Some((2026, 12, 28))),
            ("la próxima semana le confirmo", Some((2026, 12, 28))),
            ("a fin de mes me pagan", Some((2026, 12, 30))),
            ("ya para el otro mes sería", Some((2027, 1, 2))),
            ("después de las fiestas le escribo", Some((2027, 1, 4))),
            ("en enero voy", Some((2027, 1, 3))),
            ("en dos semanas", Some((2027, 1, 5))),
            ("en 15 días", Some((2027, 1, 6))),
            ("cuando me paguen el décimo", Some((2026, 12, 29))),
            ("el 30 me pagan", Some((2026, 12, 30))),
            ("el 15 me pagan", Some((2027, 1, 15))),
            ("todavía estoy ahorrando", Some((2027, 1, 6))),
            ("por favor mañana hablamos", Some((2026, 12, 24))),
            ("que salga del trabajo reviso las fotos", Some((2026, 12, 23))),
            ("en la noche le reviso", Some((2026, 12, 23))),
            ("el 5 de enero voy", None),
            ("voy el sábado", None),
            ("en 10 minutos llego", None),
            ("cuánto vale", None),
        ] {
            assert_eq!(plazo(&normalizar(t), hoy).map(fecha), es, "{t}");
        }
    }
}
