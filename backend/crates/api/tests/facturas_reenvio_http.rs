mod support;

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use coral_infra::facturacion::{
    DatosAutorizacion, ErrorProveedor, EstadoRemoto, MotivoNoEnvio, ResultadoEmision,
};
use coral_infra::facturas::{RepositorioFacturas, RepositorioFacturasPostgres};
use serde_json::{json, Value};
use support::{
    borrador_ejemplo, crear_borrador, emitir, emitir_desconocido, preparar_emision,
    preparar_emision_con_espera, resultado_autorizado_default, resultado_rechazado,
    EscenarioEmision,
};
use uuid::Uuid;

const MOTIVO: &str = "Verificado en el portal de Matías: no aparece";

trait ComoAutorizada {
    fn into_autorizada(self) -> DatosAutorizacion;
}

impl ComoAutorizada for ResultadoEmision {
    fn into_autorizada(self) -> DatosAutorizacion {
        match self {
            ResultadoEmision::Autorizada(datos) => datos,
            otro => panic!("esperaba autorizada: {otro:?}"),
        }
    }
}

fn clave() -> String {
    Uuid::new_v4().to_string()
}

fn url(e: &EscenarioEmision, id: &str, sufijo: &str) -> String {
    format!("{}/companies/{}/invoices/{id}{sufijo}", e.base, e.empresa)
}

async fn id_de_borrador(e: &EscenarioEmision) -> String {
    crear_borrador(e).await["id"].as_str().unwrap().to_owned()
}

async fn emitir_con(e: &EscenarioEmision, id: &str, resultado: ResultadoEmision) -> Value {
    e.fabrica.estado.encolar_emitir(vec![resultado]);
    let resp = emitir(e, id, &clave()).await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    resp.json().await.expect("json")
}

async fn leer(e: &EscenarioEmision, id: &str) -> Value {
    e.cliente
        .get(url(e, id, ""))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json")
}

async fn editar(e: &EscenarioEmision, id: &str, cantidad: &str) -> (StatusCode, Value) {
    let resp = e
        .cliente
        .patch(url(e, id, ""))
        .bearer_auth(&e.token)
        .json(&borrador_ejemplo(cantidad, "10000", "19"))
        .send()
        .await
        .expect("patch");
    (resp.status(), resp.json().await.expect("json"))
}

async fn conciliar(e: &EscenarioEmision, id: &str) -> (StatusCode, Value) {
    let resp = e
        .cliente
        .post(url(e, id, "/reconcile"))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("reconcile");
    (resp.status(), resp.json().await.expect("json"))
}

async fn liberar(e: &EscenarioEmision, id: &str, token: &str, motivo: &str) -> (StatusCode, Value) {
    let resp = e
        .cliente
        .post(url(e, id, "/release"))
        .bearer_auth(token)
        .json(&json!({ "reason": motivo }))
        .send()
        .await
        .expect("release");
    (resp.status(), resp.json().await.expect("json"))
}

fn remoto(e: &EscenarioEmision, estado: Result<EstadoRemoto, ErrorProveedor>) {
    e.fabrica
        .estado
        .consultar_colas
        .lock()
        .unwrap()
        .push(estado);
}

