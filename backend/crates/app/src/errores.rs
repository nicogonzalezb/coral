use coral_domain::facturas::ErrorCampo;
use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CodigoError {
    NotFound,
    Forbidden,
    InvoiceNotEditable,
    ValidationFailed,
    ProviderRateLimited,
    InternalError,
    ProviderUnavailable,
    #[serde(rename = "provider_unavailable")]
    ProviderVerificationUnavailable,
    ContentLocked,
    CreditNoteExceedsBalance,
    CreditNoteNotIssuable,
    CreditNoteOutdated,
    CreditNoteResolutionMissing,
    CreditNoteStateChanged,
    DebitNoteNotIssuable,
    DebitNoteOutdated,
    DebitNoteResolutionMissing,
    DebitNoteStateChanged,
    EmailRecipientRejected,
    EmissionInProgress,
    IdempotencyKeyInvalid,
    IdempotencyKeyRequired,
    IdempotencyKeyReused,
    InvalidState,
    InvoiceMissingCufe,
    InvoiceNotAuthorized,
    InvoiceNotIssuable,
    InvoiceOutdated,
    InvoiceReferenceIncomplete,
    InvoiceStateChanged,
    ProductionRequired,
    ProviderConfigIncomplete,
    ProviderForbidden,
    ProviderTokenMissing,
    TokenInvalid,
    TokenNitMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ErrorApp {
    #[error("no encontrado")]
    NoEncontrado,
    #[error("el rol no permite la accion")]
    Prohibido,
    #[error("el documento ya no es editable")]
    ConflictoEditable,
    #[error("datos invalidos")]
    Validacion(Vec<ErrorCampo>),
    #[error("{1}")]
    ConCodigo(CodigoError, &'static str),
    #[error("el proveedor limito las solicitudes")]
    LimiteProveedor { retry_after_secs: Option<u64> },
    #[error("error interno")]
    Interno,
    #[error("el proveedor no esta disponible")]
    Proveedor,
}

impl ErrorApp {
    pub fn no_encontrado() -> Self {
        Self::NoEncontrado
    }
}
