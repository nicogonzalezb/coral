use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::{redondear_a_centavos, ErrorCampo};
use coral_infra::configuracion_emision::ConfiguracionEmision;
use coral_infra::facturacion::{
    normalizar_prefijo, normalizar_resolucion, ConsultaUltimoDocumento, ProveedorFacturacion,
    UltimoDocumentoValido,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;

use super::acceso::{contexto_empresa, membresia_lectura, parsear_uuid_segmento};
use super::config_emision::exigir_token_historial;
use super::consulta::responder_error;
use super::errores::ErrorApi;
use super::proveedor_api::error_proveedor_consulta;
use super::solicitud::responder_resultado_ctx;

#[derive(Deserialize)]
pub struct ParametrosUltimoDocumento {
    pub resolution: Option<String>,
    pub prefix: Option<String>,
}

#[derive(Serialize)]
pub struct UltimoDocumentoRespuesta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document_number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolution: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invoice_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_valid: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resend: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<String>,
}

pub async fn ultimo_documento_proveedor(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path(company_id): Path<String>,
    Query(params): Query<ParametrosUltimoDocumento>,
) -> impl IntoResponse {
    let Some(ctx) = contexto_empresa(
        "ultimo_documento_proveedor",
        &company_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "ultimo_documento_proveedor",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        )
        .into_response();
    };
    responder_resultado_ctx(
        &ctx,
        ultimo_documento_proveedor_interno(estado, usuario.usuario_id, &company_id, params).await,
    )
}

async fn ultimo_documento_proveedor_interno(
    estado: AppState,
    usuario_id: Uuid,
    company_id: &str,
    params: ParametrosUltimoDocumento,
) -> Result<(StatusCode, Response), ErrorApi> {
    let empresa_id = parsear_uuid_segmento(company_id)?;
    membresia_lectura(&estado, usuario_id, empresa_id).await?;
    let consulta = validar_consulta(params)?;
    let config = cargar_config(&estado, empresa_id, usuario_id).await?;
    exigir_token_historial(&config)?;
    let proveedor = proveedor(&estado, empresa_id, usuario_id).await?;
    let Some(documento) = proveedor
        .consultar_ultimo_documento(&consulta)
        .await
        .map_err(error_proveedor_consulta)?
    else {
        return Err(ErrorApi::no_encontrado());
    };
    Ok((StatusCode::OK, respuesta_ultimo_documento(&documento)))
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

fn validar_consulta(
    params: ParametrosUltimoDocumento,
) -> Result<ConsultaUltimoDocumento, ErrorApi> {
    let resolution = params
        .resolution
        .as_deref()
        .and_then(normalizar_resolucion)
        .ok_or_else(|| {
            campo_query(
                "resolution",
                "La resolución es obligatoria y debe contener un formato válido.",
            )
        })?;
    let prefix = match params.prefix.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(valor) => {
            let normalizado = normalizar_prefijo(valor)
                .ok_or_else(|| campo_query("prefix", "El prefijo tiene un formato inválido."))?;
            Some(normalizado)
        }
    };
    Ok(ConsultaUltimoDocumento { resolution, prefix })
}

fn campo_query(nombre: &'static str, msg: &str) -> ErrorApi {
    ErrorApi::Validacion(vec![ErrorCampo::nuevo(
        vec![json!("query"), json!(nombre)],
        msg,
    )])
}

fn respuesta_ultimo_documento(documento: &UltimoDocumentoValido) -> Response {
    let cuerpo = UltimoDocumentoRespuesta {
        uuid: documento.uuid.clone(),
        document_number: documento.document_number.clone(),
        prefix: documento.prefix.clone(),
        resolution: documento.resolution.clone(),
        document_key: documento.document_key.clone(),
        invoice_date: documento.invoice_date.clone(),
        is_valid: documento.is_valid,
        status: documento.status.clone(),
        resend: documento.resend,
        total: documento
            .total
            .map(|d| format!("{:.2}", redondear_a_centavos(d))),
    };
    (StatusCode::OK, axum::Json(cuerpo)).into_response()
}
