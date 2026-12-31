use coral_infra::facturacion::{ConsultasProveedor, ErrorProveedor};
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

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use coral_infra::facturacion::{
        ConsultaEstadoInterno, ConsultaUltimoDocumento, ConsultasProveedor, ErrorProveedor,
        EstadoDianDocumento, EstadoInternoDocumento, EstadoRemoto, FiltroHistorial,
        MotivoCorreccion, PaginaHistorial, ReferenciaDocumento, UltimoDocumentoValido,
    };
    use uuid::Uuid;

    use super::{verificar_titular, FalloTitular};

    enum RespuestaTitular {
        Nit(String),
        TokenInvalido,
    }

    struct StubConsultas {
        respuesta: RespuestaTitular,
    }

    #[async_trait]
    impl ConsultasProveedor for StubConsultas {
        async fn consultar_estado(
            &self,
            _referencia: &ReferenciaDocumento,
        ) -> Result<EstadoRemoto, ErrorProveedor> {
            Ok(EstadoRemoto::NoEncontrada)
        }

        async fn consultar_estado_interno(
            &self,
            _consulta: &ConsultaEstadoInterno,
        ) -> Result<Option<EstadoInternoDocumento>, ErrorProveedor> {
            Ok(None)
        }

        async fn consultar_estado_dian(
            &self,
            _track_id: &str,
        ) -> Result<Option<EstadoDianDocumento>, ErrorProveedor> {
            Ok(None)
        }

        async fn consultar_ultimo_documento(
            &self,
            _consulta: &ConsultaUltimoDocumento,
        ) -> Result<Option<UltimoDocumentoValido>, ErrorProveedor> {
            Ok(None)
        }

        async fn historial(
            &self,
            filtro: &FiltroHistorial,
        ) -> Result<PaginaHistorial, ErrorProveedor> {
            Ok(PaginaHistorial {
                items: Vec::new(),
                page: filtro.page,
                limit: filtro.limit,
                total: 0,
            })
        }

        async fn consultar_motivos_correccion(
            &self,
            _document_id: Option<i64>,
        ) -> Result<Vec<MotivoCorreccion>, ErrorProveedor> {
            Ok(Vec::new())
        }

        async fn nit_titular(&self) -> Result<String, ErrorProveedor> {
            match &self.respuesta {
                RespuestaTitular::Nit(nit) => Ok(nit.clone()),
                RespuestaTitular::TokenInvalido => Err(ErrorProveedor::TokenInvalido),
            }
        }
    }

    #[tokio::test]
    async fn verificar_titular_retorna_nit_cuando_coincide() {
        let stub = StubConsultas {
            respuesta: RespuestaTitular::Nit("900123456".to_owned()),
        };

        let resultado = verificar_titular(&stub, Uuid::new_v4(), "900123456").await;
        assert_eq!(resultado, Ok("900123456".to_owned()));
    }

    #[tokio::test]
    async fn verificar_titular_falla_cuando_nit_es_distinto() {
        let stub = StubConsultas {
            respuesta: RespuestaTitular::Nit("800999888".to_owned()),
        };

        let resultado = verificar_titular(&stub, Uuid::new_v4(), "900123456").await;
        assert_eq!(resultado, Err(FalloTitular::NitDistinto));
    }

    #[tokio::test]
    async fn verificar_titular_mapea_token_invalido() {
        let stub = StubConsultas {
            respuesta: RespuestaTitular::TokenInvalido,
        };

        let resultado = verificar_titular(&stub, Uuid::new_v4(), "900123456").await;
        assert_eq!(resultado, Err(FalloTitular::TokenInvalido));
    }
}
