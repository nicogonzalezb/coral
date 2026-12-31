use serde_json::Value;
use url::form_urlencoded;
use uuid::Uuid;

use super::super::{
    ConsultaEstadoInterno, DatosAutorizacion, ErrorProveedor, EstadoInternoDocumento, EstadoRemoto,
    EstadoValidacionProveedor, QrDocumento,
};
use super::cliente::ClienteMatias;
use super::respuestas::referencia_segura;
use super::transporte::Peticion;

pub async fn consultar_estado_interno(
    cliente: &ClienteMatias,
    consulta: &ConsultaEstadoInterno,
) -> Result<Option<EstadoInternoDocumento>, ErrorProveedor> {
    let query = query_desde_consulta(consulta);
    let ruta = cliente.ruta_privada(&format!("/status{query}"));
    let mut peticion = Peticion::get("consultar_estado_interno", "/status", ruta);
    let resp = cliente.enviar(&mut peticion).await?;
    if resp.estado == 404 {
        registrar_no_encontrado(cliente.empresa_id);
        return Ok(None);
    }
    if matches!(resp.estado, 401 | 403) {
        return Err(ErrorProveedor::TokenInvalido);
    }
    if resp.estado == 429 {
        return Err(ErrorProveedor::Limite {
            retry_after_secs: None,
        });
    }
    if resp.estado != 200 {
        registrar_respuesta_invalida(
            Some(cliente.empresa_id),
            "estado_http_inesperado",
            Some(resp.estado),
        );
        return Err(ErrorProveedor::RespuestaInvalida);
    }
    let resultado = mapear_respuesta_con_empresa(Some(cliente.empresa_id), &resp.cuerpo)?;
    match &resultado {
        Some(estado) => registrar_encontrado(cliente.empresa_id, estado),
        None => registrar_no_encontrado(cliente.empresa_id),
    }
    Ok(resultado)
}

fn registrar_no_encontrado(empresa_id: Uuid) {
    tracing::info!(
        operacion = "consultar_estado_interno",
        empresa_id = %empresa_id,
        encontrado = false,
        "documento no encontrado en estado interno del proveedor"
    );
}

fn registrar_encontrado(empresa_id: Uuid, estado: &EstadoInternoDocumento) {
    tracing::info!(
        operacion = "consultar_estado_interno",
        empresa_id = %empresa_id,
        encontrado = true,
        is_valid = estado.is_valid,
        validation_state = estado.validation_state.as_str(),
        tiene_document_key = estado.document_key.is_some(),
        tiene_qr = estado.qr.is_some(),
        "estado interno consultado en proveedor"
    );
}

fn registrar_respuesta_invalida(
    empresa_id: Option<Uuid>,
    motivo: &'static str,
    estado_http: Option<u16>,
) {
    tracing::warn!(
        operacion = "consultar_estado_interno",
        empresa_id = ?empresa_id,
        motivo,
        estado_http,
        "respuesta invalida en estado interno del proveedor"
    );
}

fn query_desde_consulta(consulta: &ConsultaEstadoInterno) -> String {
    let mut buf = String::new();
    let numero = consulta.numero.numero_completo();
    let prefijo =
        texto_no_vacio(consulta.prefix.as_deref()).or_else(|| consulta.numero.prefijo_explicito());
    {
        let mut serializador = form_urlencoded::Serializer::new(&mut buf);
        if !numero.is_empty() {
            serializador.append_pair("number", &numero);
        }
        if let Some(prefijo) = prefijo {
            serializador.append_pair("prefix", prefijo);
        }
        if let Some(resolucion) = texto_no_vacio(consulta.resolution.as_deref()) {
            serializador.append_pair("resolution", resolucion);
        }
        if let Some(orden) = texto_no_vacio(consulta.order_number.as_deref()) {
            serializador.append_pair("order_number", orden);
        }
        if let Some(tipo) = consulta.type_document_id {
            serializador.append_pair("type_document_id", &tipo.to_string());
        }
        serializador.finish();
    }
    if buf.is_empty() {
        String::new()
    } else {
        format!("?{buf}")
    }
}

