use thiserror::Error;

#[derive(Debug, Error)]
pub enum ErrorProveedor {
    #[error("falta el token del proveedor de facturación")]
    TokenFaltante,
    #[error("token del proveedor de facturación inválido")]
    TokenInvalido,
    #[error("configuración incompleta: {0}")]
    ConfiguracionIncompleta(&'static str),
    #[error("el proveedor de facturación no está disponible")]
    NoDisponible,
    #[error("respuesta del proveedor inválida")]
    RespuestaInvalida,
    #[error("límite de solicitudes al proveedor; espere e intente de nuevo")]
    Limite { retry_after_secs: Option<u64> },
    #[error("la operación solo está disponible en producción")]
    SoloProduccion,
    #[error("el proveedor rechazó uno o más destinatarios de correo")]
    CorreoRechazado,
    #[error("el proveedor prohibió la operación")]
    Prohibido,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorDestinatariosCorreo {
    ListaVacia,
    DemasiadosDestinatarios,
    FormatoInvalido,
    LongitudInsuficiente,
}

impl ErrorDestinatariosCorreo {
    pub fn mensaje(self) -> &'static str {
        match self {
            Self::ListaVacia => "debe indicar al menos un destinatario de correo",
            Self::DemasiadosDestinatarios => "no puede indicar más de 20 destinatarios de correo",
            Self::FormatoInvalido => "uno o más destinatarios de correo tienen formato inválido",
            Self::LongitudInsuficiente => "la lista de destinatarios de correo es demasiado corta",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ErrorDestinatariosCorreo, ErrorProveedor};

    #[test]
    fn error_destinatarios_correo_devuelve_mensajes_esperados() {
        assert_eq!(
            ErrorDestinatariosCorreo::ListaVacia.mensaje(),
            "debe indicar al menos un destinatario de correo"
        );
        assert_eq!(
            ErrorDestinatariosCorreo::DemasiadosDestinatarios.mensaje(),
            "no puede indicar más de 20 destinatarios de correo"
        );
        assert_eq!(
            ErrorDestinatariosCorreo::FormatoInvalido.mensaje(),
            "uno o más destinatarios de correo tienen formato inválido"
        );
        assert_eq!(
            ErrorDestinatariosCorreo::LongitudInsuficiente.mensaje(),
            "la lista de destinatarios de correo es demasiado corta"
        );
    }

    #[test]
    fn error_proveedor_display_cubre_todas_las_variantes() {
        assert_eq!(
            ErrorProveedor::TokenFaltante.to_string(),
            "falta el token del proveedor de facturación"
        );
        assert_eq!(
            ErrorProveedor::TokenInvalido.to_string(),
            "token del proveedor de facturación inválido"
        );
        assert_eq!(
            ErrorProveedor::ConfiguracionIncompleta("resolucion").to_string(),
            "configuración incompleta: resolucion"
        );
        assert_eq!(
            ErrorProveedor::NoDisponible.to_string(),
            "el proveedor de facturación no está disponible"
        );
        assert_eq!(
            ErrorProveedor::RespuestaInvalida.to_string(),
            "respuesta del proveedor inválida"
        );
        assert_eq!(
            ErrorProveedor::Limite {
                retry_after_secs: Some(30),
            }
            .to_string(),
            "límite de solicitudes al proveedor; espere e intente de nuevo"
        );
        assert_eq!(
            ErrorProveedor::Limite {
                retry_after_secs: None,
            }
            .to_string(),
            "límite de solicitudes al proveedor; espere e intente de nuevo"
        );
        assert_eq!(
            ErrorProveedor::SoloProduccion.to_string(),
            "la operación solo está disponible en producción"
        );
        assert_eq!(
            ErrorProveedor::CorreoRechazado.to_string(),
            "el proveedor rechazó uno o más destinatarios de correo"
        );
        assert_eq!(
            ErrorProveedor::Prohibido.to_string(),
            "el proveedor prohibió la operación"
        );
    }
}
