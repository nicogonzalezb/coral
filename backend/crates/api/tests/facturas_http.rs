#![allow(dead_code)]

mod support;

use std::io::Write;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use axum::http::{header, StatusCode};
use coral_infra::db::crear_pool;
use coral_infra::facturas::{RepositorioFacturas, RepositorioFacturasPostgres};
use serde_json::Value;
use support::{
    ahora_unix, borrador_ejemplo, crear_borrador, crear_verificador_y_clave, emitir,
    emitir_desconocido, firmar_token, insertar_empresa, preparar_emision, preparar_pool_app,
    servir, url_base_de_pruebas, FabricaProveedorFalsa, CUERPO_NO_ENCONTRADO, ORIGEN_PERMITIDO,
};
use uuid::Uuid;

struct Escenario {
    base: String,
    _servidor: tokio::task::JoinHandle<()>,
    cliente: reqwest::Client,
    token: String,
    token_b: String,
    empresa_a: Uuid,
    empresa_b: Uuid,
    usuario: Uuid,
    usuario_b: Uuid,
    externo: Uuid,
    token_ext: String,
    fabrica: Arc<FabricaProveedorFalsa>,
    pool: sqlx::PgPool,
}

async fn preparar() -> Option<Escenario> {
    let database_url = url_base_de_pruebas()?;
    let admin = crear_pool(&database_url).await.expect("admin pool");
    let app_pool = preparar_pool_app(&admin, &database_url).await;
    let (verificador, clave) = crear_verificador_y_clave();
    let empresa_a = Uuid::new_v4();
    let empresa_b = Uuid::new_v4();
    let usuario = Uuid::new_v4();
    let usuario_b = Uuid::new_v4();
    let externo = Uuid::new_v4();
    insertar_empresa(
        &app_pool,
        empresa_a,
        &format!("{:09}", empresa_a.as_u128() % 1_000_000_000),
        usuario,
        "admin",
    )
    .await;
    insertar_empresa(
        &app_pool,
        empresa_b,
        &format!("{:09}", empresa_b.as_u128() % 1_000_000_000),
        usuario_b,
        "admin",
    )
    .await;
    agregar_membresia(&app_pool, empresa_b, usuario, "facturador").await;
    let fabrica = FabricaProveedorFalsa::nueva();
    let estado = support::estado_con_postgres(verificador, app_pool.clone(), Arc::clone(&fabrica));
    let (base, servidor) = servir(
        estado,
        vec![header::HeaderValue::from_static(ORIGEN_PERMITIDO)],
    )
    .await;
    let token = firmar_token(&clave, usuario, Some("api@coral.test"), ahora_unix() + 600);
    let token_b = firmar_token(&clave, usuario_b, None, ahora_unix() + 600);
    let token_ext = firmar_token(&clave, externo, None, ahora_unix() + 600);
    Some(Escenario {
        base,
        _servidor: servidor,
        cliente: reqwest::Client::new(),
        token,
        token_b,
        empresa_a,
        empresa_b,
        usuario,
        usuario_b,
        externo,
        token_ext,
        fabrica,
        pool: app_pool,
    })
}

