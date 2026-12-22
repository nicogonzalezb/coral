mod support;

use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use coral_infra::facturacion::{DatosAutorizacion, EstadoRemoto, ResultadoEmision};
use serde_json::{json, Value};
use support::{
    borrador_ejemplo, crear_borrador, emitir, emitir_desconocido, preparar_emision,
    preparar_emision_con_espera, resultado_rechazado, sembrar_resolucion_nota_debito,
    sembrar_resolucion_nota_debito_con_fechas, EscenarioEmision, CUERPO_NO_ENCONTRADO,
};
use uuid::Uuid;

fn solicitud_nota_debito(
    motivo: &str,
    observaciones: Option<&str>,
    cantidad: &str,
    precio: &str,
    impuesto: &str,
) -> Value {
    json!({
        "correction_reason_id": motivo,
        "observations": observaciones,
        "payload": borrador_ejemplo(cantidad, precio, impuesto)
    })
}

fn resultado_nota_autorizada(numero: &str, cude: &str) -> ResultadoEmision {
    ResultadoEmision::Autorizada(DatosAutorizacion {
        numero: Some(numero.to_owned()),
        cufe: Some(cude.to_owned()),
        referencia_proveedor: Some(format!("envio-{numero}")),
        tiene_pdf: true,
        tiene_xml: true,
        impuestos_reportados_vacios: false,
    })
}

async fn crear_factura_autorizada(e: &EscenarioEmision) -> Value {
    let inv = crear_borrador(e).await;
    let id = inv["id"].as_str().expect("id factura");
    let resp = emitir(e, id, &Uuid::new_v4().to_string()).await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    let cuerpo: Value = resp.json().await.expect("json factura");
    assert_eq!(cuerpo["status"], "authorized");
    cuerpo
}

async fn crear_nd_http(
    e: &EscenarioEmision,
    factura_id: &str,
    cuerpo: &Value,
) -> reqwest::Response {
    e.cliente
        .post(format!(
            "{}/companies/{}/invoices/{}/debit-notes",
            e.base, e.empresa, factura_id
        ))
        .bearer_auth(&e.token)
        .json(cuerpo)
        .send()
        .await
        .expect("crear nota debito")
}