fn texto_no_vacio(valor: Option<&str>) -> Option<&str> {
    valor.map(str::trim).filter(|s| !s.is_empty())
}

#[cfg(test)]
fn mapear_respuesta(cuerpo: &[u8]) -> Result<Option<EstadoInternoDocumento>, ErrorProveedor> {
    mapear_respuesta_con_empresa(None, cuerpo)
}

fn mapear_respuesta_con_empresa(
    empresa_id: Option<Uuid>,
    cuerpo: &[u8],
) -> Result<Option<EstadoInternoDocumento>, ErrorProveedor> {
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
    let Some(doc) = valor.get("document") else {
        registrar_respuesta_invalida(empresa_id, "document_ausente", None);
        return Err(ErrorProveedor::RespuestaInvalida);
    };
    if doc.is_null() {
        return Ok(None);
    }
    let Some(objeto) = doc.as_object() else {
        registrar_respuesta_invalida(empresa_id, "document_no_objeto", None);
        return Err(ErrorProveedor::RespuestaInvalida);
    };
    if objeto.is_empty() {
        registrar_respuesta_invalida(empresa_id, "document_vacio", None);
        return Err(ErrorProveedor::RespuestaInvalida);
    }
    Ok(Some(mapear_documento(empresa_id, doc)?))
}

fn mapear_documento(
    empresa_id: Option<Uuid>,
    doc: &Value,
) -> Result<EstadoInternoDocumento, ErrorProveedor> {
    let Some(is_valid) = leer_is_valid(doc) else {
        registrar_respuesta_invalida(empresa_id, "is_valid_invalido", None);
        return Err(ErrorProveedor::RespuestaInvalida);
    };
    let Some(validation_state) = leer_validation_state(doc) else {
        registrar_respuesta_invalida(empresa_id, "validation_state_invalido", None);
        return Err(ErrorProveedor::RespuestaInvalida);
    };
    let uuid = doc
        .get("uuid")
        .and_then(Value::as_str)
        .and_then(referencia_segura);
    let document_number = texto_campo(doc, "document_number");
    let document_key = texto_campo(doc, "document_key")
        .or_else(|| texto_campo(doc, "XmlDocumentKey"))
        .or_else(|| texto_campo(doc, "xml_document_key"));
    let type_document_id = doc.get("type_document_id").and_then(leer_u32);
    let qr = mapear_qr(doc.get("qr"));
    let estado_remoto = clasificar_estado_remoto(
        doc,
        is_valid,
        validation_state,
        uuid.as_deref(),
        document_number.as_deref(),
        document_key.as_deref(),
    );
    Ok(EstadoInternoDocumento {
        uuid,
        document_number,
        document_key,
        is_valid,
        validation_state,
        type_document_id,
        qr,
        estado_remoto,
    })
}

enum CodigoDian {
    Ausente,
    Presente(String),
    InvalidoOContradictorio,
}

const CLAVES_CODIGO_DIAN: &[&str] = &[
    "StatusCode",
    "status_code",
    "dian_status_code",
    "DianStatusCode",
];

