mod support;

use std::sync::atomic::Ordering;

use axum::http::{header, StatusCode};
use coral_infra::facturacion::{
    DatosAutorizacion, ErrorProveedor, EstadoDianDocumento, EstadoInternoDocumento, EstadoRemoto,
    EstadoValidacionProveedor, NumeroConsultaEstado, OpcionesDescarga, QrDocumento,
    ResultadoEmision, TipoDocumento, UltimoDocumentoValido,
};
use rust_decimal::Decimal;
use serde_json::Value;
use support::{
    crear_borrador, emitir, emitir_autorizada_sin_cufe, emitir_desconocido, preparar_emision,
    resultado_autorizado_default, EscenarioEmision, CUERPO_NO_ENCONTRADO,
};
use uuid::Uuid;

#[tokio::test]
async fn conciliar_borrador_409() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let resp = conciliar(&e, inv["id"].as_str().unwrap()).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn conciliar_desconocida_sin_registro_sigue_unknown() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let id = factura_desconocida(&e).await;
    let resp = conciliar(&e, &id).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let json: Value = resp.json().await.expect("json");
    assert_eq!(json["status"], "unknown");
}

#[tokio::test]
async fn conciliar_completa_despues_autorizacion_incompleta() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    e.fabrica
        .estado
        .encolar_emitir(emitir_autorizada_sin_cufe());
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;
    e.fabrica
        .estado
        .consultar_colas
        .lock()
        .unwrap()
        .push(Ok(EstadoRemoto::Autorizada(
            resultado_autorizado_default().into_autorizada(),
        )));
    let resp = conciliar(&e, id).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let json: Value = resp.json().await.expect("json");
    assert_eq!(json["status"], "authorized");
}

#[tokio::test]
async fn conciliar_unknown_autorizacion_incompleta_otra_vez_200() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    e.fabrica
        .estado
        .encolar_emitir(emitir_autorizada_sin_cufe());
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;
    e.fabrica
        .estado
        .consultar_colas
        .lock()
        .unwrap()
        .push(Ok(EstadoRemoto::Autorizada(
            coral_infra::facturacion::DatosAutorizacion {
                numero: Some("PARCIAL".to_owned()),
                cufe: None,
                referencia_proveedor: Some("ref-2".to_owned()),
                tiene_pdf: false,
                tiene_xml: false,
                impuestos_reportados_vacios: false,
            },
        )));
    let resp = conciliar(&e, id).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let json: Value = resp.json().await.expect("json");
    assert_eq!(json["status"], "unknown");
}

#[tokio::test]
async fn conciliar_autoriza_y_no_emite() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let id = factura_desconocida(&e).await;
    let emitir_antes = e.fabrica.estado.contadores.emitir.load(Ordering::SeqCst);
    e.fabrica
        .estado
        .consultar_colas
        .lock()
        .unwrap()
        .push(Ok(EstadoRemoto::Autorizada(
            resultado_autorizado_default().into_autorizada(),
        )));
    let resp = conciliar(&e, &id).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let json: Value = resp.json().await.expect("json");
    assert_eq!(json["status"], "authorized");
    assert_eq!(
        e.fabrica.estado.contadores.emitir.load(Ordering::SeqCst),
        emitir_antes
    );
}

#[tokio::test]
async fn documentos_borrador_404() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let resp = doc(&e, inv["id"].as_str().unwrap(), "pdf").await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn documentos_pdf_autorizada_200() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;
    let resp = doc(&e, id, "pdf").await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("application/pdf")
    );
    assert!(resp
        .headers()
        .get(header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .contains("attachment"));
    assert_eq!(resp.headers()[header::CACHE_CONTROL], "private, no-store");
    assert_eq!(resp.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
}

#[tokio::test]
async fn documentos_kind_zip_404() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;
    assert_eq!(doc(&e, id, "zip").await.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn documentos_proveedor_vacio_404() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;
    *e.fabrica.estado.descargar_respuesta.lock().unwrap() = None;
    assert_eq!(doc(&e, id, "pdf").await.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn historial_sin_token_409() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    sqlx::query("DELETE FROM secretos_empresa WHERE empresa_id = $1")
        .bind(e.empresa)
        .execute(&e.admin)
        .await
        .expect("del");
    let resp = historial(&e, "limit=10").await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn historial_limit_51_422() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let resp = historial(&e, "limit=51").await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let json: Value = resp.json().await.expect("json");
    assert_eq!(json["detail"][0]["loc"][1], "limit");
}

#[tokio::test]
async fn historial_fecha_mala_422() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let resp = historial(&e, "start_date=2026-13-40").await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn historial_ok_sin_insertar_facturas() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let antes: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM facturas WHERE empresa_id = $1")
        .bind(e.empresa)
        .fetch_one(&e.admin)
        .await
        .expect("count");
    let resp = historial(&e, "page=1&limit=50").await;
    assert_eq!(resp.status(), StatusCode::OK);
    let json: Value = resp.json().await.expect("json");
    assert_eq!(json["page"], 1);
    assert_eq!(json["limit"], 50);
    assert_eq!(json["total"], 1);
    let despues: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM facturas WHERE empresa_id = $1")
        .bind(e.empresa)
        .fetch_one(&e.admin)
        .await
        .expect("count2");
    assert_eq!(antes.0, despues.0);
}

#[tokio::test]
async fn operaciones_no_miembro_404_sin_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    let rec = conciliar_ext(&e, id).await;
    assert_eq!(rec.status(), StatusCode::NOT_FOUND);
    let doc_ext = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/{}/documents/pdf",
            e.base, e.empresa, id
        ))
        .bearer_auth(&e.token_ext)
        .send()
        .await
        .expect("doc");
    assert_eq!(doc_ext.status(), StatusCode::NOT_FOUND);
    let hist = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/provider-history",
            e.base, e.empresa
        ))
        .bearer_auth(&e.token_ext)
        .send()
        .await
        .expect("hist");
    assert_eq!(hist.status(), StatusCode::NOT_FOUND);
    assert_eq!(hist.text().await.unwrap_or_default(), CUERPO_NO_ENCONTRADO);
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        0
    );
}

trait AutorizadaExtra {
    fn into_autorizada(self) -> coral_infra::facturacion::DatosAutorizacion;
}

impl AutorizadaExtra for ResultadoEmision {
    fn into_autorizada(self) -> coral_infra::facturacion::DatosAutorizacion {
        match self {
            ResultadoEmision::Autorizada(d) => d,
            _ => panic!("no autorizada"),
        }
    }
}

async fn factura_desconocida(e: &EscenarioEmision) -> String {
    e.fabrica.estado.encolar_emitir(emitir_desconocido());
    let inv = crear_borrador(e).await;
    let id = inv["id"].as_str().unwrap().to_owned();
    emitir(e, &id, &Uuid::new_v4().to_string()).await;
    id
}

