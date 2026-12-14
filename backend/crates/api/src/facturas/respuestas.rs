use chrono::{DateTime, Utc};
use coral_domain::facturas::{totales_a_front, Borrador, EstadoFactura, TotalesFront};
use coral_infra::facturas::FacturaRegistro;
use serde::Serialize;
use uuid::Uuid;

#[derive(Serialize)]
pub struct DocumentosFactura {
    pub pdf: bool,
    pub xml: bool,
}

#[derive(Serialize)]
pub struct FacturaRespuesta {
    pub id: Uuid,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    pub created_at: String,
    pub payload: Borrador,
    pub totals: TotalesFront,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_message: Option<String>,
    pub documents: DocumentosFactura,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_code: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub validation_errors: Vec<String>,
    pub content_locked: bool,
}

#[derive(Serialize)]
pub struct ListaFacturasRespuesta {
    pub items: Vec<FacturaRespuesta>,
}

pub fn factura_a_respuesta(registro: &FacturaRegistro) -> FacturaRespuesta {
    FacturaRespuesta {
        id: registro.id,
        status: registro.estado.as_str().to_owned(),
        number: registro.numero.clone(),
        created_at: formatear_rfc3339(registro.created_at),
        payload: registro.payload.clone(),
        totals: totales_a_front(&registro.totales),
        provider_message: registro.mensaje_proveedor.clone(),
        documents: DocumentosFactura {
            pdf: registro.tiene_pdf,
            xml: registro.tiene_xml,
        },
        result_code: registro.codigo_resultado.clone(),
        validation_errors: errores_visibles(registro),
        content_locked: registro.contenido_bloqueado,
    }
}

fn errores_visibles(registro: &FacturaRegistro) -> Vec<String> {
    if registro.estado != EstadoFactura::ValidationError {
        return Vec::new();
    }
    registro.errores_validacion.clone()
}

fn formatear_rfc3339(valor: DateTime<Utc>) -> String {
    valor.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}
