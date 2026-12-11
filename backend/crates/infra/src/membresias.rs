use async_trait::async_trait;
use coral_domain::{Ambiente, ContextoTenant, Empresa, MembresiaEmpresa};
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::db::iniciar_tx_tenant;
use crate::error::InfraError;

#[async_trait]
pub trait RepositorioMembresias: Send + Sync {
    async fn listar_por_usuario(
        &self,
        usuario_id: Uuid,
    ) -> Result<Vec<MembresiaEmpresa>, InfraError>;
}

#[derive(Clone)]
pub struct PostgresRepositorioMembresias {
    pool: PgPool,
}

impl PostgresRepositorioMembresias {
    pub fn nuevo(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl RepositorioMembresias for PostgresRepositorioMembresias {
    async fn listar_por_usuario(
        &self,
        usuario_id: Uuid,
    ) -> Result<Vec<MembresiaEmpresa>, InfraError> {
        let mut tx =
            iniciar_tx_tenant(&self.pool, ContextoTenant::solo_usuario(usuario_id)).await?;

        let filas = sqlx::query(
            "SELECT e.id, e.nit, e.dv, e.razon_social, e.ambiente, u.rol
             FROM empresas e
             INNER JOIN usuarios_empresa u ON u.empresa_id = e.id
             WHERE u.usuario_id = $1
             ORDER BY e.created_at ASC, e.id ASC",
        )
        .bind(usuario_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|err| {
            tracing::error!(
                usuario_id = %usuario_id,
                error = %err,
                "error al listar membresias por usuario"
            );
            InfraError::from(err)
        })?;

        tx.commit().await?;

        let mut membresias = Vec::with_capacity(filas.len());
        for fila in filas {
            let ambiente_db: String = fila.try_get("ambiente")?;
            let rol_db: String = fila.try_get("rol")?;
            let empresa = Empresa {
                id: fila.try_get("id")?,
                nit: fila.try_get("nit")?,
                dv: fila.try_get("dv")?,
                razon_social: fila.try_get("razon_social")?,
                ambiente: Ambiente::desde_db(&ambiente_db)?,
            };
            let rol = rol_db.parse()?;
            membresias.push(MembresiaEmpresa { empresa, rol });
        }

        tracing::debug!(
            usuario_id = %usuario_id,
            cantidad = membresias.len(),
            "membresias por usuario consultadas"
        );

        Ok(membresias)
    }
}
