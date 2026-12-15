mod support;

use std::io::Write;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::StatusCode;
use coral_infra::db::crear_pool;
use coral_infra::facturacion::ErrorProveedor;
use serde_json::Value;
use support::{
    borrador_ejemplo, crear_borrador, emitir, emitir_autorizada_sin_cufe, emitir_desconocido,
    emitir_rechazado, preparar_emision, preparar_pool_app, resultado_iva_vacio, EscenarioEmision,
};
use tracing_subscriber::layer::SubscriberExt;
use uuid::Uuid;

#[tokio::test]
async fn emision_sin_clave_idempotencia_400_sin_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let resp = e
        .cliente
        .post(url_issue(&e, inv["id"].as_str().unwrap()))
        .bearer_auth(&e.token)
        .json(&serde_json::json!({}))
        .send()
        .await
        .expect("issue");
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_sin_proveedor(&e);
}

#[tokio::test]
async fn emision_clave_idempotencia_invalida_400() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let larga = "k".repeat(129);
    let resp = emitir(&e, inv["id"].as_str().unwrap(), &larga).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let json: Value = resp.json().await.expect("json");
    assert_eq!(json["detail"], "Idempotency-Key inválido.");
    assert_sin_proveedor(&e);
}

#[tokio::test]
async fn emision_autorizada_sin_cufe_queda_unknown() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    e.fabrica
        .estado
        .encolar_emitir(emitir_autorizada_sin_cufe());
    let inv = crear_borrador(&e).await;
    let resp = emitir(&e, inv["id"].as_str().unwrap(), &Uuid::new_v4().to_string()).await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    let json: Value = resp.json().await.expect("json");
    assert_eq!(json["status"], "unknown");
    assert_eq!(
        json["provider_message"],
        "El proveedor autorizó sin número o CUFE; use Conciliar más tarde."
    );
}

#[tokio::test]
async fn emision_clave_vacia_400_sin_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let resp = emitir(&e, inv["id"].as_str().unwrap(), "   ").await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let json: Value = resp.json().await.expect("json");
    assert_eq!(json["detail"], "Falta el encabezado Idempotency-Key.");
    assert_sin_proveedor(&e);
}

#[tokio::test]
async fn emision_autorizada_202_y_un_emitir() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let clave = Uuid::new_v4().to_string();
    let resp = emitir(&e, inv["id"].as_str().unwrap(), &clave).await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    let cuerpo: Value = resp.json().await.expect("json");
    assert_eq!(cuerpo["status"], "authorized");
    assert_eq!(cuerpo["number"], "FV-1");
    assert_eq!(cuerpo["documents"]["pdf"], true);
    assert_eq!(contador_emitir(&e), 1);
}

#[tokio::test]
async fn emision_misma_clave_no_reemite_ni_prepara() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let clave = Uuid::new_v4().to_string();
    let id = inv["id"].as_str().unwrap();
    let primero = emitir(&e, id, &clave).await;
    let cuerpo1: Value = primero.json().await.expect("json");
    let segundo = emitir(&e, id, &clave).await;
    let cuerpo2: Value = segundo.json().await.expect("json");
    assert_eq!(cuerpo1, cuerpo2);
    assert_eq!(contador_emitir(&e), 1);
    assert_eq!(
        e.fabrica
            .estado
            .contadores
            .preparar_emision
            .load(Ordering::SeqCst),
        1
    );
}

#[tokio::test]
async fn emision_concurrencia_misma_clave_un_emitir() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap().to_owned();
    let clave = Uuid::new_v4().to_string();
    let mut tareas = Vec::new();
    for _ in 0..5 {
        let cli = e.cliente.clone();
        let base = e.base.clone();
        let emp = e.empresa;
        let tok = e.token.clone();
        let id_c = id.clone();
        let clave_c = clave.clone();
        tareas.push(tokio::spawn(async move {
            cli.post(format!("{base}/companies/{emp}/invoices/{id_c}/issue"))
                .bearer_auth(tok)
                .header("Idempotency-Key", clave_c)
                .json(&serde_json::json!({}))
                .send()
                .await
                .expect("issue")
                .status()
        }));
    }
    for t in tareas {
        assert!(t.await.expect("join").is_success());
    }
    assert_eq!(contador_emitir(&e), 1);
}

