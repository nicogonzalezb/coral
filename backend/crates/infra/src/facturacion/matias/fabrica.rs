use std::sync::Arc;

use async_trait::async_trait;
use coral_domain::{Ambiente, TipoSecreto};
use sqlx::PgPool;
use uuid::Uuid;
use zeroize::Zeroize;

use crate::configuracion_emision::{cargar_configuracion_emision, ConfiguracionEmision};
use crate::secretos::AlmacenSecretosPostgres;

use super::super::{
    ErrorProveedor, FabricaProveedor, ProveedorFacturacion, RegimenContable, TokenCandidato,
};
use super::cache_catalogo::CacheCatalogosMatias;
use super::cliente::ClienteMatias;

use super::casa_software::AdaptadorCasaSoftware;
use super::credenciales_plataforma::CredencialesCasaSoftware;
use super::limite::LimitadorMatias;
use super::regimenes_contables::ClienteCatalogosPublicosMatias;
use super::token::TokenMatias;

const ENV_URL_PRODUCCION: &str = "CORAL_MATIAS_URL_PRODUCCION";

#[derive(Clone)]
pub(super) struct ConexionMatias {
    limitador: LimitadorMatias,
    catalogos: Arc<tokio::sync::Mutex<CacheCatalogosMatias>>,
    url_produccion: Option<String>,
    #[cfg(any(test, feature = "pruebas"))]
    pruebas: Option<(String, std::time::Duration)>,
}

impl ConexionMatias {
    pub(super) fn cliente(
        &self,
        ambiente: Ambiente,
        empresa_id: Uuid,
        token: TokenMatias,
        client_uuid: Option<String>,
    ) -> Result<ClienteMatias, ErrorProveedor> {
        #[cfg(any(test, feature = "pruebas"))]
        if let Some((url, timeout)) = &self.pruebas {
            return ClienteMatias::nuevo(
                Ambiente::Habilitacion,
                empresa_id,
                token,
                client_uuid,
                self.limitador.clone(),
                Arc::clone(&self.catalogos),
                None,
            )?
            .con_base_para_pruebas(url, *timeout)
            .map(|cliente| cliente.con_ambiente_para_pruebas(ambiente));
        }
        ClienteMatias::nuevo(
            ambiente,
            empresa_id,
            token,
            client_uuid,
            self.limitador.clone(),
            Arc::clone(&self.catalogos),
            self.url_produccion.as_deref(),
        )
    }

    pub(super) fn cliente_catalogos_publicos(
        &self,
        ambiente: Ambiente,
    ) -> Result<ClienteCatalogosPublicosMatias, ErrorProveedor> {
        #[cfg(any(test, feature = "pruebas"))]
        if let Some((url, timeout)) = &self.pruebas {
            return ClienteCatalogosPublicosMatias::con_url_para_pruebas(
                url,
                ambiente,
                self.limitador.clone(),
                Arc::clone(&self.catalogos),
                *timeout,
            );
        }
        ClienteCatalogosPublicosMatias::nuevo(
            ambiente,
            self.limitador.clone(),
            Arc::clone(&self.catalogos),
            self.url_produccion.as_deref(),
        )
    }
}

pub struct FabricaProveedorMatias {
    pool: PgPool,
    almacen: AlmacenSecretosPostgres,
    conexion: ConexionMatias,
    casa_software: Arc<CredencialesCasaSoftware>,
}

impl FabricaProveedorMatias {
    pub fn nuevo(pool: PgPool, almacen: AlmacenSecretosPostgres) -> Self {
        Self {
            pool,
            almacen,
            conexion: ConexionMatias {
                limitador: LimitadorMatias::nuevo(),
                catalogos: Arc::new(tokio::sync::Mutex::new(CacheCatalogosMatias::default())),
                url_produccion: std::env::var(ENV_URL_PRODUCCION).ok(),
                #[cfg(any(test, feature = "pruebas"))]
                pruebas: None,
            },
            casa_software: Arc::new(CredencialesCasaSoftware::default()),
        }
    }

    pub fn con_casa_software(mut self, credenciales: CredencialesCasaSoftware) -> Self {
        self.casa_software = Arc::new(credenciales);
        self
    }

    #[cfg(any(test, feature = "pruebas"))]
    pub fn con_url_para_pruebas(mut self, url: &str, timeout: std::time::Duration) -> Self {
        self.conexion.pruebas = Some((url.to_owned(), timeout));
        self
    }

    pub fn aprovisionador(&self) -> AdaptadorCasaSoftware {
        AdaptadorCasaSoftware::nuevo(Arc::clone(&self.casa_software), self.conexion.clone())
    }

    async fn token_para(
        &self,
        empresa_id: Uuid,
        config: &ConfiguracionEmision,
    ) -> Result<TokenMatias, ErrorProveedor> {
        if config.tiene_token_matias {
            return leer_token(&self.almacen, empresa_id).await;
        }
        if !config.casa_software_conectada() {
            return Err(ErrorProveedor::TokenFaltante);
        }
        self.casa_software
            .para(config.ambiente)
            .map(|credencial| credencial.token.clone())
            .ok_or(ErrorProveedor::TokenFaltante)
    }
}

#[async_trait]
impl FabricaProveedor for FabricaProveedorMatias {
    async fn para_empresa(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
    ) -> Result<Arc<dyn ProveedorFacturacion>, ErrorProveedor> {
        let config = config_empresa(&self.pool, empresa_id, usuario_id)
            .await?
            .con_casa_software(self.casa_software.disponibilidad());
        let token = self.token_para(empresa_id, &config).await?;
        let cliente = self.conexion.cliente(
            config.ambiente,
            empresa_id,
            token,
            config.matias_client_uuid.clone(),
        )?;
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
        let cliente = self.conexion.cliente(
            candidato.ambiente,
            candidato.empresa_id,
            token,
            candidato.client_uuid,
        )?;
        Ok(Arc::new(cliente))
    }

    async fn consultar_regimenes_contables(
        &self,
        ambiente: Ambiente,
    ) -> Result<Vec<RegimenContable>, ErrorProveedor> {
        let cliente = self.conexion.cliente_catalogos_publicos(ambiente)?;
        cliente.consultar_regimenes_contables().await
    }
}

async fn config_empresa(
    pool: &PgPool,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<ConfiguracionEmision, ErrorProveedor> {
    cargar_configuracion_emision(pool, empresa_id, usuario_id)
        .await
        .map_err(|_| ErrorProveedor::NoDisponible)?
        .ok_or(ErrorProveedor::ConfiguracionIncompleta(
            "empresa no encontrada",
        ))
}

fn log_proveedor_listo(empresa_id: Uuid, config: &ConfiguracionEmision) {
    tracing::info!(
        operacion = "fabrica_proveedor_matias",
        empresa_id = %empresa_id,
        ambiente = config.ambiente.como_db(),
        casa_software = !config.tiene_token_matias,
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
