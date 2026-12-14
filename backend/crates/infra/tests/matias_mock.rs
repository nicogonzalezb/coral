mod matias;

use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use coral_infra::facturacion::{
    ErrorProveedor, EstadoRemoto, FiltroHistorial, MotivoNoEnvio, ProveedorFacturacion,
    ReferenciaDocumento, ResultadoEmision, TipoDocumento,
};
use matias::cuerpos::{
    emision_autorizada, identidades, monedas, solicitud_dos_por_ciento_cinco, RUTA_EMISION,
    RUTA_IDENTIDAD, RUTA_MONEDAS,
};
use matias::logs::captura_global;
use matias::servidor::{contador_secundario, MockMatias, Respuesta};
use matias::TOKEN_FALSO;
use serde_json::{json, Value};
use uuid::Uuid;

fn json_del_cuerpo(cuerpo: &str) -> Value {
    serde_json::from_str(cuerpo).expect("JSON del cuerpo")
}

fn assert_sin_token(texto: &str) {
    assert!(
        !texto.contains(TOKEN_FALSO),
        "filtró token en: {}",
        &texto[..texto.len().min(200)]
    );
    assert!(!texto.contains("Nombre Cliente Secreto"));
}

fn preparar_catalogos(mock: &MockMatias) {
    mock.responder("GET", RUTA_MONEDAS, Respuesta::ok(&monedas()));
    mock.responder("GET", RUTA_IDENTIDAD, Respuesta::ok(&identidades()));
}

fn ruta_documento(factura_id: Uuid) -> String {
    format!("/documents/{factura_id}")
}

async fn preparar_y_emitir(
    cliente: &impl ProveedorFacturacion,
    mock: &MockMatias,
    factura_id: Uuid,
    empresa_id: Uuid,
    respuesta_emision: Respuesta,
) -> ResultadoEmision {
    preparar_catalogos(mock);
    mock.responder("POST", RUTA_EMISION, respuesta_emision);
    let solicitud = solicitud_dos_por_ciento_cinco(factura_id, empresa_id);
    let preparada = cliente
        .preparar_emision(&solicitud)
        .await
        .expect("preparar");
    assert_sin_token(&format!("{preparada:?}"));
    cliente.emitir(&preparada).await
}

#[tokio::test]
async fn emision_autorizada_y_cuerpo_correcto() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let resultado = preparar_y_emitir(
        &cliente,
        &mock,
        factura_id,
        empresa_id,
        Respuesta::ok(&emision_autorizada("SETT900", "CUFE-ABC", "ref-ship")),
    )
    .await;
    match resultado {
        ResultadoEmision::Autorizada(d) => {
            assert_eq!(d.numero.as_deref(), Some("SETT900"));
            assert_eq!(d.cufe.as_deref(), Some("CUFE-ABC"));
            assert_eq!(d.referencia_proveedor.as_deref(), Some("ref-ship"));
        }
        _ => panic!("esperaba autorizada"),
    }
    assert_eq!(mock.llamadas("POST", RUTA_EMISION), 1);
    let posts = mock.peticiones_de("POST", RUTA_EMISION);
    assert_eq!(posts.len(), 1);
    let post = &posts[0];
    assert_eq!(
        post.autorizacion.as_deref(),
        Some("Bearer token-ficticio-matias-no-real")
    );
    let cuerpo = json_del_cuerpo(&post.cuerpo);
    assert_eq!(cuerpo["type_document_id"], 7);
    assert_eq!(cuerpo["uuid"], factura_id.to_string());
    assert!(cuerpo.get("document_number").is_none());
    assert!(cuerpo.get("client_uuid").is_none());
    assert_eq!(cuerpo["currency_id"], "4242");
    for linea in cuerpo["lines"].as_array().unwrap() {
        assert!(linea.get("type_item_identifications_id").is_some());
    }
    assert!(
        post.cuerpo.contains("\"tax_amount\":38.02"),
        "cuerpo: {}",
        post.cuerpo
    );
}

#[tokio::test]
async fn codigo_98_antes_de_is_valid_es_desconocida() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let r = preparar_y_emitir(
        &cliente,
        &mock,
        factura_id,
        empresa_id,
        Respuesta::ok(r#"{"response":{"StatusCode":"98","IsValid":"true"},"message":"en cola"}"#),
    )
    .await;
    assert!(matches!(r, ResultadoEmision::Desconocida { .. }));
    assert_eq!(mock.llamadas("POST", RUTA_EMISION), 1);
}

