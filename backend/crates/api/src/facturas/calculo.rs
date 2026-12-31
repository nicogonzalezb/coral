use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use coral_domain::facturas::{
    calcular_totales_documento, totales_a_front, validar_borrador, Borrador, TotalesFront,
};
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::{EmpresaId, RutaDiferida};

use super::acceso::membresia_lectura;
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
    responder_resultado_ctx(
        &ctx,
        calcular_totales_interno(estado, usuario.usuario_id, empresa_id, borrador).await,
    )
}

async fn calcular_totales_interno(
    estado: AppState,
    usuario_id: Uuid,
    empresa_id: Uuid,
    borrador: Borrador,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_lectura(&estado, usuario_id, empresa_id).await?;
    calcular_borrador(borrador).await
}

async fn calcular_borrador(borrador: Borrador) -> Result<(StatusCode, Response), ErrorApi> {
    let validado = validar_borrador(&borrador).map_err(ErrorApi::Validacion)?;
    let totales = calcular_totales_documento(&validado);
    let cuerpo: TotalesFront = totales_a_front(&totales);
    Ok((
        StatusCode::OK,
        (StatusCode::OK, Json(cuerpo)).into_response(),
    ))
}