async fn conciliar_ext(e: &EscenarioEmision, id: &str) -> reqwest::Response {
    e.cliente
        .post(format!(
            "{}/companies/{}/invoices/{}/reconcile",
            e.base, e.empresa, id
        ))
        .bearer_auth(&e.token_ext)
        .json(&serde_json::json!({}))
        .send()
        .await
        .expect("reconcile ext")
}

async fn conciliar(e: &EscenarioEmision, id: &str) -> reqwest::Response {
    e.cliente
        .post(format!(
            "{}/companies/{}/invoices/{}/reconcile",
            e.base, e.empresa, id
        ))
        .bearer_auth(&e.token)
        .json(&serde_json::json!({}))
        .send()
        .await
        .expect("reconcile")
}

async fn doc(e: &EscenarioEmision, id: &str, kind: &str) -> reqwest::Response {
    e.cliente
        .get(format!(
            "{}/companies/{}/invoices/{}/documents/{}",
            e.base, e.empresa, id, kind
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("doc")
}

async fn historial(e: &EscenarioEmision, query: &str) -> reqwest::Response {
    e.cliente
        .get(format!(
            "{}/companies/{}/invoices/provider-history?{}",
            e.base, e.empresa, query
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("hist")
}

#[tokio::test]
async fn conciliar_rechazada_actualiza_estado() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let id = factura_desconocida(&e).await;
    e.fabrica
        .estado
        .consultar_colas
        .lock()
        .unwrap()
        .push(Ok(EstadoRemoto::Rechazada {
            referencia_proveedor: None,
            mensaje: "rechazo remoto".to_owned(),
        }));
    let resp = conciliar(&e, &id).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let json: Value = resp.json().await.expect("json");
    assert_eq!(json["status"], "rejected");
}

#[tokio::test]
async fn conciliar_en_proceso_sin_cambiar_estado() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let id = factura_desconocida(&e).await;
    e.fabrica
        .estado
        .consultar_colas
        .lock()
        .unwrap()
        .push(Ok(EstadoRemoto::EnProceso));
    let resp = conciliar(&e, &id).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let json: Value = resp.json().await.expect("json");
    assert_eq!(json["status"], "unknown");
}

#[tokio::test]
async fn conciliar_doble_autorizacion_concurrente_un_evento_pendiente() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let id = factura_desconocida(&e).await;
    e.fabrica
        .estado
        .consultar_colas
        .lock()
        .unwrap()
        .push(Ok(EstadoRemoto::Autorizada(
            resultado_autorizado_default().into_autorizada(),
        )));
    e.fabrica
        .estado
        .consultar_colas
        .lock()
        .unwrap()
        .push(Ok(EstadoRemoto::Autorizada(
            resultado_autorizado_default().into_autorizada(),
        )));
    let id_a = id.clone();
    let id_b = id.clone();
    let e1 = e.cliente.clone();
    let e2 = e.cliente.clone();
    let base = e.base.clone();
    let emp = e.empresa;
    let tok = e.token.clone();
    let (a, b) = tokio::join!(
        e1.post(format!("{base}/companies/{emp}/invoices/{id_a}/reconcile"))
            .bearer_auth(&tok)
            .json(&serde_json::json!({}))
            .send(),
        e2.post(format!("{base}/companies/{emp}/invoices/{id_b}/reconcile"))
            .bearer_auth(&tok)
            .json(&serde_json::json!({}))
            .send()
    );
    let sa = a.expect("a").status();
    let sb = b.expect("b").status();
    assert_eq!(
        usize::from(sa.is_success()) + usize::from(sb.is_success()),
        1
    );
    assert!(!sa.is_server_error());
    assert!(!sb.is_server_error());
}

#[tokio::test]
async fn documentos_xml_autorizada_200() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;
    *e.fabrica.estado.descargar_respuesta.lock().unwrap() = Some(support::documento_pdf());
    let resp = doc(&e, id, "xml").await;
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn historial_page_cero_y_limit_cero_422() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    assert_eq!(
        historial(&e, "page=0").await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        historial(&e, "limit=0").await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        historial(&e, "limit=abc").await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

async fn estado_proveedor_req(e: &EscenarioEmision, query: &str) -> reqwest::Response {
    e.cliente
        .get(format!(
            "{}/companies/{}/invoices/provider-status?{}",
            e.base, e.empresa, query
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("provider-status")
}

#[tokio::test]
async fn estado_proveedor_ok_con_qr_y_resolucion_por_defecto() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    e.fabrica
        .estado
        .estado_interno_colas
        .lock()
        .unwrap()
        .push(Ok(Some(EstadoInternoDocumento {
            uuid: Some("ship-1".to_owned()),
            document_number: Some("SETT900".to_owned()),
            document_key: Some("CUFE-900".to_owned()),
            is_valid: true,
            validation_state: EstadoValidacionProveedor::Valid,
            type_document_id: Some(7),
            qr: Some(QrDocumento {
                qr_dian: Some("https://dian.example/qr".to_owned()),
                data: Some("base64qr".to_owned()),
                path: None,
                url: None,
            }),
            estado_remoto: EstadoRemoto::Autorizada(DatosAutorizacion {
                numero: Some("SETT900".to_owned()),
                cufe: Some("CUFE-900".to_owned()),
                referencia_proveedor: Some("ship-1".to_owned()),
                tiene_pdf: true,
                tiene_xml: true,
                impuestos_reportados_vacios: false,
            }),
        })));
    let resp = estado_proveedor_req(&e, "consecutive=900&type_document_id=7").await;
    assert_eq!(resp.status(), StatusCode::OK);
    let json: Value = resp.json().await.expect("json");
    assert_eq!(json["document_number"], "SETT900");
    assert_eq!(json["document_key"], "CUFE-900");
    assert_eq!(json["estado"], "autorizada");
    assert_eq!(json["is_valid"], true);
    assert_eq!(json["validation_state"], "VALID");
    assert_eq!(json["type_document_id"], 7);
    assert_eq!(json["qr"]["qr_dian"], "https://dian.example/qr");
    assert_eq!(json["qr"]["data"], "base64qr");

    let consultas = e
        .fabrica
        .estado
        .consultas_estado_interno
        .lock()
        .unwrap()
        .clone();
    assert_eq!(consultas.len(), 1);
    assert_eq!(
        consultas[0].numero,
        NumeroConsultaEstado::consecutivo("SETT", "900")
    );
    assert_eq!(consultas[0].numero.numero_completo(), "SETT900");
    assert_eq!(consultas[0].prefix.as_deref(), Some("SETT"));
    assert_eq!(consultas[0].resolution.as_deref(), Some("18760000001"));
    assert_eq!(consultas[0].type_document_id, Some(7));
}

#[tokio::test]
async fn estado_proveedor_prefijo_numerico_y_numero_prefijado() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let resp_consecutivo = estado_proveedor_req(&e, "consecutive=1234&prefix=12").await;
    assert_eq!(resp_consecutivo.status(), StatusCode::NOT_FOUND);

    let resp_prefijado = estado_proveedor_req(&e, "number=121234&prefix=12").await;
    assert_eq!(resp_prefijado.status(), StatusCode::NOT_FOUND);

    let consultas = e
        .fabrica
        .estado
        .consultas_estado_interno
        .lock()
        .unwrap()
        .clone();
    assert_eq!(consultas.len(), 2);
    assert_eq!(
        consultas[0].numero,
        NumeroConsultaEstado::consecutivo("12", "1234")
    );
    assert_eq!(consultas[0].numero.numero_completo(), "121234");
    assert_eq!(consultas[0].prefix.as_deref(), Some("12"));
    assert_eq!(
        consultas[1].numero,
        NumeroConsultaEstado::prefijado("121234")
    );
    assert_eq!(consultas[1].numero.numero_completo(), "121234");
    assert_eq!(consultas[1].prefix.as_deref(), Some("12"));
}

#[tokio::test]
async fn estado_proveedor_distingue_pendiente_98_de_rechazo_99() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    e.fabrica
        .estado
        .estado_interno_colas
        .lock()
        .unwrap()
        .push(Ok(Some(EstadoInternoDocumento {
            uuid: Some("ship-98".to_owned()),
            document_number: Some("SETT980".to_owned()),
            document_key: None,
            is_valid: false,
            validation_state: EstadoValidacionProveedor::NotFoundOrRejected,
            type_document_id: Some(7),
            qr: None,
            estado_remoto: EstadoRemoto::EnProceso,
        })));
    e.fabrica
        .estado
        .estado_interno_colas
        .lock()
        .unwrap()
        .push(Ok(Some(EstadoInternoDocumento {
            uuid: Some("ship-99".to_owned()),
            document_number: Some("SETT990".to_owned()),
            document_key: None,
            is_valid: false,
            validation_state: EstadoValidacionProveedor::NotFoundOrRejected,
            type_document_id: Some(7),
            qr: None,
            estado_remoto: EstadoRemoto::Rechazada {
                mensaje: "Rechazado por DIAN (código 99)".to_owned(),
                referencia_proveedor: Some("ship-99".to_owned()),
            },
        })));

    let resp_98 = estado_proveedor_req(&e, "number=SETT980").await;
    assert_eq!(resp_98.status(), StatusCode::OK);
    let json_98: Value = resp_98.json().await.expect("json 98");
    assert_eq!(json_98["is_valid"], false);
    assert_eq!(json_98["validation_state"], "NOT_FOUND_OR_REJECTED");
    assert_eq!(json_98["estado"], "en_proceso");

    let resp_99 = estado_proveedor_req(&e, "number=SETT990").await;
    assert_eq!(resp_99.status(), StatusCode::OK);
    let json_99: Value = resp_99.json().await.expect("json 99");
    assert_eq!(json_99["is_valid"], false);
    assert_eq!(json_99["validation_state"], "NOT_FOUND_OR_REJECTED");
    assert_eq!(json_99["estado"], "rechazada");
    assert_ne!(json_98["estado"], json_99["estado"]);
}

#[tokio::test]
async fn estado_proveedor_no_encontrado_404_y_validacion_422() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    assert_eq!(
        estado_proveedor_req(&e, "number=999").await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        estado_proveedor_req(&e, "").await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        estado_proveedor_req(&e, "number=999&type_document_id=0")
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        estado_proveedor_req(&e, "number=SETT999&consecutive=999")
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    sqlx::query(
        "UPDATE empresas SET resolucion_numero = NULL, resolucion_prefijo = NULL WHERE id = $1",
    )
    .bind(e.empresa)
    .execute(&e.admin)
    .await
    .expect("limpiar resolucion");
    assert_eq!(
        estado_proveedor_req(&e, "consecutive=999").await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let cincuenta_utf8 = "á".repeat(50);
    let resp_50 = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/provider-status",
            e.base, e.empresa
        ))
        .query(&[("number", cincuenta_utf8.as_str())])
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("50 chars utf8");
    assert_eq!(resp_50.status(), StatusCode::NOT_FOUND);

    let cincuenta_y_uno_utf8 = "á".repeat(51);
    let resp_51 = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/provider-status",
            e.base, e.empresa
        ))
        .query(&[("number", cincuenta_y_uno_utf8.as_str())])
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("51 chars utf8");
    assert_eq!(resp_51.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn estado_proveedor_rechazo_no_expone_credenciales_en_respuesta_api() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let secreto = "Authorization: Bearer super-secret-token-value-1234567890";
    e.fabrica
        .estado
        .estado_interno_colas
        .lock()
        .unwrap()
        .push(Ok(Some(EstadoInternoDocumento {
            uuid: Some("ship-rej-api".to_owned()),
            document_number: Some("SETT905".to_owned()),
            document_key: None,
            is_valid: false,
            validation_state: EstadoValidacionProveedor::NotFoundOrRejected,
            type_document_id: Some(7),
            qr: None,
            estado_remoto: EstadoRemoto::Rechazada {
                mensaje: secreto.to_owned(),
                referencia_proveedor: Some("ship-rej-api".to_owned()),
            },
        })));
    let resp = estado_proveedor_req(&e, "number=SETT905").await;
    assert_eq!(resp.status(), StatusCode::OK);
    let texto = resp.text().await.expect("texto");
    assert!(!texto.contains(secreto));
    assert!(!texto.contains("super-secret-token-value-1234567890"));
    assert!(!texto.contains("Authorization"));
    let json: Value = serde_json::from_str(&texto).expect("json");
    assert_eq!(json["estado"], "rechazada");
    assert_eq!(json["is_valid"], false);
    assert_eq!(json["validation_state"], "NOT_FOUND_OR_REJECTED");
}

