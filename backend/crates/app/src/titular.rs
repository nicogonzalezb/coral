use coral_infra::facturacion::{ConsultasProveedor, ErrorProveedor};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FalloTitular {
    TokenInvalido,
    NitDistinto,
    SinVerificar,
}

impl FalloTitular {
    pub(crate) fn desde_proveedor(empresa_id: Uuid, error: ErrorProveedor) -> Self {
        tracing::warn!(
            target: "coral_api::titular",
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
    proveedor: &(impl ConsultasProveedor + ?Sized),
    empresa_id: Uuid,
    nit_empresa: &str,
) -> Result<String, FalloTitular> {
    let nit = proveedor
        .nit_titular()
        .await
        .map_err(|error| FalloTitular::desde_proveedor(empresa_id, error))?;
    if nit != nit_empresa {
        tracing::warn!(
            target: "coral_api::titular",
            operacion = "verificar_titular_token",
            empresa_id = %empresa_id,
            "el token pertenece a un NIT distinto al de la empresa"
        );
        return Err(FalloTitular::NitDistinto);
    }
    tracing::info!(
        target: "coral_api::titular",
        operacion = "verificar_titular_token",
        empresa_id = %empresa_id,
        "titular del token verificado"
    );
    Ok(nit)
}

#[cfg(test)]
mod tests {
    use coral_infra::facturacion::ErrorProveedor;
    use uuid::Uuid;

    use super::{verificar_titular, FalloTitular};
    use crate::pruebas::{ProveedorFalso, RespuestaTitular, NIT};

    async fn verificar(titular: RespuestaTitular) -> Result<String, FalloTitular> {
        let proveedor = ProveedorFalso {
            titular,
            ..ProveedorFalso::default()
        };
        verificar_titular(&proveedor, Uuid::new_v4(), NIT).await
    }

    #[tokio::test]
    async fn retorna_el_nit_cuando_coincide() {
        assert_eq!(verificar(|| Ok(NIT.to_owned())).await, Ok(NIT.to_owned()));
    }

    #[tokio::test]
    async fn rechaza_cualquier_nit_que_no_sea_identico() {
        let ajenos: [RespuestaTitular; 4] = [
            || Ok("800999888".to_owned()),
            || Ok("9001234567".to_owned()),
            || Ok("90012345".to_owned()),
            || Ok(String::new()),
        ];
        for ajeno in ajenos {
            assert_eq!(verificar(ajeno).await, Err(FalloTitular::NitDistinto));
        }
    }

    #[tokio::test]
    async fn distingue_token_rechazado_de_titular_sin_verificar() {
        let casos: [(RespuestaTitular, FalloTitular); 9] = [
            (
                || Err(ErrorProveedor::TokenFaltante),
                FalloTitular::TokenInvalido,
            ),
            (
                || Err(ErrorProveedor::TokenInvalido),
                FalloTitular::TokenInvalido,
            ),
            (
                || Err(ErrorProveedor::ConfiguracionIncompleta("dato")),
                FalloTitular::SinVerificar,
            ),
            (
                || Err(ErrorProveedor::NoDisponible),
                FalloTitular::SinVerificar,
            ),
            (
                || Err(ErrorProveedor::RespuestaInvalida),
                FalloTitular::SinVerificar,
            ),
            (
                || {
                    Err(ErrorProveedor::Limite {
                        retry_after_secs: Some(5),
                    })
                },
                FalloTitular::SinVerificar,
            ),
            (
                || Err(ErrorProveedor::SoloProduccion),
                FalloTitular::SinVerificar,
            ),
            (
                || Err(ErrorProveedor::CorreoRechazado),
                FalloTitular::SinVerificar,
            ),
            (
                || Err(ErrorProveedor::Prohibido),
                FalloTitular::SinVerificar,
            ),
        ];
        for (respuesta, esperado) in casos {
            assert_eq!(verificar(respuesta).await, Err(esperado));
        }
    }
}
