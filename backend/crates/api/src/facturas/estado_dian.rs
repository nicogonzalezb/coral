use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::ErrorCampo;
use coral_domain::Ambiente;
use coral_infra::configuracion_emision::ConfiguracionEmision;
use coral_infra::facturacion::{
    normalizar_track_id, EstadoDianDocumento, EstadoRemoto, ProveedorFacturacion,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::EmpresaId;

use super::acceso::membresia_lectura;
use super::config_emision::exigir_token_historial;
use super::errores::ErrorApi;
use super::proveedor_api::error_proveedor_consulta;
use super::solicitud::{responder_resultado_ctx, ContextoSolicitud};

#[derive(Deserialize)]
pub struct RutaTrackId {
    track_id: String,
}

#[derive(Serialize)]
pub struct EstadoDianRespuesta {
    pub track_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xml_document_key: Option<String>,
    pub estado: &'static str,
    pub is_valid: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_code: Option<String>,
    pub rule_90: bool,
    pub in_transmission: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_code: Option<String>,
}

pub async fn estado_dian(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    EmpresaId(empresa_id): EmpresaId,
    Path(RutaTrackId { track_id }): Path<RutaTrackId>,
) -> impl IntoResponse {
    let ctx = ContextoSolicitud::para_empresa("estado_dian", empresa_id, usuario.usuario_id);
    responder_resultado_ctx(
        &ctx,
        estado_dian_interno(estado, usuario.usuario_id, empresa_id, &track_id).await,
    )
}

async fn estado_dian_interno(
    estado: AppState,
    usuario_id: Uuid,
    empresa_id: Uuid,
    track_id: &str,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_lectura(&estado, usuario_id, empresa_id).await?;
    let config = cargar_config(&estado, empresa_id, usuario_id).await?;
    if config.ambiente != Ambiente::Produccion {
        return Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "production_required",
            "La consulta de estado DIAN por track_id solo está disponible en producción.",
        ));
    }
    let Some(track_limpio) = normalizar_track_id(track_id) else {
        return Err(ErrorApi::Validacion(vec![ErrorCampo::nuevo(
            vec![json!("path"), json!("track_id")],
            "El track_id no es válido.",
        )]));
    };
    exigir_token_historial(&config)?;
    let proveedor = proveedor(&estado, empresa_id, usuario_id).await?;
    let Some(documento) = proveedor
        .consultar_estado_dian(&track_limpio)
        .await
        .map_err(error_proveedor_consulta)?
    else {
        return Err(ErrorApi::no_encontrado());
    };
    Ok((StatusCode::OK, respuesta_estado_dian(&documento)))
}

async fn cargar_config(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<ConfiguracionEmision, ErrorApi> {
    let config = estado
        .configuracion_emision
        .cargar(empresa_id, usuario_id)
        .await
        .map_err(|_| ErrorApi::Interno)?;
    config.ok_or_else(ErrorApi::no_encontrado)
}

async fn proveedor(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<Arc<dyn ProveedorFacturacion>, ErrorApi> {
    estado
        .fabrica_proveedor
        .para_empresa(empresa_id, usuario_id)
        .await
        .map_err(error_proveedor_consulta)
}

fn estado_normalizado(estado: &EstadoRemoto) -> &'static str {
    match estado {
        EstadoRemoto::Autorizada(_) => "autorizada",
        EstadoRemoto::EnProceso => "en_proceso",
        EstadoRemoto::Rechazada { .. } => "rechazada",
        EstadoRemoto::NoEncontrada => "no_encontrada",
    }
}

fn respuesta_estado_dian(documento: &EstadoDianDocumento) -> Response {
    let cuerpo = EstadoDianRespuesta {
        track_id: documento.track_id.clone(),
        xml_document_key: documento.xml_document_key.clone(),
        estado: estado_normalizado(&documento.estado_remoto),
        is_valid: documento.is_valid,
        status_code: documento.status_code.clone(),
        rule_90: documento.regla_90,
        in_transmission: documento.en_transmision,
        provider_code: documento.codigo_proveedor.clone(),
    };
    (StatusCode::OK, axum::Json(cuerpo)).into_response()
}
