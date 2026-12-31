use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use coral_domain::facturas::{calcular_totales_documento, validar_borrador, Borrador};
use coral_infra::facturas::{FacturaRegistro, ResultadoEdicion};
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;
use crate::extractores::{DocumentoEnEmpresa, EmpresaId, RutaDiferida};

use super::acceso::{membresia_escritura, membresia_lectura};
use super::consulta::{parsear_parametros_lista, ParametrosLista, ParametrosListaEntrada};
use super::cuerpo::JsonCuerpo;
use super::errores::ErrorApi;
use super::respuesta_factura::respuesta_factura;
use super::respuestas::{factura_a_respuesta, ListaFacturasRespuesta};
use super::solicitud::{responder_error_ctx, responder_resultado_ctx, ContextoSolicitud};

pub async fn listar_facturas(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    RutaDiferida(empresa): RutaDiferida<EmpresaId>,
    Query(entrada): Query<ParametrosListaEntrada>,
) -> impl IntoResponse {
    let EmpresaId(empresa_id) = match empresa {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let ctx = ContextoSolicitud::para_empresa("listar_facturas", empresa_id, usuario.usuario_id);
    let params = match parsear_parametros_lista(entrada) {
        Ok(v) => v,
        Err(error) => return responder_error_ctx(&ctx, error),
    };
    responder_resultado_ctx(
        &ctx,
        listar_facturas_interno(estado, empresa_id, usuario.usuario_id, params).await,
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
    RutaDiferida(empresa): RutaDiferida<EmpresaId>,
    JsonCuerpo(borrador): JsonCuerpo<Borrador>,
) -> impl IntoResponse {
    let EmpresaId(empresa_id) = match empresa {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let ctx = ContextoSolicitud::para_empresa("crear_factura", empresa_id, usuario.usuario_id);
    if let Err(error) = membresia_escritura(&estado, usuario.usuario_id, empresa_id).await {
        return responder_error_ctx(&ctx, error);
    }
    responder_resultado_ctx(
        &ctx,
        guardar_nueva(estado, empresa_id, usuario.usuario_id, borrador).await,
    )
}

pub async fn obtener_factura(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    ruta: DocumentoEnEmpresa,
) -> impl IntoResponse {
    let ctx = ContextoSolicitud::para_documento("obtener_factura", ruta, usuario.usuario_id);
    responder_resultado_ctx(
        &ctx,
        obtener_factura_interno(
            estado,
            ruta.empresa_id,
            usuario.usuario_id,
            ruta.documento_id,
        )
        .await,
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
    RutaDiferida(ruta): RutaDiferida<DocumentoEnEmpresa>,
    JsonCuerpo(borrador): JsonCuerpo<Borrador>,
) -> impl IntoResponse {
    let ruta = match ruta {
        Ok(valor) => valor,
        Err(rechazo) => return rechazo.into_response(),
    };
    let ctx = ContextoSolicitud::para_documento("actualizar_factura", ruta, usuario.usuario_id);
    responder_resultado_ctx(
        &ctx,
        actualizar_factura_interno(
            estado,
            ruta.empresa_id,
            usuario.usuario_id,
            ruta.documento_id,
            borrador,
        )
        .await,
    )
}

async fn actualizar_factura_interno(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    borrador: Borrador,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_escritura(&estado, usuario_id, empresa_id).await?;
    actualizar_interno(estado, empresa_id, usuario_id, factura_id, borrador).await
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
