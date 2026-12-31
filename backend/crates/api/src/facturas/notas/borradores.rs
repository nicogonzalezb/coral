use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_app::notas;
use coral_domain::facturas::Borrador;
use coral_infra::facturas::notas::TipoNota;
use serde::Deserialize;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::{DocumentoEnEmpresa, RutaDiferida};

use super::super::cuerpo::JsonCuerpo;
use super::super::errores::ErrorApi;
use super::super::solicitud::{responder_resultado_ctx, ContextoSolicitud};
use super::operaciones::OperacionesNota;
use super::respuestas::{responder_nota, respuesta_lista_notas};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolicitudNota {
    pub correction_reason_id: String,
    #[serde(default)]
    pub observations: Option<String>,
    pub payload: Borrador,
}

impl From<SolicitudNota> for notas::SolicitudNota {
    fn from(solicitud: SolicitudNota) -> Self {
        Self {
            motivo_correccion_id: solicitud.correction_reason_id,
            observaciones: solicitud.observations,
            borrador: solicitud.payload,
        }
    }
}

pub async fn listar_notas_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    listar_notas(TipoNota::Credito, estado, usuario.usuario_id, ruta).await
}

pub async fn listar_notas_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    listar_notas(TipoNota::Debito, estado, usuario.usuario_id, ruta).await
}

pub async fn crear_nota_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudNota>,
) -> impl IntoResponse {
    crear_nota(
        TipoNota::Credito,
        estado,
        usuario.usuario_id,
        ruta,
        solicitud,
    )
    .await
}

pub async fn crear_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudNota>,
) -> impl IntoResponse {
    crear_nota(
        TipoNota::Debito,
        estado,
        usuario.usuario_id,
        ruta,
        solicitud,
    )
    .await
}

pub async fn obtener_nota_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    obtener_nota(TipoNota::Credito, estado, usuario.usuario_id, ruta).await
}

pub async fn obtener_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    obtener_nota(TipoNota::Debito, estado, usuario.usuario_id, ruta).await
}

pub async fn actualizar_nota_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudNota>,
) -> impl IntoResponse {
    actualizar_nota(
        TipoNota::Credito,
        estado,
        usuario.usuario_id,
        ruta,
        solicitud,
    )
    .await
}

pub async fn actualizar_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudNota>,
) -> impl IntoResponse {
    actualizar_nota(
        TipoNota::Debito,
        estado,
        usuario.usuario_id,
        ruta,
        solicitud,
    )
    .await
}

async fn listar_notas(
    tipo: TipoNota,
    estado: AppState,
    usuario_id: Uuid,
    ruta: DocumentoEnEmpresa,
) -> Response {
    let operaciones = OperacionesNota::para(tipo);
    let ctx = ContextoSolicitud::para_documento(operaciones.listar, ruta, usuario_id);
    let resultado = notas::listar(
        tipo,
        &estado.dependencias(),
        ruta.empresa_id,
        usuario_id,
        ruta.documento_id,
    )
    .await;
    responder_resultado_ctx(
        &ctx,
        resultado
            .map(|resumen| (StatusCode::OK, respuesta_lista_notas(tipo, &resumen)))
            .map_err(ErrorApi::from),
    )
}

async fn crear_nota(
    tipo: TipoNota,
    estado: AppState,
    usuario_id: Uuid,
    ruta: Result<DocumentoEnEmpresa, impl IntoResponse>,
    solicitud: SolicitudNota,
) -> Response {
    let ruta = match ruta {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let operaciones = OperacionesNota::para(tipo);
    let ctx = ContextoSolicitud::para_documento(operaciones.crear, ruta, usuario_id);
    let resultado = notas::crear(
        tipo,
        &estado.dependencias(),
        ruta.empresa_id,
        usuario_id,
        ruta.documento_id,
        solicitud.into(),
    )
    .await;
    responder_nota(&ctx, StatusCode::CREATED, resultado)
}

async fn obtener_nota(
    tipo: TipoNota,
    estado: AppState,
    usuario_id: Uuid,
    ruta: DocumentoEnEmpresa,
) -> Response {
    let operaciones = OperacionesNota::para(tipo);
    let ctx = ContextoSolicitud::para_documento(operaciones.obtener, ruta, usuario_id);
    let resultado = notas::obtener(
        tipo,
        &estado.dependencias(),
        ruta.empresa_id,
        usuario_id,
        ruta.documento_id,
    )
    .await;
    responder_nota(&ctx, StatusCode::OK, resultado)
}

async fn actualizar_nota(
    tipo: TipoNota,
    estado: AppState,
    usuario_id: Uuid,
    ruta: Result<DocumentoEnEmpresa, impl IntoResponse>,
    solicitud: SolicitudNota,
) -> Response {
    let ruta = match ruta {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let operaciones = OperacionesNota::para(tipo);
    let ctx = ContextoSolicitud::para_documento(operaciones.actualizar, ruta, usuario_id);
    let resultado = notas::actualizar(
        tipo,
        &estado.dependencias(),
        ruta.empresa_id,
        usuario_id,
        ruta.documento_id,
        solicitud.into(),
    )
    .await;
    responder_nota(&ctx, StatusCode::OK, resultado)
}
