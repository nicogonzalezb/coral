mod empresas;
mod errores;
mod extractores;
mod token;
mod usuarios;

use std::sync::Arc;

use axum::routing::{get, patch, post};
use axum::{Extension, Router};
use coral_infra::administracion::RepositorioAdministracion;
use uuid::Uuid;

use crate::app::AppState;

#[derive(Clone)]
pub struct Administracion {
    pub repositorio: Arc<RepositorioAdministracion>,
    pub bootstrap_admin_id: Option<Uuid>,
}

pub fn rutas_administracion(administracion: Administracion) -> Router<AppState> {
    Router::new()
        .route("/setup", get(empresas::estado_instalacion))
        .route("/companies", post(empresas::crear_empresa))
        .route(
            "/companies/{company_id}",
            get(empresas::obtener_empresa).put(empresas::actualizar_empresa),
        )
        .route(
            "/companies/{company_id}/users",
            get(usuarios::listar_usuarios).post(usuarios::agregar_usuario),
        )
        .route(
            "/companies/{company_id}/users/{user_id}",
            patch(usuarios::cambiar_usuario),
        )
        .route(
            "/companies/{company_id}/matias-token",
            get(token::estado_token)
                .put(token::guardar_token)
                .delete(token::eliminar_token),
        )
        .layer(Extension(administracion))
}
