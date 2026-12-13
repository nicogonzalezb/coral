use std::sync::Arc;

use async_trait::async_trait;
use coral_domain::TipoSecreto;
use sqlx::PgPool;
use uuid::Uuid;
use zeroize::Zeroize;

use crate::configuracion_emision::cargar_configuracion_emision;
use crate::secretos::AlmacenSecretosPostgres;

use super::super::{ErrorProveedor, FabricaProveedor, ProveedorFacturacion, TokenCandidato};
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
        let config = config_empresa(&self.pool, empresa_id, usuario_id).await?;
        exigir_token_matias(&config)?;
        let token = leer_token(&self.almacen, empresa_id).await?;
        let cliente = armar_cliente(self, empresa_id, &config, token)?;
        log_proveedor_listo(empresa_id, &config);
        Ok(Arc::new(cliente))
    }

    async fn para_token(
        &self,
        candidato: TokenCandidato<'_>,
    ) -> Result<Arc<dyn ProveedorFacturacion>, ErrorProveedor> {
        let token = std::str::from_utf8(candidato.token)
            .map_err(|_| ErrorProveedor::TokenInvalido)
            .and_then(TokenMatias::nuevo)?;
        let cliente = ClienteMatias::nuevo(
            candidato.ambiente,
            candidato.empresa_id,
            token,
            candidato.client_uuid,
            self.limitador.clone(),
            Arc::clone(&self.catalogos),
            self.url_produccion.as_deref(),
        )?;
        Ok(Arc::new(cliente))
    }
}

async fn config_empresa(
    pool: &PgPool,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<crate::configuracion_emision::ConfiguracionEmision, ErrorProveedor> {
    cargar_configuracion_emision(pool, empresa_id, usuario_id)
        .await
        .map_err(|_| ErrorProveedor::NoDisponible)?
        .ok_or(ErrorProveedor::ConfiguracionIncompleta(
            "empresa no encontrada",
        ))
}

fn exigir_token_matias(
    config: &crate::configuracion_emision::ConfiguracionEmision,
) -> Result<(), ErrorProveedor> {
    if config.tiene_token_matias {
        Ok(())
    } else {
        Err(ErrorProveedor::TokenFaltante)
    }
}

fn armar_cliente(
    fabrica: &FabricaProveedorMatias,
    empresa_id: Uuid,
    config: &crate::configuracion_emision::ConfiguracionEmision,
    token: TokenMatias,
) -> Result<ClienteMatias, ErrorProveedor> {
    ClienteMatias::nuevo(
        config.ambiente,
        empresa_id,
        token,
        config.matias_client_uuid.clone(),
        fabrica.limitador.clone(),
        Arc::clone(&fabrica.catalogos),
        fabrica.url_produccion.as_deref(),
    )
}

fn log_proveedor_listo(
    empresa_id: Uuid,
    config: &crate::configuracion_emision::ConfiguracionEmision,
) {
    tracing::info!(
        operacion = "fabrica_proveedor_matias",
        empresa_id = %empresa_id,
        ambiente = config.ambiente.como_db(),
        "proveedor de facturación listo para empresa"
    );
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
