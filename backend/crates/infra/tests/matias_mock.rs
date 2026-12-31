mod matias;

use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use coral_infra::facturacion::matias::CacheCatalogosMatias;
use coral_infra::facturacion::{
    ConsultaEstadoInterno, ConsultaUltimoDocumento, ConsultasProveedor, DescargaDocumentos,
    EmisorDocumentos, ErrorProveedor, EstadoRemoto, EstadoValidacionProveedor, FiltroHistorial,
    MotivoCorreccion, MotivoNoEnvio, NumeroConsultaEstado, OpcionesDescarga, ProveedorFacturacion,
    ReferenciaDocumento, RegimenContable, ResultadoEmision, ResultadoReenvioCorreo, TipoDocumento,
};
use matias::cuerpos::{
    emision_autorizada, identidades, monedas, solicitud_dos_por_ciento_cinco,
    solicitud_nota_credito_ejemplo, solicitud_nota_debito_ejemplo, RUTA_EMISION, RUTA_EMISION_NC,
    RUTA_EMISION_ND, RUTA_IDENTIDAD, RUTA_MONEDAS,
};
use matias::logs::captura_global;
use matias::servidor::{contador_secundario, MockMatias, Respuesta};
use matias::TOKEN_FALSO;
use rust_decimal::Decimal;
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
        .descargar_documento(&referencia, TipoDocumento::Pdf, OpcionesDescarga::default())
        .await
        .expect("pdf")
        .expect("algún pdf");
    assert_eq!(pdf.content_type, "application/pdf");
    assert_eq!(pdf.bytes, pdf_bytes);
    let xml_doc = cliente
        .descargar_documento(&referencia, TipoDocumento::Xml, OpcionesDescarga::default())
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
        .descargar_documento(&referencia, TipoDocumento::Pdf, OpcionesDescarga::default())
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
    assert!(matches!(
        err,
        ErrorProveedor::Limite {
            retry_after_secs: None
        }
    ));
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
        .descargar_documento(&referencia, TipoDocumento::Xml, OpcionesDescarga::default())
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
        .descargar_documento(&referencia, TipoDocumento::Pdf, OpcionesDescarga::default())
        .await
        .unwrap_err();
    assert!(matches!(err, ErrorProveedor::RespuestaInvalida));
}

#[tokio::test]
async fn descargar_pdf_sin_regenerate_no_envia_query_y_valida_firma() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "TRACK-NO-REGEN";
    let ruta = format!("/documents/pdf/{track}");
    let pdf_bytes = b"%PDF-1.7 directo";
    mock.responder(
        "POST",
        &ruta,
        Respuesta::ok("%PDF-1.7 directo").con_cabecera("content-type", "application/pdf"),
    );
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };

    let pdf = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Pdf,
            OpcionesDescarga { regenerate: false },
        )
        .await
        .expect("pdf")
        .expect("algún pdf");

    assert_eq!(pdf.content_type, "application/pdf");
    assert_eq!(pdf.bytes, pdf_bytes);
    let peticiones = mock.peticiones_de("POST", &ruta);
    assert_eq!(peticiones.len(), 1);
    assert!(peticiones[0].consulta.is_none());
}

#[tokio::test]
async fn descargar_pdf_regenerate_binario_envia_query_y_devuelve_pdf() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "TRACK-REGEN-BIN";
    let ruta = format!("/documents/pdf/{track}");
    let pdf_bytes = b"%PDF-1.7 regenerado";
    mock.responder(
        "POST",
        &ruta,
        Respuesta::ok("%PDF-1.7 regenerado").con_cabecera("content-type", "application/pdf"),
    );
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };

    let pdf = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Pdf,
            OpcionesDescarga { regenerate: true },
        )
        .await
        .expect("pdf")
        .expect("algún pdf");

    assert_eq!(pdf.content_type, "application/pdf");
    assert_eq!(pdf.bytes, pdf_bytes);
    let peticiones = mock.peticiones_de("POST", &ruta);
    assert_eq!(peticiones.len(), 1);
    assert_eq!(peticiones[0].consulta.as_deref(), Some("regenerate=1"));
    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(texto_logs.contains("operacion=\"descargar_pdf\""));
    assert!(texto_logs.contains("regenerate=true"));
}

#[tokio::test]
async fn descargar_pdf_regenerate_json_base64_envia_query_y_decodifica() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "TRACK-REGEN-B64";
    let ruta = format!("/documents/pdf/{track}");
    let pdf_bytes = b"%PDF-1.5 regenerado json";
    let b64 = STANDARD.encode(pdf_bytes);
    let cuerpo = format!(r#"{{"pdf":{{"data":"{b64}"}}}}"#);
    mock.responder("POST", &ruta, Respuesta::ok(&cuerpo));
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };

    let pdf = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Pdf,
            OpcionesDescarga { regenerate: true },
        )
        .await
        .expect("pdf")
        .expect("algún pdf");

    assert_eq!(pdf.content_type, "application/pdf");
    assert_eq!(pdf.bytes, pdf_bytes);
    let peticiones = mock.peticiones_de("POST", &ruta);
    assert_eq!(peticiones.len(), 1);
    assert_eq!(peticiones[0].consulta.as_deref(), Some("regenerate=1"));
}

#[tokio::test]
async fn descargar_pdf_regenerate_rechaza_respuestas_sin_firma_pdf() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "TRACK-REGEN-INVALIDO";
    let ruta = format!("/documents/pdf/{track}");
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };

    mock.responder(
        "POST",
        &ruta,
        Respuesta::ok("no-es-un-pdf").con_cabecera("content-type", "application/octet-stream"),
    );
    let err_binario = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Pdf,
            OpcionesDescarga { regenerate: true },
        )
        .await
        .unwrap_err();
    assert!(matches!(err_binario, ErrorProveedor::RespuestaInvalida));

    let b64_invalido = STANDARD.encode(b"contenido-sin-firma");
    let json_invalido = format!(r#"{{"pdf":{{"data":"{b64_invalido}"}}}}"#);
    mock.responder("POST", &ruta, Respuesta::ok(&json_invalido));
    let err_json = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Pdf,
            OpcionesDescarga { regenerate: true },
        )
        .await
        .unwrap_err();
    assert!(matches!(err_json, ErrorProveedor::RespuestaInvalida));
}

#[tokio::test]
async fn descargar_xml_ignora_regenerate_y_no_envia_query() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "TRACK-XML-NO-REGEN";
    let ruta = format!("/documents/xml/{track}");
    let xml = "<Invoice id='xml-ok'/>";
    mock.responder("GET", &ruta, Respuesta::ok(xml));
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };

    let doc = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Xml,
            OpcionesDescarga { regenerate: true },
        )
        .await
        .expect("xml")
        .expect("algún xml");

    assert_eq!(doc.content_type, "application/xml");
    assert_eq!(doc.bytes, xml.as_bytes());
    let peticiones = mock.peticiones_de("GET", &ruta);
    assert_eq!(peticiones.len(), 1);
    assert!(peticiones[0].consulta.is_none());
}

#[tokio::test]
async fn descargar_pdf_sin_cufe_o_vacio_falla_sin_hacer_http() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);

    for cufe in [None, Some("   ".to_owned())] {
        let referencia = ReferenciaDocumento {
            factura_id: Uuid::new_v4(),
            cufe,
            referencia_proveedor: None,
            numero: None,
        };
        let err = cliente
            .descargar_documento(
                &referencia,
                TipoDocumento::Pdf,
                OpcionesDescarga { regenerate: true },
            )
            .await
            .unwrap_err();
        assert!(matches!(err, ErrorProveedor::ConfiguracionIncompleta(_)));
    }

    assert_eq!(mock.cuantas("POST"), 0);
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
        (429, "Limite { retry_after_secs: None }"),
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

#[tokio::test]
async fn estado_interno_validado_envia_number_con_prefijo_y_mapea_qr_sin_filtrar_crudo() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let client_uuid = "11111111-2222-3333-4444-555555555555";
    let cliente = mock.cliente_config(empresa_id, Some(client_uuid.to_owned()));
    let qr_base64 = "QR_CRUDO_SECRETO_NO_LOGUEAR_BASE64";
    let respuesta = json!({
        "success": true,
        "document": {
            "uuid": "ship-uuid-900",
            "document_number": "SETT900",
            "document_key": "CUFE-900-VALIDO",
            "is_valid": true,
            "validation_state": "VALID",
            "type_document_id": 7,
            "qr": {
                "qrDian": "https://catalogo-vpfe.dian.gov.co/document/searchqr?documentkey=CUFE-900-VALIDO",
                "data": qr_base64,
                "path": null,
                "url": null
            }
        }
    });
    mock.responder("GET", "/status", Respuesta::ok(&respuesta.to_string()));
    let consulta = ConsultaEstadoInterno {
        numero: NumeroConsultaEstado::consecutivo("SETT", "900"),
        prefix: Some("SETT".to_owned()),
        resolution: Some("18760000001".to_owned()),
        order_number: Some("ORD-900".to_owned()),
        type_document_id: Some(7),
    };

    let estado = cliente
        .consultar_estado_interno(&consulta)
        .await
        .expect("consulta estado")
        .expect("documento encontrado");

    assert_eq!(estado.uuid.as_deref(), Some("ship-uuid-900"));
    assert_eq!(estado.document_number.as_deref(), Some("SETT900"));
    assert_eq!(estado.document_key.as_deref(), Some("CUFE-900-VALIDO"));
    assert!(estado.is_valid);
    assert_eq!(estado.validation_state, EstadoValidacionProveedor::Valid);
    assert_eq!(estado.type_document_id, Some(7));
    let qr = estado.qr.as_ref().expect("qr");
    assert_eq!(
        qr.qr_dian.as_deref(),
        Some("https://catalogo-vpfe.dian.gov.co/document/searchqr?documentkey=CUFE-900-VALIDO")
    );
    assert_eq!(qr.data.as_deref(), Some(qr_base64));
    assert!(qr.path.is_none());
    assert!(qr.url.is_none());
    match &estado.estado_remoto {
        EstadoRemoto::Autorizada(datos) => {
            assert_eq!(datos.numero.as_deref(), Some("SETT900"));
            assert_eq!(datos.cufe.as_deref(), Some("CUFE-900-VALIDO"));
            assert_eq!(datos.referencia_proveedor.as_deref(), Some("ship-uuid-900"));
            assert!(datos.tiene_pdf);
            assert!(datos.tiene_xml);
        }
        otro => panic!("esperaba autorizada: {otro:?}"),
    }

    let peticion = &mock.peticiones_de("GET", "/status")[0];
    assert_eq!(
        peticion.autorizacion.as_deref(),
        Some(format!("Bearer {TOKEN_FALSO}").as_str())
    );
    assert_eq!(peticion.accept.as_deref(), Some("application/json"));
    let q = peticion.consulta.as_deref().expect("query");
    assert!(q.contains("number=SETT900"), "query: {q}");
    assert!(q.contains("prefix=SETT"), "query: {q}");
    assert!(q.contains("resolution=18760000001"), "query: {q}");
    assert!(q.contains("order_number=ORD-900"), "query: {q}");
    assert!(q.contains("type_document_id=7"), "query: {q}");
    assert!(
        q.contains(&format!("client_uuid={client_uuid}")),
        "query: {q}"
    );

    let debug = format!("{estado:?}");
    assert!(!debug.contains(qr_base64));
    assert!(!debug.contains("CUFE-900-VALIDO"));
    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains(qr_base64));
    assert!(!texto_logs.contains("CUFE-900-VALIDO"));
    assert!(texto_logs.contains("consultar_estado_interno"));
}

#[tokio::test]
async fn estado_interno_en_proceso_98_sin_depender_de_pending_revalidation() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let consulta = ConsultaEstadoInterno {
        numero: NumeroConsultaEstado::prefijado("SETT901"),
        prefix: Some("SETT".to_owned()),
        resolution: Some("18760000001".to_owned()),
        order_number: None,
        type_document_id: Some(7),
    };

    for (status_json, estado_validacion) in [
        (json!("98"), "NOT_FOUND_OR_REJECTED"),
        (json!(98), "NOT_VALIDATED"),
        (json!("98 "), "NOT_FOUND_OR_REJECTED"),
    ] {
        let respuesta = json!({
            "success": true,
            "document": {
                "uuid": "ship-uuid-98",
                "document_number": "SETT901",
                "document_key": "CUFE-901",
                "is_valid": false,
                "validation_state": estado_validacion,
                "type_document_id": 7,
                "response": {
                    "StatusCode": status_json,
                    "IsValid": "false",
                    "ErrorMessage": "Documento en proceso"
                }
            }
        });
        mock.responder("GET", "/status", Respuesta::ok(&respuesta.to_string()));
        let estado = cliente
            .consultar_estado_interno(&consulta)
            .await
            .expect("consulta")
            .expect("encontrado");

        assert!(!estado.is_valid);
        assert!(matches!(estado.estado_remoto, EstadoRemoto::EnProceso));
    }

    let q = mock.peticiones_de("GET", "/status")[0]
        .consulta
        .as_deref()
        .expect("query")
        .to_owned();
    assert!(q.contains("number=SETT901"), "sin duplicar prefijo: {q}");
    assert!(!q.contains("SETTSETT901"));
}

#[tokio::test]
async fn estado_interno_rechazado_con_mensaje_fijo_sin_filtrar_credenciales() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let credencial = "Authorization: Bearer super-secret-token-value-1234567890";
    let eco_json = r#"{"echo":"Bearer secret-xyz","provider_raw":true}"#;
    let respuesta = json!({
        "success": true,
        "document": {
            "uuid": "ship-uuid-rej",
            "document_number": "SETT902",
            "document_key": "CUFE-902-SECRETO",
            "is_valid": false,
            "validation_state": "NOT_FOUND_OR_REJECTED",
            "type_document_id": 7,
            "message": credencial,
            "response": {
                "StatusCode": "99",
                "ErrorMessage": credencial,
                "message": eco_json
            }
        }
    });
    mock.responder("GET", "/status", Respuesta::ok(&respuesta.to_string()));
    let consulta = ConsultaEstadoInterno {
        numero: NumeroConsultaEstado::consecutivo("SETT", "902"),
        prefix: Some("SETT".to_owned()),
        resolution: Some("18760000001".to_owned()),
        order_number: None,
        type_document_id: Some(7),
    };

    let estado = cliente
        .consultar_estado_interno(&consulta)
        .await
        .expect("consulta")
        .expect("encontrado");

    assert!(!estado.is_valid);
    assert_eq!(
        estado.validation_state,
        EstadoValidacionProveedor::NotFoundOrRejected
    );
    let debug = format!("{estado:?}");
    assert!(!debug.contains("super-secret-token-value-1234567890"));
    assert!(!debug.contains("Authorization"));
    assert!(!debug.contains("provider_raw"));
    assert!(!debug.contains("CUFE-902-SECRETO"));
    match &estado.estado_remoto {
        EstadoRemoto::Rechazada {
            mensaje,
            referencia_proveedor,
        } => {
            assert_eq!(mensaje, "Rechazado por DIAN (código 99)");
            assert!(!mensaje.contains("super-secret-token-value-1234567890"));
            assert!(!mensaje.contains("provider_raw"));
            assert_eq!(referencia_proveedor.as_deref(), Some("ship-uuid-rej"));
        }
        otro => panic!("esperaba rechazada: {otro:?}"),
    }
    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains("super-secret-token-value-1234567890"));
    assert!(!texto_logs.contains("provider_raw"));
    assert!(!texto_logs.contains("CUFE-902-SECRETO"));
}

