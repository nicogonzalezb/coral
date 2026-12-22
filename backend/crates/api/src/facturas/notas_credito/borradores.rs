use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::{
    calcular_totales_documento, validar_borrador, validar_motivo_correccion,
    validar_observaciones_nota_credito, Borrador, ErrorCampo,
};
use coral_infra::facturas::{
    NuevaNotaCredito, ResultadoCrearNotaCredito, ResultadoEdicionNotaCredito,
};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;

use super::super::acceso::{contexto_factura, membresia_escritura, membresia_lectura};
use super::super::consulta::responder_error;
use super::super::cuerpo::JsonCuerpo;
use super::super::errores::ErrorApi;
use super::super::solicitud::responder_resultado_ctx;
use super::respuestas::{respuesta_lista_notas_credito, respuesta_nota_credito};

const DETALLE_FACTURA_NO_AUTORIZADA: &str =
    "Solo se pueden crear o editar notas crédito sobre facturas autorizadas.";
const DETALLE_EXCEDE_SALDO: &str =
    "El valor de la nota crédito excede el saldo disponible de la factura.";
const DETALLE_TOTAL_NO_POSITIVO: &str = "El total de la nota crédito debe ser mayor que cero.";
const DETALLE_CONTENIDO_BLOQUEADO: &str =
    "La nota crédito fue liberada sin confirmación de Matías: reenvíala sin cambios o concíliala.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolicitudNotaCredito {
    pub correction_reason_id: String,
    #[serde(default)]
    pub observations: Option<String>,
    pub payload: Borrador,
}

pub async fn listar_notas_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, invoice_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let Some(ctx) = contexto_factura(
        "listar_notas_credito",
        &company_id,
        &invoice_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "listar_notas_credito",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        );
    };
    let factura_id = ctx.factura_id.expect("factura_id presente");
    responder_resultado_ctx(
        &ctx,
        listar_interno(estado, ctx.empresa_id, usuario.usuario_id, factura_id).await,
    )
}

pub async fn crear_nota_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, invoice_id)): Path<(String, String)>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudNotaCredito>,
) -> impl IntoResponse {
    let Some(ctx) = contexto_factura(
        "crear_nota_credito",
        &company_id,
        &invoice_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "crear_nota_credito",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        );
    };
    let factura_id = ctx.factura_id.expect("factura_id presente");
    responder_resultado_ctx(
        &ctx,
        crear_interno(
            estado,
            ctx.empresa_id,
            usuario.usuario_id,
            factura_id,
            solicitud,
        )
        .await,
    )
}

pub async fn obtener_nota_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, credit_note_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let Some(ctx) = contexto_factura(
        "obtener_nota_credito",
        &company_id,
        &credit_note_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "obtener_nota_credito",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        );
    };
    let nota_credito_id = ctx.factura_id.expect("nota_credito_id presente");
    responder_resultado_ctx(
        &ctx,
        obtener_interno(estado, ctx.empresa_id, usuario.usuario_id, nota_credito_id).await,
    )
}