async fn listar_nd_http(e: &EscenarioEmision, factura_id: &str) -> reqwest::Response {
    e.cliente
        .get(format!(
            "{}/companies/{}/invoices/{}/debit-notes",
            e.base, e.empresa, factura_id
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("listar notas debito")
}

async fn obtener_nd_http(e: &EscenarioEmision, nota_id: &str) -> reqwest::Response {
    e.cliente
        .get(format!(
            "{}/companies/{}/debit-notes/{}",
            e.base, e.empresa, nota_id
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("obtener nota debito")
}

async fn editar_nd_http(e: &EscenarioEmision, nota_id: &str, cuerpo: &Value) -> reqwest::Response {
    e.cliente
        .patch(format!(
            "{}/companies/{}/debit-notes/{}",
            e.base, e.empresa, nota_id
        ))
        .bearer_auth(&e.token)
        .json(cuerpo)
        .send()
        .await
        .expect("editar nota debito")
}

async fn emitir_nd_http(e: &EscenarioEmision, nota_id: &str, clave: &str) -> reqwest::Response {
    e.cliente
        .post(format!(
            "{}/companies/{}/debit-notes/{}/issue",
            e.base, e.empresa, nota_id
        ))
        .bearer_auth(&e.token)
        .header("Idempotency-Key", clave)
        .json(&json!({}))
        .send()
        .await
        .expect("emitir nota debito")
}

async fn conciliar_nd_http(e: &EscenarioEmision, nota_id: &str) -> reqwest::Response {
    e.cliente
        .post(format!(
            "{}/companies/{}/debit-notes/{}/reconcile",
            e.base, e.empresa, nota_id
        ))
        .bearer_auth(&e.token)
        .json(&json!({}))
        .send()
        .await
        .expect("conciliar nota debito")
}

async fn liberar_nd_http(
    e: &EscenarioEmision,
    token: &str,
    nota_id: &str,
    motivo: &str,
) -> reqwest::Response {
    e.cliente
        .post(format!(
            "{}/companies/{}/debit-notes/{}/release",
            e.base, e.empresa, nota_id
        ))
        .bearer_auth(token)
        .json(&json!({ "reason": motivo }))
        .send()
        .await
        .expect("liberar nota debito")
}

async fn leer_factura(e: &EscenarioEmision, factura_id: &str) -> Value {
    e.cliente
        .get(format!(
            "{}/companies/{}/invoices/{}",
            e.base, e.empresa, factura_id
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("obtener factura")
        .json()
        .await
        .expect("json factura")
}

async fn updated_at_factura(e: &EscenarioEmision, factura_id: &str) -> DateTime<Utc> {
    sqlx::query_scalar("SELECT updated_at FROM facturas WHERE id = $1::uuid")
        .bind(factura_id)
        .fetch_one(&e.admin)
        .await
        .expect("updated_at factura")
}

async fn eventos_nota_debito(e: &EscenarioEmision, nota_id: &str) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT evento FROM notas_debito_eventos WHERE nota_debito_id = $1::uuid ORDER BY created_at ASC, id ASC",
    )
    .bind(nota_id)
    .fetch_all(&e.admin)
    .await
    .expect("eventos nota debito")
}

#[tokio::test]
async fn ciclo_completo_crear_listar_obtener_editar_emitir_y_factura_intacta() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");
    let factura_antes = leer_factura(&e, factura_id).await;
    let updated_at_antes = updated_at_factura(&e, factura_id).await;

    let lista_vacia: Value = listar_nd_http(&e, factura_id)
        .await
        .json()
        .await
        .expect("json lista");
    assert_eq!(lista_vacia["invoice_total"], "11900.00");
    assert_eq!(lista_vacia["debited_total"], "0.00");
    assert!(lista_vacia.get("available_balance").is_none());
    assert_eq!(lista_vacia["items"].as_array().unwrap().len(), 0);

    let creada_resp = crear_nd_http(
        &e,
        factura_id,
        &solicitud_nota_debito("6", Some("Intereses de mora"), "1", "4000", "19"),
    )
    .await;
    assert_eq!(creada_resp.status(), StatusCode::CREATED);
    let creada: Value = creada_resp.json().await.expect("json creada");
    let nota_id = creada["id"].as_str().expect("nota id");
    assert_eq!(creada["invoice_id"], factura_id);
    assert_eq!(creada["status"], "draft");
    assert_eq!(creada["correction_reason_id"], "6");
    assert_eq!(creada["observations"], "Intereses de mora");
    assert_eq!(creada["totals"]["total"], "4760.00");
    assert!(creada.get("number").is_none());
    assert!(creada.get("cude").is_none());
    assert!(creada.get("issued_at").is_none());

    let obtenida_resp = obtener_nd_http(&e, nota_id).await;
    assert_eq!(obtenida_resp.status(), StatusCode::OK);
    let obtenida: Value = obtenida_resp.json().await.expect("json obtenida");
    assert_eq!(obtenida["id"], nota_id);
    assert_eq!(obtenida["totals"]["total"], "4760.00");

    let editada_resp = editar_nd_http(
        &e,
        nota_id,
        &solicitud_nota_debito("7", Some("Gastos adicionales"), "1", "5000", "19"),
    )
    .await;
    assert_eq!(editada_resp.status(), StatusCode::OK);
    let editada: Value = editada_resp.json().await.expect("json editada");
    assert_eq!(editada["correction_reason_id"], "7");
    assert_eq!(editada["observations"], "Gastos adicionales");
    assert_eq!(editada["totals"]["total"], "5950.00");

    e.fabrica
        .estado
        .encolar_emitir(vec![resultado_nota_autorizada("ND-1", "cude-nd-1")]);
    let emitir_antes = e.fabrica.estado.contadores.emitir.load(Ordering::SeqCst);
    let emitir_resp = emitir_nd_http(&e, nota_id, &Uuid::new_v4().to_string()).await;
    assert_eq!(emitir_resp.status(), StatusCode::ACCEPTED);
    let emitida: Value = emitir_resp.json().await.expect("json emitida");
    assert_eq!(emitida["status"], "authorized");
    assert_eq!(emitida["number"], "ND-1");
    assert_eq!(emitida["cude"], "cude-nd-1");
    assert!(emitida["issued_at"].as_str().is_some());
    assert_eq!(emitida["documents"]["pdf"], true);
    assert_eq!(emitida["documents"]["xml"], true);
    assert_eq!(
        e.fabrica.estado.contadores.emitir.load(Ordering::SeqCst),
        emitir_antes + 1
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .preparar_emision_nota_debito
            .load(Ordering::SeqCst),
        1
    );

    let eventos = eventos_nota_debito(&e, nota_id).await;
    assert!(eventos.iter().any(|ev| ev == "borrador_creado"));
    assert!(eventos.iter().any(|ev| ev == "borrador_actualizado"));
    assert!(eventos.iter().any(|ev| ev == "emision_autorizada"));

    let lista_despues: Value = listar_nd_http(&e, factura_id)
        .await
        .json()
        .await
        .expect("json lista despues");
    assert_eq!(lista_despues["invoice_total"], "11900.00");
    assert_eq!(lista_despues["debited_total"], "5950.00");
    assert_eq!(lista_despues["items"].as_array().unwrap().len(), 1);
    assert_eq!(lista_despues["items"][0]["status"], "authorized");

    let factura_despues = leer_factura(&e, factura_id).await;
    let updated_at_despues = updated_at_factura(&e, factura_id).await;
    assert_eq!(factura_antes, factura_despues);
    assert_eq!(updated_at_antes, updated_at_despues);
}

#[tokio::test]
async fn nota_debito_mayor_al_total_de_factura_se_permite_y_autoriza() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");
    assert_eq!(factura["totals"]["total"], "11900.00");

    let creada_resp = crear_nd_http(
        &e,
        factura_id,
        &solicitud_nota_debito("6", Some("Cargo mayor a factura"), "3", "10000", "19"),
    )
    .await;
    assert_eq!(creada_resp.status(), StatusCode::CREATED);
    let creada: Value = creada_resp.json().await.expect("json creada");
    assert_eq!(creada["totals"]["total"], "35700.00");
    let nota_id = creada["id"].as_str().expect("nota id");

    e.fabrica
        .estado
        .encolar_emitir(vec![resultado_nota_autorizada("ND-MAYOR", "cude-nd-mayor")]);
    let emitir_resp = emitir_nd_http(&e, nota_id, &Uuid::new_v4().to_string()).await;
    assert_eq!(emitir_resp.status(), StatusCode::ACCEPTED);
    let emitida: Value = emitir_resp.json().await.expect("json emitida");
    assert_eq!(emitida["status"], "authorized");
    assert_eq!(emitida["number"], "ND-MAYOR");
    assert_eq!(emitida["cude"], "cude-nd-mayor");

    let lista: Value = listar_nd_http(&e, factura_id)
        .await
        .json()
        .await
        .expect("json lista");
    assert_eq!(lista["invoice_total"], "11900.00");
    assert_eq!(lista["debited_total"], "35700.00");
}

#[tokio::test]
async fn total_cero_o_negativo_rechazado_con_422() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");

    let cero = crear_nd_http(
        &e,
        factura_id,
        &solicitud_nota_debito("6", None, "1", "0", "19"),
    )
    .await;
    assert_eq!(cero.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let negativo = crear_nd_http(
        &e,
        factura_id,
        &solicitud_nota_debito("6", None, "1", "-500", "19"),
    )
    .await;
    assert_eq!(negativo.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn crear_nota_debito_sobre_factura_borrador_retorna_409() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let borrador = crear_borrador(&e).await;
    let factura_id = borrador["id"].as_str().expect("id borrador");

    let resp = crear_nd_http(
        &e,
        factura_id,
        &solicitud_nota_debito("6", None, "1", "1000", "19"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let cuerpo: Value = resp.json().await.expect("json");
    assert_eq!(cuerpo["code"], "invoice_not_authorized");
}

#[tokio::test]
async fn emision_nota_debito_idempotente_no_repite_llamada_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");

    let creada: Value = crear_nd_http(
        &e,
        factura_id,
        &solicitud_nota_debito("6", None, "1", "3000", "19"),
    )
    .await
    .json()
    .await
    .expect("json creada");
    let nota_id = creada["id"].as_str().expect("nota id");

    e.fabrica
        .estado
        .encolar_emitir(vec![resultado_nota_autorizada("ND-2", "cude-nd-2")]);
    let emitir_antes = e.fabrica.estado.contadores.emitir.load(Ordering::SeqCst);
    let clave = Uuid::new_v4().to_string();

    let resp1 = emitir_nd_http(&e, nota_id, &clave).await;
    assert_eq!(resp1.status(), StatusCode::ACCEPTED);
    let cuerpo1: Value = resp1.json().await.expect("json 1");

    let resp2 = emitir_nd_http(&e, nota_id, &clave).await;
    assert_eq!(resp2.status(), StatusCode::ACCEPTED);
    let cuerpo2: Value = resp2.json().await.expect("json 2");

    assert_eq!(cuerpo1, cuerpo2);
    assert_eq!(
        e.fabrica.estado.contadores.emitir.load(Ordering::SeqCst),
        emitir_antes + 1
    );
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .preparar_emision_nota_debito
            .load(Ordering::SeqCst),
        1
    );
}

#[tokio::test]
async fn acceso_cross_tenant_retorna_404_uniforme() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");
    let nota: Value = crear_nd_http(
        &e,
        factura_id,
        &solicitud_nota_debito("6", None, "1", "2000", "19"),
    )
    .await
    .json()
    .await
    .expect("json nota");
    let nota_id = nota["id"].as_str().expect("nota id");

    let listar_ext = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/{}/debit-notes",
            e.base, e.empresa, factura_id
        ))
        .bearer_auth(&e.token_ext)
        .send()
        .await
        .expect("listar ext");
    assert_eq!(listar_ext.status(), StatusCode::NOT_FOUND);
    assert_eq!(listar_ext.text().await.unwrap(), CUERPO_NO_ENCONTRADO);

    let crear_ext = e
        .cliente
        .post(format!(
            "{}/companies/{}/invoices/{}/debit-notes",
            e.base, e.empresa, factura_id
        ))
        .bearer_auth(&e.token_ext)
        .json(&solicitud_nota_debito("6", None, "1", "1000", "19"))
        .send()
        .await
        .expect("crear ext");
    assert_eq!(crear_ext.status(), StatusCode::NOT_FOUND);
    assert_eq!(crear_ext.text().await.unwrap(), CUERPO_NO_ENCONTRADO);

    let obtener_ext = e
        .cliente
        .get(format!(
            "{}/companies/{}/debit-notes/{}",
            e.base, e.empresa, nota_id
        ))
        .bearer_auth(&e.token_ext)
        .send()
        .await
        .expect("obtener ext");
    assert_eq!(obtener_ext.status(), StatusCode::NOT_FOUND);
    assert_eq!(obtener_ext.text().await.unwrap(), CUERPO_NO_ENCONTRADO);

    let editar_ext = e
        .cliente
        .patch(format!(
            "{}/companies/{}/debit-notes/{}",
            e.base, e.empresa, nota_id
        ))
        .bearer_auth(&e.token_ext)
        .json(&solicitud_nota_debito("6", None, "1", "1000", "19"))
        .send()
        .await
        .expect("editar ext");
    assert_eq!(editar_ext.status(), StatusCode::NOT_FOUND);
    assert_eq!(editar_ext.text().await.unwrap(), CUERPO_NO_ENCONTRADO);

    let emitir_ext = e
        .cliente
        .post(format!(
            "{}/companies/{}/debit-notes/{}/issue",
            e.base, e.empresa, nota_id
        ))
        .bearer_auth(&e.token_ext)
        .header("Idempotency-Key", Uuid::new_v4().to_string())
        .json(&json!({}))
        .send()
        .await
        .expect("emitir ext");
    assert_eq!(emitir_ext.status(), StatusCode::NOT_FOUND);
    assert_eq!(emitir_ext.text().await.unwrap(), CUERPO_NO_ENCONTRADO);

    let conciliar_ext = e
        .cliente
        .post(format!(
            "{}/companies/{}/debit-notes/{}/reconcile",
            e.base, e.empresa, nota_id
        ))
        .bearer_auth(&e.token_ext)
        .json(&json!({}))
        .send()
        .await
        .expect("conciliar ext");
    assert_eq!(conciliar_ext.status(), StatusCode::NOT_FOUND);
    assert_eq!(conciliar_ext.text().await.unwrap(), CUERPO_NO_ENCONTRADO);

    let liberar_ext = e
        .cliente
        .post(format!(
            "{}/companies/{}/debit-notes/{}/release",
            e.base, e.empresa, nota_id
        ))
        .bearer_auth(&e.token_ext)
        .json(&json!({ "reason": "motivo de liberacion suficientemente largo" }))
        .send()
        .await
        .expect("liberar ext");
    assert_eq!(liberar_ext.status(), StatusCode::NOT_FOUND);
    assert_eq!(liberar_ext.text().await.unwrap(), CUERPO_NO_ENCONTRADO);
}

