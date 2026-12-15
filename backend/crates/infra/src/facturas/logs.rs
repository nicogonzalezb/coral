use super::*;

pub(super) fn log_listar(empresa_id: Uuid, cantidad: usize) {
    tracing::info!(
        operacion = "listar",
        empresa_id = %empresa_id,
        cantidad = cantidad,
        "facturas listadas"
    );
}

pub(super) fn log_obtener(empresa_id: Uuid, factura_id: Uuid, encontrada: bool) {
    tracing::info!(
        operacion = "obtener",
        empresa_id = %empresa_id,
        factura_id = %factura_id,
        encontrada = encontrada,
        "factura consultada"
    );
}

pub(super) fn log_db(
    operacion: &'static str,
    empresa_id: Uuid,
    factura_id: Option<Uuid>,
) -> impl FnOnce(sqlx::Error) -> InfraError {
    move |err| {
        tracing::error!(
            operacion = operacion,
            empresa_id = %empresa_id,
            factura_id = ?factura_id,
            error = %err,
            "error de base de datos en facturas"
        );
        InfraError::from(err)
    }
}

pub(super) fn log_edicion(
    operacion: &'static str,
    empresa_id: Uuid,
    factura_id: Uuid,
    resultado: &ResultadoEdicion,
) {
    let mensaje = match resultado {
        ResultadoEdicion::Actualizada(_) => "borrador reemplazado",
        ResultadoEdicion::NoEncontrada => "factura no encontrada al reemplazar",
        ResultadoEdicion::NoEditable => "factura no editable",
        ResultadoEdicion::ContenidoBloqueado => "contenido bloqueado por liberacion",
    };
    log_factura_op(
        operacion,
        empresa_id,
        factura_id,
        mensaje,
        matches!(resultado, ResultadoEdicion::Actualizada(_)),
    );
}

pub(super) fn log_reserva(
    operacion: &'static str,
    empresa_id: Uuid,
    factura_id: Uuid,
    resultado: &ResultadoReserva,
) {
    let (mensaje, ok) = match resultado {
        ResultadoReserva::Reservada(_) => ("emision reservada", true),
        ResultadoReserva::YaSolicitada(_) => ("emision ya solicitada", true),
        ResultadoReserva::NoEncontrada => ("factura no encontrada al reservar", false),
        ResultadoReserva::Conflicto => ("conflicto al reservar emision", false),
        ResultadoReserva::ClaveEnOtraFactura => ("clave idempotencia en otra factura", false),
        ResultadoReserva::Desactualizada => ("factura desactualizada al reservar", false),
    };
    log_factura_op(operacion, empresa_id, factura_id, mensaje, ok);
}

pub(super) fn log_actualizacion(
    operacion: &'static str,
    empresa_id: Uuid,
    factura_id: Uuid,
    resultado: &ResultadoActualizacion,
) {
    let (mensaje, ok) = match resultado {
        ResultadoActualizacion::Actualizada(_) => ("resultado de emision registrado", true),
        ResultadoActualizacion::NoEncontrada => {
            ("factura no encontrada al registrar resultado", false)
        }
        ResultadoActualizacion::EstadoNoAdmitido => ("estado no admite registrar resultado", false),
    };
    log_factura_op(operacion, empresa_id, factura_id, mensaje, ok);
}

pub(super) fn log_factura_op(
    operacion: &'static str,
    empresa_id: Uuid,
    factura_id: Uuid,
    mensaje: &'static str,
    exito: bool,
) {
    if exito {
        tracing::info!(
            operacion = operacion,
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            detalle = mensaje,
            "operacion de factura"
        );
    } else {
        tracing::warn!(
            operacion = operacion,
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            detalle = mensaje,
            "operacion de factura"
        );
    }
}