#[tokio::test]
async fn is_valid_false_rechaza_y_capa_mensaje() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let largo = "e".repeat(1000);
    let cuerpo =
        format!(r#"{{"response":{{"StatusCode":"99","IsValid":"false","message":"{largo}"}}}}"#);
    let r = preparar_y_emitir(
        &cliente,
        &mock,
        factura_id,
        empresa_id,
        Respuesta::ok(&cuerpo),
    )
    .await;
    match r {
        ResultadoEmision::Rechazada { mensaje, .. } => assert!(mensaje.chars().count() <= 300),
        _ => panic!("esperaba rechazada"),
    }
}

#[tokio::test]
async fn http_401_no_envia_el_documento() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let r = preparar_y_emitir(
        &cliente,
        &mock,
        factura_id,
        empresa_id,
        Respuesta::estado(401, r#"{"message":"no autorizado"}"#),
    )
    .await;
    assert_eq!(r, ResultadoEmision::NoEnviada(MotivoNoEnvio::Autenticacion));
}

#[tokio::test]
async fn http_422_es_error_de_validacion_con_campos() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let r = preparar_y_emitir(
        &cliente,
        &mock,
        factura_id,
        empresa_id,
        Respuesta::estado(
            422,
            r#"{"message":"inválido","errors":{"uuid":["duplicado"]}}"#,
        ),
    )
    .await;
    assert_eq!(
        r,
        ResultadoEmision::ErrorValidacion {
            errores: vec!["uuid: duplicado".to_owned()]
        }
    );
}

async fn assert_emision_desconocida_un_post(codigo: u16, cuerpo: &str) {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let r = preparar_y_emitir(
        &cliente,
        &mock,
        factura_id,
        empresa_id,
        Respuesta::estado(codigo, cuerpo),
    )
    .await;
    assert!(matches!(r, ResultadoEmision::Desconocida { .. }));
    assert_eq!(mock.llamadas("POST", RUTA_EMISION), 1);
}

async fn assert_emision_no_enviada_un_post(codigo: u16, motivo: MotivoNoEnvio) {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let r = preparar_y_emitir(
        &cliente,
        &mock,
        factura_id,
        empresa_id,
        Respuesta::estado(codigo, "{}"),
    )
    .await;
    assert_eq!(r, ResultadoEmision::NoEnviada(motivo));
    assert_eq!(mock.llamadas("POST", RUTA_EMISION), 1);
}

#[tokio::test]
async fn reenvio_usa_patch_sobre_el_envio_anterior() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    preparar_catalogos(&mock);
    let ruta = "/auto-increment/invoices/envio-1";
    mock.responder(
        "PATCH",
        ruta,
        Respuesta::ok(&emision_autorizada("N1", "C1", "envio-1")),
    );
    let mut solicitud = solicitud_dos_por_ciento_cinco(factura_id, empresa_id);
    solicitud.envio_anterior = Some("envio-1".to_owned());
    let preparada = cliente
        .preparar_emision(&solicitud)
        .await
        .expect("preparar");
    assert!(matches!(
        cliente.emitir(&preparada).await,
        ResultadoEmision::Autorizada(_)
    ));
    assert_eq!(mock.llamadas("PATCH", ruta), 1);
    assert_eq!(mock.llamadas("POST", RUTA_EMISION), 0);
}

#[tokio::test]
async fn reenvio_con_envio_inexistente_queda_desconocido() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    preparar_catalogos(&mock);
    mock.responder(
        "PATCH",
        "/auto-increment/invoices/envio-1",
        Respuesta::estado(404, "{}"),
    );
    let mut solicitud = solicitud_dos_por_ciento_cinco(Uuid::new_v4(), empresa_id);
    solicitud.envio_anterior = Some("envio-1".to_owned());
    let preparada = cliente
        .preparar_emision(&solicitud)
        .await
        .expect("preparar");
    assert!(matches!(
        cliente.emitir(&preparada).await,
        ResultadoEmision::Desconocida { .. }
    ));
}

