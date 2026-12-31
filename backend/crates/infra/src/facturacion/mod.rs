mod aprovisionamiento;
mod errores;

pub mod matias;

pub use aprovisionamiento::{
    AprovisionadorMatias, DisponibilidadCasaSoftware, ErrorCasaSoftware, SolicitudSubcuenta,
    Subcuenta,
};
pub use errores::ErrorProveedor;

use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use coral_domain::facturas::{Borrador, ReferenciaFacturaAutorizada, Totales};
use coral_domain::Ambiente;
use uuid::Uuid;

use crate::configuracion_emision::ResolucionEmpresa;

#[derive(Clone)]
pub struct SolicitudEmision {
    pub factura_id: Uuid,
    pub empresa_id: Uuid,
    pub borrador: Borrador,
    pub totales: Totales,
    pub resolucion: ResolucionEmpresa,
    pub envio_anterior: Option<String>,
}

impl fmt::Debug for SolicitudEmision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SolicitudEmision")
            .field("factura_id", &self.factura_id)
            .field("empresa_id", &self.empresa_id)
            .finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub struct SolicitudEmisionNotaCredito {
    pub nota_credito_id: Uuid,
    pub empresa_id: Uuid,
    pub motivo_correccion_id: String,
    pub observaciones: Option<String>,
    pub referencia_factura: ReferenciaFacturaAutorizada,
    pub borrador: Borrador,
    pub totales: Totales,
    pub resolucion: ResolucionEmpresa,
    pub envio_anterior: Option<String>,
}

impl fmt::Debug for SolicitudEmisionNotaCredito {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SolicitudEmisionNotaCredito")
            .field("nota_credito_id", &self.nota_credito_id)
            .field("empresa_id", &self.empresa_id)
            .field("motivo_correccion_id", &self.motivo_correccion_id)
            .finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub struct SolicitudEmisionNotaDebito {
    pub nota_debito_id: Uuid,
    pub empresa_id: Uuid,
    pub motivo_correccion_id: String,
    pub observaciones: Option<String>,
    pub referencia_factura: ReferenciaFacturaAutorizada,
    pub borrador: Borrador,
    pub totales: Totales,
    pub resolucion: ResolucionEmpresa,
    pub envio_anterior: Option<String>,
}

impl fmt::Debug for SolicitudEmisionNotaDebito {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SolicitudEmisionNotaDebito")
            .field("nota_debito_id", &self.nota_debito_id)
            .field("empresa_id", &self.empresa_id)
            .field("motivo_correccion_id", &self.motivo_correccion_id)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TipoEmisionPreparada {
    Factura,
    NotaCredito,
    NotaDebito,
}

#[derive(Clone)]
pub struct EmisionPreparada {
    pub(crate) tipo: TipoEmisionPreparada,
    pub(crate) factura_id: Uuid,
    pub(crate) empresa_id: Uuid,
    pub(crate) impuesto_calculado: rust_decimal::Decimal,
    pub(crate) cuerpo_json: Vec<u8>,
    pub(crate) envio_anterior: Option<String>,
}

impl fmt::Debug for EmisionPreparada {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EmisionPreparada")
            .field("tipo", &self.tipo)
            .field("factura_id", &self.factura_id)
            .field("empresa_id", &self.empresa_id)
            .field("impuesto_calculado", &self.impuesto_calculado)
            .field("cuerpo_json", &"<omitido>")
            .finish()
    }
}

#[cfg(any(test, feature = "pruebas"))]
impl EmisionPreparada {
    pub fn cuerpo_json_prueba(&self) -> &[u8] {
        &self.cuerpo_json
    }

    pub fn para_pruebas(
        factura_id: Uuid,
        empresa_id: Uuid,
        impuesto_calculado: rust_decimal::Decimal,
    ) -> Self {
        Self {
            tipo: TipoEmisionPreparada::Factura,
            factura_id,
            empresa_id,
            impuesto_calculado,
            cuerpo_json: br#"{"prueba":true}"#.to_vec(),
            envio_anterior: None,
        }
    }

    pub fn para_pruebas_nota_credito(
        nota_credito_id: Uuid,
        empresa_id: Uuid,
        impuesto_calculado: rust_decimal::Decimal,
    ) -> Self {
        Self {
            tipo: TipoEmisionPreparada::NotaCredito,
            factura_id: nota_credito_id,
            empresa_id,
            impuesto_calculado,
            cuerpo_json: br#"{"prueba":true}"#.to_vec(),
            envio_anterior: None,
        }
    }

