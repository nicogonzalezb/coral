use coral_domain::administracion::{CambioUsuario, NuevoUsuario, UsuarioEmpresa};
use coral_domain::RolEmpresa;
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use super::auditoria::{registrar, AccionAuditada, Registro, TipoActor};
use super::{leer_rol, ErrorAdministracion, RepositorioAdministracion};

impl RepositorioAdministracion {
    pub async fn listar_usuarios(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
    ) -> Result<Vec<UsuarioEmpresa>, ErrorAdministracion> {
        let mut tx = self.iniciar_como_admin(empresa_id, actor_id).await?;
        let usuarios = leer_usuarios(&mut tx, empresa_id).await?;
        tx.commit().await?;
        Ok(usuarios)
    }

    pub async fn agregar_usuario(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
        nuevo: NuevoUsuario,
    ) -> Result<UsuarioEmpresa, ErrorAdministracion> {
        let mut tx = self.iniciar_cambio_como_admin(empresa_id, actor_id).await?;
        sqlx::query(
            "INSERT INTO usuarios_empresa (empresa_id, usuario_id, rol, email, nombre)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(empresa_id)
        .bind(nuevo.user_id)
        .bind(nuevo.role.as_str())
        .bind(&nuevo.email)
        .bind(&nuevo.name)
        .execute(&mut *tx)
        .await?;
        let registro = Registro {
            empresa_id,
            actor_id,
            actor: TipoActor::Usuario,
            accion: AccionAuditada::UsuarioAgregado,
            detalle: json!({ "user_id": nuevo.user_id, "role": nuevo.role }),
        };
        registrar(&mut tx, registro).await?;
        tx.commit().await?;
        Ok(UsuarioEmpresa {
            user_id: nuevo.user_id,
            role: nuevo.role,
            active: true,
            email: nuevo.email,
            name: nuevo.name,
        })
    }

    pub async fn cambiar_usuario(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
        usuario_id: Uuid,
        cambio: CambioUsuario,
    ) -> Result<UsuarioEmpresa, ErrorAdministracion> {
        let mut tx = self.iniciar_cambio_como_admin(empresa_id, actor_id).await?;
        let actual = leer_usuario(&mut tx, empresa_id, usuario_id).await?;
        let nuevo = UsuarioEmpresa {
            role: cambio.role.unwrap_or(actual.role),
            active: cambio.active.unwrap_or(actual.active),
            ..actual.clone()
        };
        if deja_de_administrar(&actual, &nuevo) {
            exigir_otro_admin(&mut tx, empresa_id, usuario_id).await?;
        }
        sqlx::query(
            "UPDATE usuarios_empresa SET rol = $3, activo = $4, updated_at = now()
             WHERE empresa_id = $1 AND usuario_id = $2",
        )
        .bind(empresa_id)
        .bind(usuario_id)
        .bind(nuevo.role.as_str())
        .bind(nuevo.active)
        .execute(&mut *tx)
        .await?;
        let registro = Registro {
            empresa_id,
            actor_id,
            actor: TipoActor::Usuario,
            accion: AccionAuditada::UsuarioActualizado,
            detalle: json!({
                "user_id": usuario_id,
                "antes": { "role": actual.role, "active": actual.active },
                "despues": { "role": nuevo.role, "active": nuevo.active },
            }),
        };
        registrar(&mut tx, registro).await?;
        tx.commit().await?;
        Ok(nuevo)
    }
}

fn es_admin_activo(usuario: &UsuarioEmpresa) -> bool {
    usuario.active && usuario.role == RolEmpresa::Admin
}

fn deja_de_administrar(actual: &UsuarioEmpresa, nuevo: &UsuarioEmpresa) -> bool {
    es_admin_activo(actual) && !es_admin_activo(nuevo)
}

async fn exigir_otro_admin(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<(), ErrorAdministracion> {
    let hay_otro: bool = sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM usuarios_empresa
             WHERE empresa_id = $1 AND usuario_id <> $2 AND rol = 'admin' AND activo
         )",
    )
    .bind(empresa_id)
    .bind(usuario_id)
    .fetch_one(&mut **tx)
    .await?;
    if hay_otro {
        Ok(())
    } else {
        Err(ErrorAdministracion::UltimoAdmin)
    }
}

pub(super) async fn leer_usuarios(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
) -> Result<Vec<UsuarioEmpresa>, ErrorAdministracion> {
    sqlx::query(
        "SELECT usuario_id, rol, activo, email, nombre FROM usuarios_empresa
         WHERE empresa_id = $1 ORDER BY created_at, usuario_id",
    )
    .bind(empresa_id)
    .fetch_all(&mut **tx)
    .await?
    .iter()
    .map(mapear_usuario)
    .collect()
}

async fn leer_usuario(
    tx: &mut Transaction<'_, Postgres>,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<UsuarioEmpresa, ErrorAdministracion> {
    let fila = sqlx::query(
        "SELECT usuario_id, rol, activo, email, nombre FROM usuarios_empresa
         WHERE empresa_id = $1 AND usuario_id = $2",
    )
    .bind(empresa_id)
    .bind(usuario_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(ErrorAdministracion::NoEncontrado)?;
    mapear_usuario(&fila)
}

fn mapear_usuario(fila: &PgRow) -> Result<UsuarioEmpresa, ErrorAdministracion> {
    Ok(UsuarioEmpresa {
        user_id: fila.try_get("usuario_id")?,
        role: leer_rol(fila)?,
        active: fila.try_get("activo")?,
        email: fila.try_get("email")?,
        name: fila.try_get("nombre")?,
    })
}
