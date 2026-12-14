use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use coral_domain::facturas::{calcular_totales_documento, validar_borrador, Borrador};
use coral_infra::facturas::{FacturaRegistro, ResultadoEdicion};
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;

use super::acceso::{membresia_escritura, membresia_lectura, parsear_uuid_segmento};
use super::consulta::{
    parsear_parametros_lista, responder_error, ParametrosLista, ParametrosListaEntrada,
};
use super::cuerpo::JsonCuerpo;
use super::errores::ErrorApi;
use super::respuesta_factura::respuesta_factura;
use super::respuestas::{factura_a_respuesta, ListaFacturasRespuesta};
use super::solicitud::{responder_error_ctx, responder_resultado_ctx, ContextoSolicitud};

pub async fn listar_facturas(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path(company_id): Path<String>,
    Query(entrada): Query<ParametrosListaEntrada>,
) -> impl IntoResponse {
    let Some(ctx) = ctx_empresa("listar_facturas", &company_id, None, usuario.usuario_id) else {
        return responder_error(
            "listar_facturas",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        );
    };
    let params = match parsear_parametros_lista(entrada) {
        Ok(v) => v,
        Err(error) => return responder_error_ctx(&ctx, error),
    };
    responder_resultado_ctx(
        &ctx,
        listar_facturas_interno(estado, ctx.empresa_id, usuario.usuario_id, params).await,
    )
}

async fn listar_facturas_interno(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    params: ParametrosLista,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_lectura(&estado, usuario_id, empresa_id).await?;
    listar_interno(estado, empresa_id, usuario_id, params).await
}

pub async fn crear_factura(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path(company_id): Path<String>,
    JsonCuerpo(borrador): JsonCuerpo<Borrador>,
) -> impl IntoResponse {
    let Some(ctx) = ctx_empresa("crear_factura", &company_id, None, usuario.usuario_id) else {
        return responder_error(
            "crear_factura",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        );
    };
    if let Err(error) = membresia_escritura(&estado, usuario.usuario_id, ctx.empresa_id).await {
        return responder_error_ctx(&ctx, error);
    }
    responder_resultado_ctx(
        &ctx,
        guardar_nueva(estado, ctx.empresa_id, usuario.usuario_id, borrador).await,
    )
}

pub async fn obtener_factura(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, invoice_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let Some((ctx, factura_id)) = ctx_factura(
        "obtener_factura",
        &company_id,
        &invoice_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "obtener_factura",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        );
    };
    responder_resultado_ctx(
        &ctx,
        obtener_factura_interno(estado, ctx.empresa_id, usuario.usuario_id, factura_id).await,
    )
}

async fn obtener_factura_interno(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_lectura(&estado, usuario_id, empresa_id).await?;
    cargar_una(estado, empresa_id, usuario_id, factura_id).await
}

pub async fn actualizar_factura(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, invoice_id)): Path<(String, String)>,
    JsonCuerpo(borrador): JsonCuerpo<Borrador>,
) -> impl IntoResponse {
    let Some(ctx) = super::acceso::contexto_factura(
        "actualizar_factura",
        &company_id,
        &invoice_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "actualizar_factura",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        )
        .into_response();
    };
    responder_resultado_ctx(
        &ctx,
        actualizar_factura_interno(
            estado,
            usuario.usuario_id,
            &company_id,
            &invoice_id,
            borrador,
        )
        .await,
    )
}

async fn actualizar_factura_interno(
    estado: AppState,
    usuario_id: Uuid,
    company_id: &str,
    invoice_id: &str,
    borrador: Borrador,
) -> Result<(StatusCode, Response), ErrorApi> {
    let empresa_id = parsear_uuid_segmento(company_id)?;
    let factura_id = parsear_uuid_segmento(invoice_id)?;
    membresia_escritura(&estado, usuario_id, empresa_id).await?;
    actualizar_interno(estado, empresa_id, usuario_id, factura_id, borrador).await
}

