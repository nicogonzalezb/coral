use axum::extract::Path;
use axum::http::StatusCode;
use axum::{Extension, Json};
use coral_domain::administracion::{CambioUsuario, NuevoUsuario, UsuarioEmpresa};
use serde::Serialize;

use super::errores::ErrorAdmin;
use super::extractores::{identificador, Actor, Cuerpo};
use super::Administracion;

#[derive(Serialize)]
pub struct ListaUsuarios {
    items: Vec<UsuarioEmpresa>,
}

pub async fn listar_usuarios(
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
) -> Result<Json<ListaUsuarios>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let items = admin
        .repositorio
        .listar_usuarios(empresa_id, actor.usuario_id)
        .await?;
    Ok(Json(ListaUsuarios { items }))
}

pub async fn agregar_usuario(
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
    Cuerpo(nuevo): Cuerpo<NuevoUsuario>,
) -> Result<(StatusCode, Json<UsuarioEmpresa>), ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let nuevo = nuevo.validar()?;
    let usuario = admin
        .repositorio
        .agregar_usuario(empresa_id, actor.usuario_id, nuevo)
        .await?;
    Ok((StatusCode::CREATED, Json(usuario)))
}

pub async fn cambiar_usuario(
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path((company_id, user_id)): Path<(String, String)>,
    Cuerpo(cambio): Cuerpo<CambioUsuario>,
) -> Result<Json<UsuarioEmpresa>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let usuario_id = identificador(&user_id)?;
    let cambio = cambio.validar()?;
    let usuario = admin
        .repositorio
        .cambiar_usuario(empresa_id, actor.usuario_id, usuario_id, cambio)
        .await?;
    Ok(Json(usuario))
}
