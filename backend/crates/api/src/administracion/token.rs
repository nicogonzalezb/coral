use std::sync::Arc;

use axum::extract::{Path, State};
use axum::{Extension, Json};
use coral_domain::administracion::{AmbientePublico, EstadoToken, NuevoToken};
use coral_domain::Ambiente;
use coral_infra::facturacion::TokenCandidato;
use uuid::Uuid;

use crate::app::AppState;
use crate::titular::{verificar_titular, FalloTitular};

use super::errores::{CodigoError, ErrorAdmin};
use super::extractores::{identificador, Actor, Cuerpo};
use super::Administracion;

pub async fn estado_token(
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
) -> Result<Json<EstadoToken>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let estado = admin
        .repositorio
        .estado_token(empresa_id, actor.usuario_id)
        .await?;
    Ok(Json(estado))
}

pub async fn guardar_token(
    State(estado_app): State<AppState>,
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
    Cuerpo(nuevo): Cuerpo<NuevoToken>,
) -> Result<Json<EstadoToken>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let nuevo = nuevo.validar()?;
    admin
        .repositorio
        .estado_token(empresa_id, actor.usuario_id)
        .await?;
    let titular = titular_en_produccion(&estado_app, empresa_id, actor.usuario_id, &nuevo).await?;
    let estado = admin
        .repositorio
        .guardar_token(empresa_id, actor.usuario_id, nuevo, titular)
        .await?;
    Ok(Json(estado))
}

async fn titular_en_produccion(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nuevo: &NuevoToken,
) -> Result<Option<String>, ErrorAdmin> {
    let config = estado
        .configuracion_emision
        .cargar(empresa_id, usuario_id)
        .await
        .map_err(|_| CodigoError::InternalError)?
        .ok_or(CodigoError::NotFound)?;
    if AmbientePublico::from(config.ambiente) != nuevo.environment {
        return Err(CodigoError::TokenEnvironmentMismatch.into());
    }
    if config.ambiente != Ambiente::Produccion {
        tracing::info!(
            operacion = "verificar_titular_token",
            empresa_id = %empresa_id,
            "sandbox: el titular del token no se verifica"
        );
        return Ok(None);
    }
    let proveedor = estado
        .fabrica_proveedor
        .para_token(TokenCandidato {
            empresa_id,
            ambiente: config.ambiente,
            client_uuid: config
                .matias_client_uuid
                .filter(|_| !config.modo_casa_software),
            token: nuevo.token.exponer(),
        })
        .await
        .map_err(|error| FalloTitular::desde_proveedor(empresa_id, error))?;
    let nit = verificar_titular(proveedor.as_ref(), empresa_id, &config.nit).await?;
    Ok(Some(nit))
}

pub async fn reintentar_conexion(
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
) -> Result<Json<EstadoToken>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    admin
        .repositorio
        .estado_token(empresa_id, actor.usuario_id)
        .await?;
    let servicio = admin
        .casa_software
        .as_ref()
        .ok_or(CodigoError::CasaSoftwareUnavailable)?;
    let estado = servicio
        .aprovisionar(
            Arc::clone(&admin.repositorio),
            empresa_id,
            actor.usuario_id,
            actor.email,
        )
        .await?;
    Ok(Json(estado))
}

pub async fn eliminar_token(
    Actor(actor): Actor,
    Extension(admin): Extension<Administracion>,
    Path(company_id): Path<String>,
) -> Result<Json<EstadoToken>, ErrorAdmin> {
    let empresa_id = identificador(&company_id)?;
    let estado = admin
        .repositorio
        .eliminar_token(empresa_id, actor.usuario_id)
        .await?;
    Ok(Json(estado))
}
