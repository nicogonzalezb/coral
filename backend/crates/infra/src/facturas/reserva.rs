use super::*;

pub(super) async fn bloqueo_compartido(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
) -> Result<(), InfraError> {
    compartir_bloqueo_de_emision(tx, empresa_id)
        .await
        .map_err(log_db("bloqueo_emision", empresa_id, Some(factura_id)))
}

pub(super) async fn factura_de_clave(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    clave: &str,
) -> Result<Option<Uuid>, InfraError> {
    sqlx::query_scalar(
        "SELECT factura_id FROM facturas_intentos
         WHERE empresa_id = $1 AND clave_idempotencia = $2
         UNION
         SELECT id FROM facturas WHERE empresa_id = $1 AND clave_idempotencia = $2
         LIMIT 1",
    )
    .bind(empresa_id)
    .bind(clave)
    .fetch_optional(&mut **tx)
    .await
    .map_err(log_db("factura_de_clave", empresa_id, None))
}

pub(super) async fn leer_intento_vigente(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
) -> Result<Option<IntentoVigente>, InfraError> {
    let fila = sqlx::query(
        "SELECT COALESCE(i.metodo = 'patch', f.referencia_proveedor IS NOT NULL) AS es_reenvio,
            GREATEST(EXTRACT(EPOCH FROM now() - COALESCE(i.created_at, f.updated_at)), 0)::bigint AS segundos
         FROM facturas f
         LEFT JOIN facturas_intentos i ON i.empresa_id = f.empresa_id AND i.factura_id = f.id
            AND i.clave_idempotencia = f.clave_idempotencia
         WHERE f.id = $1 AND f.empresa_id = $2",
    )
    .bind(factura_id)
    .bind(empresa_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(log_db("intento_vigente", empresa_id, Some(factura_id)))?;
    fila.map(|fila| {
        let segundos: i64 = fila.try_get("segundos")?;
        Ok(IntentoVigente {
            es_reenvio: fila.try_get("es_reenvio")?,
            antiguedad: Duration::from_secs(u64::try_from(segundos).unwrap_or_default()),
        })
    })
    .transpose()
}

pub(super) async fn cerrar_tx_reserva(
    tx: sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    resultado: &ResultadoReserva,
) -> Result<(), InfraError> {
    match resultado {
        ResultadoReserva::Reservada(_) | ResultadoReserva::YaSolicitada(_) => {
            tx.commit().await.map_err(log_db(
                "reservar_emision_commit",
                empresa_id,
                Some(factura_id),
            ))
        }
        ResultadoReserva::NoEncontrada
        | ResultadoReserva::Conflicto
        | ResultadoReserva::ClaveEnOtraFactura
        | ResultadoReserva::Desactualizada => tx.rollback().await.map_err(log_db(
            "reservar_emision_rollback",
            empresa_id,
            Some(factura_id),
        )),
    }
}

pub(super) async fn reservar_emision_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    clave: &str,
    updated_at_esperado: DateTime<Utc>,
) -> Result<ResultadoReserva, InfraError> {
    bloqueo_compartido(tx, empresa_id, factura_id).await?;
    let actual = match bloquear_factura(tx, empresa_id, factura_id).await? {
        None => return Ok(ResultadoReserva::NoEncontrada),
        Some(f) => f,
    };
    match factura_de_clave(tx, empresa_id, clave).await? {
        Some(id) if id == factura_id => {
            return Ok(ResultadoReserva::YaSolicitada(Box::new(actual)))
        }
        Some(_) => return Ok(ResultadoReserva::ClaveEnOtraFactura),
        None => {}
    }
    if !actual.estado.admite_emision() {
        return Ok(ResultadoReserva::Conflicto);
    }
    intentar_reserva(tx, &actual, clave, updated_at_esperado).await
}

pub(super) async fn intentar_reserva(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    anterior: &FacturaRegistro,
    clave: &str,
    updated_at_esperado: DateTime<Utc>,
) -> Result<ResultadoReserva, InfraError> {
    let empresa_id = anterior.empresa_id;
    let factura_id = anterior.id;
    match actualizar_reserva(tx, empresa_id, factura_id, clave, updated_at_esperado).await {
        Ok(Some(registro)) => completar_reserva_emision(tx, anterior, clave, registro).await,
        Ok(None) => Ok(ResultadoReserva::Desactualizada),
        Err(err) if es_clave_repetida(&err) => Ok(ResultadoReserva::ClaveEnOtraFactura),
        Err(err) => Err(err),
    }
}

pub(super) fn es_clave_repetida(err: &InfraError) -> bool {
    matches!(
        err,
        InfraError::BaseDeDatos(sqlx::Error::Database(db)) if db.code().as_deref() == Some("23505")
    )
}

pub(super) async fn completar_reserva_emision(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    anterior: &FacturaRegistro,
    clave: &str,
    registro: FacturaRegistro,
) -> Result<ResultadoReserva, InfraError> {
    let metodo = if anterior.referencia_proveedor.is_some() {
        "patch"
    } else {
        "post"
    };
    match insertar_intento(tx, anterior, clave, metodo).await {
        Ok(()) => {}
        Err(err) if es_clave_repetida(&err) => return Ok(ResultadoReserva::ClaveEnOtraFactura),
        Err(err) => return Err(err),
    }
    let detalle = format!(
        "emision iniciada ({metodo}) desde {}",
        anterior.estado.as_str()
    );
    insertar_evento(
        tx,
        anterior.empresa_id,
        anterior.id,
        "emision_iniciada",
        &detalle,
    )
    .await?;
    Ok(ResultadoReserva::Reservada(Box::new(registro)))
}

pub(super) async fn insertar_intento(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    anterior: &FacturaRegistro,
    clave: &str,
    metodo: &'static str,
) -> Result<(), InfraError> {
    sqlx::query(
        "INSERT INTO facturas_intentos (empresa_id, factura_id, clave_idempotencia, metodo,
            estado_previo, payload, subtotal, descuento, impuesto, total, created_by)
         SELECT empresa_id, id, $3, $4, $5, payload, subtotal, descuento, impuesto, total,
            NULLIF(current_setting('app.usuario_id', true), '')::uuid
         FROM facturas WHERE id = $1 AND empresa_id = $2",
    )
    .bind(anterior.id)
    .bind(anterior.empresa_id)
    .bind(clave)
    .bind(metodo)
    .bind(anterior.estado.as_str())
    .execute(&mut **tx)
    .await
    .map_err(log_db(
        "insertar_intento",
        anterior.empresa_id,
        Some(anterior.id),
    ))?;
    Ok(())
}

pub(super) async fn actualizar_reserva(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    clave: &str,
    updated_at_esperado: DateTime<Utc>,
) -> Result<Option<FacturaRegistro>, InfraError> {
    let fila = sqlx::query(&format!(
        "UPDATE facturas f SET estado = 'submitting', clave_idempotencia = $3,
           codigo_resultado = NULL, mensaje_proveedor = NULL
         WHERE f.id = $1 AND f.empresa_id = $2
           AND f.estado IN ('draft', 'validation_error', 'rejected') AND f.updated_at = $4
         RETURNING {COLS_FACTURA}"
    ))
    .bind(factura_id)
    .bind(empresa_id)
    .bind(clave)
    .bind(updated_at_esperado)
    .fetch_optional(&mut **tx)
    .await
    .map_err(log_db("actualizar_reserva", empresa_id, Some(factura_id)))?;
    fila.as_ref().map(mapear_factura).transpose()
}
