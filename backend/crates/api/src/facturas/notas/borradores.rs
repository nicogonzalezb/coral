use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::{
    calcular_totales_documento, validar_borrador, validar_motivo_correccion,
    validar_observaciones_nota_credito, validar_observaciones_nota_debito,
    validar_total_nota_debito, Borrador, ErrorCampo,
};
use coral_infra::facturas::notas::{NuevaNota, ResultadoCrearNota, ResultadoEdicionNota, TipoNota};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::{DocumentoEnEmpresa, RutaDiferida};

use super::super::acceso::{membresia_escritura, membresia_lectura};
use super::super::cuerpo::JsonCuerpo;
use super::super::errores::{CodigoError, ErrorApi};
use super::super::solicitud::{responder_resultado_ctx, ContextoSolicitud};
use super::repositorio::RepositorioNota;
use super::respuestas::{respuesta_lista_notas, respuesta_nota};
use super::ConfigNota;

const DETALLE_EXCEDE_SALDO: &str =
    "El valor de la nota crédito excede el saldo disponible de la factura.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolicitudNota {
    pub correction_reason_id: String,
    #[serde(default)]
    pub observations: Option<String>,
    pub payload: Borrador,
}

pub async fn listar_notas_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    listar_notas(TipoNota::Credito, estado, usuario.usuario_id, ruta).await
}

pub async fn listar_notas_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    listar_notas(TipoNota::Debito, estado, usuario.usuario_id, ruta).await
}

pub async fn crear_nota_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudNota>,
) -> impl IntoResponse {
    crear_nota(
        TipoNota::Credito,
        estado,
        usuario.usuario_id,
        ruta,
        solicitud,
    )
    .await
}

pub async fn crear_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudNota>,
) -> impl IntoResponse {
    crear_nota(
        TipoNota::Debito,
        estado,
        usuario.usuario_id,
        ruta,
        solicitud,
    )
    .await
}

pub async fn obtener_nota_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    obtener_nota(TipoNota::Credito, estado, usuario.usuario_id, ruta).await
}

pub async fn obtener_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    obtener_nota(TipoNota::Debito, estado, usuario.usuario_id, ruta).await
}

pub async fn actualizar_nota_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudNota>,
) -> impl IntoResponse {
    actualizar_nota(
        TipoNota::Credito,
        estado,
        usuario.usuario_id,
        ruta,
        solicitud,
    )
    .await
}

pub async fn actualizar_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudNota>,
) -> impl IntoResponse {
    actualizar_nota(
        TipoNota::Debito,
        estado,
        usuario.usuario_id,
        ruta,
        solicitud,
    )
    .await
}

async fn listar_notas(
    tipo: TipoNota,
    estado: AppState,
    usuario_id: Uuid,
    ruta: DocumentoEnEmpresa,
) -> Response {
    let config = ConfigNota::para(tipo);
    let ctx = ContextoSolicitud::para_documento(config.operacion_listar, ruta, usuario_id);
    responder_resultado_ctx(
        &ctx,
        listar_interno(tipo, estado, ruta.empresa_id, usuario_id, ruta.documento_id).await,
    )
}

