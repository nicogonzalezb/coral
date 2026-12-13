use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::EstadoFactura;
use coral_infra::facturacion::ProveedorFacturacion;
use coral_infra::facturas::FacturaRegistro;
use std::sync::Arc;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::ExtractorUsuario;

use super::acceso::{contexto_factura, membresia_lectura, parsear_uuid_segmento};
use super::consulta::responder_error;
use super::errores::ErrorApi;
use super::proveedor_api::{
    error_proveedor_consulta, referencia_desde_factura, sanitizar_nombre_archivo,
    tipo_documento_desde_kind,
};
use super::solicitud::responder_resultado_ctx;

pub async fn descargar_documento(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, invoice_id, kind)): Path<(String, String, String)>,
) -> impl IntoResponse {
    let Some(ctx) = contexto_factura(
        "descargar_documento",
        &company_id,
        &invoice_id,
        usuario.usuario_id,
    ) else {
        return responder_error(
            "descargar_documento",
            Uuid::nil(),
            None,
            usuario.usuario_id,
            ErrorApi::no_encontrado(),
        )
        .into_response();
    };
    responder_resultado_ctx(
        &ctx,
        descargar_documento_interno(estado, usuario.usuario_id, &company_id, &invoice_id, &kind)
            .await,
    )
}

async fn descargar_documento_interno(
    estado: AppState,
    usuario_id: Uuid,
    company_id: &str,
    invoice_id: &str,
    kind: &str,
) -> Result<(StatusCode, Response), ErrorApi> {
    let (empresa_id, factura_id, tipo) = parsear_descarga(company_id, invoice_id, kind)?;
    ejecutar_descarga(estado, empresa_id, usuario_id, factura_id, tipo).await
}

fn parsear_descarga(
    company_id: &str,
    invoice_id: &str,
    kind: &str,
) -> Result<(Uuid, Uuid, coral_infra::facturacion::TipoDocumento), ErrorApi> {
    let empresa_id = parsear_uuid_segmento(company_id)?;
    let factura_id = parsear_uuid_segmento(invoice_id)?;
    let tipo = tipo_documento_desde_kind(kind)?;
    Ok((empresa_id, factura_id, tipo))
}

async fn ejecutar_descarga(
    estado: AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
    factura_id: Uuid,
    tipo: coral_infra::facturacion::TipoDocumento,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_lectura(&estado, usuario_id, empresa_id).await?;
    let factura = cargar(&estado, empresa_id, usuario_id, factura_id).await?;
    validar_documento_disponible(&factura, tipo)?;
    let proveedor = proveedor(&estado, empresa_id, usuario_id).await?;
    let doc = proveedor
        .descargar_documento(&referencia_desde_factura(&factura), tipo)
        .await
        .map_err(error_proveedor_consulta)?;
    let Some(documento) = doc else {
        return Err(ErrorApi::no_encontrado());
    };
    Ok((
        StatusCode::OK,
        respuesta_binaria(&factura, tipo, documento.bytes, &documento.content_type),
    ))
}

async fn cargar(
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
        Ok(Some(f)) => Ok(f),
        Ok(None) => Err(ErrorApi::no_encontrado()),
        Err(_) => Err(ErrorApi::Interno),
    }
}

fn validar_documento_disponible(
    factura: &FacturaRegistro,
    tipo: coral_infra::facturacion::TipoDocumento,
) -> Result<(), ErrorApi> {
    if factura.estado != EstadoFactura::Authorized {
        return Err(ErrorApi::no_encontrado());
    }
    let disponible = match tipo {
        coral_infra::facturacion::TipoDocumento::Pdf => factura.tiene_pdf,
        coral_infra::facturacion::TipoDocumento::Xml => factura.tiene_xml,
    };
    if disponible {
        Ok(())
    } else {
        Err(ErrorApi::no_encontrado())
    }
}

async fn proveedor(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<Arc<dyn ProveedorFacturacion>, ErrorApi> {
    estado
        .fabrica_proveedor
        .para_empresa(empresa_id, usuario_id)
        .await
        .map_err(error_proveedor_consulta)
}

fn respuesta_binaria(
    factura: &FacturaRegistro,
    tipo: coral_infra::facturacion::TipoDocumento,
    bytes: Vec<u8>,
    content_type: &str,
) -> Response {
    let nombre = nombre_adjunto(factura, tipo);
    let disposition = format!("attachment; filename=\"{nombre}\"");
    let mut resp = Response::new(Body::from(bytes));
    *resp.status_mut() = StatusCode::OK;
    insertar_cabecera(
        resp.headers_mut(),
        header::CONTENT_TYPE,
        content_type,
        "application/octet-stream",
    );
    insertar_cabecera(
        resp.headers_mut(),
        header::CONTENT_DISPOSITION,
        &disposition,
        "attachment",
    );
    impedir_cache_y_olfateo(resp.headers_mut());
    resp
}

fn impedir_cache_y_olfateo(cabeceras: &mut axum::http::HeaderMap) {
    cabeceras.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    cabeceras.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
}

fn nombre_adjunto(
    factura: &FacturaRegistro,
    tipo: coral_infra::facturacion::TipoDocumento,
) -> String {
    let id_texto = factura.id.to_string();
    let base = factura.numero.as_deref().unwrap_or(id_texto.as_str());
    let ext = match tipo {
        coral_infra::facturacion::TipoDocumento::Pdf => "pdf",
        coral_infra::facturacion::TipoDocumento::Xml => "xml",
    };
    format!("{}.{}", sanitizar_nombre_archivo(base), ext)
}

fn insertar_cabecera(
    cabeceras: &mut axum::http::HeaderMap,
    clave: header::HeaderName,
    valor: &str,
    defecto: &'static str,
) {
    cabeceras.insert(
        clave,
        HeaderValue::from_str(valor).unwrap_or(HeaderValue::from_static(defecto)),
    );
}
