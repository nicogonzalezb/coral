use super::*;

pub(super) struct LiberacionNotaDebito<'a> {
    pub(super) empresa_id: Uuid,
    pub(super) usuario_id: Uuid,
    pub(super) nota_debito_id: Uuid,
    pub(super) clave_esperada: Option<&'a str>,
    pub(super) motivo: &'a str,
}

const MENSAJE_LIBERADA: &str =
    "Un administrador liberó esta nota débito. Reenvíala sin cambios o concíliala de nuevo.";

pub(super) async fn liberar_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    liberacion: LiberacionNotaDebito<'_>,
) -> Result<ResultadoActualizacionNotaDebito, InfraError> {
    let LiberacionNotaDebito {
        empresa_id,
        nota_debito_id,
        ..
    } = liberacion;
    bloqueo_compartido(tx, empresa_id, nota_debito_id).await?;
    let Some(actual) = bloquear_nota_debito(tx, empresa_id, nota_debito_id).await? else {
        return Ok(ResultadoActualizacionNotaDebito::NoEncontrada);
    };
    if !actual.estado.admite_conciliacion()
        || actual.clave_idempotencia.as_deref() != liberacion.clave_esperada
    {
        return Ok(ResultadoActualizacionNotaDebito::EstadoNoAdmitido);
    }
    let fila = sqlx::query(&format!(
        "UPDATE notas_debito n
         SET estado = 'draft',
             contenido_bloqueado = TRUE,
             codigo_resultado = 'released_by_admin',
             mensaje_proveedor = $3,
             detalle_validacion = NULL
         WHERE n.id = $1 AND n.empresa_id = $2
         RETURNING {COLS_NOTA_DEBITO}"
    ))
    .bind(nota_debito_id)
    .bind(empresa_id)
    .bind(MENSAJE_LIBERADA)
    .fetch_one(&mut **tx)
    .await
    .map_err(log_db(
        "liberar_nota_debito",
        empresa_id,
        Some(nota_debito_id),
    ))?;
    registrar_rastro_de_liberacion(tx, &liberacion, actual.factura_id, actual.estado).await?;
    Ok(ResultadoActualizacionNotaDebito::Actualizada(Box::new(
        mapear_nota_debito(&fila)?,
    )))
}

async fn registrar_rastro_de_liberacion(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    liberacion: &LiberacionNotaDebito<'_>,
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
        liberacion.nota_debito_id,
        "liberacion_administrativa",
        &detalle,
    )
    .await?;
    let registro = serde_json::json!({
        "nota_debito_id": liberacion.nota_debito_id,
        "factura_id": factura_id,
        "motivo": liberacion.motivo,
        "estado_anterior": anterior.as_str(),
        "estado_nuevo": EstadoFactura::Draft.as_str(),
    });
    registrar_liberacion_en_auditoria(tx, liberacion.empresa_id, liberacion.usuario_id, registro)
        .await
        .map_err(log_db(
            "auditar_liberacion_nota_debito",
            liberacion.empresa_id,
            Some(liberacion.nota_debito_id),
        ))
}
