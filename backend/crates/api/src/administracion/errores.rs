use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use coral_domain::facturas::ErrorCampo;
use coral_infra::administracion::ErrorAdministracion;
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CodigoError {
    Unauthenticated,
    AuthUnavailable,
    Forbidden,
    NotFound,
    ValidationFailed,
    BootstrapNotAllowed,
    CompanyAlreadyExists,
    NitInUse,
    NitLocked,
    EnvironmentLocked,
    UserAlreadyMember,
    LastActiveAdmin,
    InvoicesInFlight,
    TokenMustBeRemoved,
    TokenEnvironmentMismatch,
    InternalError,
}

#[derive(Debug)]
pub enum ErrorAdmin {
    Simple(CodigoError),
    Validacion(Vec<ErrorCampo>),
}

impl From<CodigoError> for ErrorAdmin {
    fn from(codigo: CodigoError) -> Self {
        Self::Simple(codigo)
    }
}

impl From<Vec<ErrorCampo>> for ErrorAdmin {
    fn from(errores: Vec<ErrorCampo>) -> Self {
        Self::Validacion(errores)
    }
}

impl From<ErrorAdministracion> for ErrorAdmin {
    fn from(error: ErrorAdministracion) -> Self {
        let codigo = match error {
            ErrorAdministracion::NoEncontrado => CodigoError::NotFound,
            ErrorAdministracion::RolInsuficiente => CodigoError::Forbidden,
            ErrorAdministracion::EmpresaYaExiste => CodigoError::CompanyAlreadyExists,
            ErrorAdministracion::NitEnUso => CodigoError::NitInUse,
            ErrorAdministracion::NitBloqueado => CodigoError::NitLocked,
            ErrorAdministracion::AmbienteBloqueado => CodigoError::EnvironmentLocked,
            ErrorAdministracion::UsuarioYaExiste => CodigoError::UserAlreadyMember,
            ErrorAdministracion::UltimoAdmin => CodigoError::LastActiveAdmin,
            ErrorAdministracion::FacturasEnCurso => CodigoError::InvoicesInFlight,
            ErrorAdministracion::TokenPresente => CodigoError::TokenMustBeRemoved,
            ErrorAdministracion::AmbienteTokenDistinto => CodigoError::TokenEnvironmentMismatch,
            ErrorAdministracion::Infra(error) => {
                tracing::error!(error = %error, "fallo interno en administracion");
                CodigoError::InternalError
            }
        };
        Self::Simple(codigo)
    }
}

impl CodigoError {
    fn estado_y_detalle(self) -> (StatusCode, &'static str) {
        match self {
            Self::Unauthenticated => (StatusCode::UNAUTHORIZED, "Token inválido o expirado."),
            Self::AuthUnavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                "Autenticación no disponible temporalmente.",
            ),
            Self::Forbidden => (StatusCode::FORBIDDEN, "Tu rol no permite esta acción."),
            Self::NotFound => (StatusCode::NOT_FOUND, "No encontrado."),
            Self::ValidationFailed => (StatusCode::UNPROCESSABLE_ENTITY, "Revisa los campos."),
            Self::BootstrapNotAllowed => (
                StatusCode::FORBIDDEN,
                "Tu usuario no está autorizado para crear la empresa de esta instalación.",
            ),
            Self::CompanyAlreadyExists => (
                StatusCode::CONFLICT,
                "Esta instalación ya tiene una empresa.",
            ),
            Self::NitInUse => (StatusCode::CONFLICT, "Ese NIT ya está registrado."),
            Self::NitLocked => (
                StatusCode::CONFLICT,
                "El NIT no se puede cambiar: ya hay facturas emitidas o en emisión.",
            ),
            Self::EnvironmentLocked => (
                StatusCode::CONFLICT,
                "El ambiente no se puede cambiar: ya hay facturas emitidas o en emisión.",
            ),
            Self::UserAlreadyMember => (
                StatusCode::CONFLICT,
                "Ese usuario ya pertenece a la empresa. Cambia su rol o reactívalo.",
            ),
            Self::LastActiveAdmin => (
                StatusCode::CONFLICT,
                "La empresa necesita al menos un administrador activo.",
            ),
            Self::InvoicesInFlight => (
                StatusCode::CONFLICT,
                "Hay facturas en envío o con resultado por confirmar. Concílialas antes de eliminar el token.",
            ),
            Self::TokenMustBeRemoved => (
                StatusCode::CONFLICT,
                "Elimina el token de Matías antes de cambiar el ambiente.",
            ),
            Self::TokenEnvironmentMismatch => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "El ambiente del token no coincide con el ambiente de la empresa.",
            ),
            Self::InternalError => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Error interno del servidor.",
            ),
        }
    }
}

impl IntoResponse for ErrorAdmin {
    fn into_response(self) -> Response {
        let (codigo, status, detalle): (CodigoError, StatusCode, Value) = match self {
            Self::Simple(codigo) => {
                let (status, texto) = codigo.estado_y_detalle();
                (codigo, status, json!(texto))
            }
            Self::Validacion(errores) => (
                CodigoError::ValidationFailed,
                StatusCode::UNPROCESSABLE_ENTITY,
                json!(errores),
            ),
        };
        tracing::warn!(
            operacion = "administracion",
            codigo = ?codigo,
            status = status.as_u16(),
            "solicitud de administracion rechazada"
        );
        (status, Json(json!({ "code": codigo, "detail": detalle }))).into_response()
    }
}
