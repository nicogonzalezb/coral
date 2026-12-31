mod support;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use coral_infra::facturacion::{
    DatosAutorizacion, ErrorProveedor, EstadoRemoto, MotivoNoEnvio, ResultadoEmision,
};
use serde_json::{json, Value};
use support::{
    borrador_ejemplo, crear_borrador, emitir, emitir_desconocido, preparar_emision,
    preparar_emision_con_espera, resultado_desconocido, resultado_rechazado,
    sembrar_resolucion_nota_debito, sembrar_resolucion_nota_debito_con_fechas, CompuertaConsulta,
    EscenarioEmision, CUERPO_NO_ENCONTRADO,
};
use tokio::task::JoinHandle;
use uuid::Uuid;

const MOTIVO_CORRECCION: &str = "6";
const MOTIVO_LIBERACION: &str = "Verificado en Matias que la nota no existe";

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

async fn cuerpo_con_estado(respuesta: reqwest::Response, esperado: StatusCode) -> Value {
    let estado = respuesta.status();
    let cuerpo: Value = respuesta.json().await.expect("json");
    assert_eq!(estado, esperado, "{cuerpo}");
    cuerpo
}

async fn crear_nota_sobre(e: &EscenarioEmision, factura_id: &str) -> String {
    let respuesta = crear_nd_http(
        e,
        factura_id,
        &solicitud_nota_debito(MOTIVO_CORRECCION, None, "1", "2000", "19"),
    )
    .await;
    let cuerpo = cuerpo_con_estado(respuesta, StatusCode::CREATED).await;
    cuerpo["id"].as_str().expect("nota id").to_owned()
}

async fn nota_en_borrador(e: &EscenarioEmision) -> String {
    let factura = crear_factura_autorizada(e).await;
    crear_nota_sobre(e, factura["id"].as_str().expect("id factura")).await
}

async fn emitir_con_resultado(
    e: &EscenarioEmision,
    nota_id: &str,
    resultado: ResultadoEmision,
) -> Value {
    e.fabrica.estado.encolar_emitir(vec![resultado]);
    let respuesta = emitir_nd_http(e, nota_id, &Uuid::new_v4().to_string()).await;
    cuerpo_con_estado(respuesta, StatusCode::ACCEPTED).await
}

fn desconocido_con_envio(envio: &str) -> ResultadoEmision {
    ResultadoEmision::Desconocida {
        codigo: "timeout",
        motivo: "sin respuesta del proveedor",
        referencia_proveedor: Some(envio.to_owned()),
    }
}

async fn nota_desconocida(e: &EscenarioEmision) -> String {
    let nota_id = nota_en_borrador(e).await;
    let emitida = emitir_con_resultado(e, &nota_id, resultado_desconocido()).await;
    assert_eq!(emitida["status"], "unknown");
    nota_id
}

fn datos_autorizados(numero: &str, cude: &str) -> DatosAutorizacion {
    DatosAutorizacion {
        numero: Some(numero.to_owned()),
        cufe: Some(cude.to_owned()),
        referencia_proveedor: Some(format!("envio-{numero}")),
        tiene_pdf: true,
        tiene_xml: true,
        impuestos_reportados_vacios: false,
    }
}

fn rechazo_remoto() -> Result<EstadoRemoto, ErrorProveedor> {
    Ok(EstadoRemoto::Rechazada {
        mensaje: "Regla 90: documento rechazado".to_owned(),
        referencia_proveedor: Some("envio-rechazo".to_owned()),
    })
}

fn programar_consulta(e: &EscenarioEmision, respuesta: Result<EstadoRemoto, ErrorProveedor>) {
    *e.fabrica.estado.consultar_colas.lock().unwrap() = vec![respuesta];
}

async fn conciliar_con(
    e: &EscenarioEmision,
    nota_id: &str,
    respuesta: Result<EstadoRemoto, ErrorProveedor>,
) -> Value {
    programar_consulta(e, respuesta);
    cuerpo_con_estado(conciliar_nd_http(e, nota_id).await, StatusCode::OK).await
}

async fn liberar_con(
    e: &EscenarioEmision,
    nota_id: &str,
    respuesta: Result<EstadoRemoto, ErrorProveedor>,
) -> Value {
    programar_consulta(e, respuesta);
    let liberada = liberar_nd_http(e, &e.token, nota_id, MOTIVO_LIBERACION).await;
    cuerpo_con_estado(liberada, StatusCode::OK).await
}

#[derive(Debug, PartialEq, Eq, sqlx::FromRow)]
struct FilaNota {
    estado: String,
    numero_proveedor: Option<String>,
    referencia_proveedor: Option<String>,
    envio_proveedor_uuid: Option<String>,
    codigo_resultado: Option<String>,
    mensaje_proveedor: Option<String>,
    contenido_bloqueado: bool,
}