fn clasificar_estado_remoto(
    doc: &Value,
    is_valid: bool,
    validation_state: EstadoValidacionProveedor,
    uuid: Option<&str>,
    document_number: Option<&str>,
    document_key: Option<&str>,
) -> EstadoRemoto {
    let codigo_dian = codigo_dian_documento(doc);
    if matches!(codigo_dian, CodigoDian::InvalidoOContradictorio) {
        return EstadoRemoto::EnProceso;
    }
    if matches!(&codigo_dian, CodigoDian::Presente(c) if c == "98") {
        return EstadoRemoto::EnProceso;
    }
    if matches!(
        validation_state,
        EstadoValidacionProveedor::Pending
            | EstadoValidacionProveedor::PendingRevalidation
            | EstadoValidacionProveedor::PendingResend
            | EstadoValidacionProveedor::CertificateExpired
            | EstadoValidacionProveedor::Unknown
    ) {
        return EstadoRemoto::EnProceso;
    }
    if is_valid
        && validation_state == EstadoValidacionProveedor::Valid
        && codigo_autorizable(&codigo_dian)
    {
        let tiene_cufe = document_key.is_some();
        return EstadoRemoto::Autorizada(DatosAutorizacion {
            numero: document_number.map(str::to_owned),
            cufe: document_key.map(str::to_owned),
            referencia_proveedor: uuid.map(str::to_owned),
            tiene_pdf: tiene_cufe,
            tiene_xml: tiene_cufe,
            impuestos_reportados_vacios: false,
        });
    }
    if !is_valid
        && matches!(
            validation_state,
            EstadoValidacionProveedor::NotFoundOrRejected | EstadoValidacionProveedor::NotValidated
        )
    {
        if let CodigoDian::Presente(ref codigo) = codigo_dian {
            if let Some(mensaje) = mensaje_rechazo_dian(codigo) {
                return EstadoRemoto::Rechazada {
                    mensaje: mensaje.to_owned(),
                    referencia_proveedor: uuid.map(str::to_owned),
                };
            }
        }
    }
    EstadoRemoto::EnProceso
}

fn codigo_autorizable(codigo_dian: &CodigoDian) -> bool {
    match codigo_dian {
        CodigoDian::Ausente => true,
        CodigoDian::Presente(codigo) => codigo == "00",
        CodigoDian::InvalidoOContradictorio => false,
    }
}

fn codigo_dian_documento(doc: &Value) -> CodigoDian {
    let mut encontrado: Option<String> = None;
    let contenedores = [doc.get("response"), Some(doc)];
    for contenedor in contenedores.into_iter().flatten() {
        for clave in CLAVES_CODIGO_DIAN {
            let Some(valor) = contenedor.get(*clave) else {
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
            if limpio.is_empty() {
                None
            } else {
                Some(limpio.to_owned())
            }
        }
        Value::Number(n) => n.as_u64().map(|v| v.to_string()),
        _ => None,
    }
}

fn mensaje_rechazo_dian(codigo: &str) -> Option<&'static str> {
    match codigo {
        "66" => Some("Rechazado por DIAN (código 66)"),
        "99" => Some("Rechazado por DIAN (código 99)"),
        _ => None,
    }
}

