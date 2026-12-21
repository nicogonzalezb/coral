use axum::body::Body;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::{ErrorCampo, EstadoFactura};
use coral_infra::facturacion::{OpcionesDescarga, ProveedorFacturacion, TipoDocumento};
use coral_infra::facturas::FacturaRegistro;
use serde::Deserialize;
use serde_json::json;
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

#[derive(Deserialize)]
pub struct ParametrosDescargaDocumento {
    pub regenerate: Option<String>,
}

pub async fn descargar_documento(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
    Path((company_id, invoice_id, kind)): Path<(String, String, String)>,
    query: Result<Query<ParametrosDescargaDocumento>, QueryRejection>,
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
    let params = query.ok().map(|Query(p)| p);
    responder_resultado_ctx(
        &ctx,
        descargar_documento_interno(
            estado,
            usuario.usuario_id,
            &company_id,
            &invoice_id,
            &kind,
            params,
        )
        .await,
    )
}

async fn descargar_documento_interno(
    estado: AppState,
    usuario_id: Uuid,
    company_id: &str,
    invoice_id: &str,
    kind: &str,
    params: Option<ParametrosDescargaDocumento>,
) -> Result<(StatusCode, Response), ErrorApi> {
    let (empresa_id, factura_id, tipo) = parsear_descarga(company_id, invoice_id, kind)?;
    ejecutar_descarga(estado, empresa_id, usuario_id, factura_id, tipo, params).await
}

