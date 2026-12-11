use coral_domain::DomainError;
use thiserror::Error;

use crate::error::InfraError;

#[derive(Debug, Error)]
pub enum MaticertsError {
    #[error("la empresa no tiene token de MATICERTS configurado")]
    TokenFaltante,
    #[error("el token de MATICERTS tiene un formato invalido")]
    TokenInvalido,
    #[error("la empresa no tiene cuenta de MATICERTS configurada")]
    CuentaFaltante,
    #[error("la empresa no existe o no es visible en el contexto de tenant")]
    EmpresaNoEncontrada,
    #[error("parametro invalido para MATICERTS: {0}")]
    Validacion(&'static str),
    #[error("monto invalido: {0}")]
    Monto(&'static str),
    #[error("no se pudo crear el cliente HTTP de MATICERTS")]
    ClienteHttp,
    #[error("no se pudo contactar MATICERTS")]
    Red,
    #[error("MATICERTS respondio HTTP {0}")]
    Http(u16),
    #[error("respuesta de MATICERTS invalida")]
    RespuestaInvalida,
    #[error("la cuenta de MATICERTS no pudo verificarse")]
    CuentaNoVerificada,
    #[error("la credencial pertenece a otra cuenta de MATICERTS")]
    CuentaAjena,
    #[error("la orden no puede pagarse: {0}")]
    OrdenNoPagable(&'static str),
    #[error("la orden de MATICERTS es invalida o ajena a la cuenta configurada")]
    OrdenInvalida,
    #[error("resultado desconocido de MATICERTS; consultar antes de repetir")]
    ResultadoDesconocido,
    #[error(transparent)]
    Dominio(#[from] DomainError),
    #[error(transparent)]
    Infra(#[from] InfraError),
}
