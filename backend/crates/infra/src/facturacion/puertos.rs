use std::sync::Arc;

use async_trait::async_trait;
use uuid::Uuid;

use super::errores::ErrorProveedor;
use super::tipos::{
    ConsultaEstadoInterno, ConsultaUltimoDocumento, Documento, EmisionPreparada,
    EstadoDianDocumento, EstadoInternoDocumento, EstadoRemoto, FiltroHistorial, MotivoCorreccion,
    OpcionesDescarga, PaginaHistorial, ReferenciaDocumento, ResultadoEmision,
    ResultadoReenvioCorreo, SolicitudEmision, SolicitudEmisionNotaCredito,
    SolicitudEmisionNotaDebito, TipoDocumento, TokenCandidato, UltimoDocumentoValido,
};

#[async_trait]
pub trait ProveedorFacturacion: Send + Sync {
    async fn preparar_emision(
        &self,
        solicitud: &SolicitudEmision,
    ) -> Result<EmisionPreparada, ErrorProveedor>;

    async fn preparar_emision_nota_credito(
        &self,
        solicitud: &SolicitudEmisionNotaCredito,
    ) -> Result<EmisionPreparada, ErrorProveedor>;

    async fn preparar_emision_nota_debito(
        &self,
        solicitud: &SolicitudEmisionNotaDebito,
    ) -> Result<EmisionPreparada, ErrorProveedor>;

    async fn emitir(&self, preparada: &EmisionPreparada) -> ResultadoEmision;

    async fn consultar_estado(
        &self,
        referencia: &ReferenciaDocumento,
    ) -> Result<EstadoRemoto, ErrorProveedor>;

    async fn consultar_estado_interno(
        &self,
        consulta: &ConsultaEstadoInterno,
    ) -> Result<Option<EstadoInternoDocumento>, ErrorProveedor>;

    async fn consultar_estado_dian(
        &self,
        track_id: &str,
    ) -> Result<Option<EstadoDianDocumento>, ErrorProveedor>;

    async fn consultar_ultimo_documento(
        &self,
        consulta: &ConsultaUltimoDocumento,
    ) -> Result<Option<UltimoDocumentoValido>, ErrorProveedor>;

    async fn descargar_documento(
        &self,
        referencia: &ReferenciaDocumento,
        tipo: TipoDocumento,
        opciones: OpcionesDescarga,
    ) -> Result<Option<Documento>, ErrorProveedor>;

    async fn historial(&self, filtro: &FiltroHistorial) -> Result<PaginaHistorial, ErrorProveedor>;

    async fn reenviar_correo(
        &self,
        track_id: &str,
        destinatarios: &[String],
    ) -> Result<Option<ResultadoReenvioCorreo>, ErrorProveedor>;

    async fn consultar_motivos_correccion(
        &self,
        document_id: Option<i64>,
    ) -> Result<Vec<MotivoCorreccion>, ErrorProveedor>;

    async fn nit_titular(&self) -> Result<String, ErrorProveedor>;
}

#[async_trait]
pub trait FabricaProveedor: Send + Sync {
    async fn para_empresa(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
    ) -> Result<Arc<dyn ProveedorFacturacion>, ErrorProveedor>;

    async fn para_token(
        &self,
        candidato: TokenCandidato<'_>,
    ) -> Result<Arc<dyn ProveedorFacturacion>, ErrorProveedor>;
}