#[tokio::test]
async fn emision_500_posiblemente_enviado_es_desconocida() {
    assert_emision_desconocida_un_post(500, r#"{"success":false,"code":"DOCUMENT_POSSIBLY_SENT"}"#)
        .await;
}

#[tokio::test]
async fn emision_503_es_desconocida() {
    assert_emision_desconocida_un_post(503, "{}").await;
}

#[tokio::test]
async fn emision_409_en_transmision_es_desconocida() {
    assert_emision_desconocida_un_post(409, r#"{"code":"DOCUMENT_IN_TRANSMISSION"}"#).await;
}

#[tokio::test]
async fn emision_429_no_envia_y_hace_un_solo_post() {
    assert_emision_no_enviada_un_post(429, MotivoNoEnvio::Limite).await;
}

#[tokio::test]
async fn emision_400_es_desconocida() {
    assert_emision_desconocida_un_post(400, r#"{"message":"uuid usado"}"#).await;
}

#[tokio::test]
async fn emision_timeout_un_intento() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente_con_timeout(empresa_id, Duration::from_millis(300));
    preparar_catalogos(&mock);
    mock.responder(
        "POST",
        RUTA_EMISION,
        Respuesta::ok(&emision_autorizada("N1", "C1", "R1")).con_retraso(Duration::from_secs(2)),
    );
    let solicitud = solicitud_dos_por_ciento_cinco(factura_id, empresa_id);
    let preparada = cliente
        .preparar_emision(&solicitud)
        .await
        .expect("preparar");
    let r = cliente.emitir(&preparada).await;
    assert!(matches!(r, ResultadoEmision::Desconocida { .. }));
    assert_eq!(mock.llamadas("POST", RUTA_EMISION), 1);
}

async fn assert_redireccion_no_sigue(codigo: u16) {
    let mock = MockMatias::iniciar().await;
    let (url_sec, hits) = contador_secundario().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    preparar_catalogos(&mock);
    mock.responder(
        "POST",
        RUTA_EMISION,
        Respuesta::estado(codigo, "").con_cabecera("location", &format!("{url_sec}{RUTA_EMISION}")),
    );
    let solicitud = solicitud_dos_por_ciento_cinco(factura_id, empresa_id);
    let preparada = cliente
        .preparar_emision(&solicitud)
        .await
        .expect("preparar");
    let r = cliente.emitir(&preparada).await;
    assert!(matches!(r, ResultadoEmision::Desconocida { .. }));
    assert_eq!(mock.llamadas("POST", RUTA_EMISION), 1);
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test]
async fn emision_302_no_sigue_redireccion() {
    assert_redireccion_no_sigue(302).await;
}

#[tokio::test]
async fn emision_307_no_sigue_redireccion() {
    assert_redireccion_no_sigue(307).await;
}

#[tokio::test]
async fn monedas_en_runtime_y_cache_sin_auth() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente_uuid = Uuid::new_v4().to_string();
    let cliente = mock.cliente_config(empresa_id, Some(cliente_uuid));
    mock.responder("GET", RUTA_MONEDAS, Respuesta::ok(&monedas()));
    mock.responder("GET", RUTA_IDENTIDAD, Respuesta::ok(&identidades()));
    let id1 = Uuid::new_v4();
    mock.responder(
        "POST",
        RUTA_EMISION,
        Respuesta::ok(&emision_autorizada("A", "B", "C")),
    );
    let s1 = solicitud_dos_por_ciento_cinco(id1, empresa_id);
    let p1 = cliente.preparar_emision(&s1).await.expect("prep1");
    assert!(String::from_utf8_lossy(p1.cuerpo_json_prueba()).contains("\"currency_id\":\"4242\""));
    let _ = cliente.emitir(&p1).await;
    mock.responder(
        "POST",
        RUTA_EMISION,
        Respuesta::ok(&emision_autorizada("D", "E", "F")),
    );
    let id2 = Uuid::new_v4();
    let s2 = solicitud_dos_por_ciento_cinco(id2, empresa_id);
    let p2 = cliente.preparar_emision(&s2).await.expect("prep2");
    let _ = cliente.emitir(&p2).await;
    assert_eq!(mock.llamadas("GET", RUTA_MONEDAS), 1);
    let mon = &mock.peticiones_de("GET", RUTA_MONEDAS)[0];
    assert!(mon.autorizacion.is_none());
    assert!(mon
        .consulta
        .as_ref()
        .is_none_or(|q| !q.contains("client_uuid")));
}

#[tokio::test]
async fn identidad_resuelve_codigo_dian_sin_auth() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    mock.responder("GET", RUTA_MONEDAS, Respuesta::ok(&monedas()));
    mock.responder("GET", RUTA_IDENTIDAD, Respuesta::ok(&identidades()));
    let factura_id = Uuid::new_v4();
    let solicitud = solicitud_dos_por_ciento_cinco(factura_id, empresa_id);
    let prep = cliente.preparar_emision(&solicitud).await.expect("prep");
    let texto = String::from_utf8_lossy(prep.cuerpo_json_prueba());
    assert!(texto.contains("\"identity_document_id\":\"77\""));
    let id_req = &mock.peticiones_de("GET", RUTA_IDENTIDAD)[0];
    assert!(id_req.autorizacion.is_none());
    assert!(id_req
        .consulta
        .as_ref()
        .is_none_or(|q| !q.contains("client_uuid")));
}

