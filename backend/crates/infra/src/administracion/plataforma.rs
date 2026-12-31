use std::collections::BTreeMap;

use coral_domain::administracion::{EmpresaPlataforma, EmpresaResumen, RegistroAuditoria};
use coral_domain::ContextoTenant;
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use crate::db::iniciar_tx_tenant;

use super::auditoria::{registrar, AccionAuditada, Registro, TipoActor};
use super::empresas::leer_empresa;
use super::token::leer_estado_token;
use super::usuarios::leer_usuarios;
use super::{ErrorAdministracion, RepositorioAdministracion};

impl RepositorioAdministracion {
    pub async fn listar_empresas_plataforma(
        &self,
        actor_id: Uuid,
    ) -> Result<Vec<EmpresaResumen>, ErrorAdministracion> {
        let mut empresas = Vec::new();
        for empresa_id in self.empresas_visibles_para_plataforma(actor_id).await? {
            empresas.push(self.resumen_auditado(empresa_id, actor_id).await?);
        }
        Ok(empresas)
    }

    pub async fn consultar_empresa_plataforma(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
    ) -> Result<EmpresaPlataforma, ErrorAdministracion> {
        self.empresas_visibles_para_plataforma(actor_id).await?;
        let contexto = ContextoTenant::empresa_y_usuario(empresa_id, actor_id);
        let mut tx = iniciar_tx_tenant(&self.pool, contexto).await?;
        let company = leer_empresa(&mut tx, empresa_id).await?;
        let accion = AccionAuditada::PlataformaEmpresaConsultada;
        registrar(&mut tx, acceso(empresa_id, actor_id, accion)).await?;
        let vista = EmpresaPlataforma {
            company,
            users: leer_usuarios(&mut tx, empresa_id).await?,
            matias_token: leer_estado_token(&mut tx, empresa_id, self.casa_software).await?,
            invoices_by_status: contar_facturas(&mut tx, empresa_id).await?,
            audit: leer_auditoria(&mut tx, empresa_id).await?,
        };
        tx.commit().await?;
        Ok(vista)
    }

    async fn empresas_visibles_para_plataforma(
        &self,
        actor_id: Uuid,
    ) -> Result<Vec<Uuid>, ErrorAdministracion> {
        let contexto = ContextoTenant::solo_usuario(actor_id);
        let mut tx = iniciar_tx_tenant(&self.pool, contexto).await?;
        let es_super_admin: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM administradores_plataforma WHERE usuario_id = $1)",
        )
        .bind(actor_id)
        .fetch_one(&mut *tx)
        .await?;
        if !es_super_admin {
            return Err(ErrorAdministracion::RolInsuficiente);
        }
        let empresas = sqlx::query_scalar("SELECT empresa_id FROM instalacion")
            .fetch_all(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(empresas)
    }

    async fn resumen_auditado(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
    ) -> Result<EmpresaResumen, ErrorAdministracion> {
        let contexto = ContextoTenant::empresa_y_usuario(empresa_id, actor_id);
        let mut tx = iniciar_tx_tenant(&self.pool, contexto).await?;
        let empresa = leer_empresa(&mut tx, empresa_id).await?;
        let accion = AccionAuditada::PlataformaEmpresasListadas;
        registrar(&mut tx, acceso(empresa_id, actor_id, accion)).await?;
        tx.commit().await?;
        Ok(EmpresaResumen {
            id: empresa.id,
            nit: empresa.datos.nit,
            dv: empresa.datos.dv,
            legal_name: empresa.datos.legal_name,
            environment: empresa.datos.environment,
        })
    }
}

fn acceso(empresa_id: Uuid, actor_id: Uuid, accion: AccionAuditada) -> Registro {
    Registro {
        empresa_id,
        actor_id,
        actor: TipoActor::SuperAdmin,
        accion,
        detalle: json!({}),
    }
}

async fn contar_facturas(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
) -> Result<BTreeMap<String, i64>, ErrorAdministracion> {
    let filas = sqlx::query(
        "SELECT estado, count(*) AS cantidad FROM facturas
         WHERE empresa_id = $1 GROUP BY estado",
    )
    .bind(empresa_id)
    .fetch_all(&mut **tx)
    .await?;
    let mut conteo = BTreeMap::new();
    for fila in filas {
        conteo.insert(fila.try_get("estado")?, fila.try_get("cantidad")?);
    }
    Ok(conteo)
}

async fn leer_auditoria(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
) -> Result<Vec<RegistroAuditoria>, ErrorAdministracion> {
    sqlx::query(
        "SELECT actor_id, actor_tipo, accion, detalle::text AS detalle, created_at
         FROM auditoria WHERE empresa_id = $1
         ORDER BY created_at DESC LIMIT 50",
    )
    .bind(empresa_id)
    .fetch_all(&mut **tx)
    .await?
    .iter()
    .map(mapear_auditoria)
    .collect()
}

fn mapear_auditoria(fila: &PgRow) -> Result<RegistroAuditoria, ErrorAdministracion> {
    let detalle: String = fila.try_get("detalle")?;
    Ok(RegistroAuditoria {
        actor_id: fila.try_get("actor_id")?,
        actor_type: fila.try_get("actor_tipo")?,
        action: fila.try_get("accion")?,
        detail: serde_json::from_str(&detalle).unwrap_or_default(),
        created_at: fila.try_get("created_at")?,
    })
}
