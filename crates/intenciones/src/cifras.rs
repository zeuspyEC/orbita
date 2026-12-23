//! Cifras dichas con palabras: en un audio nadie dice «4500», dice «cuatro mil quinientos» o «cuatro quinientos».

/// Lo que vale una palabra suelta, hasta 900.
fn vale(p: &str) -> Option<u32> {
    const UNO: [&str; 30] = [
        "cero", "uno", "dos", "tres", "cuatro", "cinco", "seis", "siete", "ocho", "nueve", "diez", "once", "doce", "trece", "catorce", "quince",
        "dieciseis", "diecisiete", "dieciocho", "diecinueve", "veinte", "veintiuno", "veintidos", "veintitres", "veinticuatro", "veinticinco",
        "veintiseis", "veintisiete", "veintiocho", "veintinueve",
    ];
    const DIEZ: [&str; 7] = ["treinta", "cuarenta", "cincuenta", "sesenta", "setenta", "ochenta", "noventa"];
    const CIEN: [&str; 9] = ["cient", "doscient", "trescient", "cuatrocient", "quinient", "seiscient", "setecient", "novecient", "ochocient"];
    const CIENTOS: [u32; 9] = [100, 200, 300, 400, 500, 600, 700, 900, 800];
    if let Some(i) = UNO.iter().position(|x| *x == p) {
        return Some(i as u32);
    }
    if let Some(i) = DIEZ.iter().position(|x| *x == p) {
        return Some(30 + 10 * i as u32);
    }
    match p {
        "un" | "una" => Some(1),
        "veintiun" => Some(21),
        "cien" => Some(100),
        _ => {
            let raiz = p.strip_suffix("os").or_else(|| p.strip_suffix("as")).or_else(|| p.strip_suffix('o'))?;
            CIEN.iter().position(|x| *x == raiz).map(|i| CIENTOS[i])
        }
    }
}

/// De 1 a 999 a partir de `p[0]`, y cuántas palabras ocupa.
fn centena(p: &[&str]) -> Option<(u32, usize)> {
    let primero = vale(p.first()?)?;
    let (mut total, mut n) = (0, 0);
    if primero >= 100 {
        (total, n) = (primero, 1);
    }
    match p.get(n).and_then(|x| vale(x)) {
        Some(d @ 30..=90) => {
            total += d;
            n += 1;
            if p.get(n) == Some(&"y") && let Some(u @ 1..=9) = p.get(n + 1).and_then(|x| vale(x)) {
                total += u;
                n += 2;
            }
        }
        Some(d @ 1..=29) => {
            total += d;
            n += 1;
        }
        _ => {}
    }
    (total > 0).then_some((total, n))
}

/// Cambia las cifras escritas con letras por números. Recibe minúsculas sin tildes. «Una moto» y «mil gracias» quedan igual.
pub(crate) fn con_numeros(texto: &str) -> String {
    let palabras: Vec<&str> = texto.split(' ').collect();
    // La puntuación pegada se conserva, pero corta la cifra: «tres, cuatro» son dos.
    let pelada: Vec<&str> = palabras.iter().map(|p| p.trim_matches(|c: char| !c.is_ascii_alphanumeric())).collect();
    let corta = |i: usize| palabras.get(i).is_some_and(|p| p.ends_with(|c: char| !c.is_ascii_alphanumeric()));
    let mut sale: Vec<String> = Vec::with_capacity(palabras.len());
    let mut i = 0;
    while i < palabras.len() {
        // Hasta donde llega sin puntuación de por medio.
        let mut fin = i;
        while fin < palabras.len() && fin - i < 12 {
            fin += 1;
            if corta(fin - 1) || (fin < palabras.len() && !palabras[fin].starts_with(|c: char| c.is_ascii_alphanumeric())) {
                break;
            }
        }
        let Some((escrita, n)) = una(&pelada[i..fin], sale.last().map_or("", String::as_str)) else {
            sale.push(palabras[i].to_owned());
            i += 1;
            continue;
        };
        let antes = &palabras[i][..palabras[i].len() - palabras[i].trim_start_matches(|c: char| !c.is_ascii_alphanumeric()).len()];
        let ultima = palabras[i + n - 1];
        let despues = &ultima[ultima.trim_end_matches(|c: char| !c.is_ascii_alphanumeric()).len()..];
        sale.push(format!("{antes}{escrita}{despues}"));
        i += n;
    }
    sale.join(" ")
}

fn una(p: &[&str], antes: &str) -> Option<(String, usize)> {
    let mil = |i: usize| p.get(i) == Some(&"mil");
    let (miles, mut n) = if mil(0) {
        // «3 mil» ya se entiende así, y «mil gracias» no es una cifra.
        let sigue = centena(&p[1..]).is_some() || matches!(p.get(1), Some(&("dolares" | "dolaritos")));
        if !sigue || antes.ends_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        (1, 1)
    } else {
        let (a, n) = centena(p)?;
        if mil(n) {
            (a, n + 1)
        } else if (2..=99).contains(&a) && p.get(n).and_then(|x| vale(x)).is_some_and(|c| c >= 100) {
            // «Cuatro quinientos».
            (a, n)
        } else {
            return (n > 1 || !matches!(p[0], "un" | "una" | "uno")).then(|| (a.to_string(), n));
        }
    };
    let resto = centena(&p[n..]).map_or(0, |(r, k)| {
        n += k;
        r
    });
    let total = miles * 1000 + resto;
    // «Dos mil diez» es un año; el resto lleva «mil» para que no quepa duda de que no lo es.
    let anio = (1950..=2035).contains(&total) && (resto > 0 || matches!(antes, "del" | "ano" | "modelo"));
    Some((if anio { total.to_string() } else if resto == 0 { format!("{miles} mil") } else { format!("{miles} mil {resto:03}") }, n))
}

#[cfg(test)]
mod pruebas {
    use super::con_numeros;

    #[test]
    fn lee_lo_que_se_dice() {
        for (dice, queda) in [
            ("tengo cuatro mil quinientos dolares", "tengo 4 mil 500 dolares"),
            ("en cuatro quinientos", "en 4 mil 500"),
            ("le ofrezco seis mil doscientos, manana", "le ofrezco 6 mil 200, manana"),
            ("el aveo del dos mil diez?", "el aveo del 2010?"),
            ("mil novecientos noventa y ocho", "1998"),
            ("de siete a ocho mil dolares", "de 7 a 8 mil dolares"),
            ("ciento veinte mil kilometros", "120 mil kilometros"),
            ("treinta y cinco mil cincuenta", "35 mil 050"),
            ("tengo dos mil", "tengo 2 mil"),
            ("uno del dos mil", "uno del 2000"),
            ("el mazda tres", "el mazda 3"),
            ("a las tres y media", "a las 3 y media"),
            ("3 mil quinientos", "3 mil 500"),
            ("mil gracias", "mil gracias"),
            ("mil quinientos", "1 mil 500"),
            ("una camioneta o un carro", "una camioneta o un carro"),
            ("tres, cuatro", "3, 4"),
            ("hola  ", "hola  "),
            ("", ""),
        ] {
            assert_eq!(con_numeros(dice), queda, "«{dice}»");
        }
    }
}