async fn crear_nota(
    tipo: TipoNota,
    estado: AppState,
    usuario_id: Uuid,
    ruta: Result<DocumentoEnEmpresa, impl IntoResponse>,
    solicitud: SolicitudNota,
) -> Response {
    let ruta = match ruta {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let config = ConfigNota::para(tipo);
    let ctx = ContextoSolicitud::para_documento(config.operacion_crear, ruta, usuario_id);
    responder_resultado_ctx(
        &ctx,
        crear_interno(
            tipo,
            estado,
            ruta.empresa_id,
            usuario_id,
            ruta.documento_id,
            solicitud,
        )
        .await,
    )
}

async fn obtener_nota(
    tipo: TipoNota,
    estado: AppState,
    usuario_id: Uuid,
    ruta: DocumentoEnEmpresa,
) -> Response {
    let config = ConfigNota::para(tipo);
    let ctx = ContextoSolicitud::para_documento(config.operacion_obtener, ruta, usuario_id);
    responder_resultado_ctx(
        &ctx,
        obtener_interno(tipo, estado, ruta.empresa_id, usuario_id, ruta.documento_id).await,
    )
}

async fn actualizar_nota(
    tipo: TipoNota,
    estado: AppState,
    usuario_id: Uuid,
    ruta: Result<DocumentoEnEmpresa, impl IntoResponse>,
    solicitud: SolicitudNota,
) -> Response {
    let ruta = match ruta {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let config = ConfigNota::para(tipo);
    let ctx = ContextoSolicitud::para_documento(config.operacion_actualizar, ruta, usuario_id);
    responder_resultado_ctx(
        &ctx,
        actualizar_interno(
            tipo,
            estado,
            ruta.empresa_id,
            usuario_id,
            ruta.documento_id,
            solicitud,
        )
        .await,
    )
}

async fn listar_interno(
    tipo: TipoNota,
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_lectura(&estado, usuario_id, empresa_id).await?;
    let Some(resumen) = RepositorioNota::nuevo(&estado, tipo)
        .listar_por_factura(empresa_id, usuario_id, factura_id)
        .await
        .map_err(|_| ErrorApi::Interno)?
    else {
        return Err(ErrorApi::no_encontrado());
    };
    Ok((StatusCode::OK, respuesta_lista_notas(tipo, &resumen)))
}

async fn crear_interno(
    tipo: TipoNota,
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    solicitud: SolicitudNota,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_escritura(&estado, usuario_id, empresa_id).await?;
    let nueva = preparar_nueva_nota(tipo, solicitud)?;
    let resultado = RepositorioNota::nuevo(&estado, tipo)
        .crear_borrador(empresa_id, usuario_id, factura_id, &nueva)
        .await
        .map_err(|_| ErrorApi::Interno)?;
    mapear_creacion(tipo, resultado)
}

async fn obtener_interno(
    tipo: TipoNota,
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_id: Uuid,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_lectura(&estado, usuario_id, empresa_id).await?;
    let Some(registro) = RepositorioNota::nuevo(&estado, tipo)
        .obtener(empresa_id, usuario_id, nota_id)
        .await
        .map_err(|_| ErrorApi::Interno)?
    else {
        return Err(ErrorApi::no_encontrado());
    };
    Ok((StatusCode::OK, respuesta_nota(StatusCode::OK, &registro)))
}

async fn actualizar_interno(
    tipo: TipoNota,
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_id: Uuid,
    solicitud: SolicitudNota,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_escritura(&estado, usuario_id, empresa_id).await?;
    let nueva = preparar_nueva_nota(tipo, solicitud)?;
    let resultado = RepositorioNota::nuevo(&estado, tipo)
        .reemplazar_borrador(empresa_id, usuario_id, nota_id, &nueva)
        .await
        .map_err(|_| ErrorApi::Interno)?;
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

fn preparar_nueva_nota(tipo: TipoNota, solicitud: SolicitudNota) -> Result<NuevaNota, ErrorApi> {
    let mut errores = Vec::new();
    let motivo_correccion_id = match validar_motivo_correccion(&solicitud.correction_reason_id) {
        Ok(valor) => Some(valor),
        Err(errs) => {
            errores.extend(errs);
            None
        }
    };
    let observaciones =
        match validar_observaciones_segun_tipo(tipo, solicitud.observations.as_deref()) {
            Ok(valor) => Some(valor),
            Err(errs) => {
                errores.extend(errs);
                None
            }
        };
    let validado = match validar_borrador(&solicitud.payload) {
        Ok(valor) => Some(valor),
        Err(errs) => {
            errores.extend(errs);
            None
        }
    };
    if !errores.is_empty() {
        return Err(ErrorApi::Validacion(errores));
    }
    let totales = calcular_totales_documento(&validado.expect("borrador validado"));
    if !total_es_positivo(tipo, totales.total) {
        return Err(error_total_no_positivo(tipo));
    }
    Ok(NuevaNota {
        motivo_correccion_id: motivo_correccion_id.expect("motivo validado"),
        observaciones: observaciones.expect("observaciones validadas"),
        borrador: solicitud.payload,
        totales,
    })
}

fn error_total_no_positivo(tipo: TipoNota) -> ErrorApi {
    ErrorApi::Validacion(vec![ErrorCampo::nuevo(
        vec![json!("body"), json!("payload"), json!("items")],
        ConfigNota::para(tipo).detalle_total_no_positivo,
    )])
}

fn error_excede_saldo(tipo: TipoNota) -> ErrorApi {
    match tipo {
        TipoNota::Credito => {
            ErrorApi::ConCodigo(CodigoError::CreditNoteExceedsBalance, DETALLE_EXCEDE_SALDO)
        }
        TipoNota::Debito => ErrorApi::Interno,
    }
}

pub(super) fn mapear_creacion(
    tipo: TipoNota,
    resultado: ResultadoCrearNota,
) -> Result<(StatusCode, Response), ErrorApi> {
    let config = ConfigNota::para(tipo);
    match resultado {
        ResultadoCrearNota::Creada(nota) => Ok((
            StatusCode::CREATED,
            respuesta_nota(StatusCode::CREATED, &nota),
        )),
        ResultadoCrearNota::FacturaNoEncontrada => Err(ErrorApi::no_encontrado()),
        ResultadoCrearNota::FacturaNoAutorizada => Err(ErrorApi::ConCodigo(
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
) -> Result<(StatusCode, Response), ErrorApi> {
    let config = ConfigNota::para(tipo);
    match resultado {
        ResultadoEdicionNota::Actualizada(nota) => {
            Ok((StatusCode::OK, respuesta_nota(StatusCode::OK, &nota)))
        }
        ResultadoEdicionNota::NoEncontrada => Err(ErrorApi::no_encontrado()),
        ResultadoEdicionNota::NoEditable => Err(ErrorApi::ConflictoEditable),
        ResultadoEdicionNota::ContenidoBloqueado => Err(ErrorApi::ConCodigo(
            CodigoError::ContentLocked,
            config.detalle_contenido_bloqueado,
        )),
        ResultadoEdicionNota::FacturaNoAutorizada => Err(ErrorApi::ConCodigo(
            CodigoError::InvoiceNotAuthorized,
            config.detalle_factura_no_autorizada_edicion,
        )),
        ResultadoEdicionNota::TotalNoPositivo => Err(error_total_no_positivo(tipo)),
        ResultadoEdicionNota::ExcedeSaldoDisponible { .. } => Err(error_excede_saldo(tipo)),
    }
}
