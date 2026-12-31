use super::*;

fn estado_resultado_admite(estado: EstadoFactura, modo: ModoResultado) -> bool {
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
    tipo: TipoNota,
    empresa_id: Uuid,
    nota_id: Uuid,
    actualizacion: &ActualizacionEmision,
) -> Result<ResultadoActualizacionNota, InfraError> {
    bloqueo_compartido(tx, tipo, empresa_id, nota_id).await?;
    let politica = tipo.politica_saldo();
    let factura_bloqueada = if politica.requiere_control_saldo()
        && (actualizacion.estado == EstadoFactura::Authorized
            || actualizacion.modo == ModoResultado::RestaurarEstadoPrevio)
    {
        let Some(factura_id) = obtener_factura_id_de_nota(tx, tipo, empresa_id, nota_id).await?
        else {
            return Ok(ResultadoActualizacionNota::NoEncontrada);
        };
        let Some(factura) = bloquear_factura_padre(tx, tipo, empresa_id, factura_id).await? else {
            return Ok(ResultadoActualizacionNota::NoEncontrada);
        };
        Some(factura)
    } else {
        None
    };
    let Some(actual) = bloquear_nota(tx, tipo, empresa_id, nota_id).await? else {
        return Ok(ResultadoActualizacionNota::NoEncontrada);
    };
    if !resultado_admisible(&actual, actualizacion)
        || !intento_vigente_o_mismo_contenido(tx, tipo, &actual, actualizacion).await?
    {
        tracing::warn!(
            operacion = "registrar_resultado_nota_tx",
            tipo_nota = tipo.sufijo_operacion(),
            empresa_id = %empresa_id,
            nota_id = %nota_id,
            estado_actual = actual.estado.as_str(),
            estado_solicitado = actualizacion.estado.as_str(),
            "resultado no admitido para el estado o el intento actual de nota"
        );
        return Ok(ResultadoActualizacionNota::EstadoNoAdmitido);
    }
    let actualizacion = resolver_estado_previo(tx, tipo, &actual, actualizacion).await?;
    if politica.requiere_control_saldo() && actualizacion.estado == EstadoFactura::Authorized {
        let factura = match factura_bloqueada {
            Some(factura) => factura,
            None => {
                let Some(factura) =
                    bloquear_factura_padre(tx, tipo, empresa_id, actual.factura_id).await?
                else {
                    return Ok(ResultadoActualizacionNota::NoEncontrada);
                };
                factura
            }
        };
        validar_saldo_antes_de_autorizar(tx, tipo, &actual, &factura).await?;
    }
    aplicar_resultado_emision(tx, tipo, empresa_id, nota_id, &actualizacion).await
}

async fn validar_saldo_antes_de_autorizar(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    actual: &NotaRegistro,
    factura: &FacturaPadreBloqueada,
) -> Result<(), InfraError> {
    let total_acreditado_otras = consultar_total_acreditado(
        tx,
        tipo,
        actual.empresa_id,
        actual.factura_id,
        Some(actual.id),
    )
    .await?;
    if !tipo.politica_saldo().permite_autorizar(
        actual.totales.total,
        factura.total,
        total_acreditado_otras,
    ) {
        tracing::error!(
            operacion = "autorizar_nota_excede_saldo",
            tipo_nota = tipo.sufijo_operacion(),
            empresa_id = %actual.empresa_id,
            factura_id = %actual.factura_id,
            nota_id = %actual.id,
            total_factura = %factura.total,
            total_acreditado_otras = %total_acreditado_otras,
            total_nota = %actual.totales.total,
            "la autorizacion de la nota excederia el total de la factura"
        );
        return Err(InfraError::SaldoNotaCreditoExcedido);
    }
    Ok(())
}

fn resultado_admisible(actual: &NotaRegistro, actualizacion: &ActualizacionEmision) -> bool {
    let definitivo = matches!(
        actualizacion.estado,
        EstadoFactura::Authorized | EstadoFactura::Rejected
    );
    let estado_abierto =
        actual.estado.admite_conciliacion() || (actual.esta_liberada() && definitivo);
    estado_abierto && estado_resultado_admite(actualizacion.estado, actualizacion.modo)
}