#[tokio::test]
async fn client_uuid_solo_en_query_de_emision() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let client_uuid = "11111111-2222-3333-4444-555555555555";
    let cliente = mock.cliente_config(empresa_id, Some(client_uuid.to_owned()));
    preparar_catalogos(&mock);
    mock.responder(
        "POST",
        RUTA_EMISION,
        Respuesta::ok(&emision_autorizada("N", "C", "R")),
    );
    let factura_id = Uuid::new_v4();
    let solicitud = solicitud_dos_por_ciento_cinco(factura_id, empresa_id);
    let prep = cliente.preparar_emision(&solicitud).await.expect("prep");
    assert!(!String::from_utf8_lossy(prep.cuerpo_json_prueba()).contains("client_uuid"));
    let _ = cliente.emitir(&prep).await;
    let post = &mock.peticiones_de("POST", RUTA_EMISION)[0];
    assert!(post
        .consulta
        .as_ref()
        .is_some_and(|q| q.contains(&format!("client_uuid={client_uuid}"))));
}

#[tokio::test]
async fn iva_vacio_en_tax_totals_advierte() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let mut json_aut =
        serde_json::from_str::<Value>(&emision_autorizada("N", "CUFE", "REF")).unwrap();
    json_aut["tax_totals"] = json!([]);
    let r = preparar_y_emitir(
        &cliente,
        &mock,
        factura_id,
        empresa_id,
        Respuesta::ok(&json_aut.to_string()),
    )
    .await;
    match r {
        ResultadoEmision::Autorizada(d) => assert!(d.impuestos_reportados_vacios),
        _ => panic!("autorizada"),
    }
    let texto = logs.texto();
    assert!(texto.contains(&factura_id.to_string()));
    assert!(texto.contains(&empresa_id.to_string()));
    assert!(texto.contains("impuesto_calculado"));
}

#[tokio::test]
async fn iva_vacio_en_json_data_advierte() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let cuerpo = r#"{"response":{"IsValid":"true","StatusCode":"00"},"uuid":"u","jsonData":{"taxTotals":[]}}"#;
    let r = preparar_y_emitir(
        &cliente,
        &mock,
        factura_id,
        empresa_id,
        Respuesta::ok(cuerpo),
    )
    .await;
    match r {
        ResultadoEmision::Autorizada(d) => assert!(d.impuestos_reportados_vacios),
        _ => panic!("autorizada"),
    }
}

#[tokio::test]
async fn sin_campo_impuestos_no_advierte() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let r = preparar_y_emitir(
        &cliente,
        &mock,
        factura_id,
        empresa_id,
        Respuesta::ok(&emision_autorizada("N", "CUFE", "REF")),
    )
    .await;
    match r {
        ResultadoEmision::Autorizada(d) => assert!(!d.impuestos_reportados_vacios),
        _ => panic!("autorizada"),
    }
}

#[tokio::test]
async fn reconciliar_404_no_encontrada() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    mock.responder(
        "GET",
        &ruta_documento(factura_id),
        Respuesta::estado(404, "{}"),
    );
    let referencia = ReferenciaDocumento {
        factura_id,
        cufe: None,
        referencia_proveedor: None,
        numero: None,
    };
    let estado = cliente
        .consultar_estado(&referencia)
        .await
        .expect("consulta");
    assert!(matches!(estado, EstadoRemoto::NoEncontrada));
    assert_eq!(mock.cuantas("POST"), 0);
}

