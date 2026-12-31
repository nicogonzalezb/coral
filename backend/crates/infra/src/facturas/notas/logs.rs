use super::*;

pub(super) fn log_listar(
    tipo: TipoNota,
    empresa_id: Uuid,
    factura_id: Uuid,
    resumen: Option<&ResumenNotasFactura>,
) {
    match resumen {
        Some(r) => tracing::info!(
            operacion = "listar_notas_por_factura",
            tipo_nota = tipo.sufijo_operacion(),
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            cantidad = r.items.len(),
            "notas listadas"
        ),
        None => tracing::warn!(
            operacion = "listar_notas_por_factura",
            tipo_nota = tipo.sufijo_operacion(),
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            "factura no encontrada al listar notas"
        ),
    }
}

pub(super) fn log_obtener(tipo: TipoNota, empresa_id: Uuid, nota_id: Uuid, encontrada: bool) {
    tracing::info!(
        operacion = "obtener_nota",
        tipo_nota = tipo.sufijo_operacion(),
        empresa_id = %empresa_id,
        nota_id = %nota_id,
        encontrada = encontrada,
        "nota consultada"
    );
}

pub(super) fn log_db(
    tipo: TipoNota,
    operacion: &'static str,
    empresa_id: Uuid,
    nota_id: Option<Uuid>,
) -> impl FnOnce(sqlx::Error) -> InfraError {
    move |err| {
        tracing::error!(
            operacion = operacion,
            tipo_nota = tipo.sufijo_operacion(),
            empresa_id = %empresa_id,
            nota_id = ?nota_id,
            error = %err,
            "error de base de datos en notas"
        );
        InfraError::from(err)
    }
}

pub(super) fn log_crear(
    tipo: TipoNota,
    empresa_id: Uuid,
    factura_id: Uuid,
    resultado: &ResultadoCrearNota,
) {
    match resultado {
        ResultadoCrearNota::Creada(nota) => tracing::info!(
            operacion = "crear_borrador_nota",
            tipo_nota = tipo.sufijo_operacion(),
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            nota_id = %nota.id,
            "borrador de nota creado"
        ),
        ResultadoCrearNota::FacturaNoEncontrada => tracing::warn!(
            operacion = "crear_borrador_nota",
            tipo_nota = tipo.sufijo_operacion(),
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            detalle = "factura no encontrada",
            "operacion de nota"
        ),
        ResultadoCrearNota::FacturaNoAutorizada => tracing::warn!(
            operacion = "crear_borrador_nota",
            tipo_nota = tipo.sufijo_operacion(),
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            detalle = "factura no autorizada",
            "operacion de nota"
        ),
        ResultadoCrearNota::TotalNoPositivo => tracing::warn!(
            operacion = "crear_borrador_nota",
            tipo_nota = tipo.sufijo_operacion(),
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            detalle = "total no positivo",
            "operacion de nota"
        ),
        ResultadoCrearNota::ExcedeSaldoDisponible { .. } => tracing::warn!(
            operacion = "crear_borrador_nota",
            tipo_nota = tipo.sufijo_operacion(),
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            detalle = "excede saldo disponible",
            "operacion de nota"
        ),
    }
}

pub(super) fn log_edicion(
    tipo: TipoNota,
    operacion: &'static str,
    empresa_id: Uuid,
    nota_id: Uuid,
    resultado: &ResultadoEdicionNota,
) {
    let (mensaje, ok) = match resultado {
        ResultadoEdicionNota::Actualizada(_) => ("borrador de nota reemplazado", true),
        ResultadoEdicionNota::NoEncontrada => ("nota no encontrada al reemplazar", false),
        ResultadoEdicionNota::NoEditable => ("nota no editable", false),
        ResultadoEdicionNota::ContenidoBloqueado => {
            ("contenido de nota bloqueado por liberacion", false)
        }
        ResultadoEdicionNota::FacturaNoAutorizada => {
            ("factura padre no autorizada al reemplazar nota", false)
        }
        ResultadoEdicionNota::TotalNoPositivo => ("total de nota no positivo", false),
        ResultadoEdicionNota::ExcedeSaldoDisponible { .. } => {
            ("nota excede saldo disponible", false)
        }
    };
    log_nota_op(tipo, operacion, empresa_id, nota_id, mensaje, ok);
}

pub(super) fn log_reserva(
    tipo: TipoNota,
    operacion: &'static str,
    empresa_id: Uuid,
    nota_id: Uuid,
    resultado: &ResultadoReservaNota,
) {
    let (mensaje, ok) = match resultado {
        ResultadoReservaNota::Reservada { .. } => ("emision de nota reservada", true),
        ResultadoReservaNota::YaSolicitada(_) => ("emision de nota ya solicitada", true),
        ResultadoReservaNota::NoEncontrada => ("nota no encontrada al reservar", false),
        ResultadoReservaNota::FacturaNoAutorizada => {
            ("factura padre no autorizada al reservar nota", false)
        }
        ResultadoReservaNota::ReferenciaFacturaIncompleta => {
            ("referencia de factura incompleta al reservar nota", false)
        }
        ResultadoReservaNota::Conflicto => ("conflicto al reservar emision de nota", false),
        ResultadoReservaNota::ClaveEnOtraNota => ("clave idempotencia usada en otra nota", false),
        ResultadoReservaNota::Desactualizada => ("nota desactualizada al reservar", false),
        ResultadoReservaNota::ExcedeSaldoDisponible { .. } => {
            ("nota excede saldo disponible al reservar", false)
        }
    };
    log_nota_op(tipo, operacion, empresa_id, nota_id, mensaje, ok);
}

pub(super) fn log_actualizacion(
    tipo: TipoNota,
    operacion: &'static str,
    empresa_id: Uuid,
    nota_id: Uuid,
    resultado: &ResultadoActualizacionNota,
) {
    let (mensaje, ok) = match resultado {
        ResultadoActualizacionNota::Actualizada(_) => {
            ("resultado de emision de nota registrado", true)
        }
        ResultadoActualizacionNota::NoEncontrada => {
            ("nota no encontrada al registrar resultado", false)
        }
        ResultadoActualizacionNota::EstadoNoAdmitido => {
            ("estado de nota no admite registrar resultado", false)
        }
    };
    log_nota_op(tipo, operacion, empresa_id, nota_id, mensaje, ok);
}

pub(super) fn log_nota_op(
    tipo: TipoNota,
    operacion: &'static str,
    empresa_id: Uuid,
    nota_id: Uuid,
    mensaje: &'static str,
    exito: bool,
) {
    if exito {
        tracing::info!(
            operacion = operacion,
            tipo_nota = tipo.sufijo_operacion(),
            empresa_id = %empresa_id,
            nota_id = %nota_id,
            detalle = mensaje,
            "operacion de nota"
        );
    } else {
        tracing::warn!(
            operacion = operacion,
            tipo_nota = tipo.sufijo_operacion(),
            empresa_id = %empresa_id,
            nota_id = %nota_id,
            detalle = mensaje,
            "operacion de nota"
        );
    }
}
