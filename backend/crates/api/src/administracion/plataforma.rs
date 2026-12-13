use axum::extract::Path;
use axum::{Extension, Json};
use coral_domain::administracion::{EmpresaPlataforma, EmpresaResumen};
use serde::Serialize;

use super::errores::ErrorAdmin;
use super::extractores::{identificador, Actor};
use super::Administracion;

#[derive(Serialize)]
pub struct ListaEmpresas {
    items: Vec<EmpresaResumen>,
}

pub async fn listar_empresas(
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
) -> Result<Json<ListaEmpresas>, ErrorAdmin> {
    let items = admin
        .repositorio
        .listar_empresas_plataforma(actor.usuario_id)
        .await?;
    Ok(Json(ListaEmpresas { items }))
}

pub async fn consultar_empresa(
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
) -> Result<Json<EmpresaPlataforma>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let vista = admin
        .repositorio
        .consultar_empresa_plataforma(empresa_id, actor.usuario_id)
        .await?;
    Ok(Json(vista))
}
