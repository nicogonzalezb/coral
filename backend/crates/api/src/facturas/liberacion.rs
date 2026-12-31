use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use coral_app::facturas;
use serde::Deserialize;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::{DocumentoEnEmpresa, RutaDiferida};

use super::cuerpo::JsonCuerpo;
use super::respuesta_factura::responder_factura;
use super::solicitud::ContextoSolicitud;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolicitudLiberacion {
    reason: String,
}

pub async fn liberar_factura(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudLiberacion>,
) -> impl IntoResponse {
    let ruta = match ruta {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let ctx = ContextoSolicitud::para_documento("liberar_factura", ruta, usuario.usuario_id);
    let resultado = facturas::liberar(
        &estado.dependencias(),
        ruta.empresa_id,
        usuario.usuario_id,
        ruta.documento_id,
        &solicitud.reason,
    )
    .await;
    responder_factura(&ctx, StatusCode::OK, resultado)
}
