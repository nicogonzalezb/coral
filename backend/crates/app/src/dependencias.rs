use std::sync::Arc;
use std::time::Duration;

use coral_infra::configuracion_emision::RepositorioConfiguracionEmision;
use coral_infra::facturacion::FabricaProveedor;
use coral_infra::facturas::{RepositorioFacturas, RepositorioNotasCredito, RepositorioNotasDebito};
use coral_infra::membresias::RepositorioMembresias;

use crate::titular::VerificadorTitular;

pub const ESPERA_LIBERACION: Duration = Duration::from_secs(600);

#[derive(Clone)]
pub struct Dependencias {
    pub membresias: Arc<dyn RepositorioMembresias>,
    pub facturas: Arc<dyn RepositorioFacturas>,
    pub notas_credito: Arc<dyn RepositorioNotasCredito>,
    pub notas_debito: Arc<dyn RepositorioNotasDebito>,
    pub fabrica_proveedor: Arc<dyn FabricaProveedor>,
    pub configuracion_emision: Arc<dyn RepositorioConfiguracionEmision>,
    pub verificador_titular: Arc<dyn VerificadorTitular>,
    pub espera_liberacion: Duration,
}
