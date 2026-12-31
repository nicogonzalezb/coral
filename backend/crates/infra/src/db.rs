use std::time::Duration;

use coral_domain::ContextoTenant;
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::error::{registrar_fallo, InfraError};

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
        .map_err(registrar_fallo(
            "error al ejecutar migraciones de base de datos",
        ))?;

    tracing::info!("migraciones de base de datos ejecutadas");
    Ok(())
}

pub async fn iniciar_tx_tenant(
    pool: &PgPool,
    contexto: ContextoTenant,
) -> Result<Transaction<'_, Postgres>, InfraError> {
    let mut tx = pool
        .begin()
        .await
        .map_err(registrar_fallo("error al iniciar transaccion de tenant"))?;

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
        .map_err(registrar_fallo(
            "error al configurar app.empresa_id en transaccion",
        ))?;

    sqlx::query("SELECT set_config('app.usuario_id', $1, true)")
        .bind(&usuario_id)
        .execute(&mut *tx)
        .await
        .map_err(registrar_fallo(
            "error al configurar app.usuario_id en transaccion",
        ))?;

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

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use sqlx::postgres::PgConnectOptions;

    use super::*;
    use crate::pruebas::url_base_de_pruebas;

    async fn intentar_bloqueo(pool: &PgPool, funcion: &str, empresa_id: Uuid) -> bool {
        let mut tx = pool.begin().await.expect("iniciar tx competidora");
        let obtenido =
            sqlx::query_scalar(&format!("SELECT {funcion}(hashtextextended($1::text, 0))"))
                .bind(empresa_id)
                .fetch_one(&mut *tx)
                .await
                .expect("intentar bloqueo");
        tx.rollback().await.expect("liberar tx competidora");
        obtenido
    }

    async fn puede_bloquear_exclusivo(pool: &PgPool, empresa_id: Uuid) -> bool {
        intentar_bloqueo(pool, "pg_try_advisory_xact_lock", empresa_id).await
    }

    async fn puede_bloquear_compartido(pool: &PgPool, empresa_id: Uuid) -> bool {
        intentar_bloqueo(pool, "pg_try_advisory_xact_lock_shared", empresa_id).await
    }

    #[tokio::test]
    async fn bloquear_emisiones_excluye_a_otros_hasta_terminar_la_transaccion() {
        let Some(url) = url_base_de_pruebas() else {
            return;
        };
        let pool = PgPool::connect(&url).await.expect("conectar");
        let empresa_id = Uuid::new_v4();
        let mut tx = pool.begin().await.expect("iniciar tx");

        bloquear_emisiones_de_empresa(&mut tx, empresa_id)
            .await
            .expect("bloquear emisiones");

        assert!(!puede_bloquear_compartido(&pool, empresa_id).await);
        assert!(!puede_bloquear_exclusivo(&pool, empresa_id).await);
        assert!(puede_bloquear_exclusivo(&pool, Uuid::new_v4()).await);

        tx.rollback().await.expect("rollback");
        assert!(puede_bloquear_exclusivo(&pool, empresa_id).await);
        pool.close().await;
    }

    #[tokio::test]
    async fn compartir_bloqueo_permite_emisiones_y_excluye_el_bloqueo_total() {
        let Some(url) = url_base_de_pruebas() else {
            return;
        };
        let pool = PgPool::connect(&url).await.expect("conectar");
        let empresa_id = Uuid::new_v4();
        let mut tx = pool.begin().await.expect("iniciar tx");

        compartir_bloqueo_de_emision(&mut tx, empresa_id)
            .await
            .expect("compartir bloqueo");

        assert!(puede_bloquear_compartido(&pool, empresa_id).await);
        assert!(!puede_bloquear_exclusivo(&pool, empresa_id).await);

        tx.rollback().await.expect("rollback");
        assert!(puede_bloquear_exclusivo(&pool, empresa_id).await);
        pool.close().await;
    }

    #[tokio::test]
    async fn ejecutar_migraciones_aplica_el_esquema_en_una_base_vacia() {
        let Some(url) = url_base_de_pruebas() else {
            return;
        };
        let principal = PgPool::connect(&url).await.expect("conectar");
        let nombre = format!("coral_migraciones_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE DATABASE {nombre}"))
            .execute(&principal)
            .await
            .expect("crear base vacia");
        let opciones = PgConnectOptions::from_str(&url)
            .expect("parsear url")
            .database(&nombre);
        let pool = PgPool::connect_with(opciones)
            .await
            .expect("conectar a la base vacia");

        let resultado = ejecutar_migraciones(&pool).await;
        let aplicadas =
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM _sqlx_migrations WHERE success")
                .fetch_one(&pool)
                .await;

        pool.close().await;
        sqlx::query(&format!("DROP DATABASE {nombre} WITH (FORCE)"))
            .execute(&principal)
            .await
            .expect("eliminar base vacia");
        principal.close().await;

        resultado.expect("migrar base vacia");
        let esperadas = sqlx::migrate!("../../migrations").iter().count();
        assert_eq!(
            aplicadas.expect("leer migraciones aplicadas"),
            i64::try_from(esperadas).expect("cantidad de migraciones")
        );
    }
}
