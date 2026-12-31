use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use coral_app::facturas;
use coral_domain::facturas::{totales_a_front, Borrador};

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::{EmpresaId, RutaDiferida};

use super::cuerpo::JsonCuerpo;
use super::errores::ErrorApi;
use super::solicitud::{responder_resultado_ctx, ContextoSolicitud};

pub async fn calcular_totales(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(empresa): RutaDiferida<EmpresaId>,
    JsonCuerpo(borrador): JsonCuerpo<Borrador>,
) -> impl IntoResponse {
    let EmpresaId(empresa_id) = match empresa {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let ctx = ContextoSolicitud::para_empresa("calcular_factura", empresa_id, usuario.usuario_id);
    let resultado = facturas::calcular_totales(
        &estado.dependencias(),
        empresa_id,
        usuario.usuario_id,
        &borrador,
    )
    .await;
    responder_resultado_ctx(
        &ctx,
        resultado
            .map(|totales| {
                (
                    StatusCode::OK,
                    Json(totales_a_front(&totales)).into_response(),
                )
            })
            .map_err(ErrorApi::from),
    )
}