async fn esperar_hasta(mut condicion: impl FnMut() -> bool) {
    let limite = tokio::time::Instant::now() + Duration::from_secs(10);
    while !condicion() {
        assert!(
            tokio::time::Instant::now() < limite,
            "la condicion no se cumplio a tiempo"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn emisiones(e: &EscenarioEmision) -> usize {
    e.fabrica.estado.contadores.emitir.load(Ordering::SeqCst)
}

fn envios(e: &EscenarioEmision) -> Vec<Option<String>> {
    e.fabrica.estado.envios_anteriores.lock().unwrap().clone()
}

fn autorizada_remota() -> EstadoRemoto {
    EstadoRemoto::Autorizada(resultado_autorizado_default().into_autorizada())
}

async fn dejar_en_submitting(e: &EscenarioEmision, id: &str) {
    let repositorio = RepositorioFacturasPostgres::nuevo(e.admin.clone());
    let factura_id = Uuid::parse_str(id).unwrap();
    let factura = repositorio
        .obtener(e.empresa, e.usuario, factura_id)
        .await
        .expect("leer")
        .expect("existe");
    repositorio
        .reservar_emision(
            e.empresa,
            e.usuario,
            factura_id,
            &clave(),
            factura.updated_at,
        )
        .await
        .expect("reservar");
}

async fn eventos(e: &EscenarioEmision, id: &str) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT evento FROM facturas_eventos WHERE factura_id = $1 ORDER BY created_at, id",
    )
    .bind(Uuid::parse_str(id).unwrap())
    .fetch_all(&e.admin)
    .await
    .expect("eventos")
}

#[tokio::test]
async fn error_de_validacion_se_corrige_y_reenvia_con_post() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let id = id_de_borrador(&e).await;
    let fallo = emitir_con(
        &e,
        &id,
        ResultadoEmision::ErrorValidacion {
            errores: vec!["customer.email: inválido".to_owned()],
        },
    )
    .await;
    assert_eq!(fallo["status"], "validation_error");
    assert_eq!(fallo["result_code"], "provider_validation_failed");
    assert_eq!(fallo["validation_errors"][0], "customer.email: inválido");

    let (estado, editada) = editar(&e, &id, "2").await;
    assert_eq!(estado, StatusCode::OK);
    assert_eq!(editada["status"], "validation_error");

    let autorizada = emitir_con(&e, &id, resultado_autorizado_default()).await;
    assert_eq!(autorizada["status"], "authorized");
    assert!(autorizada.get("validation_errors").is_none());
    assert_eq!(envios(&e), vec![None, None]);
}

#[tokio::test]
async fn rechazo_se_reenvia_con_patch_sobre_el_mismo_envio() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let id = id_de_borrador(&e).await;
    let rechazada = emitir_con(&e, &id, resultado_rechazado("envio-7")).await;
    assert_eq!(rechazada["status"], "rejected");
    assert_eq!(rechazada["result_code"], "dian_rejected");
    assert_eq!(editar(&e, &id, "3").await.0, StatusCode::OK);
    let autorizada = emitir_con(&e, &id, resultado_autorizado_default()).await;
    assert_eq!(autorizada["status"], "authorized");
    assert_eq!(envios(&e), vec![None, Some("envio-7".to_owned())]);
    let intentos: Vec<(String, String)> = sqlx::query_as(
        "SELECT metodo, estado_previo FROM facturas_intentos WHERE factura_id = $1
         ORDER BY created_at",
    )
    .bind(Uuid::parse_str(&id).unwrap())
    .fetch_all(&e.admin)
    .await
    .expect("intentos");
    assert_eq!(
        intentos,
        vec![
            ("post".to_owned(), "draft".to_owned()),
            ("patch".to_owned(), "rejected".to_owned())
        ]
    );
}

#[tokio::test]
async fn token_rechazado_no_quema_el_borrador_ni_la_clave() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let id = id_de_borrador(&e).await;
    let primera = clave();
    e.fabrica
        .estado
        .encolar_emitir(vec![ResultadoEmision::NoEnviada(
            MotivoNoEnvio::Autenticacion,
        )]);
    let resp: Value = emitir(&e, &id, &primera).await.json().await.expect("json");
    assert_eq!(resp["status"], "draft");
    assert_eq!(resp["result_code"], "provider_auth_failed");

    let repetida: Value = emitir(&e, &id, &primera).await.json().await.expect("json");
    assert_eq!(repetida["status"], "draft");
    assert_eq!(emisiones(&e), 1);

    assert_eq!(editar(&e, &id, "2").await.0, StatusCode::OK);
    let autorizada = emitir_con(&e, &id, resultado_autorizado_default()).await;
    assert_eq!(autorizada["status"], "authorized");
    assert_eq!(emisiones(&e), 2);

    let vieja: Value = emitir(&e, &id, &primera).await.json().await.expect("json");
    assert_eq!(vieja["status"], "authorized");
    assert_eq!(emisiones(&e), 2);
}

