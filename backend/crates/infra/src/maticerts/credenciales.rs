use coral_domain::{Ambiente, ContextoTenant, TipoSecreto};
use sqlx::PgPool;
use uuid::Uuid;
use zeroize::Zeroize;

use crate::db::iniciar_tx_tenant;
use crate::error::InfraError;
use crate::secretos::AlmacenSecretosPostgres;

use super::cliente::ClienteMaticerts;
use super::error::MaticertsError;
use super::tipos::TokenMaticerts;

impl ClienteMaticerts {
    pub async fn desde_empresa(
        pool: &PgPool,
        almacen: &AlmacenSecretosPostgres,
        empresa_id: Uuid,
    ) -> Result<Self, MaticertsError> {
        let (ambiente, cuenta_id) = leer_configuracion(pool, empresa_id)
            .await
            .inspect_err(|err| registrar_fallo_de_empresa(empresa_id, err))?;
        let token = leer_token(almacen, empresa_id)
            .await
            .inspect_err(|err| registrar_fallo_de_empresa(empresa_id, err))?;
        let cliente = Self::nuevo(ambiente, cuenta_id, token)
            .inspect_err(|err| registrar_fallo_de_empresa(empresa_id, err))?;
        tracing::info!(
            empresa_id = %empresa_id,
            cuenta_id,
            ambiente = ambiente.como_db(),
            "cliente MATICERTS preparado para empresa"
        );
        Ok(cliente)
    }
}

fn registrar_fallo_de_empresa(empresa_id: Uuid, err: &MaticertsError) {
    tracing::warn!(
        empresa_id = %empresa_id,
        error = %err,
        "no se pudo preparar el cliente MATICERTS de la empresa"
    );
}

async fn leer_configuracion(
    pool: &PgPool,
    empresa_id: Uuid,
) -> Result<(Ambiente, i64), MaticertsError> {
    let mut tx = iniciar_tx_tenant(pool, ContextoTenant::solo_empresa(empresa_id)).await?;
    let fila: Option<(String, Option<i64>)> =
        sqlx::query_as("SELECT ambiente, maticerts_cuenta_id FROM empresas WHERE id = $1")
            .bind(empresa_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|err| {
                tracing::error!(
                    empresa_id = %empresa_id,
                    error = %err,
                    "error al consultar configuracion MATICERTS de empresa"
                );
                InfraError::from(err)
            })?;
    tx.commit().await.map_err(InfraError::from)?;

    let (ambiente_db, cuenta) = fila.ok_or(MaticertsError::EmpresaNoEncontrada)?;
    let cuenta_id = cuenta.ok_or(MaticertsError::CuentaFaltante)?;
    Ok((Ambiente::desde_db(&ambiente_db)?, cuenta_id))
}

async fn leer_token(
    almacen: &AlmacenSecretosPostgres,
    empresa_id: Uuid,
) -> Result<TokenMaticerts, MaticertsError> {
    let mut valor = almacen
        .obtener(empresa_id, TipoSecreto::MaticertsToken)
        .await?
        .ok_or(MaticertsError::TokenFaltante)?;
    let resultado = std::str::from_utf8(&valor)
        .map_err(|_| MaticertsError::TokenInvalido)
        .and_then(TokenMaticerts::nuevo);
    valor.zeroize();
    resultado
}