async fn fila_nota(e: &EscenarioEmision, nota_id: &str) -> FilaNota {
    sqlx::query_as(
        "SELECT estado, numero_proveedor, referencia_proveedor, envio_proveedor_uuid,
            codigo_resultado, mensaje_proveedor, contenido_bloqueado
         FROM notas_debito WHERE id = $1::uuid",
    )
    .bind(nota_id)
    .fetch_one(&e.admin)
    .await
    .expect("fila nota")
}

async fn detalles_de_evento(e: &EscenarioEmision, nota_id: &str, evento: &str) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT detalle FROM notas_debito_eventos
         WHERE nota_debito_id = $1::uuid AND evento = $2 ORDER BY created_at, id",
    )
    .bind(nota_id)
    .bind(evento)
    .fetch_all(&e.admin)
    .await
    .expect("eventos")
}

fn llamadas(contador: &AtomicUsize) -> usize {
    contador.load(Ordering::SeqCst)
}

struct EmisionRetenida {
    compuerta: Arc<CompuertaConsulta>,
    respuesta: JoinHandle<reqwest::Response>,
}

impl EmisionRetenida {
    async fn responder_con(
        self,
        e: &EscenarioEmision,
        resultado: ResultadoEmision,
    ) -> reqwest::Response {
        e.fabrica.estado.encolar_emitir(vec![resultado]);
        self.compuerta.continuar.notify_one();
        self.respuesta.await.expect("emision retenida")
    }
}

async fn retener_emision(e: &EscenarioEmision, nota_id: &str) -> EmisionRetenida {
    let compuerta = Arc::new(CompuertaConsulta::default());
    *e.fabrica.estado.compuerta_emitir.lock().unwrap() = Some(Arc::clone(&compuerta));
    let peticion = e
        .cliente
        .post(format!(
            "{}/companies/{}/debit-notes/{}/issue",
            e.base, e.empresa, nota_id
        ))
        .bearer_auth(&e.token)
        .header("Idempotency-Key", Uuid::new_v4().to_string())
        .json(&json!({}));
    let respuesta = tokio::spawn(async move { peticion.send().await.expect("emitir") });
    tokio::time::timeout(Duration::from_secs(10), compuerta.llegada.notified())
        .await
        .expect("la emision llego al proveedor");
    EmisionRetenida {
        compuerta,
        respuesta,
    }
}

struct ConsultaRetenida {
    compuerta: Arc<CompuertaConsulta>,
    respuesta: JoinHandle<reqwest::Response>,
}

impl ConsultaRetenida {
    async fn continuar(self) -> reqwest::Response {
        self.compuerta.continuar.notify_one();
        self.respuesta.await.expect("consulta retenida")
    }
}

async fn retener_consulta(
    e: &EscenarioEmision,
    operacion: &str,
    cuerpo: Value,
    nota_id: &str,
) -> ConsultaRetenida {
    let compuerta = Arc::new(CompuertaConsulta::default());
    *e.fabrica.estado.compuerta_consultar.lock().unwrap() = Some(Arc::clone(&compuerta));
    let peticion = e
        .cliente
        .post(format!(
            "{}/companies/{}/debit-notes/{}/{}",
            e.base, e.empresa, nota_id, operacion
        ))
        .bearer_auth(&e.token)
        .json(&cuerpo);
    let respuesta = tokio::spawn(async move { peticion.send().await.expect("consulta") });
    tokio::time::timeout(Duration::from_secs(10), compuerta.llegada.notified())
        .await
        .expect("la consulta llego al proveedor");
    ConsultaRetenida {
        compuerta,
        respuesta,
    }
}

#[tokio::test]
async fn conciliar_autorizada_persiste_numero_cude_y_envio_del_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let nota_id = nota_en_borrador(&e).await;
    emitir_con_resultado(&e, &nota_id, desconocido_con_envio("envio-inicial")).await;

    let cuerpo = conciliar_con(
        &e,
        &nota_id,
        Ok(EstadoRemoto::Autorizada(datos_autorizados(
            "ND-70",
            "cude-nd-70",
        ))),
    )
    .await;

    assert_eq!(cuerpo["status"], "authorized");
    assert_eq!(cuerpo["number"], "ND-70");
    assert_eq!(cuerpo["cude"], "cude-nd-70");
    assert_eq!(cuerpo["documents"], json!({ "pdf": true, "xml": true }));
    assert_eq!(
        fila_nota(&e, &nota_id).await,
        FilaNota {
            estado: "authorized".to_owned(),
            numero_proveedor: Some("ND-70".to_owned()),
            referencia_proveedor: Some("cude-nd-70".to_owned()),
            envio_proveedor_uuid: Some("envio-ND-70".to_owned()),
            codigo_resultado: None,
            mensaje_proveedor: None,
            contenido_bloqueado: false,
        }
    );
    assert_eq!(
        detalles_de_evento(&e, &nota_id, "conciliacion_autorizada").await,
        vec!["conciliacion autorizada".to_owned()]
    );
    let referencias = e.fabrica.estado.referencias_consultadas.lock().unwrap();
    assert_eq!(referencias.len(), 1);
    assert_eq!(referencias[0].factura_id.to_string(), nota_id);
    assert_eq!(
        referencias[0].referencia_proveedor.as_deref(),
        Some("envio-inicial")
    );
    assert_eq!(referencias[0].cufe, None);
    assert_eq!(referencias[0].numero, None);
}