#[tokio::test]
async fn estado_interno_ambiguo_no_marca_rechazada() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let consulta = ConsultaEstadoInterno {
        numero: NumeroConsultaEstado::consecutivo("SETT", "903"),
        prefix: Some("SETT".to_owned()),
        resolution: Some("18760000001".to_owned()),
        order_number: None,
        type_document_id: Some(7),
    };

    for cuerpo in [
        json!({
            "success": true,
            "document": {
                "uuid": "ship-amb-1",
                "document_number": "SETT903",
                "is_valid": false,
                "validation_state": "NOT_FOUND_OR_REJECTED"
            }
        }),
        json!({
            "success": true,
            "document": {
                "uuid": "ship-amb-2",
                "document_number": "SETT903",
                "is_valid": false,
                "validation_state": "NOT_VALIDATED",
                "message": "pendiente sin codigo DIAN"
            }
        }),
    ] {
        mock.responder("GET", "/status", Respuesta::ok(&cuerpo.to_string()));
        let estado = cliente
            .consultar_estado_interno(&consulta)
            .await
            .expect("consulta")
            .expect("encontrado");
        assert!(matches!(estado.estado_remoto, EstadoRemoto::EnProceso));
    }
}

#[tokio::test]
async fn estado_interno_no_encontrado_404_y_document_null() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let consulta = ConsultaEstadoInterno {
        numero: NumeroConsultaEstado::consecutivo("SETT", "999"),
        prefix: Some("SETT".to_owned()),
        resolution: Some("18760000001".to_owned()),
        order_number: None,
        type_document_id: Some(7),
    };

    mock.responder("GET", "/status", Respuesta::estado(404, "{}"));
    assert_eq!(
        cliente
            .consultar_estado_interno(&consulta)
            .await
            .expect("404 ok"),
        None
    );

    mock.responder(
        "GET",
        "/status",
        Respuesta::ok(r#"{"success":true,"document":null}"#),
    );
    assert_eq!(
        cliente
            .consultar_estado_interno(&consulta)
            .await
            .expect("null ok"),
        None
    );
}

#[tokio::test]
async fn estado_interno_errores_http_y_formas_invalidas_sin_filtrar_cuerpo() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let consulta = ConsultaEstadoInterno {
        numero: NumeroConsultaEstado::consecutivo("SETT", "904"),
        prefix: Some("SETT".to_owned()),
        resolution: Some("18760000001".to_owned()),
        order_number: None,
        type_document_id: Some(7),
    };
    let marca_secreta = "SECRETO_CUERPO_INVALIDO_NO_LOGUEAR_98765";

    for codigo in [401u16, 403] {
        mock.responder(
            "GET",
            "/status",
            Respuesta::estado(codigo, &format!(r#"{{"error":"{marca_secreta}"}}"#)),
        );
        let err = cliente
            .consultar_estado_interno(&consulta)
            .await
            .expect_err("token invalido");
        assert!(matches!(err, ErrorProveedor::TokenInvalido));
    }

    for codigo in [500u16, 502, 503] {
        mock.responder(
            "GET",
            "/status",
            Respuesta::estado(codigo, &format!(r#"{{"error":"{marca_secreta}"}}"#)),
        );
        let err = cliente
            .consultar_estado_interno(&consulta)
            .await
            .expect_err("5xx invalido");
        assert!(matches!(err, ErrorProveedor::RespuestaInvalida));
    }

    let cuerpos_invalidos = [
        format!("no-es-json-{marca_secreta}"),
        format!(
            r#"{{"success":false,"message":"{marca_secreta}","document":{{"is_valid":true,"validation_state":"VALID"}}}}"#
        ),
        format!(r#"{{"success":true,"extra":"{marca_secreta}","document":{{}}}}"#),
        format!(
            r#"{{"success":true,"document":{{"validation_state":"VALID","message":"{marca_secreta}"}}}}"#
        ),
        format!(
            r#"{{"success":true,"document":{{"is_valid":"invalido","validation_state":"VALID","message":"{marca_secreta}"}}}}"#
        ),
    ];
    for cuerpo in cuerpos_invalidos {
        mock.responder("GET", "/status", Respuesta::ok(&cuerpo));
        let err = cliente
            .consultar_estado_interno(&consulta)
            .await
            .expect_err("forma invalida");
        assert!(matches!(err, ErrorProveedor::RespuestaInvalida));
    }

    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains(marca_secreta));
    assert!(texto_logs.contains("respuesta invalida en estado interno del proveedor"));
}

#[tokio::test]
async fn estado_interno_prefijo_numerico_y_status_pending_no_rechaza() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let respuesta = json!({
        "success": true,
        "document": {
            "uuid": "ship-pending",
            "document_number": "121234",
            "is_valid": false,
            "validation_state": "NOT_FOUND_OR_REJECTED",
            "type_document_id": 7,
            "response": {
                "StatusCode": "PENDING"
            }
        }
    });
    mock.responder("GET", "/status", Respuesta::ok(&respuesta.to_string()));
    let consulta_consecutivo = ConsultaEstadoInterno {
        numero: NumeroConsultaEstado::consecutivo("12", "1234"),
        prefix: Some("12".to_owned()),
        resolution: None,
        order_number: None,
        type_document_id: Some(7),
    };
    let estado = cliente
        .consultar_estado_interno(&consulta_consecutivo)
        .await
        .expect("consulta")
        .expect("encontrado");
    assert!(matches!(estado.estado_remoto, EstadoRemoto::EnProceso));

    let consulta_prefijada = ConsultaEstadoInterno {
        numero: NumeroConsultaEstado::prefijado("121234"),
        prefix: Some("12".to_owned()),
        resolution: None,
        order_number: None,
        type_document_id: Some(7),
    };
    mock.responder("GET", "/status", Respuesta::ok(&respuesta.to_string()));
    let estado_prefijado = cliente
        .consultar_estado_interno(&consulta_prefijada)
        .await
        .expect("consulta prefijada")
        .expect("encontrado");
    assert!(matches!(
        estado_prefijado.estado_remoto,
        EstadoRemoto::EnProceso
    ));

    let peticiones = mock.peticiones_de("GET", "/status");
    assert_eq!(peticiones.len(), 2);
    let q0 = peticiones[0].consulta.as_deref().expect("query 0");
    assert!(q0.contains("number=121234"), "query: {q0}");
    assert!(q0.contains("prefix=12"), "query: {q0}");
    let q1 = peticiones[1].consulta.as_deref().expect("query 1");
    assert!(q1.contains("number=121234"), "query: {q1}");
    assert!(q1.contains("prefix=12"), "query: {q1}");
}

#[tokio::test]
async fn estado_dian_200_valido_con_y_sin_is_valid_en_raiz() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let track = "CUFE-PROD-001";
    let ruta = format!("/status/document/{track}");

    let con_raiz = json!({
        "success": true,
        "is_valid": 1,
        "response": {
            "IsValid": "true",
            "StatusCode": "00",
            "StatusDescription": "Procesado Correctamente.",
            "XmlDocumentKey": track
        }
    });
    mock.responder("POST", &ruta, Respuesta::ok(&con_raiz.to_string()));
    let estado = cliente
        .consultar_estado_dian(track)
        .await
        .expect("consulta con raiz")
        .expect("encontrado");
    assert!(estado.is_valid);
    assert!(!estado.regla_90);
    assert!(!estado.en_transmision);
    assert_eq!(estado.status_code.as_deref(), Some("00"));
    assert_eq!(estado.xml_document_key.as_deref(), Some(track));
    match &estado.estado_remoto {
        EstadoRemoto::Autorizada(datos) => {
            assert_eq!(datos.cufe.as_deref(), Some(track));
            assert!(!datos.tiene_pdf);
            assert!(!datos.tiene_xml);
        }
        otro => panic!("esperaba autorizada: {otro:?}"),
    }

    let sin_raiz_pmv3 = json!({
        "success": true,
        "response": {
            "IsValid": true,
            "StatusCode": "00",
            "XmlDocumentKey": track
        }
    });
    mock.responder("POST", &ruta, Respuesta::ok(&sin_raiz_pmv3.to_string()));
    let estado_pmv3 = cliente
        .consultar_estado_dian(track)
        .await
        .expect("consulta pmv3")
        .expect("encontrado");
    assert!(estado_pmv3.is_valid);
    assert_eq!(estado_pmv3.status_code.as_deref(), Some("00"));
    match &estado_pmv3.estado_remoto {
        EstadoRemoto::Autorizada(datos) => {
            assert_eq!(datos.cufe.as_deref(), Some(track));
            assert!(!datos.tiene_pdf);
            assert!(!datos.tiene_xml);
        }
        otro => panic!("esperaba autorizada: {otro:?}"),
    }

    assert_eq!(mock.peticiones_de("POST", &ruta).len(), 2);
}

#[tokio::test]
async fn estado_dian_200_clave_incoherente_ausente_o_contradictoria_no_autoriza_ni_rechaza() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let track = "CUFE-PROD-002";
    let ruta = format!("/status/document/{track}");

    let clave_distinta = json!({
        "success": true,
        "is_valid": 1,
        "response": {
            "IsValid": "true",
            "StatusCode": "00",
            "XmlDocumentKey": "CUFE-OTRO-DOCUMENTO"
        }
    });
    mock.responder("POST", &ruta, Respuesta::ok(&clave_distinta.to_string()));
    let estado_incoherente = cliente
        .consultar_estado_dian(track)
        .await
        .expect("consulta incoherente")
        .expect("encontrado");
    assert!(!estado_incoherente.is_valid);
    assert_eq!(estado_incoherente.xml_document_key, None);
    assert!(matches!(
        estado_incoherente.estado_remoto,
        EstadoRemoto::EnProceso
    ));

    let rechazo_clave_distinta = json!({
        "success": true,
        "is_valid": 0,
        "response": {
            "IsValid": "false",
            "StatusCode": "99",
            "XmlDocumentKey": "CUFE-OTRO-DOCUMENTO"
        }
    });
    mock.responder(
        "POST",
        &ruta,
        Respuesta::ok(&rechazo_clave_distinta.to_string()),
    );
    let estado_rechazo_distinto = cliente
        .consultar_estado_dian(track)
        .await
        .expect("consulta rechazo incoherente")
        .expect("encontrado");
    assert!(!estado_rechazo_distinto.is_valid);
    assert_eq!(estado_rechazo_distinto.xml_document_key, None);
    assert!(matches!(
        estado_rechazo_distinto.estado_remoto,
        EstadoRemoto::EnProceso
    ));

    for clave_invalida in [
        json!({"success": true, "is_valid": 1, "response": {"IsValid": "true", "StatusCode": "00"}}),
        json!({"success": true, "is_valid": 1, "response": {"IsValid": "true", "StatusCode": "00", "XmlDocumentKey": null}}),
        json!({"success": true, "is_valid": 1, "response": {"IsValid": "true", "StatusCode": "00", "XmlDocumentKey": ""}}),
        json!({"success": true, "is_valid": 1, "response": {"IsValid": "true", "StatusCode": "00", "XmlDocumentKey": "   "}}),
    ] {
        mock.responder("POST", &ruta, Respuesta::ok(&clave_invalida.to_string()));
        let estado_sin_clave = cliente
            .consultar_estado_dian(track)
            .await
            .expect("consulta sin clave")
            .expect("encontrado");
        assert!(!estado_sin_clave.is_valid);
        assert_eq!(estado_sin_clave.xml_document_key, None);
        assert!(matches!(
            estado_sin_clave.estado_remoto,
            EstadoRemoto::EnProceso
        ));
    }

    let raiz_cero = json!({
        "success": true,
        "is_valid": 0,
        "response": {
            "IsValid": "true",
            "StatusCode": "00",
            "XmlDocumentKey": track
        }
    });
    mock.responder("POST", &ruta, Respuesta::ok(&raiz_cero.to_string()));
    let estado_raiz_cero = cliente
        .consultar_estado_dian(track)
        .await
        .expect("consulta raiz cero")
        .expect("encontrado");
    assert!(!estado_raiz_cero.is_valid);
    assert!(matches!(
        estado_raiz_cero.estado_remoto,
        EstadoRemoto::EnProceso
    ));

    let alias_contradictorios = json!({
        "success": true,
        "response": {
            "IsValid": true,
            "is_valid": false,
            "StatusCode": "00",
            "XmlDocumentKey": track
        }
    });
    mock.responder(
        "POST",
        &ruta,
        Respuesta::ok(&alias_contradictorios.to_string()),
    );
    let estado_contradictorio = cliente
        .consultar_estado_dian(track)
        .await
        .expect("consulta contradictoria")
        .expect("encontrado");
    assert!(!estado_contradictorio.is_valid);
    assert!(matches!(
        estado_contradictorio.estado_remoto,
        EstadoRemoto::EnProceso
    ));
}

#[tokio::test]
async fn estado_dian_200_regla_90_conservador() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let track = "CUFE-PROD-090";
    let ruta = format!("/status/document/{track}");

    let cuerpo = json!({
        "success": true,
        "is_valid": 0,
        "response": {
            "IsValid": "false",
            "StatusCode": "90",
            "StatusDescription": "Regla: 90, Rechazo: Documento procesado anteriormente.",
            "XmlDocumentKey": track
        }
    });
    mock.responder("POST", &ruta, Respuesta::ok(&cuerpo.to_string()));
    let estado = cliente
        .consultar_estado_dian(track)
        .await
        .expect("consulta regla 90")
        .expect("encontrado");
    assert!(!estado.is_valid);
    assert!(estado.regla_90);
    assert!(!estado.en_transmision);
    assert_eq!(estado.status_code.as_deref(), Some("90"));
    assert!(matches!(estado.estado_remoto, EstadoRemoto::EnProceso));
}

