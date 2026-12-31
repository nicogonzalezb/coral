use coral_app::acceso;
use coral_domain::RolEmpresa;
use uuid::Uuid;

use crate::app::AppState;

use super::errores::ErrorApi;

pub async fn membresia_lectura(
    estado: &AppState,
    usuario_id: Uuid,
    empresa_id: Uuid,
) -> Result<RolEmpresa, ErrorApi> {
    acceso::membresia_lectura(&estado.dependencias(), usuario_id, empresa_id)
        .await
        .map_err(ErrorApi::from)
}

pub async fn membresia_escritura(
    estado: &AppState,
    usuario_id: Uuid,
    empresa_id: Uuid,
) -> Result<RolEmpresa, ErrorApi> {
    acceso::membresia_escritura(&estado.dependencias(), usuario_id, empresa_id)
        .await
        .map_err(ErrorApi::from)
}
