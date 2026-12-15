use super::*;

pub(super) struct Liberacion<'a> {
    pub(super) empresa_id: Uuid,
    pub(super) usuario_id: Uuid,
    pub(super) factura_id: Uuid,
    pub(super) clave_esperada: Option<&'a str>,
    pub(super) motivo: &'a str,
}

pub(super) const MENSAJE_LIBERADA: &str =
    "Un administrador liberó esta factura. Reenvíala sin cambios o concíliala de nuevo.";

pub(super) async fn liberar_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    liberacion: Liberacion<'_>,
) -> Result<ResultadoActualizacion, InfraError> {
    let Liberacion {
        empresa_id,
        factura_id,
        ..
    } = liberacion;
    bloqueo_compartido(tx, empresa_id, factura_id).await?;
    let Some(actual) = bloquear_factura(tx, empresa_id, factura_id).await? else {
        return Ok(ResultadoActualizacion::NoEncontrada);
    };
    if !actual.estado.admite_conciliacion()
        || actual.clave_idempotencia.as_deref() != liberacion.clave_esperada
    {
        return Ok(ResultadoActualizacion::EstadoNoAdmitido);
    }
    let fila = sqlx::query(&format!(
        "UPDATE facturas f SET estado = 'draft', contenido_bloqueado = TRUE,
         codigo_resultado = 'released_by_admin', mensaje_proveedor = $3, detalle_validacion = NULL
         WHERE f.id = $1 AND f.empresa_id = $2 RETURNING {COLS_FACTURA}"
    ))
    .bind(factura_id)
    .bind(empresa_id)
    .bind(MENSAJE_LIBERADA)
    .fetch_one(&mut **tx)
    .await
    .map_err(log_db("liberar_factura", empresa_id, Some(factura_id)))?;
    registrar_rastro_de_liberacion(tx, &liberacion, actual.estado).await?;
    Ok(ResultadoActualizacion::Actualizada(Box::new(
        mapear_factura(&fila)?,
    )))
}

pub(super) async fn registrar_rastro_de_liberacion(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    liberacion: &Liberacion<'_>,
    anterior: EstadoFactura,
) -> Result<(), InfraError> {
    let detalle = format!(
        "estado anterior {}; estado nuevo draft; motivo: {}",
        anterior.as_str(),
        liberacion.motivo
    );
    insertar_evento(
        tx,
        liberacion.empresa_id,
        liberacion.factura_id,
        "liberacion_administrativa",
        &detalle,
    )
    .await?;
    let registro = serde_json::json!({
        "factura_id": liberacion.factura_id,
        "motivo": liberacion.motivo,
        "estado_anterior": anterior.as_str(),
        "estado_nuevo": EstadoFactura::Draft.as_str(),
    });
    registrar_liberacion_en_auditoria(tx, liberacion.empresa_id, liberacion.usuario_id, registro)
        .await
        .map_err(log_db(
            "auditar_liberacion",
            liberacion.empresa_id,
            Some(liberacion.factura_id),
        ))
}
