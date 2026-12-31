use coral_domain::facturas::EstadoFactura;
use uuid::Uuid;

use crate::dependencias::Dependencias;
use crate::errores::ErrorApp;

pub async fn registrar_evento_pendiente(
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    actualizacion: &coral_infra::facturas::ActualizacionEmision,
) -> Result<(), ErrorApp> {
    let detalle = detalle_evento_pendiente(actualizacion);
    deps.facturas
        .registrar_evento(
            empresa_id,
            usuario_id,
            factura_id,
            &actualizacion.evento,
            &detalle,
        )
        .await
        .map_err(|_| ErrorApp::Interno)?;
    if actualizacion.estado == EstadoFactura::Authorized {
        tracing::error!(
            target: "coral_api::facturas::evento_pendiente",
            operacion = "autorizacion_no_aplicada",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            "el proveedor autorizo un envio que la factura ya no admite; revisar a mano"
        );
    }
    tracing::warn!(
        target: "coral_api::facturas::evento_pendiente",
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
    if let Some(cufe) = actualizacion.clave_documento_dian.as_deref() {
        partes.push(format!("cufe={cufe}"));
    }
    if let Some(numero) = actualizacion.numero.as_deref() {
        partes.push(format!("numero={numero}"));
    }
    partes.join("; ")
}

#[cfg(test)]
mod tests {
    use coral_domain::facturas::EstadoFactura;
    use coral_infra::facturas::ActualizacionEmision;

    use super::detalle_evento_pendiente;

    #[test]
    fn detalle_evento_pendiente_lee_clave_documento_dian_y_no_envio_uuid() {
        let actualizacion = ActualizacionEmision {
            numero: Some("FE-55".to_owned()),
            clave_documento_dian: Some("CUFE-EVENTO-1".to_owned()),
            envio_proveedor_uuid: Some("ENVIO-EVENTO-2".to_owned()),
            ..ActualizacionEmision::nueva(
                EstadoFactura::Authorized,
                "conciliacion_autorizada",
                "conciliacion autorizada",
            )
        };
        let detalle = detalle_evento_pendiente(&actualizacion);
        assert_eq!(
            detalle,
            "conciliacion autorizada; cufe=CUFE-EVENTO-1; numero=FE-55"
        );
        assert!(!detalle.contains("ENVIO-EVENTO-2"));
    }
}
