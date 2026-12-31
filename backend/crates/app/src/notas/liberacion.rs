use coral_domain::RolEmpresa;
use coral_infra::facturas::notas::{NotaRegistro, TipoNota};
use uuid::Uuid;

use crate::acceso::membresia_lectura;
use crate::dependencias::Dependencias;
use crate::errores::ErrorApp;
use crate::maquina_estados::{self, validar_motivo_liberacion};

use super::conciliacion::CasoPendienteNota;

pub async fn liberar(
    tipo: TipoNota,
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_id: Uuid,
    motivo: &str,
) -> Result<NotaRegistro, ErrorApp> {
    if membresia_lectura(deps, usuario_id, empresa_id).await? != RolEmpresa::Admin {
        return Err(ErrorApp::Prohibido);
    }
    let motivo = validar_motivo_liberacion(motivo)?;
    let caso =
        CasoPendienteNota::cargar(tipo, deps.clone(), empresa_id, usuario_id, nota_id).await?;
    maquina_estados::liberar(&caso, &motivo).await
}
