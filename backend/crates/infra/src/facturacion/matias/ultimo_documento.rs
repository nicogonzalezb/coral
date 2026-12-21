use rust_decimal::Decimal;
use serde_json::Value;
use url::form_urlencoded;
use uuid::Uuid;

use super::super::{
    normalizar_prefijo, normalizar_resolucion, ConsultaUltimoDocumento, ErrorProveedor,
    UltimoDocumentoValido,
};
use super::cliente::ClienteMatias;
use super::respuestas::referencia_segura;
use super::transporte::Peticion;

pub async fn consultar_ultimo_documento(
    cliente: &ClienteMatias,
    consulta: &ConsultaUltimoDocumento,
) -> Result<Option<UltimoDocumentoValido>, ErrorProveedor> {
    let Some(resolucion) = normalizar_resolucion(&consulta.resolution) else {
        tracing::warn!(
            operacion = "consultar_ultimo_documento",
            empresa_id = %cliente.empresa_id,
            motivo = "resolucion_invalida",
            "resolución inválida en consulta de último documento"
        );
        return Err(ErrorProveedor::ConfiguracionIncompleta(
            "resolución inválida",
        ));
    };
    let prefijo = match consulta.prefix.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(valor) => match normalizar_prefijo(valor) {
            Some(limpio) => Some(limpio),
            None => {
                tracing::warn!(
                    operacion = "consultar_ultimo_documento",
                    empresa_id = %cliente.empresa_id,
                    motivo = "prefijo_invalido",
                    "prefijo inválido en consulta de último documento"
                );
                return Err(ErrorProveedor::ConfiguracionIncompleta("prefijo inválido"));
            }
        },
    };
    let query = construir_query(&resolucion, prefijo.as_deref());
    let ruta = cliente.ruta_privada(&format!("/documents/last{query}"));
    let mut peticion = Peticion::get("consultar_ultimo_documento", "/documents/last", ruta);
    let resp = cliente.enviar(&mut peticion).await?;
    match resp.estado {
        404 => {
            registrar_no_encontrado(cliente.empresa_id);
            Ok(None)
        }
        401 | 403 => Err(ErrorProveedor::TokenInvalido),
        429 => Err(ErrorProveedor::Limite {
            retry_after_secs: None,
        }),
        500..=599 => {
            tracing::warn!(
                operacion = "consultar_ultimo_documento",
                empresa_id = %cliente.empresa_id,
                estado_http = resp.estado,
                "error transitorio del proveedor en consulta de último documento"
            );
            Err(ErrorProveedor::NoDisponible)
        }
        200 => {
            let resultado = mapear_respuesta_con_empresa(Some(cliente.empresa_id), &resp.cuerpo)?;
            match &resultado {
                Some(doc) => registrar_encontrado(cliente.empresa_id, doc),
                None => registrar_no_encontrado(cliente.empresa_id),
            }
            Ok(resultado)
        }
        otro => {
            registrar_respuesta_invalida(
                Some(cliente.empresa_id),
                "estado_http_inesperado",
                Some(otro),
            );
            Err(ErrorProveedor::RespuestaInvalida)
        }
    }
}

fn construir_query(resolucion: &str, prefijo: Option<&str>) -> String {
    let mut buf = String::new();
    {
        let mut serializador = form_urlencoded::Serializer::new(&mut buf);
        serializador.append_pair("resolution", resolucion);
        if let Some(prefijo) = prefijo {
            serializador.append_pair("prefix", prefijo);
        }
        serializador.finish();
    }
    format!("?{buf}")
}

fn registrar_no_encontrado(empresa_id: Uuid) {
    tracing::info!(
        operacion = "consultar_ultimo_documento",
        empresa_id = %empresa_id,
        encontrado = false,
        "sin último documento válido para la resolución consultada"
    );
}