#[tokio::test]
async fn reconciliar_data_record_null() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    mock.responder(
        "GET",
        &ruta_documento(factura_id),
        Respuesta::ok(r#"{"dataRecord":null}"#),
    );
    let referencia = ReferenciaDocumento {
        factura_id,
        cufe: None,
        referencia_proveedor: None,
        numero: None,
    };
    let estado = cliente
        .consultar_estado(&referencia)
        .await
        .expect("consulta");
    assert!(matches!(estado, EstadoRemoto::NoEncontrada));
}

#[tokio::test]
async fn reconciliar_shipping_history_autorizada() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let cuerpo = r#"{"shipping_history_uuid":"ship-ref-9","shipping_history":{"is_valid":1,"document_number":"F1","XmlDocumentKey":"X1"}}"#;
    mock.responder("GET", &ruta_documento(factura_id), Respuesta::ok(cuerpo));
    let referencia = ReferenciaDocumento {
        factura_id,
        cufe: None,
        referencia_proveedor: None,
        numero: None,
    };
    match cliente.consultar_estado(&referencia).await.expect("ok") {
        EstadoRemoto::Autorizada(d) => {
            assert_eq!(d.referencia_proveedor.as_deref(), Some("ship-ref-9"));
        }
        _ => panic!("autorizada"),
    }
}

#[tokio::test]
async fn reconciliar_98_en_proceso() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let cuerpo = r#"{"dataRecord":{"response":{"StatusCode":"98"},"is_valid":1}}"#;
    mock.responder("GET", &ruta_documento(factura_id), Respuesta::ok(cuerpo));
    let referencia = ReferenciaDocumento {
        factura_id,
        cufe: None,
        referencia_proveedor: None,
        numero: None,
    };
    assert!(matches!(
        cliente.consultar_estado(&referencia).await.expect("ok"),
        EstadoRemoto::EnProceso
    ));
}

#[tokio::test]
async fn reconciliar_sin_validez_en_proceso() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    mock.responder(
        "GET",
        &ruta_documento(factura_id),
        Respuesta::ok(r#"{"dataRecord":{"uuid":"pend"}}"#),
    );
    let referencia = ReferenciaDocumento {
        factura_id,
        cufe: None,
        referencia_proveedor: None,
        numero: None,
    };
    assert!(matches!(
        cliente.consultar_estado(&referencia).await.expect("ok"),
        EstadoRemoto::EnProceso
    ));
}

#[tokio::test]
async fn reconciliar_invalido_explicito_rechaza() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let cuerpo = r#"{"dataRecord":{"is_valid":0,"response":{"StatusCode":"99","ErrorMessage":"DIAN rechazo"}}}"#;
    mock.responder("GET", &ruta_documento(factura_id), Respuesta::ok(cuerpo));
    let referencia = ReferenciaDocumento {
        factura_id,
        cufe: None,
        referencia_proveedor: None,
        numero: None,
    };
    match cliente.consultar_estado(&referencia).await.expect("ok") {
        EstadoRemoto::Rechazada { mensaje, .. } => assert!(mensaje.contains("DIAN")),
        _ => panic!("rechazada"),
    }
}

#[tokio::test]
async fn descargar_pdf_y_xml() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "TRACK-77";
    let pdf_bytes = b"%PDF-1.4 prueba";
    let b64 = STANDARD.encode(pdf_bytes);
    let pdf_json = format!(r#"{{"pdf":{{"data":"{b64}"}}}}"#);
    mock.responder(
        "POST",
        &format!("/documents/pdf/{track}"),
        Respuesta::ok(&pdf_json),
    );
    let xml = "<Invoice/>";
    mock.responder(
        "GET",
        &format!("/documents/xml/{track}"),
        Respuesta::ok(xml),
    );
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };
    let pdf = cliente
        .descargar_documento(&referencia, TipoDocumento::Pdf)
        .await
        .expect("pdf")
        .expect("algún pdf");
    assert_eq!(pdf.content_type, "application/pdf");
    assert_eq!(pdf.bytes, pdf_bytes);
    let xml_doc = cliente
        .descargar_documento(&referencia, TipoDocumento::Xml)
        .await
        .expect("xml")
        .expect("algún xml");
    assert_eq!(xml_doc.content_type, "application/xml");
    assert_eq!(xml_doc.bytes, xml.as_bytes());
}