async fn agregar_membresia(pool: &sqlx::PgPool, empresa_id: Uuid, usuario_id: Uuid, rol: &str) {
    use coral_domain::ContextoTenant;
    use coral_infra::db::iniciar_tx_tenant;
    let mut tx = iniciar_tx_tenant(pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx");
    sqlx::query("INSERT INTO usuarios_empresa (empresa_id, usuario_id, rol) VALUES ($1, $2, $3)")
        .bind(empresa_id)
        .bind(usuario_id)
        .bind(rol)
        .execute(&mut *tx)
        .await
        .expect("membresia extra");
    tx.commit().await.expect("commit");
}

async fn cuerpo_texto(respuesta: reqwest::Response) -> String {
    respuesta.text().await.expect("texto")
}

#[tokio::test]
async fn facturas_rutas_sin_token_401() {
    let Some(e) = preparar().await else {
        return;
    };
    let inv_id = Uuid::new_v4();
    let casos = [
        (
            reqwest::Method::GET,
            format!("{}/companies/{}/invoices", e.base, e.empresa_a),
        ),
        (
            reqwest::Method::POST,
            format!("{}/companies/{}/invoices", e.base, e.empresa_a),
        ),
        (
            reqwest::Method::GET,
            format!(
                "{}/companies/{}/invoices/provider-history",
                e.base, e.empresa_a
            ),
        ),
        (
            reqwest::Method::POST,
            format!("{}/companies/{}/invoices/calculate", e.base, e.empresa_a),
        ),
        (
            reqwest::Method::GET,
            format!("{}/companies/{}/invoices/{}", e.base, e.empresa_a, inv_id),
        ),
        (
            reqwest::Method::PATCH,
            format!("{}/companies/{}/invoices/{}", e.base, e.empresa_a, inv_id),
        ),
        (
            reqwest::Method::POST,
            format!(
                "{}/companies/{}/invoices/{}/issue",
                e.base, e.empresa_a, inv_id
            ),
        ),
        (
            reqwest::Method::POST,
            format!(
                "{}/companies/{}/invoices/{}/reconcile",
                e.base, e.empresa_a, inv_id
            ),
        ),
        (
            reqwest::Method::GET,
            format!(
                "{}/companies/{}/invoices/{}/documents/pdf",
                e.base, e.empresa_a, inv_id
            ),
        ),
    ];
    for (metodo, url) in casos {
        let es_get = metodo == reqwest::Method::GET;
        let mut req = e.cliente.request(metodo, &url);
        req = req.header(header::ORIGIN, ORIGEN_PERMITIDO);
        if !es_get {
            req = req.json(&borrador_ejemplo("1", "10", "19"));
        }
        assert_eq!(
            req.send().await.expect("401").status(),
            StatusCode::UNAUTHORIZED
        );
    }
}

#[tokio::test]
async fn facturas_no_miembro_y_rutas_desconocidas_404_identico() {
    let Some(e) = preparar().await else {
        return;
    };
    let desconocida = Uuid::new_v4();
    for url in [
        format!("{}/companies/{}/invoices", e.base, e.empresa_a),
        format!("{}/companies/{}/invoices", e.base, desconocida),
        format!(
            "{}/companies/{}/invoices/{}",
            e.base,
            e.empresa_a,
            Uuid::new_v4()
        ),
        format!("{}/companies/{}/invoices/not-a-uuid", e.base, e.empresa_a),
    ] {
        let resp = e
            .cliente
            .get(&url)
            .bearer_auth(&e.token_ext)
            .send()
            .await
            .expect("get");
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
        assert_eq!(cuerpo_texto(resp).await, CUERPO_NO_ENCONTRADO);
    }
    let calc = e
        .cliente
        .post(format!(
            "{}/companies/{}/invoices/calculate",
            e.base, e.empresa_a
        ))
        .bearer_auth(&e.token_ext)
        .json(&borrador_ejemplo("1", "10", "19"))
        .send()
        .await
        .expect("calc");
    assert_eq!(calc.status(), StatusCode::NOT_FOUND);
    assert_eq!(cuerpo_texto(calc).await, CUERPO_NO_ENCONTRADO);
    let patch_url = format!(
        "{}/companies/{}/invoices/{}",
        e.base,
        e.empresa_a,
        Uuid::new_v4()
    );
    let resp_patch = e
        .cliente
        .patch(&patch_url)
        .bearer_auth(&e.token_ext)
        .json(&borrador_ejemplo("1", "10", "19"))
        .send()
        .await
        .expect("patch");
    assert_eq!(resp_patch.status(), StatusCode::NOT_FOUND);
    assert_eq!(cuerpo_texto(resp_patch).await, CUERPO_NO_ENCONTRADO);
}

#[tokio::test]
async fn facturas_aislamiento_entre_empresas() {
    let Some(e) = preparar().await else {
        return;
    };
    let crear = e
        .cliente
        .post(format!("{}/companies/{}/invoices", e.base, e.empresa_b))
        .bearer_auth(&e.token_b)
        .json(&borrador_ejemplo("1", "100", "19"))
        .send()
        .await
        .expect("crear b");
    assert_eq!(crear.status(), StatusCode::CREATED);
    let inv: Value = crear.json().await.expect("json");
    let inv_id = inv["id"].as_str().unwrap();
    let cruzado = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/{}",
            e.base, e.empresa_a, inv_id
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("get cruzado");
    assert_eq!(cruzado.status(), StatusCode::NOT_FOUND);
    assert_eq!(cuerpo_texto(cruzado).await, CUERPO_NO_ENCONTRADO);

    let lista_a = e
        .cliente
        .get(format!("{}/companies/{}/invoices", e.base, e.empresa_a))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("list a");
    let lista_json: Value = lista_a.json().await.expect("json");
    let ids: Vec<_> = lista_json["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v["id"].as_str())
        .collect();
    assert!(!ids.contains(&inv_id));

    let patch_cruz = e
        .cliente
        .patch(format!(
            "{}/companies/{}/invoices/{}",
            e.base, e.empresa_a, inv_id
        ))
        .bearer_auth(&e.token)
        .json(&borrador_ejemplo("1", "10", "19"))
        .send()
        .await
        .expect("patch cruzado");
    assert_eq!(patch_cruz.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn facturas_crear_listar_validacion_y_patch() {
    let Some(e) = preparar().await else {
        return;
    };
    let mal_json = e
        .cliente
        .post(format!("{}/companies/{}/invoices", e.base, e.empresa_a))
        .bearer_auth(&e.token)
        .header(header::CONTENT_TYPE, "application/json")
        .body("{")
        .send()
        .await
        .expect("mal json");
    assert_eq!(mal_json.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let cuerpo_mal: Value = mal_json.json().await.expect("json");
    assert!(cuerpo_mal["detail"].is_array());
    assert_eq!(cuerpo_mal["detail"][0]["msg"], "Valor inválido.");

    let invalido = borrador_ejemplo("0", "100", "19");
    let resp_inv = e
        .cliente
        .post(format!("{}/companies/{}/invoices", e.base, e.empresa_a))
        .bearer_auth(&e.token)
        .json(&invalido)
        .send()
        .await
        .expect("items invalido");
    assert_eq!(resp_inv.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let det: Value = resp_inv.json().await.expect("det");
    let loc = &det["detail"][0]["loc"];
    assert_eq!(loc[0], "body");
    assert_eq!(loc[1], "items");
    assert_eq!(loc[2], 0);
    assert_eq!(loc[3], "quantity");

    let limite_malo = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices?limit=0",
            e.base, e.empresa_a
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("limit");
    assert_eq!(limite_malo.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let lim_json: Value = limite_malo.json().await.expect("lim");
    assert_eq!(lim_json["detail"][0]["loc"][1], "limit");

    let lim_abc = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices?limit=abc",
            e.base, e.empresa_a
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("limit abc");
    assert_eq!(lim_abc.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let lim_101 = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices?limit=101",
            e.base, e.empresa_a
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("limit 101");
    assert_eq!(lim_101.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let off_neg = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices?offset=-1",
            e.base, e.empresa_a
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("offset");
    assert_eq!(off_neg.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let draft = borrador_ejemplo("2", "100.05", "19");
    let creada = e
        .cliente
        .post(format!("{}/companies/{}/invoices", e.base, e.empresa_a))
        .bearer_auth(&e.token)
        .json(&draft)
        .send()
        .await
        .expect("crear");
    assert_eq!(creada.status(), StatusCode::CREATED);
    let inv: Value = creada.json().await.expect("inv");
    let id = inv["id"].as_str().unwrap();
    assert_eq!(inv["status"], "draft");
    assert_eq!(inv["totals"]["subtotal"], "200.10");
    assert_eq!(inv["totals"]["tax"], "38.02");
    assert_eq!(inv["totals"]["total"], "238.12");

    let got = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices/{}",
            e.base, e.empresa_a, id
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("get");
    assert_eq!(got.status(), StatusCode::OK);

    let lista = e
        .cliente
        .get(format!(
            "{}/companies/{}/invoices?limit=1&offset=0",
            e.base, e.empresa_a
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("list");
    assert_eq!(lista.status(), StatusCode::OK);
    let lista_json: Value = lista.json().await.expect("lista");
    assert_eq!(lista_json["items"].as_array().unwrap().len(), 1);

    let patch_body = borrador_ejemplo("3", "50", "19");
    let patch = e
        .cliente
        .patch(format!(
            "{}/companies/{}/invoices/{}",
            e.base, e.empresa_a, id
        ))
        .bearer_auth(&e.token)
        .json(&patch_body)
        .send()
        .await
        .expect("patch");
    assert_eq!(patch.status(), StatusCode::OK);
    let patch_json: Value = patch.json().await.expect("patch json");
    assert_eq!(patch_json["totals"]["subtotal"], "150.00");
    let repo = RepositorioFacturasPostgres::nuevo(e.pool.clone());
    let fid = Uuid::parse_str(id).unwrap();
    let actual = repo
        .obtener(e.empresa_a, e.usuario, fid)
        .await
        .expect("obtener")
        .expect("factura");
    let _ = repo
        .reservar_emision(
            e.empresa_a,
            e.usuario,
            fid,
            "clave-idempotencia-prueba-1",
            actual.updated_at,
        )
        .await
        .expect("reservar");
    let conflicto = e
        .cliente
        .patch(format!(
            "{}/companies/{}/invoices/{}",
            e.base, e.empresa_a, id
        ))
        .bearer_auth(&e.token)
        .json(&borrador_ejemplo("1", "10", "19"))
        .send()
        .await
        .expect("patch conflicto");
    assert_eq!(conflicto.status(), StatusCode::CONFLICT);
    assert_eq!(
        conflicto.json::<Value>().await.unwrap()["detail"],
        "La factura ya no es editable."
    );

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
async fn facturas_calcular_totales() {
    let Some(e) = preparar().await else {
        return;
    };
    let casos = [
        (("2", "100.05", "19"), ("200.10", "0.00", "38.02", "238.12")),
        (
            ("1", "10000", "19"),
            ("10000.00", "0.00", "1900.00", "11900.00"),
        ),
    ];
    for ((q, p, t), (sub, disc, tax, tot)) in casos {
        let resp = e
            .cliente
            .post(format!(
                "{}/companies/{}/invoices/calculate",
                e.base, e.empresa_a
            ))
            .bearer_auth(&e.token)
            .json(&borrador_ejemplo(q, p, t))
            .send()
            .await
            .expect("calc");
        assert_eq!(resp.status(), StatusCode::OK);
        let c: Value = resp.json().await.expect("totales");
        assert_eq!(c["subtotal"], sub);
        assert_eq!(c["discount"], disc);
        assert_eq!(c["tax"], tax);
        assert_eq!(c["total"], tot);
    }
}

#[tokio::test]
async fn facturas_cors_preflight_patch_idempotency() {
    let Some(e) = preparar().await else {
        return;
    };
    let url = format!(
        "{}/companies/{}/invoices/{}",
        e.base,
        e.empresa_a,
        Uuid::new_v4()
    );
    let resp = e
        .cliente
        .request(reqwest::Method::OPTIONS, &url)
        .header(header::ORIGIN, ORIGEN_PERMITIDO)
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "PATCH")
        .header(
            header::ACCESS_CONTROL_REQUEST_HEADERS,
            "authorization, content-type, idempotency-key",
        )
        .send()
        .await
        .expect("options");
    assert!(resp.status().is_success());
    let permitidos = resp
        .headers()
        .get(header::ACCESS_CONTROL_ALLOW_HEADERS)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(permitidos.to_ascii_lowercase().contains("idempotency-key"));
}

#[tokio::test]
async fn facturas_logs_sin_token() {
    let Some(e) = preparar().await else {
        return;
    };
    let (buffer, _guard) = capturar_logs();

    let resp = e
        .cliente
        .get(format!("{}/companies/{}/invoices", e.base, e.empresa_a))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("list");
    assert_eq!(resp.status(), StatusCode::OK);

    let logs = texto_capturado(&buffer);
    assert!(!logs.contains(&e.token));
    assert!(!logs.to_lowercase().contains("bearer"));
    assert!(logs.contains(&e.empresa_a.to_string()));
}

#[tokio::test]
async fn filtro_de_api_e_infra_recibe_logs_de_emision_y_conciliacion() {
    let Some(e) = preparar_emision().await else {
        return;
    };
    e.fabrica.estado.encolar_emitir(emitir_desconocido());
    let factura = crear_borrador(&e).await;
    let id = factura["id"].as_str().expect("id");
    let (buffer, _guard) = capturar_logs();

    let emision = emitir(&e, id, &Uuid::new_v4().to_string()).await;
    assert_eq!(emision.status(), StatusCode::ACCEPTED);
    let conciliacion = e
        .cliente
        .post(format!(
            "{}/companies/{}/invoices/{}/reconcile",
            e.base, e.empresa, id
        ))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("conciliar");
    assert_eq!(conciliacion.status(), StatusCode::OK);

    let logs = texto_capturado(&buffer);
    for (destino, operacion) in [
        ("coral_api::facturas::emision", "emitir_proveedor"),
        ("coral_api::facturas::emision", "resultado_emision"),
        ("coral_api::facturas::maquina_estados", "conciliar_factura"),
    ] {
        assert!(
            logs.lines().any(|linea| {
                linea.contains(&format!("{destino}: "))
                    && linea.contains(&format!("operacion=\"{operacion}\""))
                    && linea.contains(&format!("empresa_id={}", e.empresa))
                    && linea.contains(&format!("factura_id={id}"))
            }),
            "falta {operacion} en {destino}"
        );
    }
    assert!(!logs.contains(&e.token));
}

fn capturar_logs() -> (Arc<Mutex<Vec<u8>>>, tracing::subscriber::DefaultGuard) {
    let buffer = Arc::new(Mutex::new(Vec::new()));
    let destino = Arc::clone(&buffer);
    let suscriptor = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || BufWriter {
            inner: Arc::clone(&destino),
        })
        .with_env_filter("coral_api=info,coral_infra=info")
        .finish();
    fijar_suscriptor_de_fondo();
    (buffer, tracing::subscriber::set_default(suscriptor))
}

fn texto_capturado(buffer: &Mutex<Vec<u8>>) -> String {
    String::from_utf8(buffer.lock().unwrap().clone()).unwrap()
}

fn fijar_suscriptor_de_fondo() {
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::sink)
        .with_env_filter("trace")
        .try_init();
}

struct BufWriter {
    inner: Arc<Mutex<Vec<u8>>>,
}

impl Write for BufWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.inner.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn iva_fuera_de_0_5_19_responde_422_con_ruta_y_valores_permitidos() {
    let Some(escenario) = preparar().await else {
        return;
    };
    let base = format!(
        "{}/companies/{}/invoices",
        escenario.base, escenario.empresa_a
    );
    for impuesto in ["10", "19.5", "100", ""] {
        for url in [base.clone(), format!("{base}/calculate")] {
            let respuesta = escenario
                .cliente
                .post(url)
                .bearer_auth(&escenario.token)
                .json(&borrador_ejemplo("1", "100", impuesto))
                .send()
                .await
                .expect("respuesta");
            assert_eq!(respuesta.status(), StatusCode::UNPROCESSABLE_ENTITY);
            let cuerpo: Value = respuesta.json().await.expect("json");
            assert_eq!(
                cuerpo["detail"][0]["loc"],
                serde_json::json!(["body", "items", 0, "tax_percent"])
            );
            assert_eq!(
                cuerpo["detail"][0]["allowed"],
                serde_json::json!(["0", "5", "19"])
            );
        }
    }
    for impuesto in ["0", "5", "19"] {
        let respuesta = escenario
            .cliente
            .post(&base)
            .bearer_auth(&escenario.token)
            .json(&borrador_ejemplo("1", "100", impuesto))
            .send()
            .await
            .expect("respuesta");
        assert_eq!(respuesta.status(), StatusCode::CREATED, "{impuesto}");
    }
}
