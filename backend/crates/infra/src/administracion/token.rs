use chrono::{DateTime, Utc};
use coral_domain::administracion::{
    AmbientePublico, EstadoAprovisionamiento, EstadoToken, ModoConexion, NuevoToken,
};
use coral_domain::{Ambiente, TipoSecreto};
use serde_json::json;
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use crate::error::InfraError;
use crate::facturacion::DisponibilidadCasaSoftware;

use super::auditoria::{registrar, AccionAuditada, Registro, TipoActor};
use super::emisiones::{contar_facturas_en_curso, invalidar_emisiones_en_preparacion};
use super::empresas::leer_empresa;
use super::{ErrorAdministracion, RepositorioAdministracion};

impl RepositorioAdministracion {
    pub async fn estado_token(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
    ) -> Result<EstadoToken, ErrorAdministracion> {
        let mut tx = self.iniciar_como_admin(empresa_id, actor_id).await?;
        let estado = leer_estado_token(&mut tx, empresa_id, self.casa_software).await?;
        tx.commit().await?;
        Ok(estado)
    }

    pub async fn guardar_token(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
        nuevo: NuevoToken,
        titular_verificado: Option<String>,
    ) -> Result<EstadoToken, ErrorAdministracion> {
        let mut tx = self.iniciar_cambio_como_admin(empresa_id, actor_id).await?;
        let empresa = leer_empresa(&mut tx, empresa_id).await?.datos;
        let ambiente = empresa.environment;
        if ambiente != nuevo.environment {
            return Err(ErrorAdministracion::AmbienteTokenDistinto);
        }
        if ambiente == AmbientePublico::Production
            && titular_verificado.as_deref() != Some(empresa.nit.as_str())
        {
            return Err(ErrorAdministracion::NitTokenDistinto);
        }
        if let Some(en_curso) = abandonar_casa_software(&mut tx, empresa_id).await? {
            let mut registro = registro_token(
                empresa_id,
                actor_id,
                AccionAuditada::TokenCambioBloqueado,
                ambiente,
            );
            registro.detalle = json!({ "environment": ambiente, "invoices_in_flight": en_curso });
            registrar(&mut tx, registro).await?;
            tx.commit().await?;
            return Err(ErrorAdministracion::FacturasEnCurso);
        }
        let accion = if tiene_token_propio(&mut tx, empresa_id).await? {
            AccionAuditada::TokenReemplazado
        } else {
            AccionAuditada::TokenGuardado
        };
        self.almacen
            .guardar_en_tx(
                &mut tx,
                empresa_id,
                TipoSecreto::MatiasToken,
                nuevo.token.exponer(),
            )
            .await?;
        invalidar_emisiones_en_preparacion(&mut tx, empresa_id).await?;
        registrar(
            &mut tx,
            registro_token(empresa_id, actor_id, accion, ambiente),
        )
        .await?;
        let estado = leer_estado_token(&mut tx, empresa_id, self.casa_software).await?;
        tx.commit().await?;
        Ok(estado)
    }

    pub async fn eliminar_token(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
    ) -> Result<EstadoToken, ErrorAdministracion> {
        let mut tx = self.iniciar_cambio_como_admin(empresa_id, actor_id).await?;
        let ambiente = leer_empresa(&mut tx, empresa_id).await?.datos.environment;
        if !tiene_token_propio(&mut tx, empresa_id).await? {
            let estado = leer_estado_token(&mut tx, empresa_id, self.casa_software).await?;
            tx.commit().await?;
            return Ok(estado);
        }
        let en_curso = contar_facturas_en_curso(&mut tx, empresa_id).await?;
        if en_curso > 0 {
            let accion = AccionAuditada::TokenEliminacionBloqueada;
            let mut registro = registro_token(empresa_id, actor_id, accion, ambiente);
            registro.detalle = json!({ "environment": ambiente, "invoices_in_flight": en_curso });
            registrar(&mut tx, registro).await?;
            tx.commit().await?;
            return Err(ErrorAdministracion::FacturasEnCurso);
        }
        borrar_secreto_matias(&mut tx, empresa_id).await?;
        invalidar_emisiones_en_preparacion(&mut tx, empresa_id).await?;
        let accion = AccionAuditada::TokenEliminado;
        registrar(
            &mut tx,
            registro_token(empresa_id, actor_id, accion, ambiente),
        )
        .await?;
        let estado = leer_estado_token(&mut tx, empresa_id, self.casa_software).await?;
        tx.commit().await?;
        Ok(estado)
    }
}

async fn abandonar_casa_software(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
) -> Result<Option<i64>, ErrorAdministracion> {
    let conexion = leer_conexion(tx, empresa_id).await?;
    if conexion.modo != ModoConexion::CasaSoftware {
        return Ok(None);
    }
    if conexion.client_uuid.is_some() {
        let en_curso = contar_facturas_en_curso(tx, empresa_id).await?;
        if en_curso > 0 {
            return Ok(Some(en_curso));
        }
    }
    sqlx::query(
        "UPDATE empresas SET matias_conexion_modo = 'manual', matias_client_uuid = NULL,
             matias_aprovisionamiento_estado = 'no_aplica',
             matias_aprovisionamiento_codigo_error = NULL,
             matias_aprovisionamiento_actualizado_en = now()
         WHERE id = $1",
    )
    .bind(empresa_id)
    .execute(&mut **tx)
    .await?;
    tracing::info!(
        operacion = "cambiar_conexion_matias",
        empresa_id = %empresa_id,
        "la empresa pasa de Casa de Software a token propio"
    );
    Ok(None)
}

