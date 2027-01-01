use std::sync::Arc;

use coral_domain::administracion::{CambiosEmpresa, DatosEmpresa, EmpresaDetalle, NuevaEmpresa};
use coral_domain::{Ambiente, UsuarioAutenticado};
use coral_infra::administracion::{ErrorAdministracion, ValidacionRegimen};
use uuid::Uuid;

use super::catalogos::validar_regimen_en_catalogo;
use super::{DependenciasAdministracion, ErrorCasoAdministracion};

pub async fn puede_crear_empresa(
    deps: &DependenciasAdministracion,
    actor_id: Uuid,
) -> Result<bool, ErrorCasoAdministracion> {
    let es_usuario_inicial = deps.bootstrap_admin_id == Some(actor_id);
    Ok(es_usuario_inicial && !deps.repositorio.existe_empresa_instalada().await?)
}

pub async fn crear_empresa(
    deps: &DependenciasAdministracion,
    actor: &UsuarioAutenticado,
    nueva: NuevaEmpresa,
) -> Result<EmpresaDetalle, ErrorCasoAdministracion> {
    if deps.bootstrap_admin_id != Some(actor.usuario_id) {
        return Err(ErrorCasoAdministracion::CreacionNoAutorizada);
    }
    let datos = DatosEmpresa::from(nueva).validar_creacion()?;
    if deps.repositorio.existe_empresa_instalada().await? {
        return Err(ErrorAdministracion::EmpresaYaExiste.into());
    }
    validar_regimen_en_catalogo(
        deps,
        actor.usuario_id,
        Ambiente::from(datos.environment),
        datos.regime.as_deref(),
    )
    .await?;
    let empresa = deps
        .repositorio
        .crear_empresa(actor.usuario_id, actor.email.as_deref(), datos)
        .await?;
    conectar_con_casa_software(deps, empresa.id, actor).await;
    Ok(empresa)
}

async fn conectar_con_casa_software(
    deps: &DependenciasAdministracion,
    empresa_id: Uuid,
    actor: &UsuarioAutenticado,
) {
    let Some(servicio) = &deps.casa_software else {
        return;
    };
    let resultado = servicio
        .aprovisionar(
            Arc::clone(&deps.repositorio),
            empresa_id,
            actor.usuario_id,
            actor.email.clone(),
        )
        .await;
    match resultado {
        Ok(_) | Err(ErrorAdministracion::CasaSoftwareNoDisponible) => {}
        Err(error) => tracing::error!(
            target: "coral_api::administracion::empresas",
            operacion = "aprovisionar_matias",
            empresa_id = %empresa_id,
            error = %error,
            "la empresa se creo y la conexion con Matias quedo pendiente"
        ),
    }
}

pub async fn actualizar_empresa(
    deps: &DependenciasAdministracion,
    empresa_id: Uuid,
    actor_id: Uuid,
    cambios: CambiosEmpresa,
) -> Result<EmpresaDetalle, ErrorCasoAdministracion> {
    let cambios = cambios.validar()?;
    let sin_consultar_catalogo = deps
        .repositorio
        .actualizar_empresa(
            empresa_id,
            actor_id,
            cambios.clone(),
            ValidacionRegimen::Pendiente,
        )
        .await;
    match sin_consultar_catalogo {
        Err(ErrorAdministracion::RegimenSinValidar) => {}
        resultado => return Ok(resultado?),
    }
    validar_regimen_en_catalogo(
        deps,
        actor_id,
        Ambiente::from(cambios.datos.environment),
        cambios.datos.regime.as_deref(),
    )
    .await?;
    let empresa = deps
        .repositorio
        .actualizar_empresa(empresa_id, actor_id, cambios, ValidacionRegimen::EnCatalogo)
        .await?;
    Ok(empresa)
}
