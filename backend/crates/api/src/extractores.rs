use axum::extract::rejection::PathRejection;
use axum::extract::{FromRequestParts, MatchedPath, Path};
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RechazoRutaNoEncontrada;

impl IntoResponse for RechazoRutaNoEncontrada {
    fn into_response(self) -> Response {
        (
            StatusCode::NOT_FOUND,
            Json(json!({ "code": "not_found", "detail": "No encontrado." })),
        )
            .into_response()
    }
}

#[derive(Debug)]
pub enum RechazoRuta {
    Path(PathRejection),
    NoEncontrado(RechazoRutaNoEncontrada),
}

impl IntoResponse for RechazoRuta {
    fn into_response(self) -> Response {
        match self {
            Self::Path(rechazo) => rechazo.into_response(),
            Self::NoEncontrado(rechazo) => rechazo.into_response(),
        }
    }
}

pub struct RutaDiferida<T>(pub Result<T, RechazoRutaNoEncontrada>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmpresaId(pub Uuid);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentoEnEmpresa {
    pub empresa_id: Uuid,
    pub documento_id: Uuid,
}

#[derive(Deserialize)]
struct RutaEmpresa {
    company_id: String,
}

#[derive(Deserialize)]
struct RutaDocumentoEnEmpresa {
    company_id: String,
    #[serde(
        alias = "invoice_id",
        alias = "credit_note_id",
        alias = "debit_note_id"
    )]
    documento_id: String,
}

fn ruta_para_log(parts: &Parts) -> &str {
    parts
        .extensions
        .get::<MatchedPath>()
        .map(MatchedPath::as_str)
        .unwrap_or("desconocida")
}

fn parsear_uuid_ruta(
    parts: &Parts,
    campo: &'static str,
    valor: &str,
) -> Result<Uuid, RechazoRutaNoEncontrada> {
    Uuid::parse_str(valor).map_err(|_| {
        tracing::warn!(
            operacion = "extraer_uuid_ruta",
            campo,
            method = %parts.method,
            path = %ruta_para_log(parts),
            "segmento uuid invalido en ruta"
        );
        RechazoRutaNoEncontrada
    })
}

impl<S> FromRequestParts<S> for RutaDiferida<EmpresaId>
where
    S: Send + Sync,
{
    type Rejection = PathRejection;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Path(ruta) = Path::<RutaEmpresa>::from_request_parts(parts, state)
            .await
            .inspect_err(|_| {
                tracing::warn!(
                    operacion = "extraer_uuid_ruta",
                    campo = "company_id",
                    method = %parts.method,
                    path = %ruta_para_log(parts),
                    "parametro de empresa invalido en ruta"
                );
            })?;
        Ok(Self(
            parsear_uuid_ruta(parts, "company_id", &ruta.company_id).map(EmpresaId),
        ))
    }
}

impl<S> FromRequestParts<S> for EmpresaId
where
    S: Send + Sync,
{
    type Rejection = RechazoRuta;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let RutaDiferida(resultado) = RutaDiferida::<Self>::from_request_parts(parts, state)
            .await
            .map_err(RechazoRuta::Path)?;
        resultado.map_err(RechazoRuta::NoEncontrado)
    }
}

impl<S> FromRequestParts<S> for RutaDiferida<DocumentoEnEmpresa>
where
    S: Send + Sync,
{
    type Rejection = PathRejection;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Path(ruta) = Path::<RutaDocumentoEnEmpresa>::from_request_parts(parts, state)
            .await
            .inspect_err(|_| {
                tracing::warn!(
                    operacion = "extraer_uuid_ruta",
                    campo = "documento_id",
                    method = %parts.method,
                    path = %ruta_para_log(parts),
                    "parametros de documento en empresa invalidos en ruta"
                );
            })?;
        let resultado =
            parsear_uuid_ruta(parts, "company_id", &ruta.company_id).and_then(|empresa_id| {
                parsear_uuid_ruta(parts, "documento_id", &ruta.documento_id).map(|documento_id| {
                    DocumentoEnEmpresa {
                        empresa_id,
                        documento_id,
                    }
                })
            });
        Ok(Self(resultado))
    }
}

impl<S> FromRequestParts<S> for DocumentoEnEmpresa
where
    S: Send + Sync,
{
    type Rejection = RechazoRuta;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let RutaDiferida(resultado) = RutaDiferida::<Self>::from_request_parts(parts, state)
            .await
            .map_err(RechazoRuta::Path)?;
        resultado.map_err(RechazoRuta::NoEncontrado)
    }
}