#[tokio::test]
async fn codigos_sin_envio_restauran_el_estado_previo() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let id = id_de_borrador(&e).await;
    emitir_con(&e, &id, resultado_rechazado("envio-9")).await;
    for motivo in [
        MotivoNoEnvio::SinCupo,
        MotivoNoEnvio::Prohibido,
        MotivoNoEnvio::SinResolucion,
        MotivoNoEnvio::Limite,
    ] {
        let resp = emitir_con(&e, &id, ResultadoEmision::NoEnviada(motivo)).await;
        assert_eq!(resp["status"], "rejected");
        assert_eq!(resp["result_code"], motivo.codigo());
    }
    assert!(eventos(&e, &id)
        .await
        .contains(&"emision_no_enviada".to_owned()));
}

#[tokio::test]
async fn dos_reenvios_simultaneos_emiten_una_sola_vez() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let id = id_de_borrador(&e).await;
    emitir_con(&e, &id, resultado_rechazado("envio-2")).await;
    *e.fabrica.estado.demora_emitir.lock().unwrap() = Some(Duration::from_millis(200));
    e.fabrica
        .estado
        .encolar_emitir(vec![resultado_autorizado_default()]);
    let (clave_a, clave_b) = (clave(), clave());
    let (a, b) = tokio::join!(emitir(&e, &id, &clave_a), emitir(&e, &id, &clave_b));
    let mut estados = [a.status(), b.status()];
    estados.sort();
    assert_eq!(estados, [StatusCode::ACCEPTED, StatusCode::CONFLICT]);
    assert_eq!(emisiones(&e), 2);
}

#[tokio::test]
async fn conciliar_antes_de_la_espera_no_libera() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let id = id_de_borrador(&e).await;
    emitir_con(&e, &id, support::resultado_desconocido()).await;
    remoto(&e, Ok(EstadoRemoto::NoEncontrada));
    let (estado, factura) = conciliar(&e, &id).await;
    assert_eq!(estado, StatusCode::OK);
    assert_eq!(factura["status"], "unknown");
    assert_eq!(factura["result_code"], "awaiting_confirmation");
}

#[tokio::test]
async fn conciliar_sin_registro_vuelve_a_borrador_editable() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    for dejar_colgada in [false, true] {
        let id = id_de_borrador(&e).await;
        if dejar_colgada {
            dejar_en_submitting(&e, &id).await;
        } else {
            emitir_con(&e, &id, support::resultado_desconocido()).await;
        }
        remoto(&e, Ok(EstadoRemoto::NoEncontrada));
        let (estado, factura) = conciliar(&e, &id).await;
        assert_eq!(estado, StatusCode::OK);
        assert_eq!(factura["status"], "draft");
        assert_eq!(factura["result_code"], "not_registered");
        assert_eq!(factura["content_locked"], false);
        assert_eq!(editar(&e, &id, "2").await.0, StatusCode::OK);
    }
}

#[tokio::test]
async fn un_envio_informado_por_matias_no_se_libera_solo() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let id = id_de_borrador(&e).await;
    emitir_con(
        &e,
        &id,
        ResultadoEmision::Desconocida {
            codigo: "provider_bad_request",
            motivo: "uuid ya usado",
            referencia_proveedor: Some("envio-5".to_owned()),
        },
    )
    .await;
    remoto(&e, Ok(EstadoRemoto::NoEncontrada));
    let factura = conciliar(&e, &id).await.1;
    assert_eq!(factura["status"], "unknown");
    assert_eq!(factura["result_code"], "record_expected");
}

