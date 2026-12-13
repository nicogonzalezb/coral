use axum::body::Bytes;
use axum::extract::{FromRequest, FromRequestParts, Request};
use axum::http::request::Parts;
use coral_domain::UsuarioAutenticado;
use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::{ExtractorUsuario, RechazoAuth};
use crate::facturas::cuerpo::deserializar_cuerpo;

use super::errores::{CodigoError, ErrorAdmin};

pub struct Actor(pub UsuarioAutenticado);

impl FromRequestParts<AppState> for Actor {
    type Rejection = ErrorAdmin;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        match ExtractorUsuario::from_request_parts(parts, state).await {
            Ok(ExtractorUsuario(usuario)) => {
                tracing::info!(
                    operacion = "administracion",
                    actor_id = %usuario.usuario_id,
                    method = %parts.method,
                    path = %parts.uri.path(),
                    "solicitud de administracion"
                );
                Ok(Self(usuario))
            }
            Err(RechazoAuth::NoAutorizado) => Err(CodigoError::Unauthenticated.into()),
            Err(RechazoAuth::ServicioNoDisponible) => Err(CodigoError::AuthUnavailable.into()),
        }
    }
}

pub struct Cuerpo<T>(pub T);

impl<S, T> FromRequest<S> for Cuerpo<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ErrorAdmin;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let bytes = Bytes::from_request(req, state)
            .await
            .map_err(|_| ErrorAdmin::from(CodigoError::ValidationFailed))?;
        Ok(Self(deserializar_cuerpo(&bytes)?))
    }
}

pub fn identificador(segmento: &str) -> Result<Uuid, ErrorAdmin> {
    Uuid::parse_str(segmento).map_err(|_| CodigoError::NotFound.into())
}
