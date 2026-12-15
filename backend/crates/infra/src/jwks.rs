use std::time::Duration;

use jsonwebtoken::jwk::JwkSet;
use thiserror::Error;

const TIMEOUT_HTTP_JWKS: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ErrorJwks {
    #[error("no se pudo construir el cliente HTTP para JWKS")]
    ClienteInvalido,
    #[error("error de red al descargar JWKS")]
    Red,
    #[error("respuesta HTTP no exitosa al descargar JWKS: {0}")]
    RespuestaNoExitosa(u16),
    #[error("el JSON de JWKS es invalido")]
    JsonInvalido,
}

pub struct ClienteJwks {
    cliente: reqwest::Client,
    jwks_url: String,
}

impl ClienteJwks {
    pub fn nuevo(jwks_url: String) -> Result<Self, ErrorJwks> {
        let cliente = reqwest::Client::builder()
            .timeout(TIMEOUT_HTTP_JWKS)
            .build()
            .map_err(|err| {
                tracing::error!(error = %err, "error al construir cliente HTTP para JWKS");
                ErrorJwks::ClienteInvalido
            })?;
        Ok(Self { cliente, jwks_url })
    }

    pub async fn descargar(&self) -> Result<JwkSet, ErrorJwks> {
        tracing::debug!(jwks_url = %self.jwks_url, "solicitando JWKS remoto");
        let respuesta = self.cliente.get(&self.jwks_url).send().await.map_err(|err| {
            tracing::warn!(jwks_url = %self.jwks_url, error = %err, "error de red al descargar JWKS");
            ErrorJwks::Red
        })?;
        if !respuesta.status().is_success() {
            tracing::warn!(
                jwks_url = %self.jwks_url,
                status = %respuesta.status(),
                "respuesta HTTP no exitosa al descargar JWKS"
            );
            return Err(ErrorJwks::RespuestaNoExitosa(respuesta.status().as_u16()));
        }
        let jwks = respuesta.json::<JwkSet>().await.map_err(|err| {
            tracing::warn!(jwks_url = %self.jwks_url, error = %err, "error al parsear JSON de JWKS");
            ErrorJwks::JsonInvalido
        })?;
        tracing::info!(
            jwks_url = %self.jwks_url,
            cantidad_claves = jwks.keys.len(),
            "JWKS descargado correctamente"
        );
        Ok(jwks)
    }
}
