use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::RolEmpresa;
use coral_infra::facturas::notas::TipoNota;
use serde::Deserialize;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::{DocumentoEnEmpresa, RutaDiferida};

use super::super::acceso::membresia_lectura;
use super::super::cuerpo::JsonCuerpo;
use super::super::errores::ErrorApi;
use super::super::maquina_estados::liberar;
pub(super) use super::super::maquina_estados::validar_motivo_liberacion as validar_motivo;
use super::super::solicitud::{responder_resultado_ctx, ContextoSolicitud};
use super::conciliacion::CasoPendienteNota;
use super::ConfigNota;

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
    let config = ConfigNota::para(tipo);
    let ctx = ContextoSolicitud::para_documento(config.operacion_liberar, ruta, usuario_id);
    responder_resultado_ctx(
        &ctx,
        liberar_interno(
            tipo,
            estado,
            usuario_id,
            ruta.empresa_id,
            ruta.documento_id,
            solicitud,
        )
        .await,
    )
}

async fn liberar_interno(
    tipo: TipoNota,
    estado: AppState,
    usuario_id: Uuid,
    empresa_id: Uuid,
    nota_id: Uuid,
    solicitud: SolicitudLiberacionNota,
) -> Result<(StatusCode, Response), ErrorApi> {
    if membresia_lectura(&estado, usuario_id, empresa_id).await? != RolEmpresa::Admin {
        return Err(ErrorApi::Prohibido);
    }
    let motivo = validar_motivo(&solicitud.reason)?;
    let caso = CasoPendienteNota::cargar(tipo, estado, empresa_id, usuario_id, nota_id).await?;
    liberar(&caso, &motivo).await
}
