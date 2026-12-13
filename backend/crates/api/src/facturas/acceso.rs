use coral_domain::RolEmpresa;
use uuid::Uuid;

use crate::app::AppState;

use super::errores::ErrorApi;
use super::solicitud::ContextoSolicitud;

pub fn contexto_empresa(
    operacion: &'static str,
    company_id: &str,
    usuario_id: Uuid,
) -> Option<ContextoSolicitud> {
    let empresa_id = parsear_uuid_segmento(company_id).ok()?;
    Some(ContextoSolicitud {
        operacion,
        empresa_id,
        factura_id: None,
        usuario_id,
    })
}

pub fn contexto_factura(
    operacion: &'static str,
    company_id: &str,
    invoice_id: &str,
    usuario_id: Uuid,
) -> Option<ContextoSolicitud> {
    let empresa_id = parsear_uuid_segmento(company_id).ok()?;
    let factura_id = parsear_uuid_segmento(invoice_id).ok()?;
    Some(ContextoSolicitud {
        operacion,
        empresa_id,
        factura_id: Some(factura_id),
        usuario_id,
    })
}

pub fn parsear_uuid_segmento(valor: &str) -> Result<Uuid, ErrorApi> {
    Uuid::parse_str(valor).map_err(|_| ErrorApi::no_encontrado())
}

pub async fn membresia_lectura(
    estado: &AppState,
    usuario_id: Uuid,
    empresa_id: Uuid,
) -> Result<RolEmpresa, ErrorApi> {
    let rol = estado
        .membresias
        .rol_en_empresa(usuario_id, empresa_id)
        .await
        .map_err(|_| ErrorApi::Interno)?;
    rol.ok_or_else(ErrorApi::no_encontrado)
}

pub async fn membresia_escritura(
    estado: &AppState,
    usuario_id: Uuid,
    empresa_id: Uuid,
) -> Result<RolEmpresa, ErrorApi> {
    let rol = membresia_lectura(estado, usuario_id, empresa_id).await?;
    if rol.puede_escribir_facturas() {
        Ok(rol)
    } else {
        Err(ErrorApi::Prohibido)
    }
}