#[tokio::test]
async fn sin_respuesta_mantiene_por_confirmar_y_permite_reintentar() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let id = id_de_borrador(&e).await;
    dejar_en_submitting(&e, &id).await;
    remoto(&e, Err(ErrorProveedor::TokenInvalido));
    let (estado, error) = conciliar(&e, &id).await;
    assert_eq!(estado, StatusCode::CONFLICT);
    assert_eq!(error["code"], "token_invalid");
    let factura = leer(&e, &id).await;
    assert_eq!(factura["status"], "unknown");
    assert_eq!(factura["result_code"], "provider_unavailable");
    remoto(&e, Ok(autorizada_remota()));
    assert_eq!(conciliar(&e, &id).await.1["status"], "authorized");
    assert_eq!(emisiones(&e), 0);
}

#[tokio::test]
async fn en_proceso_mueve_la_colgada_a_por_confirmar() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let id = id_de_borrador(&e).await;
    dejar_en_submitting(&e, &id).await;
    remoto(&e, Ok(EstadoRemoto::EnProceso));
    let factura = conciliar(&e, &id).await.1;
    assert_eq!(factura["status"], "unknown");
    assert_eq!(factura["result_code"], "provider_processing");
}

#[tokio::test]
async fn solo_el_admin_libera_y_queda_auditado() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let id = id_de_borrador(&e).await;
    emitir_con(&e, &id, support::resultado_desconocido()).await;

    let (estado, error) = liberar(&e, &id, &e.token_facturador, MOTIVO).await;
    assert_eq!(estado, StatusCode::FORBIDDEN);
    assert_eq!(error["code"], "forbidden");
    let (estado, error) = liberar(&e, &id, &e.token, "corto").await;
    assert_eq!(estado, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["code"], "validation_failed");
    assert_eq!(
        liberar(&e, &id, &e.token_ext, MOTIVO).await.0,
        StatusCode::NOT_FOUND
    );

    remoto(&e, Ok(EstadoRemoto::EnProceso));
    let (estado, factura) = liberar(&e, &id, &e.token, MOTIVO).await;
    assert_eq!(estado, StatusCode::OK);
    assert_eq!(factura["status"], "draft");
    assert_eq!(factura["result_code"], "released_by_admin");
    assert_eq!(factura["content_locked"], true);

    let (actor, detalle): (Uuid, Value) = sqlx::query_as(
        "SELECT actor_id, detalle FROM auditoria
         WHERE empresa_id = $1 AND accion = 'factura.liberada'",
    )
    .bind(e.empresa)
    .fetch_one(&e.admin)
    .await
    .expect("auditoria");
    assert_eq!(actor, e.usuario);
    assert_eq!(detalle["motivo"], MOTIVO);
    assert_eq!(detalle["estado_anterior"], "unknown");
    assert_eq!(detalle["estado_nuevo"], "draft");

    let (estado, error) = editar(&e, &id, "9").await;
    assert_eq!(estado, StatusCode::CONFLICT);
    assert_eq!(error["code"], "content_locked");
    assert_eq!(leer(&e, &id).await["payload"]["items"][0]["quantity"], "1");

    let autorizada = emitir_con(&e, &id, resultado_autorizado_default()).await;
    assert_eq!(autorizada["status"], "authorized");
    assert_eq!(autorizada["content_locked"], false);
}

#[tokio::test]
async fn una_liberada_puede_conciliarse_como_autorizada() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let id = id_de_borrador(&e).await;
    emitir_con(&e, &id, support::resultado_desconocido()).await;
    remoto(&e, Err(ErrorProveedor::NoDisponible));
    assert_eq!(
        liberar(&e, &id, &e.token, MOTIVO).await.1["status"],
        "draft"
    );
    remoto(&e, Ok(autorizada_remota()));
    assert_eq!(conciliar(&e, &id).await.1["status"], "authorized");
    assert_eq!(emisiones(&e), 1);
}

#[tokio::test]
async fn liberar_respeta_lo_que_matias_ya_tiene() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let id = id_de_borrador(&e).await;
    emitir_con(&e, &id, support::resultado_desconocido()).await;
    remoto(&e, Ok(autorizada_remota()));
    let (estado, factura) = liberar(&e, &id, &e.token, MOTIVO).await;
    assert_eq!(estado, StatusCode::OK);
    assert_eq!(factura["status"], "authorized");
    assert_eq!(
        liberar(&e, &id, &e.token, MOTIVO).await.1["code"],
        "invalid_state"
    );
}

