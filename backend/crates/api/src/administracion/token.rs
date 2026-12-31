use axum::extract::{Path, State};
use axum::{Extension, Json};
use coral_app::administracion as casos;
use coral_domain::administracion::{EstadoToken, NuevoToken};

use crate::app::AppState;

use super::errores::ErrorAdmin;
use super::extractores::{identificador, Actor, Cuerpo};
use super::Administracion;

pub async fn estado_token(
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
) -> Result<Json<EstadoToken>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let estado = admin
        .repositorio
        .estado_token(empresa_id, actor.usuario_id)
        .await?;
    Ok(Json(estado))
}

pub async fn guardar_token(
    State(estado): State<AppState>,
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
    Cuerpo(nuevo): Cuerpo<NuevoToken>,
) -> Result<Json<EstadoToken>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let deps = admin.dependencias(&estado);
    let estado = casos::guardar_token(&deps, empresa_id, actor.usuario_id, nuevo).await?;
    Ok(Json(estado))
}

pub async fn reintentar_conexion(
    State(estado): State<AppState>,
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
) -> Result<Json<EstadoToken>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let deps = admin.dependencias(&estado);
    let estado = casos::reintentar_conexion(&deps, empresa_id, actor).await?;
    Ok(Json(estado))
}

pub async fn eliminar_token(
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
) -> Result<Json<EstadoToken>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let estado = admin
        .repositorio
        .eliminar_token(empresa_id, actor.usuario_id)
        .await?;
    Ok(Json(estado))
}
