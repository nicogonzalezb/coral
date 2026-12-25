use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::Value;
use url::form_urlencoded;

use super::super::{
    normalizar_track_id, Documento, ErrorProveedor, OpcionesDescarga, ReferenciaDocumento,
    TipoDocumento,
};
use super::cliente::ClienteMatias;
use super::transporte::{Peticion, MAX_BYTES_DOCUMENTO};

const FIRMA_ZIP: &[u8] = b"PK\x03\x04";

pub async fn descargar(
    cliente: &ClienteMatias,
    referencia: &ReferenciaDocumento,
    tipo: TipoDocumento,
    opciones: OpcionesDescarga,
) -> Result<Option<Documento>, ErrorProveedor> {
    let operacion = match tipo {
        TipoDocumento::Pdf => "descargar_pdf",
        TipoDocumento::Xml => "descargar_xml",
        TipoDocumento::Attached => "descargar_attached",
    };
    let Some(track) = referencia.cufe.as_deref().and_then(normalizar_track_id) else {
        tracing::warn!(
            operacion,
            empresa_id = %cliente.empresa_id,
            motivo = "cufe_invalido",
            "CUFE inválido en descarga de documento"
        );
        return Err(ErrorProveedor::ConfiguracionIncompleta("CUFE inválido"));
    };
    match tipo {
        TipoDocumento::Pdf => descargar_pdf(cliente, &track, opciones.regenerate).await,
        TipoDocumento::Xml => descargar_xml(cliente, &track).await,
        TipoDocumento::Attached => descargar_attached(cliente, &track, opciones.regenerate).await,
    }
}

async fn descargar_pdf(
    cliente: &ClienteMatias,
    track: &str,
    regenerate: bool,
) -> Result<Option<Documento>, ErrorProveedor> {
    let segmento = codificar_segmento_ruta(track);
    let ruta_base = if regenerate {
        format!("/documents/pdf/{segmento}?regenerate=1")
    } else {
        format!("/documents/pdf/{segmento}")
    };
    let plantilla = if regenerate {
        "/documents/pdf/{trackId}?regenerate=1"
    } else {
        "/documents/pdf/{trackId}"
    };
    let ruta = cliente.ruta_privada(&ruta_base);
    tracing::info!(
        operacion = "descargar_pdf",
        empresa_id = %cliente.empresa_id,
        regenerate,
        "descargando PDF del proveedor"
    );
    let mut peticion =
        Peticion::post_vacio("descargar_pdf", plantilla, ruta).con_max_bytes(MAX_BYTES_DOCUMENTO);
    let resp = cliente.enviar(&mut peticion).await?;
    match resp.estado {
        404 => Ok(None),
        401 | 403 => Err(ErrorProveedor::TokenInvalido),
        429 => Err(ErrorProveedor::Limite {
            retry_after_secs: None,
        }),
        500..=599 => {
            tracing::warn!(
                operacion = "descargar_pdf",
                empresa_id = %cliente.empresa_id,
                estado_http = resp.estado,
                "error transitorio del proveedor al descargar PDF"
            );
            Err(ErrorProveedor::NoDisponible)
        }
        200 => bytes_desde_pdf(&resp.cuerpo).map(Some),
        otro => {
            tracing::warn!(
                operacion = "descargar_pdf",
                empresa_id = %cliente.empresa_id,
                estado_http = otro,
                "estado HTTP inesperado del proveedor al descargar PDF"
            );
            Err(ErrorProveedor::RespuestaInvalida)
        }
    }
}

async fn descargar_xml(
    cliente: &ClienteMatias,
    track: &str,
) -> Result<Option<Documento>, ErrorProveedor> {
    let ruta = cliente.ruta_privada(&format!(
        "/documents/xml/{}",
        codificar_segmento_ruta(track)
    ));
    let mut peticion = Peticion::get("descargar_xml", "/documents/xml/{trackId}", ruta)
        .con_max_bytes(MAX_BYTES_DOCUMENTO);
    let resp = cliente.enviar(&mut peticion).await?;
    match resp.estado {
        404 => Ok(None),
        401 | 403 => Err(ErrorProveedor::TokenInvalido),
        429 => Err(ErrorProveedor::Limite {
            retry_after_secs: None,
        }),
        500..=599 => {
            tracing::warn!(
                operacion = "descargar_xml",
                empresa_id = %cliente.empresa_id,
                estado_http = resp.estado,
                "error transitorio del proveedor al descargar XML"
            );
            Err(ErrorProveedor::NoDisponible)
        }
        200 => {
            if parece_xml(&resp.cuerpo) {
                return Ok(Some(Documento {
                    content_type: "application/xml".to_owned(),
                    bytes: resp.cuerpo,
                }));
            }
            bytes_desde_xml_json(&resp.cuerpo)
        }
        otro => {
            tracing::warn!(
                operacion = "descargar_xml",
                empresa_id = %cliente.empresa_id,
                estado_http = otro,
                "estado HTTP inesperado del proveedor al descargar XML"
            );
            Err(ErrorProveedor::RespuestaInvalida)
        }
    }
}

