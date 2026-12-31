use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::RolEmpresa;
use serde::Deserialize;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::{DocumentoEnEmpresa, RutaDiferida};

use super::acceso::membresia_lectura;
use super::conciliacion::CasoPendiente;
use super::cuerpo::JsonCuerpo;
use super::errores::ErrorApi;
use super::maquina_estados::{liberar, validar_motivo_liberacion};
use super::solicitud::{responder_resultado_ctx, ContextoSolicitud};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolicitudLiberacion {
    reason: String,
}

pub async fn liberar_factura(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudLiberacion>,
) -> impl IntoResponse {
    let ruta = match ruta {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let ctx = ContextoSolicitud::para_documento("liberar_factura", ruta, usuario.usuario_id);
    responder_resultado_ctx(
        &ctx,
        liberar_interno(estado, usuario.usuario_id, ruta, solicitud).await,
    )
}

async fn liberar_interno(
    estado: AppState,
    usuario_id: Uuid,
    ruta: DocumentoEnEmpresa,
    solicitud: SolicitudLiberacion,
) -> Result<(StatusCode, Response), ErrorApi> {
    if membresia_lectura(&estado, usuario_id, ruta.empresa_id).await? != RolEmpresa::Admin {
        return Err(ErrorApi::Prohibido);
    }
    let motivo = validar_motivo_liberacion(&solicitud.reason)?;
    let caso =
        CasoPendiente::cargar(estado, ruta.empresa_id, usuario_id, ruta.documento_id).await?;
    liberar(&caso, &motivo).await
}
