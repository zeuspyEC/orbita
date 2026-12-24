//! Lo que dice un comprobante de banco, a partir de las letras que se leyeron en la foto: cuánto, su número y a qué cuenta fue. Si no parece uno,
//! no se adivina.

use std::sync::LazyLock;

use crate::{Regex, normalizar, patron};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comprobante {
    /// En centavos. Nulo: no se distingue.
    pub centavos: Option<i64>,
    pub numero: Option<String>,
    /// En qué termina la cuenta que lo recibió.
    pub cuenta: Option<String>,
}

/// «300,00», «1.250,50», «1,250.50», «200» → centavos.
pub(crate) fn centavos(t: &str) -> Option<i64> {
    let t = t.trim_matches(|c: char| !c.is_ascii_digit());
    let corte = t.rfind(['.', ',']).filter(|i| t.len() - i == 3);
    let (enteros, decimales) = corte.map_or((t, ""), |i| (&t[..i], &t[i + 1..]));
    let digitos: String = enteros.chars().filter(char::is_ascii_digit).collect();
    let n: i64 = digitos.parse().ok()?;
    Some(n * 100 + decimales.parse::<i64>().unwrap_or(0)).filter(|n| (100..=100_000_000).contains(n))
}

/// `letras`: un renglón de la imagen por línea.
pub fn leer(letras: &str) -> Option<Comprobante> {
    static ES: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(transferencia|transferiste|comprobante|deposito|depositaste|transaccion|pagaste|pago (exitoso|realizado)|enviaste|deuna|papeleta)\b"));
    static BANCO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(banco|cooperativa|coac|produbanco|pichincha|guayaquil|pacifico|bolivariano|internacional|austro|jep|cuenta|deuna)\b"));
    // El lector toma el signo de dólar por una ese: «s 300,00».
    static MONTO: LazyLock<Regex> = LazyLock::new(|| patron(r"(?:\$|\bs|\busd|\bmonto|\bvalor|\btotal)[ :$]*(\d{1,3}(?:[.,]\d{3})*[.,]\d{2}|\d{1,6})\b"));
    static SUELTO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(\d{1,3}(?:[.,]\d{3})*[.,]\d{2})\b"));
    static NUMERO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:comprobante|documento|referencia|transaccion|operacion|papeleta)\b[^0-9]{0,24}(\d{5,20})\b"));
    static DESTINO: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(?:cuenta (?:de )?destino|cuenta (?:acreditada|beneficiari[ao])|cuenta del beneficiario|a la cuenta)\b[^0-9]{0,30}(\d{3,20})\b"));
    let t = normalizar(letras).replace('\n', " ");
    if !ES.is_match(&t) || !BANCO.is_match(&t) {
        return None;
    }
    // La comisión también sale: el monto es el mayor.
    let mayor = |r: &Regex| r.captures_iter(&t).filter_map(|m| centavos(&m[1])).max();
    Some(Comprobante {
        centavos: mayor(&MONTO).or_else(|| mayor(&SUELTO)),
        numero: NUMERO.captures(&t).map(|m| m[1].to_owned()),
        cuenta: DESTINO.captures(&t).map(|m| m[1].chars().rev().take(4).collect::<String>().chars().rev().collect()),
    })
}

/// Una cédula: la mandan para el contrato. No es un pago.
pub fn es_cedula(letras: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| patron(r"\b(cedula de (identidad|ciudadania)|registro civil|direccion general de registro|papeleta de votacion|certificado de votacion|apellidos y nombres)\b"));
    R.is_match(&normalizar(letras).replace('\n', " "))
}

/// La matrícula de un vehículo, la de cartón o la digital. Lo leído de una foto viene con errores: bastan tres de sus casillas.
pub fn es_matricula(letras: &str) -> bool {
    let t = normalizar(letras).replace('\n', " ");
    ["matricula", "placa actual", "placa anterior", "chasis", "cilindraje", "ano fabr", "especie unica", "pais origen", "pasaj", "tonelaje", "color 1", "caduca", "avaluo", "ramv"].iter().filter(|x| t.contains(*x)).count() >= 3
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn reconoce_una_matricula_aunque_se_lea_mal() {
        assert!(es_matricula("ESPECIE UNICA DE MATRI\nPLACA ANTERIOR\nPLACA ACTUAL\nMARCA\nFARO\nCHAS1S\nCOLOR 1"));
        assert!(es_matricula("PLACA ACTUAL ABC0123 MODELO CHASIS 123 CILINDRAJE 1600"));
        assert!(!es_matricula("COMPROBANTE DE TRANSFERENCIA\nMATRICULA 2026\n$ 90,00") && !es_matricula(""));
    }

    #[test]
    fn lee_cuanto_dice_el_comprobante() {
        // Inventado, con la forma en que lo entrega el lector de Windows.
        let c = leer("BANCO DE PRUEBA\niTransferencia exitosa!\ns 300,00\nA Ana Inventada\nEl 11 de enero de 2026\nCuenta destino\n9876\nBanco de Prueba\nCuenta origen\n1112223334\nN. de comprobante\n55667788\nComisión $0,41").unwrap();
        assert_eq!(c, Comprobante { centavos: Some(30_000), numero: Some("55667788".into()), cuenta: Some("9876".into()) });
        let c = leer("Cooperativa Inventada\nDepósito en efectivo\nValor: 1.250,50\nDocumento No. 0099887").unwrap();
        assert_eq!((c.centavos, c.numero.as_deref()), (Some(125_050), Some("0099887")));
        assert_eq!(leer("Transferencia\nBanco de Prueba\nborroso").unwrap().centavos, None, "no se inventa el monto");
        for t in ["Chevrolet Corsa 2002\n$3.900\nNegociable", "", "Hola, le hice la transferencia"] {
            assert_eq!(leer(t), None, "{t}");
        }
    }

    #[test]
    fn una_cedula_no_es_un_pago() {
        assert!(es_cedula("REPÚBLICA\nCÉDULA DE IDENTIDAD\nDIRECCIÓN GENERAL DE REGISTRO CIVIL") && !es_cedula("Banco de Prueba\nTransferencia"));
        assert_eq!([centavos("300,00"), centavos("1.250,50"), centavos("1,250.50"), centavos("200"), centavos("1.100"), centavos("0,41")], [Some(30_000), Some(125_050), Some(125_050), Some(20_000), Some(110_000), None]);
    }
}
