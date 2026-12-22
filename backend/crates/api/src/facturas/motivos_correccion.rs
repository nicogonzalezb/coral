use std::sync::Arc;

use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::ErrorCampo;
use coral_infra::configuracion_emision::ConfiguracionEmision;
use coral_infra::facturacion::{MotivoCorreccion, ProveedorFacturacion};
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
pub struct ParametrosMotivosCorreccion {
    pub document_id: Option<String>,
}

#[derive(Serialize)]
pub struct MotivoCorreccionRespuesta {
    pub id: String,
    pub document_id: i64,
    pub code: String,
    pub description: String,
}

#[derive(Serialize)]
pub struct MotivosCorreccionRespuesta {
    pub document_id: Option<i64>,
    pub items: Vec<MotivoCorreccionRespuesta>,
}

pub async fn motivos_correccion(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path(company_id): Path<String>,
    query: Result<Query<ParametrosMotivosCorreccion>, QueryRejection>,
) -> impl IntoResponse {
    let Some(ctx) = contexto_empresa(
        "motivos_correccion_catalogo",
        &company_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "motivos_correccion_catalogo",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        )
        .into_response();
    };
    let params = query.ok().map(|Query(p)| p);
    responder_resultado_ctx(
        &ctx,
        motivos_correccion_interno(estado, usuario.usuario_id, &company_id, params).await,
    )
}

async fn motivos_correccion_interno(
    estado: AppState,
    usuario_id: Uuid,
    company_id: &str,
    params: Option<ParametrosMotivosCorreccion>,
) -> Result<(StatusCode, Response), ErrorApi> {
    let empresa_id = parsear_uuid_segmento(company_id)?;
    membresia_lectura(&estado, usuario_id, empresa_id).await?;
    let Some(params) = params else {
        return Err(error_document_id());
    };
    let document_id = validar_document_id(params.document_id.as_deref())?;
    let config = cargar_config(&estado, empresa_id, usuario_id).await?;
    exigir_token_historial(&config)?;
    let proveedor = proveedor(&estado, empresa_id, usuario_id).await?;
    let motivos = proveedor
        .consultar_motivos_correccion(document_id)
        .await
        .map_err(error_proveedor_consulta)?;
    Ok((
        StatusCode::OK,
        respuesta_motivos_correccion(document_id, motivos),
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

fn validar_document_id(valor: Option<&str>) -> Result<Option<i64>, ErrorApi> {
    let Some(limpio) = valor.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let parsed = limpio.parse::<i64>().map_err(|_| error_document_id())?;
    if matches!(parsed, 5 | 4 | 94 | 15) {
        Ok(Some(parsed))
    } else {
        Err(error_document_id())
    }
}

fn error_document_id() -> ErrorApi {
    ErrorApi::Validacion(vec![ErrorCampo::nuevo(
        vec![json!("query"), json!("document_id")],
        "El tipo de documento debe ser 5, 4, 94 o 15.",
    )])
}

fn respuesta_motivos_correccion(
    document_id: Option<i64>,
    motivos: Vec<MotivoCorreccion>,
) -> Response {
    let items = motivos
        .into_iter()
        .map(|motivo| MotivoCorreccionRespuesta {
            id: motivo.id,
            document_id: motivo.document_id,
            code: motivo.code,
            description: motivo.description,
        })
        .collect();
    let cuerpo = MotivosCorreccionRespuesta { document_id, items };
    (StatusCode::OK, axum::Json(cuerpo)).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validar_document_id_acepta_ausente_y_vacio() {
        assert_eq!(validar_document_id(None).unwrap(), None);
        assert_eq!(validar_document_id(Some("")).unwrap(), None);
        assert_eq!(validar_document_id(Some("   ")).unwrap(), None);
    }

    #[test]
    fn validar_document_id_acepta_tipos_permitidos() {
        assert_eq!(validar_document_id(Some("5")).unwrap(), Some(5));
        assert_eq!(validar_document_id(Some(" 4 ")).unwrap(), Some(4));
        assert_eq!(validar_document_id(Some("94")).unwrap(), Some(94));
        assert_eq!(validar_document_id(Some("15")).unwrap(), Some(15));
    }

    #[test]
    fn validar_document_id_rechaza_tipos_no_permitidos_o_invalidos() {
        for invalido in ["93", "0", "-1", "abc", "999", "5.0"] {
            let err = validar_document_id(Some(invalido)).unwrap_err();
            match err {
                ErrorApi::Validacion(errores) => {
                    assert_eq!(errores.len(), 1);
                    assert_eq!(errores[0].loc, vec![json!("query"), json!("document_id")]);
                    assert_eq!(
                        errores[0].msg,
                        "El tipo de documento debe ser 5, 4, 94 o 15."
                    );
                }
                otro => panic!("se esperaba Validacion para {invalido}, llego {otro:?}"),
            }
        }
    }
}
