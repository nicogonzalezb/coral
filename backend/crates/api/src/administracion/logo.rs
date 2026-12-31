use axum::body::Bytes;
use axum::extract::{FromRequest, Path, Request};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use chrono::{DateTime, Utc};
use coral_domain::logo::Logo;
use coral_infra::administracion::LogoGuardado;
use serde::Serialize;
use tokio::sync::Semaphore;
use tokio::task::spawn_blocking;

use super::errores::{CodigoError, ErrorAdmin};
use super::extractores::{identificador, Actor};
use super::Administracion;

static TURNO_DE_DECODIFICACION: Semaphore = Semaphore::const_new(1);

#[derive(Serialize)]
pub struct RespuestaLogo {
    mime_type: &'static str,
    size_bytes: usize,
    updated_at: DateTime<Utc>,
}

impl From<LogoGuardado> for RespuestaLogo {
    fn from(guardado: LogoGuardado) -> Self {
        Self {
            mime_type: guardado.tipo.como_mime(),
            size_bytes: guardado.tamano,
            updated_at: guardado.actualizado_en,
        }
    }
}

pub struct CuerpoLogo(Logo);

impl<S> FromRequest<S> for CuerpoLogo
where
    S: Send + Sync,
{
    type Rejection = ErrorAdmin;

    async fn from_request(solicitud: Request, estado: &S) -> Result<Self, Self::Rejection> {
        let bytes =
            Bytes::from_request(solicitud, estado)
                .await
                .map_err(|rechazo| match rechazo.status() {
                    StatusCode::PAYLOAD_TOO_LARGE => CodigoError::LogoTooLarge,
                    _ => CodigoError::ValidationFailed,
                })?;
        validar_logo(bytes.into()).await.map(Self)
    }
}

async fn validar_logo(contenido: Vec<u8>) -> Result<Logo, ErrorAdmin> {
    let turno = TURNO_DE_DECODIFICACION.acquire().await.map_err(|error| {
        tracing::error!(operacion = "validar_logo", %error, "turno de decodificacion no disponible");
        CodigoError::InternalError
    })?;
    let resultado = spawn_blocking(move || {
        let _turno = turno;
        Logo::validar(contenido)
    })
    .await
    .map_err(|error| {
        tracing::error!(operacion = "validar_logo", %error, "decodificacion del logo interrumpida");
        CodigoError::InternalError
    })?;
    Ok(resultado?)
}

pub async fn guardar_logo(
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
    CuerpoLogo(logo): CuerpoLogo,
) -> Result<Json<RespuestaLogo>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let guardado = admin
        .repositorio
        .guardar_logo(empresa_id, actor.usuario_id, &logo)
        .await?;
    Ok(Json(guardado.into()))
}

pub async fn obtener_logo(
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
) -> Result<Response, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let logo = admin
        .repositorio
        .obtener_logo(empresa_id, actor.usuario_id)
        .await?;
    let cabeceras = [
        (header::CONTENT_TYPE, logo.tipo().como_mime()),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::CACHE_CONTROL, "private, no-store"),
    ];
    Ok((cabeceras, logo.en_bytes()).into_response())
}

pub async fn eliminar_logo(
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
) -> Result<StatusCode, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    admin
        .repositorio
        .eliminar_logo(empresa_id, actor.usuario_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