#[tokio::test]
async fn descargar_404_devuelve_none() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    mock.responder(
        "POST",
        &format!("/documents/pdf/{}", "NO-HAY"),
        Respuesta::estado(404, "{}"),
    );
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some("NO-HAY".to_owned()),
        referencia_proveedor: None,
        numero: None,
    };
    assert!(cliente
        .descargar_documento(&referencia, TipoDocumento::Pdf)
        .await
        .expect("ok")
        .is_none());
}

#[tokio::test]
async fn historial_mapea_consulta_y_totales() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let lista = json!({
        "dataRecords": {
            "data": [{"uuid":"h-1","total":"99.9"}],
            "total": 42
        }
    });
    mock.responder("GET", "/documents", Respuesta::ok(&lista.to_string()));
    let filtro = FiltroHistorial {
        page: 2,
        limit: 101,
        start_date: Some("2026-01-01".to_owned()),
        end_date: Some("2026-02-01".to_owned()),
        number: Some("900".to_owned()),
        prefix: Some("SETT".to_owned()),
        resolution: Some("1876".to_owned()),
    };
    let pagina = cliente.historial(&filtro).await.expect("historial");
    assert_eq!(pagina.page, 2);
    assert_eq!(pagina.limit, 50);
    assert_eq!(pagina.total, 42);
    assert_eq!(pagina.items[0].total.as_deref(), Some("99.90"));
    let lista2 = json!({
        "dataRecords": {
            "data": [{"status":"PENDING","total":42.5}],
            "total": 1
        }
    });
    mock.responder("GET", "/documents", Respuesta::ok(&lista2.to_string()));
    let pagina2 = cliente.historial(&filtro).await.expect("historial2");
    assert_eq!(pagina2.items[0].status.as_deref(), Some("PENDING"));
    assert_eq!(pagina2.items[0].total.as_deref(), Some("42.50"));
    let get = mock
        .peticiones()
        .into_iter()
        .find(|p| p.metodo == "GET" && p.ruta == "/documents")
        .expect("GET documents");
    let q = get.consulta.expect("query");
    assert!(q.contains("page=2"));
    assert!(q.contains("limit=50"));
    assert!(q.contains("start_date=2026-01-01"));
    assert!(q.contains("end_date=2026-02-01"));
    assert!(q.contains("number=900"));
    assert!(q.contains("prefix=SETT"));
    assert!(q.contains("resolution=1876"));
}

#[tokio::test]
async fn token_no_aparece_en_logs_ni_debug() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente_con_timeout(empresa_id, Duration::from_millis(300));
    preparar_catalogos(&mock);
    let solicitud = solicitud_dos_por_ciento_cinco(factura_id, empresa_id);
    let prep = cliente.preparar_emision(&solicitud).await.expect("prep");

    mock.responder(
        "POST",
        RUTA_EMISION,
        Respuesta::estado(401, r#"{"detalle":"x"}"#),
    );
    let r401 = cliente.emitir(&prep).await;
    assert_sin_token(&format!("{r401:?}"));

    mock.responder(
        "POST",
        RUTA_EMISION,
        Respuesta::estado(500, r#"{"secret":"no"}"#),
    );
    let r500 = cliente.emitir(&prep).await;
    assert_sin_token(&format!("{r500:?}"));

    mock.responder(
        "POST",
        RUTA_EMISION,
        Respuesta::ok(&emision_autorizada("N", "C", "R")).con_retraso(Duration::from_secs(2)),
    );
    let r_timeout = cliente.emitir(&prep).await;
    assert_sin_token(&format!("{r_timeout:?}"));

    mock.responder(
        "POST",
        RUTA_EMISION,
        Respuesta::ok(&emision_autorizada("AUT", "CUFE", "REF")),
    );
    let r_ok = cliente.emitir(&prep).await;
    assert_sin_token(&format!("{r_ok:?} {cliente:?} {prep:?}"));
    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.is_empty());
}

#[tokio::test]
async fn consulta_get_reintenta_tras_corte_de_conexion() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let ruta = ruta_documento(factura_id);
    mock.responder("GET", &ruta, Respuesta::ok("{}").con_corte());
    mock.responder(
        "GET",
        &ruta,
        Respuesta::ok(r#"{"dataRecord":{"is_valid":1,"response":{"StatusCode":"00"}}}"#),
    );
    let referencia = ReferenciaDocumento {
        factura_id,
        cufe: None,
        referencia_proveedor: None,
        numero: None,
    };
    match cliente.consultar_estado(&referencia).await.expect("ok") {
        EstadoRemoto::Autorizada(_) => {}
        _ => panic!("autorizada tras reintento"),
    }
    assert_eq!(mock.llamadas("GET", &ruta), 2);
}

