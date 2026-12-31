use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use coral_app::notas;
use coral_infra::facturas::notas::TipoNota;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::DocumentoEnEmpresa;

use super::super::idempotencia::leer_clave_idempotencia;
use super::super::solicitud::{responder_error_ctx, ContextoSolicitud};
use super::operaciones::OperacionesNota;
use super::respuestas::responder_nota;

pub async fn emitir_nota_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
    cabeceras: HeaderMap,
) -> impl IntoResponse {
    emitir_nota(
        TipoNota::Credito,
        estado,
        usuario.usuario_id,
        ruta,
        &cabeceras,
    )
    .await
}

pub async fn emitir_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
    cabeceras: HeaderMap,
) -> impl IntoResponse {
    emitir_nota(
        TipoNota::Debito,
        estado,
        usuario.usuario_id,
        ruta,
        &cabeceras,
    )
    .await
}

async fn emitir_nota(
    tipo: TipoNota,
    estado: AppState,
    usuario_id: Uuid,
    ruta: DocumentoEnEmpresa,
    cabeceras: &HeaderMap,
) -> Response {
    let operaciones = OperacionesNota::para(tipo);
    let ctx = ContextoSolicitud::para_documento(operaciones.emitir, ruta, usuario_id);
    let clave = match leer_clave_idempotencia(cabeceras) {
        Ok(valor) => valor,
        Err(error) => return responder_error_ctx(&ctx, error),
    };
    let resultado = notas::emitir(
        tipo,
        &estado.dependencias(),
        ruta.empresa_id,
        usuario_id,
        ruta.documento_id,
        clave,
    )
    .await;
    responder_nota(&ctx, StatusCode::ACCEPTED, resultado)
}
