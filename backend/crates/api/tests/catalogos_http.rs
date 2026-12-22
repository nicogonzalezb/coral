mod support;

use std::sync::atomic::Ordering;

use axum::http::StatusCode;
use coral_infra::facturacion::{ErrorProveedor, MotivoCorreccion};
use serde_json::{json, Value};

use support::{preparar_emision, EscenarioEmision, CUERPO_NO_ENCONTRADO};

async fn consultar_motivos(
    e: &EscenarioEmision,
    token: &str,
    query: Option<&str>,
) -> reqwest::Response {
    let mut url = format!(
        "{}/companies/{}/catalogs/correction-notes",
        e.base, e.empresa
    );
    if let Some(q) = query {
        url.push('?');
        url.push_str(q);
    }
    e.cliente
        .get(url)
        .bearer_auth(token)
        .send()
        .await
        .expect("consultar motivos")
}

#[tokio::test]
async fn motivos_correccion_sin_filtro_200() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    e.fabrica
        .estado
        .motivos_correccion_colas
        .lock()
        .unwrap()
        .push(Ok(vec![
            MotivoCorreccion {
                id: "1".to_owned(),
                document_id: 5,
                code: "1".to_owned(),
                description: "Devolución parcial".to_owned(),
            },
            MotivoCorreccion {
                id: "6".to_owned(),
                document_id: 4,
                code: "1".to_owned(),
                description: "Intereses".to_owned(),
            },
        ]));

    let resp = consultar_motivos(&e, &e.token, None).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let cuerpo: Value = resp.json().await.expect("json");
    assert_eq!(cuerpo["document_id"], Value::Null);
    assert_eq!(
        cuerpo["items"],
        json!([
            {
                "id": "1",
                "document_id": 5,
                "code": "1",
                "description": "Devolución parcial"
            },
            {
                "id": "6",
                "document_id": 4,
                "code": "1",
                "description": "Intereses"
            }
        ])
    );

    let consultas = e
        .fabrica
        .estado
        .consultas_motivos_correccion
        .lock()
        .unwrap()
        .clone();
    assert_eq!(consultas, vec![None]);
}

#[tokio::test]
async fn motivos_correccion_con_filtro_valido_200() {
    let Some(e) = preparar_emision().await else {
        return;
    };

    for doc_id in [5_i64, 4, 94, 15] {
        let query = format!("document_id={doc_id}");
        let resp = consultar_motivos(&e, &e.token_facturador, Some(&query)).await;
        assert_eq!(resp.status(), StatusCode::OK);
        let cuerpo: Value = resp.json().await.expect("json");
        assert_eq!(cuerpo["document_id"], json!(doc_id));
        let items = cuerpo["items"].as_array().expect("items array");
        assert!(!items.is_empty());
        for item in items {
            assert_eq!(item["document_id"], json!(doc_id));
            assert!(item["id"].is_string());
            assert!(item["code"].is_string());
            assert!(item["description"].is_string());
        }
    }

    let consultas = e
        .fabrica
        .estado
        .consultas_motivos_correccion
        .lock()
        .unwrap()
        .clone();
    assert_eq!(consultas, vec![Some(5), Some(4), Some(94), Some(15)]);
}

#[tokio::test]
async fn motivos_correccion_lista_vacia_200() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    e.fabrica
        .estado
        .motivos_correccion_colas
        .lock()
        .unwrap()
        .push(Ok(vec![]));

    let resp = consultar_motivos(&e, &e.token, Some("document_id=5")).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let cuerpo: Value = resp.json().await.expect("json");
    assert_eq!(cuerpo["document_id"], json!(5));
    assert_eq!(cuerpo["items"], json!([]));
}

#[tokio::test]
async fn motivos_correccion_sin_token_401() {
    let Some(e) = preparar_emision().await else {
        return;
    };

    let resp = e
        .cliente
        .get(format!(
            "{}/companies/{}/catalogs/correction-notes",
            e.base, e.empresa
        ))
        .send()
        .await
        .expect("sin token");
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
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
            .consultar_motivos_correccion
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn motivos_correccion_no_miembro_y_uuid_invalido_404_uniforme() {
    let Some(e) = preparar_emision().await else {
        return;
    };

    for query in [
        None,
        Some("document_id=93"),
        Some("document_id=abc"),
        Some("document_id=999"),
        Some("document_id=5&document_id=4"),
    ] {
        let resp = consultar_motivos(&e, &e.token_ext, query).await;
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
        assert_eq!(resp.text().await.unwrap_or_default(), CUERPO_NO_ENCONTRADO);
    }

    for sufijo in ["", "?document_id=93", "?document_id=5&document_id=4"] {
        let resp = e
            .cliente
            .get(format!(
                "{}/companies/no-es-uuid/catalogs/correction-notes{sufijo}",
                e.base
            ))
            .bearer_auth(&e.token)
            .send()
            .await
            .expect("uuid invalido");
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
            .consultar_motivos_correccion
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn motivos_correccion_document_id_invalido_422_sin_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };

    for query in [
        "document_id=93",
        "document_id=0",
        "document_id=-1",
        "document_id=abc",
        "document_id=999",
        "document_id=5&document_id=4",
    ] {
        let resp = consultar_motivos(&e, &e.token, Some(query)).await;
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let cuerpo: Value = resp.json().await.expect("json 422");
        assert_eq!(cuerpo["code"], "validation_failed");
        assert_eq!(cuerpo["detail"][0]["loc"], json!(["query", "document_id"]));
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
            .consultar_motivos_correccion
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn motivos_correccion_errores_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    {
        let mut cola = e.fabrica.estado.motivos_correccion_colas.lock().unwrap();
        cola.push(Err(ErrorProveedor::Limite {
            retry_after_secs: Some(30),
        }));
        cola.push(Err(ErrorProveedor::NoDisponible));
        cola.push(Err(ErrorProveedor::TokenInvalido));
    }

    let resp_429 = consultar_motivos(&e, &e.token, None).await;
    assert_eq!(resp_429.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        resp_429
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok()),
        Some("30")
    );
    let cuerpo_429: Value = resp_429.json().await.expect("json 429");
    assert_eq!(cuerpo_429["code"], "provider_rate_limited");

    let resp_502 = consultar_motivos(&e, &e.token, None).await;
    assert_eq!(resp_502.status(), StatusCode::BAD_GATEWAY);
    let cuerpo_502: Value = resp_502.json().await.expect("json 502");
    assert_eq!(cuerpo_502["code"], "provider_unavailable");

    let resp_409 = consultar_motivos(&e, &e.token, None).await;
    assert_eq!(resp_409.status(), StatusCode::CONFLICT);
    let cuerpo_409: Value = resp_409.json().await.expect("json 409");
    assert_eq!(cuerpo_409["code"], "token_invalid");
}
