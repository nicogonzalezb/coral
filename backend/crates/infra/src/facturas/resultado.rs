use super::*;

pub(super) fn estado_resultado_admite(estado: EstadoFactura, modo: ModoResultado) -> bool {
    match modo {
        ModoResultado::Aplicar => matches!(
            estado,
            EstadoFactura::Authorized
                | EstadoFactura::Rejected
                | EstadoFactura::Unknown
                | EstadoFactura::ValidationError
        ),
        ModoResultado::Liberar => estado == EstadoFactura::Draft,
        ModoResultado::RestaurarEstadoPrevio => true,
    }
}

pub(super) async fn registrar_resultado_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    actualizacion: &ActualizacionEmision,
) -> Result<ResultadoActualizacion, InfraError> {
    bloqueo_compartido(tx, empresa_id, factura_id).await?;
    let actual = match bloquear_factura(tx, empresa_id, factura_id).await? {
        None => return Ok(ResultadoActualizacion::NoEncontrada),
        Some(f) => f,
    };
    if !resultado_admisible(&actual, actualizacion)
        || !intento_vigente_o_mismo_contenido(tx, &actual, actualizacion).await?
    {
        tracing::warn!(
            operacion = "registrar_resultado_tx",
            empresa_id = %empresa_id,
            factura_id = %factura_id,
            estado_actual = actual.estado.as_str(),
            estado_solicitado = actualizacion.estado.as_str(),
            "resultado no admitido para el estado o el intento actual"
        );
        return Ok(ResultadoActualizacion::EstadoNoAdmitido);
    }
    let actualizacion = resolver_estado_previo(tx, &actual, actualizacion).await?;
    aplicar_resultado_emision(tx, empresa_id, factura_id, &actualizacion).await
}

pub(super) fn resultado_admisible(
    actual: &FacturaRegistro,
    actualizacion: &ActualizacionEmision,
) -> bool {
    let definitivo = matches!(
        actualizacion.estado,
        EstadoFactura::Authorized | EstadoFactura::Rejected
    );
    let estado_abierto =
        actual.estado.admite_conciliacion() || (actual.esta_liberada() && definitivo);
    estado_abierto && estado_resultado_admite(actualizacion.estado, actualizacion.modo)
}

pub(super) async fn intento_vigente_o_mismo_contenido(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actual: &FacturaRegistro,
    actualizacion: &ActualizacionEmision,
) -> Result<bool, InfraError> {
    let Some(clave) = actualizacion.clave_intento.as_deref() else {
        return Ok(true);
    };
    if actual.clave_idempotencia.as_deref() == Some(clave) {
        return Ok(true);
    }
    if actualizacion.estado != EstadoFactura::Authorized {
        return Ok(false);
    }
    sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM facturas f
            JOIN facturas_intentos i ON i.empresa_id = f.empresa_id AND i.factura_id = f.id
            WHERE f.id = $1 AND f.empresa_id = $2 AND i.clave_idempotencia = $3
              AND i.payload = f.payload AND i.total = f.total AND i.impuesto = f.impuesto)",
    )
    .bind(actual.id)
    .bind(actual.empresa_id)
    .bind(clave)
    .fetch_one(&mut **tx)
    .await
    .map_err(log_db(
        "comparar_contenido_de_intento",
        actual.empresa_id,
        Some(actual.id),
    ))
}

pub(super) async fn resolver_estado_previo(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actual: &FacturaRegistro,
    actualizacion: &ActualizacionEmision,
) -> Result<ActualizacionEmision, InfraError> {
    let mut resuelta = actualizacion.clone();
    if resuelta.modo != ModoResultado::RestaurarEstadoPrevio {
        return Ok(resuelta);
    }
    let previo: Option<String> = sqlx::query_scalar(
        "SELECT estado_previo FROM facturas_intentos
         WHERE empresa_id = $1 AND factura_id = $2 AND clave_idempotencia = $3",
    )
    .bind(actual.empresa_id)
    .bind(actual.id)
    .bind(actual.clave_idempotencia.as_deref())
    .fetch_optional(&mut **tx)
    .await
    .map_err(log_db(
        "leer_estado_previo",
        actual.empresa_id,
        Some(actual.id),
    ))?;
    resuelta.estado = match previo {
        Some(estado) => estado.parse()?,
        None => EstadoFactura::Draft,
    };
    Ok(resuelta)
}

pub(super) async fn aplicar_resultado_emision(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    actualizacion: &ActualizacionEmision,
) -> Result<ResultadoActualizacion, InfraError> {
    let Some(fila) =
        actualizar_factura_resultado(tx, empresa_id, factura_id, actualizacion).await?
    else {
        return Ok(ResultadoActualizacion::EstadoNoAdmitido);
    };
    let registro = mapear_factura(&fila)?;
    insertar_evento(
        tx,
        empresa_id,
        factura_id,
        &actualizacion.evento,
        &actualizacion.detalle,
    )
    .await?;
    Ok(ResultadoActualizacion::Actualizada(Box::new(registro)))
}

