use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::ErrorAdministracion;

pub(super) async fn invalidar_emisiones_en_preparacion(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
) -> Result<(), ErrorAdministracion> {
    sqlx::query(
        "UPDATE facturas SET updated_at = now()
         WHERE empresa_id = $1 AND estado IN ('draft', 'validation_error', 'rejected')",
    )
    .bind(empresa_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "UPDATE notas_credito SET updated_at = now()
         WHERE empresa_id = $1 AND estado IN ('draft', 'validation_error', 'rejected')",
    )
    .bind(empresa_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "UPDATE notas_debito SET updated_at = now()
         WHERE empresa_id = $1 AND estado IN ('draft', 'validation_error', 'rejected')",
    )
    .bind(empresa_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(super) async fn contar_facturas_en_curso(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
) -> Result<i64, ErrorAdministracion> {
    let total = sqlx::query_scalar(
        "SELECT
            (SELECT count(*) FROM facturas
             WHERE empresa_id = $1 AND estado IN ('submitting', 'unknown'))
          + (SELECT count(*) FROM notas_credito
             WHERE empresa_id = $1 AND estado IN ('submitting', 'unknown'))
          + (SELECT count(*) FROM notas_debito
             WHERE empresa_id = $1 AND estado IN ('submitting', 'unknown'))",
    )
    .bind(empresa_id)
    .fetch_one(&mut **tx)
    .await?;
    Ok(total)
}
