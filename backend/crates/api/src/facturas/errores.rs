use axum::http::header::{HeaderValue, RETRY_AFTER};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use coral_domain::facturas::ErrorCampo;
use serde_json::{json, Value};

#[derive(Debug)]
pub enum ErrorApi {
    NoEncontrado,
    Prohibido,
    ConflictoEditable,
    Validacion(Vec<ErrorCampo>),
    ConCodigo(StatusCode, &'static str, &'static str),
    LimiteProveedor { retry_after_secs: Option<u64> },
    Interno,
    Proveedor,
}

impl ErrorApi {
    pub fn no_encontrado() -> Self {
        Self::NoEncontrado
    }

    fn estado_y_detalle(self) -> (StatusCode, Value) {
        match self {
            Self::NoEncontrado => {
                detalle_fijo(StatusCode::NOT_FOUND, "not_found", "No encontrado.")
            }
            Self::Prohibido => detalle_fijo(
                StatusCode::FORBIDDEN,
                "forbidden",
                "Tu rol no permite esta acción.",
            ),
            Self::ConflictoEditable => detalle_fijo(
                StatusCode::CONFLICT,
                "invoice_not_editable",
                "La factura ya no es editable.",
            ),
            Self::Validacion(errores) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({ "code": "validation_failed", "detail": errores }),
            ),
            Self::ConCodigo(status, codigo, texto) => detalle_fijo(status, codigo, texto),
            Self::LimiteProveedor { .. } => detalle_fijo(
                StatusCode::TOO_MANY_REQUESTS,
                "provider_rate_limited",
                "El proveedor de facturación limitó las solicitudes. Intenta de nuevo más tarde.",
            ),
            Self::Interno => detalle_fijo(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
                "Error interno del servidor.",
            ),
            Self::Proveedor => detalle_fijo(
                StatusCode::BAD_GATEWAY,
                "provider_unavailable",
                "El proveedor de facturación no está disponible.",
            ),
        }
    }
}

fn detalle_fijo(
    status: StatusCode,
    codigo: &'static str,
    texto: &'static str,
) -> (StatusCode, Value) {
    (status, json!({ "code": codigo, "detail": texto }))
}

impl IntoResponse for ErrorApi {
    fn into_response(self) -> Response {
        let retry_after_secs = match &self {
            Self::LimiteProveedor { retry_after_secs } => *retry_after_secs,
            _ => None,
        };
        let (status, cuerpo) = self.estado_y_detalle();
        let mut respuesta = (status, Json(cuerpo)).into_response();
        if let Some(segundos) = retry_after_secs {
            if let Ok(valor) = HeaderValue::from_str(&segundos.to_string()) {
                respuesta.headers_mut().insert(RETRY_AFTER, valor);
            }
        }
        respuesta
    }
}

pub fn registrar_resultado(
    operacion: &'static str,
    empresa_id: uuid::Uuid,
    factura_id: Option<uuid::Uuid>,
    usuario_id: uuid::Uuid,
    status: StatusCode,
    error_kind: Option<&'static str>,
) {
    if status.is_server_error() {
        log_resultado_error(
            operacion, empresa_id, factura_id, usuario_id, status, error_kind,
        );
    } else if matches!(status.as_u16(), 403 | 404 | 409 | 422 | 429) {
        log_resultado_warn(operacion, empresa_id, factura_id, usuario_id, status);
    } else {
        log_resultado_info(operacion, empresa_id, factura_id, usuario_id, status);
    }
}

fn log_resultado_error(
    operacion: &'static str,
    empresa_id: uuid::Uuid,
    factura_id: Option<uuid::Uuid>,
    usuario_id: uuid::Uuid,
    status: StatusCode,
    error_kind: Option<&'static str>,
) {
    tracing::error!(
        operacion,
        empresa_id = %empresa_id,
        factura_id = ?factura_id,
        usuario_id = %usuario_id,
        status = status.as_u16(),
        error_kind = ?error_kind,
        "resultado solicitud facturas"
    );
}

fn log_resultado_warn(
    operacion: &'static str,
    empresa_id: uuid::Uuid,
    factura_id: Option<uuid::Uuid>,
    usuario_id: uuid::Uuid,
    status: StatusCode,
) {
    tracing::warn!(
        operacion,
        empresa_id = %empresa_id,
        factura_id = ?factura_id,
        usuario_id = %usuario_id,
        status = status.as_u16(),
        "resultado solicitud facturas"
    );
}

fn log_resultado_info(
    operacion: &'static str,
    empresa_id: uuid::Uuid,
    factura_id: Option<uuid::Uuid>,
    usuario_id: uuid::Uuid,
    status: StatusCode,
) {
    tracing::info!(
        operacion,
        empresa_id = %empresa_id,
        factura_id = ?factura_id,
        usuario_id = %usuario_id,
        status = status.as_u16(),
        "resultado solicitud facturas"
    );
}
