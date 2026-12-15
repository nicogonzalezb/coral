use super::*;

pub(super) fn serializar_borrador(
    operacion: &'static str,
    empresa_id: Uuid,
    factura_id: Option<Uuid>,
    borrador: &Borrador,
) -> Result<Value, InfraError> {
    serde_json::to_value(borrador).map_err(|err| {
        tracing::error!(
            operacion = operacion,
            empresa_id = %empresa_id,
            factura_id = ?factura_id,
            error = %err,
            "error al serializar borrador"
        );
        InfraError::PayloadInvalido
    })
}

pub(super) fn validar_paginacion_lista(limit: i64, offset: i64) -> Result<(), InfraError> {
    if !(1..=100).contains(&limit) || offset < 0 {
        tracing::warn!(
            operacion = "listar",
            limit = limit,
            offset = offset,
            "paginacion invalida en listado de facturas"
        );
        return Err(InfraError::Dominio(DomainError::PaginacionInvalida));
    }
    Ok(())
}

pub(super) async fn insertar_evento_borrador_creado(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
) -> Result<(), InfraError> {
    insertar_evento(
        tx,
        empresa_id,
        factura_id,
        "borrador_creado",
        "borrador creado",
    )
    .await
}

pub(super) fn log_crear_borrador(empresa_id: Uuid, factura_id: Uuid) {
    tracing::info!(
        operacion = "crear_borrador",
        empresa_id = %empresa_id,
        factura_id = %factura_id,
        "borrador de factura creado"
    );
}

pub(super) async fn insertar_borrador_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    usuario_id: Uuid,
    payload: Value,
    totales: &Totales,
) -> Result<FacturaRegistro, InfraError> {
    let fila = sqlx::query(&format!(
        "INSERT INTO facturas (empresa_id, estado, payload, subtotal, descuento, impuesto, total, created_by)
         VALUES ($1, 'draft', $2, $3, $4, $5, $6, $7)
         RETURNING {COLS_FACTURA}"
    ))
    .bind(empresa_id)
    .bind(payload)
    .bind(totales.subtotal)
    .bind(totales.descuento)
    .bind(totales.impuesto)
    .bind(totales.total)
    .bind(usuario_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(log_db("crear_borrador", empresa_id, None))?;
    mapear_factura(&fila)
}

pub(super) async fn consultar_lista_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    limit: i64,
    offset: i64,
) -> Result<Vec<sqlx::postgres::PgRow>, InfraError> {
    sqlx::query(&format!(
        "SELECT {SEL_FACTURA} FROM facturas f
         WHERE f.empresa_id = $1
         ORDER BY f.created_at DESC, f.id DESC
         LIMIT $2 OFFSET $3"
    ))
    .bind(empresa_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut **tx)
    .await
    .map_err(log_db("listar", empresa_id, None))
}

pub(super) async fn reemplazar_borrador_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    payload: Value,
    totales: &Totales,
) -> Result<ResultadoEdicion, InfraError> {
    bloqueo_compartido(tx, empresa_id, factura_id).await?;
    let actual = match bloquear_factura(tx, empresa_id, factura_id).await? {
        None => return Ok(ResultadoEdicion::NoEncontrada),
        Some(f) => f,
    };
    if !actual.estado.admite_edicion() {
        return Ok(ResultadoEdicion::NoEditable);
    }
    if actual.contenido_bloqueado {
        return Ok(ResultadoEdicion::ContenidoBloqueado);
    }
    completar_reemplazo_borrador(tx, empresa_id, factura_id, payload, totales).await
}

pub(super) async fn completar_reemplazo_borrador(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    payload: Value,
    totales: &Totales,
) -> Result<ResultadoEdicion, InfraError> {
    let registro =
        ejecutar_reemplazo_borrador(tx, empresa_id, factura_id, payload, totales).await?;
    insertar_evento(
        tx,
        empresa_id,
        factura_id,
        "borrador_actualizado",
        "borrador actualizado",
    )
    .await?;
    Ok(ResultadoEdicion::Actualizada(Box::new(registro)))
}

pub(super) async fn ejecutar_reemplazo_borrador(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    payload: Value,
    totales: &Totales,
) -> Result<FacturaRegistro, InfraError> {
    let fila = actualizar_borrador_sql(tx, empresa_id, factura_id, payload, totales).await?;
    mapear_factura(&fila)
}

pub(super) async fn actualizar_borrador_sql(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    payload: Value,
    totales: &Totales,
) -> Result<sqlx::postgres::PgRow, InfraError> {
    sqlx::query(&sql_reemplazo_borrador())
        .bind(factura_id)
        .bind(empresa_id)
        .bind(payload)
        .bind(totales.subtotal)
        .bind(totales.descuento)
        .bind(totales.impuesto)
        .bind(totales.total)
        .fetch_one(&mut **tx)
        .await
        .map_err(log_db(
            "ejecutar_reemplazo_borrador",
            empresa_id,
            Some(factura_id),
        ))
}

pub(super) fn sql_reemplazo_borrador() -> String {
    format!(
        "UPDATE facturas f SET payload = $3, subtotal = $4, descuento = $5, impuesto = $6, total = $7
         WHERE f.id = $1 AND f.empresa_id = $2
           AND f.estado IN ('draft', 'validation_error', 'rejected')
         RETURNING {COLS_FACTURA}"
    )
}
