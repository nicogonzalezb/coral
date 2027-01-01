use coral_domain::{Ambiente, RolEmpresa};
use coral_infra::administracion::ErrorAdministracion;
use coral_infra::facturacion::{ErrorProveedor, RegimenContable};
use uuid::Uuid;

use super::{DependenciasAdministracion, ErrorCasoAdministracion};

pub async fn consultar_regimenes_contables(
    deps: &DependenciasAdministracion,
    actor_id: Uuid,
    ambiente_solicitado: Option<Ambiente>,
) -> Result<Vec<RegimenContable>, ErrorCasoAdministracion> {
    let ambiente_actual = resolver_ambiente_catalogo(deps, actor_id).await?;
    let ambiente = ambiente_solicitado.unwrap_or(ambiente_actual);
    let regimenes = cargar_catalogo(deps, actor_id, ambiente).await?;
    tracing::info!(
        target: "coral_api::administracion::catalogos",
        operacion = "consultar_regimenes_contables",
        actor_id = %actor_id,
        ambiente = ambiente.como_api(),
        cantidad = regimenes.len(),
        "catalogo de regimenes contables consultado"
    );
    Ok(regimenes)
}

async fn resolver_ambiente_catalogo(
    deps: &DependenciasAdministracion,
    actor_id: Uuid,
) -> Result<Ambiente, ErrorCasoAdministracion> {
    let membresias = deps
        .membresias
        .listar_por_usuario(actor_id)
        .await
        .map_err(|error| {
            tracing::error!(
                target: "coral_api::administracion::catalogos",
                operacion = "consultar_regimenes_contables",
                actor_id = %actor_id,
                error = %error,
                "error al consultar membresias para catalogo de regimenes"
            );
            ErrorCasoAdministracion::Interno
        })?;
    if let Some(membresia) = membresias.into_iter().find(|m| m.rol == RolEmpresa::Admin) {
        return Ok(membresia.empresa.ambiente);
    }
    if deps.bootstrap_admin_id == Some(actor_id)
        && !deps.repositorio.existe_empresa_instalada().await?
    {
        return Ok(Ambiente::Habilitacion);
    }
    Err(ErrorAdministracion::RolInsuficiente.into())
}

pub(super) async fn validar_regimen_en_catalogo(
    deps: &DependenciasAdministracion,
    actor_id: Uuid,
    ambiente: Ambiente,
    regimen: Option<&str>,
) -> Result<(), ErrorCasoAdministracion> {
    let Some(codigo) = regimen else {
        return Ok(());
    };
    let regimenes = cargar_catalogo(deps, actor_id, ambiente).await?;
    if regimenes.iter().any(|opcion| opcion.code == codigo) {
        return Ok(());
    }
    Err(ErrorAdministracion::RegimenSinValidar.into())
}

async fn cargar_catalogo(
    deps: &DependenciasAdministracion,
    actor_id: Uuid,
    ambiente: Ambiente,
) -> Result<Vec<RegimenContable>, ErrorCasoAdministracion> {
    deps.fabrica_proveedor
        .consultar_regimenes_contables(ambiente)
        .await
        .map_err(|error| error_catalogo_regimenes(actor_id, ambiente, error))
}

fn error_catalogo_regimenes(
    actor_id: Uuid,
    ambiente: Ambiente,
    error: ErrorProveedor,
) -> ErrorCasoAdministracion {
    tracing::warn!(
        target: "coral_api::administracion::catalogos",
        operacion = "consultar_regimenes_contables",
        actor_id = %actor_id,
        ambiente = ambiente.como_api(),
        error = %error,
        "error al consultar catalogo de regimenes contables"
    );
    match error {
        ErrorProveedor::Limite { retry_after_secs } => {
            ErrorCasoAdministracion::LimiteProveedor { retry_after_secs }
        }
        _ => ErrorCasoAdministracion::CatalogoNoDisponible,
    }
}
