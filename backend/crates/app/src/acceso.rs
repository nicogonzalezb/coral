use coral_domain::RolEmpresa;
use uuid::Uuid;

use crate::dependencias::Dependencias;
use crate::errores::ErrorApp;

pub async fn membresia_lectura(
    deps: &Dependencias,
    usuario_id: Uuid,
    empresa_id: Uuid,
) -> Result<RolEmpresa, ErrorApp> {
    let rol = deps
        .membresias
        .rol_en_empresa(usuario_id, empresa_id)
        .await
        .map_err(|_| ErrorApp::Interno)?;
    rol.ok_or_else(ErrorApp::no_encontrado)
}

pub async fn membresia_escritura(
    deps: &Dependencias,
    usuario_id: Uuid,
    empresa_id: Uuid,
) -> Result<RolEmpresa, ErrorApp> {
    let rol = membresia_lectura(deps, usuario_id, empresa_id).await?;
    if rol.puede_escribir_facturas() {
        Ok(rol)
    } else {
        Err(ErrorApp::Prohibido)
    }
}
