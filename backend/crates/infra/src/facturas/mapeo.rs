use super::*;

pub(super) fn mapear_factura(fila: &sqlx::postgres::PgRow) -> Result<FacturaRegistro, InfraError> {
    let estado_db: String = fila.try_get("estado")?;
    let payload = deserializar_payload(fila.try_get("payload")?)?;
    Ok(FacturaRegistro {
        id: fila.try_get("id")?,
        empresa_id: fila.try_get("empresa_id")?,
        estado: estado_db.parse()?,
        numero: fila.try_get("numero")?,
        payload,
        totales: mapear_totales_fila(fila)?,
        clave_idempotencia: fila.try_get("clave_idempotencia")?,
        referencia_proveedor: fila.try_get("referencia_proveedor")?,
        cufe: fila.try_get("cufe")?,
        mensaje_proveedor: fila.try_get("mensaje_proveedor")?,
        tiene_pdf: fila.try_get("tiene_pdf")?,
        tiene_xml: fila.try_get("tiene_xml")?,
        created_at: fila.try_get("created_at")?,
        updated_at: fila.try_get("updated_at")?,
        created_by: fila.try_get("created_by")?,
        contenido_bloqueado: fila.try_get("contenido_bloqueado")?,
        codigo_resultado: fila.try_get("codigo_resultado")?,
        errores_validacion: mapear_errores_validacion(fila)?,
    })
}

pub(super) fn mapear_errores_validacion(
    fila: &sqlx::postgres::PgRow,
) -> Result<Vec<String>, InfraError> {
    let detalle: Option<Value> = fila.try_get("detalle_validacion")?;
    Ok(detalle
        .and_then(|valor| serde_json::from_value(valor).ok())
        .unwrap_or_default())
}

pub(super) fn deserializar_payload(payload_val: Value) -> Result<Borrador, InfraError> {
    serde_json::from_value(payload_val).map_err(|_| {
        tracing::error!(
            operacion = "deserializar_payload",
            "payload de factura no deserializa a borrador"
        );
        InfraError::PayloadInvalido
    })
}

pub(super) fn mapear_totales_fila(fila: &sqlx::postgres::PgRow) -> Result<Totales, InfraError> {
    Ok(Totales {
        subtotal: fila.try_get("subtotal")?,
        descuento: fila.try_get("descuento")?,
        impuesto: fila.try_get("impuesto")?,
        total: fila.try_get("total")?,
    })
}

pub(super) fn mapear_filas_facturas(
    filas: Vec<sqlx::postgres::PgRow>,
) -> Result<Vec<FacturaRegistro>, InfraError> {
    filas.iter().map(mapear_factura).collect()
}