async fn borrar_secreto_matias(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
) -> Result<(), ErrorAdministracion> {
    sqlx::query("DELETE FROM secretos_empresa WHERE empresa_id = $1 AND tipo = $2")
        .bind(empresa_id)
        .bind(TipoSecreto::MatiasToken.como_str())
        .execute(&mut **tx)
        .await?;
    Ok(())
}

fn registro_token(
    empresa_id: Uuid,
    actor_id: Uuid,
    accion: AccionAuditada,
    ambiente: AmbientePublico,
) -> Registro {
    Registro {
        empresa_id,
        actor_id,
        actor: TipoActor::Usuario,
        accion,
        detalle: json!({ "environment": ambiente }),
    }
}

pub(super) struct AltaPropia {
    pub nit: String,
    pub ambiente: Ambiente,
    pub correo: String,
}

impl AltaPropia {
    pub(super) fn coincide(&self, nit: &str, ambiente: Ambiente, correo: &str) -> bool {
        self.nit == nit && self.ambiente == ambiente && self.correo.eq_ignore_ascii_case(correo)
    }
}

pub(super) struct ConexionEmpresa {
    pub ambiente: Ambiente,
    pub modo: ModoConexion,
    pub estado: EstadoAprovisionamiento,
    pub codigo_error: Option<String>,
    pub client_uuid: Option<Uuid>,
    pub correo: Option<String>,
    pub actualizado_en: Option<DateTime<Utc>>,
    pub alta_propia: Option<AltaPropia>,
}

pub(super) async fn leer_conexion(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
) -> Result<ConexionEmpresa, ErrorAdministracion> {
    let fila = sqlx::query(
        "SELECT ambiente, matias_client_uuid, matias_conexion_modo,
                matias_aprovisionamiento_estado, matias_aprovisionamiento_codigo_error,
                matias_aprovisionamiento_correo, matias_aprovisionamiento_actualizado_en,
                matias_aprovisionamiento_alta_enviada_en, matias_aprovisionamiento_alta_nit,
                matias_aprovisionamiento_alta_ambiente, matias_aprovisionamiento_alta_correo
         FROM empresas WHERE id = $1",
    )
    .bind(empresa_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(ErrorAdministracion::NoEncontrado)?;
    let ambiente: String = fila.try_get("ambiente")?;
    let modo: String = fila.try_get("matias_conexion_modo")?;
    let estado: String = fila.try_get("matias_aprovisionamiento_estado")?;
    let alta_enviada_en: Option<DateTime<Utc>> =
        fila.try_get("matias_aprovisionamiento_alta_enviada_en")?;
    let alta_nit: Option<String> = fila.try_get("matias_aprovisionamiento_alta_nit")?;
    let alta_ambiente: Option<String> = fila.try_get("matias_aprovisionamiento_alta_ambiente")?;
    let alta_correo: Option<String> = fila.try_get("matias_aprovisionamiento_alta_correo")?;
    let alta_propia = match (alta_enviada_en, alta_nit, alta_ambiente, alta_correo) {
        (Some(_), Some(nit), Some(ambiente_alta), Some(correo)) => Some(AltaPropia {
            nit,
            ambiente: Ambiente::desde_db(&ambiente_alta).map_err(InfraError::Dominio)?,
            correo,
        }),
        _ => None,
    };
    Ok(ConexionEmpresa {
        ambiente: Ambiente::desde_db(&ambiente).map_err(InfraError::Dominio)?,
        modo: ModoConexion::desde_db(&modo),
        estado: EstadoAprovisionamiento::desde_db(&estado),
        codigo_error: fila.try_get("matias_aprovisionamiento_codigo_error")?,
        client_uuid: fila.try_get("matias_client_uuid")?,
        correo: fila.try_get("matias_aprovisionamiento_correo")?,
        actualizado_en: fila.try_get("matias_aprovisionamiento_actualizado_en")?,
        alta_propia,
    })
}

async fn fecha_token_propio(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
) -> Result<Option<DateTime<Utc>>, ErrorAdministracion> {
    let fila =
        sqlx::query("SELECT updated_at FROM secretos_empresa WHERE empresa_id = $1 AND tipo = $2")
            .bind(empresa_id)
            .bind(TipoSecreto::MatiasToken.como_str())
            .fetch_optional(&mut **tx)
            .await?;
    Ok(fila.map(|fila| fila.try_get("updated_at")).transpose()?)
}

pub(super) async fn tiene_token_propio(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
) -> Result<bool, ErrorAdministracion> {
    Ok(fecha_token_propio(tx, empresa_id).await?.is_some())
}

pub(super) async fn leer_estado_token(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
    casa_software: DisponibilidadCasaSoftware,
) -> Result<EstadoToken, ErrorAdministracion> {
    let conexion = leer_conexion(tx, empresa_id).await?;
    let token_propio = fecha_token_propio(tx, empresa_id).await?;
    let disponible = casa_software.para(conexion.ambiente);
    let conectada_por_plataforma = disponible
        && conexion.modo == ModoConexion::CasaSoftware
        && conexion.estado == EstadoAprovisionamiento::Conectado
        && conexion.client_uuid.is_some();
    let configured = token_propio.is_some() || conectada_por_plataforma;
    Ok(EstadoToken {
        configured,
        environment: configured.then(|| conexion.ambiente.into()),
        updated_at: token_propio.or(conexion.actualizado_en.filter(|_| conectada_por_plataforma)),
        connection_mode: conexion.modo,
        casa_software_available: disponible,
        provisioning_status: conexion.estado,
        provisioning_error_code: conexion.codigo_error,
        has_client_uuid: conexion.client_uuid.is_some(),
    })
}
