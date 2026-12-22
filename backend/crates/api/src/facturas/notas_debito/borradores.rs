use axum::extract::{Path, State};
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

use super::super::acceso::{contexto_factura, membresia_escritura, membresia_lectura};
use super::super::consulta::responder_error;
use super::super::cuerpo::JsonCuerpo;
use super::super::errores::ErrorApi;
use super::super::solicitud::responder_resultado_ctx;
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
    Path((company_id, invoice_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let Some(ctx) = contexto_factura(
        "listar_notas_debito",
        &company_id,
        &invoice_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "listar_notas_debito",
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

pub async fn crear_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, invoice_id)): Path<(String, String)>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudNotaDebito>,
) -> impl IntoResponse {
    let Some(ctx) = contexto_factura(
        "crear_nota_debito",
        &company_id,
        &invoice_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "crear_nota_debito",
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

pub async fn obtener_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, debit_note_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let Some(ctx) = contexto_factura(
        "obtener_nota_debito",
        &company_id,
        &debit_note_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "obtener_nota_debito",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        );
    };
    let nota_debito_id = ctx.factura_id.expect("nota_debito_id presente");
    responder_resultado_ctx(
        &ctx,
        obtener_interno(estado, ctx.empresa_id, usuario.usuario_id, nota_debito_id).await,
    )
}

pub async fn actualizar_nota_debito(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, debit_note_id)): Path<(String, String)>,
    JsonCuerpo(solicitud): JsonCuerpo<SolicitudNotaDebito>,
) -> impl IntoResponse {
    let Some(ctx) = contexto_factura(
        "actualizar_nota_debito",
        &company_id,
        &debit_note_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "actualizar_nota_debito",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        );
    };
    let nota_debito_id = ctx.factura_id.expect("nota_debito_id presente");
    responder_resultado_ctx(
        &ctx,
        actualizar_interno(
            estado,
            ctx.empresa_id,
            usuario.usuario_id,
            nota_debito_id,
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
