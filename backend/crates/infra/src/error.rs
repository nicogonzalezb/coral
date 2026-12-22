use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SecretoError {
    #[error("falta la clave de cifrado de secretos")]
    ClaveFaltante,
    #[error("la clave de cifrado de secretos es invalida")]
    ClaveInvalida,
    #[error("el nonce del secreto es invalido")]
    NonceInvalido,
    #[error("fallo el cifrado del secreto")]
    FalloCifrado,
    #[error("fallo el descifrado del secreto")]
    FalloDescifrado,
}

#[derive(Debug, Error)]
pub enum InfraError {
    #[error("error de base de datos: {0}")]
    BaseDeDatos(#[from] sqlx::Error),
    #[error("error de migracion: {0}")]
    Migracion(#[from] sqlx::migrate::MigrateError),
    #[error("error de dominio: {0}")]
    Dominio(#[from] coral_domain::DomainError),
    #[error("error de secretos: {0}")]
    Secreto(#[from] SecretoError),
    #[error("payload de factura invalido")]
    PayloadInvalido,
    #[error("la autorizacion de la nota credito excede el saldo disponible de la factura")]
    SaldoNotaCreditoExcedido,
}

pub fn registrar_fallo<E>(mensaje: &'static str) -> impl FnOnce(E) -> InfraError
where
    E: std::fmt::Display + Into<InfraError>,
{
    move |error| {
        tracing::error!(error = %error, "{mensaje}");
        error.into()
    }
}
