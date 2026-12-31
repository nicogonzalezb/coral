use coral_domain::facturas::ErrorCampo;
use coral_infra::administracion::ErrorAdministracion;
use thiserror::Error;

use crate::titular::FalloTitular;

#[derive(Debug, Error)]
pub enum ErrorCasoAdministracion {
    #[error(transparent)]
    Administracion(#[from] ErrorAdministracion),
    #[error("datos invalidos")]
    Validacion(Vec<ErrorCampo>),
    #[error("no se pudo confirmar el titular del token")]
    Titular(FalloTitular),
    #[error("el usuario no esta autorizado para crear la empresa de la instalacion")]
    CreacionNoAutorizada,
    #[error("el catalogo de regimenes no esta disponible")]
    CatalogoNoDisponible,
    #[error("el proveedor limito las solicitudes")]
    LimiteProveedor { retry_after_secs: Option<u64> },
    #[error("error interno")]
    Interno,
}

impl From<Vec<ErrorCampo>> for ErrorCasoAdministracion {
    fn from(errores: Vec<ErrorCampo>) -> Self {
        Self::Validacion(errores)
    }
}

impl From<FalloTitular> for ErrorCasoAdministracion {
    fn from(fallo: FalloTitular) -> Self {
        Self::Titular(fallo)
    }
}