async fn descargar_attached(
    cliente: &ClienteMatias,
    track: &str,
    regenerar: bool,
) -> Result<Option<Documento>, ErrorProveedor> {
    let segmento = codificar_segmento_ruta(track);
    let ruta = cliente.ruta_privada(&format!("/documents/attached/{segmento}"));
    tracing::info!(
        operacion = "descargar_attached",
        empresa_id = %cliente.empresa_id,
        regenerate = regenerar,
        "descargando adjunto del proveedor"
    );
    let mut peticion = if regenerar {
        Peticion::post_json(
            "descargar_attached",
            "/documents/attached/{trackId}",
            ruta,
            br#"{"regenerate":true}"#.to_vec(),
        )
    } else {
        Peticion::post_vacio("descargar_attached", "/documents/attached/{trackId}", ruta)
    }
    .con_max_bytes(MAX_BYTES_DOCUMENTO);
    let resp = cliente.enviar(&mut peticion).await?;
    match resp.estado {
        404 => Ok(None),
        401 | 403 => Err(ErrorProveedor::TokenInvalido),
        429 => Err(ErrorProveedor::Limite {
            retry_after_secs: None,
        }),
        500..=599 => {
            tracing::warn!(
                operacion = "descargar_attached",
                empresa_id = %cliente.empresa_id,
                estado_http = resp.estado,
                "error transitorio del proveedor al descargar adjunto"
            );
            Err(ErrorProveedor::NoDisponible)
        }
        200 => bytes_desde_attached(&resp.cuerpo).map(Some),
        otro => {
            tracing::warn!(
                operacion = "descargar_attached",
                empresa_id = %cliente.empresa_id,
                estado_http = otro,
                "estado HTTP inesperado del proveedor al descargar adjunto"
            );
            Err(ErrorProveedor::RespuestaInvalida)
        }
    }
}

fn codificar_segmento_ruta(segmento: &str) -> String {
    form_urlencoded::byte_serialize(segmento.as_bytes()).collect()
}

fn bytes_desde_pdf(cuerpo: &[u8]) -> Result<Documento, ErrorProveedor> {
    if let Ok(parsed) = serde_json::from_slice::<Value>(cuerpo) {
        if parsed.get("success").and_then(Value::as_bool) == Some(false) {
            tracing::warn!(
                operacion = "descargar_pdf",
                motivo = "respuesta_success_false",
                "respuesta PDF rechazada por el proveedor"
            );
            return Err(ErrorProveedor::RespuestaInvalida);
        }
        let Some(data) = extraer_pdf_base64(&parsed) else {
            tracing::warn!(
                operacion = "descargar_pdf",
                motivo = "campo_data_ausente",
                "respuesta JSON de PDF sin campo data utilizable"
            );
            return Err(ErrorProveedor::RespuestaInvalida);
        };
        let bytes = STANDARD.decode(data).map_err(|_| {
            tracing::warn!(
                operacion = "descargar_pdf",
                motivo = "base64_invalido",
                "respuesta PDF con base64 inválido"
            );
            ErrorProveedor::RespuestaInvalida
        })?;
        return validar_pdf(bytes);
    }
    validar_pdf(cuerpo.to_vec())
}

fn extraer_pdf_base64(parsed: &Value) -> Option<&str> {
    [parsed.pointer("/pdf/data"), parsed.get("data")]
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .find(|valor| !valor.is_empty())
}

fn validar_pdf(bytes: Vec<u8>) -> Result<Documento, ErrorProveedor> {
    if bytes.starts_with(b"%PDF") {
        Ok(Documento {
            content_type: "application/pdf".to_owned(),
            bytes,
        })
    } else {
        tracing::warn!(
            operacion = "descargar_pdf",
            motivo = "firma_pdf_invalida",
            "contenido recibido no tiene firma PDF válida"
        );
        Err(ErrorProveedor::RespuestaInvalida)
    }
}

