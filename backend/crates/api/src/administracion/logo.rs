use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{FromRequest, Path, Request};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use chrono::{DateTime, Utc};
use coral_domain::logo::Logo;
use coral_infra::administracion::LogoGuardado;
use serde::Serialize;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::task::spawn_blocking;
use tokio::time::timeout;

use super::errores::{CodigoError, ErrorAdmin};
use super::extractores::{identificador, Actor};
use super::Administracion;

const LIMITE_DE_LECTURA: Duration = Duration::from_secs(30);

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

#[derive(Clone)]
pub struct DecodificadorLogo {
    turno: Arc<Semaphore>,
    limite_de_lectura: Duration,
}

impl Default for DecodificadorLogo {
    fn default() -> Self {
        Self::con_limite_de_lectura(LIMITE_DE_LECTURA)
    }
}

impl DecodificadorLogo {
    pub fn con_limite_de_lectura(limite_de_lectura: Duration) -> Self {
        Self {
            turno: Arc::new(Semaphore::new(1)),
            limite_de_lectura,
        }
    }

    pub fn reservar(&self) -> Option<OwnedSemaphorePermit> {
        self.turno.clone().try_acquire_owned().ok()
    }
}

async fn leer_contenido(solicitud: Request, limite: Duration) -> Result<Vec<u8>, ErrorAdmin> {
    let bytes = timeout(limite, Bytes::from_request(solicitud, &()))
        .await
        .map_err(|_| CodigoError::LogoUploadTimeout)?
        .map_err(|rechazo| match rechazo.status() {
            StatusCode::PAYLOAD_TOO_LARGE => CodigoError::LogoTooLarge,
            _ => CodigoError::ValidationFailed,
        })?;
    Ok(bytes.into())
}

async fn validar_logo(contenido: Vec<u8>, turno: OwnedSemaphorePermit) -> Result<Logo, ErrorAdmin> {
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
    solicitud: Request,
) -> Result<Json<RespuestaLogo>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    admin
        .repositorio
        .exigir_administrador(empresa_id, actor.usuario_id)
        .await?;
    let decodificador = &admin.decodificador_logo;
    let turno = decodificador.reservar().ok_or(CodigoError::LogoBusy)?;
    let contenido = leer_contenido(solicitud, decodificador.limite_de_lectura).await?;
    let logo = validar_logo(contenido, turno).await?;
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
