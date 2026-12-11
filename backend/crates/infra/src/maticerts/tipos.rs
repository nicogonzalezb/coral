use std::fmt;

use rust_decimal::Decimal;
use uuid::Uuid;
use zeroize::Zeroize;

use super::error::MaticertsError;
use super::validacion::{validar_token_encabezado, validar_token_pago};

const REDACTADO: &str = "[REDACTED]";

struct ValorSecreto(String);

impl ValorSecreto {
    fn valor(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ValorSecreto {
    fn fmt(&self, formateador: &mut fmt::Formatter<'_>) -> fmt::Result {
        formateador.write_str(REDACTADO)
    }
}

impl fmt::Display for ValorSecreto {
    fn fmt(&self, formateador: &mut fmt::Formatter<'_>) -> fmt::Result {
        formateador.write_str(REDACTADO)
    }
}

impl Drop for ValorSecreto {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

#[derive(Debug)]
pub struct TokenMaticerts(ValorSecreto);

impl TokenMaticerts {
    pub fn nuevo(valor: &str) -> Result<Self, MaticertsError> {
        let limpio = valor.trim();
        if limpio.is_empty() {
            return Err(MaticertsError::TokenFaltante);
        }
        validar_token_encabezado(limpio)?;
        Ok(Self(ValorSecreto(limpio.to_owned())))
    }

    pub(super) fn valor(&self) -> &str {
        self.0.valor()
    }
}

#[derive(Debug)]
pub struct TokenPagoWompi(ValorSecreto);

impl TokenPagoWompi {
    pub fn nuevo(valor: &str) -> Result<Self, MaticertsError> {
        let limpio = valor.trim();
        validar_token_pago(limpio)?;
        Ok(Self(ValorSecreto(limpio.to_owned())))
    }

    pub(super) fn valor(&self) -> &str {
        self.0.valor()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cotizacion {
    pub cantidad: u32,
    pub anios: u8,
    pub total_cop: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrdenCreada {
    pub orden_id: Uuid,
    pub total_cop: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Orden {
    pub orden_id: Uuid,
    pub cuenta_id: i64,
    pub cantidad: u32,
    pub anios: u8,
    pub total_cop: Decimal,
    pub estado: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PagoAceptadoPorProveedor {
    pub orden_id: Uuid,
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN_FICTICIO: &str = "token-ficticio-maticerts-no-real";
    const PAGO_FICTICIO: &str = "pago-ficticio-wompi-no-real";

    #[test]
    fn token_maticerts_no_muestra_su_valor_en_debug_ni_display() {
        let token = TokenMaticerts::nuevo(TOKEN_FICTICIO).unwrap();

        assert_eq!(format!("{token:?}"), "TokenMaticerts([REDACTED])");
        assert_eq!(format!("{}", token.0), REDACTADO);
        assert!(!format!("{token:?}").contains(TOKEN_FICTICIO));
        assert_eq!(token.valor(), TOKEN_FICTICIO);
    }

    #[test]
    fn token_pago_wompi_no_muestra_su_valor_en_debug_ni_display() {
        let token = TokenPagoWompi::nuevo(PAGO_FICTICIO).unwrap();

        assert_eq!(format!("{token:?}"), "TokenPagoWompi([REDACTED])");
        assert_eq!(format!("{}", token.0), REDACTADO);
        assert!(!format!("{token:?}").contains(PAGO_FICTICIO));
    }

    #[test]
    fn token_maticerts_vacio_o_con_espacios_se_rechaza() {
        assert!(matches!(
            TokenMaticerts::nuevo("   "),
            Err(MaticertsError::TokenFaltante)
        ));
    }

    #[test]
    fn token_maticerts_con_salto_de_linea_se_rechaza_sin_exponer_valor() {
        let err = TokenMaticerts::nuevo("abc\ndef").unwrap_err();

        assert!(matches!(err, MaticertsError::TokenInvalido));
        assert!(!err.to_string().contains("abc"));
    }

    #[test]
    fn token_pago_vacio_se_rechaza() {
        assert!(matches!(
            TokenPagoWompi::nuevo(""),
            Err(MaticertsError::Validacion(_))
        ));
    }
}