#[tokio::test]
async fn error_validacion_proveedor_permite_editar_y_reemitir() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");
    let nota: Value = crear_nd_http(
        &e,
        factura_id,
        &solicitud_nota_debito("6", None, "1", "2000", "19"),
    )
    .await
    .json()
    .await
    .expect("json nota");
    let nota_id = nota["id"].as_str().expect("nota id");

    e.fabrica
        .estado
        .encolar_emitir(vec![ResultadoEmision::ErrorValidacion {
            errores: vec!["Campo de referencia inválido".to_owned()],
        }]);
    let primer_intento = emitir_nd_http(&e, nota_id, &Uuid::new_v4().to_string()).await;
    assert_eq!(primer_intento.status(), StatusCode::ACCEPTED);
    let cuerpo_val: Value = primer_intento.json().await.expect("json val");
    assert_eq!(cuerpo_val["status"], "validation_error");
    assert_eq!(
        cuerpo_val["validation_errors"],
        json!(["Campo de referencia inválido"])
    );

    let editada = editar_nd_http(
        &e,
        nota_id,
        &solicitud_nota_debito("7", Some("Corregida"), "1", "2500", "19"),
    )
    .await;
    assert_eq!(editada.status(), StatusCode::OK);
    let cuerpo_edit: Value = editada.json().await.expect("json edit");
    assert_eq!(cuerpo_edit["correction_reason_id"], "7");
    assert_eq!(cuerpo_edit["observations"], "Corregida");
    assert_eq!(cuerpo_edit["totals"]["total"], "2975.00");

    e.fabrica
        .estado
        .encolar_emitir(vec![resultado_nota_autorizada("ND-4", "cude-nd-4")]);
    let segundo_intento = emitir_nd_http(&e, nota_id, &Uuid::new_v4().to_string()).await;
    assert_eq!(segundo_intento.status(), StatusCode::ACCEPTED);
    let cuerpo_ok: Value = segundo_intento.json().await.expect("json ok");
    assert_eq!(cuerpo_ok["status"], "authorized");
    assert_eq!(cuerpo_ok["number"], "ND-4");
    assert_eq!(cuerpo_ok["cude"], "cude-nd-4");
}

