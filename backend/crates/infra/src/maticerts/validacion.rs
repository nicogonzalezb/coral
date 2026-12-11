use reqwest::header::HeaderValue;
use rust_decimal::Decimal;

use super::dinero::validar_escala;
use super::error::MaticertsError;

pub(super) fn validar_cuenta_id(cuenta_id: i64) -> Result<(), MaticertsError> {
    if cuenta_id < 1 {
        return Err(MaticertsError::Validacion("cuenta de MATICERTS invalida"));
    }
    Ok(())
}

pub(super) fn validar_cantidad_y_anios(cantidad: u32, anios: u8) -> Result<(), MaticertsError> {
    if cantidad == 0 {
        return Err(MaticertsError::Validacion(
            "la cantidad debe ser al menos 1",
        ));
    }
    if !matches!(anios, 1 | 2) {
        return Err(MaticertsError::Validacion(
            "la vigencia debe ser 1 o 2 anios",
        ));
    }
    Ok(())
}

pub(super) fn validar_total_autorizado(total: Decimal) -> Result<(), MaticertsError> {
    if total <= Decimal::ZERO {
        return Err(MaticertsError::Validacion(
            "el total autorizado debe ser positivo",
        ));
    }
    validar_escala(total)
}

pub(super) fn validar_token_encabezado(token: &str) -> Result<(), MaticertsError> {
    HeaderValue::from_str(token)
        .map(|_| ())
        .map_err(|_| MaticertsError::TokenInvalido)
}

pub(super) fn validar_token_pago(token: &str) -> Result<(), MaticertsError> {
    if token.is_empty() {
        return Err(MaticertsError::Validacion(
            "el token de pago es obligatorio",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn cuenta_id_debe_ser_positiva() {
        assert!(validar_cuenta_id(1).is_ok());
        assert!(matches!(
            validar_cuenta_id(0),
            Err(MaticertsError::Validacion(_))
        ));
        assert!(matches!(
            validar_cuenta_id(-7),
            Err(MaticertsError::Validacion(_))
        ));
    }

    #[test]
    fn cantidad_minima_uno_y_vigencia_uno_o_dos() {
        assert!(validar_cantidad_y_anios(1, 1).is_ok());
        assert!(validar_cantidad_y_anios(5, 2).is_ok());
        assert!(validar_cantidad_y_anios(0, 1).is_err());
        assert!(validar_cantidad_y_anios(1, 0).is_err());
        assert!(validar_cantidad_y_anios(1, 3).is_err());
    }

    #[test]
    fn total_autorizado_debe_ser_positivo_con_dos_decimales() {
        assert!(validar_total_autorizado(Decimal::from_str("135000.01").unwrap()).is_ok());
        assert!(validar_total_autorizado(Decimal::ZERO).is_err());
        assert!(validar_total_autorizado(Decimal::from_str("-1").unwrap()).is_err());
        assert!(validar_total_autorizado(Decimal::from_str("1.001").unwrap()).is_err());
    }

    #[test]
    fn token_con_caracteres_invalidos_para_encabezado_se_rechaza() {
        assert!(validar_token_encabezado("token-valido_123").is_ok());
        assert!(matches!(
            validar_token_encabezado("token\u{7f}malo"),
            Err(MaticertsError::TokenInvalido)
        ));
    }

    #[test]
    fn token_de_pago_no_puede_estar_vacio() {
        assert!(validar_token_pago("tok_prueba").is_ok());
        assert!(validar_token_pago("").is_err());
    }
}
