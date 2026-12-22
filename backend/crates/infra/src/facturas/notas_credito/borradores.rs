use super::*;

pub(super) async fn listar_por_factura_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
) -> Result<Option<ResumenNotasCreditoFactura>, InfraError> {
    let invoice_total: Option<Decimal> =
        sqlx::query_scalar("SELECT total FROM facturas WHERE id = $1 AND empresa_id = $2")
            .bind(factura_id)
            .bind(empresa_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(log_db("listar_notas_credito_factura", empresa_id, None))?;
    let Some(invoice_total) = invoice_total else {
        return Ok(None);
    };
    let filas = sqlx::query(&format!(
        "SELECT {SEL_NOTA_CREDITO} FROM notas_credito n
         WHERE n.empresa_id = $1 AND n.factura_id = $2
         ORDER BY n.created_at DESC, n.id DESC"
    ))
    .bind(empresa_id)
    .bind(factura_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(log_db("listar_notas_credito_items", empresa_id, None))?;
    let items = mapear_filas_notas_credito(filas)?;
    let credited_total = items
        .iter()
        .filter(|n| estado_cuenta_para_saldo(n.estado, n.contenido_bloqueado))
        .fold(Decimal::ZERO, |acc, n| acc + n.totales.total);
    let available_balance = (invoice_total - credited_total).max(Decimal::ZERO);
    Ok(Some(ResumenNotasCreditoFactura {
        invoice_total,
        credited_total,
        available_balance,
        items,
    }))
}

pub(super) async fn crear_borrador_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    borrador_json: Value,
    nueva: &NuevaNotaCredito,
) -> Result<ResultadoCrearNotaCredito, InfraError> {
    let Some(factura) = bloquear_factura_padre(tx, empresa_id, factura_id).await? else {
        return Ok(ResultadoCrearNotaCredito::FacturaNoEncontrada);
    };
    if factura.estado != EstadoFactura::Authorized {
        return Ok(ResultadoCrearNotaCredito::FacturaNoAutorizada);
    }
    let total_acreditado = consultar_total_acreditado(tx, empresa_id, factura_id, None).await?;
    let saldo_disponible = (factura.total - total_acreditado).max(Decimal::ZERO);
    match validar_total_nota_credito(nueva.totales.total, saldo_disponible) {
        Ok(()) => {}
        Err(ErrorSaldoNotaCredito::TotalNoPositivo) => {
            return Ok(ResultadoCrearNotaCredito::TotalNoPositivo);
        }
        Err(ErrorSaldoNotaCredito::ExcedeSaldoDisponible { .. }) => {
            return Ok(ResultadoCrearNotaCredito::ExcedeSaldoDisponible {
                total_factura: factura.total,
                total_acreditado,
                saldo_disponible,
            });
        }
    }
    let fila = sqlx::query(&format!(
        "INSERT INTO notas_credito (
            empresa_id, factura_id, estado, motivo_correccion_id, observaciones, borrador,
            subtotal, descuento, impuesto, total, created_by
         )
         VALUES ($1, $2, 'draft', $3, $4, $5, $6, $7, $8, $9, $10)
         RETURNING {COLS_NOTA_CREDITO}"
    ))
    .bind(empresa_id)
    .bind(factura_id)
    .bind(&nueva.motivo_correccion_id)
    .bind(nueva.observaciones.as_deref())
    .bind(borrador_json)
    .bind(nueva.totales.subtotal)
    .bind(nueva.totales.descuento)
    .bind(nueva.totales.impuesto)
    .bind(nueva.totales.total)
    .bind(usuario_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(log_db("crear_borrador_nota_credito", empresa_id, None))?;
    let registro = mapear_nota_credito(&fila)?;
    insertar_evento(
        tx,
        empresa_id,
        registro.id,
        "borrador_creado",
        "borrador de nota credito creado",
    )
    .await?;
    Ok(ResultadoCrearNotaCredito::Creada(Box::new(registro)))
}

pub(super) async fn reemplazar_borrador_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    nota_credito_id: Uuid,
    borrador_json: Value,
    nueva: &NuevaNotaCredito,
) -> Result<ResultadoEdicionNotaCredito, InfraError> {
    bloqueo_compartido(tx, empresa_id, nota_credito_id).await?;
    let Some(factura_id) = obtener_factura_id_de_nota(tx, empresa_id, nota_credito_id).await?
    else {
        return Ok(ResultadoEdicionNotaCredito::NoEncontrada);
    };
    let Some(factura) = bloquear_factura_padre(tx, empresa_id, factura_id).await? else {
        return Ok(ResultadoEdicionNotaCredito::NoEncontrada);
    };
    let Some(actual) = bloquear_nota_credito(tx, empresa_id, nota_credito_id).await? else {
        return Ok(ResultadoEdicionNotaCredito::NoEncontrada);
    };
    if !actual.estado.admite_edicion() {
        return Ok(ResultadoEdicionNotaCredito::NoEditable);
    }
    if actual.contenido_bloqueado {
        return Ok(ResultadoEdicionNotaCredito::ContenidoBloqueado);
    }
    if factura.estado != EstadoFactura::Authorized {
        return Ok(ResultadoEdicionNotaCredito::FacturaNoAutorizada);
    }
    let total_acreditado =
        consultar_total_acreditado(tx, empresa_id, factura_id, Some(nota_credito_id)).await?;
    let saldo_disponible = (factura.total - total_acreditado).max(Decimal::ZERO);
    match validar_total_nota_credito(nueva.totales.total, saldo_disponible) {
        Ok(()) => {}
        Err(ErrorSaldoNotaCredito::TotalNoPositivo) => {
            return Ok(ResultadoEdicionNotaCredito::TotalNoPositivo);
        }
        Err(ErrorSaldoNotaCredito::ExcedeSaldoDisponible { .. }) => {
            return Ok(ResultadoEdicionNotaCredito::ExcedeSaldoDisponible {
                total_factura: factura.total,
                total_acreditado,
                saldo_disponible,
            });
        }
    }
    let fila = sqlx::query(&format!(
        "UPDATE notas_credito n
         SET motivo_correccion_id = $3,
             observaciones = $4,
             borrador = $5,
             subtotal = $6,
             descuento = $7,
             impuesto = $8,
             total = $9
         WHERE n.id = $1 AND n.empresa_id = $2
           AND n.estado IN ('draft', 'validation_error', 'rejected')
         RETURNING {COLS_NOTA_CREDITO}"
    ))
    .bind(nota_credito_id)
    .bind(empresa_id)
    .bind(&nueva.motivo_correccion_id)
    .bind(nueva.observaciones.as_deref())
    .bind(borrador_json)
    .bind(nueva.totales.subtotal)
    .bind(nueva.totales.descuento)
    .bind(nueva.totales.impuesto)
    .bind(nueva.totales.total)
    .fetch_one(&mut **tx)
    .await
    .map_err(log_db(
        "reemplazar_borrador_nota_credito",
        empresa_id,
        Some(nota_credito_id),
    ))?;
    let registro = mapear_nota_credito(&fila)?;
    insertar_evento(
        tx,
        empresa_id,
        nota_credito_id,
        "borrador_actualizado",
        "borrador de nota credito actualizado",
    )
    .await?;
    Ok(ResultadoEdicionNotaCredito::Actualizada(Box::new(registro)))
}
