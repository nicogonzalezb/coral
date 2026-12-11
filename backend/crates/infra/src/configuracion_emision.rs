use chrono::NaiveDate;
use coral_domain::{Ambiente, ContextoTenant, TipoSecreto};
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::db::iniciar_tx_tenant;
use crate::error::InfraError;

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
    pub tiene_token_matias: bool,
}

pub async fn cargar_configuracion_emision(
    pool: &PgPool,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<Option<ConfiguracionEmision>, InfraError> {
    let contexto = ContextoTenant::empresa_y_usuario(empresa_id, usuario_id);
    let mut tx = iniciar_tx_tenant(pool, contexto).await?;
    let fila = sqlx::query(
        "SELECT e.nit, e.dv, e.razon_social, e.ambiente, e.matias_client_uuid,
                e.resolucion_numero, e.resolucion_prefijo,
                e.resolucion_rango_desde, e.resolucion_rango_hasta,
                e.resolucion_fecha_desde, e.resolucion_fecha_hasta,
                EXISTS (
                    SELECT 1 FROM secretos_empresa s
                    WHERE s.empresa_id = e.id AND s.tipo = $2
                ) AS tiene_token_matias
         FROM empresas e
         WHERE e.id = $1",
    )
    .bind(empresa_id)
    .bind(TipoSecreto::MatiasToken.como_str())
    .fetch_optional(&mut *tx)
    .await
    .map_err(|err| {
        tracing::error!(
            operacion = "cargar_configuracion_emision",
            empresa_id = %empresa_id,
            error = %err,
            "error al cargar configuracion de emision"
        );
        InfraError::from(err)
    })?;
    tx.commit().await?;
    let Some(fila) = fila else {
        tracing::warn!(
            operacion = "cargar_configuracion_emision",
            empresa_id = %empresa_id,
            "empresa no encontrada"
        );
        return Ok(None);
    };
    let config = mapear_configuracion(empresa_id, &fila)?;
    tracing::info!(
        operacion = "cargar_configuracion_emision",
        empresa_id = %empresa_id,
        tiene_resolucion = config.resolucion.is_some(),
        tiene_token_matias = config.tiene_token_matias,
        "configuracion de emision cargada"
    );
    Ok(Some(config))
}

fn mapear_configuracion(
    empresa_id: Uuid,
    fila: &sqlx::postgres::PgRow,
) -> Result<ConfiguracionEmision, InfraError> {
    let ambiente_db: String = fila.try_get("ambiente")?;
    let matias_uuid: Option<Uuid> = fila.try_get("matias_client_uuid")?;
    let resolucion = leer_resolucion(fila)?;
    Ok(ConfiguracionEmision {
        empresa_id,
        nit: fila.try_get("nit")?,
        dv: fila.try_get("dv")?,
        razon_social: fila.try_get("razon_social")?,
        ambiente: Ambiente::desde_db(&ambiente_db)?,
        matias_client_uuid: matias_uuid.map(|id| id.to_string()),
        resolucion,
        tiene_token_matias: fila.try_get("tiene_token_matias")?,
    })
}

fn leer_resolucion(fila: &sqlx::postgres::PgRow) -> Result<Option<ResolucionEmpresa>, InfraError> {
    let numero: Option<String> = fila.try_get("resolucion_numero")?;
    let prefijo: Option<String> = fila.try_get("resolucion_prefijo")?;
    let rango_desde: Option<i64> = fila.try_get("resolucion_rango_desde")?;
    let rango_hasta: Option<i64> = fila.try_get("resolucion_rango_hasta")?;
    let fecha_desde: Option<NaiveDate> = fila.try_get("resolucion_fecha_desde")?;
    let fecha_hasta: Option<NaiveDate> = fila.try_get("resolucion_fecha_hasta")?;
    Ok(
        match (
            numero,
            prefijo,
            rango_desde,
            rango_hasta,
            fecha_desde,
            fecha_hasta,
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
        },
    )
}
