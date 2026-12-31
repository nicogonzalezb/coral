use super::*;

pub(super) async fn listar_por_factura_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    empresa_id: Uuid,
    factura_id: Uuid,
) -> Result<Option<ResumenNotasFactura>, InfraError> {
    let invoice_total: Option<Decimal> =
        sqlx::query_scalar("SELECT total FROM facturas WHERE id = $1 AND empresa_id = $2")
            .bind(factura_id)
            .bind(empresa_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(log_db(tipo, "listar_notas_factura", empresa_id, None))?;
    let Some(invoice_total) = invoice_total else {
        return Ok(None);
    };
    let filas = sqlx::query(&format!(
        "SELECT {SEL_NOTA} FROM {} n
         WHERE n.empresa_id = $1 AND n.factura_id = $2
         ORDER BY n.created_at DESC, n.id DESC",
        tipo.tabla_notas()
    ))
    .bind(empresa_id)
    .bind(factura_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(log_db(tipo, "listar_notas_items", empresa_id, None))?;
    let items = mapear_filas_notas(tipo, filas)?;
    let acumulado_total = items
        .iter()
        .filter(|n| estado_cuenta_para_acumulado(n.estado, n.contenido_bloqueado))
        .fold(Decimal::ZERO, |acc, n| acc + n.totales.total);
    let available_balance = tipo
        .politica_saldo()
        .saldo_disponible(invoice_total, acumulado_total);
    Ok(Some(ResumenNotasFactura {
        invoice_total,
        acumulado_total,
        available_balance,
        items,
    }))
}

pub(super) async fn crear_borrador_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    borrador_json: Value,
    nueva: &NuevaNota,
) -> Result<ResultadoCrearNota, InfraError> {
    let Some(factura) = bloquear_factura_padre(tx, tipo, empresa_id, factura_id).await? else {
        return Ok(ResultadoCrearNota::FacturaNoEncontrada);
    };
    if factura.estado != EstadoFactura::Authorized {
        return Ok(ResultadoCrearNota::FacturaNoAutorizada);
    }
    let politica = tipo.politica_saldo();
    let total_acreditado = if politica.requiere_control_saldo() {
        consultar_total_acreditado(tx, tipo, empresa_id, factura_id, None).await?
    } else {
        Decimal::ZERO
    };
    match politica.validar_total_borrador(nueva.totales.total, factura.total, total_acreditado) {
        Ok(()) => {}
        Err(ErrorValidacionSaldoNota::TotalNoPositivo) => {
            return Ok(ResultadoCrearNota::TotalNoPositivo);
        }
        Err(ErrorValidacionSaldoNota::ExcedeSaldoDisponible {
            total_factura,
            total_acreditado,
            saldo_disponible,
        }) => {
            return Ok(ResultadoCrearNota::ExcedeSaldoDisponible {
                total_factura,
                total_acreditado,
                saldo_disponible,
            });
        }
    }
    let fila = sqlx::query(&format!(
        "INSERT INTO {} (
            empresa_id, factura_id, estado, motivo_correccion_id, observaciones, borrador,
            subtotal, descuento, impuesto, total, created_by
         )
         VALUES ($1, $2, 'draft', $3, $4, $5, $6, $7, $8, $9, $10)
         RETURNING {COLS_NOTA}",
        tipo.tabla_notas()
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
    .map_err(log_db(tipo, "crear_borrador_nota", empresa_id, None))?;
    let registro = mapear_nota(tipo, &fila)?;
    let detalle = format!("borrador de {} creado", tipo.etiqueta());
    insertar_evento(
        tx,
        tipo,
        empresa_id,
        registro.id,
        "borrador_creado",
        &detalle,
    )
    .await?;
    Ok(ResultadoCrearNota::Creada(Box::new(registro)))
}

pub(super) async fn reemplazar_borrador_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    empresa_id: Uuid,
    nota_id: Uuid,
    borrador_json: Value,
    nueva: &NuevaNota,
) -> Result<ResultadoEdicionNota, InfraError> {
    bloqueo_compartido(tx, tipo, empresa_id, nota_id).await?;
    let Some(factura_id) = obtener_factura_id_de_nota(tx, tipo, empresa_id, nota_id).await? else {
        return Ok(ResultadoEdicionNota::NoEncontrada);
    };
    let Some(factura) = bloquear_factura_padre(tx, tipo, empresa_id, factura_id).await? else {
        return Ok(ResultadoEdicionNota::NoEncontrada);
    };
    let Some(actual) = bloquear_nota(tx, tipo, empresa_id, nota_id).await? else {
        return Ok(ResultadoEdicionNota::NoEncontrada);
    };
    if !actual.estado.admite_edicion() {
        return Ok(ResultadoEdicionNota::NoEditable);
    }
    if actual.contenido_bloqueado {
        return Ok(ResultadoEdicionNota::ContenidoBloqueado);
    }
    if factura.estado != EstadoFactura::Authorized {
        return Ok(ResultadoEdicionNota::FacturaNoAutorizada);
    }
    let politica = tipo.politica_saldo();
    let total_acreditado = if politica.requiere_control_saldo() {
        consultar_total_acreditado(tx, tipo, empresa_id, factura_id, Some(nota_id)).await?
    } else {
        Decimal::ZERO
    };
    match politica.validar_total_borrador(nueva.totales.total, factura.total, total_acreditado) {
        Ok(()) => {}
        Err(ErrorValidacionSaldoNota::TotalNoPositivo) => {
            return Ok(ResultadoEdicionNota::TotalNoPositivo);
        }
        Err(ErrorValidacionSaldoNota::ExcedeSaldoDisponible {
            total_factura,
            total_acreditado,
            saldo_disponible,
        }) => {
            return Ok(ResultadoEdicionNota::ExcedeSaldoDisponible {
                total_factura,
                total_acreditado,
                saldo_disponible,
            });
        }
    }
    let fila = sqlx::query(&format!(
        "UPDATE {} n
         SET motivo_correccion_id = $3,
             observaciones = $4,
             borrador = $5,
             subtotal = $6,
             descuento = $7,
             impuesto = $8,
             total = $9
         WHERE n.id = $1 AND n.empresa_id = $2
           AND n.estado IN ('draft', 'validation_error', 'rejected')
         RETURNING {COLS_NOTA}",
        tipo.tabla_notas()
    ))
    .bind(nota_id)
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
        tipo,
        "reemplazar_borrador_nota",
        empresa_id,
        Some(nota_id),
    ))?;
    let registro = mapear_nota(tipo, &fila)?;
    let detalle = format!("borrador de {} actualizado", tipo.etiqueta());
    insertar_evento(
        tx,
        tipo,
        empresa_id,
        nota_id,
        "borrador_actualizado",
        &detalle,
    )
    .await?;
    Ok(ResultadoEdicionNota::Actualizada(Box::new(registro)))
}
