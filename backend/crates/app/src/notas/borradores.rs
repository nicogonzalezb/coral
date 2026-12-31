use coral_domain::facturas::{
    calcular_totales_documento, validar_borrador, validar_motivo_correccion,
    validar_observaciones_nota_credito, validar_observaciones_nota_debito,
    validar_total_nota_debito, Borrador, ErrorCampo,
};
use coral_infra::facturas::notas::{
    NotaRegistro, NuevaNota, ResultadoCrearNota, ResultadoEdicionNota, ResumenNotasFactura,
    TipoNota,
};
use rust_decimal::Decimal;
use serde_json::json;
use uuid::Uuid;

use crate::acceso::{membresia_escritura, membresia_lectura};
use crate::dependencias::Dependencias;
use crate::errores::{CodigoError, ErrorApp};

use super::config::ConfigNota;
use super::repositorio::RepositorioNota;

const DETALLE_EXCEDE_SALDO: &str =
    "El valor de la nota crédito excede el saldo disponible de la factura.";

pub struct SolicitudNota {
    pub motivo_correccion_id: String,
    pub observaciones: Option<String>,
    pub borrador: Borrador,
}

pub async fn listar(
    tipo: TipoNota,
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
) -> Result<ResumenNotasFactura, ErrorApp> {
    membresia_lectura(deps, usuario_id, empresa_id).await?;
    let Some(resumen) = RepositorioNota::nuevo(deps, tipo)
        .listar_por_factura(empresa_id, usuario_id, factura_id)
        .await
        .map_err(|_| ErrorApp::Interno)?
    else {
        return Err(ErrorApp::no_encontrado());
    };
    Ok(resumen)
}

pub async fn crear(
    tipo: TipoNota,
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    solicitud: SolicitudNota,
) -> Result<NotaRegistro, ErrorApp> {
    membresia_escritura(deps, usuario_id, empresa_id).await?;
    let nueva = preparar_nueva_nota(tipo, solicitud)?;
    let resultado = RepositorioNota::nuevo(deps, tipo)
        .crear_borrador(empresa_id, usuario_id, factura_id, &nueva)
        .await
        .map_err(|_| ErrorApp::Interno)?;
    mapear_creacion(tipo, resultado)
}

pub async fn obtener(
    tipo: TipoNota,
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_id: Uuid,
) -> Result<NotaRegistro, ErrorApp> {
    membresia_lectura(deps, usuario_id, empresa_id).await?;
    let Some(registro) = RepositorioNota::nuevo(deps, tipo)
        .obtener(empresa_id, usuario_id, nota_id)
        .await
        .map_err(|_| ErrorApp::Interno)?
    else {
        return Err(ErrorApp::no_encontrado());
    };
    Ok(registro)
}

pub async fn actualizar(
    tipo: TipoNota,
    deps: &Dependencias,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_id: Uuid,
    solicitud: SolicitudNota,
) -> Result<NotaRegistro, ErrorApp> {
    membresia_escritura(deps, usuario_id, empresa_id).await?;
    let nueva = preparar_nueva_nota(tipo, solicitud)?;
    let resultado = RepositorioNota::nuevo(deps, tipo)
        .reemplazar_borrador(empresa_id, usuario_id, nota_id, &nueva)
        .await
        .map_err(|_| ErrorApp::Interno)?;
    mapear_edicion(tipo, resultado)
}

fn validar_observaciones_segun_tipo(
    tipo: TipoNota,
    observaciones: Option<&str>,
) -> Result<Option<String>, Vec<ErrorCampo>> {
    match tipo {
        TipoNota::Credito => validar_observaciones_nota_credito(observaciones),
        TipoNota::Debito => validar_observaciones_nota_debito(observaciones),
    }
}

fn total_es_positivo(tipo: TipoNota, total: Decimal) -> bool {
    match tipo {
        TipoNota::Credito => total > Decimal::ZERO,
        TipoNota::Debito => validar_total_nota_debito(total).is_ok(),
    }
}

