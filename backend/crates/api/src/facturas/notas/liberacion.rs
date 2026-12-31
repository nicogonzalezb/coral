use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_app::notas;
use coral_infra::facturas::notas::TipoNota;
use serde::Deserialize;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::{DocumentoEnEmpresa, RutaDiferida};

use super::super::cuerpo::JsonCuerpo;
use super::super::solicitud::ContextoSolicitud;
use super::operaciones::OperacionesNota;
use super::respuestas::responder_nota;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolicitudLiberacionNota {
    reason: String,
}

pub async fn liberar_nota_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudLiberacionNota>,
) -> impl IntoResponse {
    liberar_nota(
        TipoNota::Credito,
        estado,
        usuario.usuario_id,
        ruta,
        solicitud,
    )
    .await
}

pub async fn liberar_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudLiberacionNota>,
) -> impl IntoResponse {
    liberar_nota(
        TipoNota::Debito,
        estado,
        usuario.usuario_id,
        ruta,
        solicitud,
    )
    .await
}

async fn liberar_nota(
    tipo: TipoNota,
    estado: AppState,
    usuario_id: Uuid,
    ruta: Result<DocumentoEnEmpresa, impl IntoResponse>,
    solicitud: SolicitudLiberacionNota,
) -> Response {
    let ruta = match ruta {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let operaciones = OperacionesNota::para(tipo);
    let ctx = ContextoSolicitud::para_documento(operaciones.liberar, ruta, usuario_id);
    let resultado = notas::liberar(
        tipo,
        &estado.dependencias(),
        ruta.empresa_id,
        usuario_id,
        ruta.documento_id,
        &solicitud.reason,
    )
    .await;
    responder_nota(&ctx, StatusCode::OK, resultado)
}
