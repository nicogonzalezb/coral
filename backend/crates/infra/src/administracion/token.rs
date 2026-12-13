use chrono::{DateTime, Utc};
use coral_domain::administracion::{AmbientePublico, EstadoToken, NuevoToken};
use coral_domain::TipoSecreto;
use serde_json::json;
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use super::auditoria::{registrar, AccionAuditada, Registro, TipoActor};
use super::empresas::leer_empresa;
use super::{ErrorAdministracion, RepositorioAdministracion};

impl RepositorioAdministracion {
    pub async fn estado_token(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
    ) -> Result<EstadoToken, ErrorAdministracion> {
        let mut tx = self.iniciar_como_admin(empresa_id, actor_id).await?;
        let estado = leer_estado_token(&mut tx, empresa_id).await?;
        tx.commit().await?;
        Ok(estado)
    }

    pub async fn guardar_token(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
        nuevo: NuevoToken,
    ) -> Result<EstadoToken, ErrorAdministracion> {
        let mut tx = self.iniciar_cambio_como_admin(empresa_id, actor_id).await?;
        let ambiente = leer_empresa(&mut tx, empresa_id).await?.datos.environment;
        if ambiente != nuevo.environment {
            return Err(ErrorAdministracion::AmbienteTokenDistinto);
        }
        let accion = if leer_estado_token(&mut tx, empresa_id).await?.configured {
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
        registrar(
            &mut tx,
            registro_token(empresa_id, actor_id, accion, ambiente),
        )
        .await?;
        let estado = leer_estado_token(&mut tx, empresa_id).await?;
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
        let eliminados =
            sqlx::query("DELETE FROM secretos_empresa WHERE empresa_id = $1 AND tipo = $2")
                .bind(empresa_id)
                .bind(TipoSecreto::MatiasToken.como_str())
                .execute(&mut *tx)
                .await?
                .rows_affected();
        if eliminados > 0 {
            let accion = AccionAuditada::TokenEliminado;
            registrar(
                &mut tx,
                registro_token(empresa_id, actor_id, accion, ambiente),
            )
            .await?;
        }
        tx.commit().await?;
        Ok(EstadoToken::sin_token())
    }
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

pub(super) async fn leer_estado_token(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
) -> Result<EstadoToken, ErrorAdministracion> {
    let fila = sqlx::query(
        "SELECT s.updated_at, e.ambiente
         FROM secretos_empresa s JOIN empresas e ON e.id = s.empresa_id
         WHERE s.empresa_id = $1 AND s.tipo = $2",
    )
    .bind(empresa_id)
    .bind(TipoSecreto::MatiasToken.como_str())
    .fetch_optional(&mut **tx)
    .await?;
    let Some(fila) = fila else {
        return Ok(EstadoToken::sin_token());
    };
    let ambiente: String = fila.try_get("ambiente")?;
    let ambiente =
        coral_domain::Ambiente::desde_db(&ambiente).map_err(crate::error::InfraError::Dominio)?;
    let actualizado: DateTime<Utc> = fila.try_get("updated_at")?;
    Ok(EstadoToken::configurado(ambiente.into(), actualizado))
}
