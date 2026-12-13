use axum::extract::Path;
use axum::http::StatusCode;
use axum::{Extension, Json};
use coral_domain::administracion::{DatosEmpresa, EmpresaDetalle};
use serde::Serialize;

use super::errores::{CodigoError, ErrorAdmin};
use super::extractores::{identificador, Actor, Cuerpo};
use super::Administracion;

#[derive(Serialize)]
pub struct EstadoInstalacion {
    can_create_company: bool,
}

pub async fn estado_instalacion(
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
) -> Result<Json<EstadoInstalacion>, ErrorAdmin> {
    let es_usuario_inicial = admin.bootstrap_admin_id == Some(actor.usuario_id);
    let can_create_company =
        es_usuario_inicial && !admin.repositorio.existe_empresa_instalada().await?;
    Ok(Json(EstadoInstalacion { can_create_company }))
}

pub async fn crear_empresa(
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Cuerpo(datos): Cuerpo<DatosEmpresa>,
) -> Result<(StatusCode, Json<EmpresaDetalle>), ErrorAdmin> {
    if admin.bootstrap_admin_id != Some(actor.usuario_id) {
        return Err(CodigoError::BootstrapNotAllowed.into());
    }
    let datos = datos.validar()?;
    let empresa = admin
        .repositorio
        .crear_empresa(actor.usuario_id, actor.email.as_deref(), datos)
        .await?;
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
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
    Cuerpo(datos): Cuerpo<DatosEmpresa>,
) -> Result<Json<EmpresaDetalle>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let datos = datos.validar()?;
    let empresa = admin
        .repositorio
        .actualizar_empresa(empresa_id, actor.usuario_id, datos)
        .await?;
    Ok(Json(empresa))
}
