use super::*;

pub(super) struct LiberacionNotaCredito<'a> {
    pub(super) empresa_id: Uuid,
    pub(super) usuario_id: Uuid,
    pub(super) nota_credito_id: Uuid,
    pub(super) clave_esperada: Option<&'a str>,
    pub(super) motivo: &'a str,
}

const MENSAJE_LIBERADA: &str =
    "Un administrador liberó esta nota crédito. Reenvíala sin cambios o concíliala de nuevo.";

pub(super) async fn liberar_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    liberacion: LiberacionNotaCredito<'_>,
) -> Result<ResultadoActualizacionNotaCredito, InfraError> {
    let LiberacionNotaCredito {
        empresa_id,
        nota_credito_id,
        ..
    } = liberacion;
    bloqueo_compartido(tx, empresa_id, nota_credito_id).await?;
    let Some(actual) = bloquear_nota_credito(tx, empresa_id, nota_credito_id).await? else {
        return Ok(ResultadoActualizacionNotaCredito::NoEncontrada);
    };
    if !actual.estado.admite_conciliacion()
        || actual.clave_idempotencia.as_deref() != liberacion.clave_esperada
    {
        return Ok(ResultadoActualizacionNotaCredito::EstadoNoAdmitido);
    }
    let fila = sqlx::query(&format!(
        "UPDATE notas_credito n
         SET estado = 'draft',
             contenido_bloqueado = TRUE,
             codigo_resultado = 'released_by_admin',
             mensaje_proveedor = $3,
             detalle_validacion = NULL
         WHERE n.id = $1 AND n.empresa_id = $2
         RETURNING {COLS_NOTA_CREDITO}"
    ))
    .bind(nota_credito_id)
    .bind(empresa_id)
    .bind(MENSAJE_LIBERADA)
    .fetch_one(&mut **tx)
    .await
    .map_err(log_db(
        "liberar_nota_credito",
        empresa_id,
        Some(nota_credito_id),
    ))?;
    registrar_rastro_de_liberacion(tx, &liberacion, actual.factura_id, actual.estado).await?;
    Ok(ResultadoActualizacionNotaCredito::Actualizada(Box::new(
        mapear_nota_credito(&fila)?,
    )))
}

async fn registrar_rastro_de_liberacion(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    liberacion: &LiberacionNotaCredito<'_>,
    factura_id: Uuid,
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
        liberacion.nota_credito_id,
        "liberacion_administrativa",
        &detalle,
    )
    .await?;
    let registro = serde_json::json!({
        "nota_credito_id": liberacion.nota_credito_id,
        "factura_id": factura_id,
        "motivo": liberacion.motivo,
        "estado_anterior": anterior.as_str(),
        "estado_nuevo": EstadoFactura::Draft.as_str(),
    });
    registrar_liberacion_en_auditoria(tx, liberacion.empresa_id, liberacion.usuario_id, registro)
        .await
        .map_err(log_db(
            "auditar_liberacion_nota_credito",
            liberacion.empresa_id,
            Some(liberacion.nota_credito_id),
        ))
}
