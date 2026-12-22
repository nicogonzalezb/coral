use super::*;

pub(super) async fn listar_por_factura_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
) -> Result<Option<ResumenNotasDebitoFactura>, InfraError> {
    let invoice_total: Option<Decimal> =
        sqlx::query_scalar("SELECT total FROM facturas WHERE id = $1 AND empresa_id = $2")
            .bind(factura_id)
            .bind(empresa_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(log_db("listar_notas_debito_factura", empresa_id, None))?;
    let Some(invoice_total) = invoice_total else {
        return Ok(None);
    };
    let filas = sqlx::query(&format!(
        "SELECT {SEL_NOTA_DEBITO} FROM notas_debito n
         WHERE n.empresa_id = $1 AND n.factura_id = $2
         ORDER BY n.created_at DESC, n.id DESC"
    ))
    .bind(empresa_id)
    .bind(factura_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(log_db("listar_notas_debito_items", empresa_id, None))?;
    let items = mapear_filas_notas_debito(filas)?;
    let debited_total = items
        .iter()
        .filter(|n| estado_cuenta_para_total_debitado(n.estado, n.contenido_bloqueado))
        .fold(Decimal::ZERO, |acc, n| acc + n.totales.total);
    Ok(Some(ResumenNotasDebitoFactura {
        invoice_total,
        debited_total,
        items,
    }))
}

pub(super) async fn crear_borrador_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    borrador_json: Value,
    nueva: &NuevaNotaDebito,
) -> Result<ResultadoCrearNotaDebito, InfraError> {
    let Some(factura) = bloquear_factura_padre(tx, empresa_id, factura_id).await? else {
        return Ok(ResultadoCrearNotaDebito::FacturaNoEncontrada);
    };
    if factura.estado != EstadoFactura::Authorized {
        return Ok(ResultadoCrearNotaDebito::FacturaNoAutorizada);
    }
    if let Err(ErrorTotalNotaDebito::TotalNoPositivo) =
        validar_total_nota_debito(nueva.totales.total)
    {
        return Ok(ResultadoCrearNotaDebito::TotalNoPositivo);
    }
    let fila = sqlx::query(&format!(
        "INSERT INTO notas_debito (
            empresa_id, factura_id, estado, motivo_correccion_id, observaciones, borrador,
            subtotal, descuento, impuesto, total, created_by
         )
         VALUES ($1, $2, 'draft', $3, $4, $5, $6, $7, $8, $9, $10)
         RETURNING {COLS_NOTA_DEBITO}"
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
    .map_err(log_db("crear_borrador_nota_debito", empresa_id, None))?;
    let registro = mapear_nota_debito(&fila)?;
    insertar_evento(
        tx,
        empresa_id,
        registro.id,
        "borrador_creado",
        "borrador de nota debito creado",
    )
    .await?;
    Ok(ResultadoCrearNotaDebito::Creada(Box::new(registro)))
}

pub(super) async fn reemplazar_borrador_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    nota_debito_id: Uuid,
    borrador_json: Value,
    nueva: &NuevaNotaDebito,
) -> Result<ResultadoEdicionNotaDebito, InfraError> {
    bloqueo_compartido(tx, empresa_id, nota_debito_id).await?;
    let Some(factura_id) = obtener_factura_id_de_nota(tx, empresa_id, nota_debito_id).await? else {
        return Ok(ResultadoEdicionNotaDebito::NoEncontrada);
    };
    let Some(factura) = bloquear_factura_padre(tx, empresa_id, factura_id).await? else {
        return Ok(ResultadoEdicionNotaDebito::NoEncontrada);
    };
    let Some(actual) = bloquear_nota_debito(tx, empresa_id, nota_debito_id).await? else {
        return Ok(ResultadoEdicionNotaDebito::NoEncontrada);
    };
    if !actual.estado.admite_edicion() {
        return Ok(ResultadoEdicionNotaDebito::NoEditable);
    }
    if actual.contenido_bloqueado {
        return Ok(ResultadoEdicionNotaDebito::ContenidoBloqueado);
    }
    if factura.estado != EstadoFactura::Authorized {
        return Ok(ResultadoEdicionNotaDebito::FacturaNoAutorizada);
    }
    if let Err(ErrorTotalNotaDebito::TotalNoPositivo) =
        validar_total_nota_debito(nueva.totales.total)
    {
        return Ok(ResultadoEdicionNotaDebito::TotalNoPositivo);
    }
    let fila = sqlx::query(&format!(
        "UPDATE notas_debito n
         SET motivo_correccion_id = $3,
             observaciones = $4,
             borrador = $5,
             subtotal = $6,
             descuento = $7,
             impuesto = $8,
             total = $9
         WHERE n.id = $1 AND n.empresa_id = $2
           AND n.estado IN ('draft', 'validation_error', 'rejected')
         RETURNING {COLS_NOTA_DEBITO}"
    ))
    .bind(nota_debito_id)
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
        "reemplazar_borrador_nota_debito",
        empresa_id,
        Some(nota_debito_id),
    ))?;
    let registro = mapear_nota_debito(&fila)?;
    insertar_evento(
        tx,
        empresa_id,
        nota_debito_id,
        "borrador_actualizado",
        "borrador de nota debito actualizado",
    )
    .await?;
    Ok(ResultadoEdicionNotaDebito::Actualizada(Box::new(registro)))
}
