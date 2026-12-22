use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, Utc};
use coral_domain::facturas::{totales_a_front, Borrador, EstadoFactura, TotalesFront};
use coral_infra::facturas::{NotaCreditoRegistro, ResumenNotasCreditoFactura};
use rust_decimal::Decimal;
use serde::Serialize;
use uuid::Uuid;

use super::super::respuestas::DocumentosFactura;

#[derive(Serialize)]
pub struct NotaCreditoRespuesta {
    pub id: Uuid,
    pub invoice_id: Uuid,
    pub status: String,
    pub correction_reason_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observations: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cude: Option<String>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issued_at: Option<String>,
    pub created_at: String,
}

#[derive(Serialize)]
pub struct ListaNotasCreditoRespuesta {
    pub invoice_total: String,
    pub credited_total: String,
    pub available_balance: String,
    pub items: Vec<NotaCreditoRespuesta>,
}

pub fn nota_credito_a_respuesta(registro: &NotaCreditoRegistro) -> NotaCreditoRespuesta {
    NotaCreditoRespuesta {
        id: registro.id,
        invoice_id: registro.factura_id,
        status: registro.estado.as_str().to_owned(),
        correction_reason_id: registro.motivo_correccion_id.clone(),
        observations: registro.observaciones.clone(),
        number: registro.numero_proveedor.clone(),
        cude: registro.referencia_proveedor.clone(),
        payload: registro.borrador.clone(),
        totals: totales_a_front(&registro.totales),
        provider_message: registro.mensaje_proveedor.clone(),
        documents: DocumentosFactura {
            pdf: registro.tiene_pdf,
            xml: registro.tiene_xml,
        },
        result_code: registro.codigo_resultado.clone(),
        validation_errors: errores_visibles(registro),
        content_locked: registro.contenido_bloqueado,
        issued_at: registro.emitida_en.map(formatear_rfc3339),
        created_at: formatear_rfc3339(registro.created_at),
    }
}

pub fn respuesta_nota_credito(status: StatusCode, registro: &NotaCreditoRegistro) -> Response {
    (status, Json(nota_credito_a_respuesta(registro))).into_response()
}

pub fn respuesta_lista_notas_credito(resumen: &ResumenNotasCreditoFactura) -> Response {
    let items = resumen.items.iter().map(nota_credito_a_respuesta).collect();
    let cuerpo = ListaNotasCreditoRespuesta {
        invoice_total: formatear_monto(resumen.invoice_total),
        credited_total: formatear_monto(resumen.credited_total),
        available_balance: formatear_monto(resumen.available_balance),
        items,
    };
    (StatusCode::OK, Json(cuerpo)).into_response()
}

fn errores_visibles(registro: &NotaCreditoRegistro) -> Vec<String> {
    if registro.estado != EstadoFactura::ValidationError {
        return Vec::new();
    }
    registro.errores_validacion.clone()
}

fn formatear_monto(valor: Decimal) -> String {
    format!("{:.2}", valor)
}

fn formatear_rfc3339(valor: DateTime<Utc>) -> String {
    valor.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}