fn bytes_desde_xml_json(cuerpo: &[u8]) -> Result<Option<Documento>, ErrorProveedor> {
    let parsed: Value = serde_json::from_slice(cuerpo).map_err(|_| {
        tracing::warn!(
            operacion = "descargar_xml",
            motivo = "json_invalido",
            "respuesta XML del proveedor no es XML ni JSON válido"
        );
        ErrorProveedor::RespuestaInvalida
    })?;
    if parsed.get("success").and_then(Value::as_bool) == Some(false) {
        tracing::warn!(
            operacion = "descargar_xml",
            motivo = "respuesta_success_false",
            "respuesta XML rechazada por el proveedor"
        );
        return Err(ErrorProveedor::RespuestaInvalida);
    }
    let Some(b64) = extraer_xml_base64(&parsed) else {
        tracing::warn!(
            operacion = "descargar_xml",
            motivo = "campo_base64_ausente",
            "respuesta JSON de XML sin campo base64 utilizable"
        );
        return Err(ErrorProveedor::RespuestaInvalida);
    };
    let bytes = STANDARD.decode(b64).map_err(|_| {
        tracing::warn!(
            operacion = "descargar_xml",
            motivo = "base64_invalido",
            "respuesta XML con base64 inválido"
        );
        ErrorProveedor::RespuestaInvalida
    })?;
    if !parece_xml(&bytes) {
        tracing::warn!(
            operacion = "descargar_xml",
            motivo = "contenido_no_xml",
            "contenido decodificado de respuesta XML no parece XML"
        );
        return Err(ErrorProveedor::RespuestaInvalida);
    }
    Ok(Some(Documento {
        content_type: "application/xml".to_owned(),
        bytes,
    }))
}

fn extraer_xml_base64(parsed: &Value) -> Option<&str> {
    [
        parsed.get("XmlBase64Bytes"),
        parsed.get("XmlBytesBase64"),
        parsed.pointer("/content/XmlBytesBase64"),
        parsed.pointer("/content/XmlBase64Bytes"),
    ]
    .into_iter()
    .flatten()
    .filter_map(Value::as_str)
    .map(str::trim)
    .find(|valor| !valor.is_empty())
}

fn bytes_desde_attached(cuerpo: &[u8]) -> Result<Documento, ErrorProveedor> {
    if let Ok(parsed) = serde_json::from_slice::<Value>(cuerpo) {
        if parsed.get("success").and_then(Value::as_bool) == Some(false) {
            return Err(ErrorProveedor::RespuestaInvalida);
        }
        let texto = extraer_campo_attached(&parsed).ok_or(ErrorProveedor::RespuestaInvalida)?;
        if texto_parece_xml(texto) {
            return Ok(Documento {
                content_type: "application/xml".to_owned(),
                bytes: texto.as_bytes().to_vec(),
            });
        }
        let bytes = STANDARD
            .decode(texto.trim())
            .map_err(|_| ErrorProveedor::RespuestaInvalida)?;
        return clasificar_attached_binario(bytes);
    }
    clasificar_attached_binario(cuerpo.to_vec())
}

fn extraer_campo_attached(parsed: &Value) -> Option<&str> {
    match parsed.get("attachedDocument")? {
        Value::String(texto) => {
            let limpio = texto.trim();
            (!limpio.is_empty()).then_some(limpio)
        }
        Value::Object(mapa) => ["data", "xml", "content"].into_iter().find_map(|clave| {
            mapa.get(clave)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|valor| !valor.is_empty())
        }),
        _ => None,
    }
}

fn clasificar_attached_binario(bytes: Vec<u8>) -> Result<Documento, ErrorProveedor> {
    if bytes.starts_with(FIRMA_ZIP) {
        return Ok(Documento {
            content_type: "application/zip".to_owned(),
            bytes,
        });
    }
    if parece_xml(&bytes) {
        return Ok(Documento {
            content_type: "application/xml".to_owned(),
            bytes,
        });
    }
    Err(ErrorProveedor::RespuestaInvalida)
}

fn parece_xml(cuerpo: &[u8]) -> bool {
    let inicio = String::from_utf8_lossy(&cuerpo[..cuerpo.len().min(32)]);
    texto_parece_xml(&inicio)
}