#[tokio::test]
async fn nota_debito_rechazada_permite_editar_y_reenviar_con_envio_anterior() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");
    let nota: Value = crear_nd_http(
        &e,
        factura_id,
        &solicitud_nota_debito("6", None, "1", "2000", "19"),
    )
    .await
    .json()
    .await
    .expect("json nota");
    let nota_id = nota["id"].as_str().expect("nota id");

    e.fabrica
        .estado
        .encolar_emitir(vec![resultado_rechazado("envio-nd-rechazado-1")]);
    let primer_intento = emitir_nd_http(&e, nota_id, &Uuid::new_v4().to_string()).await;
    assert_eq!(primer_intento.status(), StatusCode::ACCEPTED);
    let cuerpo_rej: Value = primer_intento.json().await.expect("json rej");
    assert_eq!(cuerpo_rej["status"], "rejected");

    let editada = editar_nd_http(
        &e,
        nota_id,
        &solicitud_nota_debito("7", Some("Reenvío corregido"), "1", "3500", "19"),
    )
    .await;
    assert_eq!(editada.status(), StatusCode::OK);

    e.fabrica
        .estado
        .encolar_emitir(vec![resultado_nota_autorizada("ND-REJ-OK", "cude-nd-rej")]);
    let segundo_intento = emitir_nd_http(&e, nota_id, &Uuid::new_v4().to_string()).await;
    assert_eq!(segundo_intento.status(), StatusCode::ACCEPTED);
    let cuerpo_ok: Value = segundo_intento.json().await.expect("json ok");
    assert_eq!(cuerpo_ok["status"], "authorized");
    assert_eq!(cuerpo_ok["number"], "ND-REJ-OK");
    assert_eq!(cuerpo_ok["cude"], "cude-nd-rej");

    let envios = e.fabrica.estado.envios_anteriores.lock().unwrap();
    assert_eq!(
        envios.last().cloned().flatten().as_deref(),
        Some("envio-nd-rechazado-1")
    );
}

