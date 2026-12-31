use serde_json::Value;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::ErrorAdministracion;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoActor {
    Usuario,
    SuperAdmin,
}

impl TipoActor {
    fn como_str(self) -> &'static str {
        match self {
            Self::Usuario => "usuario",
            Self::SuperAdmin => "super_admin",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccionAuditada {
    EmpresaCreada,
    EmpresaActualizada,
    UsuarioAgregado,
    UsuarioActualizado,
    TokenGuardado,
    TokenReemplazado,
    TokenEliminado,
    TokenEliminacionBloqueada,
    TokenCambioBloqueado,
    AprovisionamientoMatias,
    LogoConsultado,
    LogoGuardado,
    LogoReemplazado,
    LogoEliminado,
    FacturaLiberada,
    PlataformaEmpresasListadas,
    PlataformaEmpresaConsultada,
}

impl AccionAuditada {
    pub fn como_str(self) -> &'static str {
        match self {
            Self::EmpresaCreada => "empresa.creada",
            Self::EmpresaActualizada => "empresa.actualizada",
            Self::UsuarioAgregado => "usuario.agregado",
            Self::UsuarioActualizado => "usuario.actualizado",
            Self::TokenGuardado => "token.guardado",
            Self::TokenReemplazado => "token.reemplazado",
            Self::TokenEliminado => "token.eliminado",
            Self::TokenEliminacionBloqueada => "token.eliminacion_bloqueada",
            Self::TokenCambioBloqueado => "token.cambio_bloqueado",
            Self::AprovisionamientoMatias => "matias.aprovisionamiento",
            Self::LogoConsultado => "logo.consultado",
            Self::LogoGuardado => "logo.guardado",
            Self::LogoReemplazado => "logo.reemplazado",
            Self::LogoEliminado => "logo.eliminado",
            Self::FacturaLiberada => "factura.liberada",
            Self::PlataformaEmpresasListadas => "plataforma.empresas_listadas",
            Self::PlataformaEmpresaConsultada => "plataforma.empresa_consultada",
        }
    }
}

pub(super) struct Registro {
    pub empresa_id: Uuid,
    pub actor_id: Uuid,
    pub actor: TipoActor,
    pub accion: AccionAuditada,
    pub detalle: Value,
}

pub(super) async fn registrar(
    tx: &mut Transaction<'_, Postgres>,
    registro: Registro,
) -> Result<(), ErrorAdministracion> {
    sqlx::query(
        "INSERT INTO auditoria (empresa_id, actor_id, actor_tipo, accion, detalle)
         VALUES ($1, $2, $3, $4, $5::jsonb)",
    )
    .bind(registro.empresa_id)
    .bind(registro.actor_id)
    .bind(registro.actor.como_str())
    .bind(registro.accion.como_str())
    .bind(registro.detalle.to_string())
    .execute(&mut **tx)
    .await?;
    tracing::info!(
        operacion = "auditoria",
        empresa_id = %registro.empresa_id,
        actor_id = %registro.actor_id,
        actor_tipo = registro.actor.como_str(),
        accion = registro.accion.como_str(),
        "accion auditada"
    );
    Ok(())
}

pub(crate) async fn registrar_liberacion_en_auditoria(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
    actor_id: Uuid,
    detalle: Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO auditoria (empresa_id, actor_id, actor_tipo, accion, detalle)
         VALUES ($1, $2, $3, $4, $5::jsonb)",
    )
    .bind(empresa_id)
    .bind(actor_id)
    .bind(TipoActor::Usuario.como_str())
    .bind(AccionAuditada::FacturaLiberada.como_str())
    .bind(detalle.to_string())
    .execute(&mut **tx)
    .await?;
    tracing::info!(
        operacion = "auditoria",
        empresa_id = %empresa_id,
        actor_id = %actor_id,
        accion = AccionAuditada::FacturaLiberada.como_str(),
        "accion auditada"
    );
    Ok(())
}
