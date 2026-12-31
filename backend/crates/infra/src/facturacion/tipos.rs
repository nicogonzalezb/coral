use std::fmt;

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
#[cfg_attr(not(feature = "http-client"), allow(dead_code))]
pub(crate) enum TipoEmisionPreparada {
    Factura,
    NotaCredito,
    NotaDebito,
}

#[derive(Clone)]
#[cfg_attr(not(feature = "http-client"), allow(dead_code))]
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
pub enum EstadoValidacionProveedor {
    Valid,
    NotValidated,
    PendingRevalidation,
    NotFoundOrRejected,
    PendingResend,
    Pending,
    CertificateExpired,
    Unknown,
}

impl EstadoValidacionProveedor {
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
    pub validation_state: EstadoValidacionProveedor,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MotivoCorreccion {
    pub id: String,
    pub document_id: i64,
    pub code: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegimenContable {
    pub code: String,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResultadoReenvioCorreo {
    pub recipients_count: usize,
}

pub struct TokenCandidato<'a> {
    pub empresa_id: Uuid,
    pub ambiente: Ambiente,
    pub client_uuid: Option<String>,
    pub token: &'a [u8],
}

#[cfg(test)]
mod tests {
    use rust_decimal::Decimal;
    use uuid::Uuid;

    use super::{
        EmisionPreparada, EstadoDianDocumento, EstadoInternoDocumento, EstadoRemoto,
        EstadoValidacionProveedor, MotivoNoEnvio, NumeroConsultaEstado, QrDocumento,
        TipoEmisionPreparada, UltimoDocumentoValido,
    };

    #[test]
    fn estado_validacion_proveedor_roundtrip_y_normalizacion() {
        let variantes = [
            (EstadoValidacionProveedor::Valid, "VALID"),
            (EstadoValidacionProveedor::NotValidated, "NOT_VALIDATED"),
            (
                EstadoValidacionProveedor::PendingRevalidation,
                "PENDING_REVALIDATION",
            ),
            (
                EstadoValidacionProveedor::NotFoundOrRejected,
                "NOT_FOUND_OR_REJECTED",
            ),
            (EstadoValidacionProveedor::PendingResend, "PENDING_RESEND"),
            (EstadoValidacionProveedor::Pending, "PENDING"),
            (
                EstadoValidacionProveedor::CertificateExpired,
                "CERTIFICATE_EXPIRED",
            ),
            (EstadoValidacionProveedor::Unknown, "UNKNOWN"),
        ];

        for (variante, texto) in variantes {
            assert_eq!(variante.as_str(), texto);
            assert_eq!(EstadoValidacionProveedor::desde_texto(texto), variante);
            assert_eq!(
                EstadoValidacionProveedor::desde_texto(&format!("  {}  ", texto.to_lowercase())),
                variante
            );
        }

        assert_eq!(
            EstadoValidacionProveedor::desde_texto("CUALQUIER_OTRO"),
            EstadoValidacionProveedor::Unknown
        );
        assert_eq!(
            EstadoValidacionProveedor::desde_texto(""),
            EstadoValidacionProveedor::Unknown
        );
    }

    #[test]
    fn numero_consulta_estado_formatea_completo_y_prefijo_explicito() {
        let prefijado = NumeroConsultaEstado::prefijado("  SETT123  ");
        assert_eq!(prefijado.numero_completo(), "SETT123");
        assert_eq!(prefijado.prefijo_explicito(), None);

        let consecutivo = NumeroConsultaEstado::consecutivo("  SETT ", " 456 ");
        assert_eq!(consecutivo.numero_completo(), "SETT456");
        assert_eq!(consecutivo.prefijo_explicito(), Some("SETT"));

        let sin_prefijo = NumeroConsultaEstado::consecutivo("   ", " 789 ");
        assert_eq!(sin_prefijo.numero_completo(), "789");
        assert_eq!(sin_prefijo.prefijo_explicito(), None);

        let prefijo_vacio = NumeroConsultaEstado::consecutivo("", "10");
        assert_eq!(prefijo_vacio.numero_completo(), "10");
        assert_eq!(prefijo_vacio.prefijo_explicito(), None);
    }

    #[test]
    fn motivo_no_envio_codigo_y_mensaje_para_todas_las_variantes() {
        let casos = [
            (MotivoNoEnvio::Autenticacion, "provider_auth_failed", "401"),
            (MotivoNoEnvio::SinCupo, "provider_quota_exhausted", "402"),
            (MotivoNoEnvio::Prohibido, "provider_forbidden", "403"),
            (MotivoNoEnvio::SinResolucion, "provider_not_found", "404"),
            (MotivoNoEnvio::Limite, "provider_rate_limited", "429"),
        ];

        for (motivo, codigo_esperado, status_esperado) in casos {
            assert_eq!(motivo.codigo(), codigo_esperado);
            assert!(motivo.mensaje().contains(status_esperado));
        }
    }

    #[test]
    fn debug_emision_preparada_omite_cuerpo_json() {
        let emision = EmisionPreparada {
            tipo: TipoEmisionPreparada::Factura,
            factura_id: Uuid::nil(),
            empresa_id: Uuid::nil(),
            impuesto_calculado: Decimal::new(1900, 2),
            cuerpo_json: br#"{"token":"secreto-no-filtrar"}"#.to_vec(),
            envio_anterior: None,
        };
        let salida = format!("{emision:?}");
        assert!(salida.contains("<omitido>"));
        assert!(!salida.contains("secreto-no-filtrar"));
    }

    #[test]
    fn debug_documentos_no_filtra_claves_ni_track_id_ni_qr() {
        let qr = QrDocumento {
            qr_dian: Some("QR-SECRETO-DIAN".to_owned()),
            data: Some("DATA-SECRETA-QR".to_owned()),
            path: Some("/ruta/secreta.png".to_owned()),
            url: Some("https://ejemplo.test/qr-secreto".to_owned()),
        };
        let salida_qr = format!("{qr:?}");
        assert!(salida_qr.contains("tiene_qr_dian: true"));
        assert!(!salida_qr.contains("QR-SECRETO-DIAN"));
        assert!(!salida_qr.contains("DATA-SECRETA-QR"));
        assert!(!salida_qr.contains("ruta/secreta"));
        assert!(!salida_qr.contains("qr-secreto"));

        let interno = EstadoInternoDocumento {
            uuid: Some("doc-uuid-1".to_owned()),
            document_number: Some("SETT10".to_owned()),
            document_key: Some("CUFE-SECRETO-INTERNO".to_owned()),
            is_valid: true,
            validation_state: EstadoValidacionProveedor::Valid,
            type_document_id: Some(7),
            qr: Some(qr),
            estado_remoto: EstadoRemoto::EnProceso,
        };
        let salida_interno = format!("{interno:?}");
        assert!(salida_interno.contains("tiene_document_key: true"));
        assert!(salida_interno.contains("tiene_qr: true"));
        assert!(!salida_interno.contains("CUFE-SECRETO-INTERNO"));
        assert!(!salida_interno.contains("QR-SECRETO-DIAN"));

        let dian = EstadoDianDocumento {
            track_id: "TRACK-ID-SECRETO-999".to_owned(),
            xml_document_key: Some("XML-KEY-SECRETA-888".to_owned()),
            is_valid: true,
            status_code: Some("00".to_owned()),
            regla_90: false,
            en_transmision: false,
            codigo_proveedor: Some("OK".to_owned()),
            estado_remoto: EstadoRemoto::NoEncontrada,
        };
        let salida_dian = format!("{dian:?}");
        assert!(salida_dian.contains("tiene_track_id: true"));
        assert!(salida_dian.contains("tiene_xml_document_key: true"));
        assert!(!salida_dian.contains("TRACK-ID-SECRETO-999"));
        assert!(!salida_dian.contains("XML-KEY-SECRETA-888"));

        let ultimo = UltimoDocumentoValido {
            uuid: Some("doc-uuid-2".to_owned()),
            document_number: Some("SETT11".to_owned()),
            prefix: Some("SETT".to_owned()),
            resolution: Some("18760000001".to_owned()),
            document_key: Some("CUFE-SECRETO-ULTIMO".to_owned()),
            invoice_date: Some("2026-01-15".to_owned()),
            is_valid: Some(true),
            status: Some("VALID".to_owned()),
            resend: Some(0),
            total: Some(Decimal::new(10000, 2)),
        };
        let salida_ultimo = format!("{ultimo:?}");
        assert!(salida_ultimo.contains("tiene_document_key: true"));
        assert!(!salida_ultimo.contains("CUFE-SECRETO-ULTIMO"));
    }
}
