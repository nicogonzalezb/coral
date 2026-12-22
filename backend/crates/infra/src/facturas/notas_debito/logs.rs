use super::*;

pub(super) fn log_listar(
    empresa_id: Uuid,
    factura_id: Uuid,
    resumen: Option<&ResumenNotasDebitoFactura>,
) {
    match resumen {
        Some(r) => tracing::info!(
            operacion = "listar_notas_debito_por_factura",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            cantidad = r.items.len(),
            "notas debito listadas"
        ),
        None => tracing::warn!(
            operacion = "listar_notas_debito_por_factura",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            "factura no encontrada al listar notas debito"
        ),
    }
}

pub(super) fn log_obtener(empresa_id: Uuid, nota_debito_id: Uuid, encontrada: bool) {
    tracing::info!(
        operacion = "obtener_nota_debito",
        empresa_id = %empresa_id,
        nota_debito_id = %nota_debito_id,
        encontrada = encontrada,
        "nota debito consultada"
    );
}

pub(super) fn log_db(
    operacion: &'static str,
    empresa_id: Uuid,
    nota_debito_id: Option<Uuid>,
) -> impl FnOnce(sqlx::Error) -> InfraError {
    move |err| {
        tracing::error!(
            operacion = operacion,
            empresa_id = %empresa_id,
            nota_debito_id = ?nota_debito_id,
            error = %err,
            "error de base de datos en notas debito"
        );
        InfraError::from(err)
    }
}

pub(super) fn log_crear(empresa_id: Uuid, factura_id: Uuid, resultado: &ResultadoCrearNotaDebito) {
    match resultado {
        ResultadoCrearNotaDebito::Creada(nota) => tracing::info!(
            operacion = "crear_borrador_nota_debito",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            nota_debito_id = %nota.id,
            "borrador de nota debito creado"
        ),
        ResultadoCrearNotaDebito::FacturaNoEncontrada => tracing::warn!(
            operacion = "crear_borrador_nota_debito",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            detalle = "factura no encontrada",
            "operacion de nota debito"
        ),
        ResultadoCrearNotaDebito::FacturaNoAutorizada => tracing::warn!(
            operacion = "crear_borrador_nota_debito",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            detalle = "factura no autorizada",
            "operacion de nota debito"
        ),
        ResultadoCrearNotaDebito::TotalNoPositivo => tracing::warn!(
            operacion = "crear_borrador_nota_debito",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            detalle = "total no positivo",
            "operacion de nota debito"
        ),
    }
}

pub(super) fn log_edicion(
    operacion: &'static str,
    empresa_id: Uuid,
    nota_debito_id: Uuid,
    resultado: &ResultadoEdicionNotaDebito,
) {
    let (mensaje, ok) = match resultado {
        ResultadoEdicionNotaDebito::Actualizada(_) => ("borrador de nota debito reemplazado", true),
        ResultadoEdicionNotaDebito::NoEncontrada => {
            ("nota debito no encontrada al reemplazar", false)
        }
        ResultadoEdicionNotaDebito::NoEditable => ("nota debito no editable", false),
        ResultadoEdicionNotaDebito::ContenidoBloqueado => {
            ("contenido de nota debito bloqueado por liberacion", false)
        }
        ResultadoEdicionNotaDebito::FacturaNoAutorizada => (
            "factura padre no autorizada al reemplazar nota debito",
            false,
        ),
        ResultadoEdicionNotaDebito::TotalNoPositivo => ("total de nota debito no positivo", false),
    };
    log_nota_op(operacion, empresa_id, nota_debito_id, mensaje, ok);
}

pub(super) fn log_reserva(
    operacion: &'static str,
    empresa_id: Uuid,
    nota_debito_id: Uuid,
    resultado: &ResultadoReservaNotaDebito,
) {
    let (mensaje, ok) = match resultado {
        ResultadoReservaNotaDebito::Reservada { .. } => ("emision de nota debito reservada", true),
        ResultadoReservaNotaDebito::YaSolicitada(_) => {
            ("emision de nota debito ya solicitada", true)
        }
        ResultadoReservaNotaDebito::NoEncontrada => {
            ("nota debito no encontrada al reservar", false)
        }
        ResultadoReservaNotaDebito::FacturaNoAutorizada => {
            ("factura padre no autorizada al reservar nota debito", false)
        }
        ResultadoReservaNotaDebito::ReferenciaFacturaIncompleta => (
            "referencia de factura incompleta al reservar nota debito",
            false,
        ),
        ResultadoReservaNotaDebito::Conflicto => {
            ("conflicto al reservar emision de nota debito", false)
        }
        ResultadoReservaNotaDebito::ClaveEnOtraNota => {
            ("clave idempotencia usada en otra nota debito", false)
        }
        ResultadoReservaNotaDebito::Desactualizada => {
            ("nota debito desactualizada al reservar", false)
        }
    };
    log_nota_op(operacion, empresa_id, nota_debito_id, mensaje, ok);
}

pub(super) fn log_actualizacion(
    operacion: &'static str,
    empresa_id: Uuid,
    nota_debito_id: Uuid,
    resultado: &ResultadoActualizacionNotaDebito,
) {
    let (mensaje, ok) = match resultado {
        ResultadoActualizacionNotaDebito::Actualizada(_) => {
            ("resultado de emision de nota debito registrado", true)
        }
        ResultadoActualizacionNotaDebito::NoEncontrada => {
            ("nota debito no encontrada al registrar resultado", false)
        }
        ResultadoActualizacionNotaDebito::EstadoNoAdmitido => {
            ("estado de nota debito no admite registrar resultado", false)
        }
    };
    log_nota_op(operacion, empresa_id, nota_debito_id, mensaje, ok);
}

pub(super) fn log_nota_op(
    operacion: &'static str,
    empresa_id: Uuid,
    nota_debito_id: Uuid,
    mensaje: &'static str,
    exito: bool,
) {
    if exito {
        tracing::info!(
            operacion = operacion,
            empresa_id = %empresa_id,
            nota_debito_id = %nota_debito_id,
            detalle = mensaje,
            "operacion de nota debito"
        );
    } else {
        tracing::warn!(
            operacion = operacion,
            empresa_id = %empresa_id,
            nota_debito_id = %nota_debito_id,
            detalle = mensaje,
            "operacion de nota debito"
        );
    }
}
