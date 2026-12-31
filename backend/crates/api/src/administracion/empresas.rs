use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use coral_domain::administracion::{DatosEmpresa, EmpresaDetalle, NuevaEmpresa};
use coral_domain::{Ambiente, UsuarioAutenticado};
use coral_infra::administracion::{ErrorAdministracion, ValidacionRegimen};
use serde::Serialize;
use uuid::Uuid;

use crate::app::AppState;

use super::catalogos::validar_regimen_en_catalogo;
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
    State(estado): State<AppState>,
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Cuerpo(nueva): Cuerpo<NuevaEmpresa>,
) -> Result<(StatusCode, Json<EmpresaDetalle>), ErrorAdmin> {
    if admin.bootstrap_admin_id != Some(actor.usuario_id) {
        return Err(CodigoError::BootstrapNotAllowed.into());
    }
    let datos = DatosEmpresa::from(nueva).validar_creacion()?;
    if admin.repositorio.existe_empresa_instalada().await? {
        return Err(CodigoError::CompanyAlreadyExists.into());
    }
    validar_regimen_en_catalogo(
        &estado,
        actor.usuario_id,
        Ambiente::from(datos.environment),
        datos.regime.as_deref(),
    )
    .await?;
    let empresa = admin
        .repositorio
        .crear_empresa(actor.usuario_id, actor.email.as_deref(), datos)
        .await?;
    conectar_con_casa_software(&admin, empresa.id, &actor).await;
    Ok((StatusCode::CREATED, Json(empresa)))
}

async fn conectar_con_casa_software(
    admin: &Administracion,
    empresa_id: Uuid,
    actor: &UsuarioAutenticado,
) {
    let Some(servicio) = &admin.casa_software else {
        return;
    };
    let resultado = servicio
        .aprovisionar(
            Arc::clone(&admin.repositorio),
            empresa_id,
            actor.usuario_id,
            actor.email.clone(),
        )
        .await;
    match resultado {
        Ok(_) | Err(ErrorAdministracion::CasaSoftwareNoDisponible) => {}
        Err(error) => tracing::error!(
            operacion = "aprovisionar_matias",
            empresa_id = %empresa_id,
            error = %error,
            "la empresa se creo y la conexion con Matias quedo pendiente"
        ),
    }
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
    Cuerpo(datos): Cuerpo<DatosEmpresa>,
) -> Result<Json<EmpresaDetalle>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let datos = datos.validar()?;
    let sin_consultar_catalogo = admin
        .repositorio
        .actualizar_empresa(
            empresa_id,
            actor.usuario_id,
            datos.clone(),
            ValidacionRegimen::Pendiente,
        )
        .await;
    match sin_consultar_catalogo {
        Err(ErrorAdministracion::RegimenSinValidar) => {}
        resultado => return Ok(Json(resultado?)),
    }
    validar_regimen_en_catalogo(
        &estado,
        actor.usuario_id,
        Ambiente::from(datos.environment),
        datos.regime.as_deref(),
    )
    .await?;
    let empresa = admin
        .repositorio
        .actualizar_empresa(
            empresa_id,
            actor.usuario_id,
            datos,
            ValidacionRegimen::EnCatalogo,
        )
        .await?;
    Ok(Json(empresa))
}