#[tokio::test]
async fn resultado_desconocido_se_concilia_a_autorizada() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");
    let nota: Value = crear_nd_http(
        &e,
        factura_id,
        &solicitud_nota_debito("6", None, "1", "3000", "19"),
    )
    .await
    .json()
    .await
    .expect("json nota");
    let nota_id = nota["id"].as_str().expect("nota id");

    e.fabrica.estado.encolar_emitir(emitir_desconocido());
    let emit_resp = emitir_nd_http(&e, nota_id, &Uuid::new_v4().to_string()).await;
    assert_eq!(emit_resp.status(), StatusCode::ACCEPTED);
    let cuerpo_unk: Value = emit_resp.json().await.expect("json unk");
    assert_eq!(cuerpo_unk["status"], "unknown");

    let editar_en_unknown = editar_nd_http(
        &e,
        nota_id,
        &solicitud_nota_debito("6", Some("Intento en unknown"), "1", "3000", "19"),
    )
    .await;
    assert_eq!(editar_en_unknown.status(), StatusCode::CONFLICT);

    *e.fabrica.estado.consultar_colas.lock().unwrap() =
        vec![Ok(EstadoRemoto::Autorizada(DatosAutorizacion {
            numero: Some("ND-5".to_owned()),
            cufe: Some("cude-nd-5".to_owned()),
            referencia_proveedor: Some("envio-nd-5".to_owned()),
            tiene_pdf: true,
            tiene_xml: true,
            impuestos_reportados_vacios: false,
        }))];

    let conciliar_resp = conciliar_nd_http(&e, nota_id).await;
    assert_eq!(conciliar_resp.status(), StatusCode::OK);
    let cuerpo_ok: Value = conciliar_resp.json().await.expect("json conciliar");
    assert_eq!(cuerpo_ok["status"], "authorized");
    assert_eq!(cuerpo_ok["number"], "ND-5");
    assert_eq!(cuerpo_ok["cude"], "cude-nd-5");
    assert!(cuerpo_ok["issued_at"].as_str().is_some());
}