#[tokio::test]
async fn estado_proveedor_no_miembro_404_sin_llamar_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let resp = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/provider-status?number=SETT900",
            e.base, e.empresa
        ))
        .bearer_auth(&e.token_ext)
        .send()
        .await
        .expect("ext");
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    assert_eq!(resp.text().await.unwrap_or_default(), CUERPO_NO_ENCONTRADO);
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        0
    );
}

async fn configurar_produccion(e: &EscenarioEmision) {
    let nit: String =
        sqlx::query_scalar("UPDATE empresas SET ambiente = $1 WHERE id = $2 RETURNING nit")
            .bind(coral_domain::Ambiente::Produccion.como_db())
            .bind(e.empresa)
            .fetch_one(&e.admin)
            .await
            .expect("ambiente produccion");
    *e.fabrica.estado.titular.lock().unwrap() = nit;
}

async fn estado_dian_req(e: &EscenarioEmision, track_id: &str) -> reqwest::Response {
    e.cliente
        .get(format!(
            "{}/companies/{}/invoices/dian-status/{}",
            e.base, e.empresa, track_id
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("estado dian")
}

#[tokio::test]
async fn estado_dian_en_habilitacion_devuelve_409_sin_llamar_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let track = "cufe-sandbox-409";
    e.fabrica
        .estado
        .estado_dian_colas
        .lock()
        .unwrap()
        .push(Ok(Some(EstadoDianDocumento {
            track_id: track.to_owned(),
            xml_document_key: Some(track.to_owned()),
            is_valid: true,
            status_code: Some("00".to_owned()),
            regla_90: false,
            en_transmision: false,
            codigo_proveedor: None,
            estado_remoto: EstadoRemoto::Autorizada(DatosAutorizacion {
                numero: None,
                cufe: Some(track.to_owned()),
                referencia_proveedor: None,
                tiene_pdf: false,
                tiene_xml: false,
                impuestos_reportados_vacios: false,
            }),
        })));

    let resp = estado_dian_req(&e, track).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let texto = resp.text().await.expect("texto");
    assert!(!texto.contains("autorizada"));
    let json: Value = serde_json::from_str(&texto).expect("json");
    assert_eq!(json["code"], "production_required");
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        0
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .consultar_estado_dian
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn estado_dian_error_solo_produccion_del_proveedor_devuelve_409() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    configurar_produccion(&e).await;
    e.fabrica
        .estado
        .estado_dian_colas
        .lock()
        .unwrap()
        .push(Err(ErrorProveedor::SoloProduccion));

    let resp = estado_dian_req(&e, "cufe-toctou-409").await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let json: Value = resp.json().await.expect("json");
    assert_eq!(json["code"], "production_required");
}

#[tokio::test]
async fn estado_dian_exitoso_regla_90_404_409_y_5xx() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    configurar_produccion(&e).await;
    let track = "cufe-prod-200";
    {
        let mut cola = e.fabrica.estado.estado_dian_colas.lock().unwrap();
        cola.push(Ok(Some(EstadoDianDocumento {
            track_id: track.to_owned(),
            xml_document_key: Some(track.to_owned()),
            is_valid: true,
            status_code: Some("00".to_owned()),
            regla_90: false,
            en_transmision: false,
            codigo_proveedor: None,
            estado_remoto: EstadoRemoto::Autorizada(DatosAutorizacion {
                numero: None,
                cufe: Some(track.to_owned()),
                referencia_proveedor: None,
                tiene_pdf: true,
                tiene_xml: true,
                impuestos_reportados_vacios: false,
            }),
        })));
        cola.push(Ok(Some(EstadoDianDocumento {
            track_id: track.to_owned(),
            xml_document_key: Some(track.to_owned()),
            is_valid: false,
            status_code: Some("90".to_owned()),
            regla_90: true,
            en_transmision: false,
            codigo_proveedor: None,
            estado_remoto: EstadoRemoto::EnProceso,
        })));
        cola.push(Ok(None));
        cola.push(Ok(Some(EstadoDianDocumento {
            track_id: track.to_owned(),
            xml_document_key: None,
            is_valid: false,
            status_code: None,
            regla_90: false,
            en_transmision: true,
            codigo_proveedor: Some("DOCUMENT_IN_TRANSMISSION".to_owned()),
            estado_remoto: EstadoRemoto::EnProceso,
        })));
        cola.push(Err(ErrorProveedor::NoDisponible));
    }

    let resp_ok = estado_dian_req(&e, track).await;
    assert_eq!(resp_ok.status(), StatusCode::OK);
    let json_ok: Value = resp_ok.json().await.expect("json ok");
    assert_eq!(json_ok["track_id"], track);
    assert_eq!(json_ok["xml_document_key"], track);
    assert_eq!(json_ok["estado"], "autorizada");
    assert_eq!(json_ok["is_valid"], true);
    assert_eq!(json_ok["status_code"], "00");
    assert_eq!(json_ok["rule_90"], false);
    assert_eq!(json_ok["in_transmission"], false);

    let resp_90 = estado_dian_req(&e, track).await;
    assert_eq!(resp_90.status(), StatusCode::OK);
    let json_90: Value = resp_90.json().await.expect("json 90");
    assert_eq!(json_90["estado"], "en_proceso");
    assert_eq!(json_90["is_valid"], false);
    assert_eq!(json_90["status_code"], "90");
    assert_eq!(json_90["rule_90"], true);
    assert_eq!(json_90["in_transmission"], false);

    let resp_404 = estado_dian_req(&e, track).await;
    assert_eq!(resp_404.status(), StatusCode::NOT_FOUND);

    let resp_409 = estado_dian_req(&e, track).await;
    assert_eq!(resp_409.status(), StatusCode::OK);
    let json_409: Value = resp_409.json().await.expect("json 409");
    assert_eq!(json_409["estado"], "en_proceso");
    assert_eq!(json_409["is_valid"], false);
    assert_eq!(json_409["in_transmission"], true);
    assert_eq!(json_409["provider_code"], "DOCUMENT_IN_TRANSMISSION");

    let resp_5xx = estado_dian_req(&e, track).await;
    assert_eq!(resp_5xx.status(), StatusCode::BAD_GATEWAY);
    let json_5xx: Value = resp_5xx.json().await.expect("json 5xx");
    assert_eq!(json_5xx["code"], "provider_unavailable");

    let resp_invalido = estado_dian_req(&e, "track.invalido").await;
    assert_eq!(resp_invalido.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn estado_dian_429_conserva_retry_after_y_sin_auth_devuelve_401() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    configurar_produccion(&e).await;
    let track = "cufe-prod-429";
    {
        let mut cola = e.fabrica.estado.estado_dian_colas.lock().unwrap();
        cola.push(Err(ErrorProveedor::Limite {
            retry_after_secs: Some(45),
        }));
        cola.push(Err(ErrorProveedor::Limite {
            retry_after_secs: None,
        }));
    }

    let resp_sin_auth = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/dian-status/{}",
            e.base, e.empresa, track
        ))
        .send()
        .await
        .expect("sin auth");
    assert_eq!(resp_sin_auth.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .consultar_estado_dian
            .load(Ordering::SeqCst),
        0
    );

    let resp_429 = estado_dian_req(&e, track).await;
    assert_eq!(resp_429.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        resp_429
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok()),
        Some("45")
    );
    let json_429: Value = resp_429.json().await.expect("json 429");
    assert_eq!(json_429["code"], "provider_rate_limited");

    let resp_429_sin_header = estado_dian_req(&e, track).await;
    assert_eq!(resp_429_sin_header.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(resp_429_sin_header.headers().get("retry-after").is_none());
}

