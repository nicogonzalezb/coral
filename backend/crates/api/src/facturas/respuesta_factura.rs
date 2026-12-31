use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use coral_app::ErrorApp;
use coral_infra::facturas::FacturaRegistro;

use super::errores::ErrorApi;
use super::respuestas::factura_a_respuesta;
use super::solicitud::{responder_resultado_ctx, ContextoSolicitud};

pub fn responder_factura(
    ctx: &ContextoSolicitud,
    status: StatusCode,
    resultado: Result<FacturaRegistro, ErrorApp>,
) -> Response {
    responder_resultado_ctx(
        ctx,
        resultado
            .map(|registro| (status, respuesta_factura(status, &registro)))
            .map_err(ErrorApi::from),
    )
}

fn respuesta_factura(status: StatusCode, registro: &FacturaRegistro) -> Response {
    (status, Json(factura_a_respuesta(registro))).into_response()
}
