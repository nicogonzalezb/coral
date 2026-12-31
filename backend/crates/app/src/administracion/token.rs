use std::sync::Arc;

use coral_domain::administracion::{AmbientePublico, EstadoToken, NuevoToken};
use coral_domain::{Ambiente, UsuarioAutenticado};
use coral_infra::administracion::ErrorAdministracion;
use coral_infra::facturacion::TokenCandidato;
use uuid::Uuid;

use super::{DependenciasAdministracion, ErrorCasoAdministracion};
use crate::titular::{verificar_titular, FalloTitular};

pub async fn guardar_token(
    deps: &DependenciasAdministracion,
    empresa_id: Uuid,
    actor_id: Uuid,
    nuevo: NuevoToken,
) -> Result<EstadoToken, ErrorCasoAdministracion> {
    let nuevo = nuevo.validar()?;
    deps.repositorio.estado_token(empresa_id, actor_id).await?;
    let titular = titular_en_produccion(deps, empresa_id, actor_id, &nuevo).await?;
    let estado = deps
        .repositorio
        .guardar_token(empresa_id, actor_id, nuevo, titular)
        .await?;
    Ok(estado)
}

async fn titular_en_produccion(
    deps: &DependenciasAdministracion,
    empresa_id: Uuid,
    actor_id: Uuid,
    nuevo: &NuevoToken,
) -> Result<Option<String>, ErrorCasoAdministracion> {
    let config = deps
        .configuracion_emision
        .cargar(empresa_id, actor_id)
        .await
        .map_err(|_| ErrorCasoAdministracion::Interno)?
        .ok_or(ErrorAdministracion::NoEncontrado)?;
    if AmbientePublico::from(config.ambiente) != nuevo.environment {
        return Err(ErrorAdministracion::AmbienteTokenDistinto.into());
    }
    if config.ambiente != Ambiente::Produccion {
        tracing::info!(
            target: "coral_api::administracion::token",
            operacion = "verificar_titular_token",
            empresa_id = %empresa_id,
            "sandbox: el titular del token no se verifica"
        );
        return Ok(None);
    }
    let proveedor = deps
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
    deps: &DependenciasAdministracion,
    empresa_id: Uuid,
    actor: UsuarioAutenticado,
) -> Result<EstadoToken, ErrorCasoAdministracion> {
    deps.repositorio
        .estado_token(empresa_id, actor.usuario_id)
        .await?;
    let servicio = deps
        .casa_software
        .as_ref()
        .ok_or(ErrorAdministracion::CasaSoftwareNoDisponible)?;
    let estado = servicio
        .aprovisionar(
            Arc::clone(&deps.repositorio),
            empresa_id,
            actor.usuario_id,
            actor.email,
        )
        .await?;
    Ok(estado)
}