#[tokio::test]
async fn estado_dian_no_miembro_404_sin_llamar_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let resp = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/dian-status/cufe-prod-ext",
            e.base, e.empresa
        ))
        .bearer_auth(&e.token_ext)
        .send()
        .await
        .expect("ext");
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    assert_eq!(resp.text().await.unwrap_or_default(), CUERPO_NO_ENCONTRADO);
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn estado_dian_no_degrada_documento_authorized_en_postgres() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    configurar_produccion(&e).await;
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    let resp_emitir = emitir(&e, id, &Uuid::new_v4().to_string()).await;
    assert_eq!(resp_emitir.status(), StatusCode::ACCEPTED);
    let emitida: Value = resp_emitir.json().await.expect("json emitida");
    assert_eq!(emitida["status"], "authorized");
    let numero = emitida["number"].as_str().unwrap().to_owned();
    let factura_uuid = Uuid::parse_str(id).expect("uuid");
    let cufe: String =
        sqlx::query_scalar("SELECT cufe FROM facturas WHERE id = $1 AND empresa_id = $2")
            .bind(factura_uuid)
            .bind(e.empresa)
            .fetch_one(&e.admin)
            .await
            .expect("cufe inicial");

    {
        let mut cola = e.fabrica.estado.estado_dian_colas.lock().unwrap();
        cola.push(Ok(Some(EstadoDianDocumento {
            track_id: cufe.clone(),
            xml_document_key: Some(cufe.clone()),
            is_valid: false,
            status_code: Some("90".to_owned()),
            regla_90: true,
            en_transmision: false,
            codigo_proveedor: None,
            estado_remoto: EstadoRemoto::EnProceso,
        })));
        cola.push(Ok(None));
        cola.push(Ok(Some(EstadoDianDocumento {
            track_id: cufe.clone(),
            xml_document_key: None,
            is_valid: false,
            status_code: None,
            regla_90: false,
            en_transmision: true,
            codigo_proveedor: Some("DOCUMENT_IN_TRANSMISSION".to_owned()),
            estado_remoto: EstadoRemoto::EnProceso,
        })));
        cola.push(Err(ErrorProveedor::NoDisponible));
    }

    assert_eq!(estado_dian_req(&e, &cufe).await.status(), StatusCode::OK);
    assert_eq!(
        estado_dian_req(&e, &cufe).await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(estado_dian_req(&e, &cufe).await.status(), StatusCode::OK);
    assert_eq!(
        estado_dian_req(&e, &cufe).await.status(),
        StatusCode::BAD_GATEWAY
    );

    let fila: (String, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT estado, cufe, numero FROM facturas WHERE id = $1 AND empresa_id = $2",
    )
    .bind(factura_uuid)
    .bind(e.empresa)
    .fetch_one(&e.admin)
    .await
    .expect("fila factura");
    assert_eq!(fila.0, "authorized");
    assert_eq!(fila.1.as_deref(), Some(cufe.as_str()));
    assert_eq!(fila.2.as_deref(), Some(numero.as_str()));

    let resp_get = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/{}",
            e.base, e.empresa, id
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("get factura");
    assert_eq!(resp_get.status(), StatusCode::OK);
    let actual: Value = resp_get.json().await.expect("json actual");
    assert_eq!(actual["status"], "authorized");
    assert_eq!(actual["number"], numero);
}

