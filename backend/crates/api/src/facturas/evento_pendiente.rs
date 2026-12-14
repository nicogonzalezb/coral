use coral_domain::facturas::EstadoFactura;
use uuid::Uuid;

use crate::app::AppState;

use super::errores::ErrorApi;

pub async fn registrar_evento_pendiente(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    actualizacion: &coral_infra::facturas::ActualizacionEmision,
) -> Result<(), ErrorApi> {
    let detalle = detalle_evento_pendiente(actualizacion);
    estado
        .facturas
        .registrar_evento(
            empresa_id,
            usuario_id,
            factura_id,
            &actualizacion.evento,
            &detalle,
        )
        .await
        .map_err(|_| ErrorApi::Interno)?;
    if actualizacion.estado == EstadoFactura::Authorized {
        tracing::error!(
            operacion = "autorizacion_no_aplicada",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            "el proveedor autorizo un envio que la factura ya no admite; revisar a mano"
        );
    }
    tracing::warn!(
        operacion = "resultado_emision_pendiente",
        empresa_id = %empresa_id,
        factura_id = %factura_id,
        evento = actualizacion.evento.as_str(),
        "resultado del proveedor no aplicado por estado"
    );
    Ok(())
}

fn detalle_evento_pendiente(actualizacion: &coral_infra::facturas::ActualizacionEmision) -> String {
    let mut partes = vec![actualizacion.detalle.clone()];
    if let Some(cufe) = actualizacion.cufe.as_deref() {
        partes.push(format!("cufe={cufe}"));
    }
    if let Some(numero) = actualizacion.numero.as_deref() {
        partes.push(format!("numero={numero}"));
    }
    partes.join("; ")
}