#[tokio::test]
async fn estado_dian_404_409_y_5xx_sin_filtrar_cuerpo() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let track = "CUFE-PROD-ERR";
    let ruta = format!("/status/document/{track}");
    let marca_secreta = "SECRETO_DIAN_RAW_BODY_998877";

    mock.responder("POST", &ruta, Respuesta::estado(404, "{}"));
    assert_eq!(
        cliente.consultar_estado_dian(track).await.expect("404 ok"),
        None
    );

    mock.responder(
        "POST",
        &ruta,
        Respuesta::estado(
            409,
            &format!(
                r#"{{"success":false,"code":"DOCUMENT_IN_TRANSMISSION","message":"{marca_secreta}"}}"#
            ),
        ),
    );
    let en_transmision = cliente
        .consultar_estado_dian(track)
        .await
        .expect("409 ok")
        .expect("encontrado");
    assert!(!en_transmision.is_valid);
    assert!(en_transmision.en_transmision);
    assert_eq!(
        en_transmision.codigo_proveedor.as_deref(),
        Some("DOCUMENT_IN_TRANSMISSION")
    );
    assert!(matches!(
        en_transmision.estado_remoto,
        EstadoRemoto::EnProceso
    ));

    for cuerpo_409_invalido in [
        format!(r#"{{"success":false,"code":"UNKNOWN_CODE","message":"{marca_secreta}"}}"#),
        String::new(),
        format!("<html>409 {marca_secreta}</html>"),
    ] {
        mock.responder("POST", &ruta, Respuesta::estado(409, &cuerpo_409_invalido));
        let err_409 = cliente
            .consultar_estado_dian(track)
            .await
            .expect_err("409 no reconocido");
        assert!(matches!(err_409, ErrorProveedor::RespuestaInvalida));
    }

    mock.responder(
        "POST",
        &ruta,
        Respuesta::estado(400, &format!(r#"{{"error":"{marca_secreta}"}}"#)),
    );
    assert!(matches!(
        cliente.consultar_estado_dian(track).await.unwrap_err(),
        ErrorProveedor::RespuestaInvalida
    ));

    for codigo in [401u16, 403] {
        mock.responder(
            "POST",
            &ruta,
            Respuesta::estado(codigo, &format!(r#"{{"error":"{marca_secreta}"}}"#)),
        );
        assert!(matches!(
            cliente.consultar_estado_dian(track).await.unwrap_err(),
            ErrorProveedor::TokenInvalido
        ));
    }

    mock.responder("POST", &ruta, Respuesta::ok("no-es-json"));
    assert!(matches!(
        cliente.consultar_estado_dian(track).await.unwrap_err(),
        ErrorProveedor::RespuestaInvalida
    ));

    for codigo in [500u16, 503] {
        mock.responder(
            "POST",
            &ruta,
            Respuesta::estado(codigo, &format!(r#"{{"error":"{marca_secreta}"}}"#)),
        );
        let err = cliente
            .consultar_estado_dian(track)
            .await
            .expect_err("5xx transitorio");
        assert!(matches!(err, ErrorProveedor::NoDisponible));
    }

    let err_track = cliente
        .consultar_estado_dian("../traversal")
        .await
        .expect_err("track invalido");
    assert!(matches!(
        err_track,
        ErrorProveedor::ConfiguracionIncompleta(_)
    ));

    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains(marca_secreta));
}

#[tokio::test]
async fn estado_dian_429_conserva_y_acota_retry_after_sin_reintentar() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let track = "CUFE-PROD-429";
    let ruta = format!("/status/document/{track}");

    mock.responder(
        "POST",
        &ruta,
        Respuesta::estado(429, r#"{"message":"too many requests"}"#)
            .con_cabecera("Retry-After", "45"),
    );
    let err = cliente.consultar_estado_dian(track).await.unwrap_err();
    assert!(matches!(
        err,
        ErrorProveedor::Limite {
            retry_after_secs: Some(45)
        }
    ));
    assert_eq!(mock.llamadas("POST", &ruta), 1);

    mock.responder(
        "POST",
        &ruta,
        Respuesta::estado(429, r#"{"message":"too many requests"}"#)
            .con_cabecera("Retry-After", "999999"),
    );
    let err_acotado = cliente.consultar_estado_dian(track).await.unwrap_err();
    assert!(matches!(
        err_acotado,
        ErrorProveedor::Limite {
            retry_after_secs: Some(3600)
        }
    ));

    mock.responder(
        "POST",
        &ruta,
        Respuesta::estado(429, r#"{"message":"too many requests"}"#)
            .con_cabecera("Retry-After", "no-numerico"),
    );
    let err_invalido = cliente.consultar_estado_dian(track).await.unwrap_err();
    assert!(matches!(
        err_invalido,
        ErrorProveedor::Limite {
            retry_after_secs: None
        }
    ));
}

#[tokio::test]
async fn estado_dian_en_habilitacion_rechaza_sin_enviar_peticion_http() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente_con_ambiente(empresa_id, coral_domain::Ambiente::Habilitacion);
    let track = "CUFE-SANDBOX-001";
    let ruta = format!("/status/document/{track}");
    mock.responder(
        "POST",
        &ruta,
        Respuesta::ok(
            r#"{"success":true,"is_valid":1,"response":{"IsValid":"true","StatusCode":"00","XmlDocumentKey":"CUFE-SANDBOX-001"}}"#,
        ),
    );

    let err = cliente
        .consultar_estado_dian(track)
        .await
        .expect_err("habilitacion debe rechazarse");
    assert!(matches!(err, ErrorProveedor::SoloProduccion));
    assert!(mock.peticiones().is_empty());

    let cliente_real_sandbox = coral_infra::facturacion::matias::ClienteMatias::nuevo(
        coral_domain::Ambiente::Habilitacion,
        empresa_id,
        coral_infra::facturacion::matias::TokenMatias::nuevo(TOKEN_FALSO).expect("token"),
        None,
        coral_infra::facturacion::matias::LimitadorMatias::nuevo(),
        std::sync::Arc::new(tokio::sync::Mutex::new(
            coral_infra::facturacion::matias::CacheCatalogosMatias::default(),
        )),
        None,
    )
    .expect("cliente sandbox");
    let err_real = cliente_real_sandbox
        .consultar_estado_dian(track)
        .await
        .expect_err("cliente sandbox real debe rechazarse");
    assert!(matches!(err_real, ErrorProveedor::SoloProduccion));
}

#[tokio::test]
async fn ultimo_documento_sobres_data_records_data_record_y_data() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let consulta = ConsultaUltimoDocumento {
        resolution: "18760000001".to_owned(),
        prefix: Some("SETP".to_owned()),
    };

    let cufe_sq2 = "CUFE-ULTIMO-SECRETO-SQ2-999";
    let sobre_data_records = json!({
        "success": true,
        "dataRecords": {
            "data": {
                "uuid": "ship-last-001",
                "document_number": "SETP990000836",
                "prefix": "SETP",
                "resolution": 18760000001u64,
                "document_key": cufe_sq2,
                "invoice_date": "29-09-2026",
                "is_valid": 1,
                "status": 1,
                "resend": 0,
                "jsonData": {
                    "legal_monetary_totals": {
                        "payable_amount": "9876543210.99"
                    }
                }
            }
        }
    });
    mock.responder(
        "GET",
        "/documents/last",
        Respuesta::ok(&sobre_data_records.to_string()),
    );
    let doc1 = cliente
        .consultar_ultimo_documento(&consulta)
        .await
        .expect("dataRecords")
        .expect("encontrado");
    assert_eq!(doc1.uuid.as_deref(), Some("ship-last-001"));
    assert_eq!(doc1.document_number.as_deref(), Some("SETP990000836"));
    assert_eq!(doc1.prefix.as_deref(), Some("SETP"));
    assert_eq!(doc1.resolution.as_deref(), Some("18760000001"));
    assert_eq!(doc1.document_key.as_deref(), Some(cufe_sq2));
    assert_eq!(doc1.invoice_date.as_deref(), Some("29-09-2026"));
    assert_eq!(doc1.is_valid, Some(true));
    assert_eq!(doc1.status.as_deref(), Some("1"));
    assert_eq!(doc1.resend, Some(0));
    assert_eq!(
        doc1.total,
        Some(Decimal::from_str_exact("9876543210.99").unwrap())
    );
    let debug1 = format!("{doc1:?}");
    assert!(!debug1.contains(cufe_sq2));
    assert!(debug1.contains("tiene_document_key: true"));

    let sobre_data_record = json!({
        "success": true,
        "dataRecord": {
            "uuid": "ship-last-002",
            "number": "SETP990000837",
            "prefix": "SETP",
            "resolution_number": "18760000001",
            "XmlDocumentKey": "CUFE-ULTIMO-SECRETO-DR-888",
            "issue_date": "30-09-2026",
            "is_valid": 0,
            "validation_state": "VALID",
            "resend": "1",
            "payable_amount": "150000.05"
        }
    });
    mock.responder(
        "GET",
        "/documents/last",
        Respuesta::ok(&sobre_data_record.to_string()),
    );
    let doc2 = cliente
        .consultar_ultimo_documento(&consulta)
        .await
        .expect("dataRecord")
        .expect("encontrado");
    assert_eq!(doc2.document_number.as_deref(), Some("SETP990000837"));
    assert_eq!(doc2.is_valid, Some(false));
    assert_eq!(doc2.status.as_deref(), Some("VALID"));
    assert_eq!(doc2.resend, Some(1));
    assert_eq!(
        doc2.total,
        Some(Decimal::from_str_exact("150000.05").unwrap())
    );

    let sobre_data = json!({
        "success": true,
        "data": {
            "uuid": "ship-last-003",
            "document_number": "SETP990000838",
            "xml_document_key": "CUFE-ULTIMO-SECRETO-DATA-777",
            "is_valid": true,
            "total": "2500.75"
        }
    });
    mock.responder(
        "GET",
        "/documents/last",
        Respuesta::ok(&sobre_data.to_string()),
    );
    let doc3 = cliente
        .consultar_ultimo_documento(&consulta)
        .await
        .expect("data")
        .expect("encontrado");
    assert_eq!(doc3.document_number.as_deref(), Some("SETP990000838"));
    assert_eq!(doc3.is_valid, Some(true));
    assert_eq!(
        doc3.total,
        Some(Decimal::from_str_exact("2500.75").unwrap())
    );

    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains(cufe_sq2));
    assert!(!texto_logs.contains("CUFE-ULTIMO-SECRETO-DR-888"));
    assert!(!texto_logs.contains("CUFE-ULTIMO-SECRETO-DATA-777"));
    assert!(texto_logs.contains("consultar_ultimo_documento"));
}

#[tokio::test]
async fn ultimo_documento_query_con_y_sin_prefijo_y_encoding_mas() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());

    let solo_res = ConsultaUltimoDocumento {
        resolution: " 18760000001 ".to_owned(),
        prefix: None,
    };
    mock.responder(
        "GET",
        "/documents/last",
        Respuesta::ok(r#"{"success":true,"data":null}"#),
    );
    assert_eq!(
        cliente
            .consultar_ultimo_documento(&solo_res)
            .await
            .expect("solo resolution"),
        None
    );

    let prefijo_blanco = ConsultaUltimoDocumento {
        resolution: "18760000001".to_owned(),
        prefix: Some("   ".to_owned()),
    };
    mock.responder(
        "GET",
        "/documents/last",
        Respuesta::ok(r#"{"success":true,"data":null}"#),
    );
    assert_eq!(
        cliente
            .consultar_ultimo_documento(&prefijo_blanco)
            .await
            .expect("prefijo blanco"),
        None
    );

    let con_mas = ConsultaUltimoDocumento {
        resolution: "1876+001".to_owned(),
        prefix: Some("FE+A".to_owned()),
    };
    mock.responder(
        "GET",
        "/documents/last",
        Respuesta::ok(r#"{"success":true,"data":null}"#),
    );
    assert_eq!(
        cliente
            .consultar_ultimo_documento(&con_mas)
            .await
            .expect("con prefijo"),
        None
    );

    let peticiones = mock.peticiones_de("GET", "/documents/last");
    assert_eq!(peticiones.len(), 3);
    assert_eq!(
        peticiones[0].consulta.as_deref(),
        Some("resolution=18760000001")
    );
    assert_eq!(
        peticiones[1].consulta.as_deref(),
        Some("resolution=18760000001")
    );
    assert_eq!(
        peticiones[2].consulta.as_deref(),
        Some("resolution=1876%2B001&prefix=FE%2BA")
    );
}

#[tokio::test]
async fn ultimo_documento_vacio_null_y_404_retornan_none() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let consulta = ConsultaUltimoDocumento {
        resolution: "18760000001".to_owned(),
        prefix: Some("SETP".to_owned()),
    };

    mock.responder("GET", "/documents/last", Respuesta::estado(404, "{}"));
    assert_eq!(
        cliente
            .consultar_ultimo_documento(&consulta)
            .await
            .expect("404 ok"),
        None
    );

    for cuerpo in [
        r#"{"success":true,"dataRecords":{"data":null}}"#,
        r#"{"success":true,"dataRecords":{"data":[]}}"#,
        r#"{"success":true,"dataRecord":null}"#,
        r#"{"success":true,"data":null}"#,
        r#"{"success":true,"data":[]}"#,
    ] {
        mock.responder("GET", "/documents/last", Respuesta::ok(cuerpo));
        assert_eq!(
            cliente
                .consultar_ultimo_documento(&consulta)
                .await
                .expect("vacio ok"),
            None
        );
    }
}

#[tokio::test]
async fn ultimo_documento_errores_http_y_json_invalido_sin_filtrar_secretos() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let consulta = ConsultaUltimoDocumento {
        resolution: "18760000001".to_owned(),
        prefix: Some("SETP".to_owned()),
    };
    let marca_secreta = "SECRETO_ULTIMO_DOC_NO_LOGUEAR_54321";

    for codigo in [401u16, 403] {
        mock.responder(
            "GET",
            "/documents/last",
            Respuesta::estado(codigo, &format!(r#"{{"error":"{marca_secreta}"}}"#)),
        );
        let err = cliente
            .consultar_ultimo_documento(&consulta)
            .await
            .expect_err("token invalido");
        assert!(matches!(err, ErrorProveedor::TokenInvalido));
    }

    mock.responder(
        "GET",
        "/documents/last",
        Respuesta::estado(429, &format!(r#"{{"error":"{marca_secreta}"}}"#)),
    );
    let err_429 = cliente
        .consultar_ultimo_documento(&consulta)
        .await
        .expect_err("limite");
    assert!(matches!(err_429, ErrorProveedor::Limite { .. }));

    for codigo in [500u16, 502, 503] {
        mock.responder(
            "GET",
            "/documents/last",
            Respuesta::estado(codigo, &format!(r#"{{"error":"{marca_secreta}"}}"#)),
        );
        let err = cliente
            .consultar_ultimo_documento(&consulta)
            .await
            .expect_err("no disponible");
        assert!(matches!(err, ErrorProveedor::NoDisponible));
    }

    mock.responder(
        "GET",
        "/documents/last",
        Respuesta::ok(&format!("json-roto-{marca_secreta}")),
    );
    let err_json = cliente
        .consultar_ultimo_documento(&consulta)
        .await
        .expect_err("json roto");
    assert!(matches!(err_json, ErrorProveedor::RespuestaInvalida));

    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains(marca_secreta));
}

#[tokio::test]
async fn ultimo_documento_valida_resolucion_y_prefijo_antes_de_enviar_http() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());

    for resolucion_invalida in ["", "   ", "1876/001", "1876\n001", "1876?x=1", "../1876"] {
        let consulta = ConsultaUltimoDocumento {
            resolution: resolucion_invalida.to_owned(),
            prefix: Some("SETP".to_owned()),
        };
        let err = cliente
            .consultar_ultimo_documento(&consulta)
            .await
            .expect_err("resolucion invalida");
        assert!(matches!(
            err,
            ErrorProveedor::ConfiguracionIncompleta("resolución inválida")
        ));
    }

    for prefijo_invalido in ["SE/TP", "SE\nTP", "SE&TP", "SE TP"] {
        let consulta = ConsultaUltimoDocumento {
            resolution: "18760000001".to_owned(),
            prefix: Some(prefijo_invalido.to_owned()),
        };
        let err = cliente
            .consultar_ultimo_documento(&consulta)
            .await
            .expect_err("prefijo invalido");
        assert!(matches!(
            err,
            ErrorProveedor::ConfiguracionIncompleta("prefijo inválido")
        ));
    }

    assert!(mock.peticiones().is_empty());
}

#[tokio::test]
async fn ultimo_documento_rechaza_respuesta_excesiva_con_content_length() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let consulta = ConsultaUltimoDocumento {
        resolution: "18760000001".to_owned(),
        prefix: Some("SETP".to_owned()),
    };
    let marca_secreta = "SECRETO_CUERPO_EXCESIVO_CL_9911";
    let mut cuerpo_excesivo = String::with_capacity(1024 * 1024 + 64);
    cuerpo_excesivo.push_str(marca_secreta);
    cuerpo_excesivo.push_str(&"x".repeat(1024 * 1024 + 1));

    mock.responder("GET", "/documents/last", Respuesta::ok(&cuerpo_excesivo));

    let err = cliente
        .consultar_ultimo_documento(&consulta)
        .await
        .expect_err("respuesta excesiva con content-length");
    assert!(matches!(err, ErrorProveedor::RespuestaInvalida));

    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains(marca_secreta));
    let empresa_str = empresa_id.to_string();
    let linea = texto_logs
        .lines()
        .find(|l| l.contains(&empresa_str) && l.contains("WARN"))
        .expect("log warn de respuesta excesiva");
    assert!(linea.contains("operacion=\"consultar_ultimo_documento\""));
    assert!(linea.contains("ruta=\"/documents/last\""));
    assert!(linea.contains("status=200"));
    assert!(linea.contains("max_bytes=1048576"));
}

#[tokio::test]
async fn ultimo_documento_rechaza_respuesta_excesiva_chunked() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let consulta = ConsultaUltimoDocumento {
        resolution: "18760000001".to_owned(),
        prefix: Some("SETP".to_owned()),
    };
    let marca_secreta = "SECRETO_CUERPO_EXCESIVO_CHUNKED_8822";
    let mut primer_chunk = marca_secreta.as_bytes().to_vec();
    primer_chunk.resize(256 * 1024, b'a');
    let chunks = vec![
        primer_chunk,
        vec![b'b'; 256 * 1024],
        vec![b'c'; 256 * 1024],
        vec![b'd'; 256 * 1024],
        vec![b'e'; 1024],
    ];

    mock.responder(
        "GET",
        "/documents/last",
        Respuesta::ok("").con_chunked(chunks),
    );

    let err = cliente
        .consultar_ultimo_documento(&consulta)
        .await
        .expect_err("respuesta excesiva chunked");
    assert!(matches!(err, ErrorProveedor::RespuestaInvalida));

    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains(marca_secreta));
    let empresa_str = empresa_id.to_string();
    let linea = texto_logs
        .lines()
        .find(|l| l.contains(&empresa_str) && l.contains("WARN"))
        .expect("log warn de respuesta excesiva chunked");
    assert!(linea.contains("operacion=\"consultar_ultimo_documento\""));
    assert!(linea.contains("ruta=\"/documents/last\""));
    assert!(linea.contains("status=200"));
    assert!(linea.contains("max_bytes=1048576"));
}

#[tokio::test]
async fn descargar_pdf_regenerate_true_con_client_uuid() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let client_uuid = "11111111-2222-3333-4444-555555555555";
    let cliente = mock.cliente_config(empresa_id, Some(client_uuid.to_owned()));
    let track = "TRACK-CLIENT-UUID";
    let pdf_bytes = b"%PDF-1.7 regenerado";
    mock.responder(
        "POST",
        &format!("/documents/pdf/{track}"),
        Respuesta::ok(std::str::from_utf8(pdf_bytes).expect("utf8")),
    );
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };
    let doc = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Pdf,
            coral_infra::facturacion::OpcionesDescarga { regenerate: true },
        )
        .await
        .expect("pdf")
        .expect("documento");
    assert_eq!(doc.content_type, "application/pdf");
    assert_eq!(doc.bytes, pdf_bytes);
    let reqs = mock.peticiones_de("POST", &format!("/documents/pdf/{track}"));
    assert_eq!(reqs.len(), 1);
    assert_eq!(
        reqs[0].consulta.as_deref(),
        Some("regenerate=1&client_uuid=11111111-2222-3333-4444-555555555555")
    );
}

