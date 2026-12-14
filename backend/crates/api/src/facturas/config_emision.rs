use axum::http::StatusCode;
use coral_infra::configuracion_emision::{ConfiguracionEmision, ResolucionEmpresa};

use super::errores::ErrorApi;

pub fn exigir_config_emision(config: &ConfiguracionEmision) -> Result<ResolucionEmpresa, ErrorApi> {
    if !config.tiene_token_matias {
        return Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "provider_token_missing",
            "Falta configurar el token del proveedor de facturación.",
        ));
    }
    config.resolucion.clone().ok_or(ErrorApi::ConCodigo(
        StatusCode::CONFLICT,
        "provider_config_incomplete",
        "Falta configurar la resolución de numeración.",
    ))
}

pub fn exigir_token_historial(config: &ConfiguracionEmision) -> Result<(), ErrorApi> {
    if !config.tiene_token_matias {
        return Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "provider_token_missing",
            "Falta configurar el token del proveedor de facturación.",
        ));
    }
    Ok(())
}
