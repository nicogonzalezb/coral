mod support;

use std::sync::atomic::Ordering;

use axum::http::{header, StatusCode};
use coral_infra::facturacion::{
    DatosAutorizacion, EstadoInternoDocumento, EstadoRemoto, EstadoValidacionMatias,
    NumeroConsultaEstado, QrDocumento, ResultadoEmision,
};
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
            validation_state: EstadoValidacionMatias::Valid,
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
            validation_state: EstadoValidacionMatias::NotFoundOrRejected,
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
            validation_state: EstadoValidacionMatias::NotFoundOrRejected,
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
            validation_state: EstadoValidacionMatias::NotFoundOrRejected,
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
