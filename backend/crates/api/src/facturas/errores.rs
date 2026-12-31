use axum::http::header::{HeaderValue, RETRY_AFTER};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use coral_app::ErrorApp;
use coral_domain::facturas::ErrorCampo;
use serde_json::{json, Value};

pub use coral_app::CodigoError;

pub trait EstadoHttp {
    fn status_code(self) -> StatusCode;
}

impl EstadoHttp for CodigoError {
    fn status_code(self) -> StatusCode {
        match self {
            Self::IdempotencyKeyInvalid | Self::IdempotencyKeyRequired => StatusCode::BAD_REQUEST,
            Self::Forbidden | Self::ProviderForbidden => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::InvoiceNotEditable
            | Self::ContentLocked
            | Self::CreditNoteExceedsBalance
            | Self::CreditNoteOutdated
            | Self::CreditNoteStateChanged
            | Self::DebitNoteOutdated
            | Self::DebitNoteStateChanged
            | Self::EmissionInProgress
            | Self::IdempotencyKeyReused
            | Self::InvalidState
            | Self::InvoiceMissingCufe
            | Self::InvoiceNotAuthorized
            | Self::InvoiceOutdated
            | Self::InvoiceReferenceIncomplete
            | Self::InvoiceStateChanged
            | Self::ProductionRequired
            | Self::ProviderConfigIncomplete
            | Self::ProviderTokenMissing
            | Self::TokenInvalid
            | Self::TokenNitMismatch => StatusCode::CONFLICT,
            Self::ValidationFailed
            | Self::CreditNoteNotIssuable
            | Self::CreditNoteResolutionMissing
            | Self::DebitNoteNotIssuable
            | Self::DebitNoteResolutionMissing
            | Self::EmailRecipientRejected
            | Self::InvoiceNotIssuable => StatusCode::UNPROCESSABLE_ENTITY,
            Self::ProviderRateLimited => StatusCode::TOO_MANY_REQUESTS,
            Self::InternalError => StatusCode::INTERNAL_SERVER_ERROR,
            Self::ProviderUnavailable => StatusCode::BAD_GATEWAY,
            Self::ProviderVerificationUnavailable => StatusCode::SERVICE_UNAVAILABLE,
        }
    }
}

#[derive(Debug)]
pub enum ErrorApi {
    NoEncontrado,
    Prohibido,
    ConflictoEditable,
    Validacion(Vec<ErrorCampo>),
    ConCodigo(CodigoError, &'static str),
    LimiteProveedor { retry_after_secs: Option<u64> },
    Interno,
    Proveedor,
}

impl ErrorApi {
    pub fn no_encontrado() -> Self {
        Self::NoEncontrado
    }

    pub fn status_code(&self) -> StatusCode {
        match self {
            Self::NoEncontrado => CodigoError::NotFound.status_code(),
            Self::Prohibido => CodigoError::Forbidden.status_code(),
            Self::ConflictoEditable => CodigoError::InvoiceNotEditable.status_code(),
            Self::Validacion(_) => CodigoError::ValidationFailed.status_code(),
            Self::ConCodigo(codigo, _) => codigo.status_code(),
            Self::LimiteProveedor { .. } => CodigoError::ProviderRateLimited.status_code(),
            Self::Interno => CodigoError::InternalError.status_code(),
            Self::Proveedor => CodigoError::ProviderUnavailable.status_code(),
        }
    }