pub(super) async fn actualizar_factura_resultado(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    actualizacion: &ActualizacionEmision,
) -> Result<Option<sqlx::postgres::PgRow>, InfraError> {
    ejecutar_sql_actualizacion_resultado(tx, empresa_id, factura_id, actualizacion).await
}

#[derive(Debug, PartialEq, Eq)]
struct ParametrosIdentidadSql<'a> {
    columna_cufe_p5: Option<&'a str>,
    columna_referencia_proveedor_p6: Option<&'a str>,
}

fn mapear_parametros_identidad_sql(
    actualizacion: &ActualizacionEmision,
) -> ParametrosIdentidadSql<'_> {
    ParametrosIdentidadSql {
        columna_cufe_p5: actualizacion.clave_documento_dian.as_deref(),
        columna_referencia_proveedor_p6: actualizacion.envio_proveedor_uuid.as_deref(),
    }
}

pub(super) async fn ejecutar_sql_actualizacion_resultado(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    actualizacion: &ActualizacionEmision,
) -> Result<Option<sqlx::postgres::PgRow>, InfraError> {
    let identidad = mapear_parametros_identidad_sql(actualizacion);
    sqlx::query(&sql_actualizar_resultado_emision())
        .bind(factura_id)
        .bind(empresa_id)
        .bind(actualizacion.estado.as_str())
        .bind(actualizacion.numero.as_deref())
        .bind(identidad.columna_cufe_p5)
        .bind(identidad.columna_referencia_proveedor_p6)
        .bind(actualizacion.mensaje_proveedor.as_deref())
        .bind(actualizacion.tiene_pdf)
        .bind(actualizacion.tiene_xml)
        .bind(actualizacion.modo == ModoResultado::Liberar)
        .bind(actualizacion.codigo)
        .bind(errores_a_json(&actualizacion.errores_validacion))
        .bind(actualizacion.modo == ModoResultado::RestaurarEstadoPrevio)
        .fetch_optional(&mut **tx)
        .await
        .map_err(|err| {
            registrar_log_numero_duplicado(empresa_id, factura_id, &err);
            log_db("actualizar_factura_resultado", empresa_id, Some(factura_id))(err)
        })
}

pub(super) fn registrar_log_numero_duplicado(
    empresa_id: Uuid,
    factura_id: Uuid,
    err: &sqlx::Error,
) {
    if let sqlx::Error::Database(ref db) = err {
        if db.code().as_deref() == Some("23505")
            && db
                .constraint()
                .is_some_and(|c| c == "ux_facturas_empresa_numero")
        {
            tracing::error!(
                operacion = "numero_factura_duplicado",
                empresa_id = %empresa_id,
                factura_id = %factura_id,
                "numero de factura ya registrado en la empresa"
            );
        }
    }
}

pub(super) fn errores_a_json(errores: &[String]) -> Option<Value> {
    (!errores.is_empty()).then(|| Value::from(errores.to_vec()))
}

pub(super) fn sql_actualizar_resultado_emision() -> String {
    format!(
        "UPDATE facturas f SET estado = $3, numero = COALESCE($4, f.numero), cufe = COALESCE($5, f.cufe),
         referencia_proveedor = CASE WHEN $10 THEN NULL ELSE COALESCE($6, f.referencia_proveedor) END,
         mensaje_proveedor = $7, tiene_pdf = COALESCE($8, f.tiene_pdf), tiene_xml = COALESCE($9, f.tiene_xml),
         codigo_resultado = $11,
         detalle_validacion = CASE WHEN $13 THEN f.detalle_validacion ELSE $12 END,
         contenido_bloqueado = f.contenido_bloqueado AND $3 NOT IN ('validation_error', 'rejected', 'authorized')
         WHERE f.id = $1 AND f.empresa_id = $2 AND f.estado <> 'authorized' RETURNING {COLS_FACTURA}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapea_clave_documento_dian_a_cufe_y_envio_proveedor_a_referencia_proveedor_en_fev() {
        let mut actualizacion = ActualizacionEmision::nueva(
            EstadoFactura::Authorized,
            "emision_autorizada",
            "autorizada",
        );
        actualizacion.clave_documento_dian = Some("CUFE-FEV-123".to_owned());
        actualizacion.envio_proveedor_uuid = Some("UUID-ENVIO-456".to_owned());

        let parametros = mapear_parametros_identidad_sql(&actualizacion);
        assert_eq!(parametros.columna_cufe_p5, Some("CUFE-FEV-123"));
        assert_eq!(
            parametros.columna_referencia_proveedor_p6,
            Some("UUID-ENVIO-456")
        );

        let sql = sql_actualizar_resultado_emision();
        assert!(sql.contains("cufe = COALESCE($5, f.cufe)"));
        assert!(sql.contains(
            "referencia_proveedor = CASE WHEN $10 THEN NULL ELSE COALESCE($6, f.referencia_proveedor) END"
        ));
    }
}
