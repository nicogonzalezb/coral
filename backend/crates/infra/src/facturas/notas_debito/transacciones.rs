use super::*;

pub(super) struct FacturaPadreBloqueada {
    pub(super) estado: EstadoFactura,
    pub(super) numero: Option<String>,
    pub(super) cufe: Option<String>,
    pub(super) fecha_factura: String,
}

pub(super) async fn bloqueo_compartido(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    nota_debito_id: Uuid,
) -> Result<(), InfraError> {
    compartir_bloqueo_de_emision(tx, empresa_id)
        .await
        .map_err(log_db(
            "bloqueo_emision_nota_debito",
            empresa_id,
            Some(nota_debito_id),
        ))
}

pub(super) async fn insertar_evento(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    nota_debito_id: Uuid,
    evento: &str,
    detalle: &str,
) -> Result<(), InfraError> {
    sqlx::query(
        "INSERT INTO notas_debito_eventos (empresa_id, nota_debito_id, evento, detalle)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(empresa_id)
    .bind(nota_debito_id)
    .bind(evento)
    .bind(detalle)
    .execute(&mut **tx)
    .await
    .map_err(log_db(
        "insertar_evento_nota_debito",
        empresa_id,
        Some(nota_debito_id),
    ))?;
    Ok(())
}

pub(super) async fn obtener_factura_id_de_nota(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    nota_debito_id: Uuid,
) -> Result<Option<Uuid>, InfraError> {
    sqlx::query_scalar("SELECT factura_id FROM notas_debito WHERE id = $1 AND empresa_id = $2")
        .bind(nota_debito_id)
        .bind(empresa_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(log_db(
            "obtener_factura_id_de_nota_debito",
            empresa_id,
            Some(nota_debito_id),
        ))
}

pub(super) async fn bloquear_factura_padre(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    factura_id: Uuid,
) -> Result<Option<FacturaPadreBloqueada>, InfraError> {
    let fila = sqlx::query(
        "SELECT estado, numero, cufe,
                COALESCE(NULLIF(payload->>'issue_date', ''), to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD')) AS fecha_factura
         FROM facturas
         WHERE id = $1 AND empresa_id = $2
         FOR UPDATE",
    )
    .bind(factura_id)
    .bind(empresa_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(log_db("bloquear_factura_padre_nota_debito", empresa_id, None))?;
    fila.map(|f| {
        let estado_db: String = f.try_get("estado")?;
        Ok(FacturaPadreBloqueada {
            estado: estado_db.parse()?,
            numero: f.try_get("numero")?,
            cufe: f.try_get("cufe")?,
            fecha_factura: f.try_get("fecha_factura")?,
        })
    })
    .transpose()
}

pub(super) async fn bloquear_nota_debito(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
    nota_debito_id: Uuid,
) -> Result<Option<NotaDebitoRegistro>, InfraError> {
    let fila = sqlx::query(&format!(
        "SELECT {SEL_NOTA_DEBITO} FROM notas_debito n
         WHERE n.id = $1 AND n.empresa_id = $2
         FOR UPDATE"
    ))
    .bind(nota_debito_id)
    .bind(empresa_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(log_db(
        "bloquear_nota_debito",
        empresa_id,
        Some(nota_debito_id),
    ))?;
    fila.map(|f| mapear_nota_debito(&f)).transpose()
}

pub(super) fn estado_cuenta_para_total_debitado(
    estado: EstadoFactura,
    contenido_bloqueado: bool,
) -> bool {
    matches!(
        estado,
        EstadoFactura::Authorized
            | EstadoFactura::Submitting
            | EstadoFactura::Unknown
            | EstadoFactura::Queued
    ) || (estado == EstadoFactura::Draft && contenido_bloqueado)
}