#[tokio::test]
async fn emision_clave_distinta_despues_autorizada_409() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;
    let otra = emitir(&e, id, &Uuid::new_v4().to_string()).await;
    assert_eq!(otra.status(), StatusCode::CONFLICT);
    assert_eq!(contador_emitir(&e), 1);
}

#[tokio::test]
async fn emision_patch_despues_autorizada_409() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;
    let patch = e
        .cliente
        .patch(format!(
            "{}/companies/{}/invoices/{}",
            e.base, e.empresa, id
        ))
        .bearer_auth(&e.token)
        .json(&borrador_ejemplo("1", "10", "19"))
        .send()
        .await
        .expect("patch");
    assert_eq!(patch.status(), StatusCode::CONFLICT);
    assert_eq!(contador_emitir(&e), 1);
}

#[tokio::test]
async fn emision_rechazada_y_desconocida() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    e.fabrica.estado.encolar_emitir(emitir_rechazado());
    let inv = crear_borrador(&e).await;
    let rech = emitir(&e, inv["id"].as_str().unwrap(), &Uuid::new_v4().to_string()).await;
    let json_rech: Value = rech.json().await.expect("json");
    assert_eq!(json_rech["status"], "rejected");
    assert_eq!(json_rech["provider_message"], "rechazo proveedor");
    e.fabrica.estado.encolar_emitir(emitir_desconocido());
    let inv2 = crear_borrador(&e).await;
    let unk = emitir(
        &e,
        inv2["id"].as_str().unwrap(),
        &Uuid::new_v4().to_string(),
    )
    .await;
    let json_unk: Value = unk.json().await.expect("json");
    assert_eq!(json_unk["status"], "unknown");
    assert_eq!(
        json_unk["provider_message"],
        "Resultado de emisión incierto; use Conciliar para consultar el estado."
    );
}

#[tokio::test]
async fn emision_iva_sin_reporte_proveedor_nota_y_warn() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    e.fabrica.estado.encolar_emitir(vec![resultado_iva_vacio()]);
    let logs = Arc::new(Mutex::new(Vec::new()));
    let cap = Arc::clone(&logs);
    let sub = tracing_subscriber::registry().with(tracing_subscriber::fmt::layer().with_writer(
        move || CapWriter {
            buf: Arc::clone(&cap),
        },
    ));
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::sink)
        .with_env_filter("trace")
        .try_init();
    let _g = tracing::subscriber::set_default(sub);
    let inv = crear_borrador(&e).await;
    let resp = emitir(&e, inv["id"].as_str().unwrap(), &Uuid::new_v4().to_string()).await;
    let json: Value = resp.json().await.expect("json");
    let msg = json["provider_message"].as_str().unwrap_or("");
    assert!(msg.contains("El proveedor no reportó impuestos"));
    let texto = String::from_utf8(logs.lock().unwrap().clone()).unwrap();
    assert!(texto.contains("impuesto_calculado"));
    assert!(texto.contains("factura_id"));
}

#[tokio::test]
async fn emision_sin_token_409_borrador_sin_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    sqlx::query("DELETE FROM secretos_empresa WHERE empresa_id = $1")
        .bind(e.empresa)
        .execute(&e.admin)
        .await
        .expect("borrar token");
    let inv = crear_borrador(&e).await;
    let resp = emitir(&e, inv["id"].as_str().unwrap(), &Uuid::new_v4().to_string()).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    assert_sin_proveedor(&e);
    let got = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/{}",
            e.base,
            e.empresa,
            inv["id"].as_str().unwrap()
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("get");
    let json: Value = got.json().await.expect("json");
    assert_eq!(json["status"], "draft");
}

