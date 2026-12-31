use coral_domain::RolEmpresa;
use coral_infra::facturas::FacturaRegistro;
use uuid::Uuid;

use crate::acceso::membresia_lectura;
use crate::dependencias::Dependencias;
use crate::errores::ErrorApp;
use crate::maquina_estados::{self, validar_motivo_liberacion};

use super::conciliacion::CasoPendiente;

pub async fn liberar(
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    motivo: &str,
) -> Result<FacturaRegistro, ErrorApp> {
    if membresia_lectura(deps, usuario_id, empresa_id).await? != RolEmpresa::Admin {
        return Err(ErrorApp::Prohibido);
    }
    let motivo = validar_motivo_liberacion(motivo)?;
    let caso = CasoPendiente::cargar(deps.clone(), empresa_id, usuario_id, factura_id).await?;
    maquina_estados::liberar(&caso, &motivo).await
}
