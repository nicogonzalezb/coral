use super::*;

pub(super) fn serializar_borrador(
    tipo: TipoNota,
    operacion: &'static str,
    empresa_id: Uuid,
    nota_id: Option<Uuid>,
    borrador: &Borrador,
) -> Result<Value, InfraError> {
    serde_json::to_value(borrador).map_err(|err| {
        tracing::error!(
            operacion = operacion,
            tipo_nota = tipo.sufijo_operacion(),
            empresa_id = %empresa_id,
            nota_id = ?nota_id,
            error = %err,
            "error al serializar borrador de nota"
        );
        InfraError::PayloadInvalido
    })
}

pub(super) fn mapear_nota(
    tipo: TipoNota,
    fila: &sqlx::postgres::PgRow,
) -> Result<NotaRegistro, InfraError> {
    let estado_db: String = fila.try_get("estado")?;
    let borrador = deserializar_borrador(tipo, fila.try_get("borrador")?)?;
    Ok(NotaRegistro {
        id: fila.try_get("id")?,
        empresa_id: fila.try_get("empresa_id")?,
        factura_id: fila.try_get("factura_id")?,
        estado: estado_db.parse()?,
        motivo_correccion_id: fila.try_get("motivo_correccion_id")?,
        observaciones: fila.try_get("observaciones")?,
        borrador,
        totales: mapear_totales_fila(fila)?,
        clave_idempotencia: fila.try_get("clave_idempotencia")?,
        contenido_bloqueado: fila.try_get("contenido_bloqueado")?,
        intento_actual: fila.try_get("intento_actual")?,
        referencia_proveedor: fila.try_get("referencia_proveedor")?,
        numero_proveedor: fila.try_get("numero_proveedor")?,
        envio_proveedor_uuid: fila.try_get("envio_proveedor_uuid")?,
        mensaje_proveedor: fila.try_get("mensaje_proveedor")?,
        codigo_resultado: fila.try_get("codigo_resultado")?,
        errores_validacion: mapear_errores_validacion(fila)?,
        tiene_pdf: fila.try_get("tiene_pdf")?,
        tiene_xml: fila.try_get("tiene_xml")?,
        emitida_en: fila.try_get("emitida_en")?,
        created_by: fila.try_get("created_by")?,
        created_at: fila.try_get("created_at")?,
        updated_at: fila.try_get("updated_at")?,
    })
}

pub(super) fn mapear_filas_notas(
    tipo: TipoNota,
    filas: Vec<sqlx::postgres::PgRow>,
) -> Result<Vec<NotaRegistro>, InfraError> {
    filas.iter().map(|fila| mapear_nota(tipo, fila)).collect()
}

fn mapear_errores_validacion(fila: &sqlx::postgres::PgRow) -> Result<Vec<String>, InfraError> {
    let detalle: Option<Value> = fila.try_get("detalle_validacion")?;
    Ok(detalle
        .and_then(|valor| serde_json::from_value(valor).ok())
        .unwrap_or_default())
}

fn deserializar_borrador(tipo: TipoNota, borrador_val: Value) -> Result<Borrador, InfraError> {
    serde_json::from_value(borrador_val).map_err(|_| {
        tracing::error!(
            operacion = "deserializar_borrador_nota",
            tipo_nota = tipo.sufijo_operacion(),
            "borrador de nota no deserializa a borrador"
        );
        InfraError::PayloadInvalido
    })
}

fn mapear_totales_fila(fila: &sqlx::postgres::PgRow) -> Result<Totales, InfraError> {
    Ok(Totales {
        subtotal: fila.try_get("subtotal")?,
        descuento: fila.try_get("descuento")?,
        impuesto: fila.try_get("impuesto")?,
        total: fila.try_get("total")?,
    })
}
