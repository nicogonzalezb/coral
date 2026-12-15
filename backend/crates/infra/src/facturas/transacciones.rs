use super::*;

pub(super) async fn tx_tenant(
    pool: &PgPool,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<sqlx::Transaction<'_, sqlx::Postgres>, InfraError> {
    iniciar_tx_tenant(
        pool,
        ContextoTenant::empresa_y_usuario(empresa_id, usuario_id),
    )
    .await
}

pub(super) async fn insertar_evento(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
    evento: &str,
    detalle: &str,
) -> Result<(), InfraError> {
    sqlx::query(
        "INSERT INTO facturas_eventos (empresa_id, factura_id, evento, detalle)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(empresa_id)
    .bind(factura_id)
    .bind(evento)
    .bind(detalle)
    .execute(&mut **tx)
    .await
    .map_err(log_db("insertar_evento", empresa_id, Some(factura_id)))?;
    Ok(())
}

pub(super) async fn bloquear_factura(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
) -> Result<Option<FacturaRegistro>, InfraError> {
    let fila = sqlx::query(&format!(
        "SELECT {SEL_FACTURA} FROM facturas f
         WHERE f.id = $1 AND f.empresa_id = $2
         FOR UPDATE"
    ))
    .bind(factura_id)
    .bind(empresa_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(log_db("bloquear_factura", empresa_id, Some(factura_id)))?;
    fila.map(|f| mapear_factura(&f)).transpose()
}