pub async fn actualizar_nota_credito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, credit_note_id)): Path<(String, String)>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudNotaCredito>,
) -> impl IntoResponse {
    let Some(ctx) = contexto_factura(
        "actualizar_nota_credito",
        &company_id,
        &credit_note_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "actualizar_nota_credito",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        );
    };
    let nota_credito_id = ctx.factura_id.expect("nota_credito_id presente");
    responder_resultado_ctx(
        &ctx,
        actualizar_interno(
            estado,
            ctx.empresa_id,
            usuario.usuario_id,
            nota_credito_id,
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
        .notas_credito
        .listar_por_factura(empresa_id, usuario_id, factura_id)
        .await
        .map_err(|_| ErrorApi::Interno)?
    else {
        return Err(ErrorApi::no_encontrado());
    };
    Ok((StatusCode::OK, respuesta_lista_notas_credito(&resumen)))
}

async fn crear_interno(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    solicitud: SolicitudNotaCredito,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_escritura(&estado, usuario_id, empresa_id).await?;
    let nueva = preparar_nueva_nota(solicitud)?;
    let resultado = estado
        .notas_credito
        .crear_borrador(empresa_id, usuario_id, factura_id, &nueva)
        .await
        .map_err(|_| ErrorApi::Interno)?;
    mapear_creacion(resultado)
}

async fn obtener_interno(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_credito_id: Uuid,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_lectura(&estado, usuario_id, empresa_id).await?;
    let Some(registro) = estado
        .notas_credito
        .obtener(empresa_id, usuario_id, nota_credito_id)
        .await
        .map_err(|_| ErrorApi::Interno)?
    else {
        return Err(ErrorApi::no_encontrado());
    };
    Ok((
        StatusCode::OK,
        respuesta_nota_credito(StatusCode::OK, &registro),
    ))
}

async fn actualizar_interno(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    nota_credito_id: Uuid,
    solicitud: SolicitudNotaCredito,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_escritura(&estado, usuario_id, empresa_id).await?;
    let nueva = preparar_nueva_nota(solicitud)?;
    let resultado = estado
        .notas_credito
        .reemplazar_borrador(empresa_id, usuario_id, nota_credito_id, &nueva)
        .await
        .map_err(|_| ErrorApi::Interno)?;
    mapear_edicion(resultado)
}

fn preparar_nueva_nota(solicitud: SolicitudNotaCredito) -> Result<NuevaNotaCredito, ErrorApi> {
    let mut errores = Vec::new();
    let motivo_correccion_id = match validar_motivo_correccion(&solicitud.correction_reason_id) {
        Ok(valor) => Some(valor),
        Err(errs) => {
            errores.extend(errs);
            None
        }
    };
    let observaciones = match validar_observaciones_nota_credito(solicitud.observations.as_deref())
    {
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
    if totales.total <= Decimal::ZERO {
        return Err(error_total_no_positivo());
    }
    Ok(NuevaNotaCredito {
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
    resultado: ResultadoCrearNotaCredito,
) -> Result<(StatusCode, Response), ErrorApi> {
    match resultado {
        ResultadoCrearNotaCredito::Creada(nota) => Ok((
            StatusCode::CREATED,
            respuesta_nota_credito(StatusCode::CREATED, &nota),
        )),
        ResultadoCrearNotaCredito::FacturaNoEncontrada => Err(ErrorApi::no_encontrado()),
        ResultadoCrearNotaCredito::FacturaNoAutorizada => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "invoice_not_authorized",
            DETALLE_FACTURA_NO_AUTORIZADA,
        )),
        ResultadoCrearNotaCredito::TotalNoPositivo => Err(error_total_no_positivo()),
        ResultadoCrearNotaCredito::ExcedeSaldoDisponible { .. } => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "credit_note_exceeds_balance",
            DETALLE_EXCEDE_SALDO,
        )),
    }
}

fn mapear_edicion(
    resultado: ResultadoEdicionNotaCredito,
) -> Result<(StatusCode, Response), ErrorApi> {
    match resultado {
        ResultadoEdicionNotaCredito::Actualizada(nota) => Ok((
            StatusCode::OK,
            respuesta_nota_credito(StatusCode::OK, &nota),
        )),
        ResultadoEdicionNotaCredito::NoEncontrada => Err(ErrorApi::no_encontrado()),
        ResultadoEdicionNotaCredito::NoEditable => Err(ErrorApi::ConflictoEditable),
        ResultadoEdicionNotaCredito::ContenidoBloqueado => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "content_locked",
            DETALLE_CONTENIDO_BLOQUEADO,
        )),
        ResultadoEdicionNotaCredito::FacturaNoAutorizada => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "invoice_not_authorized",
            DETALLE_FACTURA_NO_AUTORIZADA,
        )),
        ResultadoEdicionNotaCredito::TotalNoPositivo => Err(error_total_no_positivo()),
        ResultadoEdicionNotaCredito::ExcedeSaldoDisponible { .. } => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "credit_note_exceeds_balance",
            DETALLE_EXCEDE_SALDO,
        )),
    }
}