#[tokio::test]
async fn conciliar_rechazada_guarda_motivo_y_envio() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let nota_id = nota_desconocida(&e).await;

    let cuerpo = conciliar_con(&e, &nota_id, rechazo_remoto()).await;

    assert_eq!(cuerpo["status"], "rejected");
    assert_eq!(cuerpo["result_code"], "dian_rejected");
    assert_eq!(cuerpo["provider_message"], "Regla 90: documento rechazado");
    let fila = fila_nota(&e, &nota_id).await;
    assert_eq!(fila.estado, "rejected");
    assert_eq!(fila.envio_proveedor_uuid.as_deref(), Some("envio-rechazo"));
    assert_eq!(fila.referencia_proveedor, None);
    assert_eq!(
        detalles_de_evento(&e, &nota_id, "conciliacion_rechazada").await,
        vec!["conciliacion rechazada: Regla 90: documento rechazado".to_owned()]
    );
}

#[tokio::test]
async fn conciliar_en_proceso_o_incompleta_no_desbloquea_la_nota() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let nota_id = nota_desconocida(&e).await;

    let en_proceso = conciliar_con(&e, &nota_id, Ok(EstadoRemoto::EnProceso)).await;
    assert_eq!(en_proceso["status"], "unknown");
    assert_eq!(en_proceso["result_code"], "provider_processing");

    let mut sin_cude = datos_autorizados("ND-71", "cude-nd-71");
    sin_cude.cufe = None;
    let incompleta = conciliar_con(&e, &nota_id, Ok(EstadoRemoto::Autorizada(sin_cude))).await;
    assert_eq!(incompleta["status"], "unknown");
    assert_eq!(incompleta["result_code"], "incomplete_authorization");
    assert!(incompleta.get("number").is_none());

    let preparadas = llamadas(&e.fabrica.estado.contadores.preparar_emision_nota_debito);
    let reemision = emitir_nd_http(&e, &nota_id, &Uuid::new_v4().to_string()).await;
    let cuerpo = cuerpo_con_estado(reemision, StatusCode::CONFLICT).await;
    assert_eq!(cuerpo["code"], "invalid_state");
    assert_eq!(
        llamadas(&e.fabrica.estado.contadores.preparar_emision_nota_debito),
        preparadas
    );
}

#[tokio::test]
async fn conciliar_con_falla_del_proveedor_responde_error_y_queda_por_confirmar() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let nota_id = nota_desconocida(&e).await;
    let fallas = [
        (
            ErrorProveedor::NoDisponible,
            StatusCode::BAD_GATEWAY,
            "provider_unavailable",
        ),
        (
            ErrorProveedor::RespuestaInvalida,
            StatusCode::BAD_GATEWAY,
            "provider_unavailable",
        ),
        (
            ErrorProveedor::TokenInvalido,
            StatusCode::CONFLICT,
            "token_invalid",
        ),
        (
            ErrorProveedor::Limite {
                retry_after_secs: Some(30),
            },
            StatusCode::TOO_MANY_REQUESTS,
            "provider_rate_limited",
        ),
    ];

    for (falla, estado, codigo) in fallas {
        programar_consulta(&e, Err(falla));
        let cuerpo = cuerpo_con_estado(conciliar_nd_http(&e, &nota_id).await, estado).await;
        assert_eq!(cuerpo["code"], codigo);
        let fila = fila_nota(&e, &nota_id).await;
        assert_eq!(fila.estado, "unknown");
        assert_eq!(
            fila.codigo_resultado.as_deref(),
            Some("provider_unavailable")
        );
    }
    assert_eq!(
        detalles_de_evento(&e, &nota_id, "conciliacion_sin_respuesta")
            .await
            .len(),
        4
    );
}

#[tokio::test]
async fn conciliar_sin_registro_antes_de_la_espera_no_libera() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let nota_id = nota_desconocida(&e).await;

    let cuerpo = conciliar_con(&e, &nota_id, Ok(EstadoRemoto::NoEncontrada)).await;

    assert_eq!(cuerpo["status"], "unknown");
    assert_eq!(cuerpo["result_code"], "awaiting_confirmation");
    assert_eq!(cuerpo["content_locked"], false);
}