#[cfg(test)]
mod tests {
    use axum::body::{to_bytes, Body};
    use axum::extract::{Path, Query};
    use axum::http::{Method, Request, StatusCode};
    use axum::response::{IntoResponse, Response};
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use serde::Deserialize;
    use serde_json::{json, Value};
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::{DocumentoEnEmpresa, EmpresaId, RutaDiferida};
    use crate::facturas::cuerpo::JsonCuerpo;

    #[derive(Deserialize)]
    struct RutaExtra {
        extra: String,
    }

    async fn handler_empresa(EmpresaId(empresa_id): EmpresaId) -> Json<Value> {
        Json(json!({ "empresa_id": empresa_id }))
    }

    async fn handler_empresa_con_extra(
        EmpresaId(empresa_id): EmpresaId,
        Path(RutaExtra { extra }): Path<RutaExtra>,
    ) -> Json<Value> {
        Json(json!({ "empresa_id": empresa_id, "extra": extra }))
    }

    async fn handler_documento(ruta: DocumentoEnEmpresa) -> Json<Value> {
        Json(json!({
            "empresa_id": ruta.empresa_id,
            "documento_id": ruta.documento_id,
        }))
    }

    async fn handler_documento_con_extra(
        ruta: DocumentoEnEmpresa,
        Path(RutaExtra { extra }): Path<RutaExtra>,
    ) -> Json<Value> {
        Json(json!({
            "empresa_id": ruta.empresa_id,
            "documento_id": ruta.documento_id,
            "extra": extra,
        }))
    }

    fn router_prueba() -> Router {
        Router::new()
            .route("/companies/{company_id}/invoices", get(handler_empresa))
            .route(
                "/companies/{company_id}/dian/{extra}",
                get(handler_empresa_con_extra),
            )
            .route(
                "/companies/{company_id}/invoices/{invoice_id}",
                get(handler_documento),
            )
            .route(
                "/companies/{company_id}/credit-notes/{credit_note_id}",
                get(handler_documento),
            )
            .route(
                "/companies/{company_id}/debit-notes/{debit_note_id}",
                get(handler_documento),
            )
            .route(
                "/companies/{company_id}/invoices/{invoice_id}/documents/{extra}",
                get(handler_documento_con_extra),
            )
    }

    async fn ejecutar_get(uri: &str) -> (StatusCode, Value) {
        let respuesta = router_prueba()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = respuesta.status();
        let bytes = to_bytes(respuesta.into_body(), usize::MAX).await.unwrap();
        let cuerpo: Value = serde_json::from_slice(&bytes).unwrap();
        (status, cuerpo)
    }