async fn ultimo_documento_req(e: &EscenarioEmision, query: &str) -> reqwest::Response {
    e.cliente
        .get(format!(
            "{}/companies/{}/invoices/provider-last?{}",
            e.base, e.empresa, query
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("provider-last")
}

#[tokio::test]
async fn ultimo_documento_ok_con_resolucion_y_con_prefijo() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    {
        let mut cola = e.fabrica.estado.ultimo_documento_colas.lock().unwrap();
        cola.push(Ok(Some(UltimoDocumentoValido {
            uuid: Some("doc-uuid-1".to_owned()),
            document_number: Some("SETT1042".to_owned()),
            prefix: Some("SETT".to_owned()),
            resolution: Some("18760000001".to_owned()),
            document_key: Some("cufe-ultimo-1042".to_owned()),
            invoice_date: Some("2026-04-10".to_owned()),
            is_valid: Some(true),
            status: Some("VALID".to_owned()),
            resend: Some(0),
            total: Some(Decimal::new(1250005, 1)),
        })));
        cola.push(Ok(Some(UltimoDocumentoValido {
            uuid: Some("doc-uuid-2".to_owned()),
            document_number: Some("SETT1043".to_owned()),
            prefix: Some("SETT".to_owned()),
            resolution: Some("18760000001".to_owned()),
            document_key: Some("cufe-ultimo-1043".to_owned()),
            invoice_date: Some("2026-04-11".to_owned()),
            is_valid: Some(true),
            status: Some("VALID".to_owned()),
            resend: Some(1),
            total: Some(Decimal::new(999995, 3)),
        })));
    }

    let resp_res = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/provider-last",
            e.base, e.empresa
        ))
        .query(&[("resolution", "  18760000001  ")])
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("provider-last resolution");
    assert_eq!(resp_res.status(), StatusCode::OK);
    let json_res: Value = resp_res.json().await.expect("json res");
    assert_eq!(json_res["uuid"], "doc-uuid-1");
    assert_eq!(json_res["document_number"], "SETT1042");
    assert_eq!(json_res["prefix"], "SETT");
    assert_eq!(json_res["resolution"], "18760000001");
    assert_eq!(json_res["document_key"], "cufe-ultimo-1042");
    assert_eq!(json_res["invoice_date"], "2026-04-10");
    assert_eq!(json_res["is_valid"], true);
    assert_eq!(json_res["status"], "VALID");
    assert_eq!(json_res["resend"], 0);
    assert_eq!(json_res["total"], "125000.50");

    let resp_pref = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/provider-last",
            e.base, e.empresa
        ))
        .query(&[("resolution", " 18760000001 "), ("prefix", "  SETT  ")])
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("provider-last prefix");
    assert_eq!(resp_pref.status(), StatusCode::OK);
    let json_pref: Value = resp_pref.json().await.expect("json pref");
    assert_eq!(json_pref["document_number"], "SETT1043");
    assert_eq!(json_pref["resend"], 1);
    assert_eq!(json_pref["total"], "1000.00");

    let consultas = e
        .fabrica
        .estado
        .consultas_ultimo_documento
        .lock()
        .unwrap()
        .clone();
    assert_eq!(consultas.len(), 2);
    assert_eq!(consultas[0].resolution, "18760000001");
    assert_eq!(consultas[0].prefix, None);
    assert_eq!(consultas[1].resolution, "18760000001");
    assert_eq!(consultas[1].prefix.as_deref(), Some("SETT"));
}

#[tokio::test]
async fn ultimo_documento_no_encontrado_404() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    e.fabrica
        .estado
        .ultimo_documento_colas
        .lock()
        .unwrap()
        .push(Ok(None));
    let resp = ultimo_documento_req(&e, "resolution=18760000001").await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .consultar_ultimo_documento
            .load(Ordering::SeqCst),
        1
    );
}