#[tokio::test]
async fn conciliar_sin_registro_tras_la_espera_devuelve_a_borrador_editable() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let nota_id = nota_desconocida(&e).await;

    let cuerpo = conciliar_con(&e, &nota_id, Ok(EstadoRemoto::NoEncontrada)).await;

    assert_eq!(cuerpo["status"], "draft");
    assert_eq!(cuerpo["result_code"], "not_registered");
    assert_eq!(cuerpo["content_locked"], false);
    assert!(cuerpo["provider_message"]
        .as_str()
        .expect("mensaje")
        .contains("Puedes corregirla"));
    let editada = editar_nd_http(
        &e,
        &nota_id,
        &solicitud_nota_debito(MOTIVO_CORRECCION, None, "1", "2500", "19"),
    )
    .await;
    assert_eq!(editada.status(), StatusCode::OK);
}

#[tokio::test]
async fn conciliar_sin_registro_con_envio_previo_exige_revision() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let nota_id = nota_en_borrador(&e).await;
    emitir_con_resultado(&e, &nota_id, desconocido_con_envio("envio-visto")).await;

    let cuerpo = conciliar_con(&e, &nota_id, Ok(EstadoRemoto::NoEncontrada)).await;

    assert_eq!(cuerpo["status"], "unknown");
    assert_eq!(cuerpo["result_code"], "record_expected");
    assert_eq!(
        fila_nota(&e, &nota_id)
            .await
            .envio_proveedor_uuid
            .as_deref(),
        Some("envio-visto")
    );
}

#[tokio::test]
async fn conciliar_sin_registro_en_produccion_exige_token_del_mismo_nit() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let nota_id = nota_desconocida(&e).await;
    let nit: String = sqlx::query_scalar(
        "UPDATE empresas SET ambiente = 'produccion' WHERE id = $1 RETURNING nit",
    )
    .bind(e.empresa)
    .fetch_one(&e.admin)
    .await
    .expect("produccion");

    programar_consulta(&e, Ok(EstadoRemoto::NoEncontrada));
    let rechazada = conciliar_nd_http(&e, &nota_id).await;
    let cuerpo = cuerpo_con_estado(rechazada, StatusCode::BAD_GATEWAY).await;
    assert_eq!(cuerpo["code"], "provider_unavailable");
    assert_eq!(fila_nota(&e, &nota_id).await.estado, "unknown");

    *e.fabrica.estado.titular.lock().unwrap() = nit;
    let liberada = conciliar_con(&e, &nota_id, Ok(EstadoRemoto::NoEncontrada)).await;
    assert_eq!(liberada["status"], "draft");
    assert_eq!(liberada["result_code"], "not_registered");
}

#[tokio::test]
async fn conciliar_rechazo_de_un_reenvio_reciente_espera_confirmacion() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let nota_id = nota_en_borrador(&e).await;
    emitir_con_resultado(&e, &nota_id, resultado_rechazado("envio-previo")).await;
    emitir_con_resultado(&e, &nota_id, resultado_desconocido()).await;

    let cuerpo = conciliar_con(&e, &nota_id, rechazo_remoto()).await;

    assert_eq!(cuerpo["status"], "unknown");
    assert_eq!(cuerpo["result_code"], "awaiting_confirmation");
    assert_eq!(
        fila_nota(&e, &nota_id)
            .await
            .envio_proveedor_uuid
            .as_deref(),
        Some("envio-previo")
    );
}

#[tokio::test]
async fn conciliar_rechazo_de_un_reenvio_tras_la_espera_rechaza() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let nota_id = nota_en_borrador(&e).await;
    emitir_con_resultado(&e, &nota_id, resultado_rechazado("envio-previo")).await;
    emitir_con_resultado(&e, &nota_id, resultado_desconocido()).await;

    let cuerpo = conciliar_con(&e, &nota_id, rechazo_remoto()).await;

    assert_eq!(cuerpo["status"], "rejected");
}

#[tokio::test]
async fn conciliar_un_envio_en_curso_reciente_no_lo_altera_hasta_un_resultado_definitivo() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let nota_id = nota_en_borrador(&e).await;
    let retenida = retener_emision(&e, &nota_id).await;

    for respuesta in [EstadoRemoto::EnProceso, EstadoRemoto::NoEncontrada] {
        let cuerpo = conciliar_con(&e, &nota_id, Ok(respuesta)).await;
        assert_eq!(cuerpo["status"], "submitting");
    }
    programar_consulta(&e, Err(ErrorProveedor::NoDisponible));
    let caida = conciliar_nd_http(&e, &nota_id).await;
    assert_eq!(caida.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(fila_nota(&e, &nota_id).await.estado, "submitting");

    let autorizada = conciliar_con(
        &e,
        &nota_id,
        Ok(EstadoRemoto::Autorizada(datos_autorizados(
            "ND-72",
            "cude-nd-72",
        ))),
    )
    .await;
    assert_eq!(autorizada["status"], "authorized");

    let tardia = retenida.responder_con(&e, resultado_desconocido()).await;
    let cuerpo = cuerpo_con_estado(tardia, StatusCode::CONFLICT).await;
    assert_eq!(cuerpo["code"], "debit_note_state_changed");
    let fila = fila_nota(&e, &nota_id).await;
    assert_eq!(fila.estado, "authorized");
    assert_eq!(fila.numero_proveedor.as_deref(), Some("ND-72"));
}

