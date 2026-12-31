use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use coral_app::facturas;
use coral_domain::facturas::Borrador;
use coral_infra::facturas::FacturaRegistro;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::{DocumentoEnEmpresa, EmpresaId, RutaDiferida};

use super::consulta::{parsear_parametros_lista, ParametrosListaEntrada};
use super::cuerpo::JsonCuerpo;
use super::errores::ErrorApi;
use super::respuesta_factura::responder_factura;
use super::respuestas::{factura_a_respuesta, ListaFacturasRespuesta};
use super::solicitud::{responder_error_ctx, responder_resultado_ctx, ContextoSolicitud};

pub async fn listar_facturas(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(empresa): RutaDiferida<EmpresaId>,
    Query(entrada): Query<ParametrosListaEntrada>,
) -> impl IntoResponse {
    let EmpresaId(empresa_id) = match empresa {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let ctx = ContextoSolicitud::para_empresa("listar_facturas", empresa_id, usuario.usuario_id);
    let params = match parsear_parametros_lista(entrada) {
        Ok(v) => v,
        Err(error) => return responder_error_ctx(&ctx, error),
    };
    let resultado = facturas::listar(
        &estado.dependencias(),
        empresa_id,
        usuario.usuario_id,
        params.limit,
        params.offset,
    )
    .await;
    responder_resultado_ctx(
        &ctx,
        resultado
            .map(|lista| (StatusCode::OK, respuesta_lista(&lista)))
            .map_err(ErrorApi::from),
    )
}

pub async fn crear_factura(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(empresa): RutaDiferida<EmpresaId>,
    JsonCuerpo(borrador): JsonCuerpo<Borrador>,
) -> impl IntoResponse {
    let EmpresaId(empresa_id) = match empresa {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let ctx = ContextoSolicitud::para_empresa("crear_factura", empresa_id, usuario.usuario_id);
    let resultado = facturas::crear(
        &estado.dependencias(),
        empresa_id,
        usuario.usuario_id,
        borrador,
    )
    .await;
    responder_factura(&ctx, StatusCode::CREATED, resultado)
}

pub async fn obtener_factura(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    let ctx = ContextoSolicitud::para_documento("obtener_factura", ruta, usuario.usuario_id);
    let resultado = facturas::obtener(
        &estado.dependencias(),
        ruta.empresa_id,
        usuario.usuario_id,
        ruta.documento_id,
    )
    .await;
    responder_factura(&ctx, StatusCode::OK, resultado)
}

pub async fn actualizar_factura(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(borrador): JsonCuerpo<Borrador>,
) -> impl IntoResponse {
    let ruta = match ruta {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let ctx = ContextoSolicitud::para_documento("actualizar_factura", ruta, usuario.usuario_id);
    let resultado = facturas::actualizar(
        &estado.dependencias(),
        ruta.empresa_id,
        usuario.usuario_id,
        ruta.documento_id,
        borrador,
    )
    .await;
    responder_factura(&ctx, StatusCode::OK, resultado)
}

fn respuesta_lista(lista: &[FacturaRegistro]) -> Response {
    let items = lista.iter().map(factura_a_respuesta).collect();
    (StatusCode::OK, Json(ListaFacturasRespuesta { items })).into_response()
}
