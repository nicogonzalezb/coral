use axum::extract::Path;
use axum::{Extension, Json};
use coral_domain::administracion::{EstadoToken, NuevoToken};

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
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
    Cuerpo(nuevo): Cuerpo<NuevoToken>,
) -> Result<Json<EstadoToken>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let nuevo = nuevo.validar()?;
    let estado = admin
        .repositorio
        .guardar_token(empresa_id, actor.usuario_id, nuevo)
        .await?;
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