#[tokio::test]
async fn conciliar_un_envio_en_curso_vencido_lo_deja_por_confirmar() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let nota_id = nota_en_borrador(&e).await;
    let retenida = retener_emision(&e, &nota_id).await;

    let cuerpo = conciliar_con(&e, &nota_id, Ok(EstadoRemoto::EnProceso)).await;
    assert_eq!(cuerpo["status"], "unknown");

    let final_ = retenida
        .responder_con(&e, resultado_nota_autorizada("ND-73", "cude-nd-73"))
        .await;
    let autorizada = cuerpo_con_estado(final_, StatusCode::ACCEPTED).await;
    assert_eq!(autorizada["status"], "authorized");
}

#[tokio::test]
async fn conciliar_borrador_o_autorizada_409_sin_consultar() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let nota_id = nota_en_borrador(&e).await;
    for emitir_antes in [false, true] {
        if emitir_antes {
            emitir_con_resultado(
                &e,
                &nota_id,
                resultado_nota_autorizada("ND-74", "cude-nd-74"),
            )
            .await;
        }
        let respuesta = conciliar_nd_http(&e, &nota_id).await;
        let cuerpo = cuerpo_con_estado(respuesta, StatusCode::CONFLICT).await;
        assert_eq!(cuerpo["code"], "invalid_state");
        assert_eq!(
            cuerpo["detail"],
            "La nota débito no se puede conciliar en su estado actual."
        );
    }
    assert_eq!(llamadas(&e.fabrica.estado.contadores.consultar_estado), 0);
}

#[tokio::test]
async fn nota_inexistente_o_de_otra_empresa_404_sin_consultar() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let Some(ajena) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let nota_id = nota_desconocida(&e).await;
    let casos = [(&e, Uuid::new_v4().to_string()), (&ajena, nota_id.clone())];

    for (escenario, id) in casos {
        let conciliada = conciliar_nd_http(escenario, &id).await;
        assert_eq!(conciliada.status(), StatusCode::NOT_FOUND);
        assert_eq!(conciliada.text().await.unwrap(), CUERPO_NO_ENCONTRADO);
        let liberada = liberar_nd_http(escenario, &escenario.token, &id, MOTIVO_LIBERACION).await;
        assert_eq!(liberada.status(), StatusCode::NOT_FOUND);
        assert_eq!(liberada.text().await.unwrap(), CUERPO_NO_ENCONTRADO);
        assert_eq!(
            llamadas(&escenario.fabrica.estado.contadores.consultar_estado),
            0
        );
    }
    assert_eq!(fila_nota(&e, &nota_id).await.estado, "unknown");
}

#[tokio::test]
async fn nota_liberada_se_puede_conciliar_pero_no_liberar_de_nuevo() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let nota_id = nota_desconocida(&e).await;
    liberar_con(&e, &nota_id, Ok(EstadoRemoto::NoEncontrada)).await;

    for respuesta in [EstadoRemoto::NoEncontrada, EstadoRemoto::EnProceso] {
        let cuerpo = conciliar_con(&e, &nota_id, Ok(respuesta)).await;
        assert_eq!(cuerpo["status"], "draft");
        assert_eq!(cuerpo["result_code"], "released_by_admin");
        assert_eq!(cuerpo["content_locked"], true);
    }
    let repetida = liberar_nd_http(&e, &e.token, &nota_id, MOTIVO_LIBERACION).await;
    let cuerpo = cuerpo_con_estado(repetida, StatusCode::CONFLICT).await;
    assert_eq!(cuerpo["code"], "invalid_state");
    assert_eq!(
        cuerpo["detail"],
        "Solo se liberan notas débito en envío o por confirmar."
    );

    let autorizada = conciliar_con(
        &e,
        &nota_id,
        Ok(EstadoRemoto::Autorizada(datos_autorizados(
            "ND-75",
            "cude-nd-75",
        ))),
    )
    .await;
    assert_eq!(autorizada["status"], "authorized");
    assert_eq!(autorizada["content_locked"], false);
}

#[tokio::test]
async fn reenvio_de_nota_liberada_sin_registro_conserva_el_bloqueo() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let nota_id = nota_desconocida(&e).await;
    liberar_con(&e, &nota_id, Ok(EstadoRemoto::NoEncontrada)).await;
    emitir_con_resultado(&e, &nota_id, resultado_desconocido()).await;

    let cuerpo = conciliar_con(&e, &nota_id, Ok(EstadoRemoto::NoEncontrada)).await;

    assert_eq!(cuerpo["status"], "draft");
    assert_eq!(cuerpo["result_code"], "not_registered");
    assert_eq!(cuerpo["content_locked"], true);
    assert!(cuerpo["provider_message"]
        .as_str()
        .expect("mensaje")
        .contains("sin cambios"));
}

