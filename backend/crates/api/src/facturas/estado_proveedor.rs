use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::ErrorCampo;
use coral_infra::configuracion_emision::ConfiguracionEmision;
use coral_infra::facturacion::{
    ConsultaEstadoInterno, EstadoInternoDocumento, EstadoRemoto, NumeroConsultaEstado,
    ProveedorFacturacion, QrDocumento,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;

use super::acceso::{contexto_empresa, membresia_lectura, parsear_uuid_segmento};
use super::config_emision::exigir_token_historial;
use super::consulta::{parsear_u32_query, responder_error};
use super::errores::ErrorApi;
use super::proveedor_api::error_proveedor_consulta;
use super::solicitud::responder_resultado_ctx;

#[derive(Deserialize)]
pub struct ParametrosEstadoProveedor {
    pub number: Option<String>,
    pub consecutive: Option<String>,
    pub prefix: Option<String>,
    pub resolution: Option<String>,
    pub order_number: Option<String>,
    pub type_document_id: Option<String>,
}

#[derive(Serialize)]
pub struct QrEstadoRespuesta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qr_dian: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Serialize)]
pub struct EstadoInternoRespuesta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document_number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document_key: Option<String>,
    pub estado: &'static str,
    pub is_valid: bool,
    pub validation_state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub type_document_id: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qr: Option<QrEstadoRespuesta>,
}

pub async fn estado_proveedor(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path(company_id): Path<String>,
    Query(params): Query<ParametrosEstadoProveedor>,
) -> impl IntoResponse {
    let Some(ctx) = contexto_empresa("estado_proveedor", &company_id, usuario.usuario_id) else {
        return responder_error(
            "estado_proveedor",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        )
        .into_response();
    };
    responder_resultado_ctx(
        &ctx,
        estado_proveedor_interno(estado, usuario.usuario_id, &company_id, params).await,
    )
}

async fn estado_proveedor_interno(
    estado: AppState,
    usuario_id: Uuid,
    company_id: &str,
    params: ParametrosEstadoProveedor,
) -> Result<(StatusCode, Response), ErrorApi> {
    let empresa_id = parsear_uuid_segmento(company_id)?;
    membresia_lectura(&estado, usuario_id, empresa_id).await?;
    let config = cargar_config(&estado, empresa_id, usuario_id).await?;
    let consulta = validar_consulta(params, &config)?;
    exigir_token_historial(&config)?;
    let proveedor = proveedor(&estado, empresa_id, usuario_id).await?;
    let Some(documento) = proveedor
        .consultar_estado_interno(&consulta)
        .await
        .map_err(error_proveedor_consulta)?
    else {
        return Err(ErrorApi::no_encontrado());
    };
    Ok((StatusCode::OK, respuesta_estado(&documento)))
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
    params: ParametrosEstadoProveedor,
    config: &ConfiguracionEmision,
) -> Result<ConsultaEstadoInterno, ErrorApi> {
    let number = recortar_opcional(params.number, "number")?;
    let consecutive = recortar_opcional(params.consecutive, "consecutive")?;
    let prefix = recortar_opcional(params.prefix, "prefix")?.or_else(|| {
        config
            .resolucion
            .as_ref()
            .map(|r| r.prefijo.trim().to_owned())
            .filter(|p| !p.is_empty())
    });
    let numero = match (number, consecutive) {
        (Some(prefijado), None) => NumeroConsultaEstado::prefijado(prefijado),
        (None, Some(consecutivo)) => {
            let Some(prefijo) = prefix.clone() else {
                return Err(campo_query(
                    "prefix",
                    "Se requiere prefijo para consultar por consecutivo.",
                ));
            };
            NumeroConsultaEstado::consecutivo(prefijo, consecutivo)
        }
        (Some(_), Some(_)) => {
            return Err(campo_query(
                "number",
                "Envía solo number o consecutive, no ambos.",
            ));
        }
        (None, None) => {
            return Err(campo_query("number", "Debes enviar number o consecutive."));
        }
    };
    let resolution = recortar_opcional(params.resolution, "resolution")?
        .or_else(|| config.resolucion.as_ref().map(|r| r.numero.clone()));
    let order_number = recortar_opcional(params.order_number, "order_number")?;
    let type_document_id =
        parsear_u32_query(params.type_document_id.as_deref(), "type_document_id")?;
    if type_document_id == Some(0) {
        return Err(campo_query(
            "type_document_id",
            "El tipo de documento debe ser mayor a 0.",
        ));
    }
    Ok(ConsultaEstadoInterno {
        numero,
        prefix,
        resolution,
        order_number,
        type_document_id,
    })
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
    if limpio.chars().count() > 50 {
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

fn estado_normalizado(estado: &EstadoRemoto) -> &'static str {
    match estado {
        EstadoRemoto::Autorizada(_) => "autorizada",
        EstadoRemoto::EnProceso => "en_proceso",
        EstadoRemoto::Rechazada { .. } => "rechazada",
        EstadoRemoto::NoEncontrada => "no_encontrada",
    }
}

fn respuesta_estado(documento: &EstadoInternoDocumento) -> Response {
    let cuerpo = EstadoInternoRespuesta {
        uuid: documento.uuid.clone(),
        document_number: documento.document_number.clone(),
        document_key: documento.document_key.clone(),
        estado: estado_normalizado(&documento.estado_remoto),
        is_valid: documento.is_valid,
        validation_state: documento.validation_state.as_str().to_owned(),
        type_document_id: documento.type_document_id,
        qr: documento.qr.as_ref().map(mapear_qr_respuesta),
    };
    (StatusCode::OK, axum::Json(cuerpo)).into_response()
}

fn mapear_qr_respuesta(qr: &QrDocumento) -> QrEstadoRespuesta {
    QrEstadoRespuesta {
        qr_dian: qr.qr_dian.clone(),
        data: qr.data.clone(),
        path: qr.path.clone(),
        url: qr.url.clone(),
    }
}