#[tokio::test]
async fn emision_sin_resolucion_409() {
    let Some(database_url) = support::url_base_de_pruebas() else {
        return;
    };
    let admin = crear_pool(&database_url).await.expect("admin");
    let app_pool = preparar_pool_app(&admin, &database_url).await;
    let (verificador, clave) = support::crear_verificador_y_clave();
    let empresa = Uuid::new_v4();
    let usuario = Uuid::new_v4();
    let nit = format!("9{:08}", rand::random::<u32>() % 100_000_000);
    support::insertar_empresa(&app_pool, empresa, &nit, usuario, "admin").await;
    sqlx::query(
        "INSERT INTO secretos_empresa (empresa_id, tipo, valor_cifrado, nonce) VALUES ($1, 'matias_token', $2, $3) ON CONFLICT DO NOTHING",
    )
    .bind(empresa)
    .bind(vec![0_u8; 8])
    .bind([0_u8; 12].as_slice())
    .execute(&admin)
    .await
    .expect("token");
    let fabrica = support::FabricaProveedorFalsa::nueva();
    let estado = support::estado_con_postgres(verificador, app_pool.clone(), Arc::clone(&fabrica));
    let (base, _srv) = support::servir(estado, vec![]).await;
    let token = support::firmar_token(&clave, usuario, None, support::ahora_unix() + 600);
    let cliente = reqwest::Client::new();
    let crear = cliente
        .post(format!("{base}/companies/{empresa}/invoices"))
        .bearer_auth(&token)
        .json(&borrador_ejemplo("1", "10", "19"))
        .send()
        .await
        .expect("crear");
    let inv: Value = crear.json().await.expect("json");
    let resp = cliente
        .post(format!(
            "{base}/companies/{empresa}/invoices/{}/issue",
            inv["id"].as_str().unwrap()
        ))
        .bearer_auth(&token)
        .header("Idempotency-Key", Uuid::new_v4().to_string())
        .json(&serde_json::json!({}))
        .send()
        .await
        .expect("issue");
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    assert_eq!(
        fabrica
            .estado
            .contadores
            .para_empresa
            .load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn emision_preparar_no_disponible_502_borrador() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    e.fabrica
        .estado
        .fijar_preparar_error(ErrorProveedor::NoDisponible);
    let inv = crear_borrador(&e).await;
    let resp = emitir(&e, inv["id"].as_str().unwrap(), &Uuid::new_v4().to_string()).await;
    assert_eq!(resp.status(), StatusCode::BAD_GATEWAY);
    let got = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/{}",
            e.base,
            e.empresa,
            inv["id"].as_str().unwrap()
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("get");
    let json: Value = got.json().await.expect("json");
    assert_eq!(json["status"], "draft");
    assert!(json.get("id").is_some());
}

#[tokio::test]
async fn emision_usa_borrador_actualizado_antes_de_reservar() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    let patch = e
        .cliente
        .patch(format!(
            "{}/companies/{}/invoices/{}",
            e.base, e.empresa, id
        ))
        .bearer_auth(&e.token)
        .json(&borrador_ejemplo("9", "10", "19"))
        .send()
        .await
        .expect("patch");
    assert_eq!(patch.status(), StatusCode::OK);
    emitir(&e, id, &Uuid::new_v4().to_string()).await;
    let cantidad = e
        .fabrica
        .estado
        .ultima_cantidad_emitida
        .lock()
        .unwrap()
        .clone()
        .expect("cantidad");
    assert_eq!(cantidad, "9");
}

#[tokio::test]
async fn emision_clave_distinta_tras_desconocida_409_sin_emitir() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    e.fabrica.estado.encolar_emitir(emitir_desconocido());
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    emitir(&e, id, &Uuid::new_v4().to_string()).await;
    let emitir_antes = contador_emitir(&e);
    let otra = emitir(&e, id, &Uuid::new_v4().to_string()).await;
    assert_eq!(otra.status(), StatusCode::CONFLICT);
    assert_eq!(contador_emitir(&e), emitir_antes);
}

#[tokio::test]
async fn emision_misma_clave_tras_desconocida_no_reemite() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    e.fabrica.estado.encolar_emitir(emitir_desconocido());
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    let clave = Uuid::new_v4().to_string();
    emitir(&e, id, &clave).await;
    let emitir_antes = contador_emitir(&e);
    emitir(&e, id, &clave).await;
    assert_eq!(contador_emitir(&e), emitir_antes);
}