#[tokio::test]
async fn conciliacion_que_pierde_la_carrera_409_y_deja_evento_con_cude() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let nota_id = nota_desconocida(&e).await;
    programar_consulta(
        &e,
        Ok(EstadoRemoto::Autorizada(datos_autorizados(
            "ND-76",
            "cude-nd-76",
        ))),
    );
    let retenida = retener_consulta(&e, "reconcile", json!({}), &nota_id).await;
    conciliar_con(&e, &nota_id, rechazo_remoto()).await;

    let perdedora = retenida.continuar().await;

    let cuerpo = cuerpo_con_estado(perdedora, StatusCode::CONFLICT).await;
    assert_eq!(cuerpo["code"], "debit_note_state_changed");
    assert_eq!(fila_nota(&e, &nota_id).await.estado, "rejected");
    assert_eq!(
        detalles_de_evento(&e, &nota_id, "conciliacion_autorizada").await,
        vec!["conciliacion autorizada; cude=cude-nd-76; numero=ND-76".to_owned()]
    );
}

#[tokio::test]
async fn liberar_antes_de_la_espera_409_sin_consultar() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let nota_id = nota_desconocida(&e).await;

    let respuesta = liberar_nd_http(&e, &e.token, &nota_id, MOTIVO_LIBERACION).await;

    let cuerpo = cuerpo_con_estado(respuesta, StatusCode::CONFLICT).await;
    assert_eq!(cuerpo["code"], "emission_in_progress");
    assert_eq!(llamadas(&e.fabrica.estado.contadores.consultar_estado), 0);
    assert_eq!(fila_nota(&e, &nota_id).await.estado, "unknown");
}

#[tokio::test]
async fn liberar_borrador_o_autorizada_409() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let nota_id = nota_en_borrador(&e).await;
    for emitir_antes in [false, true] {
        if emitir_antes {
            emitir_con_resultado(
                &e,
                &nota_id,
                resultado_nota_autorizada("ND-77", "cude-nd-77"),
            )
            .await;
        }
        let antes = fila_nota(&e, &nota_id).await;
        let respuesta = liberar_nd_http(&e, &e.token, &nota_id, MOTIVO_LIBERACION).await;
        let cuerpo = cuerpo_con_estado(respuesta, StatusCode::CONFLICT).await;
        assert_eq!(cuerpo["code"], "invalid_state");
        assert_eq!(fila_nota(&e, &nota_id).await, antes);
    }
}

#[tokio::test]
async fn liberar_con_motivo_invalido_422() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let nota_id = nota_desconocida(&e).await;
    let motivos = [
        "   corto   ".to_owned(),
        "a".repeat(501),
        "motivo con\nsalto de linea".to_owned(),
        "Z9".repeat(30),
    ];

    for motivo in motivos {
        let respuesta = liberar_nd_http(&e, &e.token, &nota_id, &motivo).await;
        let cuerpo = cuerpo_con_estado(respuesta, StatusCode::UNPROCESSABLE_ENTITY).await;
        assert_eq!(cuerpo["code"], "validation_failed", "{motivo}");
    }
    assert_eq!(fila_nota(&e, &nota_id).await.estado, "unknown");
}

#[tokio::test]
async fn liberar_sin_respuesta_definitiva_bloquea_y_audita_el_motivo() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let mut sin_cude = datos_autorizados("ND-78", "cude-nd-78");
    sin_cude.cufe = None;
    let respuestas = [
        Err(ErrorProveedor::NoDisponible),
        Ok(EstadoRemoto::EnProceso),
        Ok(EstadoRemoto::Autorizada(sin_cude)),
    ];
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");

    for respuesta in respuestas {
        let nota_id = crear_nota_sobre(&e, factura_id).await;
        emitir_con_resultado(&e, &nota_id, resultado_desconocido()).await;

        let cuerpo = liberar_con(&e, &nota_id, respuesta).await;

        assert_eq!(cuerpo["status"], "draft");
        assert_eq!(cuerpo["result_code"], "released_by_admin");
        assert_eq!(cuerpo["content_locked"], true);
        assert!(cuerpo.get("number").is_none());
        assert_eq!(
            detalles_de_evento(&e, &nota_id, "liberacion_administrativa").await,
            vec![format!(
                "estado anterior unknown; estado nuevo draft; motivo: {MOTIVO_LIBERACION}"
            )]
        );
    }
}

