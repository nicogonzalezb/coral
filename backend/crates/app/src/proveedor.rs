use coral_infra::facturacion::{ErrorProveedor, ReferenciaDocumento};
use coral_infra::facturas::FacturaRegistro;

use crate::errores::{CodigoError, ErrorApp};
use crate::titular::FalloTitular;

pub fn referencia_desde_factura(registro: &FacturaRegistro) -> ReferenciaDocumento {
    ReferenciaDocumento {
        factura_id: registro.id,
        cufe: registro.cufe.clone(),
        referencia_proveedor: registro.referencia_proveedor.clone(),
        numero: registro.numero.clone(),
    }
}

pub fn error_proveedor_emision(err: ErrorProveedor) -> ErrorApp {
    match err {
        ErrorProveedor::NoDisponible | ErrorProveedor::RespuestaInvalida => ErrorApp::Proveedor,
        ErrorProveedor::Limite { retry_after_secs } => {
            ErrorApp::LimiteProveedor { retry_after_secs }
        }
        ErrorProveedor::TokenFaltante => token_faltante(),
        ErrorProveedor::TokenInvalido => token_invalido(),
        ErrorProveedor::ConfiguracionIncompleta(detalle) => ErrorApp::ConCodigo(
            CodigoError::ProviderConfigIncomplete,
            detalle_configuracion(detalle),
        ),
        ErrorProveedor::SoloProduccion => solo_produccion(),
        ErrorProveedor::CorreoRechazado => correo_rechazado(),
        ErrorProveedor::Prohibido => proveedor_prohibido(),
    }
}

pub fn error_titular_emision(fallo: FalloTitular) -> ErrorApp {
    match fallo {
        FalloTitular::TokenInvalido => ErrorApp::ConCodigo(
            CodigoError::TokenInvalid,
            "Matías rechazó el token guardado; la factura no se envió. Un administrador debe reemplazarlo.",
        ),
        FalloTitular::NitDistinto => ErrorApp::ConCodigo(
            CodigoError::TokenNitMismatch,
            "El token guardado pertenece a otro NIT; la factura no se envió. Un administrador debe reemplazarlo.",
        ),
        FalloTitular::SinVerificar => ErrorApp::ConCodigo(
            CodigoError::ProviderVerificationUnavailable,
            "No fue posible verificar el emisor con Matías; la factura no se envió. Intenta de nuevo.",
        ),
    }
}

pub fn error_proveedor_consulta(err: ErrorProveedor) -> ErrorApp {
    match err {
        ErrorProveedor::TokenFaltante => token_faltante(),
        ErrorProveedor::TokenInvalido => token_invalido(),
        ErrorProveedor::Limite { retry_after_secs } => {
            ErrorApp::LimiteProveedor { retry_after_secs }
        }
        ErrorProveedor::SoloProduccion => solo_produccion(),
        ErrorProveedor::CorreoRechazado => correo_rechazado(),
        ErrorProveedor::Prohibido => proveedor_prohibido(),
        ErrorProveedor::NoDisponible
        | ErrorProveedor::RespuestaInvalida
        | ErrorProveedor::ConfiguracionIncompleta(_) => ErrorApp::Proveedor,
    }
}

fn correo_rechazado() -> ErrorApp {
    ErrorApp::ConCodigo(
        CodigoError::EmailRecipientRejected,
        "El proveedor rechazó uno o más destinatarios de correo.",
    )
}

fn proveedor_prohibido() -> ErrorApp {
    ErrorApp::ConCodigo(
        CodigoError::ProviderForbidden,
        "La cuenta del proveedor no tiene permiso para esta operación.",
    )
}

fn solo_produccion() -> ErrorApp {
    ErrorApp::ConCodigo(
        CodigoError::ProductionRequired,
        "La consulta de estado DIAN por track_id solo está disponible en producción.",
    )
}

fn token_faltante() -> ErrorApp {
    ErrorApp::ConCodigo(
        CodigoError::ProviderTokenMissing,
        "Falta configurar el token del proveedor de facturación.",
    )
}

fn token_invalido() -> ErrorApp {
    ErrorApp::ConCodigo(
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
