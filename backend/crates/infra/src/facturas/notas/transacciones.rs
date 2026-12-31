use super::*;

pub(super) struct FacturaPadreBloqueada {
    pub(super) estado: EstadoFactura,
    pub(super) total: Decimal,
    pub(super) numero: Option<String>,
    pub(super) cufe: Option<String>,
    pub(super) fecha_factura: String,
}

pub(super) async fn bloqueo_compartido(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    empresa_id: Uuid,
    nota_id: Uuid,
) -> Result<(), InfraError> {
    compartir_bloqueo_de_emision(tx, empresa_id)
        .await
        .map_err(log_db(
            tipo,
            "bloqueo_emision_nota",
            empresa_id,
            Some(nota_id),
        ))
}

pub(super) async fn insertar_evento(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    empresa_id: Uuid,
    nota_id: Uuid,
    evento: &str,
    detalle: &str,
) -> Result<(), InfraError> {
    let sql = format!(
        "INSERT INTO {} (empresa_id, {}, evento, detalle)
         VALUES ($1, $2, $3, $4)",
        tipo.tabla_eventos(),
        tipo.columna_nota_id()
    );
    sqlx::query(&sql)
        .bind(empresa_id)
        .bind(nota_id)
        .bind(evento)
        .bind(detalle)
        .execute(&mut **tx)
        .await
        .map_err(log_db(
            tipo,
            "insertar_evento_nota",
            empresa_id,
            Some(nota_id),
        ))?;
    Ok(())
}

pub(super) async fn obtener_factura_id_de_nota(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    empresa_id: Uuid,
    nota_id: Uuid,
) -> Result<Option<Uuid>, InfraError> {
    let sql = format!(
        "SELECT factura_id FROM {} WHERE id = $1 AND empresa_id = $2",
        tipo.tabla_notas()
    );
    sqlx::query_scalar(&sql)
        .bind(nota_id)
        .bind(empresa_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(log_db(
            tipo,
            "obtener_factura_id_de_nota",
            empresa_id,
            Some(nota_id),
        ))
}

pub(super) async fn bloquear_factura_padre(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    empresa_id: Uuid,
    factura_id: Uuid,
) -> Result<Option<FacturaPadreBloqueada>, InfraError> {
    let fila = sqlx::query(
        "SELECT estado, total, numero, cufe,
                COALESCE(NULLIF(payload->>'issue_date', ''), to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD')) AS fecha_factura
         FROM facturas
         WHERE id = $1 AND empresa_id = $2
         FOR UPDATE",
    )
    .bind(factura_id)
    .bind(empresa_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(log_db(tipo, "bloquear_factura_padre", empresa_id, None))?;
    fila.map(|f| {
        let estado_db: String = f.try_get("estado")?;
        Ok(FacturaPadreBloqueada {
            estado: estado_db.parse()?,
            total: f.try_get("total")?,
            numero: f.try_get("numero")?,
            cufe: f.try_get("cufe")?,
            fecha_factura: f.try_get("fecha_factura")?,
        })
    })
    .transpose()
}

pub(super) async fn bloquear_nota(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    empresa_id: Uuid,
    nota_id: Uuid,
) -> Result<Option<NotaRegistro>, InfraError> {
    let sql = format!(
        "SELECT {SEL_NOTA} FROM {} n
         WHERE n.id = $1 AND n.empresa_id = $2
         FOR UPDATE",
        tipo.tabla_notas()
    );
    let fila = sqlx::query(&sql)
        .bind(nota_id)
        .bind(empresa_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(log_db(tipo, "bloquear_nota", empresa_id, Some(nota_id)))?;
    fila.map(|f| mapear_nota(tipo, &f)).transpose()
}

pub(super) async fn consultar_total_acreditado(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tipo: TipoNota,
    empresa_id: Uuid,
    factura_id: Uuid,
    excluir_nota_id: Option<Uuid>,
) -> Result<Decimal, InfraError> {
    let tabla = tipo.tabla_notas();
    let total: Decimal = match excluir_nota_id {
        Some(nota_id) => {
            let sql = format!(
                "SELECT COALESCE(SUM(total), 0)
                 FROM {tabla}
                 WHERE empresa_id = $1 AND factura_id = $2 AND id <> $3
                   AND (
                       estado IN ('authorized', 'submitting', 'unknown', 'queued')
                       OR (estado = 'draft' AND contenido_bloqueado)
                   )"
            );
            sqlx::query_scalar(&sql)
                .bind(empresa_id)
                .bind(factura_id)
                .bind(nota_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(log_db(
                    tipo,
                    "consultar_total_acreditado",
                    empresa_id,
                    Some(nota_id),
                ))?
        }
        None => {
            let sql = format!(
                "SELECT COALESCE(SUM(total), 0)
                 FROM {tabla}
                 WHERE empresa_id = $1 AND factura_id = $2
                   AND (
                       estado IN ('authorized', 'submitting', 'unknown', 'queued')
                       OR (estado = 'draft' AND contenido_bloqueado)
                   )"
            );
            sqlx::query_scalar(&sql)
                .bind(empresa_id)
                .bind(factura_id)
                .fetch_one(&mut **tx)
                .await
                .map_err(log_db(tipo, "consultar_total_acreditado", empresa_id, None))?
        }
    };
    Ok(total)
}
