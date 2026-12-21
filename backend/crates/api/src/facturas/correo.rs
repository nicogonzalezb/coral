use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::{ErrorCampo, EstadoFactura};
use coral_infra::configuracion_emision::ConfiguracionEmision;
use coral_infra::facturacion::{
    normalizar_destinatarios_correo, normalizar_track_id, ProveedorFacturacion,
};
use coral_infra::facturas::FacturaRegistro;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;

use super::acceso::{contexto_factura, membresia_escritura};
use super::config_emision::exigir_token_historial;
use super::consulta::responder_error;
use super::cuerpo::deserializar_cuerpo;
use super::errores::ErrorApi;
use super::proveedor_api::error_proveedor_consulta;
use super::solicitud::responder_resultado_ctx;

const MAX_BYTES_CUERPO_CORREO: usize = 16 * 1024;

#[derive(Deserialize)]
struct SolicitudReenvioCorreo {
    emails: Vec<String>,
}

#[derive(Serialize)]
struct RespuestaReenvioCorreo {
    sent: bool,
    recipients_count: usize,
}

pub async fn reenviar_correo(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, invoice_id)): Path<(String, String)>,
    body: Body,
) -> impl IntoResponse {
    let Some(ctx) = contexto_factura(
        "reenviar_correo",
        &company_id,
        &invoice_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "reenviar_correo",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        )
        .into_response();
    };
    let factura_id = ctx.factura_id.unwrap_or(Uuid::nil());
    responder_resultado_ctx(
        &ctx,
        ejecutar_reenvio_correo(estado, ctx.empresa_id, usuario.usuario_id, factura_id, body).await,
    )
}

async fn ejecutar_reenvio_correo(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    body: Body,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_escritura(&estado, usuario_id, empresa_id).await?;
    let destinatarios = leer_y_validar_destinatarios(body).await?;
    let factura = cargar_factura(&estado, empresa_id, usuario_id, factura_id).await?;
    let cufe = extraer_cufe_autorizado(&factura)?;
    let config = cargar_config(&estado, empresa_id, usuario_id).await?;
    exigir_token_historial(&config)?;
    let proveedor = obtener_proveedor(&estado, empresa_id, usuario_id).await?;
    let Some(resultado) = proveedor
        .reenviar_correo(&cufe, &destinatarios)
        .await
        .map_err(error_proveedor_consulta)?
    else {
        return Err(ErrorApi::no_encontrado());
    };
    tracing::info!(
        operacion = "reenviar_correo",
        empresa_id = %empresa_id,
        factura_id = %factura_id,
        usuario_id = %usuario_id,
        recipients_count = resultado.recipients_count,
        "correo de factura reenviado"
    );
    let respuesta = RespuestaReenvioCorreo {
        sent: true,
        recipients_count: resultado.recipients_count,
    };
    Ok((
        StatusCode::OK,
        (StatusCode::OK, axum::Json(respuesta)).into_response(),
    ))
}

async fn leer_y_validar_destinatarios(body: Body) -> Result<Vec<String>, ErrorApi> {
    let bytes = to_bytes(body, MAX_BYTES_CUERPO_CORREO).await.map_err(|_| {
        ErrorApi::Validacion(vec![ErrorCampo::nuevo(
            vec![json!("body")],
            "Cuerpo JSON inválido.",
        )])
    })?;
    let solicitud: SolicitudReenvioCorreo =
        deserializar_cuerpo(&bytes).map_err(ErrorApi::Validacion)?;
    normalizar_destinatarios_correo(&solicitud.emails).map_err(|err| {
        ErrorApi::Validacion(vec![ErrorCampo::nuevo(
            vec![json!("body"), json!("emails")],
            err.mensaje(),
        )])
    })
}

async fn cargar_factura(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
) -> Result<FacturaRegistro, ErrorApi> {
    match estado
        .facturas
        .obtener(empresa_id, usuario_id, factura_id)
        .await
    {
        Ok(Some(factura)) => Ok(factura),
        Ok(None) => Err(ErrorApi::no_encontrado()),
        Err(_) => Err(ErrorApi::Interno),
    }
}

fn extraer_cufe_autorizado(factura: &FacturaRegistro) -> Result<String, ErrorApi> {
    if factura.estado != EstadoFactura::Authorized {
        return Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "invoice_not_authorized",
            "Solo se puede reenviar el correo de una factura autorizada.",
        ));
    }
    factura
        .cufe
        .as_deref()
        .and_then(normalizar_track_id)
        .ok_or(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "invoice_missing_cufe",
            "La factura autorizada no tiene un CUFE válido para reenviar el correo.",
        ))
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

async fn obtener_proveedor(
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