#[tokio::test]
async fn liberacion_administrador_vuelve_a_borrador_bloqueado_y_permite_reenvio() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");
    let nota: Value = crear_nd_http(
        &e,
        factura_id,
        &solicitud_nota_debito("6", None, "1", "2000", "19"),
    )
    .await
    .json()
    .await
    .expect("json nota");
    let nota_id = nota["id"].as_str().expect("nota id");

    e.fabrica.estado.encolar_emitir(emitir_desconocido());
    let emit_resp = emitir_nd_http(&e, nota_id, &Uuid::new_v4().to_string()).await;
    assert_eq!(emit_resp.status(), StatusCode::ACCEPTED);

    let prohibido = liberar_nd_http(
        &e,
        &e.token_facturador,
        nota_id,
        "Liberacion solicitada por facturador",
    )
    .await;
    assert_eq!(prohibido.status(), StatusCode::FORBIDDEN);

    *e.fabrica.estado.consultar_colas.lock().unwrap() = vec![Ok(EstadoRemoto::NoEncontrada)];
    let liberada = liberar_nd_http(
        &e,
        &e.token,
        nota_id,
        "Verificado en Matias que la nota debito no existe",
    )
    .await;
    assert_eq!(liberada.status(), StatusCode::OK);
    let cuerpo: Value = liberada.json().await.expect("json liberada");
    assert_eq!(cuerpo["status"], "draft");
    assert_eq!(cuerpo["content_locked"], true);

    let editar_bloqueada = editar_nd_http(
        &e,
        nota_id,
        &solicitud_nota_debito("7", Some("No debe editarse"), "1", "2500", "19"),
    )
    .await;
    assert_eq!(editar_bloqueada.status(), StatusCode::CONFLICT);
    let cuerpo_bloq: Value = editar_bloqueada.json().await.expect("json bloq");
    assert_eq!(cuerpo_bloq["code"], "content_locked");

    e.fabrica
        .estado
        .encolar_emitir(vec![resultado_nota_autorizada("ND-LIB", "cude-nd-lib")]);
    let reemitir = emitir_nd_http(&e, nota_id, &Uuid::new_v4().to_string()).await;
    assert_eq!(reemitir.status(), StatusCode::ACCEPTED);
    let cuerpo_ok: Value = reemitir.json().await.expect("json ok");
    assert_eq!(cuerpo_ok["status"], "authorized");
    assert_eq!(cuerpo_ok["number"], "ND-LIB");
}