    pub fn para_pruebas_nota_debito(
        nota_debito_id: Uuid,
        empresa_id: Uuid,
        impuesto_calculado: rust_decimal::Decimal,
    ) -> Self {
        Self {
            tipo: TipoEmisionPreparada::NotaDebito,
            factura_id: nota_debito_id,
            empresa_id,
            impuesto_calculado,
            cuerpo_json: br#"{"prueba":true}"#.to_vec(),
            envio_anterior: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatosAutorizacion {
    pub numero: Option<String>,
    pub cufe: Option<String>,
    pub referencia_proveedor: Option<String>,
    pub tiene_pdf: bool,
    pub tiene_xml: bool,
    pub impuestos_reportados_vacios: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotivoNoEnvio {
    Autenticacion,
    SinCupo,
    Prohibido,
    SinResolucion,
    Limite,
}

impl MotivoNoEnvio {
    pub fn codigo(self) -> &'static str {
        match self {
            Self::Autenticacion => "provider_auth_failed",
            Self::SinCupo => "provider_quota_exhausted",
            Self::Prohibido => "provider_forbidden",
            Self::SinResolucion => "provider_not_found",
            Self::Limite => "provider_rate_limited",
        }
    }

    pub fn mensaje(self) -> &'static str {
        match self {
            Self::Autenticacion => {
                "Matías rechazó el token (401). La factura no se envió; un administrador debe reemplazar el token y volver a intentar."
            }
            Self::SinCupo => {
                "La cuenta de Matías no tiene plan o folios disponibles (402). La factura no se envió."
            }
            Self::Prohibido => {
                "La cuenta de Matías no tiene permiso para emitir (403). La factura no se envió."
            }
            Self::SinResolucion => {
                "Matías no encontró una resolución activa (404). La factura no se envió; revisa la resolución y el prefijo."
            }
            Self::Limite => {
                "Matías limitó las solicitudes (429). La factura no se envió; espera un minuto y vuelve a intentar."
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoEmision {
    Autorizada(DatosAutorizacion),
    Rechazada {
        mensaje: String,
        referencia_proveedor: Option<String>,
    },
    ErrorValidacion {
        errores: Vec<String>,
    },
    NoEnviada(MotivoNoEnvio),
    Desconocida {
        codigo: &'static str,
        motivo: &'static str,
        referencia_proveedor: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EstadoRemoto {
    NoEncontrada,
    EnProceso,
    Autorizada(DatosAutorizacion),
    Rechazada {
        mensaje: String,
        referencia_proveedor: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenciaDocumento {
    pub factura_id: Uuid,
    pub cufe: Option<String>,
    pub referencia_proveedor: Option<String>,
    pub numero: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoDocumento {
    Pdf,
    Xml,
    Attached,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OpcionesDescarga {
    pub regenerate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Documento {
    pub content_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiltroHistorial {
    pub page: u32,
    pub limit: u32,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub number: Option<String>,
    pub prefix: Option<String>,
    pub resolution: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistroHistorial {
    pub provider_reference: Option<String>,
    pub number: Option<String>,
    pub issue_date: Option<String>,
    pub customer_name: Option<String>,
    pub customer_document: Option<String>,
    pub total: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaginaHistorial {
    pub items: Vec<RegistroHistorial>,
    pub page: u32,
    pub limit: u32,
    pub total: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NumeroConsultaEstado {
    Prefijado(String),
    Consecutivo {
        prefijo: String,
        consecutivo: String,
    },
}

impl NumeroConsultaEstado {
    pub fn prefijado(numero: impl Into<String>) -> Self {
        Self::Prefijado(numero.into())
    }

    pub fn consecutivo(prefijo: impl Into<String>, consecutivo: impl Into<String>) -> Self {
        Self::Consecutivo {
            prefijo: prefijo.into(),
            consecutivo: consecutivo.into(),
        }
    }

    pub fn numero_completo(&self) -> String {
        match self {
            Self::Prefijado(numero) => numero.trim().to_owned(),
            Self::Consecutivo {
                prefijo,
                consecutivo,
            } => format!("{}{}", prefijo.trim(), consecutivo.trim()),
        }
    }

    pub fn prefijo_explicito(&self) -> Option<&str> {
        match self {
            Self::Prefijado(_) => None,
            Self::Consecutivo { prefijo, .. } => {
                let limpio = prefijo.trim();
                if limpio.is_empty() {
                    None
                } else {
                    Some(limpio)
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsultaEstadoInterno {
    pub numero: NumeroConsultaEstado,
    pub prefix: Option<String>,
    pub resolution: Option<String>,
    pub order_number: Option<String>,
    pub type_document_id: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoValidacionMatias {
    Valid,
    NotValidated,
    PendingRevalidation,
    NotFoundOrRejected,
    PendingResend,
    Pending,
    CertificateExpired,
    Unknown,
}

impl EstadoValidacionMatias {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Valid => "VALID",
            Self::NotValidated => "NOT_VALIDATED",
            Self::PendingRevalidation => "PENDING_REVALIDATION",
            Self::NotFoundOrRejected => "NOT_FOUND_OR_REJECTED",
            Self::PendingResend => "PENDING_RESEND",
            Self::Pending => "PENDING",
            Self::CertificateExpired => "CERTIFICATE_EXPIRED",
            Self::Unknown => "UNKNOWN",
        }
    }

    pub fn desde_texto(valor: &str) -> Self {
        match valor.trim().to_ascii_uppercase().as_str() {
            "VALID" => Self::Valid,
            "NOT_VALIDATED" => Self::NotValidated,
            "PENDING_REVALIDATION" => Self::PendingRevalidation,
            "NOT_FOUND_OR_REJECTED" => Self::NotFoundOrRejected,
            "PENDING_RESEND" => Self::PendingResend,
            "PENDING" => Self::Pending,
            "CERTIFICATE_EXPIRED" => Self::CertificateExpired,
            _ => Self::Unknown,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct QrDocumento {
    pub qr_dian: Option<String>,
    pub data: Option<String>,
    pub path: Option<String>,
    pub url: Option<String>,
}

impl fmt::Debug for QrDocumento {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QrDocumento")
            .field("tiene_qr_dian", &self.qr_dian.is_some())
            .field("tiene_data", &self.data.is_some())
            .field("tiene_path", &self.path.is_some())
            .field("tiene_url", &self.url.is_some())
            .finish()
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct EstadoInternoDocumento {
    pub uuid: Option<String>,
    pub document_number: Option<String>,
    pub document_key: Option<String>,
    pub is_valid: bool,
    pub validation_state: EstadoValidacionMatias,
    pub type_document_id: Option<u32>,
    pub qr: Option<QrDocumento>,
    pub estado_remoto: EstadoRemoto,
}

impl fmt::Debug for EstadoInternoDocumento {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let estado_remoto = match &self.estado_remoto {
            EstadoRemoto::NoEncontrada => "no_encontrada",
            EstadoRemoto::EnProceso => "en_proceso",
            EstadoRemoto::Autorizada(_) => "autorizada",
            EstadoRemoto::Rechazada { .. } => "rechazada",
        };
        f.debug_struct("EstadoInternoDocumento")
            .field("uuid", &self.uuid)
            .field("document_number", &self.document_number)
            .field("tiene_document_key", &self.document_key.is_some())
            .field("is_valid", &self.is_valid)
            .field("validation_state", &self.validation_state)
            .field("type_document_id", &self.type_document_id)
            .field("tiene_qr", &self.qr.is_some())
            .field("estado_remoto", &estado_remoto)
            .finish()
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct EstadoDianDocumento {
    pub track_id: String,
    pub xml_document_key: Option<String>,
    pub is_valid: bool,
    pub status_code: Option<String>,
    pub regla_90: bool,
    pub en_transmision: bool,
    pub codigo_proveedor: Option<String>,
    pub estado_remoto: EstadoRemoto,
}

impl fmt::Debug for EstadoDianDocumento {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let estado_remoto = match &self.estado_remoto {
            EstadoRemoto::NoEncontrada => "no_encontrada",
            EstadoRemoto::EnProceso => "en_proceso",
            EstadoRemoto::Autorizada(_) => "autorizada",
            EstadoRemoto::Rechazada { .. } => "rechazada",
        };
        f.debug_struct("EstadoDianDocumento")
            .field("tiene_track_id", &!self.track_id.is_empty())
            .field("tiene_xml_document_key", &self.xml_document_key.is_some())
            .field("is_valid", &self.is_valid)
            .field("status_code", &self.status_code)
            .field("regla_90", &self.regla_90)
            .field("en_transmision", &self.en_transmision)
            .field("codigo_proveedor", &self.codigo_proveedor)
            .field("estado_remoto", &estado_remoto)
            .finish()
    }
}

pub fn normalizar_track_id(valor: &str) -> Option<String> {
    let limpio = valor.trim();
    if limpio.is_empty() || limpio.len() > 128 {
        return None;
    }
    if !limpio
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    Some(limpio.to_owned())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsultaUltimoDocumento {
    pub resolution: String,
    pub prefix: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct UltimoDocumentoValido {
    pub uuid: Option<String>,
    pub document_number: Option<String>,
    pub prefix: Option<String>,
    pub resolution: Option<String>,
    pub document_key: Option<String>,
    pub invoice_date: Option<String>,
    pub is_valid: Option<bool>,
    pub status: Option<String>,
    pub resend: Option<u32>,
    pub total: Option<rust_decimal::Decimal>,
}

impl fmt::Debug for UltimoDocumentoValido {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UltimoDocumentoValido")
            .field("uuid", &self.uuid)
            .field("document_number", &self.document_number)
            .field("prefix", &self.prefix)
            .field("resolution", &self.resolution)
            .field("tiene_document_key", &self.document_key.is_some())
            .field("invoice_date", &self.invoice_date)
            .field("is_valid", &self.is_valid)
            .field("status", &self.status)
            .field("resend", &self.resend)
            .field("total", &self.total)
            .finish()
    }
}

pub fn normalizar_resolucion(valor: &str) -> Option<String> {
    normalizar_identificador_numeracion(valor)
}

pub fn normalizar_prefijo(valor: &str) -> Option<String> {
    normalizar_identificador_numeracion(valor)
}

fn normalizar_identificador_numeracion(valor: &str) -> Option<String> {
    let limpio = valor.trim();
    if limpio.is_empty() || limpio.chars().count() > 50 {
        return None;
    }
    if !limpio
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+'))
    {
        return None;
    }
    Some(limpio.to_owned())
}

pub const MAX_DESTINATARIOS_CORREO: usize = 20;
pub const MIN_LONGITUD_CADENA_CORREOS: usize = 11;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MotivoCorreccion {
    pub id: String,
    pub document_id: i64,
    pub code: String,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResultadoReenvioCorreo {
    pub recipients_count: usize,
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

pub fn normalizar_destinatarios_correo(
    destinatarios: &[String],
) -> Result<Vec<String>, ErrorDestinatariosCorreo> {
    if destinatarios.is_empty() {
        return Err(ErrorDestinatariosCorreo::ListaVacia);
    }
    if destinatarios.len() > MAX_DESTINATARIOS_CORREO {
        return Err(ErrorDestinatariosCorreo::DemasiadosDestinatarios);
    }
    let mut vistos = HashSet::with_capacity(destinatarios.len());
    let mut normalizados = Vec::with_capacity(destinatarios.len());
    for item in destinatarios {
        if item.chars().any(char::is_control) {
            return Err(ErrorDestinatariosCorreo::FormatoInvalido);
        }
        let limpio = item.trim().to_ascii_lowercase();
        if !es_correo_valido(&limpio) {
            return Err(ErrorDestinatariosCorreo::FormatoInvalido);
        }
        if vistos.insert(limpio.clone()) {
            normalizados.push(limpio);
        }
    }
    if normalizados.join(",").len() < MIN_LONGITUD_CADENA_CORREOS {
        return Err(ErrorDestinatariosCorreo::LongitudInsuficiente);
    }
    Ok(normalizados)
}

fn es_correo_valido(correo: &str) -> bool {
    if correo.is_empty() || correo.len() > 254 {
        return false;
    }
    if correo
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || c == ',' || c == ';')
    {
        return false;
    }
    let mut partes = correo.split('@');
    let (Some(local), Some(dominio), None) = (partes.next(), partes.next(), partes.next()) else {
        return false;
    };
    es_parte_local_valida(local) && es_dominio_correo_valido(dominio)
}

fn es_parte_local_valida(local: &str) -> bool {
    if local.is_empty() || local.len() > 64 {
        return false;
    }
    if local.starts_with('.') || local.ends_with('.') || local.contains("..") {
        return false;
    }
    local
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-'))
}

fn es_dominio_correo_valido(dominio: &str) -> bool {
    if dominio.is_empty() || dominio.len() > 253 {
        return false;
    }
    if !dominio.contains('.')
        || dominio.starts_with('.')
        || dominio.ends_with('.')
        || dominio.contains("..")
    {
        return false;
    }
    let etiquetas: Vec<&str> = dominio.split('.').collect();
    for etiqueta in &etiquetas {
        if etiqueta.is_empty() || etiqueta.len() > 63 {
            return false;
        }
        if etiqueta.starts_with('-') || etiqueta.ends_with('-') {
            return false;
        }
        if !etiqueta
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return false;
        }
    }
    let Some(tld) = etiquetas.last() else {
        return false;
    };
    tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())
}

pub struct TokenCandidato<'a> {
    pub empresa_id: Uuid,
    pub ambiente: Ambiente,
    pub client_uuid: Option<String>,
    pub token: &'a [u8],
}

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

pub use matias::{
    parece_secreto, AdaptadorCasaSoftware, CredencialesCasaSoftware, FabricaProveedorMatias,
};