#[tokio::test]
async fn ultimo_documento_validacion_422_sin_llamar_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };

    let sin_res = ultimo_documento_req(&e, "").await;
    assert_eq!(sin_res.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let json_sin_res: Value = sin_res.json().await.expect("json sin res");
    assert_eq!(json_sin_res["detail"][0]["loc"][0], "query");
    assert_eq!(json_sin_res["detail"][0]["loc"][1], "resolution");

    let res_vacia = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/provider-last",
            e.base, e.empresa
        ))
        .query(&[("resolution", "   ")])
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("res vacia");
    assert_eq!(res_vacia.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let json_vacia: Value = res_vacia.json().await.expect("json vacia");
    assert_eq!(json_vacia["detail"][0]["loc"][1], "resolution");

    let res_invalida = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/provider-last",
            e.base, e.empresa
        ))
        .query(&[("resolution", "1876/0001")])
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("res invalida");
    assert_eq!(res_invalida.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let json_res_inv: Value = res_invalida.json().await.expect("json res inv");
    assert_eq!(json_res_inv["detail"][0]["loc"][1], "resolution");

    let pref_invalido = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/provider-last",
            e.base, e.empresa
        ))
        .query(&[("resolution", "18760000001"), ("prefix", "SE/TT")])
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("pref invalido");
    assert_eq!(pref_invalido.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let json_pref_inv: Value = pref_invalido.json().await.expect("json pref inv");
    assert_eq!(json_pref_inv["detail"][0]["loc"][0], "query");
    assert_eq!(json_pref_inv["detail"][0]["loc"][1], "prefix");

    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        0
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .consultar_ultimo_documento
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn ultimo_documento_no_miembro_404_sin_llamar_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let urls = [
        format!(
            "{}/companies/{}/invoices/provider-last?resolution=18760000001",
            e.base, e.empresa
        ),
        format!("{}/companies/{}/invoices/provider-last", e.base, e.empresa),
        format!(
            "{}/companies/{}/invoices/provider-last?resolution=18760000001&prefix=SE/TT",
            e.base, e.empresa
        ),
    ];
    for url in urls {
        let resp = e
            .cliente
            .get(url)
            .bearer_auth(&e.token_ext)
            .send()
            .await
            .expect("ext");
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
        assert_eq!(resp.text().await.unwrap_or_default(), CUERPO_NO_ENCONTRADO);
    }
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        0
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .consultar_ultimo_documento
            .load(Ordering::SeqCst),
        0
    );
}

async fn doc_con_query(
    e: &EscenarioEmision,
    id: &str,
    kind: &str,
    query: &str,
) -> reqwest::Response {
    e.cliente
        .get(format!(
            "{}/companies/{}/invoices/{}/documents/{}?{}",
            e.base, e.empresa, id, kind, query
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("doc con query")
}

#[tokio::test]
async fn documentos_pdf_regenerate_false_true_y_defecto_200() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;

    let sin_param = doc(&e, id, "pdf").await;
    assert_eq!(sin_param.status(), StatusCode::OK);
    assert_eq!(
        sin_param
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("application/pdf")
    );

    let con_false = doc_con_query(&e, id, "pdf", "regenerate=false").await;
    assert_eq!(con_false.status(), StatusCode::OK);
    assert_eq!(
        con_false
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("application/pdf")
    );

    let con_true = doc_con_query(&e, id, "pdf", "regenerate=true").await;
    assert_eq!(con_true.status(), StatusCode::OK);
    assert_eq!(
        con_true
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("application/pdf")
    );

    let llamadas = e.fabrica.estado.descargas_documento.lock().unwrap().clone();
    assert_eq!(
        llamadas,
        vec![
            (TipoDocumento::Pdf, OpcionesDescarga { regenerate: false }),
            (TipoDocumento::Pdf, OpcionesDescarga { regenerate: false }),
            (TipoDocumento::Pdf, OpcionesDescarga { regenerate: true }),
        ]
    );
}

#[tokio::test]
async fn documentos_pdf_regenerate_invalido_422_sin_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();

    for query in ["regenerate=invalid", "regenerate=true&regenerate=false"] {
        let resp = doc_con_query(&e, id, "pdf", query).await;
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let json: Value = resp.json().await.expect("json");
        assert_eq!(
            json["detail"][0]["loc"],
            serde_json::json!(["query", "regenerate"])
        );
    }
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        0
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .descargar_documento
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn documentos_xml_regenerate_true_422_sin_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();

    let resp = doc_con_query(&e, id, "xml", "regenerate=true").await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let json: Value = resp.json().await.expect("json");
    assert_eq!(
        json["detail"][0]["loc"],
        serde_json::json!(["query", "regenerate"])
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        0
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .descargar_documento
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn documentos_xml_regenerate_false_200() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;

    let resp = doc_con_query(&e, id, "xml", "regenerate=false").await;
    assert_eq!(resp.status(), StatusCode::OK);

    let llamadas = e.fabrica.estado.descargas_documento.lock().unwrap().clone();
    assert_eq!(
        llamadas,
        vec![(TipoDocumento::Xml, OpcionesDescarga { regenerate: false })]
    );
}

#[tokio::test]
async fn documentos_no_miembro_con_regenerate_404_uniforme_sin_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();

    for (kind, query) in [
        ("pdf", "regenerate=true"),
        ("pdf", "regenerate=invalid"),
        ("pdf", "regenerate=true&regenerate=false"),
        ("xml", "regenerate=true"),
    ] {
        let resp = e
            .cliente
            .get(format!(
                "{}/companies/{}/invoices/{}/documents/{}?{}",
                e.base, e.empresa, id, kind, query
            ))
            .bearer_auth(&e.token_ext)
            .send()
            .await
            .expect("doc ext");
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
        assert_eq!(resp.text().await.unwrap_or_default(), CUERPO_NO_ENCONTRADO);
    }

    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        0
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .descargar_documento
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn documentos_autorizada_sin_cufe_404_sin_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };

    for (numero, cufe) in [("FV-SIN-CUFE-1", ""), ("FV-SIN-CUFE-2", "   ")] {
        let inv = crear_borrador(&e).await;
        let id = inv["id"].as_str().unwrap();
        let factura_uuid = Uuid::parse_str(id).expect("uuid");

        sqlx::query("UPDATE facturas SET estado = 'submitting' WHERE id = $1")
            .bind(factura_uuid)
            .execute(&e.admin)
            .await
            .expect("update submitting");
        sqlx::query(
            "UPDATE facturas SET estado = 'authorized', numero = $2, cufe = $3, tiene_pdf = true WHERE id = $1",
        )
        .bind(factura_uuid)
        .bind(numero)
        .bind(cufe)
        .execute(&e.admin)
        .await
        .expect("update authorized sin cufe");

        let resp = doc_con_query(&e, id, "pdf", "regenerate=true").await;
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        0
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .descargar_documento
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn documentos_attached_xml_y_zip_con_regenerate_200() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;

    *e.fabrica.estado.descargar_respuesta.lock().unwrap() = Some(support::documento_attached_xml());
    let sin_param = doc(&e, id, "attached").await;
    assert_eq!(sin_param.status(), StatusCode::OK);
    assert_eq!(
        sin_param
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("application/xml")
    );
    assert_eq!(
        sin_param
            .headers()
            .get(header::CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok()),
        Some("attachment; filename=\"FV-1-attached.xml\"")
    );
    assert_eq!(
        sin_param.headers()[header::CACHE_CONTROL],
        "private, no-store"
    );
    assert_eq!(
        sin_param.headers()[header::X_CONTENT_TYPE_OPTIONS],
        "nosniff"
    );

    let con_false = doc_con_query(&e, id, "attached", "regenerate=false").await;
    assert_eq!(con_false.status(), StatusCode::OK);
    assert_eq!(
        con_false
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("application/xml")
    );

    *e.fabrica.estado.descargar_respuesta.lock().unwrap() = Some(support::documento_attached_zip());
    let con_true = doc_con_query(&e, id, "attached", "regenerate=true").await;
    assert_eq!(con_true.status(), StatusCode::OK);
    assert_eq!(
        con_true
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("application/zip")
    );
    assert_eq!(
        con_true
            .headers()
            .get(header::CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok()),
        Some("attachment; filename=\"FV-1-attached.zip\"")
    );
    assert_eq!(
        con_true.headers()[header::CACHE_CONTROL],
        "private, no-store"
    );
    assert_eq!(
        con_true.headers()[header::X_CONTENT_TYPE_OPTIONS],
        "nosniff"
    );

    let llamadas = e.fabrica.estado.descargas_documento.lock().unwrap().clone();
    assert_eq!(
        llamadas,
        vec![
            (
                TipoDocumento::Attached,
                OpcionesDescarga { regenerate: false }
            ),
            (
                TipoDocumento::Attached,
                OpcionesDescarga { regenerate: false }
            ),
            (
                TipoDocumento::Attached,
                OpcionesDescarga { regenerate: true }
            ),
        ]
    );
}

