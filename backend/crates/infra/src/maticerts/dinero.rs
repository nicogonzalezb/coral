use rust_decimal::Decimal;
use serde_json::value::RawValue;

use super::error::MaticertsError;

const MAXIMO_DECIMALES: u32 = 2;

pub(super) fn monto_desde_json(crudo: &RawValue) -> Result<Decimal, MaticertsError> {
    let texto = crudo.get();
    if texto.starts_with('"') {
        let contenido: String = serde_json::from_str(texto)
            .map_err(|_| MaticertsError::Monto("texto de monto invalido"))?;
        return monto_desde_texto(&contenido);
    }
    monto_desde_texto(texto)
}

pub(super) fn monto_desde_texto(texto: &str) -> Result<Decimal, MaticertsError> {
    if !es_decimal_plano(texto) {
        return Err(MaticertsError::Monto("formato no decimal o no exacto"));
    }
    if texto.starts_with('-') {
        return Err(MaticertsError::Monto("el monto no puede ser negativo"));
    }
    let monto = Decimal::from_str_exact(texto)
        .map_err(|_| MaticertsError::Monto("monto fuera del rango exacto"))?;
    validar_escala(monto)?;
    Ok(monto)
}

pub(super) fn validar_escala(monto: Decimal) -> Result<(), MaticertsError> {
    if monto.normalize().scale() > MAXIMO_DECIMALES {
        return Err(MaticertsError::Monto("el monto tiene mas de dos decimales"));
    }
    Ok(())
}

fn es_decimal_plano(texto: &str) -> bool {
    let sin_signo = texto.strip_prefix('-').unwrap_or(texto);
    let mut partes = sin_signo.splitn(2, '.');
    let entero = partes.next().unwrap_or_default();
    let fraccion = partes.next();
    es_digitos(entero) && fraccion.is_none_or(es_digitos)
}

fn es_digitos(parte: &str) -> bool {
    !parte.is_empty() && parte.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    fn crudo(texto: &str) -> Box<RawValue> {
        RawValue::from_string(texto.to_owned()).unwrap()
    }

    fn decimal(texto: &str) -> Decimal {
        Decimal::from_str(texto).unwrap()
    }

    #[test]
    fn preserva_montos_con_dos_decimales_sin_redondeo_flotante() {
        assert_eq!(monto_desde_texto("12345.67").unwrap(), decimal("12345.67"));
        assert_eq!(monto_desde_texto("0.10").unwrap(), decimal("0.1"));
        assert_eq!(monto_desde_texto("135000").unwrap(), decimal("135000"));
    }

    #[test]
    fn acepta_numeros_y_cadenas_json_con_el_mismo_valor_exacto() {
        assert_eq!(
            monto_desde_json(&crudo("135000.01")).unwrap(),
            decimal("135000.01")
        );
        assert_eq!(
            monto_desde_json(&crudo("\"135000.01\"")).unwrap(),
            decimal("135000.01")
        );
    }

    #[test]
    fn rechaza_mas_de_dos_decimales_aunque_el_float_los_redondee() {
        assert!(monto_desde_texto("12.345").is_err());
        assert!(monto_desde_json(&crudo("0.10000000000000000000001")).is_err());
    }

    #[test]
    fn rechaza_negativos_incluido_cero_negativo() {
        assert!(monto_desde_texto("-1.00").is_err());
        assert!(monto_desde_texto("-0").is_err());
        assert!(monto_desde_json(&crudo("-0.01")).is_err());
    }

    #[test]
    fn rechaza_notacion_exponencial_que_no_es_exacta_para_el_contrato() {
        assert!(monto_desde_texto("1e3").is_err());
        assert!(monto_desde_texto("1E+3").is_err());
        assert!(monto_desde_json(&crudo("1.5e2")).is_err());
    }

    #[test]
    fn rechaza_nan_infinito_y_formatos_no_numericos() {
        for entrada in [
            "NaN", "nan", "Infinity", "inf", "-inf", "", " 12", "+12", "12,00", "12.", ".5", "abc",
        ] {
            assert!(monto_desde_texto(entrada).is_err(), "acepto {entrada:?}");
        }
        assert!(monto_desde_json(&crudo("true")).is_err());
        assert!(monto_desde_json(&crudo("\"NaN\"")).is_err());
    }

    #[test]
    fn rechaza_montos_con_mas_digitos_significativos_que_los_exactos() {
        assert!(monto_desde_texto("135000.0100000000000000000000000001").is_err());
        assert!(monto_desde_texto("1234567890123456789012345678.901").is_err());
        assert!(monto_desde_json(&crudo("135000.0100000000000000000000000001")).is_err());
    }

    #[test]
    fn rechaza_montos_fuera_del_rango_decimal() {
        assert!(monto_desde_texto("79228162514264337593543950336").is_err());
    }
}