#[tokio::test]
async fn consulta_get_lleva_bearer_y_accept() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    mock.responder(
        "GET",
        &ruta_documento(factura_id),
        Respuesta::ok(r#"{"dataRecord":{"is_valid":1,"response":{"StatusCode":"00"}}}"#),
    );
    let referencia = ReferenciaDocumento {
        factura_id,
        cufe: None,
        referencia_proveedor: None,
        numero: None,
    };
    let _ = cliente.consultar_estado(&referencia).await.expect("ok");
    let get = &mock.peticiones_de("GET", &ruta_documento(factura_id))[0];
    assert_eq!(
        get.autorizacion.as_deref(),
        Some("Bearer token-ficticio-matias-no-real")
    );
    assert_eq!(get.accept.as_deref(), Some("application/json"));
}

#[tokio::test]
async fn consulta_cuerpo_ilegible_respuesta_invalida() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    mock.responder("GET", &ruta_documento(factura_id), Respuesta::ok("no-json"));
    let referencia = ReferenciaDocumento {
        factura_id,
        cufe: None,
        referencia_proveedor: None,
        numero: None,
    };
    let err = cliente.consultar_estado(&referencia).await.unwrap_err();
    assert!(matches!(err, ErrorProveedor::RespuestaInvalida));
}

#[tokio::test]
async fn consulta_500_respuesta_invalida() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    mock.responder(
        "GET",
        &ruta_documento(factura_id),
        Respuesta::estado(500, "{}"),
    );
    let referencia = ReferenciaDocumento {
        factura_id,
        cufe: None,
        referencia_proveedor: None,
        numero: None,
    };
    let err = cliente.consultar_estado(&referencia).await.unwrap_err();
    assert!(matches!(err, ErrorProveedor::RespuestaInvalida));
}

#[tokio::test]
async fn consulta_429_devuelve_limite() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    mock.responder(
        "GET",
        &ruta_documento(factura_id),
        Respuesta::estado(429, r#"{"message":"rate"}"#),
    );
    let referencia = ReferenciaDocumento {
        factura_id,
        cufe: None,
        referencia_proveedor: None,
        numero: None,
    };
    let err = cliente.consultar_estado(&referencia).await.unwrap_err();
    assert!(matches!(err, ErrorProveedor::Limite));
}

#[tokio::test]
async fn emision_422_sin_errors_rechaza() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let r = preparar_y_emitir(
        &cliente,
        &mock,
        factura_id,
        empresa_id,
        Respuesta::estado(422, r#"{"message":"fallo"}"#),
    )
    .await;
    assert_eq!(
        r,
        ResultadoEmision::ErrorValidacion {
            errores: vec!["fallo".to_owned()]
        }
    );
}

#[tokio::test]
async fn emision_is_valid_true_status_no_00_no_autoriza() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let r = preparar_y_emitir(
        &cliente,
        &mock,
        factura_id,
        empresa_id,
        Respuesta::ok(r#"{"response":{"IsValid":"true","StatusCode":"99"},"uuid":"u"}"#),
    )
    .await;
    assert!(!matches!(r, ResultadoEmision::Autorizada(_)));
}

#[tokio::test]
async fn emision_200_no_json_es_desconocida() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let r = preparar_y_emitir(
        &cliente,
        &mock,
        factura_id,
        empresa_id,
        Respuesta::ok("no-json"),
    )
    .await;
    assert!(matches!(r, ResultadoEmision::Desconocida { .. }));
    assert_eq!(mock.llamadas("POST", RUTA_EMISION), 1);
}

#[tokio::test]
async fn emision_402_403_y_404_no_envian() {
    for (codigo, motivo) in [
        (402u16, MotivoNoEnvio::SinCupo),
        (403, MotivoNoEnvio::Prohibido),
        (404, MotivoNoEnvio::SinResolucion),
    ] {
        assert_emision_no_enviada_un_post(codigo, motivo).await;
    }
}