#[tokio::test]
async fn documentos_attached_regenerate_invalido_422_sin_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();

    for query in ["regenerate=invalid", "regenerate=true&regenerate=false"] {
        let resp = doc_con_query(&e, id, "attached", query).await;
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let json: Value = resp.json().await.expect("json");
        assert_eq!(
            json["detail"][0]["loc"],
            serde_json::json!(["query", "regenerate"])
        );
    }

    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        0
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .descargar_documento
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn documentos_attached_proveedor_vacio_404() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;
    *e.fabrica.estado.descargar_respuesta.lock().unwrap() = None;

    let resp = doc(&e, id, "attached").await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn documentos_attached_borrador_404_sin_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();

    let resp = doc(&e, id, "attached").await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        0
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .descargar_documento
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn documentos_attached_autorizada_sin_pdf_ni_xml_con_cufe_200() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    let factura_uuid = Uuid::parse_str(id).expect("uuid");

    sqlx::query("UPDATE facturas SET estado = 'submitting' WHERE id = $1")
        .bind(factura_uuid)
        .execute(&e.admin)
        .await
        .expect("update submitting");
    sqlx::query(
        "UPDATE facturas SET estado = 'authorized', numero = 'FV-SOLO-CUFE', cufe = 'cufe-solo-attached', tiene_pdf = false, tiene_xml = false WHERE id = $1",
    )
    .bind(factura_uuid)
    .execute(&e.admin)
    .await
    .expect("update authorized sin pdf ni xml");

    *e.fabrica.estado.descargar_respuesta.lock().unwrap() = Some(support::documento_attached_xml());
    let resp = doc(&e, id, "attached").await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers()
            .get(header::CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok()),
        Some("attachment; filename=\"FV-SOLO-CUFE-attached.xml\"")
    );
}

#[tokio::test]
async fn documentos_attached_autorizada_sin_cufe_404_sin_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };

    for (numero, cufe) in [("FV-ATT-SIN-CUFE-1", ""), ("FV-ATT-SIN-CUFE-2", "   ")] {
        let inv = crear_borrador(&e).await;
        let id = inv["id"].as_str().unwrap();
        let factura_uuid = Uuid::parse_str(id).expect("uuid");

        sqlx::query("UPDATE facturas SET estado = 'submitting' WHERE id = $1")
            .bind(factura_uuid)
            .execute(&e.admin)
            .await
            .expect("update submitting");
        sqlx::query(
            "UPDATE facturas SET estado = 'authorized', numero = $2, cufe = $3, tiene_pdf = true, tiene_xml = true WHERE id = $1",
        )
        .bind(factura_uuid)
        .bind(numero)
        .bind(cufe)
        .execute(&e.admin)
        .await
        .expect("update authorized sin cufe");

        let resp = doc(&e, id, "attached").await;
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        0
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .descargar_documento
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn documentos_attached_no_miembro_404_uniforme_sin_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();

    let urls = [
        format!(
            "{}/companies/{}/invoices/{}/documents/attached",
            e.base, e.empresa, id
        ),
        format!(
            "{}/companies/{}/invoices/{}/documents/attached?regenerate=true",
            e.base, e.empresa, id
        ),
        format!(
            "{}/companies/{}/invoices/{}/documents/attached?regenerate=invalid",
            e.base, e.empresa, id
        ),
        format!(
            "{}/companies/{}/invoices/{}/documents/attached?regenerate=true&regenerate=false",
            e.base, e.empresa, id
        ),
    ];

    for url in urls {
        let resp = e
            .cliente
            .get(url)
            .bearer_auth(&e.token_ext)
            .send()
            .await
            .expect("attached ext");
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
        assert_eq!(resp.text().await.unwrap_or_default(), CUERPO_NO_ENCONTRADO);
    }

    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        0
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .descargar_documento
            .load(Ordering::SeqCst),
        0
    );
}

async fn reenviar_correo_req(
    e: &EscenarioEmision,
    id: &str,
    token: &str,
    body: serde_json::Value,
) -> reqwest::Response {
    e.cliente
        .post(format!(
            "{}/companies/{}/invoices/{}/send-email",
            e.base, e.empresa, id
        ))
        .bearer_auth(token)
        .json(&body)
        .send()
        .await
        .expect("send-email")
}

#[tokio::test]
async fn reenviar_correo_autorizada_200_sanitiza_y_deduplica_para_admin_y_facturador() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;

    let resp_admin = reenviar_correo_req(
        &e,
        id,
        &e.token,
        serde_json::json!({
            "emails": [
                "  Cliente@Ejemplo.CO ",
                "cliente@ejemplo.co",
                "CONTABILIDAD@Ejemplo.co"
            ]
        }),
    )
    .await;
    assert_eq!(resp_admin.status(), StatusCode::OK);
    let json_admin: Value = resp_admin.json().await.expect("json admin");
    assert_eq!(json_admin["sent"], true);
    assert_eq!(json_admin["recipients_count"], 2);

    let resp_facturador = reenviar_correo_req(
        &e,
        id,
        &e.token_facturador,
        serde_json::json!({
            "emails": ["facturacion@ejemplo.co"]
        }),
    )
    .await;
    assert_eq!(resp_facturador.status(), StatusCode::OK);
    let json_facturador: Value = resp_facturador.json().await.expect("json facturador");
    assert_eq!(json_facturador["sent"], true);
    assert_eq!(json_facturador["recipients_count"], 1);

    let envios = e.fabrica.estado.reenvios_correo.lock().unwrap().clone();
    assert_eq!(
        envios,
        vec![
            (
                "cufe-prueba".to_owned(),
                vec![
                    "cliente@ejemplo.co".to_owned(),
                    "contabilidad@ejemplo.co".to_owned(),
                ]
            ),
            (
                "cufe-prueba".to_owned(),
                vec!["facturacion@ejemplo.co".to_owned()]
            ),
        ]
    );
}

