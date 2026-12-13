use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use coral_infra::facturas::FacturaRegistro;

use super::respuestas::factura_a_respuesta;

pub fn respuesta_factura(status: StatusCode, registro: &FacturaRegistro) -> Response {
    (status, Json(factura_a_respuesta(registro))).into_response()
}