fn preparar_nueva_nota(tipo: TipoNota, solicitud: SolicitudNota) -> Result<NuevaNota, ErrorApp> {
    let mut errores = Vec::new();
    let motivo_correccion_id = match validar_motivo_correccion(&solicitud.motivo_correccion_id) {
        Ok(valor) => Some(valor),
        Err(errs) => {
            errores.extend(errs);
            None
        }
    };
    let observaciones =
        match validar_observaciones_segun_tipo(tipo, solicitud.observaciones.as_deref()) {
            Ok(valor) => Some(valor),
            Err(errs) => {
                errores.extend(errs);
                None
            }
        };
    let validado = match validar_borrador(&solicitud.borrador) {
        Ok(valor) => Some(valor),
        Err(errs) => {
            errores.extend(errs);
            None
        }
    };
    if !errores.is_empty() {
        return Err(ErrorApp::Validacion(errores));
    }
    let totales = calcular_totales_documento(&validado.expect("borrador validado"));
    if !total_es_positivo(tipo, totales.total) {
        return Err(error_total_no_positivo(tipo));
    }
    Ok(NuevaNota {
        motivo_correccion_id: motivo_correccion_id.expect("motivo validado"),
        observaciones: observaciones.expect("observaciones validadas"),
        borrador: solicitud.borrador,
        totales,
    })
}

fn error_total_no_positivo(tipo: TipoNota) -> ErrorApp {
    ErrorApp::Validacion(vec![ErrorCampo::nuevo(
        vec![json!("body"), json!("payload"), json!("items")],
        ConfigNota::para(tipo).detalle_total_no_positivo,
    )])
}

fn error_excede_saldo(tipo: TipoNota) -> ErrorApp {
    match tipo {
        TipoNota::Credito => {
            ErrorApp::ConCodigo(CodigoError::CreditNoteExceedsBalance, DETALLE_EXCEDE_SALDO)
        }
        TipoNota::Debito => ErrorApp::Interno,
    }
}

pub(super) fn mapear_creacion(
    tipo: TipoNota,
    resultado: ResultadoCrearNota,
) -> Result<NotaRegistro, ErrorApp> {
    let config = ConfigNota::para(tipo);
    match resultado {
        ResultadoCrearNota::Creada(nota) => Ok(*nota),
        ResultadoCrearNota::FacturaNoEncontrada => Err(ErrorApp::no_encontrado()),
        ResultadoCrearNota::FacturaNoAutorizada => Err(ErrorApp::ConCodigo(
            CodigoError::InvoiceNotAuthorized,
            config.detalle_factura_no_autorizada_edicion,
        )),
        ResultadoCrearNota::TotalNoPositivo => Err(error_total_no_positivo(tipo)),
        ResultadoCrearNota::ExcedeSaldoDisponible { .. } => Err(error_excede_saldo(tipo)),
    }
}

pub(super) fn mapear_edicion(
    tipo: TipoNota,
    resultado: ResultadoEdicionNota,
) -> Result<NotaRegistro, ErrorApp> {
    let config = ConfigNota::para(tipo);
    match resultado {
        ResultadoEdicionNota::Actualizada(nota) => Ok(*nota),
        ResultadoEdicionNota::NoEncontrada => Err(ErrorApp::no_encontrado()),
        ResultadoEdicionNota::NoEditable => Err(ErrorApp::ConflictoEditable),
        ResultadoEdicionNota::ContenidoBloqueado => Err(ErrorApp::ConCodigo(
            CodigoError::ContentLocked,
            config.detalle_contenido_bloqueado,
        )),
        ResultadoEdicionNota::FacturaNoAutorizada => Err(ErrorApp::ConCodigo(
            CodigoError::InvoiceNotAuthorized,
            config.detalle_factura_no_autorizada_edicion,
        )),
        ResultadoEdicionNota::TotalNoPositivo => Err(error_total_no_positivo(tipo)),
        ResultadoEdicionNota::ExcedeSaldoDisponible { .. } => Err(error_excede_saldo(tipo)),
    }
}