fn parsear_descarga(
    company_id: &str,
    invoice_id: &str,
    kind: &str,
) -> Result<(Uuid, Uuid, TipoDocumento), ErrorApi> {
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
    tipo: TipoDocumento,
    params: Option<ParametrosDescargaDocumento>,
) -> Result<(StatusCode, Response), ErrorApi> {
    membresia_lectura(&estado, usuario_id, empresa_id).await?;
    let Some(params) = params else {
        return Err(error_campo_regenerate(
            "El parámetro regenerate debe ser true o false.",
        ));
    };
    let regenerate = validar_regenerate(params.regenerate.as_deref(), tipo)?;
    let factura = cargar(&estado, empresa_id, usuario_id, factura_id).await?;
    validar_documento_disponible(&factura, tipo)?;
    tracing::info!(
        operacion = "descargar_documento",
        empresa_id = %empresa_id,
        factura_id = %factura_id,
        usuario_id = %usuario_id,
        tipo = ?tipo,
        regenerate,
        "descargando documento de factura"
    );
    let proveedor = proveedor(&estado, empresa_id, usuario_id).await?;
    let doc = proveedor
        .descargar_documento(
            &referencia_desde_factura(&factura),
            tipo,
            OpcionesDescarga { regenerate },
        )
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

fn validar_regenerate(valor: Option<&str>, tipo: TipoDocumento) -> Result<bool, ErrorApi> {
    let regenerate = match valor {
        None | Some("false") => false,
        Some("true") => true,
        Some(_) => {
            return Err(error_campo_regenerate(
                "El parámetro regenerate debe ser true o false.",
            ));
        }
    };
    if tipo == TipoDocumento::Xml && regenerate {
        return Err(error_campo_regenerate(
            "El parámetro regenerate solo aplica para documentos PDF y attached.",
        ));
    }
    Ok(regenerate)
}

fn error_campo_regenerate(mensaje: &str) -> ErrorApi {
    ErrorApi::Validacion(vec![ErrorCampo::nuevo(
        vec![json!("query"), json!("regenerate")],
        mensaje,
    )])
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
    tipo: TipoDocumento,
) -> Result<(), ErrorApi> {
    if factura.estado != EstadoFactura::Authorized {
        return Err(ErrorApi::no_encontrado());
    }
    let disponible = match tipo {
        TipoDocumento::Pdf => factura.tiene_pdf,
        TipoDocumento::Xml => factura.tiene_xml,
        TipoDocumento::Attached => true,
    };
    let tiene_cufe = factura
        .cufe
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_some();
    if disponible && tiene_cufe {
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
    tipo: TipoDocumento,
    bytes: Vec<u8>,
    content_type: &str,
) -> Response {
    let nombre = nombre_adjunto(factura, tipo, content_type);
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

fn nombre_adjunto(factura: &FacturaRegistro, tipo: TipoDocumento, content_type: &str) -> String {
    let id_texto = factura.id.to_string();
    let base = sanitizar_nombre_archivo(factura.numero.as_deref().unwrap_or(id_texto.as_str()));
    match tipo {
        TipoDocumento::Pdf => format!("{base}.pdf"),
        TipoDocumento::Xml => format!("{base}.xml"),
        TipoDocumento::Attached => {
            let ext = if es_zip(content_type) { "zip" } else { "xml" };
            format!("{base}-attached.{ext}")
        }
    }
}

fn es_zip(content_type: &str) -> bool {
    let mime = content_type.split(';').next().map(str::trim).unwrap_or("");
    mime.eq_ignore_ascii_case("application/zip")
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

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use coral_domain::facturas::{
        Borrador, ClienteBorrador, EstadoFactura, FormaPago, MetodoPago, TipoOrganizacion, Totales,
    };
    use rust_decimal::Decimal;
    use serde_json::json;
    use uuid::Uuid;

    use super::{nombre_adjunto, validar_documento_disponible, validar_regenerate};
    use crate::facturas::errores::ErrorApi;
    use coral_infra::facturacion::TipoDocumento;
    use coral_infra::facturas::FacturaRegistro;

    fn factura_prueba(
        estado: EstadoFactura,
        tiene_pdf: bool,
        tiene_xml: bool,
        cufe: Option<&str>,
    ) -> FacturaRegistro {
        let ahora = Utc::now();
        FacturaRegistro {
            id: Uuid::new_v4(),
            empresa_id: Uuid::new_v4(),
            estado,
            numero: Some("FV-1".to_owned()),
            payload: Borrador {
                issue_date: "2026-01-01".to_owned(),
                due_date: None,
                currency: "COP".to_owned(),
                payment_form: FormaPago::Cash,
                payment_method: MetodoPago::Cash,
                customer: ClienteBorrador {
                    document_type: "13".to_owned(),
                    document_number: "123456789".to_owned(),
                    name: "Cliente Prueba".to_owned(),
                    email: "cliente@ejemplo.co".to_owned(),
                    address: "Calle 1".to_owned(),
                    city: "Bogota".to_owned(),
                    phone: "3000000000".to_owned(),
                    dv: String::new(),
                    type_organization: TipoOrganizacion::Person,
                },
                items: Vec::new(),
                notes: String::new(),
            },
            totales: Totales {
                subtotal: Decimal::ZERO,
                descuento: Decimal::ZERO,
                impuesto: Decimal::ZERO,
                total: Decimal::ZERO,
            },
            clave_idempotencia: None,
            referencia_proveedor: Some("ref-1".to_owned()),
            cufe: cufe.map(str::to_owned),
            mensaje_proveedor: None,
            tiene_pdf,
            tiene_xml,
            created_at: ahora,
            updated_at: ahora,
            created_by: Uuid::new_v4(),
            contenido_bloqueado: false,
            codigo_resultado: None,
            errores_validacion: Vec::new(),
        }
    }

    #[test]
    fn validar_regenerate_acepta_valores_validos_pdf_y_xml() {
        assert!(!validar_regenerate(None, TipoDocumento::Pdf).unwrap());
        assert!(!validar_regenerate(Some("false"), TipoDocumento::Pdf).unwrap());
        assert!(validar_regenerate(Some("true"), TipoDocumento::Pdf).unwrap());
        assert!(!validar_regenerate(None, TipoDocumento::Xml).unwrap());
        assert!(!validar_regenerate(Some("false"), TipoDocumento::Xml).unwrap());
    }

    #[test]
    fn validar_regenerate_rechaza_valor_invalido_con_loc_query_regenerate() {
        for invalido in ["invalid", "1", "0", "", "TRUE"] {
            let err = validar_regenerate(Some(invalido), TipoDocumento::Pdf).unwrap_err();
            match err {
                ErrorApi::Validacion(errores) => {
                    assert_eq!(errores.len(), 1);
                    assert_eq!(errores[0].loc, vec![json!("query"), json!("regenerate")]);
                }
                otro => panic!("se esperaba Validacion, se obtuvo {otro:?}"),
            }
        }
    }

    #[test]
    fn validar_regenerate_rechaza_true_en_xml() {
        let err = validar_regenerate(Some("true"), TipoDocumento::Xml).unwrap_err();
        match err {
            ErrorApi::Validacion(errores) => {
                assert_eq!(errores.len(), 1);
                assert_eq!(errores[0].loc, vec![json!("query"), json!("regenerate")]);
            }
            otro => panic!("se esperaba Validacion, se obtuvo {otro:?}"),
        }
    }

    #[test]
    fn validar_documento_disponible_exige_autorizada_bandera_y_cufe() {
        let valida = factura_prueba(EstadoFactura::Authorized, true, true, Some("cufe-123"));
        assert!(validar_documento_disponible(&valida, TipoDocumento::Pdf).is_ok());
        assert!(validar_documento_disponible(&valida, TipoDocumento::Xml).is_ok());

        let borrador = factura_prueba(EstadoFactura::Draft, true, true, Some("cufe-123"));
        assert!(matches!(
            validar_documento_disponible(&borrador, TipoDocumento::Pdf),
            Err(ErrorApi::NoEncontrado)
        ));

        let sin_pdf = factura_prueba(EstadoFactura::Authorized, false, true, Some("cufe-123"));
        assert!(matches!(
            validar_documento_disponible(&sin_pdf, TipoDocumento::Pdf),
            Err(ErrorApi::NoEncontrado)
        ));

        let sin_xml = factura_prueba(EstadoFactura::Authorized, true, false, Some("cufe-123"));
        assert!(matches!(
            validar_documento_disponible(&sin_xml, TipoDocumento::Xml),
            Err(ErrorApi::NoEncontrado)
        ));

        let sin_cufe = factura_prueba(EstadoFactura::Authorized, true, true, None);
        assert!(matches!(
            validar_documento_disponible(&sin_cufe, TipoDocumento::Pdf),
            Err(ErrorApi::NoEncontrado)
        ));

        let cufe_vacio = factura_prueba(EstadoFactura::Authorized, true, true, Some(""));
        assert!(matches!(
            validar_documento_disponible(&cufe_vacio, TipoDocumento::Pdf),
            Err(ErrorApi::NoEncontrado)
        ));

        let cufe_espacios = factura_prueba(EstadoFactura::Authorized, true, true, Some("   "));
        assert!(matches!(
            validar_documento_disponible(&cufe_espacios, TipoDocumento::Pdf),
            Err(ErrorApi::NoEncontrado)
        ));
    }

    #[test]
    fn validar_regenerate_acepta_valores_validos_en_attached() {
        assert!(!validar_regenerate(None, TipoDocumento::Attached).unwrap());
        assert!(!validar_regenerate(Some("false"), TipoDocumento::Attached).unwrap());
        assert!(validar_regenerate(Some("true"), TipoDocumento::Attached).unwrap());

        let err = validar_regenerate(Some("invalid"), TipoDocumento::Attached).unwrap_err();
        match err {
            ErrorApi::Validacion(errores) => {
                assert_eq!(errores.len(), 1);
                assert_eq!(errores[0].loc, vec![json!("query"), json!("regenerate")]);
            }
            otro => panic!("se esperaba Validacion, se obtuvo {otro:?}"),
        }
    }

    #[test]
    fn validar_documento_disponible_attached_exige_autorizada_y_cufe_sin_banderas() {
        let sin_pdf_ni_xml =
            factura_prueba(EstadoFactura::Authorized, false, false, Some("cufe-123"));
        assert!(validar_documento_disponible(&sin_pdf_ni_xml, TipoDocumento::Attached).is_ok());

        let borrador = factura_prueba(EstadoFactura::Draft, true, true, Some("cufe-123"));
        assert!(matches!(
            validar_documento_disponible(&borrador, TipoDocumento::Attached),
            Err(ErrorApi::NoEncontrado)
        ));

        let sin_cufe = factura_prueba(EstadoFactura::Authorized, true, true, None);
        assert!(matches!(
            validar_documento_disponible(&sin_cufe, TipoDocumento::Attached),
            Err(ErrorApi::NoEncontrado)
        ));

        let cufe_vacio = factura_prueba(EstadoFactura::Authorized, true, true, Some(""));
        assert!(matches!(
            validar_documento_disponible(&cufe_vacio, TipoDocumento::Attached),
            Err(ErrorApi::NoEncontrado)
        ));

        let cufe_espacios = factura_prueba(EstadoFactura::Authorized, true, true, Some("   "));
        assert!(matches!(
            validar_documento_disponible(&cufe_espacios, TipoDocumento::Attached),
            Err(ErrorApi::NoEncontrado)
        ));
    }

    #[test]
    fn nombre_adjunto_genera_extension_correcta_para_pdf_xml_y_attached() {
        let factura = factura_prueba(EstadoFactura::Authorized, true, true, Some("cufe-123"));
        assert_eq!(
            nombre_adjunto(&factura, TipoDocumento::Pdf, "application/pdf"),
            "FV-1.pdf"
        );
        assert_eq!(
            nombre_adjunto(&factura, TipoDocumento::Xml, "application/xml"),
            "FV-1.xml"
        );
        assert_eq!(
            nombre_adjunto(&factura, TipoDocumento::Attached, "application/xml"),
            "FV-1-attached.xml"
        );
        assert_eq!(
            nombre_adjunto(
                &factura,
                TipoDocumento::Attached,
                "application/xml; charset=utf-8"
            ),
            "FV-1-attached.xml"
        );
        assert_eq!(
            nombre_adjunto(&factura, TipoDocumento::Attached, "application/zip"),
            "FV-1-attached.zip"
        );
        assert_eq!(
            nombre_adjunto(
                &factura,
                TipoDocumento::Attached,
                "APPLICATION/ZIP; charset=binary"
            ),
            "FV-1-attached.zip"
        );
    }
}