#[tokio::test]
async fn descargar_rechaza_cufe_invalido_sin_hacer_http() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let largo = "a".repeat(129);
    let cufes_invalidos = ["..", "a/b", "a?b=1", largo.as_str()];

    for cufe in cufes_invalidos {
        let referencia = ReferenciaDocumento {
            factura_id: Uuid::new_v4(),
            cufe: Some(cufe.to_owned()),
            referencia_proveedor: None,
            numero: None,
        };
        let err_pdf = cliente
            .descargar_documento(
                &referencia,
                TipoDocumento::Pdf,
                OpcionesDescarga { regenerate: true },
            )
            .await
            .expect_err("cufe invalido pdf");
        assert!(matches!(
            err_pdf,
            ErrorProveedor::ConfiguracionIncompleta("CUFE inválido")
        ));

        let err_xml = cliente
            .descargar_documento(&referencia, TipoDocumento::Xml, OpcionesDescarga::default())
            .await
            .expect_err("cufe invalido xml");
        assert!(matches!(
            err_xml,
            ErrorProveedor::ConfiguracionIncompleta("CUFE inválido")
        ));
    }

    assert!(mock.peticiones().is_empty());
    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains("a?b=1"));
    assert!(!texto_logs.contains(&largo));
    let empresa_str = empresa_id.to_string();
    assert!(texto_logs
        .lines()
        .any(|l| l.contains(&empresa_str) && l.contains("motivo=\"cufe_invalido\"")));
}

#[tokio::test]
async fn descargar_pdf_regenerate_true_404_devuelve_none() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let track = "TRACK-REGEN-404";
    mock.responder(
        "POST",
        &format!("/documents/pdf/{track}"),
        Respuesta::estado(404, "{}"),
    );
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };

    let resultado = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Pdf,
            OpcionesDescarga { regenerate: true },
        )
        .await
        .expect("404 ok");
    assert!(resultado.is_none());

    let reqs = mock.peticiones_de("POST", &format!("/documents/pdf/{track}"));
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].consulta.as_deref(), Some("regenerate=1"));
}

#[tokio::test]
async fn descargar_pdf_regenerate_true_rechaza_content_length_excesivo() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "TRACK-REGEN-CL-EXCESIVO";
    let marca_secreta = "SECRETO_PDF_REGEN_CL_77331";
    let limite_excedido = 20 * 1024 * 1024 + 1;
    let prefijo = format!("{marca_secreta}-{TOKEN_FALSO}");
    let mut cuerpo_excesivo = String::with_capacity(limite_excedido);
    cuerpo_excesivo.push_str(&prefijo);
    cuerpo_excesivo.push_str(&"x".repeat(limite_excedido - prefijo.len()));
    mock.responder(
        "POST",
        &format!("/documents/pdf/{track}"),
        Respuesta::ok(&cuerpo_excesivo),
    );
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };

    let err = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Pdf,
            OpcionesDescarga { regenerate: true },
        )
        .await
        .expect_err("content-length excesivo");
    assert!(matches!(err, ErrorProveedor::RespuestaInvalida));

    let reqs = mock.peticiones_de("POST", &format!("/documents/pdf/{track}"));
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].consulta.as_deref(), Some("regenerate=1"));

    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains(marca_secreta));
    let empresa_str = empresa_id.to_string();
    let linea = texto_logs
        .lines()
        .find(|l| l.contains(&empresa_str) && l.contains("WARN"))
        .expect("log warn de respuesta excesiva pdf");
    assert!(linea.contains("operacion=\"descargar_pdf\""));
    assert!(linea.contains("max_bytes=20971520"));
}

#[tokio::test]
async fn descargar_pdf_regenerate_true_errores_http_sin_fuga_de_secretos() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "TRACK-REGEN-ERRORES";
    let marca_secreta = "SECRETO_PDF_REGEN_ERR_91827";
    let cuerpo_con_secreto = format!(r#"{{"error":"{marca_secreta}","echo":"{TOKEN_FALSO}"}}"#);
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };
    let opciones = OpcionesDescarga { regenerate: true };
    let ruta = format!("/documents/pdf/{track}");

    for codigo in [401u16, 403] {
        mock.responder(
            "POST",
            &ruta,
            Respuesta::estado(codigo, &cuerpo_con_secreto),
        );
        let err = cliente
            .descargar_documento(&referencia, TipoDocumento::Pdf, opciones)
            .await
            .expect_err("token invalido");
        assert!(matches!(err, ErrorProveedor::TokenInvalido));
        let texto_err = format!("{err:?} {err}");
        assert_sin_token(&texto_err);
        assert!(!texto_err.contains(marca_secreta));
    }

    mock.responder("POST", &ruta, Respuesta::estado(429, &cuerpo_con_secreto));
    let err_429 = cliente
        .descargar_documento(&referencia, TipoDocumento::Pdf, opciones)
        .await
        .expect_err("limite");
    assert!(matches!(err_429, ErrorProveedor::Limite { .. }));
    let texto_err_429 = format!("{err_429:?} {err_429}");
    assert_sin_token(&texto_err_429);
    assert!(!texto_err_429.contains(marca_secreta));

    mock.responder("POST", &ruta, Respuesta::estado(500, &cuerpo_con_secreto));
    let err_500 = cliente
        .descargar_documento(&referencia, TipoDocumento::Pdf, opciones)
        .await
        .expect_err("no disponible");
    assert!(matches!(err_500, ErrorProveedor::NoDisponible));
    let texto_err_500 = format!("{err_500:?} {err_500}");
    assert_sin_token(&texto_err_500);
    assert!(!texto_err_500.contains(marca_secreta));

    let reqs = mock.peticiones_de("POST", &ruta);
    assert_eq!(reqs.len(), 4);
    for req in reqs {
        assert_eq!(req.consulta.as_deref(), Some("regenerate=1"));
    }

    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains(marca_secreta));
}

#[tokio::test]
async fn descargar_attached_json_formatos_validos_e_invalidos() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "TRACK-ATTACHED-JSON";
    let ruta = format!("/documents/attached/{track}");
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };

    let xml_directo = "<AttachedDocument><ID>1</ID></AttachedDocument>";
    mock.responder(
        "POST",
        &ruta,
        Respuesta::ok(&json!({ "success": true, "attachedDocument": xml_directo }).to_string()),
    );
    let doc_xml = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Attached,
            OpcionesDescarga::default(),
        )
        .await
        .expect("xml directo")
        .expect("documento");
    assert_eq!(doc_xml.content_type, "application/xml");
    assert_eq!(doc_xml.bytes, xml_directo.as_bytes());

    let xml_b64_bytes = b"<?xml version=\"1.0\"?><AttachedDocument><ID>2</ID></AttachedDocument>";
    mock.responder(
        "POST",
        &ruta,
        Respuesta::ok(&json!({ "attachedDocument": STANDARD.encode(xml_b64_bytes) }).to_string()),
    );
    let doc_xml_b64 = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Attached,
            OpcionesDescarga::default(),
        )
        .await
        .expect("xml b64")
        .expect("documento");
    assert_eq!(doc_xml_b64.content_type, "application/xml");
    assert_eq!(doc_xml_b64.bytes, xml_b64_bytes);

    let zip_bytes = b"PK\x03\x04\x14\x00adjunto-dian";
    mock.responder(
        "POST",
        &ruta,
        Respuesta::ok(&json!({ "attachedDocument": STANDARD.encode(zip_bytes) }).to_string()),
    );
    let doc_zip_b64 = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Attached,
            OpcionesDescarga::default(),
        )
        .await
        .expect("zip b64")
        .expect("documento");
    assert_eq!(doc_zip_b64.content_type, "application/zip");
    assert_eq!(doc_zip_b64.bytes, zip_bytes);

    for (campo, payload) in [
        ("data", STANDARD.encode(zip_bytes)),
        ("xml", xml_directo.to_owned()),
        ("content", STANDARD.encode(xml_b64_bytes)),
    ] {
        mock.responder(
            "POST",
            &ruta,
            Respuesta::ok(&json!({ "attachedDocument": { campo: payload } }).to_string()),
        );
        let doc = cliente
            .descargar_documento(
                &referencia,
                TipoDocumento::Attached,
                OpcionesDescarga::default(),
            )
            .await
            .expect("objeto attached")
            .expect("documento");
        if campo == "data" {
            assert_eq!(doc.content_type, "application/zip");
            assert_eq!(doc.bytes, zip_bytes);
        } else {
            assert_eq!(doc.content_type, "application/xml");
        }
    }

    for cuerpo_invalido in [
        json!({ "success": false, "attachedDocument": xml_directo }).to_string(),
        json!({ "attachedDocument": Value::Null }).to_string(),
        json!({ "attachedDocument": "" }).to_string(),
        json!({ "attachedDocument": "no-es-base64!!!" }).to_string(),
        json!({ "attachedDocument": STANDARD.encode(b"texto-invalido") }).to_string(),
    ] {
        mock.responder("POST", &ruta, Respuesta::ok(&cuerpo_invalido));
        let err = cliente
            .descargar_documento(
                &referencia,
                TipoDocumento::Attached,
                OpcionesDescarga::default(),
            )
            .await
            .expect_err("respuesta invalida");
        assert!(matches!(err, ErrorProveedor::RespuestaInvalida));
    }
}

