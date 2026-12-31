use axum::extract::State;
use axum::{Extension, Json};
use coral_app::administracion::consultar_regimenes_contables;
use serde::Serialize;

use crate::app::AppState;

use super::errores::ErrorAdmin;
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
    let deps = admin.dependencias(&estado);
    let items = consultar_regimenes_contables(&deps, actor.usuario_id)
        .await?
        .into_iter()
        .map(|regimen| RegimenContableRespuesta {
            code: regimen.code,
            description: regimen.description,
        })
        .collect();
    Ok(Json(RegimenesContablesRespuesta { items }))
}