fn registrar_encontrado(empresa_id: Uuid, doc: &UltimoDocumentoValido) {
    tracing::info!(
        operacion = "consultar_ultimo_documento",
        empresa_id = %empresa_id,
        encontrado = true,
        document_number = ?doc.document_number,
        prefix = ?doc.prefix,
        resolution = ?doc.resolution,
        is_valid = ?doc.is_valid,
        tiene_document_key = doc.document_key.is_some(),
        "último documento válido consultado en proveedor"
    );
}

fn registrar_respuesta_invalida(
    empresa_id: Option<Uuid>,
    motivo: &'static str,
    estado_http: Option<u16>,
) {
    tracing::warn!(
        operacion = "consultar_ultimo_documento",
        empresa_id = ?empresa_id,
        motivo,
        estado_http,
        "respuesta inválida en consulta de último documento del proveedor"
    );
}

#[cfg(test)]
fn mapear_respuesta(cuerpo: &[u8]) -> Result<Option<UltimoDocumentoValido>, ErrorProveedor> {
    mapear_respuesta_con_empresa(None, cuerpo)
}

fn mapear_respuesta_con_empresa(
    empresa_id: Option<Uuid>,
    cuerpo: &[u8],
) -> Result<Option<UltimoDocumentoValido>, ErrorProveedor> {
    let valor: Value = match serde_json::from_slice(cuerpo) {
        Ok(v) => v,
        Err(_) => {
            registrar_respuesta_invalida(empresa_id, "json_invalido", None);
            return Err(ErrorProveedor::RespuestaInvalida);
        }
    };
    if !valor.is_object() {
        registrar_respuesta_invalida(empresa_id, "envoltorio_no_objeto", None);
        return Err(ErrorProveedor::RespuestaInvalida);
    }
    if let Some(success) = valor.get("success") {
        if success != &Value::Bool(true) {
            registrar_respuesta_invalida(empresa_id, "success_no_verdadero", None);
            return Err(ErrorProveedor::RespuestaInvalida);
        }
    }
    if let Some(data_records) = valor.get("dataRecords") {
        if data_records.is_null() {
            return Ok(None);
        }
        let Some(objeto) = data_records.as_object() else {
            registrar_respuesta_invalida(empresa_id, "data_records_invalido", None);
            return Err(ErrorProveedor::RespuestaInvalida);
        };
        let Some(contenido) = objeto.get("data") else {
            registrar_respuesta_invalida(empresa_id, "data_records_sin_data", None);
            return Err(ErrorProveedor::RespuestaInvalida);
        };
        return evaluar_contenido(empresa_id, contenido);
    }
    if let Some(data_record) = valor.get("dataRecord") {
        return evaluar_contenido(empresa_id, data_record);
    }
    if let Some(data) = valor.get("data") {
        return evaluar_contenido(empresa_id, data);
    }
    registrar_respuesta_invalida(empresa_id, "envoltorio_sin_datos", None);
    Err(ErrorProveedor::RespuestaInvalida)
}

fn evaluar_contenido(
    empresa_id: Option<Uuid>,
    contenido: &Value,
) -> Result<Option<UltimoDocumentoValido>, ErrorProveedor> {
    match contenido {
        Value::Null => Ok(None),
        Value::Array(arr) if arr.is_empty() => Ok(None),
        Value::Object(obj) if obj.is_empty() => Ok(None),
        Value::Object(_) => Ok(Some(mapear_documento(empresa_id, contenido)?)),
        _ => {
            registrar_respuesta_invalida(empresa_id, "contenido_invalido", None);
            Err(ErrorProveedor::RespuestaInvalida)
        }
    }
}

fn campo_no_nulo<'a>(doc: &'a Value, claves: &[&str]) -> Option<&'a Value> {
    claves
        .iter()
        .find_map(|clave| doc.get(*clave).filter(|v| !v.is_null()))
}