#[tokio::test]
async fn descargar_attached_binario_zip_y_xml_directo() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "TRACK-ATTACHED-BIN";
    let ruta = format!("/documents/attached/{track}");
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };

    let zip_bin = b"PK\x03\x04\x14\x00\x00\x00zip-crudo".to_vec();
    mock.responder(
        "POST",
        &ruta,
        Respuesta::ok("")
            .con_cabecera("content-type", "application/zip")
            .con_chunked(vec![zip_bin.clone()]),
    );
    let doc_zip = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Attached,
            OpcionesDescarga::default(),
        )
        .await
        .expect("zip crudo")
        .expect("documento");
    assert_eq!(doc_zip.content_type, "application/zip");
    assert_eq!(doc_zip.bytes, zip_bin);

    let xml_crudo = "<?xml version=\"1.0\"?><AttachedDocument/>";
    mock.responder(
        "POST",
        &ruta,
        Respuesta::ok(xml_crudo).con_cabecera("content-type", "application/xml"),
    );
    let doc_xml = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Attached,
            OpcionesDescarga::default(),
        )
        .await
        .expect("xml crudo")
        .expect("documento");
    assert_eq!(doc_xml.content_type, "application/xml");
    assert_eq!(doc_xml.bytes, xml_crudo.as_bytes());
}

#[tokio::test]
async fn descargar_attached_regenerate_false_vs_true() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "TRACK-ATTACHED-REGEN";
    let ruta = format!("/documents/attached/{track}");
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };

    mock.responder("POST", &ruta, Respuesta::ok("<AttachedDocument/>"));
    mock.responder("POST", &ruta, Respuesta::ok("<AttachedDocument/>"));

    let _ = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Attached,
            OpcionesDescarga { regenerate: false },
        )
        .await
        .expect("regenerate false")
        .expect("documento");

    let _ = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Attached,
            OpcionesDescarga { regenerate: true },
        )
        .await
        .expect("regenerate true")
        .expect("documento");

    let reqs = mock.peticiones_de("POST", &ruta);
    assert_eq!(reqs.len(), 2);
    assert!(reqs[0].cuerpo.is_empty());
    assert_eq!(
        json_del_cuerpo(&reqs[1].cuerpo),
        json!({ "regenerate": true })
    );
    assert!(reqs[1]
        .content_type
        .as_deref()
        .is_some_and(|ct| ct.contains("application/json")));
}

#[tokio::test]
async fn descargar_attached_404_devuelve_none() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let track = "TRACK-ATTACHED-404";
    let ruta = format!("/documents/attached/{track}");
    mock.responder("POST", &ruta, Respuesta::estado(404, "{}"));
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };

    let resultado = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Attached,
            OpcionesDescarga::default(),
        )
        .await
        .expect("404 ok");
    assert!(resultado.is_none());
    assert_eq!(mock.llamadas("POST", &ruta), 1);
}

#[tokio::test]
async fn descargar_attached_errores_http_sin_fuga_de_secretos() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "TRACK-ATTACHED-ERRORES";
    let marca_secreta = "SECRETO_ATTACHED_ERR_55443";
    let cuerpo_con_secreto = format!(r#"{{"error":"{marca_secreta}","echo":"{TOKEN_FALSO}"}}"#);
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };
    let opciones = OpcionesDescarga { regenerate: true };
    let ruta = format!("/documents/attached/{track}");

    for codigo in [401u16, 403] {
        mock.responder(
            "POST",
            &ruta,
            Respuesta::estado(codigo, &cuerpo_con_secreto),
        );
        let err = cliente
            .descargar_documento(&referencia, TipoDocumento::Attached, opciones)
            .await
            .expect_err("token invalido");
        assert!(matches!(err, ErrorProveedor::TokenInvalido));
        let texto_err = format!("{err:?} {err}");
        assert_sin_token(&texto_err);
        assert!(!texto_err.contains(marca_secreta));
    }

    mock.responder("POST", &ruta, Respuesta::estado(429, &cuerpo_con_secreto));
    let err_429 = cliente
        .descargar_documento(&referencia, TipoDocumento::Attached, opciones)
        .await
        .expect_err("limite");
    assert!(matches!(err_429, ErrorProveedor::Limite { .. }));
    let texto_err_429 = format!("{err_429:?} {err_429}");
    assert_sin_token(&texto_err_429);
    assert!(!texto_err_429.contains(marca_secreta));

    mock.responder("POST", &ruta, Respuesta::estado(500, &cuerpo_con_secreto));
    let err_500 = cliente
        .descargar_documento(&referencia, TipoDocumento::Attached, opciones)
        .await
        .expect_err("no disponible");
    assert!(matches!(err_500, ErrorProveedor::NoDisponible));
    let texto_err_500 = format!("{err_500:?} {err_500}");
    assert_sin_token(&texto_err_500);
    assert!(!texto_err_500.contains(marca_secreta));

    assert_eq!(mock.llamadas("POST", &ruta), 4);
    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains(marca_secreta));
}

#[tokio::test]
async fn descargar_attached_rechaza_content_length_excesivo() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "TRACK-ATTACHED-CL-EXCESIVO";
    let marca_secreta = "SECRETO_ATTACHED_CL_66221";
    let limite_excedido = 20 * 1024 * 1024 + 1;
    let prefijo = format!("{marca_secreta}-{TOKEN_FALSO}");
    let mut cuerpo_excesivo = String::with_capacity(limite_excedido);
    cuerpo_excesivo.push_str(&prefijo);
    cuerpo_excesivo.push_str(&"x".repeat(limite_excedido - prefijo.len()));
    let ruta = format!("/documents/attached/{track}");
    mock.responder("POST", &ruta, Respuesta::ok(&cuerpo_excesivo));
    let referencia = ReferenciaDocumento {
        factura_id: Uuid::new_v4(),
        cufe: Some(track.to_owned()),
        referencia_proveedor: None,
        numero: None,
    };

    let err = cliente
        .descargar_documento(
            &referencia,
            TipoDocumento::Attached,
            OpcionesDescarga::default(),
        )
        .await
        .expect_err("content-length excesivo");
    assert!(matches!(err, ErrorProveedor::RespuestaInvalida));

    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains(marca_secreta));
    let empresa_str = empresa_id.to_string();
    let linea = texto_logs
        .lines()
        .find(|l| l.contains(&empresa_str) && l.contains("WARN"))
        .expect("log warn de respuesta excesiva attached");
    assert!(linea.contains("operacion=\"descargar_attached\""));
    assert!(linea.contains("max_bytes=20971520"));
}

#[tokio::test]
async fn descargar_attached_rechaza_cufe_invalido_sin_hacer_http() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);

    for cufe in ["..", "a/b"] {
        let referencia = ReferenciaDocumento {
            factura_id: Uuid::new_v4(),
            cufe: Some(cufe.to_owned()),
            referencia_proveedor: None,
            numero: None,
        };
        let err = cliente
            .descargar_documento(
                &referencia,
                TipoDocumento::Attached,
                OpcionesDescarga::default(),
            )
            .await
            .expect_err("cufe invalido attached");
        assert!(matches!(
            err,
            ErrorProveedor::ConfiguracionIncompleta("CUFE inválido")
        ));
    }

    assert!(mock.peticiones().is_empty());
    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    let empresa_str = empresa_id.to_string();
    assert!(texto_logs.lines().any(|l| {
        l.contains(&empresa_str)
            && l.contains("operacion=\"descargar_attached\"")
            && l.contains("motivo=\"cufe_invalido\"")
    }));
}

#[tokio::test]
async fn reenviar_correo_200_y_202_sanitiza_deduplica_y_no_filtra_logs() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "TRACK-SENDMAIL-SECRETO-9911";
    let ruta = format!("/documents/sendmail/{track}");
    let destinatarios = vec![
        "  Facturacion@ClienteSecreto.COM ".to_owned(),
        "tesoreria@clientesecreto.com".to_owned(),
        "facturacion@clientesecreto.com".to_owned(),
    ];

    mock.responder(
        "POST",
        &ruta,
        Respuesta::ok(r#"{"success":true,"message":"sent"}"#),
    );
    mock.responder("POST", &ruta, Respuesta::estado(202, ""));

    let res_200 = cliente
        .reenviar_correo(track, &destinatarios)
        .await
        .expect("200 ok")
        .expect("resultado 200");
    assert_eq!(
        res_200,
        ResultadoReenvioCorreo {
            recipients_count: 2
        }
    );

    let res_202 = cliente
        .reenviar_correo(track, &destinatarios)
        .await
        .expect("202 ok")
        .expect("resultado 202");
    assert_eq!(
        res_202,
        ResultadoReenvioCorreo {
            recipients_count: 2
        }
    );

    let reqs = mock.peticiones_de("POST", &ruta);
    assert_eq!(reqs.len(), 2);
    let esperado = "facturacion@clientesecreto.com,tesoreria@clientesecreto.com";
    for req in &reqs {
        assert_eq!(
            req.autorizacion.as_deref(),
            Some("Bearer token-ficticio-matias-no-real")
        );
        assert!(req
            .content_type
            .as_deref()
            .is_some_and(|ct| ct.contains("application/json")));
        let cuerpo = json_del_cuerpo(&req.cuerpo);
        assert_eq!(cuerpo["email_to"], esperado);
        assert_eq!(cuerpo["email"], esperado);
    }

    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains("facturacion@clientesecreto.com"));
    assert!(!texto_logs.contains("tesoreria@clientesecreto.com"));
    assert!(!texto_logs.contains("ClienteSecreto"));
    assert!(!texto_logs.contains(track));
    let empresa_str = empresa_id.to_string();
    assert!(texto_logs.lines().any(|l| {
        l.contains(&empresa_str)
            && l.contains("operacion=\"reenviar_correo\"")
            && l.contains("destinatarios_count=2")
            && l.contains("status=200")
    }));
}

#[tokio::test]
async fn reenviar_correo_200_con_success_false_es_respuesta_invalida() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let track = "TRACK-SENDMAIL-FALSE";
    let ruta = format!("/documents/sendmail/{track}");
    mock.responder(
        "POST",
        &ruta,
        Respuesta::ok(r#"{"success":false,"message":"no enviado"}"#),
    );
    let destinatarios = vec!["facturacion@ejemplo.com".to_owned()];

    let err = cliente
        .reenviar_correo(track, &destinatarios)
        .await
        .expect_err("success false");
    assert!(matches!(err, ErrorProveedor::RespuestaInvalida));
    assert_eq!(mock.llamadas("POST", &ruta), 1);
}

#[tokio::test]
async fn reenviar_correo_400_es_correo_rechazado_sin_filtrar_correos_ni_cuerpo() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "TRACK-SENDMAIL-400";
    let ruta = format!("/documents/sendmail/{track}");
    let correo_secreto = "suprimido.privado@clientesecreto400.com";
    let marca_cuerpo = "MARCA_CRUDA_PROVEEDOR_400_9981";
    let cuerpo_error = format!(
        r#"{{"message":"{marca_cuerpo}","email":"{correo_secreto}","token":"{TOKEN_FALSO}"}}"#
    );
    mock.responder("POST", &ruta, Respuesta::estado(400, &cuerpo_error));

    let err = cliente
        .reenviar_correo(track, &[correo_secreto.to_owned()])
        .await
        .expect_err("400 rechazado");
    assert!(matches!(err, ErrorProveedor::CorreoRechazado));
    let texto_err = format!("{err:?} {err}");
    assert_sin_token(&texto_err);
    assert!(!texto_err.contains(correo_secreto));
    assert!(!texto_err.contains(marca_cuerpo));

    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains(correo_secreto));
    assert!(!texto_logs.contains(marca_cuerpo));
    assert!(!texto_logs.contains(track));
}

#[tokio::test]
async fn reenviar_correo_mapea_401_403_404_429_500() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    let track = "TRACK-SENDMAIL-ESTADOS";
    let ruta = format!("/documents/sendmail/{track}");
    let destinatarios = vec!["facturacion@ejemplo.com".to_owned()];

    mock.responder("POST", &ruta, Respuesta::estado(401, "{}"));
    let err_401 = cliente
        .reenviar_correo(track, &destinatarios)
        .await
        .expect_err("401");
    assert!(matches!(err_401, ErrorProveedor::TokenInvalido));

    mock.responder("POST", &ruta, Respuesta::estado(403, "{}"));
    let err_403 = cliente
        .reenviar_correo(track, &destinatarios)
        .await
        .expect_err("403");
    assert!(matches!(err_403, ErrorProveedor::Prohibido));

    mock.responder("POST", &ruta, Respuesta::estado(404, "{}"));
    let res_404 = cliente
        .reenviar_correo(track, &destinatarios)
        .await
        .expect("404 ok");
    assert!(res_404.is_none());

    mock.responder("POST", &ruta, Respuesta::estado(429, "{}"));
    let err_429 = cliente
        .reenviar_correo(track, &destinatarios)
        .await
        .expect_err("429");
    assert!(matches!(err_429, ErrorProveedor::Limite { .. }));

    mock.responder("POST", &ruta, Respuesta::estado(500, "{}"));
    let err_500 = cliente
        .reenviar_correo(track, &destinatarios)
        .await
        .expect_err("500");
    assert!(matches!(err_500, ErrorProveedor::NoDisponible));

    assert_eq!(mock.llamadas("POST", &ruta), 5);
}

#[tokio::test]
async fn reenviar_correo_rechaza_content_length_excesivo() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let track = "TRACK-SENDMAIL-CL-EXCESIVO";
    let ruta = format!("/documents/sendmail/{track}");
    let marca_secreta = "SECRETO_SENDMAIL_CL_77441";
    let limite_excedido = 1024 * 1024 + 1;
    let prefijo = format!("{marca_secreta}-{TOKEN_FALSO}");
    let mut cuerpo_excesivo = String::with_capacity(limite_excedido);
    cuerpo_excesivo.push_str(&prefijo);
    cuerpo_excesivo.push_str(&"x".repeat(limite_excedido - prefijo.len()));
    mock.responder("POST", &ruta, Respuesta::ok(&cuerpo_excesivo));

    let err = cliente
        .reenviar_correo(track, &["facturacion@ejemplo.com".to_owned()])
        .await
        .expect_err("content-length excesivo");
    assert!(matches!(err, ErrorProveedor::RespuestaInvalida));

    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains(marca_secreta));
    assert!(!texto_logs.contains(track));
    let empresa_str = empresa_id.to_string();
    assert!(texto_logs.lines().any(|l| {
        l.contains(&empresa_str)
            && l.contains("operacion=\"reenviar_correo\"")
            && l.contains("max_bytes=1048576")
    }));
}

