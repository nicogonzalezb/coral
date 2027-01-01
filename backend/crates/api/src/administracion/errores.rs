use axum::http::header::{HeaderValue, RETRY_AFTER};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use coral_app::administracion::ErrorCasoAdministracion;
use coral_app::FalloTitular;
use coral_domain::facturas::ErrorCampo;
use coral_domain::logo::LogoInvalido;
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
    TokenInvalid,
    TokenNitMismatch,
    CasaSoftwareUnavailable,
    LogoNotFound,
    LogoEmpty,
    LogoTooLarge,
    LogoFormatNotAllowed,
    LogoBusy,
    LogoUploadTimeout,
    ProviderUnavailable,
    ProviderRateLimited,
    InternalError,
}

#[derive(Debug)]
pub enum ErrorAdmin {
    Simple(CodigoError),
    Detalle(CodigoError, StatusCode, &'static str),
    LimiteProveedor { retry_after_secs: Option<u64> },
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

impl From<LogoInvalido> for ErrorAdmin {
    fn from(error: LogoInvalido) -> Self {
        Self::Simple(match error {
            LogoInvalido::Vacio => CodigoError::LogoEmpty,
            LogoInvalido::DemasiadoGrande => CodigoError::LogoTooLarge,
            LogoInvalido::FormatoNoPermitido => CodigoError::LogoFormatNotAllowed,
        })
    }
}

impl From<FalloTitular> for ErrorAdmin {
    fn from(fallo: FalloTitular) -> Self {
        Self::Simple(match fallo {
            FalloTitular::TokenInvalido => CodigoError::TokenInvalid,
            FalloTitular::NitDistinto => CodigoError::TokenNitMismatch,
            FalloTitular::SinVerificar => CodigoError::ProviderUnavailable,
        })
    }
}

impl From<ErrorCasoAdministracion> for ErrorAdmin {
    fn from(error: ErrorCasoAdministracion) -> Self {
        match error {
            ErrorCasoAdministracion::Administracion(error) => error.into(),
            ErrorCasoAdministracion::Validacion(errores) => errores.into(),
            ErrorCasoAdministracion::Titular(fallo) => fallo.into(),
            ErrorCasoAdministracion::CreacionNoAutorizada => {
                CodigoError::BootstrapNotAllowed.into()
            }
            ErrorCasoAdministracion::CatalogoNoDisponible => Self::Detalle(
                CodigoError::ProviderUnavailable,
                StatusCode::SERVICE_UNAVAILABLE,
                "No fue posible consultar el catálogo de regímenes en Matías. Intenta de nuevo.",
            ),
            ErrorCasoAdministracion::LimiteProveedor { retry_after_secs } => {
                Self::LimiteProveedor { retry_after_secs }
            }
            ErrorCasoAdministracion::Interno => CodigoError::InternalError.into(),
        }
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
            ErrorAdministracion::NitTokenDistinto => CodigoError::TokenNitMismatch,
            ErrorAdministracion::CasaSoftwareNoDisponible => CodigoError::CasaSoftwareUnavailable,
            ErrorAdministracion::RegimenSinValidar => return Self::regimen_fuera_de_catalogo(),
            ErrorAdministracion::LogoNoEncontrado => CodigoError::LogoNotFound,
            ErrorAdministracion::LogoAlmacenadoInvalido(error) => {
                tracing::error!(error = %error, "logo almacenado invalido");
                CodigoError::InternalError
            }
            ErrorAdministracion::TareaInterrumpida => CodigoError::InternalError,
            ErrorAdministracion::Infra(error) => {
                tracing::error!(error = %error, "fallo interno en administracion");
                CodigoError::InternalError
            }
        };
        Self::Simple(codigo)
    }
}

impl ErrorAdmin {
    fn regimen_fuera_de_catalogo() -> Self {
        Self::Validacion(vec![ErrorCampo::nuevo(
            vec![json!("body"), json!("regime")],
            "El régimen no corresponde a una opción activa del catálogo.",
        )])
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
                "Elimina el token de Matías antes de cambiar el ambiente o, en producción, el NIT.",
            ),
            Self::TokenEnvironmentMismatch => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "El ambiente del token no coincide con el ambiente de la empresa.",
            ),
            Self::TokenInvalid => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "Matías rechazó el token. Revisa que esté completo, vigente y asociado a una empresa.",
            ),
            Self::TokenNitMismatch => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "El token pertenece a un NIT distinto al de la empresa. No se guardó.",
            ),
            Self::CasaSoftwareUnavailable => (
                StatusCode::CONFLICT,
                "La conexión automática con Matías no está disponible en este ambiente.",
            ),
            Self::LogoNotFound => (StatusCode::NOT_FOUND, "La empresa no tiene un logo subido."),
            Self::LogoEmpty => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "El archivo del logo está vacío.",
            ),
            Self::LogoTooLarge => (
                StatusCode::PAYLOAD_TOO_LARGE,
                "El logo supera el tamaño máximo de 1 MiB.",
            ),
            Self::LogoFormatNotAllowed => (
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "El logo debe ser una imagen PNG o JPEG completa, de hasta 4096 píxeles por lado.",
            ),
            Self::LogoBusy => (
                StatusCode::TOO_MANY_REQUESTS,
                "Estamos procesando otro logo. Intenta de nuevo en unos momentos.",
            ),
            Self::LogoUploadTimeout => (
                StatusCode::REQUEST_TIMEOUT,
                "La subida del logo tardó demasiado. Revisa tu conexión e intenta de nuevo.",
            ),
            Self::ProviderUnavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                "No fue posible verificar el token con Matías. No se guardó; intenta de nuevo.",
            ),
            Self::ProviderRateLimited => (
                StatusCode::TOO_MANY_REQUESTS,
                "Matías limitó las solicitudes. Intenta de nuevo en unos momentos.",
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
        let (codigo, status, detalle, retry_after_secs): (
            CodigoError,
            StatusCode,
            Value,
            Option<u64>,
        ) = match self {
            Self::Simple(codigo) => {
                let (status, texto) = codigo.estado_y_detalle();
                (codigo, status, json!(texto), None)
            }
            Self::Detalle(codigo, status, texto) => (codigo, status, json!(texto), None),
            Self::LimiteProveedor { retry_after_secs } => (
                CodigoError::ProviderRateLimited,
                StatusCode::TOO_MANY_REQUESTS,
                json!("Matías limitó las solicitudes. Intenta de nuevo en unos momentos."),
                retry_after_secs,
            ),
            Self::Validacion(errores) => (
                CodigoError::ValidationFailed,
                StatusCode::UNPROCESSABLE_ENTITY,
                json!(errores),
                None,
            ),
        };
        tracing::warn!(
            operacion = "administracion",
            codigo = ?codigo,
            status = status.as_u16(),
            "solicitud de administracion rechazada"
        );
        let mut respuesta =
            (status, Json(json!({ "code": codigo, "detail": detalle }))).into_response();
        if let Some(segundos) = retry_after_secs {
            if let Ok(valor) = HeaderValue::from_str(&segundos.to_string()) {
                respuesta.headers_mut().insert(RETRY_AFTER, valor);
            }
        }
        respuesta
    }
}
