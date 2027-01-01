use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::{Extension, Json};
use coral_app::administracion::consultar_regimenes_contables;
use coral_domain::administracion::AmbientePublico;
use serde::{Deserialize, Serialize};

use crate::app::AppState;

use super::errores::{CodigoError, ErrorAdmin};
use super::extractores::Actor;
use super::Administracion;

#[derive(Deserialize)]
pub struct FiltroRegimenes {
    environment: Option<AmbientePublico>,
}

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
    filtro: Result<Query<FiltroRegimenes>, QueryRejection>,
) -> Result<Json<RegimenesContablesRespuesta>, ErrorAdmin> {
    let Query(filtro) = filtro.map_err(|_| CodigoError::ValidationFailed)?;
    let ambiente = filtro.environment.map(Into::into);
    let deps = admin.dependencias(&estado);
    let items = consultar_regimenes_contables(&deps, actor.usuario_id, ambiente)
        .await?
        .into_iter()
        .map(|regimen| RegimenContableRespuesta {
            code: regimen.code,
            description: regimen.description,
        })
        .collect();
    Ok(Json(RegimenesContablesRespuesta { items }))
}
