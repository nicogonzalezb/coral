use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::NaiveDate;
use coral_app::config_emision::exigir_token_historial;
use coral_domain::facturas::ErrorCampo;
use coral_infra::facturacion::{FiltroHistorial, PaginaHistorial, ProveedorFacturacion};
use serde::Deserialize;
use serde::Serialize;
use serde_json::json;
use std::sync::Arc;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::{EmpresaId, RutaDiferida};

use super::acceso::membresia_lectura;
use super::consulta::parsear_u32_query;
use super::errores::ErrorApi;
use super::proveedor_api::error_proveedor_consulta;
use super::solicitud::{responder_resultado_ctx, ContextoSolicitud};

#[derive(Deserialize)]
pub struct ParametrosHistorial {
    pub page: Option<String>,
    pub limit: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub number: Option<String>,
    pub prefix: Option<String>,
    pub resolution: Option<String>,
}

#[derive(Serialize)]
pub struct RegistroHistorialRespuesta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_reference: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub customer_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub customer_document: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

#[derive(Serialize)]
pub struct PaginaHistorialRespuesta {
    pub items: Vec<RegistroHistorialRespuesta>,
    pub page: u32,
    pub limit: u32,
    pub total: u32,
}

pub async fn historial_proveedor(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(empresa): RutaDiferida<EmpresaId>,
    Query(params): Query<ParametrosHistorial>,
) -> impl IntoResponse {
    let EmpresaId(empresa_id) = match empresa {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let ctx =
        ContextoSolicitud::para_empresa("historial_proveedor", empresa_id, usuario.usuario_id);
    responder_resultado_ctx(
        &ctx,
        ejecutar_historial(estado, empresa_id, usuario.usuario_id, params).await,
    )
}

async fn ejecutar_historial(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    params: ParametrosHistorial,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_lectura(&estado, usuario_id, empresa_id).await?;
    let filtro = validar_filtro(params)?;
    let config = cargar_config(&estado, empresa_id, usuario_id).await?;
    exigir_token_historial(&config)?;
    let proveedor = proveedor(&estado, empresa_id, usuario_id).await?;
    let pagina = proveedor
        .historial(&filtro)
        .await
        .map_err(error_proveedor_consulta)?;
    Ok((StatusCode::OK, respuesta_pagina(&pagina)))
}

async fn cargar_config(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<coral_infra::configuracion_emision::ConfiguracionEmision, ErrorApi> {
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

fn validar_filtro(params: ParametrosHistorial) -> Result<FiltroHistorial, ErrorApi> {
    let page = parsear_u32_query(params.page.as_deref(), "page")?.unwrap_or(1);
    let limit = parsear_u32_query(params.limit.as_deref(), "limit")?.unwrap_or(50);
    validar_paginacion_historial(page, limit)?;
    let start = parsear_fecha_opcional(params.start_date, "start_date")?;
    let end = parsear_fecha_opcional(params.end_date, "end_date")?;
    validar_rango_fechas(&start, &end)?;
    Ok(FiltroHistorial {
        page,
        limit,
        start_date: start,
        end_date: end,
        number: recortar_opcional(params.number, "number")?,
        prefix: recortar_opcional(params.prefix, "prefix")?,
        resolution: recortar_opcional(params.resolution, "resolution")?,
    })
}

fn validar_paginacion_historial(page: u32, limit: u32) -> Result<(), ErrorApi> {
    if page < 1 {
        return Err(campo_query("page", "La página debe ser al menos 1."));
    }
    if !(1..=50).contains(&limit) {
        return Err(campo_query("limit", "El límite debe estar entre 1 y 50."));
    }
    Ok(())
}

fn validar_rango_fechas(inicio: &Option<String>, fin: &Option<String>) -> Result<(), ErrorApi> {
    if let (Some(a), Some(b)) = (inicio, fin) {
        if a > b {
            return Err(campo_query(
                "end_date",
                "La fecha final debe ser posterior o igual a la inicial.",
            ));
        }
    }
    Ok(())
}

fn parsear_fecha_opcional(
    valor: Option<String>,
    nombre: &'static str,
) -> Result<Option<String>, ErrorApi> {
    let Some(texto) = valor else {
        return Ok(None);
    };
    if texto.trim().is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(texto.trim(), "%Y-%m-%d")
        .map_err(|_| campo_query(nombre, "Fecha inválida; use YYYY-MM-DD."))?;
    Ok(Some(texto.trim().to_owned()))
}

fn recortar_opcional(
    valor: Option<String>,
    nombre: &'static str,
) -> Result<Option<String>, ErrorApi> {
    let Some(texto) = valor else {
        return Ok(None);
    };
    let limpio = texto.trim().to_owned();
    if limpio.is_empty() {
        return Ok(None);
    }
    if limpio.len() > 50 {
        return Err(campo_query(nombre, "Máximo 50 caracteres."));
    }
    Ok(Some(limpio))
}

fn campo_query(nombre: &'static str, msg: &str) -> ErrorApi {
    ErrorApi::Validacion(vec![ErrorCampo::nuevo(
        vec![json!("query"), json!(nombre)],
        msg,
    )])
}

fn respuesta_pagina(pagina: &PaginaHistorial) -> Response {
    let items: Vec<RegistroHistorialRespuesta> = pagina
        .items
        .iter()
        .map(|r| RegistroHistorialRespuesta {
            provider_reference: r.provider_reference.clone(),
            number: r.number.clone(),
            issue_date: r.issue_date.clone(),
            customer_name: r.customer_name.clone(),
            customer_document: r.customer_document.clone(),
            total: r.total.clone(),
            status: r.status.clone(),
        })
        .collect();
    let cuerpo = PaginaHistorialRespuesta {
        items,
        page: pagina.page,
        limit: pagina.limit,
        total: pagina.total,
    };
    (StatusCode::OK, axum::Json(cuerpo)).into_response()
}