#[tokio::test]
async fn reenviar_correo_validacion_previa_no_hace_http() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    let validos = vec!["facturacion@ejemplo.com".to_owned()];

    for track_invalido in ["..", "a/b"] {
        let err = cliente
            .reenviar_correo(track_invalido, &validos)
            .await
            .expect_err("track invalido");
        assert!(matches!(
            err,
            ErrorProveedor::ConfiguracionIncompleta("CUFE inválido")
        ));
    }

    for invalidos in [
        vec![],
        vec!["correo-invalido".to_owned()],
        vec!["a@b.co".to_owned()],
        vec!["a@ejemplo.com,b@ejemplo.com".to_owned()],
    ] {
        let err = cliente
            .reenviar_correo("TRACK-VALIDO-123", &invalidos)
            .await
            .expect_err("destinatarios invalidos");
        assert!(matches!(
            err,
            ErrorProveedor::ConfiguracionIncompleta("destinatarios de correo inválidos")
        ));
    }

    assert!(mock.peticiones().is_empty());
    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains("correo-invalido"));
    let empresa_str = empresa_id.to_string();
    assert!(texto_logs.lines().any(|l| {
        l.contains(&empresa_str)
            && l.contains("operacion=\"reenviar_correo\"")
            && l.contains("motivo=\"track_id_invalido\"")
    }));
    assert!(texto_logs.lines().any(|l| {
        l.contains(&empresa_str)
            && l.contains("operacion=\"reenviar_correo\"")
            && l.contains("motivo=\"destinatarios_invalidos\"")
    }));
}

fn catalogo_motivos_correccion_completo() -> String {
    json!({
        "success": true,
        "dataRecords": {
            "data": [
                {
                    "id": 1,
                    "document_id": 5,
                    "code": 1,
                    "description": "Devolución parcial de los bienes",
                    "document": { "id": 5, "name": "Nota Crédito" }
                },
                {
                    "id": "2",
                    "document_id": "4",
                    "code": "1",
                    "description": "Intereses",
                    "document": { "id": 4, "name": "Nota Débito" }
                },
                {
                    "id": 3,
                    "document_id": 94,
                    "code": "2",
                    "description": "Anulación de documento soporte",
                    "document": { "id": 94, "name": "Nota de Ajuste DS" }
                },
                {
                    "id": "4",
                    "document_id": "15",
                    "code": 3,
                    "description": "Rebaja o descuento parcial o total",
                    "document": { "id": 15, "name": "Nota Crédito POS" }
                }
            ]
        }
    })
    .to_string()
}

#[tokio::test]
async fn motivos_correccion_filtra_por_document_id_y_preserva_campos() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    mock.responder(
        "GET",
        "/correction-notes",
        Respuesta::ok(&catalogo_motivos_correccion_completo()),
    );

    let todos = cliente
        .consultar_motivos_correccion(None)
        .await
        .expect("consulta completa");
    assert_eq!(
        todos,
        vec![
            MotivoCorreccion {
                id: "1".to_owned(),
                document_id: 5,
                code: "1".to_owned(),
                description: "Devolución parcial de los bienes".to_owned(),
            },
            MotivoCorreccion {
                id: "2".to_owned(),
                document_id: 4,
                code: "1".to_owned(),
                description: "Intereses".to_owned(),
            },
            MotivoCorreccion {
                id: "3".to_owned(),
                document_id: 94,
                code: "2".to_owned(),
                description: "Anulación de documento soporte".to_owned(),
            },
            MotivoCorreccion {
                id: "4".to_owned(),
                document_id: 15,
                code: "3".to_owned(),
                description: "Rebaja o descuento parcial o total".to_owned(),
            },
        ]
    );

    for (doc_id, esperado_id) in [(5, "1"), (4, "2"), (94, "3"), (15, "4")] {
        let filtrados = cliente
            .consultar_motivos_correccion(Some(doc_id))
            .await
            .expect("consulta filtrada");
        assert_eq!(filtrados.len(), 1);
        assert_eq!(filtrados[0].id, esperado_id);
        assert_eq!(filtrados[0].document_id, doc_id);
    }

    assert_eq!(mock.llamadas("GET", "/correction-notes"), 1);
}

#[tokio::test]
async fn motivos_correccion_es_publico_sin_autorizacion_ni_client_uuid() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente_config(empresa_id, Some("client-uuid-prueba".to_owned()));
    mock.responder(
        "GET",
        "/correction-notes",
        Respuesta::ok(&catalogo_motivos_correccion_completo()),
    );

    let motivos = ConsultasProveedor::consultar_motivos_correccion(&cliente, Some(5))
        .await
        .expect("consulta publica");
    assert_eq!(motivos.len(), 1);

    let peticiones = mock.peticiones_de("GET", "/correction-notes");
    assert_eq!(peticiones.len(), 1);
    assert!(peticiones[0].autorizacion.is_none());
    assert!(peticiones[0].consulta.is_none());
}

#[tokio::test]
async fn motivos_correccion_lista_vacia_es_valida() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente(Uuid::new_v4());
    mock.responder(
        "GET",
        "/correction-notes",
        Respuesta::ok(r#"{"success":true,"dataRecords":{"data":[]}}"#),
    );

    let motivos = cliente
        .consultar_motivos_correccion(None)
        .await
        .expect("lista vacia");
    assert!(motivos.is_empty());
    assert_eq!(mock.llamadas("GET", "/correction-notes"), 1);
}

#[tokio::test]
async fn motivos_correccion_cachea_por_ambiente_sin_repetir_http() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente_hab = mock.cliente_con_ambiente(empresa_id, coral_domain::Ambiente::Habilitacion);

    mock.responder(
        "GET",
        "/correction-notes",
        Respuesta::ok(
            r#"{"success":true,"dataRecords":{"data":[{"id":1,"document_id":5,"code":"1","description":"Hab NC"}]}}"#,
        ),
    );
    mock.responder(
        "GET",
        "/correction-notes",
        Respuesta::ok(
            r#"{"success":true,"dataRecords":{"data":[{"id":9,"document_id":4,"code":"9","description":"Prod ND"}]}}"#,
        ),
    );

    let hab_primera = cliente_hab
        .consultar_motivos_correccion(Some(5))
        .await
        .expect("habilitacion primera");
    assert_eq!(hab_primera.len(), 1);
    assert_eq!(hab_primera[0].description, "Hab NC");
    assert_eq!(mock.llamadas("GET", "/correction-notes"), 1);

    let hab_segunda = cliente_hab
        .consultar_motivos_correccion(None)
        .await
        .expect("habilitacion desde cache");
    assert_eq!(hab_segunda.len(), 1);
    assert_eq!(mock.llamadas("GET", "/correction-notes"), 1);

    let cliente_prod = cliente_hab.con_ambiente_para_pruebas(coral_domain::Ambiente::Produccion);
    let prod_primera = cliente_prod
        .consultar_motivos_correccion(Some(4))
        .await
        .expect("produccion primera");
    assert_eq!(prod_primera.len(), 1);
    assert_eq!(prod_primera[0].description, "Prod ND");
    assert_eq!(mock.llamadas("GET", "/correction-notes"), 2);

    let prod_segunda = cliente_prod
        .consultar_motivos_correccion(None)
        .await
        .expect("produccion desde cache");
    assert_eq!(prod_segunda.len(), 1);
    assert_eq!(mock.llamadas("GET", "/correction-notes"), 2);
}

#[tokio::test]
async fn motivos_correccion_mapea_errores_y_no_los_cachea() {
    let logs = captura_global();
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);

    mock.responder(
        "GET",
        "/correction-notes",
        Respuesta::estado(429, "{}").con_cabecera("Retry-After", "37"),
    );
    let err_429 = cliente
        .consultar_motivos_correccion(None)
        .await
        .expect_err("429");
    assert!(matches!(
        err_429,
        ErrorProveedor::Limite {
            retry_after_secs: Some(37)
        }
    ));

    mock.responder("GET", "/correction-notes", Respuesta::estado(500, "{}"));
    assert!(matches!(
        cliente.consultar_motivos_correccion(None).await,
        Err(ErrorProveedor::NoDisponible)
    ));

    mock.responder("GET", "/correction-notes", Respuesta::estado(503, "{}"));
    assert!(matches!(
        cliente.consultar_motivos_correccion(None).await,
        Err(ErrorProveedor::NoDisponible)
    ));

    mock.responder("GET", "/correction-notes", Respuesta::estado(401, "{}"));
    assert!(matches!(
        cliente.consultar_motivos_correccion(None).await,
        Err(ErrorProveedor::TokenInvalido)
    ));

    mock.responder("GET", "/correction-notes", Respuesta::estado(403, "{}"));
    assert!(matches!(
        cliente.consultar_motivos_correccion(None).await,
        Err(ErrorProveedor::TokenInvalido)
    ));

    mock.responder("GET", "/correction-notes", Respuesta::ok("no-es-json"));
    assert!(matches!(
        cliente.consultar_motivos_correccion(None).await,
        Err(ErrorProveedor::RespuestaInvalida)
    ));

    mock.responder(
        "GET",
        "/correction-notes",
        Respuesta::ok(r#"{"success":true,"dataRecords":{}}"#),
    );
    assert!(matches!(
        cliente.consultar_motivos_correccion(None).await,
        Err(ErrorProveedor::RespuestaInvalida)
    ));

    mock.responder(
        "GET",
        "/correction-notes",
        Respuesta::ok(r#"{"success":true,"dataRecords":{"data":[{"id":1,"document_id":5}]}}"#),
    );
    assert!(matches!(
        cliente.consultar_motivos_correccion(None).await,
        Err(ErrorProveedor::RespuestaInvalida)
    ));

    let limite_excedido = 1024 * 1024 + 1;
    let marca_secreta = "SECRETO_MOTIVOS_EXCESIVO_991";
    let descripcion_larga = format!("{marca_secreta}-{}", "x".repeat(limite_excedido));
    let cuerpo_excesivo = json!({
        "success": true,
        "dataRecords": {
            "data": [{
                "id": 1,
                "document_id": 5,
                "code": "1",
                "description": descripcion_larga
            }]
        }
    })
    .to_string();
    serde_json::from_str::<Value>(&cuerpo_excesivo).expect("catalogo excesivo json valido");
    assert!(cuerpo_excesivo.len() > 1024 * 1024);
    mock.responder("GET", "/correction-notes", Respuesta::ok(&cuerpo_excesivo));
    assert!(matches!(
        cliente.consultar_motivos_correccion(None).await,
        Err(ErrorProveedor::RespuestaInvalida)
    ));

    let marca_chunked = "SECRETO_MOTIVOS_CHUNKED_992";
    let descripcion_chunked = format!("{marca_chunked}-{}", "y".repeat(limite_excedido));
    let cuerpo_chunked = json!({
        "success": true,
        "dataRecords": {
            "data": [{
                "id": 2,
                "document_id": 5,
                "code": "2",
                "description": descripcion_chunked
            }]
        }
    })
    .to_string();
    serde_json::from_str::<Value>(&cuerpo_chunked).expect("catalogo chunked json valido");
    assert!(cuerpo_chunked.len() > 1024 * 1024);
    let chunks: Vec<Vec<u8>> = cuerpo_chunked
        .as_bytes()
        .chunks(256 * 1024)
        .map(Vec::from)
        .collect();
    mock.responder(
        "GET",
        "/correction-notes",
        Respuesta::ok("").con_chunked(chunks),
    );
    assert!(matches!(
        cliente.consultar_motivos_correccion(None).await,
        Err(ErrorProveedor::RespuestaInvalida)
    ));

    mock.responder(
        "GET",
        "/correction-notes",
        Respuesta::ok(&catalogo_motivos_correccion_completo()),
    );
    let recuperado = cliente
        .consultar_motivos_correccion(Some(5))
        .await
        .expect("recupera tras errores no cacheados");
    assert_eq!(recuperado.len(), 1);
    assert_eq!(mock.llamadas("GET", "/correction-notes"), 11);

    let texto_logs = logs.texto();
    assert_sin_token(&texto_logs);
    assert!(!texto_logs.contains(marca_secreta));
    assert!(!texto_logs.contains(marca_chunked));
}

#[tokio::test]
async fn motivos_correccion_cache_compartida_aisla_por_base_url_en_mismo_ambiente() {
    let mock_a = MockMatias::iniciar().await;
    let mock_b = MockMatias::iniciar().await;
    let cache = Arc::new(tokio::sync::Mutex::new(CacheCatalogosMatias::default()));
    let empresa_id = Uuid::new_v4();

    let cliente_a = mock_a.cliente_con_cache(
        empresa_id,
        coral_domain::Ambiente::Produccion,
        cache.clone(),
    );
    let cliente_b = mock_b.cliente_con_cache(empresa_id, coral_domain::Ambiente::Produccion, cache);

    mock_a.responder(
        "GET",
        "/correction-notes",
        Respuesta::ok(
            r#"{"success":true,"dataRecords":{"data":[{"id":1,"document_id":5,"code":"1","description":"Catalogo A"}]}}"#,
        ),
    );
    mock_b.responder(
        "GET",
        "/correction-notes",
        Respuesta::ok(
            r#"{"success":true,"dataRecords":{"data":[{"id":2,"document_id":5,"code":"2","description":"Catalogo B"}]}}"#,
        ),
    );

    let primero_a = cliente_a
        .consultar_motivos_correccion(Some(5))
        .await
        .expect("consulta servidor A");
    assert_eq!(primero_a.len(), 1);
    assert_eq!(primero_a[0].description, "Catalogo A");
    assert_eq!(mock_a.llamadas("GET", "/correction-notes"), 1);
    assert_eq!(mock_b.llamadas("GET", "/correction-notes"), 0);

    let primero_b = cliente_b
        .consultar_motivos_correccion(Some(5))
        .await
        .expect("consulta servidor B");
    assert_eq!(primero_b.len(), 1);
    assert_eq!(primero_b[0].description, "Catalogo B");
    assert_eq!(mock_a.llamadas("GET", "/correction-notes"), 1);
    assert_eq!(mock_b.llamadas("GET", "/correction-notes"), 1);

    let segundo_a = cliente_a
        .consultar_motivos_correccion(None)
        .await
        .expect("cache servidor A");
    let segundo_b = cliente_b
        .consultar_motivos_correccion(None)
        .await
        .expect("cache servidor B");
    assert_eq!(segundo_a[0].description, "Catalogo A");
    assert_eq!(segundo_b[0].description, "Catalogo B");
    assert_eq!(mock_a.llamadas("GET", "/correction-notes"), 1);
    assert_eq!(mock_b.llamadas("GET", "/correction-notes"), 1);
}

#[tokio::test]
async fn motivos_correccion_caches_distintas_no_interfieren() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cache_1 = Arc::new(tokio::sync::Mutex::new(CacheCatalogosMatias::default()));
    let cache_2 = Arc::new(tokio::sync::Mutex::new(CacheCatalogosMatias::default()));

    let cliente_1 = mock.cliente_con_cache(empresa_id, coral_domain::Ambiente::Produccion, cache_1);
    let cliente_2 = mock.cliente_con_cache(empresa_id, coral_domain::Ambiente::Produccion, cache_2);

    mock.responder(
        "GET",
        "/correction-notes",
        Respuesta::ok(
            r#"{"success":true,"dataRecords":{"data":[{"id":10,"document_id":5,"code":"1","description":"Cache 1"}]}}"#,
        ),
    );
    mock.responder(
        "GET",
        "/correction-notes",
        Respuesta::ok(
            r#"{"success":true,"dataRecords":{"data":[{"id":20,"document_id":5,"code":"2","description":"Cache 2"}]}}"#,
        ),
    );

    let res_1 = cliente_1
        .consultar_motivos_correccion(None)
        .await
        .expect("cliente 1");
    let res_2 = cliente_2
        .consultar_motivos_correccion(None)
        .await
        .expect("cliente 2");
    assert_eq!(res_1[0].description, "Cache 1");
    assert_eq!(res_2[0].description, "Cache 2");
    assert_eq!(mock.llamadas("GET", "/correction-notes"), 2);

    let res_1_cache = cliente_1
        .consultar_motivos_correccion(None)
        .await
        .expect("cliente 1 cache");
    let res_2_cache = cliente_2
        .consultar_motivos_correccion(None)
        .await
        .expect("cliente 2 cache");
    assert_eq!(res_1_cache[0].description, "Cache 1");
    assert_eq!(res_2_cache[0].description, "Cache 2");
    assert_eq!(mock.llamadas("GET", "/correction-notes"), 2);
}

