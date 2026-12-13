use axum::body::Bytes;
use axum::extract::{FromRequest, Request};
use axum::http::StatusCode;
use coral_domain::facturas::ErrorCampo;
use serde::de::DeserializeOwned;
use serde_json::Value;
use serde_path_to_error::{deserialize, Path, Segment};

use super::errores::ErrorApi;

pub struct JsonCuerpo<T>(pub T);

impl<S, T> FromRequest<S> for JsonCuerpo<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ErrorApi;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let bytes = Bytes::from_request(req, state)
            .await
            .map_err(|_| ErrorApi::Validacion(vec![error_body("Cuerpo JSON inválido.")]))?;
        if bytes.is_empty() {
            return Err(ErrorApi::Validacion(vec![error_body(
                "Cuerpo JSON inválido.",
            )]));
        }
        let mut deserializador = serde_json::Deserializer::from_slice(&bytes);
        let valor = deserialize(&mut deserializador)
            .map_err(|err| mapear_error_deserializacion(err.path()))?;
        Ok(Self(valor))
    }
}

fn mapear_error_deserializacion(ruta: &Path) -> ErrorApi {
    let mut loc = vec![Value::String("body".to_owned())];
    loc.extend(ruta.iter().filter_map(segmento_loc));
    ErrorApi::Validacion(vec![ErrorCampo {
        loc,
        msg: "Valor inválido.".to_owned(),
    }])
}

fn segmento_loc(segmento: &Segment) -> Option<Value> {
    match segmento {
        Segment::Map { key } => Some(Value::String(key.clone())),
        Segment::Seq { index } => Some(Value::from(*index)),
        _ => None,
    }
}

fn error_body(msg: impl Into<String>) -> ErrorCampo {
    ErrorCampo {
        loc: vec![Value::String("body".to_owned())],
        msg: msg.into(),
    }
}

impl From<&ErrorApi> for StatusCode {
    fn from(valor: &ErrorApi) -> Self {
        match valor {
            ErrorApi::NoEncontrado => StatusCode::NOT_FOUND,
            ErrorApi::Prohibido => StatusCode::FORBIDDEN,
            ErrorApi::ConflictoEditable => StatusCode::CONFLICT,
            ErrorApi::Validacion(_) => StatusCode::UNPROCESSABLE_ENTITY,
            ErrorApi::Detalle(status, _) => *status,
            ErrorApi::Interno => StatusCode::INTERNAL_SERVER_ERROR,
            ErrorApi::Proveedor => StatusCode::BAD_GATEWAY,
        }
    }
}
