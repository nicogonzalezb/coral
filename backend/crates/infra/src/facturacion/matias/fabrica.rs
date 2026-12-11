use std::sync::Arc;

use async_trait::async_trait;
use coral_domain::TipoSecreto;
use sqlx::PgPool;
use uuid::Uuid;
use zeroize::Zeroize;

use crate::configuracion_emision::cargar_configuracion_emision;
use crate::secretos::AlmacenSecretosPostgres;

use super::super::{ErrorProveedor, FabricaProveedor, ProveedorFacturacion};
use super::cache_catalogo::CacheCatalogosMatias;
use super::cliente::ClienteMatias;

const ENV_URL_PRODUCCION: &str = "CORAL_MATIAS_URL_PRODUCCION";
use super::limite::LimitadorMatias;
use super::token::TokenMatias;

pub struct FabricaProveedorMatias {
    pool: PgPool,
    almacen: AlmacenSecretosPostgres,
    limitador: LimitadorMatias,
    catalogos: Arc<tokio::sync::Mutex<CacheCatalogosMatias>>,
    url_produccion: Option<String>,
}

impl FabricaProveedorMatias {
    pub fn nuevo(pool: PgPool, almacen: AlmacenSecretosPostgres) -> Self {
        let url_produccion = std::env::var(ENV_URL_PRODUCCION).ok();
        Self {
            pool,
            almacen,
            limitador: LimitadorMatias::nuevo(),
            catalogos: Arc::new(tokio::sync::Mutex::new(CacheCatalogosMatias::default())),
            url_produccion,
        }
    }
}

#[async_trait]
impl FabricaProveedor for FabricaProveedorMatias {
    async fn para_empresa(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
    ) -> Result<Arc<dyn ProveedorFacturacion>, ErrorProveedor> {
        let config = cargar_configuracion_emision(&self.pool, empresa_id, usuario_id)
            .await
            .map_err(|_| ErrorProveedor::NoDisponible)?
            .ok_or(ErrorProveedor::ConfiguracionIncompleta(
                "empresa no encontrada",
            ))?;
        if !config.tiene_token_matias {
            return Err(ErrorProveedor::TokenFaltante);
        }
        let token = leer_token(&self.almacen, empresa_id).await?;
        let cliente = ClienteMatias::nuevo(
            config.ambiente,
            empresa_id,
            token,
            config.matias_client_uuid,
            self.limitador.clone(),
            Arc::clone(&self.catalogos),
            self.url_produccion.as_deref(),
        )?;
        tracing::info!(
            operacion = "fabrica_proveedor_matias",
            empresa_id = %empresa_id,
            ambiente = config.ambiente.como_db(),
            "proveedor de facturación listo para empresa"
        );
        Ok(Arc::new(cliente))
    }
}

async fn leer_token(
    almacen: &AlmacenSecretosPostgres,
    empresa_id: Uuid,
) -> Result<TokenMatias, ErrorProveedor> {
    let mut valor = almacen
        .obtener(empresa_id, TipoSecreto::MatiasToken)
        .await
        .map_err(|_| ErrorProveedor::NoDisponible)?
        .ok_or(ErrorProveedor::TokenFaltante)?;
    let resultado = std::str::from_utf8(&valor)
        .map_err(|_| ErrorProveedor::TokenInvalido)
        .and_then(TokenMatias::nuevo);
    valor.zeroize();
    resultado
}
