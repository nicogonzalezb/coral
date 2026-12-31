use axum::http::StatusCode;
use axum::response::Response;
use uuid::Uuid;

use crate::extractores::DocumentoEnEmpresa;

use super::consulta::{responder_error, responder_ok};
use super::errores::ErrorApi;

pub struct ContextoSolicitud {
    pub operacion: &'static str,
    pub empresa_id: Uuid,
    pub factura_id: Option<Uuid>,
    pub usuario_id: Uuid,
}

impl ContextoSolicitud {
    pub fn para_empresa(operacion: &'static str, empresa_id: Uuid, usuario_id: Uuid) -> Self {
        Self {
            operacion,
            empresa_id,
            factura_id: None,
            usuario_id,
        }
    }

    pub fn para_documento(
        operacion: &'static str,
        ruta: DocumentoEnEmpresa,
        usuario_id: Uuid,
    ) -> Self {
        Self {
            operacion,
            empresa_id: ruta.empresa_id,
            factura_id: Some(ruta.documento_id),
            usuario_id,
        }
    }
}

pub fn responder_ctx(ctx: &ContextoSolicitud, status: StatusCode, respuesta: Response) -> Response {
    responder_ok(
        ctx.operacion,
        ctx.empresa_id,
        ctx.factura_id,
        ctx.usuario_id,
        status,
        respuesta,
    )
}

pub fn responder_error_ctx(ctx: &ContextoSolicitud, error: ErrorApi) -> Response {
    responder_error(
        ctx.operacion,
        ctx.empresa_id,
        ctx.factura_id,
        ctx.usuario_id,
        error,
    )
}

pub fn responder_resultado_ctx(
    ctx: &ContextoSolicitud,
    resultado: Result<(StatusCode, Response), ErrorApi>,
) -> Response {
    match resultado {
        Ok((status, respuesta)) => responder_ctx(ctx, status, respuesta),
        Err(error) => responder_error_ctx(ctx, error),
    }
}
