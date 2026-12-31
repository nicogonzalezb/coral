mod aprovisionamiento;
mod catalogos;
mod empresas;
mod errores;
#[cfg(test)]
pub(crate) mod pruebas;
#[cfg(test)]
mod tests;
mod token;

use std::sync::Arc;

use coral_infra::administracion::OperacionesAdministracion;
use coral_infra::configuracion_emision::RepositorioConfiguracionEmision;
use coral_infra::facturacion::FabricaProveedor;
use coral_infra::membresias::RepositorioMembresias;
use uuid::Uuid;

pub use aprovisionamiento::ServicioCasaSoftware;
pub use catalogos::consultar_regimenes_contables;
pub use empresas::{actualizar_empresa, crear_empresa, puede_crear_empresa};
pub use errores::ErrorCasoAdministracion;
pub use token::{guardar_token, reintentar_conexion};

#[derive(Clone)]
pub struct DependenciasAdministracion {
    pub repositorio: Arc<dyn OperacionesAdministracion>,
    pub membresias: Arc<dyn RepositorioMembresias>,
    pub fabrica_proveedor: Arc<dyn FabricaProveedor>,
    pub configuracion_emision: Arc<dyn RepositorioConfiguracionEmision>,
    pub casa_software: Option<ServicioCasaSoftware>,
    pub bootstrap_admin_id: Option<Uuid>,
}
