use async_trait::async_trait;
use chrono::NaiveDate;
use coral_domain::{Ambiente, ContextoTenant, TipoSecreto};
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::db::iniciar_tx_tenant;
use crate::error::InfraError;
use crate::facturacion::DisponibilidadCasaSoftware;

#[async_trait]
pub trait RepositorioConfiguracionEmision: Send + Sync {
    async fn cargar(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
    ) -> Result<Option<ConfiguracionEmision>, InfraError>;
}

#[derive(Clone)]
pub struct PostgresRepositorioConfiguracionEmision {
    pool: PgPool,
    casa_software: DisponibilidadCasaSoftware,
}

impl PostgresRepositorioConfiguracionEmision {
    pub fn nuevo(pool: PgPool) -> Self {
        Self {
            pool,
            casa_software: DisponibilidadCasaSoftware::default(),
        }
    }

    pub fn con_casa_software(mut self, casa_software: DisponibilidadCasaSoftware) -> Self {
        self.casa_software = casa_software;
        self
    }
}

#[async_trait]
impl RepositorioConfiguracionEmision for PostgresRepositorioConfiguracionEmision {
    async fn cargar(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
    ) -> Result<Option<ConfiguracionEmision>, InfraError> {
        let config = cargar_configuracion_emision(&self.pool, empresa_id, usuario_id).await?;
        Ok(config.map(|config| config.con_casa_software(self.casa_software)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolucionEmpresa {
    pub numero: String,
    pub prefijo: String,
    pub rango_desde: i64,
    pub rango_hasta: i64,
    pub fecha_desde: NaiveDate,
    pub fecha_hasta: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfiguracionEmision {
    pub empresa_id: Uuid,
    pub nit: String,
    pub dv: String,
    pub razon_social: String,
    pub ambiente: Ambiente,
    pub matias_client_uuid: Option<String>,
    pub resolucion: Option<ResolucionEmpresa>,
    pub resolucion_nota_credito: Option<ResolucionEmpresa>,
    pub resolucion_nota_debito: Option<ResolucionEmpresa>,
    pub tiene_token_matias: bool,
    pub modo_casa_software: bool,
    pub casa_software_disponible: bool,
}

impl ConfiguracionEmision {
    pub fn con_casa_software(mut self, disponibilidad: DisponibilidadCasaSoftware) -> Self {
        self.casa_software_disponible = disponibilidad.para(self.ambiente);
        self
    }

    pub fn casa_software_conectada(&self) -> bool {
        self.modo_casa_software
            && self.casa_software_disponible
            && self.matias_client_uuid.is_some()
    }

    pub fn tiene_conexion_matias(&self) -> bool {
        self.tiene_token_matias || self.casa_software_conectada()
    }
}

pub async fn cargar_configuracion_emision(
    pool: &PgPool,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<Option<ConfiguracionEmision>, InfraError> {
    let contexto = ContextoTenant::empresa_y_usuario(empresa_id, usuario_id);
    let mut tx = iniciar_tx_tenant(pool, contexto).await?;
    let fila = consultar_empresa_emision(&mut tx, empresa_id).await?;
    tx.commit().await?;
    let Some(fila) = fila else {
        log_empresa_emision_ausente(empresa_id);
        return Ok(None);
    };
    let config = mapear_configuracion(empresa_id, &fila)?;
    log_config_emision_cargada(empresa_id, &config);
    Ok(Some(config))
}

async fn consultar_empresa_emision(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    empresa_id: Uuid,
) -> Result<Option<sqlx::postgres::PgRow>, InfraError> {
    sqlx::query(
        "SELECT e.nit, e.dv, e.razon_social, e.ambiente, e.matias_client_uuid, e.matias_conexion_modo,
                e.matias_aprovisionamiento_estado,
                e.resolucion_numero, e.resolucion_prefijo,
                e.resolucion_rango_desde, e.resolucion_rango_hasta,
                e.resolucion_fecha_desde, e.resolucion_fecha_hasta,
                e.resolucion_nc_numero, e.resolucion_nc_prefijo,
                e.resolucion_nc_rango_desde, e.resolucion_nc_rango_hasta,
                e.resolucion_nc_fecha_desde, e.resolucion_nc_fecha_hasta,
                e.resolucion_nd_numero, e.resolucion_nd_prefijo,
                e.resolucion_nd_rango_desde, e.resolucion_nd_rango_hasta,
                e.resolucion_nd_fecha_desde, e.resolucion_nd_fecha_hasta,
                EXISTS (
                    SELECT 1 FROM secretos_empresa s
                    WHERE s.empresa_id = e.id AND s.tipo = $2
                ) AS tiene_token_matias
         FROM empresas e
         WHERE e.id = $1",
    )
    .bind(empresa_id)
    .bind(TipoSecreto::MatiasToken.como_str())
    .fetch_optional(&mut **tx)
    .await
    .map_err(|err| log_error_config_emision(empresa_id, err))
}

fn log_error_config_emision(empresa_id: Uuid, err: sqlx::Error) -> InfraError {
    tracing::error!(
        operacion = "cargar_configuracion_emision",
        empresa_id = %empresa_id,
        error = %err,
        "error al cargar configuracion de emision"
    );
    InfraError::from(err)
}

fn log_empresa_emision_ausente(empresa_id: Uuid) {
    tracing::warn!(
        operacion = "cargar_configuracion_emision",
        empresa_id = %empresa_id,
        "empresa no encontrada"
    );
}

fn log_config_emision_cargada(empresa_id: Uuid, config: &ConfiguracionEmision) {
    tracing::info!(
        operacion = "cargar_configuracion_emision",
        empresa_id = %empresa_id,
        tiene_resolucion = config.resolucion.is_some(),
        tiene_resolucion_nota_credito = config.resolucion_nota_credito.is_some(),
        tiene_resolucion_nota_debito = config.resolucion_nota_debito.is_some(),
        tiene_token_matias = config.tiene_token_matias,
        "configuracion de emision cargada"
    );
}

fn mapear_configuracion(
    empresa_id: Uuid,
    fila: &sqlx::postgres::PgRow,
) -> Result<ConfiguracionEmision, InfraError> {
    let ambiente_db: String = fila.try_get("ambiente")?;
    let matias_uuid: Option<Uuid> = fila.try_get("matias_client_uuid")?;
    let resolucion = leer_resolucion(fila)?;
    let resolucion_nota_credito = leer_resolucion_nota_credito(fila)?;
    let resolucion_nota_debito = leer_resolucion_nota_debito(fila)?;
    Ok(ConfiguracionEmision {
        empresa_id,
        nit: fila.try_get("nit")?,
        dv: fila.try_get("dv")?,
        razon_social: fila.try_get("razon_social")?,
        ambiente: Ambiente::desde_db(&ambiente_db)?,
        matias_client_uuid: matias_uuid.map(|id| id.to_string()),
        resolucion,
        resolucion_nota_credito,
        resolucion_nota_debito,
        tiene_token_matias: fila.try_get("tiene_token_matias")?,
        modo_casa_software: fila.try_get::<String, _>("matias_conexion_modo")? == "casa_software"
            && fila.try_get::<String, _>("matias_aprovisionamiento_estado")? == "conectado",
        casa_software_disponible: false,
    })
}

fn leer_resolucion(fila: &sqlx::postgres::PgRow) -> Result<Option<ResolucionEmpresa>, InfraError> {
    let campos = campos_resolucion_fila(fila)?;
    Ok(resolucion_desde_campos(campos))
}

fn leer_resolucion_nota_credito(
    fila: &sqlx::postgres::PgRow,
) -> Result<Option<ResolucionEmpresa>, InfraError> {
    let campos = CamposResolucion {
        numero: fila.try_get("resolucion_nc_numero")?,
        prefijo: fila.try_get("resolucion_nc_prefijo")?,
        rango_desde: fila.try_get("resolucion_nc_rango_desde")?,
        rango_hasta: fila.try_get("resolucion_nc_rango_hasta")?,
        fecha_desde: fila.try_get("resolucion_nc_fecha_desde")?,
        fecha_hasta: fila.try_get("resolucion_nc_fecha_hasta")?,
    };
    Ok(resolucion_desde_campos(campos))
}

fn leer_resolucion_nota_debito(
    fila: &sqlx::postgres::PgRow,
) -> Result<Option<ResolucionEmpresa>, InfraError> {
    let campos = CamposResolucion {
        numero: fila.try_get("resolucion_nd_numero")?,
        prefijo: fila.try_get("resolucion_nd_prefijo")?,
        rango_desde: fila.try_get("resolucion_nd_rango_desde")?,
        rango_hasta: fila.try_get("resolucion_nd_rango_hasta")?,
        fecha_desde: fila.try_get("resolucion_nd_fecha_desde")?,
        fecha_hasta: fila.try_get("resolucion_nd_fecha_hasta")?,
    };
    Ok(resolucion_desde_campos(campos))
}

struct CamposResolucion {
    numero: Option<String>,
    prefijo: Option<String>,
    rango_desde: Option<i64>,
    rango_hasta: Option<i64>,
    fecha_desde: Option<NaiveDate>,
    fecha_hasta: Option<NaiveDate>,
}

fn campos_resolucion_fila(fila: &sqlx::postgres::PgRow) -> Result<CamposResolucion, InfraError> {
    Ok(CamposResolucion {
        numero: fila.try_get("resolucion_numero")?,
        prefijo: fila.try_get("resolucion_prefijo")?,
        rango_desde: fila.try_get("resolucion_rango_desde")?,
        rango_hasta: fila.try_get("resolucion_rango_hasta")?,
        fecha_desde: fila.try_get("resolucion_fecha_desde")?,
        fecha_hasta: fila.try_get("resolucion_fecha_hasta")?,
    })
}

fn resolucion_desde_campos(campos: CamposResolucion) -> Option<ResolucionEmpresa> {
    match (
        campos.numero,
        campos.prefijo,
        campos.rango_desde,
        campos.rango_hasta,
        campos.fecha_desde,
        campos.fecha_hasta,
    ) {
        (Some(n), Some(p), Some(a), Some(b), Some(c), Some(d))
            if !n.is_empty() && !p.is_empty() =>
        {
            Some(ResolucionEmpresa {
                numero: n,
                prefijo: p,
                rango_desde: a,
                rango_hasta: b,
                fecha_desde: c,
                fecha_hasta: d,
            })
        }
        _ => None,
    }
}
