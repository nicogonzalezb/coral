use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use coral_app::facturas;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::DocumentoEnEmpresa;

use super::idempotencia::leer_clave_idempotencia;
use super::respuesta_factura::responder_factura;
use super::solicitud::{responder_error_ctx, ContextoSolicitud};

pub async fn emitir_factura(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
    cabeceras: HeaderMap,
) -> impl IntoResponse {
    let ctx = ContextoSolicitud::para_documento("emitir_factura", ruta, usuario.usuario_id);
    let clave = match leer_clave_idempotencia(&cabeceras) {
        Ok(valor) => valor,
        Err(error) => return responder_error_ctx(&ctx, error),
    };
    let resultado = facturas::emitir(
        &estado.dependencias(),
        ruta.empresa_id,
        usuario.usuario_id,
        ruta.documento_id,
        clave,
    )
    .await;
    responder_factura(&ctx, StatusCode::ACCEPTED, resultado)
}
