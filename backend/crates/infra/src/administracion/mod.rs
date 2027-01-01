mod aprovisionamiento;
mod auditoria;
pub(crate) use auditoria::registrar_liberacion_en_auditoria;
mod emisiones;
mod empresas;
mod logo;
mod plataforma;
mod puerto;
mod token;
mod usuarios;

use coral_domain::logo::LogoInvalido;
use coral_domain::{ContextoTenant, RolEmpresa};
use sqlx::{PgPool, Postgres, Row, Transaction};
use thiserror::Error;
use uuid::Uuid;

use crate::db::{bloquear_emisiones_de_empresa, iniciar_tx_tenant};
use crate::error::InfraError;
use crate::facturacion::DisponibilidadCasaSoftware;
use crate::secretos::AlmacenSecretosPostgres;

pub use aprovisionamiento::{InicioAprovisionamiento, Intento, ResultadoAprovisionamiento};
pub use auditoria::{AccionAuditada, TipoActor};
pub use empresas::ValidacionRegimen;
pub use logo::LogoGuardado;
pub use puerto::OperacionesAdministracion;

#[derive(Debug, Error)]
pub enum ErrorAdministracion {
    #[error("no encontrado")]
    NoEncontrado,
    #[error("el rol no permite administrar")]
    RolInsuficiente,
    #[error("la instalacion ya tiene una empresa")]
    EmpresaYaExiste,
    #[error("el NIT ya esta registrado")]
    NitEnUso,
    #[error("el NIT no se puede cambiar con facturas emitidas o en emision")]
    NitBloqueado,
    #[error("el ambiente no se puede cambiar con facturas emitidas o en emision")]
    AmbienteBloqueado,
    #[error("el usuario ya pertenece a la empresa")]
    UsuarioYaExiste,
    #[error("la empresa necesita al menos un administrador activo")]
    UltimoAdmin,
    #[error("el token no se verifico para el NIT actual de la empresa")]
    NitTokenDistinto,
    #[error("hay facturas en envio o por confirmar")]
    FacturasEnCurso,
    #[error("hay que eliminar el token antes de cambiar el ambiente")]
    TokenPresente,
    #[error("el ambiente del token no coincide con el de la empresa")]
    AmbienteTokenDistinto,
    #[error("Casa de Software no esta configurada para el ambiente de la empresa")]
    CasaSoftwareNoDisponible,
    #[error("el regimen cambia y no se valido contra el catalogo")]
    RegimenSinValidar,
    #[error("la empresa no tiene logo")]
    LogoNoEncontrado,
    #[error("el logo almacenado no es valido: {0}")]
    LogoAlmacenadoInvalido(LogoInvalido),
    #[error("la operacion se interrumpio antes de terminar")]
    TareaInterrumpida,
    #[error(transparent)]
    Infra(#[from] InfraError),
}

impl From<sqlx::Error> for ErrorAdministracion {
    fn from(error: sqlx::Error) -> Self {
        let restriccion = error
            .as_database_error()
            .and_then(|detalle| detalle.constraint());
        match restriccion {
            Some("empresas_nit_unico") => Self::NitEnUso,
            Some("instalacion_pkey") => Self::EmpresaYaExiste,
            Some("usuarios_empresa_pkey") => Self::UsuarioYaExiste,
            Some("usuarios_empresa_ultimo_admin") => Self::UltimoAdmin,
            _ => {
                tracing::error!(error = %error, "error de base de datos en administracion");
                Self::Infra(InfraError::from(error))
            }
        }
    }
}

#[derive(Clone)]
pub struct RepositorioAdministracion {
    pool: PgPool,
    almacen: AlmacenSecretosPostgres,
    casa_software: DisponibilidadCasaSoftware,
}

impl RepositorioAdministracion {
    pub fn nuevo(pool: PgPool, almacen: AlmacenSecretosPostgres) -> Self {
        Self {
            pool,
            almacen,
            casa_software: DisponibilidadCasaSoftware::default(),
        }
    }

    pub fn con_casa_software(mut self, casa_software: DisponibilidadCasaSoftware) -> Self {
        self.casa_software = casa_software;
        self
    }

    pub async fn exigir_administrador(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
    ) -> Result<(), ErrorAdministracion> {
        let tx = self.iniciar_como_admin(empresa_id, actor_id).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn iniciar_como_admin(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
    ) -> Result<Transaction<'_, Postgres>, ErrorAdministracion> {
        let contexto = ContextoTenant::empresa_y_usuario(empresa_id, actor_id);
        let mut tx = iniciar_tx_tenant(&self.pool, contexto).await?;
        exigir_admin(&mut tx, empresa_id, actor_id).await?;
        Ok(tx)
    }

    async fn iniciar_cambio_como_admin(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
    ) -> Result<Transaction<'_, Postgres>, ErrorAdministracion> {
        let mut tx = self.iniciar_como_admin(empresa_id, actor_id).await?;
        bloquear_emisiones_de_empresa(&mut tx, empresa_id).await?;
        sqlx::query("SELECT id FROM empresas WHERE id = $1 FOR UPDATE")
            .bind(empresa_id)
            .execute(&mut *tx)
            .await?;
        exigir_admin(&mut tx, empresa_id, actor_id).await?;
        Ok(tx)
    }
}

async fn exigir_admin(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
    actor_id: Uuid,
) -> Result<(), ErrorAdministracion> {
    let fila = sqlx::query(
        "SELECT rol FROM usuarios_empresa
         WHERE empresa_id = $1 AND usuario_id = $2 AND activo",
    )
    .bind(empresa_id)
    .bind(actor_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(ErrorAdministracion::NoEncontrado)?;
    match leer_rol(&fila)? {
        RolEmpresa::Admin => Ok(()),
        RolEmpresa::Facturador => Err(ErrorAdministracion::RolInsuficiente),
    }
}

fn leer_rol(fila: &sqlx::postgres::PgRow) -> Result<RolEmpresa, ErrorAdministracion> {
    let rol: String = fila.try_get("rol")?;
    rol.parse()
        .map_err(|error| ErrorAdministracion::Infra(InfraError::Dominio(error)))
}
