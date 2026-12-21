use axum::http::StatusCode;
use coral_infra::facturacion::ErrorProveedor;
use coral_infra::facturacion::{ReferenciaDocumento, TipoDocumento};
use coral_infra::facturas::FacturaRegistro;

use super::errores::ErrorApi;
use crate::titular::FalloTitular;

pub fn referencia_desde_factura(registro: &FacturaRegistro) -> ReferenciaDocumento {
    ReferenciaDocumento {
        factura_id: registro.id,
        cufe: registro.cufe.clone(),
        referencia_proveedor: registro.referencia_proveedor.clone(),
        numero: registro.numero.clone(),
    }
}

pub fn tipo_documento_desde_kind(kind: &str) -> Result<TipoDocumento, ErrorApi> {
    match kind {
        "pdf" => Ok(TipoDocumento::Pdf),
        "xml" => Ok(TipoDocumento::Xml),
        "attached" => Ok(TipoDocumento::Attached),
        _ => Err(ErrorApi::no_encontrado()),
    }
}

pub fn error_proveedor_emision(err: ErrorProveedor) -> ErrorApi {
    match err {
        ErrorProveedor::NoDisponible | ErrorProveedor::RespuestaInvalida => ErrorApi::Proveedor,
        ErrorProveedor::Limite { retry_after_secs } => {
            ErrorApi::LimiteProveedor { retry_after_secs }
        }
        ErrorProveedor::TokenFaltante => token_faltante(),
        ErrorProveedor::TokenInvalido => token_invalido(),
        ErrorProveedor::ConfiguracionIncompleta(detalle) => ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "provider_config_incomplete",
            detalle_configuracion(detalle),
        ),
        ErrorProveedor::SoloProduccion => solo_produccion(),
        ErrorProveedor::CorreoRechazado => correo_rechazado(),
        ErrorProveedor::Prohibido => proveedor_prohibido(),
    }
}

pub fn error_titular_emision(fallo: FalloTitular) -> ErrorApi {
    match fallo {
        FalloTitular::TokenInvalido => ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "token_invalid",
            "Matías rechazó el token guardado; la factura no se envió. Un administrador debe reemplazarlo.",
        ),
        FalloTitular::NitDistinto => ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "token_nit_mismatch",
            "El token guardado pertenece a otro NIT; la factura no se envió. Un administrador debe reemplazarlo.",
        ),
        FalloTitular::SinVerificar => ErrorApi::ConCodigo(
            StatusCode::SERVICE_UNAVAILABLE,
            "provider_unavailable",
            "No fue posible verificar el emisor con Matías; la factura no se envió. Intenta de nuevo.",
        ),
    }
}

pub fn error_proveedor_consulta(err: ErrorProveedor) -> ErrorApi {
    match err {
        ErrorProveedor::TokenFaltante => token_faltante(),
        ErrorProveedor::TokenInvalido => token_invalido(),
        ErrorProveedor::Limite { retry_after_secs } => {
            ErrorApi::LimiteProveedor { retry_after_secs }
        }
        ErrorProveedor::SoloProduccion => solo_produccion(),
        ErrorProveedor::CorreoRechazado => correo_rechazado(),
        ErrorProveedor::Prohibido => proveedor_prohibido(),
        ErrorProveedor::NoDisponible
        | ErrorProveedor::RespuestaInvalida
        | ErrorProveedor::ConfiguracionIncompleta(_) => ErrorApi::Proveedor,
    }
}

fn correo_rechazado() -> ErrorApi {
    ErrorApi::ConCodigo(
        StatusCode::UNPROCESSABLE_ENTITY,
        "email_recipient_rejected",
        "El proveedor rechazó uno o más destinatarios de correo.",
    )
}

fn proveedor_prohibido() -> ErrorApi {
    ErrorApi::ConCodigo(
        StatusCode::FORBIDDEN,
        "provider_forbidden",
        "La cuenta del proveedor no tiene permiso para esta operación.",
    )
}

fn solo_produccion() -> ErrorApi {
    ErrorApi::ConCodigo(
        StatusCode::CONFLICT,
        "production_required",
        "La consulta de estado DIAN por track_id solo está disponible en producción.",
    )
}

fn token_faltante() -> ErrorApi {
    ErrorApi::ConCodigo(
        StatusCode::CONFLICT,
        "provider_token_missing",
        "Falta configurar el token del proveedor de facturación.",
    )
}

fn token_invalido() -> ErrorApi {
    ErrorApi::ConCodigo(
        StatusCode::CONFLICT,
        "token_invalid",
        "El token del proveedor de facturación no es válido.",
    )
}

fn detalle_configuracion(detalle: &'static str) -> &'static str {
    if detalle == "tipo de documento del cliente no soportado" {
        "El tipo de documento del cliente no está soportado."
    } else {
        "Falta completar la configuración de facturación."
    }
}

pub fn sanitizar_nombre_archivo(valor: &str) -> String {
    valor
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}
