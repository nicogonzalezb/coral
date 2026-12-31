use coral_domain::RolEmpresa;
use uuid::Uuid;

use crate::app::AppState;

use super::errores::ErrorApi;

pub async fn membresia_lectura(
    estado: &AppState,
    usuario_id: Uuid,
    empresa_id: Uuid,
) -> Result<RolEmpresa, ErrorApi> {
    let rol = estado
        .membresias
        .rol_en_empresa(usuario_id, empresa_id)
        .await
        .map_err(|_| ErrorApi::Interno)?;
    rol.ok_or_else(ErrorApi::no_encontrado)
}

pub async fn membresia_escritura(
    estado: &AppState,
    usuario_id: Uuid,
    empresa_id: Uuid,
) -> Result<RolEmpresa, ErrorApi> {
    let rol = membresia_lectura(estado, usuario_id, empresa_id).await?;
    if rol.puede_escribir_facturas() {
        Ok(rol)
    } else {
        Err(ErrorApi::Prohibido)
    }
}
