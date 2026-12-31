use std::fmt;

use zeroize::Zeroize;

use super::super::ErrorProveedor;

const REDACTADO: &str = "[REDACTADO]";

#[derive(Clone)]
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

impl Drop for ValorSecreto {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

#[derive(Debug, Clone)]
pub struct TokenMatias(ValorSecreto);

impl TokenMatias {
    pub fn nuevo(valor: &str) -> Result<Self, ErrorProveedor> {
        let limpio = valor.trim();
        if limpio.is_empty() {
            return Err(ErrorProveedor::TokenFaltante);
        }
        if limpio.chars().count() > 4096 {
            return Err(ErrorProveedor::TokenInvalido);
        }
        Ok(Self(ValorSecreto(limpio.to_owned())))
    }

    pub(super) fn valor(&self) -> &str {
        self.0.valor()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_redacta_token() {
        let token = TokenMatias::nuevo("secreto-matias-ficticio").unwrap();
        let texto = format!("{token:?}");
        assert!(texto.contains(REDACTADO));
        assert!(!texto.contains("secreto-matias-ficticio"));
    }
}
