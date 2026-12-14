use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::Value;

use super::super::{DatosAutorizacion, MotivoNoEnvio, ResultadoEmision};

#[derive(Debug, Deserialize)]
pub struct RespuestaEmisionCruda {
    success: Option<bool>,
    code: Option<String>,
    pub uuid: Option<String>,
    #[serde(rename = "XmlDocumentKey")]
    pub xml_document_key: Option<String>,
    pub response: Option<RespuestaDian>,
    pub number: Option<String>,
    #[serde(rename = "document_number")]
    pub document_number: Option<String>,
    pub tax_totals: Option<Vec<Value>>,
    #[serde(rename = "taxTotals")]
    pub tax_totals_camel: Option<Vec<Value>>,
    #[serde(rename = "jsonData")]
    pub json_data: Option<Value>,
    pub message: Option<String>,
    errors: Option<Value>,
    pdf: Option<Value>,
    #[serde(rename = "XmlBase64Bytes")]
    xml_base64_bytes: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct RespuestaDian {
    #[serde(rename = "IsValid")]
    pub is_valid: Option<String>,
    #[serde(rename = "StatusCode")]
    pub status_code: Option<String>,
    pub message: Option<String>,
    #[serde(rename = "ErrorMessage")]
    pub error_message: Option<String>,
}

const CODIGOS_AMBIGUOS: &[&str] = &[
    "DOCUMENT_POSSIBLY_SENT",
    "DOCUMENT_IN_TRANSMISSION",
    "DOCUMENT_IN_VALIDATION",
    "DIAN_STATUS_UNAVAILABLE",
];

pub fn clasificar_emision_http(
    estado: u16,
    cuerpo: &[u8],
    factura_id: uuid::Uuid,
    empresa_id: uuid::Uuid,
    impuesto_calculado: Decimal,
) -> ResultadoEmision {
    match estado {
        200 => clasificar_cuerpo_emision(cuerpo, impuesto_calculado, factura_id, empresa_id),
        400 => desconocida(
            "provider_bad_request",
            "el proveedor respondió 400; el documento puede existir",
            referencia_de_envio(cuerpo),
        ),
        401 => ResultadoEmision::NoEnviada(MotivoNoEnvio::Autenticacion),
        402 => ResultadoEmision::NoEnviada(MotivoNoEnvio::SinCupo),
        403 => ResultadoEmision::NoEnviada(MotivoNoEnvio::Prohibido),
        404 => ResultadoEmision::NoEnviada(MotivoNoEnvio::SinResolucion),
        409 => desconocida(
            "provider_conflict",
            "el proveedor respondió 409; hay otro envío o conflicto",
            None,
        ),
        422 => ResultadoEmision::ErrorValidacion {
            errores: errores_validacion_422(cuerpo),
        },
        429 => ResultadoEmision::NoEnviada(MotivoNoEnvio::Limite),
        500..=599 => desconocida(
            "provider_error",
            "el proveedor falló; el documento pudo haberse enviado",
            None,
        ),
        _ => desconocida_emision(),
    }
}

fn referencia_de_envio(cuerpo: &[u8]) -> Option<String> {
    let valor: Value = serde_json::from_slice(cuerpo).ok()?;
    valor
        .pointer("/data/shipping_history_uuid")
        .or_else(|| valor.get("shipping_history_uuid"))
        .and_then(Value::as_str)
        .and_then(referencia_segura)
}

pub fn referencia_segura(valor: &str) -> Option<String> {
    let admitida = !valor.is_empty()
        && valor.len() <= 100
        && valor.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    admitida.then(|| valor.to_owned())
}

fn clasificar_cuerpo_emision(
    cuerpo: &[u8],
    impuesto_calculado: Decimal,
    factura_id: uuid::Uuid,
    empresa_id: uuid::Uuid,
) -> ResultadoEmision {
    let Ok(parsed) = serde_json::from_slice::<RespuestaEmisionCruda>(cuerpo) else {
        return desconocida_emision();
    };
    clasificar_respuesta_emision(parsed, impuesto_calculado, factura_id, empresa_id)
}

fn clasificar_respuesta_emision(
    parsed: RespuestaEmisionCruda,
    impuesto_calculado: Decimal,
    factura_id: uuid::Uuid,
    empresa_id: uuid::Uuid,
) -> ResultadoEmision {
    if parsed.success == Some(false) && codigo_ambiguo(parsed.code.as_deref()) {
        return desconocida_emision();
    }
    if codigo_es_98(&parsed) {
        return desconocida(
            "provider_processing",
            "documento en validación ante la DIAN",
            None,
        );
    }
    if es_autorizado_emision(&parsed) {
        return autorizada_desde_emision(parsed, impuesto_calculado, factura_id, empresa_id);
    }
    if es_rechazo_explicito_emision(&parsed) {
        return ResultadoEmision::Rechazada {
            mensaje: mensaje_rechazo_dian(&parsed),
            referencia_proveedor: parsed.uuid.as_deref().and_then(referencia_segura),
        };
    }
    desconocida_emision()
}

fn texto_valido(valor: Option<&str>) -> bool {
    valor.is_some_and(|s| s == "1" || s.eq_ignore_ascii_case("true"))
}

fn texto_invalido(valor: Option<&str>) -> bool {
    valor.is_some_and(|s| s == "0" || s.eq_ignore_ascii_case("false"))
}

fn codigo_ambiguo(code: Option<&str>) -> bool {
    code.is_some_and(|c| CODIGOS_AMBIGUOS.contains(&c))
}

fn codigo_es_98(parsed: &RespuestaEmisionCruda) -> bool {
    status_code_dian(parsed.response.as_ref()) == Some("98")
}

fn es_autorizado_emision(parsed: &RespuestaEmisionCruda) -> bool {
    texto_valido(parsed.response.as_ref().and_then(|r| r.is_valid.as_deref()))
        && status_code_dian(parsed.response.as_ref()) == Some("00")
}

fn es_rechazo_explicito_emision(parsed: &RespuestaEmisionCruda) -> bool {
    texto_invalido(parsed.response.as_ref().and_then(|r| r.is_valid.as_deref()))
        && !codigo_es_98(parsed)
}

fn autorizada_desde_emision(
    parsed: RespuestaEmisionCruda,
    impuesto_calculado: Decimal,
    factura_id: uuid::Uuid,
    empresa_id: uuid::Uuid,
) -> ResultadoEmision {
    let impuestos_vacios =
        impuestos_vacios_en_emision(&parsed) && impuesto_calculado > Decimal::ZERO;
    if impuestos_vacios {
        warn_impuestos_vacios(factura_id, empresa_id, impuesto_calculado);
    }
    ResultadoEmision::Autorizada(datos_autorizacion_emision(parsed, impuestos_vacios))
}

fn warn_impuestos_vacios(factura_id: uuid::Uuid, empresa_id: uuid::Uuid, impuesto: Decimal) {
    tracing::warn!(
        operacion = "emitir_matias",
        factura_id = %factura_id,
        empresa_id = %empresa_id,
        impuesto_calculado = %impuesto,
        "respuesta autorizada sin totales de impuesto reportados"
    );
}

fn datos_autorizacion_emision(
    parsed: RespuestaEmisionCruda,
    impuestos_vacios: bool,
) -> DatosAutorizacion {
    let (tiene_pdf, tiene_xml) =
        banderas_adjuntos_emision(&parsed, parsed.xml_document_key.is_some());
    let numero = parsed
        .number
        .or(parsed.document_number)
        .filter(|s| !s.is_empty());
    let cufe = parsed.xml_document_key.filter(|s| !s.is_empty());
    let referencia = parsed.uuid.filter(|s| !s.is_empty());
    DatosAutorizacion {
        numero,
        cufe: cufe.clone(),
        referencia_proveedor: referencia,
        tiene_pdf,
        tiene_xml,
        impuestos_reportados_vacios: impuestos_vacios,
    }
}

fn banderas_adjuntos_emision(parsed: &RespuestaEmisionCruda, tiene_cufe: bool) -> (bool, bool) {
    let tiene_pdf = tiene_cufe || valor_presente(parsed.pdf.as_ref());
    let tiene_xml = tiene_cufe || valor_presente(parsed.xml_base64_bytes.as_ref());
    (tiene_pdf, tiene_xml)
}

fn valor_presente(valor: Option<&Value>) -> bool {
    valor.is_some_and(|v| !v.is_null())
}

fn impuestos_array_presente_vacio(lista: &Option<Vec<Value>>) -> bool {
    lista.as_ref().is_some_and(|v| v.is_empty())
}

fn impuestos_vacios_en_emision(parsed: &RespuestaEmisionCruda) -> bool {
    if impuestos_array_presente_vacio(&parsed.tax_totals)
        || impuestos_array_presente_vacio(&parsed.tax_totals_camel)
    {
        return true;
    }
    parsed
        .json_data
        .as_ref()
        .is_some_and(impuestos_array_presente_vacio_en_valor)
}

pub fn impuestos_array_presente_vacio_en_valor(valor: &Value) -> bool {
    for clave in ["tax_totals", "taxTotals"] {
        if let Some(arr) = valor.get(clave) {
            if arr.is_array() {
                return arr.as_array().is_some_and(|a| a.is_empty());
            }
        }
    }
    if let Some(arr) = valor.pointer("/jsonData/taxTotals") {
        if arr.is_array() {
            return arr.as_array().is_some_and(|a| a.is_empty());
        }
    }
    false
}

fn mensaje_rechazo_dian(parsed: &RespuestaEmisionCruda) -> String {
    if let Some(errs) = &parsed.errors {
        if let Some(texto) = mensaje_desde_errors(errs) {
            return texto;
        }
    }
    let bruto = parsed
        .response
        .as_ref()
        .and_then(|r| r.error_message.as_deref())
        .or(parsed.response.as_ref().and_then(|r| r.message.as_deref()))
        .or(parsed.message.as_deref())
        .unwrap_or("rechazo fiscal ante la DIAN");
    mensaje_seguro(bruto)
}

fn mensaje_desde_errors(errors: &Value) -> Option<String> {
    let mut partes = Vec::new();
    match errors {
        Value::Object(mapa) => {
            for (_, v) in mapa {
                extraer_textos_error(v, &mut partes);
            }
        }
        Value::Array(arr) => {
            for v in arr {
                extraer_textos_error(v, &mut partes);
            }
        }
        _ => return None,
    }
    if partes.is_empty() {
        return None;
    }
    Some(sanitizar_mensaje(&partes.join("; ")))
}

fn extraer_textos_error(valor: &Value, partes: &mut Vec<String>) {
    match valor {
        Value::String(s) if !s.is_empty() && !parece_secreto(s) => partes.push(s.clone()),
        Value::Array(arr) => {
            for item in arr {
                if let Value::String(s) = item {
                    if !s.is_empty() && !parece_secreto(s) {
                        partes.push(s.clone());
                    }
                }
            }
        }
        _ => {}
    }
}

fn mensaje_seguro(texto: &str) -> String {
    if parece_secreto(texto) {
        sanitizar_mensaje("rechazo fiscal ante la DIAN")
    } else {
        sanitizar_mensaje(texto)
    }
}

fn contiene_jwt(texto: &str) -> bool {
    texto
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.'))
        .any(|palabra| palabra.starts_with("eyJ") && palabra.len() >= 32)
}

pub fn parece_secreto(texto: &str) -> bool {
    if contiene_jwt(texto) {
        return true;
    }
    let limpio = texto.trim();
    limpio.len() >= 48
        && limpio
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

const MAX_ERRORES_VALIDACION: usize = 20;

fn errores_validacion_422(cuerpo: &[u8]) -> Vec<String> {
    let valor: Value = serde_json::from_slice(cuerpo).unwrap_or(Value::Null);
    let mut partes = errores_por_campo(&valor);
    if partes.is_empty() {
        partes.extend(
            valor
                .get("message")
                .and_then(Value::as_str)
                .map(mensaje_de_validacion),
        );
    }
    if partes.is_empty() {
        partes.push("datos rechazados por el proveedor".to_owned());
    }
    partes.truncate(MAX_ERRORES_VALIDACION);
    partes
}

fn errores_por_campo(valor: &Value) -> Vec<String> {
    let Some(errores) = valor.get("errors").and_then(Value::as_object) else {
        return Vec::new();
    };
    errores
        .iter()
        .flat_map(|(campo, textos)| textos_de_campo(campo, textos))
        .collect()
}

fn textos_de_campo(campo: &str, textos: &Value) -> Vec<String> {
    let lista = match textos {
        Value::Array(arr) => arr.iter().filter_map(Value::as_str).collect(),
        Value::String(texto) => vec![texto.as_str()],
        _ => Vec::new(),
    };
    lista
        .into_iter()
        .map(|texto| mensaje_de_validacion(&format!("{campo}: {texto}")))
        .collect()
}

fn mensaje_de_validacion(texto: &str) -> String {
    if parece_secreto(texto) {
        "el proveedor rechazó un dato".to_owned()
    } else {
        sanitizar_mensaje(texto)
    }
}

pub fn sanitizar_mensaje(entra: &str) -> String {
    let limpio: String = entra
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect();
    if limpio.chars().count() > 300 {
        limpio.chars().take(300).collect()
    } else {
        limpio
    }
}

fn desconocida(
    codigo: &'static str,
    motivo: &'static str,
    referencia_proveedor: Option<String>,
) -> ResultadoEmision {
    ResultadoEmision::Desconocida {
        codigo,
        motivo,
        referencia_proveedor,
    }
}

pub fn desconocida_emision() -> ResultadoEmision {
    desconocida("result_unknown", "resultado de emisión incierto", None)
}

pub struct RegistroConsulta {
    pub registro: Value,
    pub referencia_proveedor: Option<String>,
}

pub fn consulta_indica_ausencia(cuerpo: &[u8]) -> bool {
    let Ok(valor) = serde_json::from_slice::<Value>(cuerpo) else {
        return false;
    };
    valor
        .get("dataRecord")
        .or_else(|| valor.get("data_record"))
        .is_some_and(|v| v.is_null())
}

pub fn registro_desde_consulta(cuerpo: &[u8]) -> Option<RegistroConsulta> {
    let valor: Value = serde_json::from_slice(cuerpo).ok()?;
    registro_desde_shipping_superficial(&valor).or_else(|| registro_desde_contenedor(&valor))
}

fn registro_desde_shipping_superficial(valor: &Value) -> Option<RegistroConsulta> {
    let sh = valor.get("shipping_history").filter(|v| !v.is_null())?;
    let referencia = valor
        .get("shipping_history_uuid")
        .and_then(|v| v.as_str())
        .map(str::to_owned);
    Some(RegistroConsulta {
        registro: sh.clone(),
        referencia_proveedor: referencia,
    })
}

fn registro_desde_contenedor(valor: &Value) -> Option<RegistroConsulta> {
    let dr = valor
        .get("dataRecord")
        .or_else(|| valor.get("data_record"))
        .or_else(|| valor.get("data"))?;
    if dr.is_null() {
        return None;
    }
    registro_desde_data_record_anidado(valor, dr).or_else(|| registro_plano_desde_data_record(dr))
}

fn registro_desde_data_record_anidado(valor: &Value, dr: &Value) -> Option<RegistroConsulta> {
    let sh = dr.get("shipping_history")?.clone();
    let referencia = dr
        .get("shipping_history_uuid")
        .or_else(|| valor.get("shipping_history_uuid"))
        .and_then(|v| v.as_str())
        .map(str::to_owned);
    Some(RegistroConsulta {
        registro: sh,
        referencia_proveedor: referencia,
    })
}

fn registro_plano_desde_data_record(dr: &Value) -> Option<RegistroConsulta> {
    let referencia = dr.get("uuid").and_then(|v| v.as_str()).map(str::to_owned);
    Some(RegistroConsulta {
        registro: dr.clone(),
        referencia_proveedor: referencia,
    })
}

pub fn estado_desde_registro(
    registro: &Value,
    referencia_extra: Option<String>,
) -> super::super::EstadoRemoto {
    if es_proceso(registro) {
        return super::super::EstadoRemoto::EnProceso;
    }
    if es_autorizado_registro(registro) {
        let mut datos = datos_desde_registro(registro, referencia_extra);
        datos.impuestos_reportados_vacios = impuestos_array_presente_vacio_en_valor(registro);
        return super::super::EstadoRemoto::Autorizada(datos);
    }
    if es_rechazo_explicito_registro(registro) {
        return super::super::EstadoRemoto::Rechazada {
            mensaje: mensaje_registro(registro),
            referencia_proveedor: referencia_extra
                .or_else(|| texto_campo(registro, "uuid"))
                .as_deref()
                .and_then(referencia_segura),
        };
    }
    super::super::EstadoRemoto::EnProceso
}

fn status_code_dian(resp: Option<&RespuestaDian>) -> Option<&str> {
    resp.and_then(|r| r.status_code.as_deref())
}

fn codigo_dian_registro(registro: &Value) -> Option<String> {
    registro
        .pointer("/response/StatusCode")
        .or_else(|| registro.get("status_code"))
        .and_then(|v| v.as_str())
        .map(str::to_owned)
}

fn es_proceso(registro: &Value) -> bool {
    if codigo_dian_registro(registro).as_deref() == Some("98") {
        return true;
    }
    matches!(
        registro.get("validation_state").and_then(|v| v.as_str()),
        Some("PENDING")
            | Some("PENDING_REVALIDATION")
            | Some("PENDING_RESEND")
            | Some("NOT_FOUND_OR_REJECTED")
    )
}

fn es_autorizado_registro(registro: &Value) -> bool {
    if !campo_is_valid_verdadero(registro) {
        return false;
    }
    matches!(codigo_dian_registro(registro).as_deref(), Some("00") | None)
}

fn campo_is_valid_verdadero(registro: &Value) -> bool {
    match registro.get("is_valid") {
        Some(Value::Number(n)) => n.as_i64() == Some(1),
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s == "1" || s.eq_ignore_ascii_case("true"),
        _ => registro
            .pointer("/response/IsValid")
            .and_then(|v| v.as_str())
            .is_some_and(|s| s == "1" || s.eq_ignore_ascii_case("true")),
    }
}

fn es_invalido_explicito_registro(registro: &Value) -> bool {
    match registro.get("is_valid") {
        Some(Value::Number(n)) => n.as_i64() == Some(0),
        Some(Value::Bool(b)) => !*b,
        Some(Value::String(s)) => s == "0" || s.eq_ignore_ascii_case("false"),
        _ => registro
            .pointer("/response/IsValid")
            .and_then(|v| v.as_str())
            .is_some_and(|s| s == "0" || s.eq_ignore_ascii_case("false")),
    }
}

fn es_rechazo_explicito_registro(registro: &Value) -> bool {
    if !es_invalido_explicito_registro(registro) {
        return false;
    }
    let codigo = codigo_dian_registro(registro);
    if codigo.as_deref() == Some("98") || codigo.as_deref() == Some("00") {
        return tiene_mensaje_error_registro(registro);
    }
    codigo.is_some() || tiene_mensaje_error_registro(registro)
}

fn tiene_mensaje_error_registro(registro: &Value) -> bool {
    registro
        .pointer("/response/ErrorMessage")
        .or_else(|| registro.pointer("/response/message"))
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.is_empty())
}

fn datos_desde_registro(registro: &Value, referencia_extra: Option<String>) -> DatosAutorizacion {
    let numero = texto_campo(registro, "document_number");
    let cufe = cufe_desde_registro(registro);
    let referencia = referencia_extra.or_else(|| texto_campo(registro, "uuid"));
    let (tiene_pdf, tiene_xml) = banderas_adjuntos_registro(registro, cufe.is_some());
    DatosAutorizacion {
        numero,
        cufe: cufe.clone(),
        referencia_proveedor: referencia,
        tiene_pdf,
        tiene_xml,
        impuestos_reportados_vacios: false,
    }
}

fn banderas_adjuntos_registro(registro: &Value, tiene_cufe: bool) -> (bool, bool) {
    let tiene_pdf = tiene_cufe || registro.get("pdf").is_some_and(|v| !v.is_null());
    let tiene_xml = tiene_cufe
        || registro
            .get("XmlBase64Bytes")
            .or_else(|| registro.get("xml_base64_bytes"))
            .is_some_and(|v| !v.is_null());
    (tiene_pdf, tiene_xml)
}

fn texto_campo(registro: &Value, nombre: &str) -> Option<String> {
    registro
        .get(nombre)
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn cufe_desde_registro(registro: &Value) -> Option<String> {
    registro
        .get("XmlDocumentKey")
        .or_else(|| registro.get("xml_document_key"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn mensaje_registro(registro: &Value) -> String {
    let bruto = registro
        .pointer("/response/ErrorMessage")
        .or_else(|| registro.pointer("/response/message"))
        .and_then(|v| v.as_str())
        .unwrap_or("rechazo fiscal ante la DIAN");
    mensaje_seguro(bruto)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facturacion::EstadoRemoto;

    #[test]
    fn codigo_98_antes_de_is_valid() {
        let json = br#"{"response":{"StatusCode":"98","IsValid":"true"},"message":"x"}"#;
        let r =
            clasificar_cuerpo_emision(json, Decimal::ZERO, uuid::Uuid::nil(), uuid::Uuid::nil());
        assert!(matches!(r, ResultadoEmision::Desconocida { .. }));
    }

    #[test]
    fn is_valid_false_con_evidencia_rechaza() {
        let json =
            br#"{"response":{"StatusCode":"99","IsValid":"false","message":"fallo"},"uuid":"u"}"#;
        let r =
            clasificar_cuerpo_emision(json, Decimal::ZERO, uuid::Uuid::nil(), uuid::Uuid::nil());
        assert!(matches!(r, ResultadoEmision::Rechazada { .. }));
    }

    #[test]
    fn is_valid_false_sin_evidencia_en_proceso_en_registro() {
        let json = r#"{"is_valid":0}"#;
        let v: Value = serde_json::from_str(json).unwrap();
        assert!(matches!(
            estado_desde_registro(&v, None),
            EstadoRemoto::EnProceso
        ));
    }

    #[test]
    fn codigo_ambiguo_success_false_desconocida() {
        let json =
            br#"{"success":false,"code":"DOCUMENT_POSSIBLY_SENT","response":{"IsValid":"true"}}"#;
        let r =
            clasificar_cuerpo_emision(json, Decimal::ZERO, uuid::Uuid::nil(), uuid::Uuid::nil());
        assert!(matches!(r, ResultadoEmision::Desconocida { .. }));
    }

    #[test]
    fn emision_is_valid_false_sin_codigo_rechaza() {
        let json = br#"{"response":{"IsValid":"false"}}"#;
        let r =
            clasificar_cuerpo_emision(json, Decimal::ZERO, uuid::Uuid::nil(), uuid::Uuid::nil());
        assert!(matches!(r, ResultadoEmision::Rechazada { .. }));
    }

    #[test]
    fn emision_is_valid_true_sin_status_00_no_autoriza() {
        let json = br#"{"response":{"IsValid":"true","StatusCode":"99"},"uuid":"u"}"#;
        let r =
            clasificar_cuerpo_emision(json, Decimal::ZERO, uuid::Uuid::nil(), uuid::Uuid::nil());
        assert!(!matches!(r, ResultadoEmision::Autorizada(_)));
    }

    #[test]
    fn registro_validation_state_not_found_en_proceso() {
        let json = r#"{"validation_state":"NOT_FOUND_OR_REJECTED","is_valid":0}"#;
        let v: Value = serde_json::from_str(json).unwrap();
        assert!(matches!(
            estado_desde_registro(&v, None),
            EstadoRemoto::EnProceso
        ));
    }

    #[test]
    fn adjuntos_disponibles_con_cufe_o_campo_presente() {
        let json = br#"{"response":{"IsValid":"true","StatusCode":"00"},"uuid":"u","XmlDocumentKey":"cufe-1"}"#;
        let r =
            clasificar_cuerpo_emision(json, Decimal::ZERO, uuid::Uuid::nil(), uuid::Uuid::nil());
        match r {
            ResultadoEmision::Autorizada(d) => {
                assert!(d.tiene_pdf);
                assert!(d.tiene_xml);
            }
            _ => panic!("autorizada"),
        }
        let json_pdf =
            br#"{"response":{"IsValid":"true","StatusCode":"00"},"uuid":"u","pdf":{"path":"/x"}}"#;
        let r2 = clasificar_cuerpo_emision(
            json_pdf,
            Decimal::ZERO,
            uuid::Uuid::nil(),
            uuid::Uuid::nil(),
        );
        match r2 {
            ResultadoEmision::Autorizada(d) => {
                assert!(d.tiene_pdf);
                assert!(!d.tiene_xml);
            }
            _ => panic!("autorizada"),
        }
    }

    fn clasificar(estado: u16, cuerpo: &[u8]) -> ResultadoEmision {
        clasificar_emision_http(
            estado,
            cuerpo,
            uuid::Uuid::nil(),
            uuid::Uuid::nil(),
            Decimal::ZERO,
        )
    }

    #[test]
    fn http_422_filtra_secreto_en_mensaje() {
        let secreto = "a".repeat(48);
        let cuerpo = format!(r#"{{"message":"{secreto}"}}"#);
        match clasificar(422, cuerpo.as_bytes()) {
            ResultadoEmision::ErrorValidacion { errores } => {
                assert_eq!(errores, vec!["el proveedor rechazó un dato".to_owned()]);
            }
            otro => panic!("error de validacion: {otro:?}"),
        }
    }

    #[test]
    fn http_422_conserva_campo_y_mensaje() {
        let cuerpo = br#"{"message":"x","errors":{"customer.email":["El correo no es valido."]}}"#;
        assert_eq!(
            clasificar(422, cuerpo),
            ResultadoEmision::ErrorValidacion {
                errores: vec!["customer.email: El correo no es valido.".to_owned()]
            }
        );
    }

    #[test]
    fn codigos_que_no_envian_son_explicitos() {
        for (estado, motivo) in [
            (401, MotivoNoEnvio::Autenticacion),
            (402, MotivoNoEnvio::SinCupo),
            (403, MotivoNoEnvio::Prohibido),
            (404, MotivoNoEnvio::SinResolucion),
            (429, MotivoNoEnvio::Limite),
        ] {
            assert_eq!(
                clasificar(estado, b"{}"),
                ResultadoEmision::NoEnviada(motivo)
            );
        }
    }

    #[test]
    fn codigos_ambiguos_quedan_desconocidos_con_motivo() {
        for (estado, esperado) in [
            (302, "result_unknown"),
            (400, "provider_bad_request"),
            (409, "provider_conflict"),
            (500, "provider_error"),
            (503, "provider_error"),
            (504, "provider_error"),
        ] {
            match clasificar(estado, b"{}") {
                ResultadoEmision::Desconocida { codigo, .. } => assert_eq!(codigo, esperado),
                otro => panic!("desconocida {estado}: {otro:?}"),
            }
        }
    }

    #[test]
    fn http_400_uuid_repetido_conserva_el_envio() {
        let cuerpo = br#"{"success":false,"data":{"shipping_history_uuid":"abc-123"}}"#;
        match clasificar(400, cuerpo) {
            ResultadoEmision::Desconocida {
                referencia_proveedor,
                ..
            } => assert_eq!(referencia_proveedor.as_deref(), Some("abc-123")),
            otro => panic!("desconocida: {otro:?}"),
        }
        assert_eq!(referencia_segura("../../x"), None);
    }

    #[test]
    fn mensaje_con_jwt_embebido_se_descarta() {
        let jwt = format!("eyJ{}.{}", "a".repeat(30), "b".repeat(20));
        let mensaje = mensaje_seguro(&format!("Token Bearer {jwt} rechazado"));
        assert_eq!(mensaje, "rechazo fiscal ante la DIAN");
    }

    #[test]
    fn errores_vacios_ignorados_en_mensaje() {
        let json = br#"{"response":{"StatusCode":"99","IsValid":"false"},"errors":{}}"#;
        let r =
            clasificar_cuerpo_emision(json, Decimal::ZERO, uuid::Uuid::nil(), uuid::Uuid::nil());
        match r {
            ResultadoEmision::Rechazada { mensaje, .. } => assert!(!mensaje.starts_with('{')),
            _ => panic!("rechazada"),
        }
    }

    #[test]
    fn consulta_uuid_body_con_shipping_history() {
        let json = br#"{"shipping_history_uuid":"sh-1","document_uuid":"d-1","shipping_history":{"is_valid":1,"uuid":"sh-1"}}"#;
        let r = registro_desde_consulta(json).expect("registro");
        assert_eq!(r.referencia_proveedor.as_deref(), Some("sh-1"));
        assert_eq!(r.registro.get("is_valid").and_then(|v| v.as_i64()), Some(1));
    }

    #[test]
    fn consulta_plana_data_record() {
        let json = br#"{"dataRecord":{"is_valid":1,"uuid":"flat-1","document_number":"SETT1"}}"#;
        let r = registro_desde_consulta(json).expect("registro");
        assert_eq!(r.referencia_proveedor.as_deref(), Some("flat-1"));
    }

    #[test]
    fn consulta_data_record_null_no_encontrada() {
        let json = br#"{"dataRecord":null}"#;
        assert!(registro_desde_consulta(json).is_none());
    }

    #[test]
    fn impuestos_ausentes_no_flag() {
        let json = r#"{"tax_totals":[{"tax_amount":1}]}"#;
        let v: Value = serde_json::from_str(json).unwrap();
        assert!(!impuestos_array_presente_vacio_en_valor(&v));
    }

    #[test]
    fn impuestos_presente_vacio_flag() {
        let json = r#"{"tax_totals":[]}"#;
        let v: Value = serde_json::from_str(json).unwrap();
        assert!(impuestos_array_presente_vacio_en_valor(&v));
    }

    #[test]
    fn sanitiza_y_capa() {
        let largo = "a".repeat(400);
        let s = sanitizar_mensaje(&format!("{}\u{0001}b", largo));
        assert!(s.chars().count() <= 300);
        assert!(!s.contains('\u{0001}'));
    }

    #[test]
    fn flag_impuestos_vacios_solo_si_presente_y_calculado_positivo() {
        let json =
            br#"{"response":{"IsValid":"true","StatusCode":"00"},"uuid":"u","tax_totals":[]}"#;
        let r = clasificar_cuerpo_emision(
            json,
            Decimal::new(3802, 2),
            uuid::Uuid::nil(),
            uuid::Uuid::nil(),
        );
        match r {
            ResultadoEmision::Autorizada(d) => assert!(d.impuestos_reportados_vacios),
            _ => panic!("autorizada"),
        }
        let r2 =
            clasificar_cuerpo_emision(json, Decimal::ZERO, uuid::Uuid::nil(), uuid::Uuid::nil());
        match r2 {
            ResultadoEmision::Autorizada(d) => assert!(!d.impuestos_reportados_vacios),
            _ => panic!("autorizada"),
        }
    }

    #[test]
    fn autorizada_opciones_sin_sin_numero() {
        let json = br#"{"response":{"IsValid":"true","StatusCode":"00"},"uuid":"u1"}"#;
        let r =
            clasificar_cuerpo_emision(json, Decimal::ZERO, uuid::Uuid::nil(), uuid::Uuid::nil());
        match r {
            ResultadoEmision::Autorizada(d) => {
                assert!(d.numero.is_none());
                assert!(d.cufe.is_none());
                assert_eq!(d.referencia_proveedor.as_deref(), Some("u1"));
            }
            _ => panic!("esperaba autorizada"),
        }
    }
}
