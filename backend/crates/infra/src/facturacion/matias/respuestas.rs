use base64::engine::general_purpose::STANDARD;
use base64::Engine;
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
    pub xml_document_key: Option<Value>,
    #[serde(rename = "xml_document_key")]
    pub xml_document_key_snake: Option<Value>,
    pub response: Option<RespuestaDian>,
    pub number: Option<Value>,
    #[serde(rename = "document_number")]
    pub document_number: Option<Value>,
    #[serde(rename = "documentNumber")]
    pub document_number_camel: Option<Value>,
    pub prefix: Option<Value>,
    pub consecutive: Option<Value>,
    pub tax_totals: Option<Vec<Value>>,
    #[serde(rename = "taxTotals")]
    pub tax_totals_camel: Option<Vec<Value>>,
    #[serde(rename = "jsonData")]
    pub json_data: Option<Value>,
    pub data: Option<Value>,
    pub message: Option<String>,
    errors: Option<Value>,
    pdf: Option<Value>,
    #[serde(rename = "XmlBase64Bytes")]
    xml_base64_bytes: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct RespuestaDian {
    #[serde(rename = "IsValid")]
    pub is_valid: Option<Value>,
    #[serde(rename = "StatusCode")]
    pub status_code: Option<Value>,
    #[serde(rename = "XmlDocumentKey")]
    pub xml_document_key: Option<Value>,
    pub message: Option<String>,
    #[serde(rename = "ErrorMessage")]
    pub error_message: Option<Value>,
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
        200 | 201 => clasificar_cuerpo_emision(cuerpo, impuesto_calculado, factura_id, empresa_id),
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
    let parsed = match serde_json::from_slice::<RespuestaEmisionCruda>(cuerpo) {
        Ok(p) => p,
        Err(_) => {
            tracing::warn!(
                operacion = "emitir_matias",
                factura_id = %factura_id,
                empresa_id = %empresa_id,
                motivo = "json_emision_no_deserializable",
                "respuesta de emisión del proveedor no pudo interpretarse"
            );
            return desconocida_emision();
        }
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
    tracing::warn!(
        operacion = "emitir_matias",
        factura_id = %factura_id,
        empresa_id = %empresa_id,
        tiene_response = parsed.response.is_some(),
        status_code = ?status_code_para_log(parsed.response.as_ref()),
        motivo = "respuesta_emision_no_clasificada",
        "respuesta de emisión del proveedor sin estado DIAN concluyente"
    );
    desconocida_emision()
}

fn valor_es_valido(valor: Option<&Value>) -> bool {
    match valor {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64() == Some(1),
        Some(Value::String(s)) => {
            let limpio = s.trim();
            limpio == "1" || limpio.eq_ignore_ascii_case("true")
        }
        _ => false,
    }
}

fn valor_es_invalido(valor: Option<&Value>) -> bool {
    match valor {
        Some(Value::Bool(b)) => !*b,
        Some(Value::Number(n)) => n.as_i64() == Some(0),
        Some(Value::String(s)) => {
            let limpio = s.trim();
            limpio == "0" || limpio.eq_ignore_ascii_case("false")
        }
        _ => false,
    }
}

fn codigo_ambiguo(code: Option<&str>) -> bool {
    code.is_some_and(|c| CODIGOS_AMBIGUOS.contains(&c))
}

fn codigo_es_98(parsed: &RespuestaEmisionCruda) -> bool {
    status_code_dian(parsed.response.as_ref()).as_deref() == Some("98")
}

fn es_autorizado_emision(parsed: &RespuestaEmisionCruda) -> bool {
    valor_es_valido(parsed.response.as_ref().and_then(|r| r.is_valid.as_ref()))
        && status_code_dian(parsed.response.as_ref()).as_deref() == Some("00")
}

fn es_rechazo_explicito_emision(parsed: &RespuestaEmisionCruda) -> bool {
    if !valor_es_invalido(parsed.response.as_ref().and_then(|r| r.is_valid.as_ref())) {
        return false;
    }
    if codigo_es_98(parsed) {
        return false;
    }
    let codigo = status_code_dian(parsed.response.as_ref());
    let codigo_rechazo = codigo.as_deref().is_some_and(|c| c != "00");
    codigo_rechazo || tiene_mensaje_error_emision(parsed)
}

fn tiene_mensaje_error_emision(parsed: &RespuestaEmisionCruda) -> bool {
    if parsed
        .errors
        .as_ref()
        .and_then(mensaje_desde_errors)
        .is_some()
    {
        return true;
    }
    if parsed
        .response
        .as_ref()
        .and_then(|r| r.error_message.as_ref())
        .and_then(mensaje_desde_valor_error)
        .is_some()
    {
        return true;
    }
    parsed
        .response
        .as_ref()
        .and_then(|r| r.message.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            parsed
                .message
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .is_some()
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
    let numero = extraer_numero_emision(&parsed);
    let cufe = extraer_cufe_emision(&parsed);
    let (tiene_pdf, tiene_xml) = banderas_adjuntos_emision(&parsed, cufe.is_some());
    let referencia = parsed
        .uuid
        .as_deref()
        .and_then(referencia_segura)
        .or_else(|| {
            parsed
                .data
                .as_ref()
                .and_then(|d| texto_valor_opcional(d.get("uuid")))
                .as_deref()
                .and_then(referencia_segura)
        });
    DatosAutorizacion {
        numero,
        cufe,
        referencia_proveedor: referencia,
        tiene_pdf,
        tiene_xml,
        impuestos_reportados_vacios: impuestos_vacios,
    }
}

fn numero_valido(candidato: &str) -> Option<String> {
    let limpio = candidato.trim();
    let admitido = !limpio.is_empty()
        && limpio.len() <= 50
        && limpio
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+'));
    admitido.then(|| limpio.to_owned())
}

fn numero_desde_valor(valor: Option<&Value>) -> Option<String> {
    texto_valor_opcional(valor).and_then(|s| numero_valido(&s))
}

fn extraer_numero_emision(parsed: &RespuestaEmisionCruda) -> Option<String> {
    parsed
        .xml_base64_bytes
        .as_ref()
        .and_then(Value::as_str)
        .and_then(extraer_numero_desde_xml_base64)
        .or_else(|| numero_desde_valor(parsed.number.as_ref()))
        .or_else(|| numero_desde_valor(parsed.document_number.as_ref()))
        .or_else(|| numero_desde_valor(parsed.document_number_camel.as_ref()))
        .or_else(|| {
            parsed.json_data.as_ref().and_then(|j| {
                numero_desde_valor(j.get("documentNumber"))
                    .or_else(|| numero_desde_valor(j.get("document_number")))
            })
        })
        .or_else(|| {
            parsed.data.as_ref().and_then(|d| {
                numero_desde_valor(d.get("document_number"))
                    .or_else(|| numero_desde_valor(d.get("number")))
                    .or_else(|| numero_desde_valor(d.get("documentNumber")))
            })
        })
        .or_else(|| numero_desde_prefijo_y_consecutivo(parsed))
}

fn numero_desde_prefijo_y_consecutivo(parsed: &RespuestaEmisionCruda) -> Option<String> {
    let prefijo = cadena_no_vacia(parsed.prefix.as_ref());
    let consecutivo = texto_valor_opcional(parsed.consecutive.as_ref())?;
    let candidato = match prefijo.as_deref() {
        Some(p) if !consecutivo_tiene_prefijo(&consecutivo, p) => format!("{p}{consecutivo}"),
        _ => consecutivo,
    };
    numero_valido(&candidato)
}

fn consecutivo_tiene_prefijo(consecutivo: &str, prefijo: &str) -> bool {
    consecutivo
        .get(..prefijo.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefijo))
}

fn raiz_xml_ubl_valida(xml: &str) -> bool {
    let mut restante = xml.trim_start();
    loop {
        if let Some(despues) = restante.strip_prefix("<?") {
            let Some(fin) = despues.find("?>") else {
                return false;
            };
            restante = despues[fin + 2..].trim_start();
            continue;
        }
        if let Some(despues) = restante.strip_prefix("<!--") {
            let Some(fin) = despues.find("-->") else {
                return false;
            };
            restante = despues[fin + 3..].trim_start();
            continue;
        }
        break;
    }
    let Some(despues_lt) = restante.strip_prefix('<') else {
        return false;
    };
    if despues_lt.is_empty()
        || despues_lt.starts_with('/')
        || despues_lt.starts_with('!')
        || despues_lt.starts_with('?')
    {
        return false;
    }
    let fin_nombre = despues_lt
        .find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
        .unwrap_or(despues_lt.len());
    if fin_nombre == 0 {
        return false;
    }
    let nombre = &despues_lt[..fin_nombre];
    let resto_etiqueta = &despues_lt[fin_nombre..];
    if !resto_etiqueta.contains('>') {
        return false;
    }
    let local = match nombre.split_once(':') {
        Some((prefijo, local)) if !prefijo.is_empty() && !local.contains(':') => local,
        Some(_) => return false,
        None => nombre,
    };
    matches!(local, "Invoice" | "CreditNote" | "DebitNote")
}

fn extraer_numero_desde_xml_base64(b64: &str) -> Option<String> {
    let bytes = STANDARD.decode(b64.trim()).ok()?;
    let xml_bruto = std::str::from_utf8(&bytes).ok()?;
    let xml = xml_bruto.strip_prefix('\u{FEFF}').unwrap_or(xml_bruto);
    if !raiz_xml_ubl_valida(xml) {
        return None;
    }
    let inicio_busqueda = xml
        .find("</ext:UBLExtensions>")
        .map(|idx| idx + "</ext:UBLExtensions>".len())
        .unwrap_or(0);
    let mut restante = &xml[inicio_busqueda..];
    let etiqueta_inicio = loop {
        let pos = restante.find("<cbc:ID")?;
        let despues_nombre = &restante[pos + "<cbc:ID".len()..];
        if despues_nombre.starts_with('>')
            || despues_nombre.starts_with('/')
            || despues_nombre
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_whitespace)
        {
            break &restante[pos..];
        }
        restante = despues_nombre;
    };
    let cierre_apertura = etiqueta_inicio.find('>')?;
    let apertura = &etiqueta_inicio[..cierre_apertura];
    if apertura.trim_end().ends_with('/') {
        return None;
    }
    let contenido_inicio = &etiqueta_inicio[cierre_apertura + 1..];
    let etiqueta_fin = contenido_inicio.find("</cbc:ID>")?;
    let contenido = &contenido_inicio[..etiqueta_fin];
    if contenido.contains('<') {
        return None;
    }
    numero_valido(contenido)
}