fn texto_parece_xml(texto: &str) -> bool {
    texto
        .trim_start_matches('\u{FEFF}')
        .trim_start()
        .starts_with('<')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_json_sin_data_es_invalido() {
        assert!(bytes_desde_pdf(br#"{"message":"error"}"#).is_err());
    }

    #[test]
    fn pdf_bytes_sin_firma_es_invalido() {
        assert!(bytes_desde_pdf(b"not-a-pdf").is_err());
    }

    #[test]
    fn pdf_bytes_con_firma_ok() {
        let doc = bytes_desde_pdf(b"%PDF-1.4").expect("pdf");
        assert_eq!(doc.content_type, "application/pdf");
    }

    #[test]
    fn pdf_json_con_data_en_raiz_ok() {
        let b64 = STANDARD.encode(b"%PDF-1.4");
        let cuerpo = format!(r#"{{"path":"pdf/1.pdf","url":"https://x/1.pdf","data":"{b64}"}}"#);
        let doc = bytes_desde_pdf(cuerpo.as_bytes()).expect("pdf raiz");
        assert_eq!(doc.content_type, "application/pdf");
        assert_eq!(doc.bytes, b"%PDF-1.4");
    }

    #[test]
    fn pdf_json_fallback_a_data_raiz_cuando_pdf_data_es_null_o_vacio() {
        let b64 = STANDARD.encode(b"%PDF-1.4");
        for cuerpo in [
            format!(r#"{{"pdf":{{"data":null}},"data":"{b64}"}}"#),
            format!(r#"{{"pdf":{{"data":""}},"data":"{b64}"}}"#),
            format!(r#"{{"pdf":{{"data":"   "}},"data":"{b64}"}}"#),
        ] {
            let doc = bytes_desde_pdf(cuerpo.as_bytes()).expect("pdf fallback raiz");
            assert_eq!(doc.content_type, "application/pdf");
            assert_eq!(doc.bytes, b"%PDF-1.4");
        }
    }

    #[test]
    fn pdf_json_success_false_es_invalido() {
        let b64 = STANDARD.encode(b"%PDF-1.4");
        let cuerpo = format!(r#"{{"success":false,"data":"{b64}"}}"#);
        assert!(bytes_desde_pdf(cuerpo.as_bytes()).is_err());
    }

    #[test]
    fn xml_json_sin_campo_base64_es_invalido() {
        assert!(bytes_desde_xml_json(br#"{"otro":1}"#).is_err());
    }

    #[test]
    fn xml_json_base64_no_xml_es_invalido() {
        let b64 = STANDARD.encode(b"no es xml");
        let cuerpo = format!(r#"{{"content":{{"XmlBytesBase64":"{b64}"}}}}"#);
        assert!(bytes_desde_xml_json(cuerpo.as_bytes()).is_err());
    }

    #[test]
    fn xml_json_con_content_xml_bytes_base64_ok() {
        let xml = b"<?xml version=\"1.0\"?><Invoice/>";
        let b64 = STANDARD.encode(xml);
        let cuerpo = format!(
            r#"{{"message":"ok","content":{{"Code":"100","XmlBytesBase64":"{b64}"}}}}"#
        );
        let doc = bytes_desde_xml_json(cuerpo.as_bytes())
            .expect("xml content")
            .expect("doc");
        assert_eq!(doc.content_type, "application/xml");
        assert_eq!(doc.bytes, xml);
    }

    #[test]
    fn xml_json_con_xml_bytes_base64_en_raiz_ok() {
        let xml = b"<?xml version=\"1.0\"?><Invoice/>";
        let b64 = STANDARD.encode(xml);
        let cuerpo = format!(r#"{{"XmlBytesBase64":"{b64}"}}"#);
        let doc = bytes_desde_xml_json(cuerpo.as_bytes())
            .expect("xml raiz")
            .expect("doc");
        assert_eq!(doc.content_type, "application/xml");
        assert_eq!(doc.bytes, xml);
    }

    #[test]
    fn xml_con_bom_utf8_es_reconocido_en_crudo_y_en_json() {
        let xml = "\u{FEFF}<?xml version=\"1.0\"?><Invoice/>".as_bytes();
        assert!(parece_xml(xml));

        let b64 = STANDARD.encode(xml);
        let cuerpo = format!(r#"{{"XmlBytesBase64":"{b64}"}}"#);
        let doc = bytes_desde_xml_json(cuerpo.as_bytes())
            .expect("xml bom json")
            .expect("doc");
        assert_eq!(doc.content_type, "application/xml");
        assert_eq!(doc.bytes, xml);

        let attached = br#"{"success":true,"attachedDocument":"\uFEFF<AttachedDocument/>"}"#;
        let doc_attached = bytes_desde_attached(attached).expect("attached bom");
        assert_eq!(doc_attached.content_type, "application/xml");
    }

    #[test]
    fn attached_json_xml_directo_ok() {
        let cuerpo = br#"{"success":true,"attachedDocument":"  <AttachedDocument/>  "}"#;
        let doc = bytes_desde_attached(cuerpo).expect("xml directo");
        assert_eq!(doc.content_type, "application/xml");
        assert_eq!(doc.bytes, b"<AttachedDocument/>");
    }

    #[test]
    fn attached_json_base64_xml_ok() {
        let xml = b"<?xml version=\"1.0\"?><AttachedDocument/>";
        let b64 = STANDARD.encode(xml);
        let cuerpo = format!(r#"{{"attachedDocument":"{b64}"}}"#);
        let doc = bytes_desde_attached(cuerpo.as_bytes()).expect("base64 xml");
        assert_eq!(doc.content_type, "application/xml");
        assert_eq!(doc.bytes, xml);
    }

    #[test]
    fn attached_json_base64_zip_ok() {
        let zip = b"PK\x03\x04contenido-zip";
        let b64 = STANDARD.encode(zip);
        let cuerpo = format!(r#"{{"attachedDocument":"{b64}"}}"#);
        let doc = bytes_desde_attached(cuerpo.as_bytes()).expect("base64 zip");
        assert_eq!(doc.content_type, "application/zip");
        assert_eq!(doc.bytes, zip);
    }

    #[test]
    fn attached_json_objeto_data_xml_content_ok() {
        let xml = b"<AttachedDocument/>";
        let b64 = STANDARD.encode(xml);
        for campo in ["data", "xml", "content"] {
            let cuerpo = format!(r#"{{"attachedDocument":{{"{campo}":"{b64}"}}}}"#);
            let doc = bytes_desde_attached(cuerpo.as_bytes()).expect("objeto valido");
            assert_eq!(doc.content_type, "application/xml");
            assert_eq!(doc.bytes, xml);
        }
    }

    #[test]
    fn attached_json_success_false_es_invalido() {
        let cuerpo = br#"{"success":false,"attachedDocument":"<AttachedDocument/>"}"#;
        assert!(matches!(
            bytes_desde_attached(cuerpo),
            Err(ErrorProveedor::RespuestaInvalida)
        ));
    }

    #[test]
    fn attached_json_invalido_o_vacio_es_rechazado() {
        for cuerpo in [
            br#"{"attachedDocument":null}"#.as_slice(),
            br#"{"attachedDocument":""}"#.as_slice(),
            br#"{"attachedDocument":"   "}"#.as_slice(),
            br#"{"attachedDocument":123}"#.as_slice(),
            br#"{"attachedDocument":{}}"#.as_slice(),
            br#"{"attachedDocument":{"otro":"<AttachedDocument/>"}}"#.as_slice(),
            br#"{"attachedDocument":"no-es-base64!!!"}"#.as_slice(),
            br#"{"attachedDocument":"aG9sYSBtdW5kbw=="}"#.as_slice(),
            br#"{"otro":"valor"}"#.as_slice(),
        ] {
            assert!(matches!(
                bytes_desde_attached(cuerpo),
                Err(ErrorProveedor::RespuestaInvalida)
            ));
        }
    }

    #[test]
    fn attached_binario_zip_y_xml_ok() {
        let zip = b"PK\x03\x04archivo-binario";
        let doc_zip = bytes_desde_attached(zip).expect("zip binario");
        assert_eq!(doc_zip.content_type, "application/zip");
        assert_eq!(doc_zip.bytes, zip);

        let xml = b"  <?xml version=\"1.0\"?><AttachedDocument/>";
        let doc_xml = bytes_desde_attached(xml).expect("xml binario");
        assert_eq!(doc_xml.content_type, "application/xml");
        assert_eq!(doc_xml.bytes, xml);
    }

    #[test]
    fn attached_binario_desconocido_es_invalido() {
        assert!(matches!(
            bytes_desde_attached(b"%PDF-1.4"),
            Err(ErrorProveedor::RespuestaInvalida)
        ));
        assert!(matches!(
            bytes_desde_attached(b"texto-plano"),
            Err(ErrorProveedor::RespuestaInvalida)
        ));
    }
}
