mod catalogos;
mod empresas;
mod errores;
mod extractores;
mod logo;
mod plataforma;
mod token;
mod usuarios;

use std::sync::Arc;

use axum::extract::DefaultBodyLimit;
use axum::routing::{get, patch, post};
use axum::{Extension, Router};
use coral_app::administracion::DependenciasAdministracion;
use coral_domain::logo::TAMANO_MAXIMO_LOGO;
use coral_infra::administracion::RepositorioAdministracion;
use uuid::Uuid;

use crate::app::AppState;

pub use coral_app::administracion::ServicioCasaSoftware;
pub use logo::DecodificadorLogo;

#[derive(Clone)]
pub struct Administracion {
    pub repositorio: Arc<RepositorioAdministracion>,
    pub bootstrap_admin_id: Option<Uuid>,
    pub casa_software: Option<ServicioCasaSoftware>,
    pub decodificador_logo: DecodificadorLogo,
}

impl Administracion {
    fn dependencias(&self, estado: &AppState) -> DependenciasAdministracion {
        DependenciasAdministracion {
            repositorio: self.repositorio.clone(),
            membresias: estado.membresias.clone(),
            fabrica_proveedor: estado.fabrica_proveedor.clone(),
            configuracion_emision: estado.configuracion_emision.clone(),
            casa_software: self.casa_software.clone(),
            bootstrap_admin_id: self.bootstrap_admin_id,
        }
    }
}

pub fn rutas_administracion(administracion: Administracion) -> Router<AppState> {
    Router::new()
        .route("/setup", get(empresas::estado_instalacion))
        .route(
            "/catalogs/accounting-regimes",
            get(catalogos::regimenes_contables),
        )
        .route("/companies", post(empresas::crear_empresa))
        .route(
            "/companies/{company_id}",
            get(empresas::obtener_empresa).put(empresas::actualizar_empresa),
        )
        .route(
            "/companies/{company_id}/logo",
            get(logo::obtener_logo)
                .put(logo::guardar_logo)
                .delete(logo::eliminar_logo)
                .layer(DefaultBodyLimit::max(TAMANO_MAXIMO_LOGO)),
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
        .route(
            "/companies/{company_id}/matias-connection/retry",
            post(token::reintentar_conexion),
        )
        .route("/platform/companies", get(plataforma::listar_empresas))
        .route(
            "/platform/companies/{company_id}",
            get(plataforma::consultar_empresa),
        )
        .layer(Extension(administracion))
}