fn cadena_no_vacia(valor: Option<&Value>) -> Option<String> {
    match valor? {
        Value::String(s) => {
            let limpio = s.trim();
            (!limpio.is_empty()).then(|| limpio.to_owned())
        }
        _ => None,
    }
}

fn extraer_cufe_emision(parsed: &RespuestaEmisionCruda) -> Option<String> {
    cadena_no_vacia(parsed.xml_document_key.as_ref())
        .or_else(|| cadena_no_vacia(parsed.xml_document_key_snake.as_ref()))
        .or_else(|| {
            cadena_no_vacia(
                parsed
                    .response
                    .as_ref()
                    .and_then(|r| r.xml_document_key.as_ref()),
            )
        })
        .or_else(|| {
            parsed.json_data.as_ref().and_then(|j| {
                cadena_no_vacia(j.get("cufe")).or_else(|| cadena_no_vacia(j.get("cude")))
            })
        })
        .or_else(|| {
            parsed.data.as_ref().and_then(|d| {
                cadena_no_vacia(d.get("XmlDocumentKey"))
                    .or_else(|| cadena_no_vacia(d.get("xml_document_key")))
                    .or_else(|| cadena_no_vacia(d.get("document_key")))
            })
        })
}

fn texto_valor_opcional(valor: Option<&Value>) -> Option<String> {
    match valor? {
        Value::String(s) => {
            let limpio = s.trim();
            (!limpio.is_empty()).then(|| limpio.to_owned())
        }
        Value::Number(n) => Some(n.to_string()),
        _ => None,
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
    if let Some(error_msg) = parsed
        .response
        .as_ref()
        .and_then(|r| r.error_message.as_ref())
    {
        if let Some(texto) = mensaje_desde_valor_error(error_msg) {
            return texto;
        }
    }
    let bruto = parsed
        .response
        .as_ref()
        .and_then(|r| r.message.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            parsed
                .message
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("rechazo fiscal ante la DIAN");
    mensaje_seguro(bruto)
}

fn mensaje_desde_valor_error(valor: &Value) -> Option<String> {
    match valor {
        Value::String(s) if !s.trim().is_empty() => Some(mensaje_seguro(s)),
        Value::Array(_) | Value::Object(_) => mensaje_desde_errors(valor),
        _ => None,
    }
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
        Value::String(s) if !s.trim().is_empty() && !parece_secreto(s) => {
            partes.push(s.trim().to_owned());
        }
        Value::Array(arr) => {
            for item in arr {
                if let Value::String(s) = item {
                    if !s.trim().is_empty() && !parece_secreto(s) {
                        partes.push(s.trim().to_owned());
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

fn status_code_dian(resp: Option<&RespuestaDian>) -> Option<String> {
    texto_valor_opcional(resp?.status_code.as_ref())
}

fn status_code_para_log(resp: Option<&RespuestaDian>) -> Option<String> {
    let codigo = status_code_dian(resp)?;
    if parece_secreto(&codigo) {
        return None;
    }
    let limpio: String = codigo
        .chars()
        .filter(|c| !c.is_control())
        .take(32)
        .collect();
    (!limpio.is_empty()).then_some(limpio)
}

fn codigo_dian_registro(registro: &Value) -> Option<String> {
    texto_valor_opcional(registro.pointer("/response/StatusCode"))
        .or_else(|| texto_valor_opcional(registro.get("status_code")))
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
        Some(v) if !v.is_null() => valor_es_valido(Some(v)),
        _ => valor_es_valido(registro.pointer("/response/IsValid")),
    }
}

fn es_invalido_explicito_registro(registro: &Value) -> bool {
    match registro.get("is_valid") {
        Some(v) if !v.is_null() => valor_es_invalido(Some(v)),
        _ => valor_es_invalido(registro.pointer("/response/IsValid")),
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

fn mensaje_error_registro(registro: &Value) -> Option<String> {
    registro
        .pointer("/response/ErrorMessage")
        .and_then(mensaje_desde_valor_error)
        .or_else(|| {
            cadena_no_vacia(registro.pointer("/response/message")).map(|s| mensaje_seguro(&s))
        })
}

fn tiene_mensaje_error_registro(registro: &Value) -> bool {
    mensaje_error_registro(registro).is_some()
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
    mensaje_error_registro(registro)
        .unwrap_or_else(|| mensaje_seguro("rechazo fiscal ante la DIAN"))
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
    fn emision_is_valid_false_sin_evidencia_queda_desconocida() {
        for json in [
            br#"{"response":{"IsValid":"false"}}"#.as_slice(),
            br#"{"response":{"IsValid":false}}"#.as_slice(),
            br#"{"response":{"IsValid":0}}"#.as_slice(),
            br#"{"response":{"IsValid":false,"StatusCode":"00"}}"#.as_slice(),
            br#"{"response":{"IsValid":false,"StatusCode":"00","ErrorMessage":{"string":""}}}"#
                .as_slice(),
        ] {
            let r = clasificar_cuerpo_emision(
                json,
                Decimal::ZERO,
                uuid::Uuid::nil(),
                uuid::Uuid::nil(),
            );
            assert!(matches!(r, ResultadoEmision::Desconocida { .. }));
        }
    }

    #[test]
    fn emision_is_valid_false_con_mensaje_rechaza() {
        let json = br#"{"response":{"IsValid":false,"message":"regla incumplida"}}"#;
        let r =
            clasificar_cuerpo_emision(json, Decimal::ZERO, uuid::Uuid::nil(), uuid::Uuid::nil());
        match r {
            ResultadoEmision::Rechazada { mensaje, .. } => {
                assert_eq!(mensaje, "regla incumplida");
            }
            otro => panic!("esperaba rechazada: {otro:?}"),
        }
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
        let json = concat!(
            r#"{"response":{"IsValid":"true","StatusCode":"00"},"#,
            r#""uuid":"u","XmlDocumentKey":"cufe-1"}"#,
        )
        .as_bytes();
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
        let json = concat!(
            r#"{"shipping_history_uuid":"sh-1","document_uuid":"d-1","#,
            r#""shipping_history":{"is_valid":1,"uuid":"sh-1"}}"#,
        )
        .as_bytes();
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

    #[test]
    fn autorizada_con_error_message_objeto_y_numero_en_xml_base64() {
        let xml = concat!(
            "<Invoice>",
            "<ext:UBLExtensions><ext:UBLExtension><cbc:ID>IGN</cbc:ID>",
            "</ext:UBLExtension></ext:UBLExtensions>",
            "<cbc:UBLVersionID>UBL 2.1</cbc:UBLVersionID>",
            "<cbc:ID>FEV8</cbc:ID>",
            "</Invoice>"
        );
        let b64 = STANDARD.encode(xml.as_bytes());
        let cuerpo = format!(
            concat!(
                r#"{{"uuid":"ship-1","XmlDocumentKey":"cufe-8","response":"#,
                r#"{{"IsValid":"true","StatusCode":"00","ErrorMessage":{{"string":""}}}},"#,
                r#""XmlBase64Bytes":"{b64}","success":true}}"#,
            ),
            b64 = b64
        );
        let r = clasificar_emision_http(
            201,
            cuerpo.as_bytes(),
            uuid::Uuid::nil(),
            uuid::Uuid::nil(),
            Decimal::ZERO,
        );
        match r {
            ResultadoEmision::Autorizada(d) => {
                assert_eq!(d.numero.as_deref(), Some("FEV8"));
                assert_eq!(d.cufe.as_deref(), Some("cufe-8"));
                assert_eq!(d.referencia_proveedor.as_deref(), Some("ship-1"));
                assert!(d.tiene_pdf);
                assert!(d.tiene_xml);
            }
            otro => panic!("esperaba autorizada: {otro:?}"),
        }
    }

    #[test]
    fn rechazada_con_error_message_objeto_extrae_texto() {
        let cuerpo = concat!(
            r#"{"uuid":"ship-2","response":{"IsValid":"false","StatusCode":"99","#,
            r#""ErrorMessage":{"string":["Regla FAK01 rechazada"]}}}"#,
        )
        .as_bytes();
        let r =
            clasificar_cuerpo_emision(cuerpo, Decimal::ZERO, uuid::Uuid::nil(), uuid::Uuid::nil());
        match r {
            ResultadoEmision::Rechazada {
                mensaje,
                referencia_proveedor,
            } => {
                assert!(mensaje.contains("Regla FAK01 rechazada"));
                assert_eq!(referencia_proveedor.as_deref(), Some("ship-2"));
            }
            otro => panic!("esperaba rechazada: {otro:?}"),
        }
    }

    #[test]
    fn cufe_vacio_cae_a_response_y_json_data() {
        let json_resp = concat!(
            r#"{"XmlDocumentKey":"","xml_document_key":"   ","#,
            r#""response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":"cufe-resp"}}"#,
        );
        match clasificar_cuerpo_emision(
            json_resp.as_bytes(),
            Decimal::ZERO,
            uuid::Uuid::nil(),
            uuid::Uuid::nil(),
        ) {
            ResultadoEmision::Autorizada(d) => {
                assert_eq!(d.cufe.as_deref(), Some("cufe-resp"));
            }
            otro => panic!("esperaba autorizada: {otro:?}"),
        }

        let json_data = concat!(
            r#"{"XmlDocumentKey":"","response":{"IsValid":"true","StatusCode":"00","#,
            r#""XmlDocumentKey":""},"jsonData":{"cufe":"cufe-jd"}}"#,
        );
        match clasificar_cuerpo_emision(
            json_data.as_bytes(),
            Decimal::ZERO,
            uuid::Uuid::nil(),
            uuid::Uuid::nil(),
        ) {
            ResultadoEmision::Autorizada(d) => {
                assert_eq!(d.cufe.as_deref(), Some("cufe-jd"));
            }
            otro => panic!("esperaba autorizada: {otro:?}"),
        }
    }

    #[test]
    fn campos_no_cadena_en_emision_no_rompen_deserializacion() {
        let json = concat!(
            r#"{"prefix":123,"XmlDocumentKey":{"a":1},"xml_document_key":[1],"#,
            r#""response":{"IsValid":true,"StatusCode":"00","XmlDocumentKey":456},"#,
            r#""jsonData":{"cufe":"cufe-ok"},"consecutive":99}"#,
        );
        match clasificar_cuerpo_emision(
            json.as_bytes(),
            Decimal::ZERO,
            uuid::Uuid::nil(),
            uuid::Uuid::nil(),
        ) {
            ResultadoEmision::Autorizada(d) => {
                assert_eq!(d.cufe.as_deref(), Some("cufe-ok"));
                assert_eq!(d.numero.as_deref(), Some("99"));
            }
            otro => panic!("esperaba autorizada: {otro:?}"),
        }
    }

    #[test]
    fn is_valid_booleano_y_numerico_en_emision_y_registro() {
        for json in [
            br#"{"response":{"IsValid":true,"StatusCode":"00"}}"#.as_slice(),
            br#"{"response":{"IsValid":1,"StatusCode":"00"}}"#.as_slice(),
        ] {
            let r = clasificar_cuerpo_emision(
                json,
                Decimal::ZERO,
                uuid::Uuid::nil(),
                uuid::Uuid::nil(),
            );
            assert!(matches!(r, ResultadoEmision::Autorizada(_)));
        }

        for raw in [
            r#"{"response":{"IsValid":true,"StatusCode":"00"}}"#,
            r#"{"response":{"IsValid":1,"StatusCode":"00"}}"#,
        ] {
            let v: Value = serde_json::from_str(raw).unwrap();
            assert!(matches!(
                estado_desde_registro(&v, None),
                EstadoRemoto::Autorizada(_)
            ));
        }

        for raw in [
            r#"{"response":{"IsValid":false,"StatusCode":"99"}}"#,
            r#"{"response":{"IsValid":0,"StatusCode":"99"}}"#,
        ] {
            let v: Value = serde_json::from_str(raw).unwrap();
            assert!(matches!(
                estado_desde_registro(&v, None),
                EstadoRemoto::Rechazada { .. }
            ));
        }
    }

    #[test]
    fn status_code_numerico_en_emision_y_registro() {
        let emision_98 = br#"{"response":{"IsValid":true,"StatusCode":98}}"#;
        assert!(matches!(
            clasificar_cuerpo_emision(
                emision_98,
                Decimal::ZERO,
                uuid::Uuid::nil(),
                uuid::Uuid::nil()
            ),
            ResultadoEmision::Desconocida {
                codigo: "provider_processing",
                ..
            }
        ));

        let emision_99_true = br#"{"response":{"IsValid":true,"StatusCode":99}}"#;
        assert!(!matches!(
            clasificar_cuerpo_emision(
                emision_99_true,
                Decimal::ZERO,
                uuid::Uuid::nil(),
                uuid::Uuid::nil()
            ),
            ResultadoEmision::Autorizada(_)
        ));

        let emision_99_false = br#"{"response":{"IsValid":false,"StatusCode":99}}"#;
        assert!(matches!(
            clasificar_cuerpo_emision(
                emision_99_false,
                Decimal::ZERO,
                uuid::Uuid::nil(),
                uuid::Uuid::nil()
            ),
            ResultadoEmision::Rechazada { .. }
        ));

        let reg_98: Value =
            serde_json::from_str(r#"{"is_valid":1,"response":{"StatusCode":98}}"#).unwrap();
        assert!(matches!(
            estado_desde_registro(&reg_98, None),
            EstadoRemoto::EnProceso
        ));

        let reg_99_true: Value =
            serde_json::from_str(r#"{"is_valid":true,"response":{"StatusCode":99}}"#).unwrap();
        assert!(!matches!(
            estado_desde_registro(&reg_99_true, None),
            EstadoRemoto::Autorizada(_)
        ));

        let reg_99_false: Value =
            serde_json::from_str(r#"{"is_valid":false,"response":{"StatusCode":99}}"#).unwrap();
        assert!(matches!(
            estado_desde_registro(&reg_99_false, None),
            EstadoRemoto::Rechazada { .. }
        ));
    }

    #[test]
    fn prefijo_y_consecutivo_evita_duplicacion() {
        let casos = [
            (
                concat!(
                    r#"{"response":{"IsValid":true,"StatusCode":"00"},"#,
                    r#""prefix":"FEV","consecutive":8}"#,
                ),
                Some("FEV8"),
            ),
            (
                concat!(
                    r#"{"response":{"IsValid":true,"StatusCode":"00"},"#,
                    r#""prefix":"FEV","consecutive":"FEV8"}"#,
                ),
                Some("FEV8"),
            ),
            (
                concat!(
                    r#"{"response":{"IsValid":true,"StatusCode":"00"},"#,
                    r#""prefix":"FEV","consecutive":"fev8"}"#,
                ),
                Some("fev8"),
            ),
        ];
        for (json, esperado) in casos {
            match clasificar_cuerpo_emision(
                json.as_bytes(),
                Decimal::ZERO,
                uuid::Uuid::nil(),
                uuid::Uuid::nil(),
            ) {
                ResultadoEmision::Autorizada(d) => {
                    assert_eq!(d.numero.as_deref(), esperado);
                }
                otro => panic!("esperaba autorizada: {otro:?}"),
            }
        }
    }

    #[test]
    fn numero_valido_filtra_campos_no_xml() {
        let invalido_y_fallback = concat!(
            r#"{"response":{"IsValid":true,"StatusCode":"00"},"#,
            r#""number":"../bad","document_number":"FEV-12"}"#,
        );
        match clasificar_cuerpo_emision(
            invalido_y_fallback.as_bytes(),
            Decimal::ZERO,
            uuid::Uuid::nil(),
            uuid::Uuid::nil(),
        ) {
            ResultadoEmision::Autorizada(d) => {
                assert_eq!(d.numero.as_deref(), Some("FEV-12"));
            }
            otro => panic!("esperaba autorizada: {otro:?}"),
        }

        let solo_invalido =
            br#"{"response":{"IsValid":true,"StatusCode":"00"},"number":"con espacios"}"#;
        match clasificar_cuerpo_emision(
            solo_invalido,
            Decimal::ZERO,
            uuid::Uuid::nil(),
            uuid::Uuid::nil(),
        ) {
            ResultadoEmision::Autorizada(d) => assert!(d.numero.is_none()),
            otro => panic!("esperaba autorizada: {otro:?}"),
        }
    }

    #[test]
    fn xml_fallback_valida_raiz_ubl() {
        let nota_credito = concat!(
            "\u{FEFF}<?xml version=\"1.0\"?><!-- c -->",
            "<ubl:CreditNote xmlns:ubl=\"x\"><cbc:ID>NC1</cbc:ID></ubl:CreditNote>",
        );
        for valido in [
            "<Invoice><cbc:ID>FEV1</cbc:ID></Invoice>",
            nota_credito,
            "<DebitNote><cbc:ID>ND1</cbc:ID></DebitNote>",
        ] {
            let b64 = STANDARD.encode(valido.as_bytes());
            assert!(extraer_numero_desde_xml_base64(&b64).is_some());
        }

        for invalido in [
            "<ApplicationResponse><cbc:ID>AR1</cbc:ID></ApplicationResponse>",
            "<AttachedDocument><cbc:ID>AD1</cbc:ID></AttachedDocument>",
            "</Invoice><cbc:ID>FEV1</cbc:ID>",
            "<Invoice",
        ] {
            let b64 = STANDARD.encode(invalido.as_bytes());
            assert_eq!(extraer_numero_desde_xml_base64(&b64), None);
        }
    }

    #[test]
    fn xml_fallback_casos_borde_etiqueta_id() {
        let con_atributos =
            STANDARD.encode(b"<Invoice><cbc:ID schemeID=\"1\">FEV8</cbc:ID></Invoice>");
        assert_eq!(
            extraer_numero_desde_xml_base64(&con_atributos).as_deref(),
            Some("FEV8")
        );

        let largo = "A".repeat(51);
        let id_largo = STANDARD.encode(format!("<Invoice><cbc:ID>{largo}</cbc:ID></Invoice>"));
        assert_eq!(extraer_numero_desde_xml_base64(&id_largo), None);

        for rechazo in [
            STANDARD.encode(b"<Invoice><cbc:IDx>FEV8</cbc:IDx></Invoice>"),
            STANDARD.encode(b"<Invoice><cbc:ID/></Invoice>"),
            STANDARD.encode(b"<Invoice><cbc:ID attr=\"1\" /></Invoice>"),
            STANDARD.encode(b"<Invoice><cbc:ID>FEV<x/>8</cbc:ID></Invoice>"),
            "no-es-base64!!!".to_owned(),
        ] {
            assert_eq!(extraer_numero_desde_xml_base64(&rechazo), None);
        }
    }

    #[test]
    fn registro_error_message_objeto_y_fallback_a_message() {
        let con_objeto: Value = serde_json::from_str(
            r#"{"is_valid":0,"response":{"ErrorMessage":{"string":["Regla FAK02"]}}}"#,
        )
        .unwrap();
        match estado_desde_registro(&con_objeto, None) {
            EstadoRemoto::Rechazada { mensaje, .. } => {
                assert_eq!(mensaje, "Regla FAK02");
            }
            otro => panic!("esperaba rechazada: {otro:?}"),
        }

        let objeto_vacio_con_message: Value = serde_json::from_str(
            r#"{"is_valid":0,"response":{"ErrorMessage":{"string":""},"message":"fallback msg"}}"#,
        )
        .unwrap();
        match estado_desde_registro(&objeto_vacio_con_message, None) {
            EstadoRemoto::Rechazada { mensaje, .. } => {
                assert_eq!(mensaje, "fallback msg");
            }
            otro => panic!("esperaba rechazada: {otro:?}"),
        }

        let ambos_vacios: Value = serde_json::from_str(
            r#"{"is_valid":0,"response":{"ErrorMessage":{"string":""},"message":"   "}}"#,
        )
        .unwrap();
        assert!(matches!(
            estado_desde_registro(&ambos_vacios, None),
            EstadoRemoto::EnProceso
        ));
    }

    #[test]
    fn data_uuid_validado_con_referencia_segura() {
        let inseguro = concat!(
            r#"{"response":{"IsValid":true,"StatusCode":"00"},"#,
            r#""uuid":"../bad","data":{"uuid":"../../also-bad"}}"#,
        );
        match clasificar_cuerpo_emision(
            inseguro.as_bytes(),
            Decimal::ZERO,
            uuid::Uuid::nil(),
            uuid::Uuid::nil(),
        ) {
            ResultadoEmision::Autorizada(d) => assert!(d.referencia_proveedor.is_none()),
            otro => panic!("esperaba autorizada: {otro:?}"),
        }

        let fallback_valido = concat!(
            r#"{"response":{"IsValid":true,"StatusCode":"00"},"#,
            r#""uuid":"../bad","data":{"uuid":"ship-ok-123"}}"#,
        );
        match clasificar_cuerpo_emision(
            fallback_valido.as_bytes(),
            Decimal::ZERO,
            uuid::Uuid::nil(),
            uuid::Uuid::nil(),
        ) {
            ResultadoEmision::Autorizada(d) => {
                assert_eq!(d.referencia_proveedor.as_deref(), Some("ship-ok-123"));
            }
            otro => panic!("esperaba autorizada: {otro:?}"),
        }
    }

    #[test]
    fn status_code_para_log_sanitiza_y_descarta_secretos() {
        let secreto = RespuestaDian {
            is_valid: None,
            status_code: Some(Value::String("a".repeat(48))),
            xml_document_key: None,
            message: None,
            error_message: None,
        };
        assert_eq!(status_code_para_log(Some(&secreto)), None);

        let largo = RespuestaDian {
            is_valid: None,
            status_code: Some(Value::String(format!("err\u{0001} {}", "x".repeat(40)))),
            xml_document_key: None,
            message: None,
            error_message: None,
        };
        let limpio = status_code_para_log(Some(&largo)).expect("status");
        assert_eq!(limpio.chars().count(), 32);
        assert!(!limpio.contains('\u{0001}'));
    }

    #[test]
    fn numero_en_xml_ubl_prevalece_sobre_number_json() {
        let xml = "<Invoice><cbc:ID>FEV8</cbc:ID></Invoice>";
        let b64 = STANDARD.encode(xml.as_bytes());
        let cuerpo = format!(
            concat!(
                r#"{{"number":8,"response":{{"IsValid":"true","StatusCode":"00"}},"#,
                r#""XmlBase64Bytes":"{b64}"}}"#,
            ),
            b64 = b64
        );
        match clasificar_cuerpo_emision(
            cuerpo.as_bytes(),
            Decimal::ZERO,
            uuid::Uuid::nil(),
            uuid::Uuid::nil(),
        ) {
            ResultadoEmision::Autorizada(d) => {
                assert_eq!(d.numero.as_deref(), Some("FEV8"));
            }
            otro => panic!("esperaba autorizada: {otro:?}"),
        }
    }
}
