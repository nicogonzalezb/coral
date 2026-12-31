mod aprovisionamiento;
mod correo;
mod deteccion_secretos;
mod errores;
mod puertos;
mod tipos;

#[cfg(feature = "http-client")]
pub mod matias;

pub use aprovisionamiento::{
    DisponibilidadCasaSoftware, ErrorCasaSoftware, SolicitudSubcuenta, Subcuenta,
};
pub use correo::{
    normalizar_destinatarios_correo, normalizar_prefijo, normalizar_resolucion,
    normalizar_track_id, MAX_DESTINATARIOS_CORREO, MIN_LONGITUD_CADENA_CORREOS,
};
pub use deteccion_secretos::parece_secreto;
pub use errores::{ErrorDestinatariosCorreo, ErrorProveedor};
#[cfg(feature = "http-client")]
pub use matias::{AdaptadorCasaSoftware, CredencialesCasaSoftware, FabricaProveedorMatias};
pub use puertos::{
    AprovisionadorProveedor, ConsultasProveedor, DescargaDocumentos, EmisorDocumentos,
    FabricaProveedor, ProveedorFacturacion,
};
#[cfg(feature = "http-client")]
pub(crate) use tipos::TipoEmisionPreparada;
pub use tipos::{
    ConsultaEstadoInterno, ConsultaUltimoDocumento, DatosAutorizacion, Documento, EmisionPreparada,
    EstadoDianDocumento, EstadoInternoDocumento, EstadoRemoto, EstadoValidacionProveedor,
    FiltroHistorial, MotivoCorreccion, MotivoNoEnvio, NumeroConsultaEstado, OpcionesDescarga,
    PaginaHistorial, QrDocumento, ReferenciaDocumento, RegimenContable, RegistroHistorial,
    ResultadoEmision, ResultadoReenvioCorreo, SolicitudEmision, SolicitudEmisionNotaCredito,
    SolicitudEmisionNotaDebito, TipoDocumento, TokenCandidato, UltimoDocumentoValido,
};