fn mapear_documento(
    empresa_id: Option<Uuid>,
    doc: &Value,
) -> Result<UltimoDocumentoValido, ErrorProveedor> {
    let uuid = doc
        .get("uuid")
        .and_then(Value::as_str)
        .and_then(referencia_segura);
    let document_number = texto_opcional(campo_no_nulo(doc, &["document_number", "number"]));
    let prefix = texto_opcional(doc.get("prefix"));
    let resolution =
        texto_o_entero_opcional(campo_no_nulo(doc, &["resolution", "resolution_number"]));
    let document_key = texto_opcional(campo_no_nulo(
        doc,
        &["document_key", "XmlDocumentKey", "xml_document_key"],
    ));
    let invoice_date = texto_opcional(campo_no_nulo(doc, &["invoice_date", "issue_date"]));
    let Ok(is_valid) = leer_is_valid_opcional(doc.get("is_valid")) else {
        registrar_respuesta_invalida(empresa_id, "is_valid_invalido", None);
        return Err(ErrorProveedor::RespuestaInvalida);
    };
    let status = texto_o_entero_opcional(campo_no_nulo(doc, &["status", "validation_state"]));
    let Ok(resend) = leer_resend_opcional(doc.get("resend")) else {
        registrar_respuesta_invalida(empresa_id, "resend_invalido", None);
        return Err(ErrorProveedor::RespuestaInvalida);
    };
    let total_valor = doc
        .pointer("/jsonData/legal_monetary_totals/payable_amount")
        .filter(|v| !v.is_null())
        .or_else(|| campo_no_nulo(doc, &["payable_amount", "total"]));
    let Ok(total) = leer_total_opcional(total_valor) else {
        registrar_respuesta_invalida(empresa_id, "total_invalido", None);
        return Err(ErrorProveedor::RespuestaInvalida);
    };
    Ok(UltimoDocumentoValido {
        uuid,
        document_number,
        prefix,
        resolution,
        document_key,
        invoice_date,
        is_valid,
        status,
        resend,
        total,
    })
}

