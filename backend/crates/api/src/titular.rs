use std::sync::Arc;

use coral_infra::facturacion::{ErrorProveedor, ProveedorFacturacion};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FalloTitular {
    TokenInvalido,
    NitDistinto,
    SinVerificar,
}

impl FalloTitular {
    pub fn desde_proveedor(empresa_id: Uuid, error: ErrorProveedor) -> Self {
        tracing::warn!(
            operacion = "verificar_titular_token",
            empresa_id = %empresa_id,
            error = %error,
            "no se pudo verificar el titular del token"
        );
        match error {
            ErrorProveedor::TokenFaltante | ErrorProveedor::TokenInvalido => Self::TokenInvalido,
            ErrorProveedor::ConfiguracionIncompleta(_)
            | ErrorProveedor::NoDisponible
            | ErrorProveedor::RespuestaInvalida
            | ErrorProveedor::Limite { .. }
            | ErrorProveedor::SoloProduccion
            | ErrorProveedor::CorreoRechazado
            | ErrorProveedor::Prohibido => Self::SinVerificar,
        }
    }
}

pub async fn verificar_titular(
    proveedor: &Arc<dyn ProveedorFacturacion>,
    empresa_id: Uuid,
    nit_empresa: &str,
) -> Result<String, FalloTitular> {
    let nit = proveedor
        .nit_titular()
        .await
        .map_err(|error| FalloTitular::desde_proveedor(empresa_id, error))?;
    if nit != nit_empresa {
        tracing::warn!(
            operacion = "verificar_titular_token",
            empresa_id = %empresa_id,
            "el token pertenece a un NIT distinto al de la empresa"
        );
        return Err(FalloTitular::NitDistinto);
    }
    tracing::info!(
        operacion = "verificar_titular_token",
        empresa_id = %empresa_id,
        "titular del token verificado"
    );
    Ok(nit)
}
