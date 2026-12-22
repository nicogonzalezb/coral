use super::*;

pub(super) async fn nota_de_clave(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    clave: &str,
) -> Result<Option<Uuid>, InfraError> {
    sqlx::query_scalar(
        "SELECT nota_debito_id FROM notas_debito_intentos
         WHERE empresa_id = $1 AND clave_idempotencia = $2
         UNION
         SELECT id FROM notas_debito WHERE empresa_id = $1 AND clave_idempotencia = $2
         LIMIT 1",
    )
    .bind(empresa_id)
    .bind(clave)
    .fetch_optional(&mut **tx)
    .await
    .map_err(log_db("nota_debito_de_clave", empresa_id, None))
}

pub(super) async fn leer_intento_vigente(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    nota_debito_id: Uuid,
) -> Result<Option<IntentoVigente>, InfraError> {
    let fila = sqlx::query(
        "SELECT COALESCE(i.metodo = 'patch', n.envio_proveedor_uuid IS NOT NULL) AS es_reenvio,
            GREATEST(EXTRACT(EPOCH FROM now() - COALESCE(i.created_at, n.updated_at)), 0)::bigint AS segundos
         FROM notas_debito n
         LEFT JOIN notas_debito_intentos i ON i.empresa_id = n.empresa_id AND i.nota_debito_id = n.id
            AND i.clave_idempotencia = n.clave_idempotencia
         WHERE n.id = $1 AND n.empresa_id = $2",
    )
    .bind(nota_debito_id)
    .bind(empresa_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(log_db(
        "intento_vigente_nota_debito",
        empresa_id,
        Some(nota_debito_id),
    ))?;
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
    nota_debito_id: Uuid,
    resultado: &ResultadoReservaNotaDebito,
) -> Result<(), InfraError> {
    match resultado {
        ResultadoReservaNotaDebito::Reservada { .. }
        | ResultadoReservaNotaDebito::YaSolicitada(_) => tx.commit().await.map_err(log_db(
            "reservar_emision_nota_debito_commit",
            empresa_id,
            Some(nota_debito_id),
        )),
        ResultadoReservaNotaDebito::NoEncontrada
        | ResultadoReservaNotaDebito::FacturaNoAutorizada
        | ResultadoReservaNotaDebito::ReferenciaFacturaIncompleta
        | ResultadoReservaNotaDebito::Conflicto
        | ResultadoReservaNotaDebito::ClaveEnOtraNota
        | ResultadoReservaNotaDebito::Desactualizada => tx.rollback().await.map_err(log_db(
            "reservar_emision_nota_debito_rollback",
            empresa_id,
            Some(nota_debito_id),
        )),
    }
}

pub(super) async fn reservar_emision_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    nota_debito_id: Uuid,
    clave: &str,
    updated_at_esperado: DateTime<Utc>,
) -> Result<ResultadoReservaNotaDebito, InfraError> {
    bloqueo_compartido(tx, empresa_id, nota_debito_id).await?;
    let Some(factura_id) = obtener_factura_id_de_nota(tx, empresa_id, nota_debito_id).await? else {
        return Ok(ResultadoReservaNotaDebito::NoEncontrada);
    };
    let Some(factura) = bloquear_factura_padre(tx, empresa_id, factura_id).await? else {
        return Ok(ResultadoReservaNotaDebito::NoEncontrada);
    };
    let Some(actual) = bloquear_nota_debito(tx, empresa_id, nota_debito_id).await? else {
        return Ok(ResultadoReservaNotaDebito::NoEncontrada);
    };
    match nota_de_clave(tx, empresa_id, clave).await? {
        Some(id) if id == nota_debito_id => {
            return Ok(ResultadoReservaNotaDebito::YaSolicitada(Box::new(actual)));
        }
        Some(_) => return Ok(ResultadoReservaNotaDebito::ClaveEnOtraNota),
        None => {}
    }
    if factura.estado != EstadoFactura::Authorized {
        return Ok(ResultadoReservaNotaDebito::FacturaNoAutorizada);
    }
    let Some(referencia_factura) = extraer_referencia_factura(&factura) else {
        return Ok(ResultadoReservaNotaDebito::ReferenciaFacturaIncompleta);
    };
    if !actual.estado.admite_emision() {
        return Ok(ResultadoReservaNotaDebito::Conflicto);
    }
    intentar_reserva(tx, &actual, clave, updated_at_esperado, referencia_factura).await
}