#[tokio::test]
async fn emision_misma_clave_tras_rechazada_no_reemite() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    e.fabrica.estado.encolar_emitir(emitir_rechazado());
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    let clave = Uuid::new_v4().to_string();
    emitir(&e, id, &clave).await;
    let emitir_antes = contador_emitir(&e);
    emitir(&e, id, &clave).await;
    assert_eq!(contador_emitir(&e), emitir_antes);
}

#[tokio::test]
async fn emision_no_miembro_404_sin_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let resp = e
        .cliente
        .post(url_issue(&e, inv["id"].as_str().unwrap()))
        .bearer_auth(&e.token_ext)
        .header("Idempotency-Key", Uuid::new_v4().to_string())
        .json(&serde_json::json!({}))
        .send()
        .await
        .expect("issue");
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    assert_sin_proveedor(&e);
}

fn contador_emitir(e: &EscenarioEmision) -> usize {
    e.fabrica.estado.contadores.emitir.load(Ordering::SeqCst)
}

fn url_issue(e: &EscenarioEmision, id: &str) -> String {
    format!("{}/companies/{}/invoices/{}/issue", e.base, e.empresa, id)
}

fn assert_sin_proveedor(e: &EscenarioEmision) {
    let c = &e.fabrica.estado.contadores;
    assert_eq!(c.para_empresa.load(Ordering::SeqCst), 0);
    assert_eq!(c.preparar_emision.load(Ordering::SeqCst), 0);
    assert_eq!(c.emitir.load(Ordering::SeqCst), 0);
}

struct CapWriter {
    buf: Arc<Mutex<Vec<u8>>>,
}

