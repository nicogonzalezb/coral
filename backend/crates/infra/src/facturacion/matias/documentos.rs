use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::Value;
use url::form_urlencoded;

use super::super::{Documento, ErrorProveedor, ReferenciaDocumento, TipoDocumento};
use super::cliente::ClienteMatias;
use super::transporte::{Peticion, MAX_BYTES_DOCUMENTO};

pub async fn descargar(
    cliente: &ClienteMatias,
    referencia: &ReferenciaDocumento,
    tipo: TipoDocumento,
) -> Result<Option<Documento>, ErrorProveedor> {
    let track = referencia.cufe.as_deref().filter(|s| !s.is_empty()).ok_or(
        ErrorProveedor::ConfiguracionIncompleta("falta CUFE del documento"),
    )?;
    match tipo {
        TipoDocumento::Pdf => descargar_pdf(cliente, track).await,
        TipoDocumento::Xml => descargar_xml(cliente, track).await,
    }
}

async fn descargar_pdf(
    cliente: &ClienteMatias,
    track: &str,
) -> Result<Option<Documento>, ErrorProveedor> {
    let ruta = cliente.ruta_privada(&format!(
        "/documents/pdf/{}",
        codificar_segmento_ruta(track)
    ));
    let mut peticion = Peticion::post_vacio("descargar_pdf", "/documents/pdf/{trackId}", ruta)
        .con_max_bytes(MAX_BYTES_DOCUMENTO);
    let resp = cliente.enviar(&mut peticion).await?;
    if resp.estado == 404 {
        return Ok(None);
    }
    if resp.estado != 200 {
        return Err(ErrorProveedor::RespuestaInvalida);
    }
    bytes_desde_pdf(&resp.cuerpo).map(Some)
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
    if resp.estado == 404 {
        return Ok(None);
    }
    if resp.estado != 200 {
        return Err(ErrorProveedor::RespuestaInvalida);
    }
    if parece_xml(&resp.cuerpo) {
        return Ok(Some(Documento {
            content_type: "application/xml".to_owned(),
            bytes: resp.cuerpo,
        }));
    }
    bytes_desde_base64_campo(&resp.cuerpo, "XmlBase64Bytes")
}

fn codificar_segmento_ruta(segmento: &str) -> String {
    form_urlencoded::byte_serialize(segmento.as_bytes()).collect()
}

fn bytes_desde_pdf(cuerpo: &[u8]) -> Result<Documento, ErrorProveedor> {
    if let Ok(parsed) = serde_json::from_slice::<Value>(cuerpo) {
        if let Some(data) = parsed.pointer("/pdf/data").and_then(|v| v.as_str()) {
            let bytes = STANDARD
                .decode(data)
                .map_err(|_| ErrorProveedor::RespuestaInvalida)?;
            return validar_pdf(bytes);
        }
        return Err(ErrorProveedor::RespuestaInvalida);
    }
    validar_pdf(cuerpo.to_vec())
}

fn validar_pdf(bytes: Vec<u8>) -> Result<Documento, ErrorProveedor> {
    if bytes.starts_with(b"%PDF") {
        Ok(Documento {
            content_type: "application/pdf".to_owned(),
            bytes,
        })
    } else {
        Err(ErrorProveedor::RespuestaInvalida)
    }
}

fn bytes_desde_base64_campo(
    cuerpo: &[u8],
    campo: &str,
) -> Result<Option<Documento>, ErrorProveedor> {
    let parsed: Value =
        serde_json::from_slice(cuerpo).map_err(|_| ErrorProveedor::RespuestaInvalida)?;
    let Some(b64) = parsed.get(campo).and_then(|v| v.as_str()) else {
        return Err(ErrorProveedor::RespuestaInvalida);
    };
    let bytes = STANDARD
        .decode(b64)
        .map_err(|_| ErrorProveedor::RespuestaInvalida)?;
    Ok(Some(Documento {
        content_type: "application/xml".to_owned(),
        bytes,
    }))
}

fn parece_xml(cuerpo: &[u8]) -> bool {
    let inicio = String::from_utf8_lossy(&cuerpo[..cuerpo.len().min(32)]);
    inicio.trim_start().starts_with('<')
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
    fn xml_json_sin_campo_base64_es_invalido() {
        assert!(bytes_desde_base64_campo(br#"{"otro":1}"#, "XmlBase64Bytes").is_err());
    }
}