#[tokio::test]
async fn nota_debito_autorizada_es_inmutable() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");
    let nota: Value = crear_nd_http(
        &e,
        factura_id,
        &solicitud_nota_debito("6", None, "1", "2000", "19"),
    )
    .await
    .json()
    .await
    .expect("json nota");
    let nota_id = nota["id"].as_str().expect("nota id");

    e.fabrica
        .estado
        .encolar_emitir(vec![resultado_nota_autorizada("ND-INM", "cude-nd-inm")]);
    let emit_resp = emitir_nd_http(&e, nota_id, &Uuid::new_v4().to_string()).await;
    assert_eq!(emit_resp.status(), StatusCode::ACCEPTED);

    let editar_resp = editar_nd_http(
        &e,
        nota_id,
        &solicitud_nota_debito("7", Some("Cambio prohibido"), "1", "3000", "19"),
    )
    .await;
    assert_eq!(editar_resp.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn emision_con_resolucion_nd_dedicada_usa_numero_y_prefijo_nd() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    sembrar_resolucion_nota_debito(&e.admin, e.empresa, "18768888888", "ND").await;
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");
    let nota: Value = crear_nd_http(
        &e,
        factura_id,
        &solicitud_nota_debito("6", None, "1", "2000", "19"),
    )
    .await
    .json()
    .await
    .expect("json nota");
    let nota_id = nota["id"].as_str().expect("nota id");

    e.fabrica
        .estado
        .encolar_emitir(vec![resultado_nota_autorizada("ND-10", "cude-nd-10")]);
    let emit_resp = emitir_nd_http(&e, nota_id, &Uuid::new_v4().to_string()).await;
    assert_eq!(emit_resp.status(), StatusCode::ACCEPTED);
    let cuerpo: Value = emit_resp.json().await.expect("json emitida");
    assert_eq!(cuerpo["status"], "authorized");

    let resoluciones = e.fabrica.estado.resoluciones_nota_debito.lock().unwrap();
    assert_eq!(resoluciones.len(), 1);
    assert_eq!(resoluciones[0].numero, "18768888888");
    assert_eq!(resoluciones[0].prefijo, "ND");
}

