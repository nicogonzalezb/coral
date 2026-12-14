mod support;

use std::sync::atomic::Ordering;

use axum::http::{header, StatusCode};
use coral_infra::facturacion::{EstadoRemoto, ResultadoEmision};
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