    #[tokio::test]
    async fn empresa_id_extrae_uuid_valido() {
        let empresa_id = Uuid::new_v4();
        let (status, cuerpo) = ejecutar_get(&format!("/companies/{empresa_id}/invoices")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(cuerpo["empresa_id"], json!(empresa_id));
    }

    #[tokio::test]
    async fn empresa_id_convive_con_segmento_adicional() {
        let empresa_id = Uuid::new_v4();
        let (status, cuerpo) =
            ejecutar_get(&format!("/companies/{empresa_id}/dian/track-123")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(cuerpo["empresa_id"], json!(empresa_id));
        assert_eq!(cuerpo["extra"], json!("track-123"));
    }

    #[tokio::test]
    async fn empresa_id_devuelve_404_uniforme_si_uuid_es_invalido() {
        let (status, cuerpo) = ejecutar_get("/companies/no-es-uuid/invoices").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(
            cuerpo,
            json!({ "code": "not_found", "detail": "No encontrado." })
        );
    }

    #[tokio::test]
    async fn documento_en_empresa_extrae_factura_nc_y_nd_validos() {
        let empresa_id = Uuid::new_v4();
        let documento_id = Uuid::new_v4();
        for ruta in [
            format!("/companies/{empresa_id}/invoices/{documento_id}"),
            format!("/companies/{empresa_id}/credit-notes/{documento_id}"),
            format!("/companies/{empresa_id}/debit-notes/{documento_id}"),
        ] {
            let (status, cuerpo) = ejecutar_get(&ruta).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(cuerpo["empresa_id"], json!(empresa_id));
            assert_eq!(cuerpo["documento_id"], json!(documento_id));
        }
    }

    #[tokio::test]
    async fn documento_en_empresa_convive_con_tercer_segmento() {
        let empresa_id = Uuid::new_v4();
        let documento_id = Uuid::new_v4();
        let (status, cuerpo) = ejecutar_get(&format!(
            "/companies/{empresa_id}/invoices/{documento_id}/documents/pdf"
        ))
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(cuerpo["empresa_id"], json!(empresa_id));
        assert_eq!(cuerpo["documento_id"], json!(documento_id));
        assert_eq!(cuerpo["extra"], json!("pdf"));
    }

    #[tokio::test]
    async fn documento_en_empresa_devuelve_404_uniforme_si_empresa_id_es_invalido() {
        let documento_id = Uuid::new_v4();
        let (status, cuerpo) =
            ejecutar_get(&format!("/companies/no-es-uuid/invoices/{documento_id}")).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(
            cuerpo,
            json!({ "code": "not_found", "detail": "No encontrado." })
        );
    }

    #[tokio::test]
    async fn documento_en_empresa_devuelve_404_uniforme_si_documento_id_es_invalido() {
        let empresa_id = Uuid::new_v4();
        for ruta in [
            format!("/companies/{empresa_id}/invoices/no-es-uuid"),
            format!("/companies/{empresa_id}/credit-notes/no-es-uuid"),
            format!("/companies/{empresa_id}/debit-notes/no-es-uuid"),
        ] {
            let (status, cuerpo) = ejecutar_get(&ruta).await;
            assert_eq!(status, StatusCode::NOT_FOUND);
            assert_eq!(
                cuerpo,
                json!({ "code": "not_found", "detail": "No encontrado." })
            );
        }
    }

    #[derive(Deserialize)]
    struct ConsultaPrueba {
        limit: Option<String>,
    }

    #[derive(Deserialize)]
    struct CuerpoPrueba {
        valor: String,
    }

    async fn handler_empresa_con_query(
        RutaDiferida(empresa): RutaDiferida<EmpresaId>,
        Query(consulta): Query<ConsultaPrueba>,
    ) -> Response {
        let EmpresaId(empresa_id) = match empresa {
            Ok(valor) => valor,
            Err(rechazo) => return rechazo.into_response(),
        };
        Json(json!({ "empresa_id": empresa_id, "limit": consulta.limit })).into_response()
    }

    async fn handler_empresa_con_cuerpo(
        RutaDiferida(empresa): RutaDiferida<EmpresaId>,
        JsonCuerpo(cuerpo): JsonCuerpo<CuerpoPrueba>,
    ) -> Response {
        let EmpresaId(empresa_id) = match empresa {
            Ok(valor) => valor,
            Err(rechazo) => return rechazo.into_response(),
        };
        Json(json!({ "empresa_id": empresa_id, "valor": cuerpo.valor })).into_response()
    }

    async fn handler_documento_con_query(
        RutaDiferida(documento): RutaDiferida<DocumentoEnEmpresa>,
        Query(consulta): Query<ConsultaPrueba>,
    ) -> Response {
        let ruta = match documento {
            Ok(valor) => valor,
            Err(rechazo) => return rechazo.into_response(),
        };
        Json(json!({
            "empresa_id": ruta.empresa_id,
            "documento_id": ruta.documento_id,
            "limit": consulta.limit,
        }))
        .into_response()
    }

    async fn handler_documento_con_cuerpo(
        RutaDiferida(documento): RutaDiferida<DocumentoEnEmpresa>,
        JsonCuerpo(cuerpo): JsonCuerpo<CuerpoPrueba>,
    ) -> Response {
        let ruta = match documento {
            Ok(valor) => valor,
            Err(rechazo) => return rechazo.into_response(),
        };
        Json(json!({
            "empresa_id": ruta.empresa_id,
            "documento_id": ruta.documento_id,
            "valor": cuerpo.valor,
        }))
        .into_response()
    }

    fn router_precedencia() -> Router {
        Router::new()
            .route(
                "/companies/{company_id}/query",
                get(handler_empresa_con_query),
            )
            .route(
                "/companies/{company_id}/body",
                post(handler_empresa_con_cuerpo),
            )
            .route(
                "/companies/{company_id}/invoices/{invoice_id}/query",
                get(handler_documento_con_query),
            )
            .route(
                "/companies/{company_id}/invoices/{invoice_id}/body",
                post(handler_documento_con_cuerpo),
            )
    }

    async fn ejecutar_precedencia(method: Method, uri: &str, body: Body) -> (StatusCode, Vec<u8>) {
        let respuesta = router_precedencia()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(uri)
                    .body(body)
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = respuesta.status();
        let bytes = to_bytes(respuesta.into_body(), usize::MAX).await.unwrap();
        (status, bytes.to_vec())
    }

    #[tokio::test]
    async fn uuid_invalido_con_query_invalida_devuelve_400() {
        for uri in [
            "/companies/no-es-uuid/query?limit=1&limit=2",
            "/companies/no-es-uuid/invoices/no-es-uuid/query?limit=1&limit=2",
        ] {
            let (status, _) = ejecutar_precedencia(Method::GET, uri, Body::empty()).await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
        }
    }

    #[tokio::test]
    async fn uuid_invalido_con_cuerpo_invalido_devuelve_422() {
        for (uri, cuerpo_enviado) in [
            ("/companies/no-es-uuid/body", Body::empty()),
            (
                "/companies/no-es-uuid/invoices/no-es-uuid/body",
                Body::empty(),
            ),
            (
                "/companies/no-es-uuid/invoices/no-es-uuid/body",
                Body::from("{"),
            ),
        ] {
            let (status, bytes) = ejecutar_precedencia(Method::POST, uri, cuerpo_enviado).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            let cuerpo: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(cuerpo["code"], json!("validation_failed"));
        }
    }

    #[tokio::test]
    async fn uuid_invalido_con_query_o_cuerpo_valido_devuelve_404() {
        for (method, uri, cuerpo_enviado) in [
            (
                Method::GET,
                "/companies/no-es-uuid/query?limit=10",
                Body::empty(),
            ),
            (
                Method::GET,
                "/companies/no-es-uuid/invoices/no-es-uuid/query?limit=10",
                Body::empty(),
            ),
            (
                Method::POST,
                "/companies/no-es-uuid/body",
                Body::from(r#"{"valor":"ok"}"#),
            ),
            (
                Method::POST,
                "/companies/no-es-uuid/invoices/no-es-uuid/body",
                Body::from(r#"{"valor":"ok"}"#),
            ),
        ] {
            let (status, bytes) = ejecutar_precedencia(method, uri, cuerpo_enviado).await;
            assert_eq!(status, StatusCode::NOT_FOUND);
            let cuerpo: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(
                cuerpo,
                json!({ "code": "not_found", "detail": "No encontrado." })
            );
        }
    }

    #[tokio::test]
    async fn utf8_invalido_en_path_preserva_rechazo_400_en_extractores_directos() {
        let empresa_id = Uuid::new_v4();
        let documento_id = Uuid::new_v4();
        for uri in [
            "/companies/%FF/invoices".to_owned(),
            format!("/companies/{empresa_id}/invoices/%FF"),
            format!("/companies/{empresa_id}/invoices/{documento_id}/documents/%FF"),
        ] {
            let respuesta = router_prueba()
                .oneshot(Request::builder().uri(&uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(
                respuesta.status(),
                StatusCode::BAD_REQUEST,
                "GET {uri} debio preservar 400 de Path"
            );
        }
    }

    #[tokio::test]
    async fn utf8_invalido_en_path_preserva_rechazo_400_antes_de_query_y_cuerpo() {
        let empresa_id = Uuid::new_v4();
        let documento_id = Uuid::new_v4();
        for (method, uri, body) in [
            (
                Method::GET,
                "/companies/%FF/query?limit=1&limit=2".to_owned(),
                Body::empty(),
            ),
            (
                Method::POST,
                "/companies/%FF/body".to_owned(),
                Body::empty(),
            ),
            (
                Method::POST,
                format!("/companies/%FF/invoices/{documento_id}/body"),
                Body::empty(),
            ),
            (
                Method::POST,
                format!("/companies/{empresa_id}/invoices/%FF/body"),
                Body::empty(),
            ),
        ] {
            let (status, _) = ejecutar_precedencia(method.clone(), &uri, body).await;
            assert_eq!(
                status,
                StatusCode::BAD_REQUEST,
                "{method} {uri} debio preservar 400 de Path"
            );
        }
    }
}