fn extraer_referencia_factura(
    factura: &FacturaPadreBloqueada,
) -> Option<ReferenciaFacturaAutorizada> {
    let referencia = ReferenciaFacturaAutorizada {
        numero: factura.numero.clone()?,
        fecha: factura.fecha_factura.clone(),
        cufe: factura.cufe.clone()?,
    };
    validar_referencia_factura(&referencia).ok()?;
    Some(referencia)
}

async fn intentar_reserva(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    anterior: &NotaDebitoRegistro,
    clave: &str,
    updated_at_esperado: DateTime<Utc>,
    referencia_factura: ReferenciaFacturaAutorizada,
) -> Result<ResultadoReservaNotaDebito, InfraError> {
    let empresa_id = anterior.empresa_id;
    let nota_debito_id = anterior.id;
    match actualizar_reserva(tx, empresa_id, nota_debito_id, clave, updated_at_esperado).await {
        Ok(Some(registro)) => {
            completar_reserva_emision(tx, anterior, clave, registro, referencia_factura).await
        }
        Ok(None) => Ok(ResultadoReservaNotaDebito::Desactualizada),
        Err(err) if es_clave_repetida(&err) => Ok(ResultadoReservaNotaDebito::ClaveEnOtraNota),
        Err(err) => Err(err),
    }
}

fn es_clave_repetida(err: &InfraError) -> bool {
    matches!(
        err,
        InfraError::BaseDeDatos(sqlx::Error::Database(db)) if db.code().as_deref() == Some("23505")
    )
}

async fn completar_reserva_emision(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    anterior: &NotaDebitoRegistro,
    clave: &str,
    registro: NotaDebitoRegistro,
    referencia_factura: ReferenciaFacturaAutorizada,
) -> Result<ResultadoReservaNotaDebito, InfraError> {
    let metodo = if anterior.envio_proveedor_uuid.is_some() {
        "patch"
    } else {
        "post"
    };
    match insertar_intento(tx, anterior, clave, metodo).await {
        Ok(()) => {}
        Err(err) if es_clave_repetida(&err) => {
            return Ok(ResultadoReservaNotaDebito::ClaveEnOtraNota);
        }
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
    Ok(ResultadoReservaNotaDebito::Reservada {
        nota: Box::new(registro),
        referencia_factura,
    })
}

async fn insertar_intento(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    anterior: &NotaDebitoRegistro,
    clave: &str,
    metodo: &'static str,
) -> Result<(), InfraError> {
    sqlx::query(
        "INSERT INTO notas_debito_intentos (empresa_id, nota_debito_id, clave_idempotencia, metodo,
            estado_previo, borrador, subtotal, descuento, impuesto, total, created_by)
         SELECT empresa_id, id, $3, $4, $5, borrador, subtotal, descuento, impuesto, total,
            NULLIF(current_setting('app.usuario_id', true), '')::uuid
         FROM notas_debito WHERE id = $1 AND empresa_id = $2",
    )
    .bind(anterior.id)
    .bind(anterior.empresa_id)
    .bind(clave)
    .bind(metodo)
    .bind(anterior.estado.as_str())
    .execute(&mut **tx)
    .await
    .map_err(log_db(
        "insertar_intento_nota_debito",
        anterior.empresa_id,
        Some(anterior.id),
    ))?;
    Ok(())
}

async fn actualizar_reserva(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    nota_debito_id: Uuid,
    clave: &str,
    updated_at_esperado: DateTime<Utc>,
) -> Result<Option<NotaDebitoRegistro>, InfraError> {
    let fila = sqlx::query(&format!(
        "UPDATE notas_debito n
         SET estado = 'submitting',
             clave_idempotencia = $3,
             intento_actual = intento_actual + 1,
             codigo_resultado = NULL,
             mensaje_proveedor = NULL
         WHERE n.id = $1 AND n.empresa_id = $2
           AND n.estado IN ('draft', 'validation_error', 'rejected')
           AND n.updated_at = $4
         RETURNING {COLS_NOTA_DEBITO}"
    ))
    .bind(nota_debito_id)
    .bind(empresa_id)
    .bind(clave)
    .bind(updated_at_esperado)
    .fetch_optional(&mut **tx)
    .await
    .map_err(log_db(
        "actualizar_reserva_nota_debito",
        empresa_id,
        Some(nota_debito_id),
    ))?;
    fila.as_ref().map(mapear_nota_debito).transpose()
}