#[tokio::test]
async fn una_autorizacion_incompleta_permanente_tambien_se_puede_liberar() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let id = id_de_borrador(&e).await;
    emitir_con(&e, &id, support::resultado_desconocido()).await;
    let mut datos = resultado_autorizado_default().into_autorizada();
    datos.cufe = None;
    remoto(&e, Ok(EstadoRemoto::Autorizada(datos)));
    let factura = liberar(&e, &id, &e.token, MOTIVO).await.1;
    assert_eq!(factura["status"], "draft");
    assert_eq!(factura["content_locked"], true);
}

#[tokio::test]
async fn no_se_libera_un_envio_reciente() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let id = id_de_borrador(&e).await;
    dejar_en_submitting(&e, &id).await;
    let (estado, error) = liberar(&e, &id, &e.token, MOTIVO).await;
    assert_eq!(estado, StatusCode::CONFLICT);
    assert_eq!(error["code"], "emission_in_progress");
    assert_eq!(leer(&e, &id).await["status"], "submitting");
}

#[tokio::test]
async fn liberacion_en_carrera_con_conciliacion_no_pierde_la_autorizacion() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    for vuelta in 0..10 {
        let id = id_de_borrador(&e).await;
        emitir_con(&e, &id, support::resultado_desconocido()).await;
        e.fabrica.estado.consultar_colas.lock().unwrap().clear();
        let mut datos = resultado_autorizado_default().into_autorizada();
        datos.numero = Some(format!("FV-CARRERA-{vuelta}"));
        remoto(&e, Ok(EstadoRemoto::Autorizada(datos)));
        remoto(&e, Ok(EstadoRemoto::EnProceso));
        let (_, _) = tokio::join!(liberar(&e, &id, &e.token, MOTIVO), conciliar(&e, &id));
        assert_eq!(
            leer(&e, &id).await["status"],
            "authorized",
            "vuelta {vuelta}"
        );
    }
    assert_eq!(emisiones(&e), 10);
}

#[tokio::test]
async fn resultado_tardio_de_un_envio_viejo_no_pisa_el_reenvio() {
    let Some(e) = preparar_emision_con_espera(Duration::ZERO).await else {
        return;
    };
    let id = id_de_borrador(&e).await;
    let compuerta = Arc::new(tokio::sync::Notify::new());
    *e.fabrica.estado.compuerta_emitir.lock().unwrap() = Some(compuerta.clone());
    e.fabrica
        .estado
        .encolar_emitir(vec![resultado_rechazado("envio-viejo")]);
    let clave_vieja = clave();
    let tardia = emitir(&e, &id, &clave_vieja);
    let relevo = async {
        esperar_hasta(|| emisiones(&e) == 1).await;
        remoto(&e, Ok(EstadoRemoto::NoEncontrada));
        assert_eq!(conciliar(&e, &id).await.1["status"], "draft");
        dejar_en_submitting(&e, &id).await;
        compuerta.notify_one();
    };
    let (respuesta, ()) = tokio::join!(tardia, relevo);
    assert_eq!(respuesta.status(), StatusCode::CONFLICT);
    let error: Value = respuesta.json().await.expect("json");
    assert_eq!(error["code"], "invoice_state_changed");
    let factura = leer(&e, &id).await;
    assert_eq!(factura["status"], "submitting");
}

#[tokio::test]
async fn una_desconocida_no_se_reenvia() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let id = id_de_borrador(&e).await;
    e.fabrica.estado.encolar_emitir(emitir_desconocido());
    emitir(&e, &id, &clave()).await;
    let resp = emitir(&e, &id, &clave()).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    assert_eq!(
        resp.json::<Value>().await.expect("json")["code"],
        "invalid_state"
    );
    assert_eq!(emisiones(&e), 1);
}
