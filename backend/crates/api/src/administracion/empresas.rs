use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use coral_app::administracion as casos;
use coral_domain::administracion::{CambiosEmpresa, EmpresaDetalle, NuevaEmpresa};
use serde::Serialize;

use crate::app::AppState;

use super::errores::ErrorAdmin;
use super::extractores::{identificador, Actor, Cuerpo};
use super::Administracion;

#[derive(Serialize)]
pub struct EstadoInstalacion {
    can_create_company: bool,
}

pub async fn estado_instalacion(
    State(estado): State<AppState>,
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
) -> Result<Json<EstadoInstalacion>, ErrorAdmin> {
    let deps = admin.dependencias(&estado);
    let can_create_company = casos::puede_crear_empresa(&deps, actor.usuario_id).await?;
    Ok(Json(EstadoInstalacion { can_create_company }))
}

pub async fn crear_empresa(
    State(estado): State<AppState>,
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Cuerpo(nueva): Cuerpo<NuevaEmpresa>,
) -> Result<(StatusCode, Json<EmpresaDetalle>), ErrorAdmin> {
    let deps = admin.dependencias(&estado);
    let empresa = casos::crear_empresa(&deps, &actor, nueva).await?;
    Ok((StatusCode::CREATED, Json(empresa)))
}

pub async fn obtener_empresa(
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
) -> Result<Json<EmpresaDetalle>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let empresa = admin
        .repositorio
        .obtener_empresa(empresa_id, actor.usuario_id)
        .await?;
    Ok(Json(empresa))
}

pub async fn actualizar_empresa(
    State(estado): State<AppState>,
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
    Cuerpo(cambios): Cuerpo<CambiosEmpresa>,
) -> Result<Json<EmpresaDetalle>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let deps = admin.dependencias(&estado);
    let empresa = casos::actualizar_empresa(&deps, empresa_id, actor.usuario_id, cambios).await?;
    Ok(Json(empresa))
}
