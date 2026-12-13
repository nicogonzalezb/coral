use std::time::Duration;

use coral_domain::ContextoTenant;
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::error::InfraError;

pub async fn crear_pool(database_url: &str) -> Result<PgPool, InfraError> {
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(10))
        .connect(database_url)
        .await
        .map_err(|err| {
            tracing::error!("error al conectar con el pool de base de datos");
            InfraError::from(err)
        })?;

    tracing::info!(max_connections = 10, "pool de base de datos inicializado");
    Ok(pool)
}

pub async fn ejecutar_migraciones(pool: &PgPool) -> Result<(), InfraError> {
    sqlx::migrate!("../../migrations")
        .run(pool)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "error al ejecutar migraciones de base de datos");
            InfraError::from(err)
        })?;

    tracing::info!("migraciones de base de datos ejecutadas");
    Ok(())
}

pub async fn iniciar_tx_tenant(
    pool: &PgPool,
    contexto: ContextoTenant,
) -> Result<Transaction<'_, Postgres>, InfraError> {
    let mut tx = pool.begin().await.map_err(|err| {
        tracing::error!(error = %err, "error al iniciar transaccion de tenant");
        InfraError::from(err)
    })?;

    let empresa_id = contexto
        .empresa_id()
        .map(|id| id.to_string())
        .unwrap_or_default();
    let usuario_id = contexto
        .usuario_id()
        .map(|id| id.to_string())
        .unwrap_or_default();

    sqlx::query("SELECT set_config('app.empresa_id', $1, true)")
        .bind(&empresa_id)
        .execute(&mut *tx)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "error al configurar app.empresa_id en transaccion");
            InfraError::from(err)
        })?;

    sqlx::query("SELECT set_config('app.usuario_id', $1, true)")
        .bind(&usuario_id)
        .execute(&mut *tx)
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "error al configurar app.usuario_id en transaccion");
            InfraError::from(err)
        })?;

    tracing::debug!(
        empresa_id = ?contexto.empresa_id(),
        usuario_id = ?contexto.usuario_id(),
        "transaccion con contexto de tenant iniciada"
    );

    Ok(tx)
}

pub(crate) async fn bloquear_emisiones_de_empresa(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(empresa_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub(crate) async fn compartir_bloqueo_de_emision(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock_shared(hashtextextended($1::text, 0))")
        .bind(empresa_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