    fn estado_y_detalle(self) -> (StatusCode, Value) {
        match self {
            Self::NoEncontrado => detalle_fijo(CodigoError::NotFound, "No encontrado."),
            Self::Prohibido => {
                detalle_fijo(CodigoError::Forbidden, "Tu rol no permite esta acción.")
            }
            Self::ConflictoEditable => detalle_fijo(
                CodigoError::InvoiceNotEditable,
                "La factura ya no es editable.",
            ),
            Self::Validacion(errores) => (
                CodigoError::ValidationFailed.status_code(),
                json!({ "code": CodigoError::ValidationFailed, "detail": errores }),
            ),
            Self::ConCodigo(codigo, texto) => detalle_fijo(codigo, texto),
            Self::LimiteProveedor { .. } => detalle_fijo(
                CodigoError::ProviderRateLimited,
                "El proveedor de facturación limitó las solicitudes. Intenta de nuevo más tarde.",
            ),
            Self::Interno => {
                detalle_fijo(CodigoError::InternalError, "Error interno del servidor.")
            }
            Self::Proveedor => detalle_fijo(
                CodigoError::ProviderUnavailable,
                "El proveedor de facturación no está disponible.",
            ),
        }
    }
}

impl From<ErrorApp> for ErrorApi {
    fn from(error: ErrorApp) -> Self {
        match error {
            ErrorApp::NoEncontrado => Self::NoEncontrado,
            ErrorApp::Prohibido => Self::Prohibido,
            ErrorApp::ConflictoEditable => Self::ConflictoEditable,
            ErrorApp::Validacion(errores) => Self::Validacion(errores),
            ErrorApp::ConCodigo(codigo, detalle) => Self::ConCodigo(codigo, detalle),
            ErrorApp::LimiteProveedor { retry_after_secs } => {
                Self::LimiteProveedor { retry_after_secs }
            }
            ErrorApp::Interno => Self::Interno,
            ErrorApp::Proveedor => Self::Proveedor,
        }
    }
}

fn detalle_fijo(codigo: CodigoError, texto: &'static str) -> (StatusCode, Value) {
    (
        codigo.status_code(),
        json!({ "code": codigo, "detail": texto }),
    )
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

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;
    use axum::http::header::RETRY_AFTER;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use coral_domain::facturas::ErrorCampo;
    use serde_json::{json, Value};

    use super::{CodigoError, ErrorApi, ErrorApp, EstadoHttp};

    fn esperado_codigo(codigo: CodigoError) -> (StatusCode, &'static str) {
        match codigo {
            CodigoError::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            CodigoError::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
            CodigoError::InvoiceNotEditable => (StatusCode::CONFLICT, "invoice_not_editable"),
            CodigoError::ValidationFailed => {
                (StatusCode::UNPROCESSABLE_ENTITY, "validation_failed")
            }
            CodigoError::ProviderRateLimited => {
                (StatusCode::TOO_MANY_REQUESTS, "provider_rate_limited")
            }
            CodigoError::InternalError => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error"),
            CodigoError::ProviderUnavailable => (StatusCode::BAD_GATEWAY, "provider_unavailable"),
            CodigoError::ProviderVerificationUnavailable => {
                (StatusCode::SERVICE_UNAVAILABLE, "provider_unavailable")
            }
            CodigoError::ContentLocked => (StatusCode::CONFLICT, "content_locked"),
            CodigoError::CreditNoteExceedsBalance => {
                (StatusCode::CONFLICT, "credit_note_exceeds_balance")
            }
            CodigoError::CreditNoteNotIssuable => {
                (StatusCode::UNPROCESSABLE_ENTITY, "credit_note_not_issuable")
            }
            CodigoError::CreditNoteOutdated => (StatusCode::CONFLICT, "credit_note_outdated"),
            CodigoError::CreditNoteResolutionMissing => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "credit_note_resolution_missing",
            ),
            CodigoError::CreditNoteStateChanged => {
                (StatusCode::CONFLICT, "credit_note_state_changed")
            }
            CodigoError::DebitNoteNotIssuable => {
                (StatusCode::UNPROCESSABLE_ENTITY, "debit_note_not_issuable")
            }
            CodigoError::DebitNoteOutdated => (StatusCode::CONFLICT, "debit_note_outdated"),
            CodigoError::DebitNoteResolutionMissing => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "debit_note_resolution_missing",
            ),
            CodigoError::DebitNoteStateChanged => {
                (StatusCode::CONFLICT, "debit_note_state_changed")
            }
            CodigoError::EmailRecipientRejected => {
                (StatusCode::UNPROCESSABLE_ENTITY, "email_recipient_rejected")
            }
            CodigoError::EmissionInProgress => (StatusCode::CONFLICT, "emission_in_progress"),
            CodigoError::IdempotencyKeyInvalid => {
                (StatusCode::BAD_REQUEST, "idempotency_key_invalid")
            }
            CodigoError::IdempotencyKeyRequired => {
                (StatusCode::BAD_REQUEST, "idempotency_key_required")
            }
            CodigoError::IdempotencyKeyReused => (StatusCode::CONFLICT, "idempotency_key_reused"),
            CodigoError::InvalidState => (StatusCode::CONFLICT, "invalid_state"),
            CodigoError::InvoiceMissingCufe => (StatusCode::CONFLICT, "invoice_missing_cufe"),
            CodigoError::InvoiceNotAuthorized => (StatusCode::CONFLICT, "invoice_not_authorized"),
            CodigoError::InvoiceNotIssuable => {
                (StatusCode::UNPROCESSABLE_ENTITY, "invoice_not_issuable")
            }
            CodigoError::InvoiceOutdated => (StatusCode::CONFLICT, "invoice_outdated"),
            CodigoError::InvoiceReferenceIncomplete => {
                (StatusCode::CONFLICT, "invoice_reference_incomplete")
            }
            CodigoError::InvoiceStateChanged => (StatusCode::CONFLICT, "invoice_state_changed"),
            CodigoError::ProductionRequired => (StatusCode::CONFLICT, "production_required"),
            CodigoError::ProviderConfigIncomplete => {
                (StatusCode::CONFLICT, "provider_config_incomplete")
            }
            CodigoError::ProviderForbidden => (StatusCode::FORBIDDEN, "provider_forbidden"),
            CodigoError::ProviderTokenMissing => (StatusCode::CONFLICT, "provider_token_missing"),
            CodigoError::TokenInvalid => (StatusCode::CONFLICT, "token_invalid"),
            CodigoError::TokenNitMismatch => (StatusCode::CONFLICT, "token_nit_mismatch"),
        }
    }

    const TODOS_LOS_CODIGOS: &[CodigoError] = &[
        CodigoError::NotFound,
        CodigoError::Forbidden,
        CodigoError::InvoiceNotEditable,
        CodigoError::ValidationFailed,
        CodigoError::ProviderRateLimited,
        CodigoError::InternalError,
        CodigoError::ProviderUnavailable,
        CodigoError::ProviderVerificationUnavailable,
        CodigoError::ContentLocked,
        CodigoError::CreditNoteExceedsBalance,
        CodigoError::CreditNoteNotIssuable,
        CodigoError::CreditNoteOutdated,
        CodigoError::CreditNoteResolutionMissing,
        CodigoError::CreditNoteStateChanged,
        CodigoError::DebitNoteNotIssuable,
        CodigoError::DebitNoteOutdated,
        CodigoError::DebitNoteResolutionMissing,
        CodigoError::DebitNoteStateChanged,
        CodigoError::EmailRecipientRejected,
        CodigoError::EmissionInProgress,
        CodigoError::IdempotencyKeyInvalid,
        CodigoError::IdempotencyKeyRequired,
        CodigoError::IdempotencyKeyReused,
        CodigoError::InvalidState,
        CodigoError::InvoiceMissingCufe,
        CodigoError::InvoiceNotAuthorized,
        CodigoError::InvoiceNotIssuable,
        CodigoError::InvoiceOutdated,
        CodigoError::InvoiceReferenceIncomplete,
        CodigoError::InvoiceStateChanged,
        CodigoError::ProductionRequired,
        CodigoError::ProviderConfigIncomplete,
        CodigoError::ProviderForbidden,
        CodigoError::ProviderTokenMissing,
        CodigoError::TokenInvalid,
        CodigoError::TokenNitMismatch,
    ];

    async fn respuesta_a_estado_y_json(error: ErrorApi) -> (StatusCode, Value) {
        let respuesta = error.into_response();
        let status = respuesta.status();
        let bytes = to_bytes(respuesta.into_body(), 1024 * 1024)
            .await
            .expect("cuerpo valido");
        let cuerpo: Value = serde_json::from_slice(&bytes).expect("json valido");
        (status, cuerpo)
    }

    #[tokio::test]
    async fn cada_variante_de_codigo_error_serializa_code_y_status_exactos() {
        for &codigo in TODOS_LOS_CODIGOS {
            let (status_esperado, texto_esperado) = esperado_codigo(codigo);
            assert_eq!(codigo.status_code(), status_esperado);
            assert_eq!(json!(codigo), Value::String(texto_esperado.to_owned()));

            let error = ErrorApi::ConCodigo(codigo, "Detalle de prueba.");
            assert_eq!(StatusCode::from(&error), status_esperado);

            let (status, cuerpo) = respuesta_a_estado_y_json(error).await;
            assert_eq!(status, status_esperado);
            assert_eq!(
                cuerpo,
                json!({
                    "code": texto_esperado,
                    "detail": "Detalle de prueba."
                })
            );
        }
    }

    #[tokio::test]
    async fn variantes_fijas_de_error_api_preservan_status_codigo_y_detalle() {
        let casos = vec![
            (
                ErrorApi::NoEncontrado,
                StatusCode::NOT_FOUND,
                json!({ "code": "not_found", "detail": "No encontrado." }),
            ),
            (
                ErrorApi::Prohibido,
                StatusCode::FORBIDDEN,
                json!({ "code": "forbidden", "detail": "Tu rol no permite esta acción." }),
            ),
            (
                ErrorApi::ConflictoEditable,
                StatusCode::CONFLICT,
                json!({ "code": "invoice_not_editable", "detail": "La factura ya no es editable." }),
            ),
            (
                ErrorApi::Validacion(vec![ErrorCampo::nuevo(
                    vec![Value::String("body".to_owned())],
                    "Valor inválido.",
                )]),
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({
                    "code": "validation_failed",
                    "detail": [{ "loc": ["body"], "msg": "Valor inválido." }]
                }),
            ),
            (
                ErrorApi::Interno,
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({ "code": "internal_error", "detail": "Error interno del servidor." }),
            ),
            (
                ErrorApi::Proveedor,
                StatusCode::BAD_GATEWAY,
                json!({
                    "code": "provider_unavailable",
                    "detail": "El proveedor de facturación no está disponible."
                }),
            ),
        ];

        for (error, status_esperado, cuerpo_esperado) in casos {
            assert_eq!(StatusCode::from(&error), status_esperado);
            let (status, cuerpo) = respuesta_a_estado_y_json(error).await;
            assert_eq!(status, status_esperado);
            assert_eq!(cuerpo, cuerpo_esperado);
        }
    }

    #[test]
    fn errores_de_casos_de_uso_conservan_su_status_http() {
        for (error, status) in [
            (ErrorApp::NoEncontrado, StatusCode::NOT_FOUND),
            (ErrorApp::Prohibido, StatusCode::FORBIDDEN),
            (ErrorApp::ConflictoEditable, StatusCode::CONFLICT),
            (
                ErrorApp::Validacion(Vec::new()),
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (
                ErrorApp::ConCodigo(CodigoError::InvoiceNotIssuable, "detalle"),
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (
                ErrorApp::LimiteProveedor {
                    retry_after_secs: Some(45),
                },
                StatusCode::TOO_MANY_REQUESTS,
            ),
            (ErrorApp::Interno, StatusCode::INTERNAL_SERVER_ERROR),
            (ErrorApp::Proveedor, StatusCode::BAD_GATEWAY),
        ] {
            assert_eq!(ErrorApi::from(error).status_code(), status);
        }
    }

    #[tokio::test]
    async fn limite_proveedor_incluye_retry_after_cuando_existe() {
        let respuesta_con_header = ErrorApi::LimiteProveedor {
            retry_after_secs: Some(45),
        }
        .into_response();
        assert_eq!(respuesta_con_header.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            respuesta_con_header
                .headers()
                .get(RETRY_AFTER)
                .and_then(|v| v.to_str().ok()),
            Some("45")
        );

        let respuesta_sin_header = ErrorApi::LimiteProveedor {
            retry_after_secs: None,
        }
        .into_response();
        assert_eq!(respuesta_sin_header.status(), StatusCode::TOO_MANY_REQUESTS);
        assert!(respuesta_sin_header.headers().get(RETRY_AFTER).is_none());
        let bytes = to_bytes(respuesta_sin_header.into_body(), 1024 * 1024)
            .await
            .expect("cuerpo valido");
        let cuerpo: Value = serde_json::from_slice(&bytes).expect("json valido");
        assert_eq!(
            cuerpo,
            json!({
                "code": "provider_rate_limited",
                "detail": "El proveedor de facturación limitó las solicitudes. Intenta de nuevo más tarde."
            })
        );
    }
}
