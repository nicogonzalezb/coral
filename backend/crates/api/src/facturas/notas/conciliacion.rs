use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_app::notas;
use coral_infra::facturas::notas::TipoNota;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::DocumentoEnEmpresa;

use super::super::solicitud::ContextoSolicitud;
use super::operaciones::OperacionesNota;
use super::respuestas::responder_nota;

pub async fn conciliar_nota_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    conciliar_nota(TipoNota::Credito, estado, usuario.usuario_id, ruta).await
}

pub async fn conciliar_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    conciliar_nota(TipoNota::Debito, estado, usuario.usuario_id, ruta).await
}

async fn conciliar_nota(
    tipo: TipoNota,
    estado: AppState,
    usuario_id: Uuid,
    ruta: DocumentoEnEmpresa,
) -> Response {
    let operaciones = OperacionesNota::para(tipo);
    let ctx = ContextoSolicitud::para_documento(operaciones.conciliar, ruta, usuario_id);
    let resultado = notas::conciliar(
        tipo,
        &estado.dependencias(),
        ruta.empresa_id,
        usuario_id,
        ruta.documento_id,
    )
    .await;
    responder_nota(&ctx, StatusCode::OK, resultado)
}
