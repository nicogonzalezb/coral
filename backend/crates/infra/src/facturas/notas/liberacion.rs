use super::*;

pub(super) struct LiberacionNota<'a> {
    pub(super) empresa_id: Uuid,
    pub(super) usuario_id: Uuid,
    pub(super) nota_id: Uuid,
    pub(super) clave_esperada: Option<&'a str>,
    pub(super) motivo: &'a str,
}

pub(super) async fn liberar_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    liberacion: LiberacionNota<'_>,
) -> Result<ResultadoActualizacionNota, InfraError> {
    let LiberacionNota {
        empresa_id,
        nota_id,
        ..
    } = liberacion;
    bloqueo_compartido(tx, tipo, empresa_id, nota_id).await?;
    let Some(actual) = bloquear_nota(tx, tipo, empresa_id, nota_id).await? else {
        return Ok(ResultadoActualizacionNota::NoEncontrada);
    };
    if !actual.estado.admite_conciliacion()
        || actual.clave_idempotencia.as_deref() != liberacion.clave_esperada
    {
        return Ok(ResultadoActualizacionNota::EstadoNoAdmitido);
    }
    let fila = sqlx::query(&format!(
        "UPDATE {} n
         SET estado = 'draft',
             contenido_bloqueado = TRUE,
             codigo_resultado = 'released_by_admin',
             mensaje_proveedor = $3,
             detalle_validacion = NULL
         WHERE n.id = $1 AND n.empresa_id = $2
         RETURNING {COLS_NOTA}",
        tipo.tabla_notas()
    ))
    .bind(nota_id)
    .bind(empresa_id)
    .bind(tipo.mensaje_liberada())
    .fetch_one(&mut **tx)
    .await
    .map_err(log_db(tipo, "liberar_nota", empresa_id, Some(nota_id)))?;
    registrar_rastro_de_liberacion(tx, tipo, &liberacion, actual.factura_id, actual.estado).await?;
    Ok(ResultadoActualizacionNota::Actualizada(Box::new(
        mapear_nota(tipo, &fila)?,
    )))
}

async fn registrar_rastro_de_liberacion(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    liberacion: &LiberacionNota<'_>,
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
        tipo,
        liberacion.empresa_id,
        liberacion.nota_id,
        "liberacion_administrativa",
        &detalle,
    )
    .await?;
    let mut objeto = serde_json::Map::new();
    objeto.insert(
        tipo.clave_auditoria_id().to_owned(),
        serde_json::json!(liberacion.nota_id),
    );
    objeto.insert("factura_id".to_owned(), serde_json::json!(factura_id));
    objeto.insert("motivo".to_owned(), serde_json::json!(liberacion.motivo));
    objeto.insert(
        "estado_anterior".to_owned(),
        serde_json::json!(anterior.as_str()),
    );
    objeto.insert(
        "estado_nuevo".to_owned(),
        serde_json::json!(EstadoFactura::Draft.as_str()),
    );
    let registro = Value::Object(objeto);
    registrar_liberacion_en_auditoria(tx, liberacion.empresa_id, liberacion.usuario_id, registro)
        .await
        .map_err(log_db(
            tipo,
            "auditar_liberacion_nota",
            liberacion.empresa_id,
            Some(liberacion.nota_id),
        ))
}