fn ctx_empresa(
    operacion: &'static str,
    company_id: &str,
    factura_id: Option<Uuid>,
    usuario_id: Uuid,
) -> Option<ContextoSolicitud> {
    let empresa_id = parsear_uuid_segmento(company_id).ok()?;
    Some(ContextoSolicitud {
        operacion,
        empresa_id,
        factura_id,
        usuario_id,
    })
}

fn ctx_factura(
    operacion: &'static str,
    company_id: &str,
    invoice_id: &str,
    usuario_id: Uuid,
) -> Option<(ContextoSolicitud, Uuid)> {
    let empresa_id = parsear_uuid_segmento(company_id).ok()?;
    let factura_id = parsear_uuid_segmento(invoice_id).ok()?;
    let ctx = ContextoSolicitud {
        operacion,
        empresa_id,
        factura_id: Some(factura_id),
        usuario_id,
    };
    Some((ctx, factura_id))
}

async fn listar_interno(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    params: ParametrosLista,
) -> Result<(StatusCode, Response), ErrorApi> {
    let lista = estado
        .facturas
        .listar(empresa_id, usuario_id, params.limit, params.offset)
        .await
        .map_err(|_| ErrorApi::Interno)?;
    let items: Vec<_> = lista.iter().map(factura_a_respuesta).collect();
    Ok((
        StatusCode::OK,
        (StatusCode::OK, Json(ListaFacturasRespuesta { items })).into_response(),
    ))
}

async fn guardar_nueva(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    borrador: Borrador,
) -> Result<(StatusCode, Response), ErrorApi> {
    let totales = preparar_borrador(&borrador)?;
    let registro = estado
        .facturas
        .crear_borrador(empresa_id, usuario_id, &borrador, &totales)
        .await
        .map_err(|_| ErrorApi::Interno)?;
    Ok((
        StatusCode::CREATED,
        respuesta_factura(StatusCode::CREATED, &registro),
    ))
}

async fn cargar_una(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
) -> Result<(StatusCode, Response), ErrorApi> {
    let registro = obtener_registro(&estado, empresa_id, usuario_id, factura_id).await?;
    Ok((StatusCode::OK, respuesta_factura(StatusCode::OK, &registro)))
}

async fn actualizar_interno(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    borrador: Borrador,
) -> Result<(StatusCode, Response), ErrorApi> {
    let totales = preparar_borrador(&borrador)?;
    let resultado = estado
        .facturas
        .reemplazar_borrador(empresa_id, usuario_id, factura_id, &borrador, &totales)
        .await
        .map_err(|_| ErrorApi::Interno)?;
    mapear_edicion(resultado)
}

async fn obtener_registro(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
) -> Result<FacturaRegistro, ErrorApi> {
    match estado
        .facturas
        .obtener(empresa_id, usuario_id, factura_id)
        .await
    {
        Ok(Some(r)) => Ok(r),
        Ok(None) => Err(ErrorApi::no_encontrado()),
        Err(_) => Err(ErrorApi::Interno),
    }
}

fn mapear_edicion(resultado: ResultadoEdicion) -> Result<(StatusCode, Response), ErrorApi> {
    match resultado {
        ResultadoEdicion::Actualizada(registro) => {
            Ok((StatusCode::OK, respuesta_factura(StatusCode::OK, &registro)))
        }
        ResultadoEdicion::NoEncontrada => Err(ErrorApi::no_encontrado()),
        ResultadoEdicion::NoEditable => Err(ErrorApi::ConflictoEditable),
        ResultadoEdicion::ContenidoBloqueado => Err(ErrorApi::ConCodigo(
            StatusCode::CONFLICT,
            "content_locked",
            "La factura fue liberada sin confirmación de Matías: reenvíala sin cambios o concíliala.",
        )),
    }
}

fn preparar_borrador(borrador: &Borrador) -> Result<coral_domain::facturas::Totales, ErrorApi> {
    let validado = validar_borrador(borrador).map_err(ErrorApi::Validacion)?;
    Ok(calcular_totales_documento(&validado))
}
