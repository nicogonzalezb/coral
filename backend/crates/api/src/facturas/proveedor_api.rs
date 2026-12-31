use coral_infra::facturacion::ErrorProveedor;
use coral_infra::facturacion::{ReferenciaDocumento, TipoDocumento};
use coral_infra::facturas::FacturaRegistro;

use super::errores::{CodigoError, ErrorApi};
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
            CodigoError::ProviderConfigIncomplete,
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
            CodigoError::TokenInvalid,
            "Matías rechazó el token guardado; la factura no se envió. Un administrador debe reemplazarlo.",
        ),
        FalloTitular::NitDistinto => ErrorApi::ConCodigo(
            CodigoError::TokenNitMismatch,
            "El token guardado pertenece a otro NIT; la factura no se envió. Un administrador debe reemplazarlo.",
        ),
        FalloTitular::SinVerificar => ErrorApi::ConCodigo(
            CodigoError::ProviderVerificationUnavailable,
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
        CodigoError::EmailRecipientRejected,
        "El proveedor rechazó uno o más destinatarios de correo.",
    )
}

fn proveedor_prohibido() -> ErrorApi {
    ErrorApi::ConCodigo(
        CodigoError::ProviderForbidden,
        "La cuenta del proveedor no tiene permiso para esta operación.",
    )
}

fn solo_produccion() -> ErrorApi {
    ErrorApi::ConCodigo(
        CodigoError::ProductionRequired,
        "La consulta de estado DIAN por track_id solo está disponible en producción.",
    )
}

fn token_faltante() -> ErrorApi {
    ErrorApi::ConCodigo(
        CodigoError::ProviderTokenMissing,
        "Falta configurar el token del proveedor de facturación.",
    )
}

fn token_invalido() -> ErrorApi {
    ErrorApi::ConCodigo(
        CodigoError::TokenInvalid,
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