#[tokio::test]
async fn emision_en_sandbox_sin_resolucion_nd_reutiliza_resolucion_fev() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");
    let nota: Value = crear_nd_http(
        &e,
        factura_id,
        &solicitud_nota_debito("6", None, "1", "2000", "19"),
    )
    .await
    .json()
    .await
    .expect("json nota");
    let nota_id = nota["id"].as_str().expect("nota id");

    e.fabrica
        .estado
        .encolar_emitir(vec![resultado_nota_autorizada("ND-SBX", "cude-nd-sbx")]);
    let emit_resp = emitir_nd_http(&e, nota_id, &Uuid::new_v4().to_string()).await;
    assert_eq!(emit_resp.status(), StatusCode::ACCEPTED);
    let cuerpo: Value = emit_resp.json().await.expect("json emitida");
    assert_eq!(cuerpo["status"], "authorized");

    let resoluciones = e.fabrica.estado.resoluciones_nota_debito.lock().unwrap();
    assert_eq!(resoluciones.len(), 1);
    assert_eq!(resoluciones[0].numero, "18760000001");
    assert_eq!(resoluciones[0].prefijo, "SETT");
}

#[tokio::test]
async fn emision_en_produccion_sin_resolucion_nd_rechaza_con_422() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");
    sqlx::query("UPDATE empresas SET ambiente = 'produccion' WHERE id = $1")
        .bind(e.empresa)
        .execute(&e.admin)
        .await
        .expect("cambiar a produccion");

    let nota: Value = crear_nd_http(
        &e,
        factura_id,
        &solicitud_nota_debito("6", None, "1", "2000", "19"),
    )
    .await
    .json()
    .await
    .expect("json nota");
    let nota_id = nota["id"].as_str().expect("nota id");

    let emitir_antes = e.fabrica.estado.contadores.emitir.load(Ordering::SeqCst);
    let emit_resp = emitir_nd_http(&e, nota_id, &Uuid::new_v4().to_string()).await;
    assert_eq!(emit_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let cuerpo: Value = emit_resp.json().await.expect("json 422");
    assert_eq!(cuerpo["code"], "debit_note_resolution_missing");
    assert!(cuerpo["detail"]
        .as_str()
        .unwrap_or_default()
        .contains("notas débito"));
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .preparar_emision_nota_debito
            .load(Ordering::SeqCst),
        0
    );
    assert_eq!(
        e.fabrica.estado.contadores.emitir.load(Ordering::SeqCst),
        emitir_antes
    );
}

#[tokio::test]
async fn emision_en_produccion_con_resolucion_nd_vencida_rechaza_con_422() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");
    sqlx::query("UPDATE empresas SET ambiente = 'produccion' WHERE id = $1")
        .bind(e.empresa)
        .execute(&e.admin)
        .await
        .expect("cambiar a produccion");
    sembrar_resolucion_nota_debito_con_fechas(
        &e.admin,
        e.empresa,
        "18768888888",
        "ND",
        NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
        NaiveDate::from_ymd_opt(2025, 12, 31).unwrap(),
    )
    .await;

    let nota: Value = crear_nd_http(
        &e,
        factura_id,
        &solicitud_nota_debito("6", None, "1", "2000", "19"),
    )
    .await
    .json()
    .await
    .expect("json nota");
    let nota_id = nota["id"].as_str().expect("nota id");

    let emitir_antes = e.fabrica.estado.contadores.emitir.load(Ordering::SeqCst);
    let emit_resp = emitir_nd_http(&e, nota_id, &Uuid::new_v4().to_string()).await;
    assert_eq!(emit_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let cuerpo: Value = emit_resp.json().await.expect("json 422");
    assert_eq!(cuerpo["code"], "debit_note_not_issuable");
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .preparar_emision_nota_debito
            .load(Ordering::SeqCst),
        0
    );
    assert_eq!(
        e.fabrica.estado.contadores.emitir.load(Ordering::SeqCst),
        emitir_antes
    );
}