#[tokio::test]
async fn liberar_con_respuesta_definitiva_aplica_el_resultado_del_proveedor() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");

    let rechazada_id = crear_nota_sobre(&e, factura_id).await;
    emitir_con_resultado(&e, &rechazada_id, resultado_desconocido()).await;
    let rechazada = liberar_con(&e, &rechazada_id, rechazo_remoto()).await;
    assert_eq!(rechazada["status"], "rejected");
    assert_eq!(rechazada["content_locked"], false);

    let autorizada_id = crear_nota_sobre(&e, factura_id).await;
    emitir_con_resultado(&e, &autorizada_id, resultado_desconocido()).await;
    let autorizada = liberar_con(
        &e,
        &autorizada_id,
        Ok(EstadoRemoto::Autorizada(datos_autorizados(
            "ND-79",
            "cude-nd-79",
        ))),
    )
    .await;
    assert_eq!(autorizada["status"], "authorized");
    assert_eq!(autorizada["cude"], "cude-nd-79");
    assert!(
        detalles_de_evento(&e, &autorizada_id, "liberacion_administrativa")
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn liberacion_que_pierde_la_carrera_409_sin_tocar_la_autorizada() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let nota_id = nota_desconocida(&e).await;
    programar_consulta(&e, Ok(EstadoRemoto::NoEncontrada));
    let retenida = retener_consulta(
        &e,
        "release",
        json!({ "reason": MOTIVO_LIBERACION }),
        &nota_id,
    )
    .await;
    conciliar_con(
        &e,
        &nota_id,
        Ok(EstadoRemoto::Autorizada(datos_autorizados(
            "ND-80",
            "cude-nd-80",
        ))),
    )
    .await;

    let perdedora = retenida.continuar().await;

    let cuerpo = cuerpo_con_estado(perdedora, StatusCode::CONFLICT).await;
    assert_eq!(cuerpo["code"], "debit_note_state_changed");
    let fila = fila_nota(&e, &nota_id).await;
    assert_eq!(fila.estado, "authorized");
    assert!(!fila.contenido_bloqueado);
    assert_eq!(
        detalles_de_evento(&e, &nota_id, "liberacion_no_aplicada")
            .await
            .len(),
        1
    );
}

#[tokio::test]
async fn emision_con_timeout_queda_unknown_con_envio_y_no_se_reenvia() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let nota_id = nota_en_borrador(&e).await;

    let cuerpo = emitir_con_resultado(&e, &nota_id, desconocido_con_envio("envio-timeout")).await;

    assert_eq!(cuerpo["status"], "unknown");
    assert_eq!(cuerpo["result_code"], "timeout");
    assert_eq!(
        fila_nota(&e, &nota_id)
            .await
            .envio_proveedor_uuid
            .as_deref(),
        Some("envio-timeout")
    );
    let emitidas = llamadas(&e.fabrica.estado.contadores.emitir);
    let reemision = emitir_nd_http(&e, &nota_id, &Uuid::new_v4().to_string()).await;
    assert_eq!(reemision.status(), StatusCode::CONFLICT);
    assert_eq!(llamadas(&e.fabrica.estado.contadores.emitir), emitidas);
}

#[tokio::test]
async fn emision_no_enviada_restaura_el_estado_previo() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let nota_id = nota_en_borrador(&e).await;
    let no_enviada = ResultadoEmision::NoEnviada(MotivoNoEnvio::Limite);

    let desde_borrador = emitir_con_resultado(&e, &nota_id, no_enviada.clone()).await;
    assert_eq!(desde_borrador["status"], "draft");
    assert_eq!(desde_borrador["result_code"], "provider_rate_limited");

    let invalida = emitir_con_resultado(
        &e,
        &nota_id,
        ResultadoEmision::ErrorValidacion {
            errores: vec!["Campo obligatorio".to_owned()],
        },
    )
    .await;
    assert_eq!(invalida["status"], "validation_error");
    assert_eq!(invalida["result_code"], "provider_validation_failed");

    let desde_invalida = emitir_con_resultado(&e, &nota_id, no_enviada).await;
    assert_eq!(desde_invalida["status"], "validation_error");
    assert_eq!(
        desde_invalida["validation_errors"],
        json!(["Campo obligatorio"])
    );
}

#[tokio::test]
async fn emision_de_nota_autorizada_con_otra_clave_409_sin_preparar() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let nota_id = nota_en_borrador(&e).await;
    emitir_con_resultado(
        &e,
        &nota_id,
        resultado_nota_autorizada("ND-81", "cude-nd-81"),
    )
    .await;
    let preparadas = llamadas(&e.fabrica.estado.contadores.preparar_emision_nota_debito);

    let respuesta = emitir_nd_http(&e, &nota_id, &Uuid::new_v4().to_string()).await;

    let cuerpo = cuerpo_con_estado(respuesta, StatusCode::CONFLICT).await;
    assert_eq!(cuerpo["code"], "invalid_state");
    assert_eq!(
        cuerpo["detail"],
        "La nota débito no se puede emitir en su estado actual."
    );
    assert_eq!(
        llamadas(&e.fabrica.estado.contadores.preparar_emision_nota_debito),
        preparadas
    );
}

