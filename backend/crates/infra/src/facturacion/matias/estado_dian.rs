use coral_domain::Ambiente;
use serde::de::{DeserializeSeed, Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;
use serde_json::{Map, Number, Value};
use url::form_urlencoded;
use uuid::Uuid;

const ERROR_CLAVE_JSON_DUPLICADA: &str = "clave JSON duplicada";
const ERROR_PROFUNDIDAD_JSON_EXCEDIDA: &str = "profundidad JSON excedida";
const PROFUNDIDAD_MAXIMA_JSON: usize = 32;

use super::super::{
    normalizar_track_id, DatosAutorizacion, ErrorProveedor, EstadoDianDocumento, EstadoRemoto,
};
use super::cliente::ClienteMatias;
use super::transporte::Peticion;

const CLAVES_IS_VALID: &[&str] = &["IsValid", "is_valid"];

const CLAVE_DOCUMENTO_CANONICA: &str = "XmlDocumentKey";

const CLAVES_DOCUMENTO_SECUNDARIAS: &[&str] = &["xml_document_key"];

const CLAVES_DOCUMENTO_RAIZ: &[&str] = &["XmlDocumentKey", "xml_document_key"];

const CLAVES_CODIGO_DIAN: &[&str] = &[
    "StatusCode",
    "status_code",
    "dian_status_code",
    "DianStatusCode",
];

const CODIGOS_EN_TRANSMISION: &[&str] = &["DOCUMENT_IN_TRANSMISSION", "DOCUMENT_IN_VALIDATION"];

pub async fn consultar_estado_dian(
    cliente: &ClienteMatias,
    track_id: &str,
) -> Result<Option<EstadoDianDocumento>, ErrorProveedor> {
    if cliente.ambiente != Ambiente::Produccion {
        tracing::warn!(
            operacion = "consultar_estado_dian",
            empresa_id = %cliente.empresa_id,
            ambiente = cliente.ambiente.como_db(),
            motivo = "solo_produccion",
            "consulta dian rechazada fuera de produccion"
        );
        return Err(ErrorProveedor::SoloProduccion);
    }
    let Some(track_limpio) = normalizar_track_id(track_id) else {
        tracing::warn!(
            operacion = "consultar_estado_dian",
            empresa_id = %cliente.empresa_id,
            motivo = "track_id_invalido",
            "track_id invalido en consulta dian"
        );
        return Err(ErrorProveedor::ConfiguracionIncompleta("track_id inválido"));
    };
    let codificado: String = form_urlencoded::byte_serialize(track_limpio.as_bytes()).collect();
    let ruta = cliente.ruta_privada(&format!("/status/document/{codificado}"));
    let mut peticion =
        Peticion::post_vacio("consultar_estado_dian", "/status/document/{trackId}", ruta);
    let resp = cliente.enviar(&mut peticion).await?;
    match resp.estado {
        404 => {
            registrar_no_encontrado(cliente.empresa_id);
            Ok(None)
        }
        409 => {
            let estado = mapear_conflicto_transmision(
                Some(cliente.empresa_id),
                &track_limpio,
                &resp.cuerpo,
            )?;
            registrar_en_transmision(cliente.empresa_id, &estado);
            Ok(Some(estado))
        }
        401 | 403 => Err(ErrorProveedor::TokenInvalido),
        429 => Err(ErrorProveedor::Limite {
            retry_after_secs: None,
        }),
        500..=599 => {
            tracing::warn!(
                operacion = "consultar_estado_dian",
                empresa_id = %cliente.empresa_id,
                estado_http = resp.estado,
                "error transitorio del proveedor en consulta dian"
            );
            Err(ErrorProveedor::NoDisponible)
        }
        200 => {
            let estado = mapear_respuesta_con_empresa(
                Some(cliente.empresa_id),
                &track_limpio,
                &resp.cuerpo,
            )?;
            registrar_resultado(cliente.empresa_id, &estado);
            Ok(Some(estado))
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

fn registrar_no_encontrado(empresa_id: Uuid) {
    tracing::info!(
        operacion = "consultar_estado_dian",
        empresa_id = %empresa_id,
        encontrado = false,
        "documento no encontrado en consulta dian"
    );
}

fn registrar_en_transmision(empresa_id: Uuid, estado: &EstadoDianDocumento) {
    tracing::info!(
        operacion = "consultar_estado_dian",
        empresa_id = %empresa_id,
        encontrado = true,
        en_transmision = true,
        codigo_proveedor = ?estado.codigo_proveedor,
        "documento en transmision o validacion en proveedor"
    );
}

fn registrar_resultado(empresa_id: Uuid, estado: &EstadoDianDocumento) {
    tracing::info!(
        operacion = "consultar_estado_dian",
        empresa_id = %empresa_id,
        encontrado = true,
        is_valid = estado.is_valid,
        status_code = ?estado.status_code,
        regla_90 = estado.regla_90,
        tiene_xml_document_key = estado.xml_document_key.is_some(),
        "estado dian consultado en proveedor"
    );
}

fn registrar_respuesta_invalida(
    empresa_id: Option<Uuid>,
    motivo: &'static str,
    estado_http: Option<u16>,
) {
    tracing::warn!(
        operacion = "consultar_estado_dian",
        empresa_id = ?empresa_id,
        motivo,
        estado_http,
        "respuesta invalida en consulta dian del proveedor"
    );
}

struct SemillaObjetoSinDuplicados {
    profundidad: usize,
}

impl<'de> DeserializeSeed<'de> for SemillaObjetoSinDuplicados {
    type Value = Map<String, Value>;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_map(VisitanteObjetoSinDuplicados {
            profundidad: self.profundidad,
        })
    }
}

struct VisitanteObjetoSinDuplicados {
    profundidad: usize,
}

impl<'de> Visitor<'de> for VisitanteObjetoSinDuplicados {
    type Value = Map<String, Value>;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("un objeto JSON sin claves duplicadas")
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut objeto = Map::new();
        while let Some(clave) = map.next_key::<String>()? {
            match objeto.entry(clave) {
                serde_json::map::Entry::Vacant(entrada) => {
                    let crudo: &'de RawValue = map.next_value()?;
                    let valor = parsear_valor_sin_duplicados(crudo, self.profundidad)
                        .map_err(serde::de::Error::custom)?;
                    entrada.insert(valor);
                }
                serde_json::map::Entry::Occupied(_) => {
                    return Err(serde::de::Error::custom(ERROR_CLAVE_JSON_DUPLICADA));
                }
            }
        }
        Ok(objeto)
    }
}

fn parsear_valor_sin_duplicados(crudo: &RawValue, profundidad: usize) -> Result<Value, String> {
    let texto = crudo.get().trim();
    match texto.as_bytes().first() {
        Some(b'{') => {
            let siguiente_profundidad = profundidad + 1;
            if siguiente_profundidad > PROFUNDIDAD_MAXIMA_JSON {
                return Err(ERROR_PROFUNDIDAD_JSON_EXCEDIDA.to_owned());
            }
            let mut deserializer = serde_json::Deserializer::from_str(texto);
            let obj = SemillaObjetoSinDuplicados {
                profundidad: siguiente_profundidad,
            }
            .deserialize(&mut deserializer)
            .map_err(|err| err.to_string())?;
            deserializer.end().map_err(|err| err.to_string())?;
            Ok(Value::Object(obj))
        }
        Some(b'[') => {
            let siguiente_profundidad = profundidad + 1;
            if siguiente_profundidad > PROFUNDIDAD_MAXIMA_JSON {
                return Err(ERROR_PROFUNDIDAD_JSON_EXCEDIDA.to_owned());
            }
            let elementos =
                serde_json::from_str::<Vec<&RawValue>>(texto).map_err(|err| err.to_string())?;
            let mut lista = Vec::with_capacity(elementos.len());
            for elemento in elementos {
                lista.push(parsear_valor_sin_duplicados(
                    elemento,
                    siguiente_profundidad,
                )?);
            }
            Ok(Value::Array(lista))
        }
        Some(b'"') => serde_json::from_str::<String>(texto)
            .map(Value::String)
            .map_err(|err| err.to_string()),
        Some(b't' | b'f') => serde_json::from_str::<bool>(texto)
            .map(Value::Bool)
            .map_err(|err| err.to_string()),
        Some(b'n') => {
            if texto == "null" {
                Ok(Value::Null)
            } else {
                Err("valor nulo JSON invalido".to_owned())
            }
        }
        Some(b'-' | b'0'..=b'9') => texto
            .parse::<Number>()
            .map(Value::Number)
            .map_err(|err| err.to_string()),
        _ => Err("valor JSON invalido".to_owned()),
    }
}

fn deserializar_json_sin_duplicados(
    empresa_id: Option<Uuid>,
    estado_http: Option<u16>,
    cuerpo: &[u8],
) -> Result<Value, ErrorProveedor> {
    let resultado = std::str::from_utf8(cuerpo)
        .map_err(|err| err.to_string())
        .and_then(|texto| serde_json::from_str::<&RawValue>(texto).map_err(|err| err.to_string()))
        .and_then(|crudo| parsear_valor_sin_duplicados(crudo, 0));
    match resultado {
        Ok(valor) => Ok(valor),
        Err(err) => {
            let motivo = if err.contains(ERROR_CLAVE_JSON_DUPLICADA) {
                "json_clave_duplicada"
            } else if err.contains(ERROR_PROFUNDIDAD_JSON_EXCEDIDA) {
                "json_profundidad_excedida"
            } else {
                "json_invalido"
            };
            registrar_respuesta_invalida(empresa_id, motivo, estado_http);
            Err(ErrorProveedor::RespuestaInvalida)
        }
    }
}

fn mapear_conflicto_transmision(
    empresa_id: Option<Uuid>,
    track_id: &str,
    cuerpo: &[u8],
) -> Result<EstadoDianDocumento, ErrorProveedor> {
    let valor = deserializar_json_sin_duplicados(empresa_id, Some(409), cuerpo)?;
    let codigo_proveedor = valor
        .get("code")
        .and_then(Value::as_str)
        .map(str::trim)
        .map(str::to_owned)
        .filter(|c| CODIGOS_EN_TRANSMISION.contains(&c.as_str()));
    let Some(codigo) = codigo_proveedor else {
        registrar_respuesta_invalida(empresa_id, "conflicto_409_no_reconocido", Some(409));
        return Err(ErrorProveedor::RespuestaInvalida);
    };
    Ok(EstadoDianDocumento {
        track_id: track_id.to_owned(),
        xml_document_key: None,
        is_valid: false,
        status_code: None,
        regla_90: false,
        en_transmision: true,
        codigo_proveedor: Some(codigo),
        estado_remoto: EstadoRemoto::EnProceso,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EstadoBooleano {
    Ausente,
    Valor(bool),
    Contradictorio,
}

enum ClaveDocumento {
    Ausente,
    Coincidente(String),
    DiscordanteOInvalida,
}

enum CodigoDian {
    Ausente,
    Presente(String),
    InvalidoOContradictorio,
}

#[cfg(test)]
fn mapear_respuesta(track_id: &str, cuerpo: &[u8]) -> Result<EstadoDianDocumento, ErrorProveedor> {
    mapear_respuesta_con_empresa(None, track_id, cuerpo)
}

fn mapear_respuesta_con_empresa(
    empresa_id: Option<Uuid>,
    track_id: &str,
    cuerpo: &[u8],
) -> Result<EstadoDianDocumento, ErrorProveedor> {
    let valor = deserializar_json_sin_duplicados(empresa_id, Some(200), cuerpo)?;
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
    let raiz_is_valid = match leer_booleano_objeto(&valor, CLAVES_IS_VALID) {
        Ok(v) => v,
        Err(()) => {
            registrar_respuesta_invalida(empresa_id, "is_valid_raiz_invalido", None);
            return Err(ErrorProveedor::RespuestaInvalida);
        }
    };
    let Some(response) = valor.get("response").and_then(Value::as_object) else {
        registrar_respuesta_invalida(empresa_id, "response_invalido", None);
        return Err(ErrorProveedor::RespuestaInvalida);
    };
    if response.is_empty() {
        registrar_respuesta_invalida(empresa_id, "response_vacio", None);
        return Err(ErrorProveedor::RespuestaInvalida);
    }
    let resp_valor = valor.get("response").unwrap();
    let resp_is_valid = match leer_booleano_objeto(resp_valor, CLAVES_IS_VALID) {
        Ok(v) => v,
        Err(()) => {
            registrar_respuesta_invalida(empresa_id, "response_is_valid_invalido", None);
            return Err(ErrorProveedor::RespuestaInvalida);
        }
    };
    let codigo_dian = codigo_dian_respuesta(resp_valor);
    let status_code = match &codigo_dian {
        CodigoDian::Presente(c) => Some(c.clone()),
        _ => None,
    };
    let clave_documento = leer_clave_documento(resp_valor, &valor, track_id);
    let regla_90 = es_regla_90(&codigo_dian, resp_valor, &valor);
    let xml_document_key = match &clave_documento {
        ClaveDocumento::Coincidente(clave) => Some(clave.clone()),
        ClaveDocumento::Ausente | ClaveDocumento::DiscordanteOInvalida => None,
    };
    let is_valid = es_valido_efectivo(
        raiz_is_valid,
        resp_is_valid,
        &codigo_dian,
        &clave_documento,
        regla_90,
    );
    let estado_remoto = clasificar_estado_remoto(
        &clave_documento,
        is_valid,
        raiz_is_valid,
        resp_is_valid,
        &codigo_dian,
        regla_90,
    );
    Ok(EstadoDianDocumento {
        track_id: track_id.to_owned(),
        xml_document_key,
        is_valid,
        status_code,
        regla_90,
        en_transmision: false,
        codigo_proveedor: None,
        estado_remoto,
    })
}

fn hay_contradiccion_validez(raiz_is_valid: EstadoBooleano, resp_is_valid: EstadoBooleano) -> bool {
    raiz_is_valid == EstadoBooleano::Contradictorio
        || resp_is_valid == EstadoBooleano::Contradictorio
        || (raiz_is_valid == EstadoBooleano::Valor(true)
            && resp_is_valid == EstadoBooleano::Valor(false))
        || (raiz_is_valid == EstadoBooleano::Valor(false)
            && resp_is_valid == EstadoBooleano::Valor(true))
}

fn es_rechazo_coherente(raiz_is_valid: EstadoBooleano, resp_is_valid: EstadoBooleano) -> bool {
    let alguno_falso = raiz_is_valid == EstadoBooleano::Valor(false)
        || resp_is_valid == EstadoBooleano::Valor(false);
    let ninguno_verdadero = raiz_is_valid != EstadoBooleano::Valor(true)
        && resp_is_valid != EstadoBooleano::Valor(true);
    let sin_contradiccion = raiz_is_valid != EstadoBooleano::Contradictorio
        && resp_is_valid != EstadoBooleano::Contradictorio;
    alguno_falso && ninguno_verdadero && sin_contradiccion
}

fn es_valido_efectivo(
    raiz_is_valid: EstadoBooleano,
    resp_is_valid: EstadoBooleano,
    codigo_dian: &CodigoDian,
    clave_documento: &ClaveDocumento,
    regla_90: bool,
) -> bool {
    if regla_90 || hay_contradiccion_validez(raiz_is_valid, resp_is_valid) {
        return false;
    }
    matches!(clave_documento, ClaveDocumento::Coincidente(_))
        && resp_is_valid == EstadoBooleano::Valor(true)
        && matches!(codigo_dian, CodigoDian::Presente(c) if c == "00")
}

fn clasificar_estado_remoto(
    clave_documento: &ClaveDocumento,
    is_valid: bool,
    raiz_is_valid: EstadoBooleano,
    resp_is_valid: EstadoBooleano,
    codigo_dian: &CodigoDian,
    regla_90: bool,
) -> EstadoRemoto {
    if regla_90
        || matches!(clave_documento, ClaveDocumento::DiscordanteOInvalida)
        || hay_contradiccion_validez(raiz_is_valid, resp_is_valid)
        || matches!(codigo_dian, CodigoDian::InvalidoOContradictorio)
        || matches!(codigo_dian, CodigoDian::Presente(c) if c == "98")
    {
        return EstadoRemoto::EnProceso;
    }
    if is_valid {
        if let ClaveDocumento::Coincidente(clave) = clave_documento {
            return EstadoRemoto::Autorizada(DatosAutorizacion {
                numero: None,
                cufe: Some(clave.clone()),
                referencia_proveedor: None,
                tiene_pdf: false,
                tiene_xml: false,
                impuestos_reportados_vacios: false,
            });
        }
        return EstadoRemoto::EnProceso;
    }
    if es_rechazo_coherente(raiz_is_valid, resp_is_valid) {
        if let CodigoDian::Presente(codigo) = codigo_dian {
            if let Some(mensaje) = mensaje_rechazo_dian(codigo) {
                return EstadoRemoto::Rechazada {
                    mensaje: mensaje.to_owned(),
                    referencia_proveedor: None,
                };
            }
        }
    }
    EstadoRemoto::EnProceso
}

fn es_regla_90(codigo_dian: &CodigoDian, resp: &Value, raiz: &Value) -> bool {
    if matches!(codigo_dian, CodigoDian::Presente(c) if c == "90") {
        return true;
    }
    texto_menciona_regla_90(resp) || texto_menciona_regla_90(raiz)
}

fn texto_menciona_regla_90(objeto: &Value) -> bool {
    for clave in [
        "StatusDescription",
        "StatusMessage",
        "ErrorMessage",
        "message",
        "error",
    ] {
        if let Some(valor) = objeto.get(clave) {
            if valor_contiene_regla_90(valor) {
                return true;
            }
        }
    }
    false
}

fn valor_contiene_regla_90(valor: &Value) -> bool {
    match valor {
        Value::String(s) => cadena_es_regla_90(s),
        Value::Array(arr) => arr.iter().any(valor_contiene_regla_90),
        Value::Object(obj) => obj.values().any(valor_contiene_regla_90),
        _ => false,
    }
}

fn contiene_mencion_regla_90(texto: &str) -> bool {
    const PALABRA: &str = "regla";
    let bytes = texto.as_bytes();
    let mut inicio = 0;
    while let Some(rel) = texto[inicio..].find(PALABRA) {
        let pos = inicio + rel;
        let limite_izq = pos == 0 || !bytes[pos - 1].is_ascii_alphanumeric();
        let mut cursor = pos + PALABRA.len();
        if limite_izq {
            let mut tuvo_separador = false;
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                tuvo_separador = true;
                cursor += 1;
            }
            if cursor < bytes.len() && bytes[cursor] == b':' {
                tuvo_separador = true;
                cursor += 1;
                while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
            }
            if tuvo_separador && texto[cursor..].starts_with("90") {
                let despues = cursor + 2;
                let siguiente_es_digito = despues < bytes.len() && bytes[despues].is_ascii_digit();
                if !siguiente_es_digito {
                    return true;
                }
            }
        }
        inicio = pos + PALABRA.len();
    }
    false
}

fn cadena_es_regla_90(texto: &str) -> bool {
    let minusculas = texto.to_ascii_lowercase();
    contiene_mencion_regla_90(&minusculas) || minusculas.contains("procesado anteriormente")
}

fn leer_clave_documento(resp: &Value, raiz: &Value, track_id: &str) -> ClaveDocumento {
    let mut canonica: Option<String> = None;
    let mut canonica_vacia = false;
    if let Some(valor) = resp.get(CLAVE_DOCUMENTO_CANONICA) {
        if !valor.is_null() {
            let Some(texto) = valor.as_str() else {
                return ClaveDocumento::DiscordanteOInvalida;
            };
            let limpio = texto.trim();
            if limpio.is_empty() {
                canonica_vacia = true;
            } else {
                let Some(normalizada) = normalizar_track_id(limpio) else {
                    return ClaveDocumento::DiscordanteOInvalida;
                };
                if !normalizada.eq_ignore_ascii_case(track_id) {
                    return ClaveDocumento::DiscordanteOInvalida;
                }
                canonica = Some(normalizada);
            }
        }
    }
    let adicionales = CLAVES_DOCUMENTO_SECUNDARIAS
        .iter()
        .filter_map(|clave| resp.get(*clave))
        .chain(
            CLAVES_DOCUMENTO_RAIZ
                .iter()
                .filter_map(|clave| raiz.get(*clave)),
        );
    for valor in adicionales {
        if valor.is_null() {
            continue;
        }
        let Some(texto) = valor.as_str() else {
            return ClaveDocumento::DiscordanteOInvalida;
        };
        let limpio = texto.trim();
        if limpio.is_empty() {
            if canonica.is_some() {
                return ClaveDocumento::DiscordanteOInvalida;
            }
            continue;
        }
        let Some(normalizada) = normalizar_track_id(limpio) else {
            return ClaveDocumento::DiscordanteOInvalida;
        };
        if !normalizada.eq_ignore_ascii_case(track_id) || canonica_vacia {
            return ClaveDocumento::DiscordanteOInvalida;
        }
    }
    match canonica {
        Some(clave) => ClaveDocumento::Coincidente(clave),
        None => ClaveDocumento::Ausente,
    }
}

fn codigo_dian_respuesta(resp: &Value) -> CodigoDian {
    let mut encontrado: Option<String> = None;
    for clave in CLAVES_CODIGO_DIAN {
        let Some(valor) = resp.get(*clave) else {
            continue;
        };
        if valor.is_null() {
            continue;
        }
        let Some(normalizado) = normalizar_codigo_dian(valor) else {
            return CodigoDian::InvalidoOContradictorio;
        };
        match &encontrado {
            Some(previo) if previo != &normalizado => {
                return CodigoDian::InvalidoOContradictorio;
            }
            None => encontrado = Some(normalizado),
            Some(_) => {}
        }
    }
    match encontrado {
        Some(codigo) => CodigoDian::Presente(codigo),
        None => CodigoDian::Ausente,
    }
}

fn normalizar_codigo_dian(valor: &Value) -> Option<String> {
    match valor {
        Value::String(s) => {
            let limpio = s.trim();
            if limpio.is_empty() || limpio.len() > 6 || !limpio.chars().all(|c| c.is_ascii_digit())
            {
                None
            } else {
                Some(limpio.to_owned())
            }
        }
        Value::Number(n) => n.as_u64().filter(|v| *v <= 999_999).map(|v| v.to_string()),
        _ => None,
    }
}

fn leer_booleano_objeto(objeto: &Value, claves: &[&str]) -> Result<EstadoBooleano, ()> {
    let mut estado = EstadoBooleano::Ausente;
    for clave in claves {
        let Some(valor) = objeto.get(*clave) else {
            continue;
        };
        let Some(actual) = leer_booleano_opcional(Some(valor))? else {
            continue;
        };
        estado = match estado {
            EstadoBooleano::Ausente => EstadoBooleano::Valor(actual),
            EstadoBooleano::Valor(previo) if previo == actual => EstadoBooleano::Valor(previo),
            EstadoBooleano::Valor(_) | EstadoBooleano::Contradictorio => {
                EstadoBooleano::Contradictorio
            }
        };
    }
    Ok(estado)
}

fn leer_booleano_opcional(valor: Option<&Value>) -> Result<Option<bool>, ()> {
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

fn mensaje_rechazo_dian(codigo: &str) -> Option<&'static str> {
    match codigo {
        "66" => Some("Rechazado por DIAN (código 66)"),
        "99" => Some("Rechazado por DIAN (código 99)"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizar_track_id_rechaza_traversal_y_vacios() {
        assert_eq!(
            normalizar_track_id("  abc123-DEF_456  ").as_deref(),
            Some("abc123-DEF_456")
        );
        assert_eq!(normalizar_track_id(""), None);
        assert_eq!(normalizar_track_id("   "), None);
        assert_eq!(normalizar_track_id("../otro"), None);
        assert_eq!(normalizar_track_id("a/b"), None);
        assert_eq!(normalizar_track_id("a?b=1"), None);
        assert_eq!(normalizar_track_id(&"a".repeat(129)), None);
    }

    #[test]
    fn valido_con_y_sin_is_valid_en_raiz() {
        let con_raiz = br#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":"CUFE-123"}}"#;
        let estado = mapear_respuesta("CUFE-123", con_raiz).unwrap();
        assert!(estado.is_valid);
        assert!(!estado.regla_90);
        assert!(!estado.en_transmision);
        assert_eq!(estado.status_code.as_deref(), Some("00"));
        assert_eq!(estado.xml_document_key.as_deref(), Some("CUFE-123"));
        match &estado.estado_remoto {
            EstadoRemoto::Autorizada(datos) => {
                assert_eq!(datos.cufe.as_deref(), Some("CUFE-123"));
                assert!(!datos.tiene_pdf);
                assert!(!datos.tiene_xml);
            }
            otro => panic!("esperaba autorizada: {otro:?}"),
        }

        let sin_raiz = br#"{"success":true,"response":{"IsValid":true,"StatusCode":"00","XmlDocumentKey":"cufe-123"}}"#;
        let estado_pmv3 = mapear_respuesta("CUFE-123", sin_raiz).unwrap();
        assert!(estado_pmv3.is_valid);
        match &estado_pmv3.estado_remoto {
            EstadoRemoto::Autorizada(datos) => {
                assert_eq!(datos.cufe.as_deref(), Some("cufe-123"));
                assert!(!datos.tiene_pdf);
                assert!(!datos.tiene_xml);
            }
            otro => panic!("esperaba autorizada: {otro:?}"),
        }
    }

    #[test]
    fn xml_document_key_ausente_null_vacia_o_espacios_no_autoriza() {
        let casos: &[&[u8]] = &[
            br#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00"}}"#,
            br#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":null}}"#,
            br#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":""}}"#,
            br#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":"   "}}"#,
        ];
        for cuerpo in casos {
            let estado = mapear_respuesta("CUFE-123", cuerpo).unwrap();
            assert!(!estado.is_valid);
            assert_eq!(estado.xml_document_key, None);
            assert!(matches!(estado.estado_remoto, EstadoRemoto::EnProceso));
        }
    }

    #[test]
    fn alias_response_xml_document_key_no_suple_clave_canonica() {
        let casos_sin_canonica: &[&[u8]] = &[
            br#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":null,"xml_document_key":"CUFE-123"}}"#,
            br#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00","xml_document_key":"CUFE-123"}}"#,
            br#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":"","xml_document_key":"CUFE-123"}}"#,
            br#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":"   ","xml_document_key":"CUFE-123"}}"#,
            br#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":"CUFE-123","xml_document_key":"CUFE-OTRO"}}"#,
            br#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":"CUFE-123","xml_document_key":""}}"#,
            br#"{"success":true,"is_valid":0,"response":{"IsValid":"false","StatusCode":"99","XmlDocumentKey":null,"xml_document_key":"CUFE-OTRO"}}"#,
        ];
        for cuerpo in casos_sin_canonica {
            let estado = mapear_respuesta("CUFE-123", cuerpo).unwrap();
            assert!(!estado.is_valid);
            assert_eq!(estado.xml_document_key, None);
            assert!(matches!(estado.estado_remoto, EstadoRemoto::EnProceso));
        }

        let canonica_y_alias_iguales = br#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":"CUFE-123","xml_document_key":"cufe-123"}}"#;
        let estado_ok = mapear_respuesta("CUFE-123", canonica_y_alias_iguales).unwrap();
        assert!(estado_ok.is_valid);
        assert_eq!(estado_ok.xml_document_key.as_deref(), Some("CUFE-123"));
        assert!(matches!(
            estado_ok.estado_remoto,
            EstadoRemoto::Autorizada(_)
        ));
    }

    #[test]
    fn clave_raiz_coincidente_no_suple_response_ausente_null_vacia_o_espacios() {
        let casos: &[&[u8]] = &[
            br#"{"success":true,"is_valid":1,"XmlDocumentKey":"CUFE-123","response":{"IsValid":"true","StatusCode":"00"}}"#,
            br#"{"success":true,"is_valid":1,"xml_document_key":"CUFE-123","response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":null}}"#,
            br#"{"success":true,"is_valid":1,"XmlDocumentKey":"CUFE-123","response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":""}}"#,
            br#"{"success":true,"is_valid":1,"XmlDocumentKey":"CUFE-123","response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":"   \t  "}}"#,
            br#"{"success":true,"is_valid":1,"XmlDocumentKey":"   ","response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":"CUFE-123"}}"#,
        ];
        for cuerpo in casos {
            let estado = mapear_respuesta("CUFE-123", cuerpo).unwrap();
            assert!(!estado.is_valid);
            assert_eq!(estado.xml_document_key, None);
            assert!(matches!(estado.estado_remoto, EstadoRemoto::EnProceso));
        }
    }

    #[test]
    fn raiz_is_valid_cero_impide_autorizar() {
        let cuerpo = br#"{"success":true,"is_valid":0,"response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":"CUFE-123"}}"#;
        let estado = mapear_respuesta("CUFE-123", cuerpo).unwrap();
        assert!(!estado.is_valid);
        assert!(matches!(estado.estado_remoto, EstadoRemoto::EnProceso));
    }

    #[test]
    fn alias_contradictorios_de_validez_y_claves_clasifican_conservadoramente() {
        let alias_resp_contradictorio = br#"{"success":true,"response":{"IsValid":true,"is_valid":false,"StatusCode":"00","XmlDocumentKey":"CUFE-123"}}"#;
        let estado_resp = mapear_respuesta("CUFE-123", alias_resp_contradictorio).unwrap();
        assert!(!estado_resp.is_valid);
        assert!(matches!(estado_resp.estado_remoto, EstadoRemoto::EnProceso));

        let alias_raiz_contradictorio = br#"{"success":true,"is_valid":1,"IsValid":false,"response":{"IsValid":true,"StatusCode":"00","XmlDocumentKey":"CUFE-123"}}"#;
        let estado_raiz = mapear_respuesta("CUFE-123", alias_raiz_contradictorio).unwrap();
        assert!(!estado_raiz.is_valid);
        assert!(matches!(estado_raiz.estado_remoto, EstadoRemoto::EnProceso));

        let claves_contradictorias = br#"{"success":true,"is_valid":1,"XmlDocumentKey":"CUFE-OTRO","response":{"IsValid":true,"StatusCode":"00","XmlDocumentKey":"CUFE-123"}}"#;
        let estado_clave = mapear_respuesta("CUFE-123", claves_contradictorias).unwrap();
        assert!(!estado_clave.is_valid);
        assert_eq!(estado_clave.xml_document_key, None);
        assert!(matches!(
            estado_clave.estado_remoto,
            EstadoRemoto::EnProceso
        ));

        let rechazo_contradictorio = br#"{"success":true,"is_valid":1,"response":{"IsValid":false,"StatusCode":"99","XmlDocumentKey":"CUFE-123"}}"#;
        let estado_rechazo = mapear_respuesta("CUFE-123", rechazo_contradictorio).unwrap();
        assert!(!estado_rechazo.is_valid);
        assert!(matches!(
            estado_rechazo.estado_remoto,
            EstadoRemoto::EnProceso
        ));

        let rechazo_resp_contradictorio = br#"{"success":true,"response":{"IsValid":true,"is_valid":false,"StatusCode":"66","XmlDocumentKey":"CUFE-123"}}"#;
        let estado_rechazo_resp =
            mapear_respuesta("CUFE-123", rechazo_resp_contradictorio).unwrap();
        assert!(!estado_rechazo_resp.is_valid);
        assert!(matches!(
            estado_rechazo_resp.estado_remoto,
            EstadoRemoto::EnProceso
        ));
    }

    #[test]
    fn xml_document_key_incoherente_no_autoriza_ni_rechaza_ni_expone_clave() {
        let cuerpo_valido = br#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":"CUFE-DISTINTO"}}"#;
        let estado = mapear_respuesta("CUFE-123", cuerpo_valido).unwrap();
        assert!(!estado.is_valid);
        assert_eq!(estado.xml_document_key, None);
        assert!(matches!(estado.estado_remoto, EstadoRemoto::EnProceso));

        let cuerpo_rechazo = br#"{"success":true,"is_valid":0,"response":{"IsValid":"false","StatusCode":"99","XmlDocumentKey":"CUFE-DISTINTO"}}"#;
        let estado_rechazo = mapear_respuesta("CUFE-123", cuerpo_rechazo).unwrap();
        assert!(!estado_rechazo.is_valid);
        assert_eq!(estado_rechazo.xml_document_key, None);
        assert!(matches!(
            estado_rechazo.estado_remoto,
            EstadoRemoto::EnProceso
        ));
    }

    #[test]
    fn regla_90_clasifica_conservadoramente_y_delimita_numero() {
        let cuerpo = br#"{"success":true,"is_valid":0,"response":{"IsValid":"false","StatusCode":"90","StatusDescription":"Regla: 90, Rechazo: Documento procesado anteriormente.","XmlDocumentKey":"CUFE-90"}}"#;
        let estado = mapear_respuesta("CUFE-90", cuerpo).unwrap();
        assert!(!estado.is_valid);
        assert!(estado.regla_90);
        assert_eq!(estado.status_code.as_deref(), Some("90"));
        assert!(matches!(estado.estado_remoto, EstadoRemoto::EnProceso));

        let textual_con_is_valid_true = br#"{"success":true,"response":{"IsValid":true,"StatusCode":"00","ErrorMessage":"Regla: 90, documento ya existe","XmlDocumentKey":"CUFE-90"}}"#;
        let estado_textual = mapear_respuesta("CUFE-90", textual_con_is_valid_true).unwrap();
        assert!(!estado_textual.is_valid);
        assert!(estado_textual.regla_90);
        assert!(matches!(
            estado_textual.estado_remoto,
            EstadoRemoto::EnProceso
        ));

        let regla_900 = br#"{"success":true,"is_valid":0,"response":{"IsValid":"false","StatusCode":"99","ErrorMessage":"Regla: 900, error distinto","XmlDocumentKey":"CUFE-900"}}"#;
        let estado_900 = mapear_respuesta("CUFE-900", regla_900).unwrap();
        assert!(!estado_900.is_valid);
        assert!(!estado_900.regla_90);
        assert!(matches!(
            estado_900.estado_remoto,
            EstadoRemoto::Rechazada { .. }
        ));

        let regla_901 = br#"{"success":true,"is_valid":0,"response":{"IsValid":"false","StatusCode":"66","StatusDescription":"Regla 901 otro fallo","XmlDocumentKey":"CUFE-901"}}"#;
        let estado_901 = mapear_respuesta("CUFE-901", regla_901).unwrap();
        assert!(!estado_901.regla_90);
        assert!(matches!(
            estado_901.estado_remoto,
            EstadoRemoto::Rechazada { .. }
        ));

        let regla_900_sin_espacio = br#"{"success":true,"is_valid":0,"response":{"IsValid":"false","StatusCode":"99","ErrorMessage":"Regla:900, error distinto","XmlDocumentKey":"CUFE-900"}}"#;
        let estado_900_sin_espacio = mapear_respuesta("CUFE-900", regla_900_sin_espacio).unwrap();
        assert!(!estado_900_sin_espacio.regla_90);
        assert!(matches!(
            estado_900_sin_espacio.estado_remoto,
            EstadoRemoto::Rechazada { .. }
        ));

        for variante in [
            "Regla:90, documento duplicado",
            "Regla:  90, documento duplicado",
            "Regla:\t90, documento duplicado",
            "Regla  90, documento duplicado",
        ] {
            for (codigo, is_valid_str) in [("00", "true"), ("66", "false"), ("99", "false")] {
                let en_resp = serde_json::json!({
                    "success": true,
                    "response": {
                        "IsValid": is_valid_str,
                        "StatusCode": codigo,
                        "ErrorMessage": variante,
                        "XmlDocumentKey": "CUFE-VAR"
                    }
                });
                let est_resp =
                    mapear_respuesta("CUFE-VAR", en_resp.to_string().as_bytes()).unwrap();
                assert!(!est_resp.is_valid);
                assert!(est_resp.regla_90);
                assert!(matches!(est_resp.estado_remoto, EstadoRemoto::EnProceso));

                let en_raiz = serde_json::json!({
                    "success": true,
                    "message": variante,
                    "response": {
                        "IsValid": is_valid_str,
                        "StatusCode": codigo,
                        "XmlDocumentKey": "CUFE-VAR"
                    }
                });
                let est_raiz =
                    mapear_respuesta("CUFE-VAR", en_raiz.to_string().as_bytes()).unwrap();
                assert!(!est_raiz.is_valid);
                assert!(est_raiz.regla_90);
                assert!(matches!(est_raiz.estado_remoto, EstadoRemoto::EnProceso));
            }
        }
    }

    #[test]
    fn codigo_98_y_rechazos_explicitos_66_99() {
        let c98 =
            br#"{"success":true,"is_valid":0,"response":{"IsValid":"false","StatusCode":"98"}}"#;
        let e98 = mapear_respuesta("CUFE-98", c98).unwrap();
        assert!(!e98.is_valid);
        assert_eq!(e98.status_code.as_deref(), Some("98"));
        assert!(matches!(e98.estado_remoto, EstadoRemoto::EnProceso));

        let secreto = "Authorization: Bearer super-secret-token-value-1234567890";
        let c99 = serde_json::json!({
            "success": true,
            "is_valid": 0,
            "response": {
                "IsValid": "false",
                "StatusCode": "99",
                "ErrorMessage": secreto
            }
        });
        let e99 = mapear_respuesta("CUFE-99", c99.to_string().as_bytes()).unwrap();
        assert!(!e99.is_valid);
        assert!(!e99.regla_90);
        assert_eq!(e99.status_code.as_deref(), Some("99"));
        match &e99.estado_remoto {
            EstadoRemoto::Rechazada { mensaje, .. } => {
                assert_eq!(mensaje, "Rechazado por DIAN (código 99)");
                assert!(!mensaje.contains("super-secret-token-value-1234567890"));
            }
            otro => panic!("esperaba rechazada: {otro:?}"),
        }
        assert!(!format!("{e99:?}").contains("CUFE-99"));
        assert!(!format!("{e99:?}").contains("super-secret-token-value-1234567890"));
    }

    #[test]
    fn conflicto_409_solo_acepta_codigos_conocidos() {
        let transmision = mapear_conflicto_transmision(
            None,
            "CUFE-409",
            br#"{"success":false,"code":"DOCUMENT_IN_TRANSMISSION","message":"Bearer secreto"}"#,
        )
        .expect("409 transmision");
        assert!(!transmision.is_valid);
        assert!(transmision.en_transmision);
        assert_eq!(
            transmision.codigo_proveedor.as_deref(),
            Some("DOCUMENT_IN_TRANSMISSION")
        );
        assert!(matches!(transmision.estado_remoto, EstadoRemoto::EnProceso));

        let validacion = mapear_conflicto_transmision(
            None,
            "CUFE-409",
            br#"{"success":false,"code":"DOCUMENT_IN_VALIDATION"}"#,
        )
        .expect("409 validacion");
        assert!(validacion.en_transmision);
        assert_eq!(
            validacion.codigo_proveedor.as_deref(),
            Some("DOCUMENT_IN_VALIDATION")
        );

        for cuerpo in [
            br#"{"success":false,"code":"SECRETO_NO_PERMITIDO"}"#.as_slice(),
            br#"{"success":false}"#.as_slice(),
            b"".as_slice(),
            b"<html>409 Conflict</html>".as_slice(),
        ] {
            let err = mapear_conflicto_transmision(None, "CUFE-409", cuerpo)
                .expect_err("409 no reconocido");
            assert!(matches!(err, ErrorProveedor::RespuestaInvalida));
        }
    }

    #[test]
    fn rechaza_claves_json_duplicadas_en_respuesta_200_en_ambos_ordenes() {
        let casos: &[&[u8]] = &[
            br#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":"CUFE-OTRO","XmlDocumentKey":"CUFE-123"}}"#,
            br#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":"CUFE-123","XmlDocumentKey":"CUFE-OTRO"}}"#,
            br#"{"success":true,"is_valid":1,"response":{"IsValid":true,"IsValid":false,"StatusCode":"00","XmlDocumentKey":"CUFE-123"}}"#,
            br#"{"success":true,"is_valid":1,"response":{"IsValid":false,"IsValid":true,"StatusCode":"00","XmlDocumentKey":"CUFE-123"}}"#,
            br#"{"success":true,"is_valid":0,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":"CUFE-123"}}"#,
            br#"{"success":true,"is_valid":1,"is_valid":0,"response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":"CUFE-123"}}"#,
            br#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"99","StatusCode":"00","XmlDocumentKey":"CUFE-123"}}"#,
            br#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00","StatusCode":"99","XmlDocumentKey":"CUFE-123"}}"#,
            br#"{"success":true,"response":{"IsValid":false,"StatusCode":"99","XmlDocumentKey":"CUFE-123"},"response":{"IsValid":true,"StatusCode":"00","XmlDocumentKey":"CUFE-123"}}"#,
            br#"{"success":true,"response":{"IsValid":true,"StatusCode":"00","XmlDocumentKey":"CUFE-123"},"response":{"IsValid":false,"StatusCode":"99","XmlDocumentKey":"CUFE-123"}}"#,
            br#"{"success":true,"response":{"IsValid":true,"StatusCode":"00","XmlDocumentKey":"CUFE-123","ErrorMessage":[{"detalle":"a","detalle":"b"}]}}"#,
            br#"{"success":true,"response":{"IsValid":false,"Is\u0056alid":true,"StatusCode":"00","XmlDocumentKey":"CUFE-123"}}"#,
        ];
        for cuerpo in casos {
            let err = mapear_respuesta("CUFE-123", cuerpo).expect_err("debe rechazar duplicado");
            assert!(matches!(err, ErrorProveedor::RespuestaInvalida));
        }
    }

    #[test]
    fn rechaza_claves_json_duplicadas_en_conflicto_409_en_ambos_ordenes() {
        let casos: &[&[u8]] = &[
            br#"{"success":false,"code":"OTRO_ERROR","code":"DOCUMENT_IN_TRANSMISSION"}"#,
            br#"{"success":false,"code":"DOCUMENT_IN_TRANSMISSION","code":"OTRO_ERROR"}"#,
            br#"{"success":false,"code":"DOCUMENT_IN_TRANSMISSION","code":"DOCUMENT_IN_VALIDATION"}"#,
            br#"{"success":false,"code":"DOCUMENT_IN_VALIDATION","code":"DOCUMENT_IN_TRANSMISSION"}"#,
        ];
        for cuerpo in casos {
            let err = mapear_conflicto_transmision(None, "CUFE-409", cuerpo)
                .expect_err("debe rechazar duplicado en 409");
            assert!(matches!(err, ErrorProveedor::RespuestaInvalida));
        }
    }

    #[test]
    fn objeto_con_clave_privada_serde_json_no_suplanta_numero() {
        let cuerpo = br#"{"response":{"IsValid":{"$serde_json::private::Number":"1"},"StatusCode":"00","XmlDocumentKey":"CUFE-123"}}"#;
        let valor = deserializar_json_sin_duplicados(None, Some(200), cuerpo).unwrap();
        assert!(valor["response"]["IsValid"].is_object());
        assert!(!valor["response"]["IsValid"].is_number());

        let resultado = mapear_respuesta("CUFE-123", cuerpo);
        assert!(matches!(resultado, Err(ErrorProveedor::RespuestaInvalida)));

        let cuerpo_raiz = br#"{"is_valid":{"$serde_json::private::Number":"1"},"response":{"IsValid":true,"StatusCode":"00","XmlDocumentKey":"CUFE-123"}}"#;
        assert!(matches!(
            mapear_respuesta("CUFE-123", cuerpo_raiz),
            Err(ErrorProveedor::RespuestaInvalida)
        ));

        let cuerpo_raw = br#"{"response":{"IsValid":{"$serde_json::private::RawValue":"1"},"StatusCode":"00","XmlDocumentKey":"CUFE-123"}}"#;
        assert!(matches!(
            mapear_respuesta("CUFE-123", cuerpo_raw),
            Err(ErrorProveedor::RespuestaInvalida)
        ));
    }

    fn construir_objetos_anidados(niveles: usize) -> String {
        let mut json = String::new();
        for _ in 0..niveles {
            json.push_str("{\"a\":");
        }
        json.push('1');
        for _ in 0..niveles {
            json.push('}');
        }
        json
    }

    fn construir_arreglos_anidados(niveles: usize) -> String {
        let mut json = String::new();
        for _ in 0..niveles {
            json.push('[');
        }
        json.push('1');
        for _ in 0..niveles {
            json.push(']');
        }
        json
    }

    #[test]
    fn rechaza_json_profundamente_anidado_en_200_y_409() {
        let limite_objetos = construir_objetos_anidados(PROFUNDIDAD_MAXIMA_JSON);
        assert!(
            deserializar_json_sin_duplicados(None, Some(200), limite_objetos.as_bytes()).is_ok()
        );
        let limite_arreglos = construir_arreglos_anidados(PROFUNDIDAD_MAXIMA_JSON);
        assert!(
            deserializar_json_sin_duplicados(None, Some(200), limite_arreglos.as_bytes()).is_ok()
        );

        let excede_objetos = construir_objetos_anidados(PROFUNDIDAD_MAXIMA_JSON + 1);
        assert!(matches!(
            deserializar_json_sin_duplicados(None, Some(200), excede_objetos.as_bytes()),
            Err(ErrorProveedor::RespuestaInvalida)
        ));
        let excede_arreglos = construir_arreglos_anidados(PROFUNDIDAD_MAXIMA_JSON + 1);
        assert!(matches!(
            deserializar_json_sin_duplicados(None, Some(200), excede_arreglos.as_bytes()),
            Err(ErrorProveedor::RespuestaInvalida)
        ));

        let objetos_64_en_200 = format!(
            "{{\"success\":true,\"response\":{{\"IsValid\":true,\"StatusCode\":\"00\",\"XmlDocumentKey\":\"CUFE-123\",\"ErrorMessage\":{}}}}}",
            construir_objetos_anidados(64)
        );
        assert!(matches!(
            mapear_respuesta("CUFE-123", objetos_64_en_200.as_bytes()),
            Err(ErrorProveedor::RespuestaInvalida)
        ));

        let arreglos_64_en_200 = format!(
            "{{\"success\":true,\"response\":{{\"IsValid\":true,\"StatusCode\":\"00\",\"XmlDocumentKey\":\"CUFE-123\",\"ErrorMessage\":{}}}}}",
            construir_arreglos_anidados(64)
        );
        assert!(matches!(
            mapear_respuesta("CUFE-123", arreglos_64_en_200.as_bytes()),
            Err(ErrorProveedor::RespuestaInvalida)
        ));

        let objetos_64_en_409 = format!(
            "{{\"success\":false,\"code\":\"DOCUMENT_IN_TRANSMISSION\",\"detalle\":{}}}",
            construir_objetos_anidados(64)
        );
        assert!(matches!(
            mapear_conflicto_transmision(None, "CUFE-409", objetos_64_en_409.as_bytes()),
            Err(ErrorProveedor::RespuestaInvalida)
        ));

        let arreglos_64_en_409 = format!(
            "{{\"success\":false,\"code\":\"DOCUMENT_IN_TRANSMISSION\",\"detalle\":{}}}",
            construir_arreglos_anidados(64)
        );
        assert!(matches!(
            mapear_conflicto_transmision(None, "CUFE-409", arreglos_64_en_409.as_bytes()),
            Err(ErrorProveedor::RespuestaInvalida)
        ));
    }
}