#[tokio::test]
async fn emision_504_desconocida() {
    assert_emision_desconocida_un_post(504, "{}").await;
}

#[tokio::test]
async fn emision_301_no_sigue_redireccion() {
    assert_redireccion_no_sigue(301).await;
}

#[tokio::test]
async fn descargar_xml_base64() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "CUFE-B64";
    let xml = "<Invoice id='1'/>";
    let b64 = STANDARD.encode(xml.as_bytes());
    let cuerpo = format!(r#"{{"XmlBase64Bytes":"{b64}"}}"#);
    mock.responder(
        "GET",
        &format!("/documents/xml/{track}"),
        Respuesta::ok(&cuerpo),
    );
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };
    let doc = cliente
        .descargar_documento(&referencia, TipoDocumento::Xml)
        .await
        .expect("xml")
        .expect("cuerpo");
    assert_eq!(doc.bytes, xml.as_bytes());
}

#[tokio::test]
async fn descargar_pdf_json_sin_firma_falla() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "BAD-PDF";
    mock.responder(
        "POST",
        &format!("/documents/pdf/{track}"),
        Respuesta::ok(r#"{"message":"sin pdf"}"#),
    );
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };
    let err = cliente
        .descargar_documento(&referencia, TipoDocumento::Pdf)
        .await
        .unwrap_err();
    assert!(matches!(err, ErrorProveedor::RespuestaInvalida));
}

const RUTA_EMPRESA: &str = "/company";

fn cuerpo_titular(dni: &str) -> String {
    json!({ "success": true, "dataRecords": { "data": { "dni": dni, "dv": 8 } } }).to_string()
}

#[tokio::test]
async fn titular_se_lee_de_company_con_el_token_y_el_client_uuid() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let client_uuid = "11111111-2222-3333-4444-555555555555";
    let cliente = mock.cliente_config(Uuid::new_v4(), Some(client_uuid.to_owned()));
    mock.responder(
        "GET",
        RUTA_EMPRESA,
        Respuesta::ok(&cuerpo_titular("900.123.456-8")),
    );

    assert_eq!(cliente.nit_titular().await.expect("nit"), "900123456");

    let peticion = &mock.peticiones_de("GET", RUTA_EMPRESA)[0];
    assert_eq!(
        peticion.autorizacion.as_deref(),
        Some(format!("Bearer {TOKEN_FALSO}").as_str())
    );
    assert_eq!(
        peticion.consulta.as_deref(),
        Some(format!("client_uuid={client_uuid}").as_str())
    );
    assert!(logs.texto().contains("consultar_titular"));
    assert_sin_token(&logs.texto());
}

#[tokio::test]
async fn titular_distingue_token_rechazado_de_proveedor_sin_respuesta_util() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let eco = json!({ "message": format!("Bearer {TOKEN_FALSO}") }).to_string();
    for (estado, esperado) in [
        (401, "TokenInvalido"),
        (403, "TokenInvalido"),
        (404, "NoDisponible"),
        (429, "Limite"),
        (500, "NoDisponible"),
        (200, "RespuestaInvalida"),
    ] {
        mock.responder("GET", RUTA_EMPRESA, Respuesta::estado(estado, &eco));
        let error = cliente.nit_titular().await.expect_err("error");
        assert_eq!(format!("{error:?}"), esperado, "{estado}");
        assert_sin_token(&format!("{error} {error:?}"));
    }
    assert_sin_token(&captura_global().texto());
}

#[tokio::test]
async fn titular_no_sigue_redirecciones_ni_espera_sin_limite() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let (otro, visitas) = contador_secundario().await;
    mock.responder(
        "GET",
        RUTA_EMPRESA,
        Respuesta::estado(302, "").con_cabecera("Location", &otro),
    );
    let error = cliente.nit_titular().await.expect_err("redireccion");
    assert!(matches!(error, ErrorProveedor::NoDisponible));
    assert_eq!(visitas.load(std::sync::atomic::Ordering::SeqCst), 0);

    for _ in 0..2 {
        mock.responder(
            "GET",
            RUTA_EMPRESA,
            Respuesta::ok(&cuerpo_titular("900123456")).con_retraso(Duration::from_secs(2)),
        );
    }
    let error = cliente.nit_titular().await.expect_err("sin respuesta");
    assert!(matches!(error, ErrorProveedor::NoDisponible));
}