#[tokio::test]
async fn emision_de_borrador_no_emitible_422_sin_llamar_al_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let nota_id = nota_en_borrador(&e).await;
    sqlx::query("UPDATE empresas SET resolucion_fecha_hasta = '2025-12-31' WHERE id = $1")
        .bind(e.empresa)
        .execute(&e.admin)
        .await
        .expect("vencer resolucion");
    let emitidas = llamadas(&e.fabrica.estado.contadores.emitir);

    let respuesta = emitir_nd_http(&e, &nota_id, &Uuid::new_v4().to_string()).await;

    let cuerpo = cuerpo_con_estado(respuesta, StatusCode::UNPROCESSABLE_ENTITY).await;
    assert_eq!(cuerpo["code"], "debit_note_not_issuable");
    assert_eq!(
        llamadas(&e.fabrica.estado.contadores.preparar_emision_nota_debito),
        0
    );
    assert_eq!(llamadas(&e.fabrica.estado.contadores.emitir), emitidas);
    assert_eq!(fila_nota(&e, &nota_id).await.estado, "draft");
}

#[tokio::test]
async fn emision_con_falla_al_preparar_o_clave_de_otra_nota_no_emite() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");
    let primera = crear_nota_sobre(&e, factura_id).await;
    let segunda = crear_nota_sobre(&e, factura_id).await;
    let emitidas = llamadas(&e.fabrica.estado.contadores.emitir);

    e.fabrica
        .estado
        .fijar_preparar_error(ErrorProveedor::NoDisponible);
    let caida = emitir_nd_http(&e, &primera, &Uuid::new_v4().to_string()).await;
    assert_eq!(caida.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(fila_nota(&e, &primera).await.estado, "draft");
    assert_eq!(llamadas(&e.fabrica.estado.contadores.emitir), emitidas);

    let clave = Uuid::new_v4().to_string();
    e.fabrica
        .estado
        .encolar_emitir(vec![resultado_nota_autorizada("ND-82", "cude-nd-82")]);
    let emitida = emitir_nd_http(&e, &primera, &clave).await;
    assert_eq!(emitida.status(), StatusCode::ACCEPTED);
    let repetida = emitir_nd_http(&e, &segunda, &clave).await;
    let cuerpo = cuerpo_con_estado(repetida, StatusCode::CONFLICT).await;
    assert_eq!(cuerpo["code"], "idempotency_key_reused");
    assert_eq!(fila_nota(&e, &segunda).await.estado, "draft");
    assert_eq!(llamadas(&e.fabrica.estado.contadores.emitir), emitidas + 1);
}

#[tokio::test]
async fn respuesta_tardia_tras_liberar_solo_aplica_si_es_definitiva() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");

    let incierta_id = crear_nota_sobre(&e, factura_id).await;
    let retenida = retener_emision(&e, &incierta_id).await;
    liberar_con(&e, &incierta_id, Ok(EstadoRemoto::NoEncontrada)).await;
    let tardia = retenida.responder_con(&e, resultado_desconocido()).await;
    let cuerpo = cuerpo_con_estado(tardia, StatusCode::CONFLICT).await;
    assert_eq!(cuerpo["code"], "debit_note_state_changed");
    let fila = fila_nota(&e, &incierta_id).await;
    assert_eq!(fila.estado, "draft");
    assert!(fila.contenido_bloqueado);

    let autorizada_id = crear_nota_sobre(&e, factura_id).await;
    let retenida = retener_emision(&e, &autorizada_id).await;
    liberar_con(&e, &autorizada_id, Ok(EstadoRemoto::NoEncontrada)).await;
    let tardia = retenida
        .responder_con(&e, resultado_nota_autorizada("ND-83", "cude-nd-83"))
        .await;
    let cuerpo = cuerpo_con_estado(tardia, StatusCode::ACCEPTED).await;
    assert_eq!(cuerpo["status"], "authorized");
    assert_eq!(cuerpo["number"], "ND-83");
}

#[tokio::test]
async fn respuesta_tardia_de_un_intento_anterior_solo_aplica_si_autoriza() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let factura = crear_factura_autorizada(&e).await;
    let factura_id = factura["id"].as_str().expect("id factura");
    let casos = [
        (
            resultado_rechazado("envio-viejo"),
            StatusCode::CONFLICT,
            "unknown",
        ),
        (
            resultado_nota_autorizada("ND-84", "cude-nd-84"),
            StatusCode::ACCEPTED,
            "authorized",
        ),
    ];

    for (resultado_viejo, estado_http, estado_final) in casos {
        let nota_id = crear_nota_sobre(&e, factura_id).await;
        let retenida = retener_emision(&e, &nota_id).await;
        liberar_con(&e, &nota_id, Ok(EstadoRemoto::NoEncontrada)).await;
        emitir_con_resultado(&e, &nota_id, resultado_desconocido()).await;

        let tardia = retenida.responder_con(&e, resultado_viejo).await;

        assert_eq!(tardia.status(), estado_http);
        assert_eq!(fila_nota(&e, &nota_id).await.estado, estado_final);
    }
}