fn leer_is_valid(doc: &Value) -> Option<bool> {
    match doc.get("is_valid")? {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => match n.as_i64() {
            Some(1) => Some(true),
            Some(0) => Some(false),
            _ => None,
        },
        Value::String(s) => {
            let limpio = s.trim();
            if limpio == "1" || limpio.eq_ignore_ascii_case("true") {
                Some(true)
            } else if limpio == "0" || limpio.eq_ignore_ascii_case("false") {
                Some(false)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn leer_validation_state(doc: &Value) -> Option<EstadoValidacionProveedor> {
    let texto = doc.get("validation_state")?.as_str()?.trim();
    if texto.is_empty() {
        return None;
    }
    Some(EstadoValidacionProveedor::desde_texto(texto))
}

fn leer_u32(valor: &Value) -> Option<u32> {
    if let Some(n) = valor.as_u64() {
        return u32::try_from(n).ok();
    }
    valor.as_str().and_then(|s| s.trim().parse::<u32>().ok())
}

fn mapear_qr(valor: Option<&Value>) -> Option<QrDocumento> {
    let obj = valor?.as_object()?;
    let qr = QrDocumento {
        qr_dian: texto_opcional(obj.get("qrDian").or_else(|| obj.get("qr_dian"))),
        data: texto_opcional(obj.get("data")),
        path: texto_opcional(obj.get("path")),
        url: texto_opcional(obj.get("url")),
    };
    if qr.qr_dian.is_none() && qr.data.is_none() && qr.path.is_none() && qr.url.is_none() {
        None
    } else {
        Some(qr)
    }
}

fn texto_campo(doc: &Value, nombre: &str) -> Option<String> {
    texto_opcional(doc.get(nombre))
}

fn texto_opcional(valor: Option<&Value>) -> Option<String> {
    valor
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::super::super::NumeroConsultaEstado;
    use super::*;

    #[test]
    fn numero_consulta_prefijo_numerico_no_colisiona() {
        let consecutivo = ConsultaEstadoInterno {
            numero: NumeroConsultaEstado::consecutivo("12", "1234"),
            prefix: Some("12".to_owned()),
            resolution: None,
            order_number: None,
            type_document_id: None,
        };
        assert_eq!(
            query_desde_consulta(&consecutivo),
            "?number=121234&prefix=12"
        );

        let prefijado = ConsultaEstadoInterno {
            numero: NumeroConsultaEstado::prefijado("121234"),
            prefix: Some("12".to_owned()),
            resolution: None,
            order_number: None,
            type_document_id: None,
        };
        assert_eq!(query_desde_consulta(&prefijado), "?number=121234&prefix=12");
    }

    #[test]
    fn query_incluye_number_con_prefijo_y_filtros() {
        let consulta = ConsultaEstadoInterno {
            numero: NumeroConsultaEstado::consecutivo("PREF", "836"),
            prefix: Some("PREF".to_owned()),
            resolution: Some("18760000001".to_owned()),
            order_number: Some("ORD-9".to_owned()),
            type_document_id: Some(7),
        };
        let query = query_desde_consulta(&consulta);
        assert!(query.contains("number=PREF836"));
        assert!(query.contains("prefix=PREF"));
        assert!(query.contains("resolution=18760000001"));
        assert!(query.contains("order_number=ORD-9"));
        assert!(query.contains("type_document_id=7"));
    }

    #[test]
    fn envoltorio_y_campos_requeridos_validados() {
        assert!(matches!(
            mapear_respuesta(b"{}"),
            Err(ErrorProveedor::RespuestaInvalida)
        ));
        assert_eq!(mapear_respuesta(br#"{"document":null}"#).unwrap(), None);
        assert_eq!(
            mapear_respuesta(br#"{"success":true,"document":null}"#).unwrap(),
            None
        );
        assert!(matches!(
            mapear_respuesta(
                br#"{"success":false,"document":{"is_valid":true,"validation_state":"VALID"}}"#
            ),
            Err(ErrorProveedor::RespuestaInvalida)
        ));
        assert!(matches!(
            mapear_respuesta(br#"{"success":false,"document":null}"#),
            Err(ErrorProveedor::RespuestaInvalida)
        ));
        assert!(matches!(
            mapear_respuesta(br#"{"success":true,"document":{}}"#),
            Err(ErrorProveedor::RespuestaInvalida)
        ));
        assert!(matches!(
            mapear_respuesta(br#"{"success":true,"document":{"validation_state":"VALID"}}"#),
            Err(ErrorProveedor::RespuestaInvalida)
        ));
        assert!(matches!(
            mapear_respuesta(
                br#"{"success":true,"document":{"is_valid":"maybe","validation_state":"VALID"}}"#
            ),
            Err(ErrorProveedor::RespuestaInvalida)
        ));
        assert!(matches!(
            mapear_respuesta(
                br#"{"success":true,"document":{"is_valid":2,"validation_state":"VALID"}}"#
            ),
            Err(ErrorProveedor::RespuestaInvalida)
        ));
        assert!(matches!(
            mapear_respuesta(br#"{"success":true,"document":{"is_valid":true}}"#),
            Err(ErrorProveedor::RespuestaInvalida)
        ));
        assert!(matches!(
            mapear_respuesta(
                br#"{"success":true,"document":{"is_valid":true,"validation_state":123}}"#
            ),
            Err(ErrorProveedor::RespuestaInvalida)
        ));
        assert!(matches!(
            mapear_respuesta(
                br#"{"success":true,"document":{"is_valid":true,"validation_state":"  "}}"#
            ),
            Err(ErrorProveedor::RespuestaInvalida)
        ));
    }

    #[test]
    fn validation_state_desconocido_mantiene_compatibilidad_hacia_adelante() {
        let cuerpo = br#"{"success":true,"document":{"is_valid":false,"validation_state":"FUTURE_STATE_2027"}}"#;
        let estado = mapear_respuesta(cuerpo).unwrap().unwrap();
        assert_eq!(estado.validation_state, EstadoValidacionProveedor::Unknown);
        assert!(matches!(estado.estado_remoto, EstadoRemoto::EnProceso));
    }

    #[test]
    fn codigo_98_en_todas_sus_formas_prevalece_sobre_rechazo() {
        for status_json in [r#""98""#, r#"98"#, r#"" 98 ""#] {
            let cuerpo = format!(
                r#"{{"success":true,"document":{{"is_valid":false,"validation_state":"NOT_FOUND_OR_REJECTED","response":{{"StatusCode":{status_json},"ErrorMessage":"fallo"}}}}}}"#
            );
            let estado = mapear_respuesta(cuerpo.as_bytes()).unwrap().unwrap();
            assert!(
                matches!(estado.estado_remoto, EstadoRemoto::EnProceso),
                "esperaba EnProceso para status_code {status_json}"
            );
        }
    }

    #[test]
    fn estados_ambiguos_sin_evidencia_dian_no_rechazan() {
        let sin_codigo = br#"{"success":true,"document":{"is_valid":false,"validation_state":"NOT_FOUND_OR_REJECTED"}}"#;
        let estado = mapear_respuesta(sin_codigo).unwrap().unwrap();
        assert!(matches!(estado.estado_remoto, EstadoRemoto::EnProceso));

        let solo_mensaje = br#"{"success":true,"document":{"is_valid":false,"validation_state":"NOT_VALIDATED","message":"error temporal"}}"#;
        let estado2 = mapear_respuesta(solo_mensaje).unwrap().unwrap();
        assert!(matches!(estado2.estado_remoto, EstadoRemoto::EnProceso));

        let codigo_00 = br#"{"success":true,"document":{"is_valid":false,"validation_state":"NOT_FOUND_OR_REJECTED","response":{"StatusCode":"00"}}}"#;
        let estado3 = mapear_respuesta(codigo_00).unwrap().unwrap();
        assert!(matches!(estado3.estado_remoto, EstadoRemoto::EnProceso));

        for codigo_no_soportado in ["PENDING", "PROCESSING", "ERR01", "500"] {
            let cuerpo = serde_json::json!({
                "success": true,
                "document": {
                    "is_valid": false,
                    "validation_state": "NOT_FOUND_OR_REJECTED",
                    "response": {
                        "StatusCode": codigo_no_soportado
                    }
                }
            });
            let estado = mapear_respuesta(cuerpo.to_string().as_bytes())
                .unwrap()
                .unwrap();
            assert!(
                matches!(estado.estado_remoto, EstadoRemoto::EnProceso),
                "esperaba EnProceso para StatusCode {codigo_no_soportado}"
            );
        }
    }

    #[test]
    fn codigo_66_rechaza_con_mensaje_fijo() {
        let cuerpo = br#"{"success":true,"document":{"uuid":"ship-66","is_valid":false,"validation_state":"NOT_FOUND_OR_REJECTED","response":{"StatusCode":"66"}}}"#;
        let estado = mapear_respuesta(cuerpo).unwrap().unwrap();
        match estado.estado_remoto {
            EstadoRemoto::Rechazada {
                mensaje,
                referencia_proveedor,
            } => {
                assert_eq!(mensaje, "Rechazado por DIAN (código 66)");
                assert_eq!(referencia_proveedor.as_deref(), Some("ship-66"));
            }
            otro => panic!("esperaba rechazada: {otro:?}"),
        }
    }

    #[test]
    fn mensaje_rechazo_nunca_reenvia_texto_ni_credenciales_del_proveedor() {
        let secreto = "Authorization: Bearer super-secret-token-value-1234567890";
        let fragmento = r#"{"secret":"abc","request_headers":"Bearer xyz"}"#;
        let cuerpo = serde_json::json!({
            "success": true,
            "document": {
                "uuid": "ship-123",
                "document_key": "CUFE-PRIVADO-999",
                "is_valid": false,
                "validation_state": "NOT_FOUND_OR_REJECTED",
                "message": secreto,
                "response": {
                    "StatusCode": "99",
                    "ErrorMessage": secreto,
                    "message": fragmento
                }
            }
        });
        let estado = mapear_respuesta(cuerpo.to_string().as_bytes())
            .unwrap()
            .unwrap();
        let debug = format!("{estado:?}");
        assert!(!debug.contains("super-secret-token-value-1234567890"));
        assert!(!debug.contains("Authorization"));
        assert!(!debug.contains("request_headers"));
        assert!(!debug.contains("CUFE-PRIVADO-999"));
        match estado.estado_remoto {
            EstadoRemoto::Rechazada {
                mensaje,
                referencia_proveedor,
            } => {
                assert_eq!(mensaje, "Rechazado por DIAN (código 99)");
                assert_eq!(referencia_proveedor.as_deref(), Some("ship-123"));
            }
            otro => panic!("esperaba rechazada: {otro:?}"),
        }
    }

    #[test]
    fn status_code_con_secreto_no_es_aceptado_como_codigo_dian() {
        let cuerpo = serde_json::json!({
            "success": true,
            "document": {
                "is_valid": false,
                "validation_state": "NOT_FOUND_OR_REJECTED",
                "response": {
                    "StatusCode": "Authorization: Bearer super-secret-token-value-1234567890"
                }
            }
        });
        let estado = mapear_respuesta(cuerpo.to_string().as_bytes())
            .unwrap()
            .unwrap();
        assert!(matches!(estado.estado_remoto, EstadoRemoto::EnProceso));
        assert!(!format!("{estado:?}").contains("super-secret-token-value-1234567890"));
    }

    #[test]
    fn valid_solo_autoriza_sin_status_code_o_con_codigo_00() {
        let sin_status_code = serde_json::json!({
            "success": true,
            "document": {
                "uuid": "ship-ok-none",
                "document_number": "SETP990000101",
                "document_key": "cufe-ok-none",
                "is_valid": true,
                "validation_state": "VALID"
            }
        });
        let estado_sin_codigo = mapear_respuesta(sin_status_code.to_string().as_bytes())
            .unwrap()
            .unwrap();
        assert!(matches!(
            estado_sin_codigo.estado_remoto,
            EstadoRemoto::Autorizada(_)
        ));

        let con_codigo_00 = serde_json::json!({
            "success": true,
            "document": {
                "uuid": "ship-ok-00",
                "document_number": "SETP990000102",
                "document_key": "cufe-ok-00",
                "is_valid": true,
                "validation_state": "VALID",
                "response": {
                    "StatusCode": "00"
                }
            }
        });
        let estado_con_00 = mapear_respuesta(con_codigo_00.to_string().as_bytes())
            .unwrap()
            .unwrap();
        assert!(matches!(
            estado_con_00.estado_remoto,
            EstadoRemoto::Autorizada(_)
        ));

        for codigo_contradictorio in ["PENDING", "66", "99", "98"] {
            let cuerpo = serde_json::json!({
                "success": true,
                "document": {
                    "uuid": "ship-contradictorio",
                    "document_number": "SETP990000103",
                    "document_key": "cufe-contradictorio",
                    "is_valid": true,
                    "validation_state": "VALID",
                    "response": {
                        "StatusCode": codigo_contradictorio
                    }
                }
            });
            let estado = mapear_respuesta(cuerpo.to_string().as_bytes())
                .unwrap()
                .unwrap();
            assert!(
                matches!(estado.estado_remoto, EstadoRemoto::EnProceso),
                "esperaba EnProceso para VALID con StatusCode {codigo_contradictorio}"
            );
        }
    }

    #[test]
    fn uuid_malformado_con_credencial_se_descarta() {
        let cuerpo = serde_json::json!({
            "success": true,
            "document": {
                "uuid": "Authorization: Bearer super-secret-uuid-token-9876543210",
                "document_number": "SETP990000104",
                "document_key": "cufe-uuid-malformado",
                "is_valid": true,
                "validation_state": "VALID",
                "response": {
                    "StatusCode": "00"
                }
            }
        });
        let estado = mapear_respuesta(cuerpo.to_string().as_bytes())
            .unwrap()
            .unwrap();
        assert_eq!(estado.uuid, None);
        let debug = format!("{estado:?}");
        assert!(!debug.contains("super-secret-uuid-token-9876543210"));
        assert!(!debug.contains("Bearer"));
        assert!(!debug.contains("Authorization"));
        match estado.estado_remoto {
            EstadoRemoto::Autorizada(datos) => {
                assert_eq!(datos.referencia_proveedor, None);
            }
            otro => panic!("esperaba autorizada: {otro:?}"),
        }
    }

    #[test]
    fn valid_con_status_code_malformado_queda_en_proceso() {
        let casos = [
            serde_json::json!(false),
            serde_json::json!({}),
            serde_json::json!([]),
            serde_json::json!(-1),
            serde_json::json!(98.0),
            serde_json::json!("   "),
        ];
        for valor in casos {
            let cuerpo = serde_json::json!({
                "success": true,
                "document": {
                    "uuid": "ship-malformado",
                    "document_number": "SETP990000105",
                    "document_key": "cufe-malformado",
                    "is_valid": true,
                    "validation_state": "VALID",
                    "response": {
                        "StatusCode": valor
                    }
                }
            });
            let estado = mapear_respuesta(cuerpo.to_string().as_bytes())
                .unwrap()
                .unwrap();
            assert!(
                matches!(estado.estado_remoto, EstadoRemoto::EnProceso),
                "esperaba EnProceso para StatusCode {valor}"
            );
        }
    }

    #[test]
    fn valid_con_codigos_dian_contradictorios_queda_en_proceso() {
        let cuerpo = serde_json::json!({
            "success": true,
            "document": {
                "uuid": "ship-conflicto",
                "document_number": "SETP990000106",
                "document_key": "cufe-conflicto",
                "is_valid": true,
                "validation_state": "VALID",
                "status_code": "99",
                "response": {
                    "StatusCode": "00"
                }
            }
        });
        let estado = mapear_respuesta(cuerpo.to_string().as_bytes())
            .unwrap()
            .unwrap();
        assert!(matches!(estado.estado_remoto, EstadoRemoto::EnProceso));
    }

    #[test]
    fn valid_con_codigos_dian_coincidentes_autoriza() {
        let cuerpo = serde_json::json!({
            "success": true,
            "document": {
                "uuid": "ship-coincidente",
                "document_number": "SETP990000107",
                "document_key": "cufe-coincidente",
                "is_valid": true,
                "validation_state": "VALID",
                "status_code": "00",
                "response": {
                    "StatusCode": "00"
                }
            }
        });
        let estado = mapear_respuesta(cuerpo.to_string().as_bytes())
            .unwrap()
            .unwrap();
        assert!(matches!(estado.estado_remoto, EstadoRemoto::Autorizada(_)));
    }
}
