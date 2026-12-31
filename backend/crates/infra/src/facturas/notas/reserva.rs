use super::*;

pub(super) async fn nota_de_clave(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    empresa_id: Uuid,
    clave: &str,
) -> Result<Option<Uuid>, InfraError> {
    let sql = format!(
        "SELECT {} FROM {}
         WHERE empresa_id = $1 AND clave_idempotencia = $2
         UNION
         SELECT id FROM {} WHERE empresa_id = $1 AND clave_idempotencia = $2
         LIMIT 1",
        tipo.columna_nota_id(),
        tipo.tabla_intentos(),
        tipo.tabla_notas()
    );
    sqlx::query_scalar(&sql)
        .bind(empresa_id)
        .bind(clave)
        .fetch_optional(&mut **tx)
        .await
        .map_err(log_db(tipo, "nota_de_clave", empresa_id, None))
}

pub(super) async fn leer_intento_vigente(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    empresa_id: Uuid,
    nota_id: Uuid,
) -> Result<Option<IntentoVigente>, InfraError> {
    let sql = format!(
        "SELECT COALESCE(i.metodo = 'patch', n.envio_proveedor_uuid IS NOT NULL) AS es_reenvio,
            GREATEST(EXTRACT(EPOCH FROM now() - COALESCE(i.created_at, n.updated_at)), 0)::bigint AS segundos
         FROM {} n
         LEFT JOIN {} i ON i.empresa_id = n.empresa_id AND i.{} = n.id
            AND i.clave_idempotencia = n.clave_idempotencia
         WHERE n.id = $1 AND n.empresa_id = $2",
        tipo.tabla_notas(),
        tipo.tabla_intentos(),
        tipo.columna_nota_id()
    );
    let fila = sqlx::query(&sql)
        .bind(nota_id)
        .bind(empresa_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(log_db(
            tipo,
            "intento_vigente_nota",
            empresa_id,
            Some(nota_id),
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
    tipo: TipoNota,
    empresa_id: Uuid,
    nota_id: Uuid,
    resultado: &ResultadoReservaNota,
) -> Result<(), InfraError> {
    match resultado {
        ResultadoReservaNota::Reservada { .. } | ResultadoReservaNota::YaSolicitada(_) => {
            tx.commit().await.map_err(log_db(
                tipo,
                "reservar_emision_nota_commit",
                empresa_id,
                Some(nota_id),
            ))
        }
        ResultadoReservaNota::NoEncontrada
        | ResultadoReservaNota::FacturaNoAutorizada
        | ResultadoReservaNota::ReferenciaFacturaIncompleta
        | ResultadoReservaNota::Conflicto
        | ResultadoReservaNota::ClaveEnOtraNota
        | ResultadoReservaNota::Desactualizada
        | ResultadoReservaNota::ExcedeSaldoDisponible { .. } => {
            tx.rollback().await.map_err(log_db(
                tipo,
                "reservar_emision_nota_rollback",
                empresa_id,
                Some(nota_id),
            ))
        }
    }
}

pub(super) async fn reservar_emision_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    empresa_id: Uuid,
    nota_id: Uuid,
    clave: &str,
    updated_at_esperado: DateTime<Utc>,
) -> Result<ResultadoReservaNota, InfraError> {
    bloqueo_compartido(tx, tipo, empresa_id, nota_id).await?;
    let Some(factura_id) = obtener_factura_id_de_nota(tx, tipo, empresa_id, nota_id).await? else {
        return Ok(ResultadoReservaNota::NoEncontrada);
    };
    let Some(factura) = bloquear_factura_padre(tx, tipo, empresa_id, factura_id).await? else {
        return Ok(ResultadoReservaNota::NoEncontrada);
    };
    let Some(actual) = bloquear_nota(tx, tipo, empresa_id, nota_id).await? else {
        return Ok(ResultadoReservaNota::NoEncontrada);
    };
    match nota_de_clave(tx, tipo, empresa_id, clave).await? {
        Some(id) if id == nota_id => {
            return Ok(ResultadoReservaNota::YaSolicitada(Box::new(actual)));
        }
        Some(_) => return Ok(ResultadoReservaNota::ClaveEnOtraNota),
        None => {}
    }
    if factura.estado != EstadoFactura::Authorized {
        return Ok(ResultadoReservaNota::FacturaNoAutorizada);
    }
    let Some(referencia_factura) = extraer_referencia_factura(&factura) else {
        return Ok(ResultadoReservaNota::ReferenciaFacturaIncompleta);
    };
    if !actual.estado.admite_emision() {
        return Ok(ResultadoReservaNota::Conflicto);
    }
    let politica = tipo.politica_saldo();
    if politica.requiere_control_saldo() {
        let total_acreditado =
            consultar_total_acreditado(tx, tipo, empresa_id, factura_id, Some(nota_id)).await?;
        if let Err(ErrorValidacionSaldoNota::ExcedeSaldoDisponible {
            total_factura,
            total_acreditado,
            saldo_disponible,
        }) = politica.validar_total_para_emision(
            actual.totales.total,
            factura.total,
            total_acreditado,
        ) {
            return Ok(ResultadoReservaNota::ExcedeSaldoDisponible {
                total_factura,
                total_acreditado,
                saldo_disponible,
            });
        }
    }
    intentar_reserva(
        tx,
        tipo,
        &actual,
        clave,
        updated_at_esperado,
        referencia_factura,
    )
    .await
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
    tipo: TipoNota,
    anterior: &NotaRegistro,
    clave: &str,
    updated_at_esperado: DateTime<Utc>,
    referencia_factura: ReferenciaFacturaAutorizada,
) -> Result<ResultadoReservaNota, InfraError> {
    let empresa_id = anterior.empresa_id;
    let nota_id = anterior.id;
    match actualizar_reserva(tx, tipo, empresa_id, nota_id, clave, updated_at_esperado).await {
        Ok(Some(registro)) => {
            completar_reserva_emision(tx, tipo, anterior, clave, registro, referencia_factura).await
        }
        Ok(None) => Ok(ResultadoReservaNota::Desactualizada),
        Err(err) if es_clave_repetida(&err) => Ok(ResultadoReservaNota::ClaveEnOtraNota),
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
    tipo: TipoNota,
    anterior: &NotaRegistro,
    clave: &str,
    registro: NotaRegistro,
    referencia_factura: ReferenciaFacturaAutorizada,
) -> Result<ResultadoReservaNota, InfraError> {
    let metodo = if anterior.envio_proveedor_uuid.is_some() {
        "patch"
    } else {
        "post"
    };
    match insertar_intento(tx, tipo, anterior, clave, metodo).await {
        Ok(()) => {}
        Err(err) if es_clave_repetida(&err) => {
            return Ok(ResultadoReservaNota::ClaveEnOtraNota);
        }
        Err(err) => return Err(err),
    }
    let detalle = format!(
        "emision iniciada ({metodo}) desde {}",
        anterior.estado.as_str()
    );
    insertar_evento(
        tx,
        tipo,
        anterior.empresa_id,
        anterior.id,
        "emision_iniciada",
        &detalle,
    )
    .await?;
    Ok(ResultadoReservaNota::Reservada {
        nota: Box::new(registro),
        referencia_factura,
    })
}

async fn insertar_intento(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    anterior: &NotaRegistro,
    clave: &str,
    metodo: &'static str,
) -> Result<(), InfraError> {
    let sql = format!(
        "INSERT INTO {} (empresa_id, {}, clave_idempotencia, metodo,
            estado_previo, borrador, subtotal, descuento, impuesto, total, created_by)
         SELECT empresa_id, id, $3, $4, $5, borrador, subtotal, descuento, impuesto, total,
            NULLIF(current_setting('app.usuario_id', true), '')::uuid
         FROM {} WHERE id = $1 AND empresa_id = $2",
        tipo.tabla_intentos(),
        tipo.columna_nota_id(),
        tipo.tabla_notas()
    );
    sqlx::query(&sql)
        .bind(anterior.id)
        .bind(anterior.empresa_id)
        .bind(clave)
        .bind(metodo)
        .bind(anterior.estado.as_str())
        .execute(&mut **tx)
        .await
        .map_err(log_db(
            tipo,
            "insertar_intento_nota",
            anterior.empresa_id,
            Some(anterior.id),
        ))?;
    Ok(())
}

async fn actualizar_reserva(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    empresa_id: Uuid,
    nota_id: Uuid,
    clave: &str,
    updated_at_esperado: DateTime<Utc>,
) -> Result<Option<NotaRegistro>, InfraError> {
    let fila = sqlx::query(&format!(
        "UPDATE {} n
         SET estado = 'submitting',
             clave_idempotencia = $3,
             intento_actual = intento_actual + 1,
             codigo_resultado = NULL,
             mensaje_proveedor = NULL
         WHERE n.id = $1 AND n.empresa_id = $2
           AND n.estado IN ('draft', 'validation_error', 'rejected')
           AND n.updated_at = $4
         RETURNING {COLS_NOTA}",
        tipo.tabla_notas()
    ))
    .bind(nota_id)
    .bind(empresa_id)
    .bind(clave)
    .bind(updated_at_esperado)
    .fetch_optional(&mut **tx)
    .await
    .map_err(log_db(
        tipo,
        "actualizar_reserva_nota",
        empresa_id,
        Some(nota_id),
    ))?;
    fila.as_ref().map(|f| mapear_nota(tipo, f)).transpose()
}
