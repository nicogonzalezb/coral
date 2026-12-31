use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::{
    calcular_totales_documento, validar_borrador, validar_motivo_correccion,
    validar_observaciones_nota_debito, validar_total_nota_debito, Borrador, ErrorCampo,
};
use coral_infra::facturas::{
    NuevaNotaDebito, ResultadoCrearNotaDebito, ResultadoEdicionNotaDebito,
};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::{DocumentoEnEmpresa, RutaDiferida};

use super::super::acceso::{membresia_escritura, membresia_lectura};
use super::super::cuerpo::JsonCuerpo;
use super::super::errores::ErrorApi;
use super::super::solicitud::{responder_resultado_ctx, ContextoSolicitud};
use super::respuestas::{respuesta_lista_notas_debito, respuesta_nota_debito};

const DETALLE_FACTURA_NO_AUTORIZADA: &str =
    "Solo se pueden crear o editar notas débito sobre facturas autorizadas.";
const DETALLE_TOTAL_NO_POSITIVO: &str = "El total de la nota débito debe ser mayor que cero.";
const DETALLE_CONTENIDO_BLOQUEADO: &str =
    "La nota débito fue liberada sin confirmación de Matías: reenvíala sin cambios o concíliala.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolicitudNotaDebito {
    pub correction_reason_id: String,
    #[serde(default)]
    pub observations: Option<String>,
    pub payload: Borrador,
}

pub async fn listar_notas_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    let ctx = ContextoSolicitud::para_documento("listar_notas_debito", ruta, usuario.usuario_id);
    responder_resultado_ctx(
        &ctx,
        listar_interno(
            estado,
            ruta.empresa_id,
            usuario.usuario_id,
            ruta.documento_id,
        )
        .await,
    )
}

pub async fn crear_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudNotaDebito>,
) -> impl IntoResponse {
    let ruta = match ruta {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let ctx = ContextoSolicitud::para_documento("crear_nota_debito", ruta, usuario.usuario_id);
    responder_resultado_ctx(
        &ctx,
        crear_interno(
            estado,
            ruta.empresa_id,
            usuario.usuario_id,
            ruta.documento_id,
            solicitud,
        )
        .await,
    )
}

pub async fn obtener_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    let ctx = ContextoSolicitud::para_documento("obtener_nota_debito", ruta, usuario.usuario_id);
    responder_resultado_ctx(
        &ctx,
        obtener_interno(
            estado,
            ruta.empresa_id,
            usuario.usuario_id,
            ruta.documento_id,
        )
        .await,
    )
}