#[tokio::test]
async fn reenviar_correo_validacion_422_sin_llamar_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;
    let para_empresa_antes = e
        .fabrica
        .estado
        .contadores
        .para_empresa
        .load(Ordering::SeqCst);

    let casos = [
        serde_json::json!({ "emails": [] }),
        serde_json::json!({ "emails": ["no-es-correo"] }),
        serde_json::json!({ "emails": ["a@b.co"] }),
    ];
    for cuerpo in casos {
        let resp = reenviar_correo_req(&e, id, &e.token, cuerpo).await;
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let json: Value = resp.json().await.expect("json 422");
        assert_eq!(
            json["detail"][0]["loc"],
            serde_json::json!(["body", "emails"])
        );
    }

    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        para_empresa_antes
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .reenviar_correo
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn reenviar_correo_borrador_409_sin_llamar_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();

    let resp = reenviar_correo_req(
        &e,
        id,
        &e.token,
        serde_json::json!({ "emails": ["cliente@ejemplo.co"] }),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let json: Value = resp.json().await.expect("json 409");
    assert_eq!(json["code"], "invoice_not_authorized");

    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        0
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .reenviar_correo
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn reenviar_correo_autorizada_sin_cufe_409_sin_llamar_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    let factura_uuid = Uuid::parse_str(id).expect("uuid");

    sqlx::query("UPDATE facturas SET estado = 'submitting' WHERE id = $1")
        .bind(factura_uuid)
        .execute(&e.admin)
        .await
        .expect("update submitting");
    sqlx::query(
        "UPDATE facturas SET estado = 'authorized', numero = 'FV-SIN-CUFE-EMAIL', cufe = '   ' WHERE id = $1",
    )
    .bind(factura_uuid)
    .execute(&e.admin)
    .await
    .expect("update authorized sin cufe");

    let resp = reenviar_correo_req(
        &e,
        id,
        &e.token,
        serde_json::json!({ "emails": ["cliente@ejemplo.co"] }),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let json: Value = resp.json().await.expect("json 409 cufe");
    assert_eq!(json["code"], "invoice_missing_cufe");
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .reenviar_correo
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn reenviar_correo_no_encontrado_404_proveedor_y_factura_inexistente() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;

    e.fabrica
        .estado
        .reenviar_correo_colas
        .lock()
        .unwrap()
        .push(Ok(None));
    let resp_proveedor = reenviar_correo_req(
        &e,
        id,
        &e.token,
        serde_json::json!({ "emails": ["cliente@ejemplo.co"] }),
    )
    .await;
    assert_eq!(resp_proveedor.status(), StatusCode::NOT_FOUND);

    let inexistente = Uuid::new_v4().to_string();
    let resp_factura = reenviar_correo_req(
        &e,
        &inexistente,
        &e.token,
        serde_json::json!({ "emails": ["cliente@ejemplo.co"] }),
    )
    .await;
    assert_eq!(resp_factura.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .reenviar_correo
            .load(Ordering::SeqCst),
        1
    );
}

#[tokio::test]
async fn reenviar_correo_rechazado_422_sin_filtrar_destinatarios() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;

    e.fabrica
        .estado
        .reenviar_correo_colas
        .lock()
        .unwrap()
        .push(Err(ErrorProveedor::CorreoRechazado));
    let correo = "destinatario.privado@ejemplo.co";
    let resp =
        reenviar_correo_req(&e, id, &e.token, serde_json::json!({ "emails": [correo] })).await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let texto = resp.text().await.expect("texto 422");
    assert!(!texto.contains(correo));
    let json: Value = serde_json::from_str(&texto).expect("json 422");
    assert_eq!(json["code"], "email_recipient_rejected");
}

#[tokio::test]
async fn reenviar_correo_prohibido_403_por_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;

    e.fabrica
        .estado
        .reenviar_correo_colas
        .lock()
        .unwrap()
        .push(Err(ErrorProveedor::Prohibido));
    let resp = reenviar_correo_req(
        &e,
        id,
        &e.token,
        serde_json::json!({ "emails": ["cliente@ejemplo.co"] }),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    let json: Value = resp.json().await.expect("json 403");
    assert_eq!(json["code"], "provider_forbidden");
}

#[tokio::test]
async fn reenviar_correo_no_miembro_404_uniforme_incluso_con_json_invalido_sin_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();

    for cuerpo in [
        "{invalido",
        r#"{"emails":[]}"#,
        r#"{"emails":["cliente@ejemplo.co"]}"#,
    ] {
        let resp = e
            .cliente
            .post(format!(
                "{}/companies/{}/invoices/{}/send-email",
                e.base, e.empresa, id
            ))
            .bearer_auth(&e.token_ext)
            .header(header::CONTENT_TYPE, "application/json")
            .body(cuerpo)
            .send()
            .await
            .expect("send-email ext");
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
        assert_eq!(resp.text().await.unwrap_or_default(), CUERPO_NO_ENCONTRADO);
    }

    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        0
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .reenviar_correo
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn emitir_factura_autorizada_con_otra_clave_409_por_estado_sin_preparar() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    let primera = emitir(&e, id, &Uuid::new_v4().to_string()).await;
    assert_eq!(primera.status(), StatusCode::ACCEPTED);
    let preparadas = e
        .fabrica
        .estado
        .contadores
        .preparar_emision
        .load(Ordering::SeqCst);

    let respuesta = emitir(&e, id, &Uuid::new_v4().to_string()).await;

    assert_eq!(respuesta.status(), StatusCode::CONFLICT);
    let json: Value = respuesta.json().await.expect("json");
    assert_eq!(json["code"], "invalid_state");
    assert_eq!(
        json["detail"],
        "La factura no se puede emitir en su estado actual."
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .preparar_emision
            .load(Ordering::SeqCst),
        preparadas
    );
}

#[tokio::test]
async fn emision_autorizada_persiste_identidad_y_referencia_de_matias() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();

    let respuesta = emitir(&e, id, &Uuid::new_v4().to_string()).await;

    assert_eq!(respuesta.status(), StatusCode::ACCEPTED);
    let fila: (String, String, String, String, bool, bool) = sqlx::query_as(
        "SELECT estado, numero, cufe, referencia_proveedor, tiene_pdf, tiene_xml
         FROM facturas WHERE id = $1::uuid",
    )
    .bind(id)
    .fetch_one(&e.admin)
    .await
    .expect("factura autorizada");
    assert_eq!(
        fila,
        (
            "authorized".to_owned(),
            "FV-1".to_owned(),
            "cufe-prueba".to_owned(),
            "ref-prueba".to_owned(),
            true,
            true,
        )
    );
}
