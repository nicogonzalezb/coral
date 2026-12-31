use chrono::{DateTime, Utc};
use coral_domain::logo::{Logo, TipoLogo};
use serde_json::json;
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use super::auditoria::{registrar, AccionAuditada, Registro, TipoActor};
use super::{ErrorAdministracion, RepositorioAdministracion};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogoGuardado {
    pub tipo: TipoLogo,
    pub tamano: usize,
    pub actualizado_en: DateTime<Utc>,
}

impl RepositorioAdministracion {
    pub async fn guardar_logo(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
        logo: &Logo,
    ) -> Result<LogoGuardado, ErrorAdministracion> {
        let mut tx = self.iniciar_cambio_como_admin(empresa_id, actor_id).await?;
        let accion = if tiene_logo(&mut tx, empresa_id).await? {
            AccionAuditada::LogoReemplazado
        } else {
            AccionAuditada::LogoGuardado
        };
        let actualizado_en = escribir_logo(&mut tx, empresa_id, logo).await?;
        let mime = logo.tipo().como_mime();
        let registro = Registro {
            empresa_id,
            actor_id,
            actor: TipoActor::Usuario,
            accion,
            detalle: json!({ "mime_type": mime, "size_bytes": logo.tamano() }),
        };
        registrar(&mut tx, registro).await?;
        tx.commit().await?;
        tracing::info!(
            operacion = "guardar_logo",
            empresa_id = %empresa_id,
            tipo_mime = mime,
            tamano_bytes = logo.tamano(),
            "logo de empresa guardado"
        );
        Ok(LogoGuardado {
            tipo: logo.tipo(),
            tamano: logo.tamano(),
            actualizado_en,
        })
    }

    pub async fn obtener_logo(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
    ) -> Result<Logo, ErrorAdministracion> {
        let mut tx = self.iniciar_como_admin(empresa_id, actor_id).await?;
        let contenido: Option<Vec<u8>> =
            sqlx::query_scalar("SELECT contenido FROM logos_empresa WHERE empresa_id = $1")
                .bind(empresa_id)
                .fetch_optional(&mut *tx)
                .await?;
        let Some(contenido) = contenido else {
            tracing::info!(
                operacion = "consultar_logo",
                empresa_id = %empresa_id,
                actor_id = %actor_id,
                existia = false,
                "la empresa no tiene logo"
            );
            return Err(ErrorAdministracion::LogoNoEncontrado);
        };
        let logo =
            Logo::desde_almacen(contenido).map_err(ErrorAdministracion::LogoAlmacenadoInvalido)?;
        let registro = Registro {
            empresa_id,
            actor_id,
            actor: TipoActor::Usuario,
            accion: AccionAuditada::LogoConsultado,
            detalle: json!({
                "mime_type": logo.tipo().como_mime(),
                "size_bytes": logo.tamano(),
            }),
        };
        registrar(&mut tx, registro).await?;
        tx.commit().await?;
        tracing::info!(
            operacion = "consultar_logo",
            empresa_id = %empresa_id,
            existia = true,
            tipo_mime = logo.tipo().como_mime(),
            tamano_bytes = logo.tamano(),
            "logo de empresa consultado"
        );
        Ok(logo)
    }

    pub async fn eliminar_logo(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
    ) -> Result<(), ErrorAdministracion> {
        let mut tx = self.iniciar_cambio_como_admin(empresa_id, actor_id).await?;
        let eliminado = sqlx::query(
            "DELETE FROM logos_empresa WHERE empresa_id = $1
             RETURNING tipo_mime, octet_length(contenido) AS tamano",
        )
        .bind(empresa_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(fila) = eliminado else {
            tx.commit().await?;
            tracing::info!(
                operacion = "eliminar_logo",
                empresa_id = %empresa_id,
                existia = false,
                "la empresa no tenia logo para eliminar"
            );
            return Ok(());
        };
        let mime: String = fila.try_get("tipo_mime")?;
        let tamano: i32 = fila.try_get("tamano")?;
        let registro = Registro {
            empresa_id,
            actor_id,
            actor: TipoActor::Usuario,
            accion: AccionAuditada::LogoEliminado,
            detalle: json!({ "mime_type": mime, "size_bytes": tamano }),
        };
        registrar(&mut tx, registro).await?;
        tx.commit().await?;
        tracing::info!(
            operacion = "eliminar_logo",
            empresa_id = %empresa_id,
            existia = true,
            tipo_mime = mime,
            tamano_bytes = tamano,
            "logo de empresa eliminado"
        );
        Ok(())
    }
}

async fn tiene_logo(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
) -> Result<bool, ErrorAdministracion> {
    let existe =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM logos_empresa WHERE empresa_id = $1)")
            .bind(empresa_id)
            .fetch_one(&mut **tx)
            .await?;
    Ok(existe)
}

async fn escribir_logo(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
    logo: &Logo,
) -> Result<DateTime<Utc>, ErrorAdministracion> {
    let actualizado_en = sqlx::query_scalar(
        "INSERT INTO logos_empresa (empresa_id, tipo_mime, contenido)
         VALUES ($1, $2, $3)
         ON CONFLICT (empresa_id) DO UPDATE SET
             tipo_mime = EXCLUDED.tipo_mime,
             contenido = EXCLUDED.contenido,
             actualizado_en = now()
         RETURNING actualizado_en",
    )
    .bind(empresa_id)
    .bind(logo.tipo().como_mime())
    .bind(logo.contenido())
    .fetch_one(&mut **tx)
    .await?;
    Ok(actualizado_en)
}
