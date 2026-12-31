use coral_domain::facturas::{calcular_totales_documento, validar_borrador, Borrador, Totales};
use coral_infra::facturas::{FacturaRegistro, ResultadoEdicion};
use uuid::Uuid;

use crate::acceso::{membresia_escritura, membresia_lectura};
use crate::dependencias::Dependencias;
use crate::errores::{CodigoError, ErrorApp};

const DETALLE_CONTENIDO_BLOQUEADO: &str =
    "La factura fue liberada sin confirmación de Matías: reenvíala sin cambios o concíliala.";

pub async fn listar(
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    limit: i64,
    offset: i64,
) -> Result<Vec<FacturaRegistro>, ErrorApp> {
    membresia_lectura(deps, usuario_id, empresa_id).await?;
    deps.facturas
        .listar(empresa_id, usuario_id, limit, offset)
        .await
        .map_err(|_| ErrorApp::Interno)
}

pub async fn crear(
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    borrador: Borrador,
) -> Result<FacturaRegistro, ErrorApp> {
    membresia_escritura(deps, usuario_id, empresa_id).await?;
    let totales = totalizar(&borrador)?;
    deps.facturas
        .crear_borrador(empresa_id, usuario_id, &borrador, &totales)
        .await
        .map_err(|_| ErrorApp::Interno)
}

pub async fn obtener(
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
) -> Result<FacturaRegistro, ErrorApp> {
    membresia_lectura(deps, usuario_id, empresa_id).await?;
    deps.facturas
        .obtener(empresa_id, usuario_id, factura_id)
        .await
        .map_err(|_| ErrorApp::Interno)?
        .ok_or_else(ErrorApp::no_encontrado)
}

pub async fn actualizar(
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    borrador: Borrador,
) -> Result<FacturaRegistro, ErrorApp> {
    membresia_escritura(deps, usuario_id, empresa_id).await?;
    let totales = totalizar(&borrador)?;
    let resultado = deps
        .facturas
        .reemplazar_borrador(empresa_id, usuario_id, factura_id, &borrador, &totales)
        .await
        .map_err(|_| ErrorApp::Interno)?;
    interpretar_edicion(resultado)
}

pub async fn calcular_totales(
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    borrador: &Borrador,
) -> Result<Totales, ErrorApp> {
    membresia_lectura(deps, usuario_id, empresa_id).await?;
    totalizar(borrador)
}

fn interpretar_edicion(resultado: ResultadoEdicion) -> Result<FacturaRegistro, ErrorApp> {
    match resultado {
        ResultadoEdicion::Actualizada(registro) => Ok(*registro),
        ResultadoEdicion::NoEncontrada => Err(ErrorApp::no_encontrado()),
        ResultadoEdicion::NoEditable => Err(ErrorApp::ConflictoEditable),
        ResultadoEdicion::ContenidoBloqueado => Err(ErrorApp::ConCodigo(
            CodigoError::ContentLocked,
            DETALLE_CONTENIDO_BLOQUEADO,
        )),
    }
}

fn totalizar(borrador: &Borrador) -> Result<Totales, ErrorApp> {
    let validado = validar_borrador(borrador).map_err(ErrorApp::Validacion)?;
    Ok(calcular_totales_documento(&validado))
}
