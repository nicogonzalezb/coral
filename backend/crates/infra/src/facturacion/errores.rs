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