pub async fn actualizar_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudNotaDebito>,
) -> impl IntoResponse {
    let ruta = match ruta {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let ctx = ContextoSolicitud::para_documento("actualizar_nota_debito", ruta, usuario.usuario_id);
    responder_resultado_ctx(
        &ctx,
        actualizar_interno(
            estado,
            ruta.empresa_id,
            usuario.usuario_id,
            ruta.documento_id,
            solicitud,
        )
        .await,
    )
}

async fn listar_interno(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_lectura(&estado, usuario_id, empresa_id).await?;
    let Some(resumen) = estado
        .notas_debito
        .listar_por_factura(empresa_id, usuario_id, factura_id)
        .await
        .map_err(|_| ErrorApi::Interno)?
    else {
        return Err(ErrorApi::no_encontrado());
    };
    Ok((StatusCode::OK, respuesta_lista_notas_debito(&resumen)))
}

async fn crear_interno(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    solicitud: SolicitudNotaDebito,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_escritura(&estado, usuario_id, empresa_id).await?;
    let nueva = preparar_nueva_nota(solicitud)?;
    let resultado = estado
        .notas_debito
        .crear_borrador(empresa_id, usuario_id, factura_id, &nueva)
        .await
        .map_err(|_| ErrorApi::Interno)?;
    mapear_creacion(resultado)
}

async fn obtener_interno(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_debito_id: Uuid,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_lectura(&estado, usuario_id, empresa_id).await?;
    let Some(registro) = estado
        .notas_debito
        .obtener(empresa_id, usuario_id, nota_debito_id)
        .await
        .map_err(|_| ErrorApi::Interno)?
    else {
        return Err(ErrorApi::no_encontrado());
    };
    Ok((
        StatusCode::OK,
        respuesta_nota_debito(StatusCode::OK, &registro),
    ))
}

async fn actualizar_interno(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_debito_id: Uuid,
    solicitud: SolicitudNotaDebito,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_escritura(&estado, usuario_id, empresa_id).await?;
    let nueva = preparar_nueva_nota(solicitud)?;
    let resultado = estado
        .notas_debito
        .reemplazar_borrador(empresa_id, usuario_id, nota_debito_id, &nueva)
        .await
        .map_err(|_| ErrorApi::Interno)?;
    mapear_edicion(resultado)
}

fn preparar_nueva_nota(solicitud: SolicitudNotaDebito) -> Result<NuevaNotaDebito, ErrorApi> {
    let mut errores = Vec::new();
    let motivo_correccion_id = match validar_motivo_correccion(&solicitud.correction_reason_id) {
        Ok(valor) => Some(valor),
        Err(errs) => {
            errores.extend(errs);
            None
        }
    };
    let observaciones = match validar_observaciones_nota_debito(solicitud.observations.as_deref()) {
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
    if validar_total_nota_debito(totales.total).is_err() {
        return Err(error_total_no_positivo());
    }
    Ok(NuevaNotaDebito {
        motivo_correccion_id: motivo_correccion_id.expect("motivo validado"),
        observaciones: observaciones.expect("observaciones validadas"),
        borrador: solicitud.payload,
        totales,
    })
}

fn error_total_no_positivo() -> ErrorApi {
    ErrorApi::Validacion(vec![ErrorCampo::nuevo(
        vec![json!("body"), json!("payload"), json!("items")],
        DETALLE_TOTAL_NO_POSITIVO,
    )])
}

fn mapear_creacion(
    resultado: ResultadoCrearNotaDebito,
) -> Result<(StatusCode, Response), ErrorApi> {
    match resultado {
        ResultadoCrearNotaDebito::Creada(nota) => Ok((
            StatusCode::CREATED,
            respuesta_nota_debito(StatusCode::CREATED, &nota),
        )),
        ResultadoCrearNotaDebito::FacturaNoEncontrada => Err(ErrorApi::no_encontrado()),
        ResultadoCrearNotaDebito::FacturaNoAutorizada => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "invoice_not_authorized",
            DETALLE_FACTURA_NO_AUTORIZADA,
        )),
        ResultadoCrearNotaDebito::TotalNoPositivo => Err(error_total_no_positivo()),
    }
}

fn mapear_edicion(
    resultado: ResultadoEdicionNotaDebito,
) -> Result<(StatusCode, Response), ErrorApi> {
    match resultado {
        ResultadoEdicionNotaDebito::Actualizada(nota) => {
            Ok((StatusCode::OK, respuesta_nota_debito(StatusCode::OK, &nota)))
        }
        ResultadoEdicionNotaDebito::NoEncontrada => Err(ErrorApi::no_encontrado()),
        ResultadoEdicionNotaDebito::NoEditable => Err(ErrorApi::ConflictoEditable),
        ResultadoEdicionNotaDebito::ContenidoBloqueado => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "content_locked",
            DETALLE_CONTENIDO_BLOQUEADO,
        )),
        ResultadoEdicionNotaDebito::FacturaNoAutorizada => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "invoice_not_authorized",
            DETALLE_FACTURA_NO_AUTORIZADA,
        )),
        ResultadoEdicionNotaDebito::TotalNoPositivo => Err(error_total_no_positivo()),
    }
}