async fn intento_vigente_o_mismo_contenido(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    actual: &NotaRegistro,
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
    let sql = format!(
        "SELECT EXISTS (
            SELECT 1 FROM {} n
            JOIN {} i ON i.empresa_id = n.empresa_id AND i.{} = n.id
            WHERE n.id = $1 AND n.empresa_id = $2 AND i.clave_idempotencia = $3
              AND i.borrador = n.borrador AND i.total = n.total AND i.impuesto = n.impuesto)",
        tipo.tabla_notas(),
        tipo.tabla_intentos(),
        tipo.columna_nota_id()
    );
    sqlx::query_scalar(&sql)
        .bind(actual.id)
        .bind(actual.empresa_id)
        .bind(clave)
        .fetch_one(&mut **tx)
        .await
        .map_err(log_db(
            tipo,
            "comparar_contenido_de_intento_nota",
            actual.empresa_id,
            Some(actual.id),
        ))
}

async fn resolver_estado_previo(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    actual: &NotaRegistro,
    actualizacion: &ActualizacionEmision,
) -> Result<ActualizacionEmision, InfraError> {
    let mut resuelta = actualizacion.clone();
    if resuelta.modo != ModoResultado::RestaurarEstadoPrevio {
        return Ok(resuelta);
    }
    let sql = format!(
        "SELECT estado_previo FROM {}
         WHERE empresa_id = $1 AND {} = $2 AND clave_idempotencia = $3",
        tipo.tabla_intentos(),
        tipo.columna_nota_id()
    );
    let previo: Option<String> = sqlx::query_scalar(&sql)
        .bind(actual.empresa_id)
        .bind(actual.id)
        .bind(actual.clave_idempotencia.as_deref())
        .fetch_optional(&mut **tx)
        .await
        .map_err(log_db(
            tipo,
            "leer_estado_previo_nota",
            actual.empresa_id,
            Some(actual.id),
        ))?;
    resuelta.estado = match previo {
        Some(estado) => estado.parse()?,
        None => EstadoFactura::Draft,
    };
    Ok(resuelta)
}

async fn aplicar_resultado_emision(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    empresa_id: Uuid,
    nota_id: Uuid,
    actualizacion: &ActualizacionEmision,
) -> Result<ResultadoActualizacionNota, InfraError> {
    let Some(fila) =
        ejecutar_sql_actualizacion_resultado(tx, tipo, empresa_id, nota_id, actualizacion).await?
    else {
        return Ok(ResultadoActualizacionNota::EstadoNoAdmitido);
    };
    let registro = mapear_nota(tipo, &fila)?;
    insertar_evento(
        tx,
        tipo,
        empresa_id,
        nota_id,
        &actualizacion.evento,
        &actualizacion.detalle,
    )
    .await?;
    Ok(ResultadoActualizacionNota::Actualizada(Box::new(registro)))
}

#[derive(Debug, PartialEq, Eq)]
struct ParametrosIdentidadSql<'a> {
    columna_referencia_proveedor_p5: Option<&'a str>,
    columna_envio_proveedor_uuid_p6: Option<&'a str>,
}

fn mapear_parametros_identidad_sql(
    actualizacion: &ActualizacionEmision,
) -> ParametrosIdentidadSql<'_> {
    ParametrosIdentidadSql {
        columna_referencia_proveedor_p5: actualizacion.clave_documento_dian.as_deref(),
        columna_envio_proveedor_uuid_p6: actualizacion.envio_proveedor_uuid.as_deref(),
    }
}

async fn ejecutar_sql_actualizacion_resultado(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    empresa_id: Uuid,
    nota_id: Uuid,
    actualizacion: &ActualizacionEmision,
) -> Result<Option<sqlx::postgres::PgRow>, InfraError> {
    let identidad = mapear_parametros_identidad_sql(actualizacion);
    sqlx::query(&sql_actualizar_resultado_emision(tipo))
        .bind(nota_id)
        .bind(empresa_id)
        .bind(actualizacion.estado.as_str())
        .bind(actualizacion.numero.as_deref())
        .bind(identidad.columna_referencia_proveedor_p5)
        .bind(identidad.columna_envio_proveedor_uuid_p6)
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
            registrar_log_numero_duplicado(tipo, empresa_id, nota_id, &err);
            log_db(tipo, "actualizar_nota_resultado", empresa_id, Some(nota_id))(err)
        })
}