impl Write for CapWriter {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.buf.lock().unwrap().extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

async fn leer_factura(e: &EscenarioEmision, id: &str) -> Value {
    e.cliente
        .get(format!(
            "{}/companies/{}/invoices/{}",
            e.base, e.empresa, id
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("detalle")
        .json()
        .await
        .expect("json")
}

#[tokio::test]
async fn emision_termina_aunque_el_cliente_se_desconecte() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap();
    *e.fabrica.estado.demora_emitir.lock().unwrap() = Some(Duration::from_millis(600));
    let peticion = e
        .cliente
        .post(format!(
            "{}/companies/{}/invoices/{}/issue",
            e.base, e.empresa, id
        ))
        .bearer_auth(&e.token)
        .header("Idempotency-Key", Uuid::new_v4().to_string())
        .send();
    let abandonada = tokio::spawn(peticion);
    esperar_hasta(|| contador_emitir(&e) == 1).await;
    abandonada.abort();
    assert!(abandonada
        .await
        .expect_err("el cliente se desconecta")
        .is_cancelled());
    let limite = tokio::time::Instant::now() + LIMITE_ESPERA;
    while leer_factura(&e, id).await["status"] == "submitting"
        && tokio::time::Instant::now() < limite
    {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(leer_factura(&e, id).await["status"], "authorized");
    assert_eq!(contador_emitir(&e), 1);
}

const LIMITE_ESPERA: Duration = Duration::from_secs(10);

async fn esperar_hasta(mut condicion: impl FnMut() -> bool) {
    let limite = tokio::time::Instant::now() + LIMITE_ESPERA;
    while !condicion() {
        assert!(
            tokio::time::Instant::now() < limite,
            "la condicion no se cumplio a tiempo"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn emision_sin_datos_requeridos_deja_borrador_sin_llamar_proveedor() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let casos = [
        ("/customer/email", "", "correo"),
        ("/customer/document_number", "900.111.222-7", "dígitos"),
        ("/items/0/unit_price", "0", "mayor que cero"),
        ("/issue_date", "2031-01-01", "vigencia"),
    ];
    for (campo, valor, mensaje) in casos {
        let mut borrador = borrador_ejemplo("1", "10000", "19");
        *borrador.pointer_mut(campo).expect("campo") = Value::from(valor);
        let creada: Value = e
            .cliente
            .post(format!("{}/companies/{}/invoices", e.base, e.empresa))
            .bearer_auth(&e.token)
            .json(&borrador)
            .send()
            .await
            .expect("crear")
            .json()
            .await
            .expect("json");
        let id = creada["id"].as_str().expect("id");
        let resp = emitir(&e, id, &Uuid::new_v4().to_string()).await;
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY, "{campo}");
        let cuerpo: Value = resp.json().await.expect("json");
        assert!(
            cuerpo["detail"].as_str().unwrap().contains(mensaje),
            "{campo}"
        );
        assert_eq!(leer_factura(&e, id).await["status"], "draft");
    }
    let contadores = &e.fabrica.estado.contadores;
    assert_eq!(contadores.para_empresa.load(Ordering::SeqCst), 0);
    assert_eq!(contador_emitir(&e), 0);
}

#[tokio::test]
async fn json_con_tipo_incorrecto_indica_el_campo() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let mut borrador = borrador_ejemplo("1", "10000", "19");
    borrador["items"][0]["quantity"] = Value::from(1);
    let resp = e
        .cliente
        .post(format!("{}/companies/{}/invoices", e.base, e.empresa))
        .bearer_auth(&e.token)
        .json(&borrador)
        .send()
        .await
        .expect("crear");
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let cuerpo: Value = resp.json().await.expect("json");
    assert_eq!(
        cuerpo["detail"][0]["loc"],
        serde_json::json!(["body", "items", 0, "quantity"])
    );
}

async fn pasar_a_produccion(e: &EscenarioEmision) -> String {
    sqlx::query_scalar("UPDATE empresas SET ambiente = 'produccion' WHERE id = $1 RETURNING nit")
        .bind(e.empresa)
        .fetch_one(&e.admin)
        .await
        .expect("ambiente")
}

#[tokio::test]
async fn en_produccion_no_se_emite_sin_verificar_el_nit_del_token() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let nit = pasar_a_produccion(&e).await;
    let inv = crear_borrador(&e).await;
    let id = inv["id"].as_str().unwrap().to_owned();
    let estado = &e.fabrica.estado;
    let casos = [
        (None, StatusCode::CONFLICT, "token_nit_mismatch"),
        (
            Some(ErrorProveedor::TokenInvalido),
            StatusCode::CONFLICT,
            "token_invalid",
        ),
        (
            Some(ErrorProveedor::NoDisponible),
            StatusCode::SERVICE_UNAVAILABLE,
            "provider_unavailable",
        ),
        (
            Some(ErrorProveedor::RespuestaInvalida),
            StatusCode::SERVICE_UNAVAILABLE,
            "provider_unavailable",
        ),
    ];
    *estado.titular.lock().unwrap() = "111111111".to_owned();
    for (error, esperado, codigo) in casos {
        if let Some(error) = error {
            estado.fijar_titular_error(error);
        }
        let resp = emitir(&e, &id, "clave-titular").await;
        assert_eq!(resp.status(), esperado, "{codigo}");
        let cuerpo: Value = resp.json().await.expect("json");
        assert_eq!(cuerpo["code"], codigo);
        assert!(cuerpo["detail"].is_string());
    }
    assert_eq!(estado.contadores.preparar_emision.load(Ordering::SeqCst), 0);
    assert_eq!(estado.contadores.emitir.load(Ordering::SeqCst), 0);
    let guardado: String = sqlx::query_scalar("SELECT estado FROM facturas WHERE id = $1::uuid")
        .bind(&id)
        .fetch_one(&e.admin)
        .await
        .expect("estado");
    assert_eq!(guardado, "draft");

    *estado.titular.lock().unwrap() = nit;
    let resp = emitir(&e, &id, "clave-titular").await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    assert_eq!(estado.contadores.emitir.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn en_sandbox_no_se_consulta_el_titular_al_emitir() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    let inv = crear_borrador(&e).await;
    let resp = emitir(&e, inv["id"].as_str().unwrap(), "clave-sandbox").await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    let consultas = &e.fabrica.estado.contadores.nit_titular;
    assert_eq!(consultas.load(Ordering::SeqCst), 0);
}
