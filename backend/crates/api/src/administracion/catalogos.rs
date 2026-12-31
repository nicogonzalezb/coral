use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use coral_domain::{Ambiente, RolEmpresa};
use coral_infra::facturacion::ErrorProveedor;
use serde::Serialize;
use uuid::Uuid;

use crate::app::AppState;

use super::errores::{CodigoError, ErrorAdmin};
use super::extractores::Actor;
use super::Administracion;

#[derive(Serialize)]
pub struct RegimenContableRespuesta {
    pub code: String,
    pub description: String,
}

#[derive(Serialize)]
pub struct RegimenesContablesRespuesta {
    pub items: Vec<RegimenContableRespuesta>,
}

pub async fn regimenes_contables(
    State(estado): State<AppState>,
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
) -> Result<Json<RegimenesContablesRespuesta>, ErrorAdmin> {
    let ambiente = resolver_ambiente_catalogo(&estado, &admin, actor.usuario_id).await?;
    let regimenes = estado
        .fabrica_proveedor
        .consultar_regimenes_contables(ambiente)
        .await
        .map_err(|error| error_catalogo_regimenes(actor.usuario_id, ambiente, error))?;
    tracing::info!(
        operacion = "consultar_regimenes_contables",
        actor_id = %actor.usuario_id,
        ambiente = ambiente.como_api(),
        cantidad = regimenes.len(),
        "catalogo de regimenes contables consultado"
    );
    let items = regimenes
        .into_iter()
        .map(|regimen| RegimenContableRespuesta {
            code: regimen.code,
            description: regimen.description,
        })
        .collect();
    Ok(Json(RegimenesContablesRespuesta { items }))
}

async fn resolver_ambiente_catalogo(
    estado: &AppState,
    admin: &Administracion,
    actor_id: Uuid,
) -> Result<Ambiente, ErrorAdmin> {
    let membresias = estado
        .membresias
        .listar_por_usuario(actor_id)
        .await
        .map_err(|error| {
            tracing::error!(
                operacion = "consultar_regimenes_contables",
                actor_id = %actor_id,
                error = %error,
                "error al consultar membresias para catalogo de regimenes"
            );
            CodigoError::InternalError
        })?;
    if let Some(membresia) = membresias.into_iter().find(|m| m.rol == RolEmpresa::Admin) {
        return Ok(membresia.empresa.ambiente);
    }
    if admin.bootstrap_admin_id == Some(actor_id)
        && !admin.repositorio.existe_empresa_instalada().await?
    {
        return Ok(Ambiente::Habilitacion);
    }
    Err(CodigoError::Forbidden.into())
}

pub(super) async fn validar_regimen_en_catalogo(
    estado: &AppState,
    actor_id: Uuid,
    ambiente: Ambiente,
    regimen: Option<&str>,
) -> Result<(), ErrorAdmin> {
    let Some(codigo) = regimen else {
        return Ok(());
    };
    let regimenes = estado
        .fabrica_proveedor
        .consultar_regimenes_contables(ambiente)
        .await
        .map_err(|error| error_catalogo_regimenes(actor_id, ambiente, error))?;
    if regimenes.iter().any(|opcion| opcion.code == codigo) {
        return Ok(());
    }
    Err(ErrorAdmin::regimen_fuera_de_catalogo())
}

fn error_catalogo_regimenes(
    actor_id: Uuid,
    ambiente: Ambiente,
    error: ErrorProveedor,
) -> ErrorAdmin {
    tracing::warn!(
        operacion = "consultar_regimenes_contables",
        actor_id = %actor_id,
        ambiente = ambiente.como_api(),
        error = %error,
        "error al consultar catalogo de regimenes contables"
    );
    match error {
        ErrorProveedor::Limite { retry_after_secs } => {
            ErrorAdmin::LimiteProveedor { retry_after_secs }
        }
        _ => ErrorAdmin::Detalle(
            CodigoError::ProviderUnavailable,
            StatusCode::SERVICE_UNAVAILABLE,
            "No fue posible consultar el catálogo de regímenes en Matías. Intenta de nuevo.",
        ),
    }
}
