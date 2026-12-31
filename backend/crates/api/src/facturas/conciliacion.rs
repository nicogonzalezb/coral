use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use coral_app::facturas;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::DocumentoEnEmpresa;

use super::respuesta_factura::responder_factura;
use super::solicitud::ContextoSolicitud;

pub async fn conciliar_factura(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    let ctx = ContextoSolicitud::para_documento("conciliar_factura", ruta, usuario.usuario_id);
    let resultado = facturas::conciliar(
        &estado.dependencias(),
        ruta.empresa_id,
        usuario.usuario_id,
        ruta.documento_id,
    )
    .await;
    responder_factura(&ctx, StatusCode::OK, resultado)
}