fn texto_opcional(valor: Option<&Value>) -> Option<String> {
    valor
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn texto_o_entero_opcional(valor: Option<&Value>) -> Option<String> {
    match valor? {
        Value::String(s) => {
            let limpio = s.trim();
            if limpio.is_empty() {
                None
            } else {
                Some(limpio.to_owned())
            }
        }
        Value::Number(n) => {
            if let Some(v) = n.as_u64() {
                Some(v.to_string())
            } else {
                n.as_i64().map(|v| v.to_string())
            }
        }
        _ => None,
    }
}

fn leer_is_valid_opcional(valor: Option<&Value>) -> Result<Option<bool>, ()> {
    let Some(valor) = valor else {
        return Ok(None);
    };
    if valor.is_null() {
        return Ok(None);
    }
    match valor {
        Value::Bool(b) => Ok(Some(*b)),
        Value::Number(n) => match n.as_i64() {
            Some(1) => Ok(Some(true)),
            Some(0) => Ok(Some(false)),
            _ => Err(()),
        },
        Value::String(s) => {
            let limpio = s.trim();
            if limpio == "1" || limpio.eq_ignore_ascii_case("true") {
                Ok(Some(true))
            } else if limpio == "0" || limpio.eq_ignore_ascii_case("false") {
                Ok(Some(false))
            } else {
                Err(())
            }
        }
        _ => Err(()),
    }
}

fn leer_resend_opcional(valor: Option<&Value>) -> Result<Option<u32>, ()> {
    let Some(valor) = valor else {
        return Ok(None);
    };
    if valor.is_null() {
        return Ok(None);
    }
    match valor {
        Value::Number(n) => n
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .map(Some)
            .ok_or(()),
        Value::String(s) => s.trim().parse::<u32>().map(Some).map_err(|_| ()),
        _ => Err(()),
    }
}

fn leer_total_opcional(valor: Option<&Value>) -> Result<Option<Decimal>, ()> {
    let Some(valor) = valor else {
        return Ok(None);
    };
    if valor.is_null() {
        return Ok(None);
    }
    match valor {
        Value::String(s) => Decimal::from_str_exact(s.trim()).map(Some).map_err(|_| ()),
        Value::Number(n) => Decimal::from_str_exact(&n.to_string())
            .map(Some)
            .map_err(|_| ()),
        _ => Err(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizar_resolucion_y_prefijo_validan_caracteres_y_longitud() {
        assert_eq!(
            normalizar_resolucion("  18760000001  ").as_deref(),
            Some("18760000001")
        );
        assert_eq!(normalizar_prefijo("FE+1_A-2").as_deref(), Some("FE+1_A-2"));
        assert_eq!(normalizar_resolucion(&"1".repeat(50)), Some("1".repeat(50)));
        assert_eq!(normalizar_resolucion(&"1".repeat(51)), None);
        assert_eq!(normalizar_resolucion(""), None);
        assert_eq!(normalizar_resolucion("   "), None);
        assert_eq!(normalizar_resolucion("1876 0001"), None);
        assert_eq!(normalizar_resolucion("1876/0001"), None);
        assert_eq!(normalizar_resolucion("1876\\0001"), None);
        assert_eq!(normalizar_resolucion("1876?a=1"), None);
        assert_eq!(normalizar_resolucion("1876&b=2"), None);
        assert_eq!(normalizar_resolucion("1876#frag"), None);
        assert_eq!(normalizar_resolucion("1876%20"), None);
        assert_eq!(normalizar_resolucion(".."), None);
        assert_eq!(normalizar_resolucion("1876\n0001"), None);
        assert_eq!(normalizar_prefijo("SETP\0"), None);
    }

    #[test]
    fn query_codifica_mas_y_omite_prefijo_cuando_es_none() {
        assert_eq!(
            construir_query("18760000001", None),
            "?resolution=18760000001"
        );
        assert_eq!(
            construir_query("1876+01", Some("FE+A")),
            "?resolution=1876%2B01&prefix=FE%2BA"
        );
    }

    #[test]
    fn sobre_data_records_con_variantes_sq2_y_precision_decimal() {
        let cuerpo = br#"{
            "success": true,
            "dataRecords": {
                "data": {
                    "uuid": "ship-sq2-001",
                    "document_number": "SETP990000836",
                    "prefix": "SETP",
                    "resolution": 18760000001,
                    "document_key": "CUFE-SECRETO-SQ2",
                    "invoice_date": "29-09-2026",
                    "is_valid": 1,
                    "status": 1,
                    "resend": 0,
                    "jsonData": {
                        "legal_monetary_totals": {
                            "payable_amount": "1234567.89"
                        }
                    }
                }
            }
        }"#;
        let doc = mapear_respuesta(cuerpo).unwrap().unwrap();
        assert_eq!(doc.uuid.as_deref(), Some("ship-sq2-001"));
        assert_eq!(doc.document_number.as_deref(), Some("SETP990000836"));
        assert_eq!(doc.prefix.as_deref(), Some("SETP"));
        assert_eq!(doc.resolution.as_deref(), Some("18760000001"));
        assert_eq!(doc.document_key.as_deref(), Some("CUFE-SECRETO-SQ2"));
        assert_eq!(doc.invoice_date.as_deref(), Some("29-09-2026"));
        assert_eq!(doc.is_valid, Some(true));
        assert_eq!(doc.status.as_deref(), Some("1"));
        assert_eq!(doc.resend, Some(0));
        assert_eq!(
            doc.total,
            Some(Decimal::from_str_exact("1234567.89").unwrap())
        );

        let debug = format!("{doc:?}");
        assert!(!debug.contains("CUFE-SECRETO-SQ2"));
        assert!(debug.contains("tiene_document_key: true"));
    }

    #[test]
    fn sobres_data_record_y_data_con_campos_alternativos() {
        let cuerpo_record = br#"{
            "success": true,
            "dataRecord": {
                "uuid": "ship-dr-002",
                "number": "FE100",
                "prefix": "FE",
                "resolution_number": "18760000002",
                "XmlDocumentKey": "CUFE-DR-002",
                "issue_date": "2026-09-30",
                "is_valid": 0,
                "validation_state": "VALID",
                "resend": "2",
                "payable_amount": 999999999999.01
            }
        }"#;
        let doc = mapear_respuesta(cuerpo_record).unwrap().unwrap();
        assert_eq!(doc.uuid.as_deref(), Some("ship-dr-002"));
        assert_eq!(doc.document_number.as_deref(), Some("FE100"));
        assert_eq!(doc.resolution.as_deref(), Some("18760000002"));
        assert_eq!(doc.document_key.as_deref(), Some("CUFE-DR-002"));
        assert_eq!(doc.invoice_date.as_deref(), Some("2026-09-30"));
        assert_eq!(doc.is_valid, Some(false));
        assert_eq!(doc.status.as_deref(), Some("VALID"));
        assert_eq!(doc.resend, Some(2));
        assert_eq!(
            doc.total,
            Some(Decimal::from_str_exact("999999999999.01").unwrap())
        );

        let cuerpo_data = br#"{
            "data": {
                "uuid": "ship-data-003",
                "document_number": "FE101",
                "xml_document_key": "CUFE-DATA-003",
                "is_valid": "true",
                "total": "45000.50"
            }
        }"#;
        let doc_data = mapear_respuesta(cuerpo_data).unwrap().unwrap();
        assert_eq!(doc_data.uuid.as_deref(), Some("ship-data-003"));
        assert_eq!(doc_data.document_key.as_deref(), Some("CUFE-DATA-003"));
        assert_eq!(doc_data.is_valid, Some(true));
        assert_eq!(
            doc_data.total,
            Some(Decimal::from_str_exact("45000.50").unwrap())
        );
    }

    #[test]
    fn respuestas_vacias_o_null_retornan_none() {
        let casos: &[&[u8]] = &[
            br#"{"success":true,"dataRecords":null}"#,
            br#"{"success":true,"dataRecords":{"data":null}}"#,
            br#"{"success":true,"dataRecords":{"data":[]}}"#,
            br#"{"success":true,"dataRecords":{"data":{}}}"#,
            br#"{"success":true,"dataRecord":null}"#,
            br#"{"success":true,"dataRecord":[]}"#,
            br#"{"success":true,"dataRecord":{}}"#,
            br#"{"success":true,"data":null}"#,
            br#"{"success":true,"data":[]}"#,
            br#"{"success":true,"data":{}}"#,
        ];
        for cuerpo in casos {
            assert_eq!(mapear_respuesta(cuerpo).unwrap(), None);
        }
    }

    #[test]
    fn respuestas_malformadas_o_campos_invalidos_fallan() {
        let casos: &[&[u8]] = &[
            b"no-es-json",
            b"[]",
            br#"{"success":false,"data":{"document_number":"FE1"}}"#,
            br#"{"success":true}"#,
            br#"{"success":true,"dataRecords":"invalido"}"#,
            br#"{"success":true,"dataRecords":{}}"#,
            br#"{"success":true,"dataRecords":{"data":[1]}}"#,
            br#"{"success":true,"dataRecord":"texto"}"#,
            br#"{"success":true,"data":{"is_valid":2}}"#,
            br#"{"success":true,"data":{"is_valid":"si"}}"#,
            br#"{"success":true,"data":{"resend":-1}}"#,
            br#"{"success":true,"data":{"resend":"abc"}}"#,
            br#"{"success":true,"data":{"total":"no-decimal"}}"#,
            br#"{"success":true,"data":{"total":true}}"#,
        ];
        for cuerpo in casos {
            assert!(matches!(
                mapear_respuesta(cuerpo),
                Err(ErrorProveedor::RespuestaInvalida)
            ));
        }
    }
}
