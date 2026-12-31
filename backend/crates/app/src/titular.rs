use async_trait::async_trait;
use coral_infra::facturacion::ProveedorFacturacion;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FalloTitular {
    TokenInvalido,
    NitDistinto,
    SinVerificar,
}

#[async_trait]
pub trait VerificadorTitular: Send + Sync {
    async fn verificar(
        &self,
        proveedor: &dyn ProveedorFacturacion,
        empresa_id: Uuid,
        nit_empresa: &str,
    ) -> Result<(), FalloTitular>;
}