#[tokio::test]
async fn nota_credito_emision_autorizada_y_cuerpo_tipo_5() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let nota_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    preparar_catalogos(&mock);
    mock.responder(
        "POST",
        RUTA_EMISION_NC,
        Respuesta::ok(&emision_autorizada("NC101", "CUDE-NC-999", "ref-nc-1")),
    );
    let solicitud = solicitud_nota_credito_ejemplo(nota_id, empresa_id, "19", "NC");
    assert_sin_token(&format!("{solicitud:?}"));
    let preparada = cliente
        .preparar_emision_nota_credito(&solicitud)
        .await
        .expect("preparar nota crédito");
    assert_sin_token(&format!("{preparada:?}"));
    let resultado = cliente.emitir(&preparada).await;
    match resultado {
        ResultadoEmision::Autorizada(d) => {
            assert_eq!(d.numero.as_deref(), Some("NC101"));
            assert_eq!(d.cufe.as_deref(), Some("CUDE-NC-999"));
            assert_eq!(d.referencia_proveedor.as_deref(), Some("ref-nc-1"));
        }
        otro => panic!("esperaba autorizada, recibió: {otro:?}"),
    }
    assert_eq!(mock.llamadas("POST", RUTA_EMISION_NC), 1);
    assert_eq!(mock.llamadas("POST", RUTA_EMISION), 0);
    let posts = mock.peticiones_de("POST", RUTA_EMISION_NC);
    assert_eq!(posts.len(), 1);
    let cuerpo = json_del_cuerpo(&posts[0].cuerpo);
    assert_eq!(cuerpo["type_document_id"], 5);
    assert_eq!(cuerpo["operation_type_id"], 12);
    assert_eq!(cuerpo["uuid"], nota_id.to_string());
    assert_eq!(cuerpo["resolution_number"], "18760000001");
    assert_eq!(cuerpo["prefix"], "NC");
    assert!(cuerpo.get("document_number").is_none());
    assert!(cuerpo.get("client_uuid").is_none());
    assert_eq!(cuerpo["billing_reference"]["number"], "SETT900");
    assert_eq!(cuerpo["billing_reference"]["date"], "2026-03-01");
    assert_eq!(cuerpo["billing_reference"]["uuid"], "CUFE-ORIG-123");
    assert_eq!(cuerpo["discrepancy_response"]["reference_id"], "SETT900");
    assert_eq!(cuerpo["discrepancy_response"]["response_id"], "2");
    assert_eq!(cuerpo["notes"], "Anulación por error en factura");
    assert_eq!(cuerpo["customer"]["company_name"], "Nombre Cliente Secreto");
    assert_eq!(cuerpo["customer"]["dni"], "900111222");
    assert_eq!(cuerpo["lines"].as_array().unwrap().len(), 1);
    assert_eq!(cuerpo["lines"][0]["line_extension_amount"], "100.00");
    assert!(cuerpo["tax_totals"].is_array());
    assert_eq!(cuerpo["tax_totals"].as_array().unwrap().len(), 1);
    assert_eq!(cuerpo["tax_totals"][0]["tax_id"], "1");
    assert_eq!(
        cuerpo["tax_totals"][0]["tax_amount"]
            .as_number()
            .expect("tax_amount numero")
            .to_string()
            .parse::<Decimal>()
            .expect("tax_amount decimal"),
        Decimal::new(19, 0)
    );
    assert_eq!(
        cuerpo["tax_totals"][0]["taxable_amount"]
            .as_number()
            .expect("taxable_amount numero")
            .to_string()
            .parse::<Decimal>()
            .expect("taxable_amount decimal"),
        Decimal::new(100, 0)
    );
    assert_eq!(
        cuerpo["tax_totals"][0]["percent"]
            .as_number()
            .expect("percent numero")
            .to_string()
            .parse::<Decimal>()
            .expect("percent decimal"),
        Decimal::new(19, 0)
    );
    assert_eq!(cuerpo["payments"][0]["value_paid"], "119.00");
    assert_eq!(
        cuerpo["legal_monetary_totals"]["line_extension_amount"],
        "100.00"
    );
    assert_eq!(
        cuerpo["legal_monetary_totals"]["tax_exclusive_amount"],
        "100.00"
    );
    assert_eq!(
        cuerpo["legal_monetary_totals"]["tax_inclusive_amount"],
        "119.00"
    );
    assert_eq!(cuerpo["legal_monetary_totals"]["payable_amount"], "119.00");
}

#[tokio::test]
async fn nota_credito_omite_prefix_cuando_vacio_y_usa_notas_borrador() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let nota_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    preparar_catalogos(&mock);
    mock.responder(
        "POST",
        RUTA_EMISION_NC,
        Respuesta::ok(&emision_autorizada("102", "CUDE-NC-102", "ref-nc-2")),
    );
    let mut solicitud = solicitud_nota_credito_ejemplo(nota_id, empresa_id, "19", "   ");
    solicitud.observaciones = None;
    let preparada = cliente
        .preparar_emision_nota_credito(&solicitud)
        .await
        .expect("preparar nota crédito sin prefijo");
    let resultado = cliente.emitir(&preparada).await;
    assert!(matches!(resultado, ResultadoEmision::Autorizada(_)));
    let posts = mock.peticiones_de("POST", RUTA_EMISION_NC);
    let cuerpo = json_del_cuerpo(&posts[0].cuerpo);
    assert!(cuerpo.get("prefix").is_none());
    assert_eq!(cuerpo["notes"], "Nota desde borrador");
}

#[tokio::test]
async fn nota_credito_omite_tax_totals_cuando_todas_las_lineas_son_exentas() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let nota_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    preparar_catalogos(&mock);
    mock.responder(
        "POST",
        RUTA_EMISION_NC,
        Respuesta::ok(&emision_autorizada("NC103", "CUDE-NC-103", "ref-nc-3")),
    );
    let solicitud = solicitud_nota_credito_ejemplo(nota_id, empresa_id, "0", "NC");
    let preparada = cliente
        .preparar_emision_nota_credito(&solicitud)
        .await
        .expect("preparar nota crédito exenta");
    let resultado = cliente.emitir(&preparada).await;
    assert!(matches!(resultado, ResultadoEmision::Autorizada(_)));
    let posts = mock.peticiones_de("POST", RUTA_EMISION_NC);
    let cuerpo = json_del_cuerpo(&posts[0].cuerpo);
    assert!(cuerpo.get("tax_totals").is_none());
    assert_eq!(
        cuerpo["legal_monetary_totals"]["tax_exclusive_amount"],
        "0.00"
    );
    assert_eq!(cuerpo["legal_monetary_totals"]["payable_amount"], "100.00");
}

#[tokio::test]
async fn nota_credito_reenvio_usa_patch_credit_notes_con_envio_anterior() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let nota_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    preparar_catalogos(&mock);
    let envio = "envio-nc-previo-99";
    let ruta_patch = format!("/auto-increment/credit-notes/{envio}");
    mock.responder(
        "PATCH",
        &ruta_patch,
        Respuesta::ok(&emision_autorizada("NC104", "CUDE-NC-104", envio)),
    );
    let mut solicitud = solicitud_nota_credito_ejemplo(nota_id, empresa_id, "19", "NC");
    solicitud.envio_anterior = Some(envio.to_owned());
    let preparada = cliente
        .preparar_emision_nota_credito(&solicitud)
        .await
        .expect("preparar reenvío nota crédito");
    let resultado = cliente.emitir(&preparada).await;
    match resultado {
        ResultadoEmision::Autorizada(d) => {
            assert_eq!(d.numero.as_deref(), Some("NC104"));
            assert_eq!(d.cufe.as_deref(), Some("CUDE-NC-104"));
        }
        otro => panic!("esperaba autorizada en PATCH, recibió: {otro:?}"),
    }
    assert_eq!(mock.llamadas("PATCH", &ruta_patch), 1);
    assert_eq!(mock.llamadas("POST", RUTA_EMISION_NC), 0);
}

#[tokio::test]
async fn nota_credito_errores_validacion_422_y_desconocida_500_409() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    preparar_catalogos(&mock);

    mock.responder(
        "POST",
        RUTA_EMISION_NC,
        Respuesta::estado(
            422,
            r#"{"message":"inválido","errors":{"billing_reference":["requerido"]}}"#,
        ),
    );
    let sol_422 = solicitud_nota_credito_ejemplo(Uuid::new_v4(), empresa_id, "19", "NC");
    let prep_422 = cliente
        .preparar_emision_nota_credito(&sol_422)
        .await
        .expect("preparar 422");
    assert_eq!(
        cliente.emitir(&prep_422).await,
        ResultadoEmision::ErrorValidacion {
            errores: vec!["billing_reference: requerido".to_owned()]
        }
    );

    mock.responder(
        "POST",
        RUTA_EMISION_NC,
        Respuesta::estado(500, r#"{"message":"error interno"}"#),
    );
    let sol_500 = solicitud_nota_credito_ejemplo(Uuid::new_v4(), empresa_id, "19", "NC");
    let prep_500 = cliente
        .preparar_emision_nota_credito(&sol_500)
        .await
        .expect("preparar 500");
    assert!(matches!(
        cliente.emitir(&prep_500).await,
        ResultadoEmision::Desconocida { .. }
    ));

    mock.responder(
        "POST",
        RUTA_EMISION_NC,
        Respuesta::estado(409, r#"{"message":"conflicto"}"#),
    );
    let sol_409 = solicitud_nota_credito_ejemplo(Uuid::new_v4(), empresa_id, "19", "NC");
    let prep_409 = cliente
        .preparar_emision_nota_credito(&sol_409)
        .await
        .expect("preparar 409");
    assert!(matches!(
        cliente.emitir(&prep_409).await,
        ResultadoEmision::Desconocida { .. }
    ));

    let envio_inexistente = "envio-nc-404";
    mock.responder(
        "PATCH",
        &format!("/auto-increment/credit-notes/{envio_inexistente}"),
        Respuesta::estado(404, r#"{"message":"no encontrado"}"#),
    );
    let mut sol_patch_404 = solicitud_nota_credito_ejemplo(Uuid::new_v4(), empresa_id, "19", "NC");
    sol_patch_404.envio_anterior = Some(envio_inexistente.to_owned());
    let prep_patch_404 = cliente
        .preparar_emision_nota_credito(&sol_patch_404)
        .await
        .expect("preparar patch 404");
    assert!(matches!(
        cliente.emitir(&prep_patch_404).await,
        ResultadoEmision::Desconocida { .. }
    ));
}

#[tokio::test]
async fn nota_credito_rechaza_referencia_o_motivo_invalido_en_preparar() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    preparar_catalogos(&mock);

    let mut sin_cufe = solicitud_nota_credito_ejemplo(Uuid::new_v4(), empresa_id, "19", "NC");
    sin_cufe.referencia_factura.cufe = "   ".to_owned();
    assert!(matches!(
        cliente.preparar_emision_nota_credito(&sin_cufe).await,
        Err(ErrorProveedor::ConfiguracionIncompleta(_))
    ));

    let mut sin_motivo = solicitud_nota_credito_ejemplo(Uuid::new_v4(), empresa_id, "19", "NC");
    sin_motivo.motivo_correccion_id = "  ".to_owned();
    assert!(matches!(
        cliente.preparar_emision_nota_credito(&sin_motivo).await,
        Err(ErrorProveedor::ConfiguracionIncompleta(_))
    ));
    assert_eq!(mock.llamadas("POST", RUTA_EMISION_NC), 0);
}

#[tokio::test]
async fn nota_debito_emision_autorizada_y_cuerpo_tipo_4() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let nota_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    preparar_catalogos(&mock);
    mock.responder(
        "POST",
        RUTA_EMISION_ND,
        Respuesta::ok(&emision_autorizada("ND101", "CUDE-ND-999", "ref-nd-1")),
    );
    let solicitud = solicitud_nota_debito_ejemplo(nota_id, empresa_id, "19", "ND");
    assert_sin_token(&format!("{solicitud:?}"));
    let preparada = cliente
        .preparar_emision_nota_debito(&solicitud)
        .await
        .expect("preparar nota débito");
    assert_sin_token(&format!("{preparada:?}"));
    let resultado = cliente.emitir(&preparada).await;
    match resultado {
        ResultadoEmision::Autorizada(d) => {
            assert_eq!(d.numero.as_deref(), Some("ND101"));
            assert_eq!(d.cufe.as_deref(), Some("CUDE-ND-999"));
            assert_eq!(d.referencia_proveedor.as_deref(), Some("ref-nd-1"));
        }
        otro => panic!("esperaba autorizada, recibió: {otro:?}"),
    }
    assert_eq!(mock.llamadas("POST", RUTA_EMISION_ND), 1);
    assert_eq!(mock.llamadas("POST", RUTA_EMISION), 0);
    assert_eq!(mock.llamadas("POST", RUTA_EMISION_NC), 0);
    let posts = mock.peticiones_de("POST", RUTA_EMISION_ND);
    assert_eq!(posts.len(), 1);
    let cuerpo = json_del_cuerpo(&posts[0].cuerpo);
    assert_eq!(cuerpo["type_document_id"], 4);
    assert_eq!(cuerpo["operation_type_id"], 14);
    assert_eq!(cuerpo["uuid"], nota_id.to_string());
    assert_eq!(cuerpo["resolution_number"], "18760000002");
    assert_eq!(cuerpo["prefix"], "ND");
    assert!(cuerpo.get("document_number").is_none());
    assert!(cuerpo.get("client_uuid").is_none());
    assert_eq!(cuerpo["billing_reference"]["number"], "SETT900");
    assert_eq!(cuerpo["billing_reference"]["date"], "2026-03-01");
    assert_eq!(cuerpo["billing_reference"]["uuid"], "CUFE-ORIG-123");
    assert_eq!(cuerpo["discrepancy_response"]["reference_id"], "SETT900");
    assert_eq!(cuerpo["discrepancy_response"]["response_id"], "1");
    assert_eq!(cuerpo["notes"], "Cobro de intereses por mora");
    assert_eq!(cuerpo["customer"]["company_name"], "Nombre Cliente Secreto");
    assert_eq!(cuerpo["customer"]["dni"], "900111222");
    assert_eq!(cuerpo["lines"].as_array().unwrap().len(), 1);
    assert_eq!(cuerpo["lines"][0]["line_extension_amount"], "100.00");
    assert!(cuerpo["tax_totals"].is_array());
    assert_eq!(cuerpo["tax_totals"].as_array().unwrap().len(), 1);
    assert_eq!(cuerpo["tax_totals"][0]["tax_id"], "1");
    assert_eq!(
        cuerpo["tax_totals"][0]["tax_amount"]
            .as_number()
            .expect("tax_amount numero")
            .to_string()
            .parse::<Decimal>()
            .expect("tax_amount decimal"),
        Decimal::new(19, 0)
    );
    assert_eq!(
        cuerpo["tax_totals"][0]["taxable_amount"]
            .as_number()
            .expect("taxable_amount numero")
            .to_string()
            .parse::<Decimal>()
            .expect("taxable_amount decimal"),
        Decimal::new(100, 0)
    );
    assert_eq!(
        cuerpo["legal_monetary_totals"]["line_extension_amount"],
        "100.00"
    );
    assert_eq!(
        cuerpo["legal_monetary_totals"]["tax_inclusive_amount"],
        "119.00"
    );
    assert_eq!(cuerpo["legal_monetary_totals"]["payable_amount"], "119.00");
}