fn registrar_log_numero_duplicado(
    tipo: TipoNota,
    empresa_id: Uuid,
    nota_id: Uuid,
    err: &sqlx::Error,
) {
    if let sqlx::Error::Database(ref db) = err {
        if db.code().as_deref() == Some("23505")
            && db
                .constraint()
                .is_some_and(|c| c == tipo.constraint_numero_duplicado())
        {
            tracing::error!(
                operacion = "numero_nota_duplicado",
                tipo_nota = tipo.sufijo_operacion(),
                empresa_id = %empresa_id,
                nota_id = %nota_id,
                "numero de nota ya registrado en la empresa"
            );
        }
    }
}

fn errores_a_json(errores: &[String]) -> Option<Value> {
    (!errores.is_empty()).then(|| Value::from(errores.to_vec()))
}

fn sql_actualizar_resultado_emision(tipo: TipoNota) -> String {
    format!(
        "UPDATE {} n
         SET estado = $3,
             numero_proveedor = COALESCE($4, n.numero_proveedor),
             referencia_proveedor = COALESCE($5, n.referencia_proveedor),
             envio_proveedor_uuid = CASE WHEN $10 THEN NULL ELSE COALESCE($6, n.envio_proveedor_uuid) END,
             mensaje_proveedor = $7,
             tiene_pdf = COALESCE($8, n.tiene_pdf),
             tiene_xml = COALESCE($9, n.tiene_xml),
             codigo_resultado = $11,
             detalle_validacion = CASE WHEN $13 THEN n.detalle_validacion ELSE $12 END,
             contenido_bloqueado = n.contenido_bloqueado AND $3 NOT IN ('validation_error', 'rejected', 'authorized'),
             emitida_en = CASE WHEN $3 = 'authorized' THEN COALESCE(n.emitida_en, now()) ELSE n.emitida_en END
         WHERE n.id = $1 AND n.empresa_id = $2 AND n.estado <> 'authorized'
         RETURNING {COLS_NOTA}",
        tipo.tabla_notas()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapea_clave_documento_dian_a_referencia_proveedor_y_envio_proveedor_a_envio_uuid_en_nc_y_nd()
    {
        for (tipo, cude, envio_uuid, tabla_esperada) in [
            (
                TipoNota::Credito,
                "CUDE-NC-123",
                "UUID-ENVIO-NC-456",
                "UPDATE notas_credito n",
            ),
            (
                TipoNota::Debito,
                "CUDE-ND-123",
                "UUID-ENVIO-ND-456",
                "UPDATE notas_debito n",
            ),
        ] {
            let mut actualizacion = ActualizacionEmision::nueva(
                EstadoFactura::Authorized,
                "emision_autorizada",
                "autorizada",
            );
            actualizacion.clave_documento_dian = Some(cude.to_owned());
            actualizacion.envio_proveedor_uuid = Some(envio_uuid.to_owned());

            let parametros = mapear_parametros_identidad_sql(&actualizacion);
            assert_eq!(parametros.columna_referencia_proveedor_p5, Some(cude));
            assert_eq!(parametros.columna_envio_proveedor_uuid_p6, Some(envio_uuid));

            let sql = sql_actualizar_resultado_emision(tipo);
            assert!(sql.contains(tabla_esperada));
            assert!(sql.contains("referencia_proveedor = COALESCE($5, n.referencia_proveedor)"));
            assert!(sql.contains(
                "envio_proveedor_uuid = CASE WHEN $10 THEN NULL ELSE COALESCE($6, n.envio_proveedor_uuid) END"
            ));
            assert!(
                sql.contains("WHERE n.id = $1 AND n.empresa_id = $2 AND n.estado <> 'authorized'")
            );
        }
    }
}
