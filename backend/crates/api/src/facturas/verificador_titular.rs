use async_trait::async_trait;
use coral_app::{FalloTitular, VerificadorTitular};
use coral_infra::facturacion::ProveedorFacturacion;
use uuid::Uuid;

use crate::titular::{self, verificar_titular};

pub struct VerificadorTitularMatias;

#[async_trait]
impl VerificadorTitular for VerificadorTitularMatias {
    async fn verificar(
        &self,
        proveedor: &dyn ProveedorFacturacion,
        empresa_id: Uuid,
        nit_empresa: &str,
    ) -> Result<(), FalloTitular> {
        verificar_titular(proveedor, empresa_id, nit_empresa)
            .await
            .map(|_| ())
            .map_err(convertir_fallo)
    }
}

fn convertir_fallo(fallo: titular::FalloTitular) -> FalloTitular {
    match fallo {
        titular::FalloTitular::TokenInvalido => FalloTitular::TokenInvalido,
        titular::FalloTitular::NitDistinto => FalloTitular::NitDistinto,
        titular::FalloTitular::SinVerificar => FalloTitular::SinVerificar,
    }
}

#[cfg(test)]
mod tests {
    use super::{convertir_fallo, titular, FalloTitular};

    #[test]
    fn conserva_cada_fallo_de_titular() {
        for (origen, esperado) in [
            (
                titular::FalloTitular::TokenInvalido,
                FalloTitular::TokenInvalido,
            ),
            (
                titular::FalloTitular::NitDistinto,
                FalloTitular::NitDistinto,
            ),
            (
                titular::FalloTitular::SinVerificar,
                FalloTitular::SinVerificar,
            ),
        ] {
            assert_eq!(convertir_fallo(origen), esperado);
        }
    }
}
