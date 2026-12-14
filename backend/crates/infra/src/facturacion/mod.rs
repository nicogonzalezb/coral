mod errores;

pub mod matias;

pub use errores::ErrorProveedor;

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use coral_domain::facturas::{Borrador, Totales};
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
pub struct EmisionPreparada {
    pub(crate) factura_id: Uuid,
    pub(crate) empresa_id: Uuid,
    pub(crate) impuesto_calculado: rust_decimal::Decimal,
    pub(crate) cuerpo_json: Vec<u8>,
    pub(crate) envio_anterior: Option<String>,
}

impl fmt::Debug for EmisionPreparada {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EmisionPreparada")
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
            factura_id,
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

    async fn emitir(&self, preparada: &EmisionPreparada) -> ResultadoEmision;

    async fn consultar_estado(
        &self,
        referencia: &ReferenciaDocumento,
    ) -> Result<EstadoRemoto, ErrorProveedor>;

    async fn descargar_documento(
        &self,
        referencia: &ReferenciaDocumento,
        tipo: TipoDocumento,
    ) -> Result<Option<Documento>, ErrorProveedor>;

    async fn historial(&self, filtro: &FiltroHistorial) -> Result<PaginaHistorial, ErrorProveedor>;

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

pub use matias::{parece_secreto, FabricaProveedorMatias};
