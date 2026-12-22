use super::*;

pub(super) fn log_listar(
    empresa_id: Uuid,
    factura_id: Uuid,
    resumen: Option<&ResumenNotasCreditoFactura>,
) {
    match resumen {
        Some(r) => tracing::info!(
            operacion = "listar_notas_credito_por_factura",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            cantidad = r.items.len(),
            "notas credito listadas"
        ),
        None => tracing::warn!(
            operacion = "listar_notas_credito_por_factura",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            "factura no encontrada al listar notas credito"
        ),
    }
}

pub(super) fn log_obtener(empresa_id: Uuid, nota_credito_id: Uuid, encontrada: bool) {
    tracing::info!(
        operacion = "obtener_nota_credito",
        empresa_id = %empresa_id,
        nota_credito_id = %nota_credito_id,
        encontrada = encontrada,
        "nota credito consultada"
    );
}

pub(super) fn log_db(
    operacion: &'static str,
    empresa_id: Uuid,
    nota_credito_id: Option<Uuid>,
) -> impl FnOnce(sqlx::Error) -> InfraError {
    move |err| {
        tracing::error!(
            operacion = operacion,
            empresa_id = %empresa_id,
            nota_credito_id = ?nota_credito_id,
            error = %err,
            "error de base de datos en notas credito"
        );
        InfraError::from(err)
    }
}

pub(super) fn log_crear(empresa_id: Uuid, factura_id: Uuid, resultado: &ResultadoCrearNotaCredito) {
    match resultado {
        ResultadoCrearNotaCredito::Creada(nota) => tracing::info!(
            operacion = "crear_borrador_nota_credito",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            nota_credito_id = %nota.id,
            "borrador de nota credito creado"
        ),
        ResultadoCrearNotaCredito::FacturaNoEncontrada => tracing::warn!(
            operacion = "crear_borrador_nota_credito",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            detalle = "factura no encontrada",
            "operacion de nota credito"
        ),
        ResultadoCrearNotaCredito::FacturaNoAutorizada => tracing::warn!(
            operacion = "crear_borrador_nota_credito",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            detalle = "factura no autorizada",
            "operacion de nota credito"
        ),
        ResultadoCrearNotaCredito::TotalNoPositivo => tracing::warn!(
            operacion = "crear_borrador_nota_credito",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            detalle = "total no positivo",
            "operacion de nota credito"
        ),
        ResultadoCrearNotaCredito::ExcedeSaldoDisponible { .. } => tracing::warn!(
            operacion = "crear_borrador_nota_credito",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            detalle = "excede saldo disponible",
            "operacion de nota credito"
        ),
    }
}

pub(super) fn log_edicion(
    operacion: &'static str,
    empresa_id: Uuid,
    nota_credito_id: Uuid,
    resultado: &ResultadoEdicionNotaCredito,
) {
    let (mensaje, ok) = match resultado {
        ResultadoEdicionNotaCredito::Actualizada(_) => {
            ("borrador de nota credito reemplazado", true)
        }
        ResultadoEdicionNotaCredito::NoEncontrada => {
            ("nota credito no encontrada al reemplazar", false)
        }
        ResultadoEdicionNotaCredito::NoEditable => ("nota credito no editable", false),
        ResultadoEdicionNotaCredito::ContenidoBloqueado => {
            ("contenido de nota credito bloqueado por liberacion", false)
        }
        ResultadoEdicionNotaCredito::FacturaNoAutorizada => (
            "factura padre no autorizada al reemplazar nota credito",
            false,
        ),
        ResultadoEdicionNotaCredito::TotalNoPositivo => {
            ("total de nota credito no positivo", false)
        }
        ResultadoEdicionNotaCredito::ExcedeSaldoDisponible { .. } => {
            ("nota credito excede saldo disponible", false)
        }
    };
    log_nota_op(operacion, empresa_id, nota_credito_id, mensaje, ok);
}

pub(super) fn log_reserva(
    operacion: &'static str,
    empresa_id: Uuid,
    nota_credito_id: Uuid,
    resultado: &ResultadoReservaNotaCredito,
) {
    let (mensaje, ok) = match resultado {
        ResultadoReservaNotaCredito::Reservada { .. } => {
            ("emision de nota credito reservada", true)
        }
        ResultadoReservaNotaCredito::YaSolicitada(_) => {
            ("emision de nota credito ya solicitada", true)
        }
        ResultadoReservaNotaCredito::NoEncontrada => {
            ("nota credito no encontrada al reservar", false)
        }
        ResultadoReservaNotaCredito::FacturaNoAutorizada => (
            "factura padre no autorizada al reservar nota credito",
            false,
        ),
        ResultadoReservaNotaCredito::ReferenciaFacturaIncompleta => (
            "referencia de factura incompleta al reservar nota credito",
            false,
        ),
        ResultadoReservaNotaCredito::Conflicto => {
            ("conflicto al reservar emision de nota credito", false)
        }
        ResultadoReservaNotaCredito::ClaveEnOtraNota => {
            ("clave idempotencia usada en otra nota credito", false)
        }
        ResultadoReservaNotaCredito::Desactualizada => {
            ("nota credito desactualizada al reservar", false)
        }
        ResultadoReservaNotaCredito::ExcedeSaldoDisponible { .. } => {
            ("nota credito excede saldo disponible al reservar", false)
        }
    };
    log_nota_op(operacion, empresa_id, nota_credito_id, mensaje, ok);
}

pub(super) fn log_actualizacion(
    operacion: &'static str,
    empresa_id: Uuid,
    nota_credito_id: Uuid,
    resultado: &ResultadoActualizacionNotaCredito,
) {
    let (mensaje, ok) = match resultado {
        ResultadoActualizacionNotaCredito::Actualizada(_) => {
            ("resultado de emision de nota credito registrado", true)
        }
        ResultadoActualizacionNotaCredito::NoEncontrada => {
            ("nota credito no encontrada al registrar resultado", false)
        }
        ResultadoActualizacionNotaCredito::EstadoNoAdmitido => (
            "estado de nota credito no admite registrar resultado",
            false,
        ),
    };
    log_nota_op(operacion, empresa_id, nota_credito_id, mensaje, ok);
}

pub(super) fn log_nota_op(
    operacion: &'static str,
    empresa_id: Uuid,
    nota_credito_id: Uuid,
    mensaje: &'static str,
    exito: bool,
) {
    if exito {
        tracing::info!(
            operacion = operacion,
            empresa_id = %empresa_id,
            nota_credito_id = %nota_credito_id,
            detalle = mensaje,
            "operacion de nota credito"
        );
    } else {
        tracing::warn!(
            operacion = operacion,
            empresa_id = %empresa_id,
            nota_credito_id = %nota_credito_id,
            detalle = mensaje,
            "operacion de nota credito"
        );
    }
}