#[tokio::test]
async fn nota_debito_sin_iva_omite_tax_totals() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let nota_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    preparar_catalogos(&mock);
    mock.responder(
        "POST",
        RUTA_EMISION_ND,
        Respuesta::ok(&emision_autorizada("ND102", "CUDE-ND-102", "ref-nd-2")),
    );
    let solicitud = solicitud_nota_debito_ejemplo(nota_id, empresa_id, "0", "ND");
    let preparada = cliente
        .preparar_emision_nota_debito(&solicitud)
        .await
        .expect("preparar nota débito sin iva");
    let resultado = cliente.emitir(&preparada).await;
    assert!(matches!(resultado, ResultadoEmision::Autorizada(_)));
    let posts = mock.peticiones_de("POST", RUTA_EMISION_ND);
    assert_eq!(posts.len(), 1);
    let cuerpo = json_del_cuerpo(&posts[0].cuerpo);
    assert!(cuerpo.get("tax_totals").is_none());
    assert_eq!(cuerpo["legal_monetary_totals"]["payable_amount"], "100.00");
}

#[tokio::test]
async fn nota_debito_reenvio_usa_patch_debit_notes_con_envio_anterior() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let nota_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    preparar_catalogos(&mock);
    let envio = "envio-nd-previo-99";
    let ruta_patch = format!("/auto-increment/debit-notes/{envio}");
    mock.responder(
        "PATCH",
        &ruta_patch,
        Respuesta::ok(&emision_autorizada("ND104", "CUDE-ND-104", envio)),
    );
    let mut solicitud = solicitud_nota_debito_ejemplo(nota_id, empresa_id, "19", "ND");
    solicitud.envio_anterior = Some(envio.to_owned());
    let preparada = cliente
        .preparar_emision_nota_debito(&solicitud)
        .await
        .expect("preparar reenvío nota débito");
    let resultado = cliente.emitir(&preparada).await;
    match resultado {
        ResultadoEmision::Autorizada(d) => {
            assert_eq!(d.numero.as_deref(), Some("ND104"));
            assert_eq!(d.cufe.as_deref(), Some("CUDE-ND-104"));
        }
        otro => panic!("esperaba autorizada en PATCH, recibió: {otro:?}"),
    }
    assert_eq!(mock.llamadas("PATCH", &ruta_patch), 1);
    assert_eq!(mock.llamadas("POST", RUTA_EMISION_ND), 0);
}

#[tokio::test]
async fn nota_debito_errores_validacion_422_y_desconocida_500_409() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    preparar_catalogos(&mock);

    mock.responder(
        "POST",
        RUTA_EMISION_ND,
        Respuesta::estado(
            422,
            r#"{"message":"inválido","errors":{"billing_reference":["requerido"]}}"#,
        ),
    );
    let sol_422 = solicitud_nota_debito_ejemplo(Uuid::new_v4(), empresa_id, "19", "ND");
    let prep_422 = cliente
        .preparar_emision_nota_debito(&sol_422)
        .await
        .expect("preparar 422");
    assert_eq!(
        cliente.emitir(&prep_422).await,
        ResultadoEmision::ErrorValidacion {
            errores: vec!["billing_reference: requerido".to_owned()]
        }
    );

    mock.responder(
        "POST",
        RUTA_EMISION_ND,
        Respuesta::estado(500, r#"{"message":"error interno"}"#),
    );
    let sol_500 = solicitud_nota_debito_ejemplo(Uuid::new_v4(), empresa_id, "19", "ND");
    let prep_500 = cliente
        .preparar_emision_nota_debito(&sol_500)
        .await
        .expect("preparar 500");
    assert!(matches!(
        cliente.emitir(&prep_500).await,
        ResultadoEmision::Desconocida { .. }
    ));

    mock.responder(
        "POST",
        RUTA_EMISION_ND,
        Respuesta::estado(409, r#"{"message":"conflicto"}"#),
    );
    let sol_409 = solicitud_nota_debito_ejemplo(Uuid::new_v4(), empresa_id, "19", "ND");
    let prep_409 = cliente
        .preparar_emision_nota_debito(&sol_409)
        .await
        .expect("preparar 409");
    assert!(matches!(
        cliente.emitir(&prep_409).await,
        ResultadoEmision::Desconocida { .. }
    ));

    let envio_inexistente = "envio-nd-404";
    mock.responder(
        "PATCH",
        &format!("/auto-increment/debit-notes/{envio_inexistente}"),
        Respuesta::estado(404, r#"{"message":"no encontrado"}"#),
    );
    let mut sol_patch_404 = solicitud_nota_debito_ejemplo(Uuid::new_v4(), empresa_id, "19", "ND");
    sol_patch_404.envio_anterior = Some(envio_inexistente.to_owned());
    let prep_patch_404 = cliente
        .preparar_emision_nota_debito(&sol_patch_404)
        .await
        .expect("preparar patch 404");
    assert!(matches!(
        cliente.emitir(&prep_patch_404).await,
        ResultadoEmision::Desconocida { .. }
    ));
}

#[tokio::test]
async fn nota_debito_rechaza_referencia_o_motivo_invalido_en_preparar() {
    let mock = MockMatias::iniciar().await;
    let empresa_id = Uuid::new_v4();
    let cliente = mock.cliente(empresa_id);
    preparar_catalogos(&mock);

    let mut sin_cufe = solicitud_nota_debito_ejemplo(Uuid::new_v4(), empresa_id, "19", "ND");
    sin_cufe.referencia_factura.cufe = "   ".to_owned();
    assert!(matches!(
        cliente.preparar_emision_nota_debito(&sin_cufe).await,
        Err(ErrorProveedor::ConfiguracionIncompleta(_))
    ));

    let mut sin_motivo = solicitud_nota_debito_ejemplo(Uuid::new_v4(), empresa_id, "19", "ND");
    sin_motivo.motivo_correccion_id = "  ".to_owned();
    assert!(matches!(
        cliente.preparar_emision_nota_debito(&sin_motivo).await,
        Err(ErrorProveedor::ConfiguracionIncompleta(_))
    ));
    assert_eq!(mock.llamadas("POST", RUTA_EMISION_ND), 0);
}

#[tokio::test]
async fn regimenes_contables_filtra_activos_usa_cache_y_no_envia_auth_ni_client_uuid() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente_catalogos_publicos(coral_domain::Ambiente::Habilitacion);
    let cuerpo = r#"{
        "success": true,
        "dataRecords": {
            "data": [
                { "code": "48", "description": "Responsable de IVA", "active": 1 },
                { "code": "99", "description": "Inactivo", "active": 0 },
                { "code": 49, "description": "No responsable de IVA", "active": true }
            ]
        }
    }"#;
    mock.responder("GET", "/accounting-regime", Respuesta::ok(cuerpo));

    let primera = cliente
        .consultar_regimenes_contables()
        .await
        .expect("primera consulta de regímenes contables");
    assert_eq!(
        primera,
        vec![
            RegimenContable {
                code: "48".to_owned(),
                description: "Responsable de IVA".to_owned(),
            },
            RegimenContable {
                code: "49".to_owned(),
                description: "No responsable de IVA".to_owned(),
            },
        ]
    );

    let segunda = cliente
        .consultar_regimenes_contables()
        .await
        .expect("segunda consulta desde caché");
    assert_eq!(segunda, primera);
    assert_eq!(mock.llamadas("GET", "/accounting-regime"), 1);

    let peticiones = mock.peticiones_de("GET", "/accounting-regime");
    assert_eq!(peticiones.len(), 1);
    assert!(peticiones[0].autorizacion.is_none());
    assert!(peticiones[0]
        .consulta
        .as_ref()
        .is_none_or(|q| !q.contains("client_uuid")));
}

#[tokio::test]
async fn regimenes_contables_catalogo_vacio_devuelve_vec_vacio_sin_auth() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente_catalogos_publicos(coral_domain::Ambiente::Produccion);
    mock.responder(
        "GET",
        "/accounting-regime",
        Respuesta::ok(r#"{"dataRecords":{"data":[]},"success":true}"#),
    );

    let regimenes = cliente
        .consultar_regimenes_contables()
        .await
        .expect("catálogo vacío válido");
    assert!(regimenes.is_empty());

    let peticiones = mock.peticiones_de("GET", "/accounting-regime");
    assert_eq!(peticiones.len(), 1);
    assert!(peticiones[0].autorizacion.is_none());
    assert!(peticiones[0]
        .consulta
        .as_ref()
        .is_none_or(|q| !q.contains("client_uuid")));
}

#[tokio::test]
async fn regimenes_contables_errores_proveedor_500_429_y_json_invalido_sin_auth() {
    let mock = MockMatias::iniciar().await;
    let cliente = mock.cliente_catalogos_publicos(coral_domain::Ambiente::Habilitacion);

    mock.responder(
        "GET",
        "/accounting-regime",
        Respuesta::estado(500, r#"{"message":"error interno"}"#),
    );
    assert!(matches!(
        cliente.consultar_regimenes_contables().await,
        Err(ErrorProveedor::NoDisponible)
    ));

    mock.responder(
        "GET",
        "/accounting-regime",
        Respuesta::estado(429, r#"{"message":"limite"}"#).con_cabecera("retry-after", "45"),
    );
    assert!(matches!(
        cliente.consultar_regimenes_contables().await,
        Err(ErrorProveedor::Limite {
            retry_after_secs: Some(45)
        })
    ));

    mock.responder(
        "GET",
        "/accounting-regime",
        Respuesta::ok("no-es-json-valido"),
    );
    assert!(matches!(
        cliente.consultar_regimenes_contables().await,
        Err(ErrorProveedor::RespuestaInvalida)
    ));

    let peticiones = mock.peticiones_de("GET", "/accounting-regime");
    assert_eq!(peticiones.len(), 3);
    for peticion in peticiones {
        assert!(peticion.autorizacion.is_none());
        assert!(peticion
            .consulta
            .as_ref()
            .is_none_or(|q| !q.contains("client_uuid")));
    }
}

#[tokio::test]
async fn regimenes_contables_vencidos_se_consultan_de_nuevo_y_no_ocultan_caidas() {
    let mock = MockMatias::iniciar().await;
    let vigencia = std::time::Duration::from_millis(100);
    let espera = vigencia * 2;
    let catalogos = std::sync::Arc::new(tokio::sync::Mutex::new(
        coral_infra::facturacion::matias::CacheCatalogosMatias::con_vigencia_regimenes_para_pruebas(
            vigencia,
        ),
    ));
    let cliente =
        mock.cliente_catalogos_publicos_con_cache(coral_domain::Ambiente::Habilitacion, catalogos);
    let catalogo = |activo_49: u8| {
        Respuesta::ok(&format!(
            r#"{{"success":true,"dataRecords":{{"data":[
                {{"code":"48","description":"IVA","active":1}},
                {{"code":"49","description":"No responsable de IVA","active":{activo_49}}}
            ]}}}}"#
        ))
    };
    let codigos = |regimenes: Vec<RegimenContable>| {
        regimenes
            .into_iter()
            .map(|regimen| regimen.code)
            .collect::<Vec<_>>()
    };

    mock.responder("GET", "/accounting-regime", catalogo(1));
    let inicial = cliente
        .consultar_regimenes_contables()
        .await
        .expect("catálogo inicial");
    assert_eq!(codigos(inicial), ["48", "49"]);

    tokio::time::sleep(espera).await;
    mock.responder("GET", "/accounting-regime", catalogo(0));
    let renovado = cliente
        .consultar_regimenes_contables()
        .await
        .expect("catálogo renovado");
    assert_eq!(codigos(renovado), ["48"]);
    assert_eq!(mock.llamadas("GET", "/accounting-regime"), 2);

    tokio::time::sleep(espera).await;
    mock.responder(
        "GET",
        "/accounting-regime",
        Respuesta::estado(500, r#"{"message":"error interno"}"#),
    );
    assert!(matches!(
        cliente.consultar_regimenes_contables().await,
        Err(ErrorProveedor::NoDisponible)
    ));
    assert_eq!(mock.llamadas("GET", "/accounting-regime"), 3);
}
