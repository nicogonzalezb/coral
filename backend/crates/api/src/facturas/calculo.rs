use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use coral_domain::facturas::{
    calcular_totales_documento, totales_a_front, validar_borrador, Borrador, TotalesFront,
};

use crate::app::AppState;
use crate::auth::ExtractorUsuario;

use super::acceso::{contexto_empresa, membresia_lectura, parsear_uuid_segmento};
use super::consulta::responder_error;
use super::cuerpo::JsonCuerpo;
use super::errores::ErrorApi;
use super::solicitud::responder_resultado_ctx;

pub async fn calcular_totales(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path(company_id): Path<String>,
    JsonCuerpo(borrador): JsonCuerpo<Borrador>,
) -> impl IntoResponse {
    let Some(ctx) = contexto_empresa("calcular_factura", &company_id, usuario.usuario_id) else {
        return responder_error(
            "calcular_factura",
            uuid::Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        )
        .into_response();
    };
    responder_resultado_ctx(
        &ctx,
        calcular_totales_interno(estado, usuario.usuario_id, &company_id, borrador).await,
    )
}

async fn calcular_totales_interno(
    estado: AppState,
    usuario_id: uuid::Uuid,
    company_id: &str,
    borrador: Borrador,
) -> Result<(StatusCode, Response), ErrorApi> {
    let empresa_id = parsear_uuid_segmento(company_id)?;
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
