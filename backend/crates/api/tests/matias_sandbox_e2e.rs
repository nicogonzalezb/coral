mod support;

use std::sync::Arc;
use std::time::Duration;

use axum::http::{header, StatusCode};
use chrono::{Duration as ChronoDuration, Utc};
use coral_api::administracion::{Administracion, DecodificadorLogo};
use coral_api::app::{AppState, ESPERA_LIBERACION};
use coral_infra::administracion::RepositorioAdministracion;
use coral_infra::configuracion_emision::PostgresRepositorioConfiguracionEmision;
use coral_infra::facturacion::FabricaProveedorMatias;
use coral_infra::facturas::{
    RepositorioFacturasPostgres, RepositorioNotasCreditoPostgres, RepositorioNotasDebitoPostgres,
};
use coral_infra::membresias::PostgresRepositorioMembresias;
use coral_infra::pruebas::{preparar_base_aislada, BaseAislada};
use coral_infra::secretos::{AlmacenSecretosPostgres, CifradorSecretos};
use reqwest::Method;
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::{json, Value};
use sqlx::PgPool;
use support::{ahora_unix, crear_verificador_y_clave, firmar_token, servir};
use uuid::Uuid;

const ENV_EJECUTAR_SANDBOX: &str = "CORAL_RUN_SANDBOX_TESTS";
const ENV_CLAVE_SANDBOX: &str = "MATIAS_SANDBOX_API_KEY";
const ENV_DATABASE_URL: &str = "CORAL_TEST_DATABASE_URL";

const NIT_SANDBOX: &str = "901350625";
const DV_SANDBOX: &str = "1";
const RESOLUCION_SANDBOX: &str = "18760000001";
const PREFIJO_FEV: &str = "FEV";
const PREFIJO_NC: &str = "NCFE";
const PREFIJO_ND: &str = "NDFE";
const CORREO_PRUEBA_SANDBOX: &str = "n@condorco.co";
const TIMEOUT_HTTP_SEGUNDOS: u64 = 60;

struct EntornoSandbox {
    clave_sandbox: String,
    database_url: String,
}

fn leer_entorno_sandbox() -> Option<EntornoSandbox> {
    if std::env::var(ENV_EJECUTAR_SANDBOX).ok().as_deref() != Some("1") {
        eprintln!(
            "[sandbox-e2e] omitido: definir {ENV_EJECUTAR_SANDBOX}=1 para ejecutar pruebas E2E sandbox"
        );
        return None;
    }
    let clave_sandbox = match std::env::var(ENV_CLAVE_SANDBOX) {
        Ok(valor) if !valor.trim().is_empty() => valor.trim().to_owned(),
        _ => {
            eprintln!(
                "[sandbox-e2e] omitido: falta variable {ENV_CLAVE_SANDBOX} para pruebas E2E sandbox"
            );
            return None;
        }
    };
    let database_url = match std::env::var(ENV_DATABASE_URL) {
        Ok(valor) if !valor.trim().is_empty() => valor.trim().to_owned(),
        _ => {
            eprintln!(
                "[sandbox-e2e] omitido: falta variable {ENV_DATABASE_URL} para pruebas E2E sandbox"
            );
            return None;
        }
    };
    Some(EntornoSandbox {
        clave_sandbox,
        database_url,
    })
}

fn generar_clave_cifrado() -> [u8; 32] {
    let mut clave = [0u8; 32];
    SystemRandom::new()
        .fill(&mut clave)
        .expect("generar clave aleatoria de cifrado");
    clave
}

fn sanear_para_log(texto: &str, secreto: &str) -> String {
    if secreto.is_empty() {
        return texto.to_owned();
    }
    texto.replace(secreto, "[REDACTED]")
}

fn sanear_valor(valor: &Value, secreto: &str) -> String {
    sanear_para_log(&valor.to_string(), secreto)
}

fn afirmar_sin_secreto(cuerpo: &Value, secreto: &str, contexto: &str) {
    let texto = cuerpo.to_string();
    assert!(
        !texto.contains(secreto),
        "respuesta de {contexto} filtro el secreto sandbox"
    );
}

fn fecha_colombia_hoy() -> String {
    (Utc::now() - ChronoDuration::hours(5))
        .format("%Y-%m-%d")
        .to_string()
}

fn resolucion_json(prefijo: &str) -> Value {
    json!({
        "number": RESOLUCION_SANDBOX,
        "prefix": prefijo,
        "range_from": 1,
        "range_to": 1000,
        "valid_from": "2019-01-19",
        "valid_to": "2030-01-19"
    })
}

fn cliente_sandbox_json() -> Value {
    json!({
        "document_type": "CC",
        "document_number": "1012345678",
        "name": "JUAN PEREZ PRUEBA",
        "email": CORREO_PRUEBA_SANDBOX,
        "address": "Calle 10 # 20-30",
        "city": "Bogota",
        "phone": "3001234567",
        "dv": "",
        "type_organization": "person"
    })
}

fn borrador_sandbox_json(
    fecha: &str,
    descripcion: &str,
    cantidad: &str,
    precio: &str,
    notas: &str,
) -> Value {
    json!({
        "issue_date": fecha,
        "due_date": null,
        "currency": "COP",
        "payment_form": "cash",
        "payment_method": "cash",
        "customer": cliente_sandbox_json(),
        "items": [{
            "description": descripcion,
            "quantity": cantidad,
            "unit_price": precio,
            "discount_percent": "0",
            "tax_percent": "19"
        }],
        "notes": notas
    })
}

struct RecursosE2e {
    bases: BaseAislada,
    servidor: tokio::task::JoinHandle<()>,
}

struct ContextoE2e {
    base: String,
    cliente: reqwest::Client,
    token_admin: String,
    admin: PgPool,
}

async fn iniciar_entorno_e2e(database_url: &str) -> (ContextoE2e, RecursosE2e) {
    let bases = preparar_base_aislada(database_url).await;
    let (verificador, clave_jwt) = crear_verificador_y_clave();
    let admin_id = Uuid::new_v4();
    let token_admin = firmar_token(
        &clave_jwt,
        admin_id,
        Some(CORREO_PRUEBA_SANDBOX),
        ahora_unix() + 1800,
    );
    let cifrador = CifradorSecretos::desde_bytes(generar_clave_cifrado());
    let almacen = AlmacenSecretosPostgres::nuevo(bases.app.clone(), cifrador);
    let almacen_admin = almacen.clone();
    let estado = AppState {
        verificador_jwt: verificador,
        membresias: Arc::new(PostgresRepositorioMembresias::nuevo(bases.app.clone())),
        facturas: Arc::new(RepositorioFacturasPostgres::nuevo(bases.app.clone())),
        notas_credito: Arc::new(RepositorioNotasCreditoPostgres::nuevo(bases.app.clone())),
        notas_debito: Arc::new(RepositorioNotasDebitoPostgres::nuevo(bases.app.clone())),
        fabrica_proveedor: Arc::new(FabricaProveedorMatias::nuevo(bases.app.clone(), almacen)),
        configuracion_emision: Arc::new(PostgresRepositorioConfiguracionEmision::nuevo(
            bases.app.clone(),
        )),
        administracion: Some(Administracion {
            repositorio: Arc::new(RepositorioAdministracion::nuevo(
                bases.app.clone(),
                almacen_admin,
            )),
            bootstrap_admin_id: Some(admin_id),
            casa_software: None,
            decodificador_logo: DecodificadorLogo::default(),
        }),
        espera_liberacion: ESPERA_LIBERACION,
    };
    let (base, servidor) = servir(estado, Vec::new()).await;
    let cliente = reqwest::Client::builder()
        .timeout(Duration::from_secs(TIMEOUT_HTTP_SEGUNDOS))
        .build()
        .expect("cliente http");
    let contexto = ContextoE2e {
        base,
        cliente,
        token_admin,
        admin: bases.admin.clone(),
    };
    let recursos = RecursosE2e { bases, servidor };
    (contexto, recursos)
}

impl ContextoE2e {
    async fn json_request(
        &self,
        metodo: Method,
        ruta: &str,
        cuerpo: Option<Value>,
        idempotency_key: Option<&str>,
    ) -> (StatusCode, Value) {
        let mut req = self
            .cliente
            .request(metodo, format!("{}{ruta}", self.base))
            .bearer_auth(&self.token_admin);
        if let Some(clave) = idempotency_key {
            req = req.header("Idempotency-Key", clave);
        }
        if let Some(cuerpo) = cuerpo {
            req = req.json(&cuerpo);
        }
        let resp = req.send().await.expect("peticion HTTP E2E");
        let status = resp.status();
        let texto = resp.text().await.expect("cuerpo respuesta HTTP");
        let valor = serde_json::from_str(&texto).unwrap_or_else(|_| json!({ "raw": texto }));
        (status, valor)
    }

    async fn get_bytes(&self, ruta: &str) -> (StatusCode, String, Vec<u8>) {
        let resp = self
            .cliente
            .get(format!("{}{ruta}", self.base))
            .bearer_auth(&self.token_admin)
            .send()
            .await
            .expect("peticion descarga HTTP E2E");
        let status = resp.status();
        let content_type = resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_owned();
        let bytes = resp.bytes().await.expect("bytes descarga").to_vec();
        (status, content_type, bytes)
    }
}

fn extraer_codigos_motivos(cuerpo: &Value) -> Vec<String> {
    cuerpo["items"]
        .as_array()
        .expect("items debe ser arreglo")
        .iter()
        .map(|item| item["code"].as_str().expect("code string").to_owned())
        .collect()
}

fn verificar_numero_con_prefijo(numero: &str, prefijo: &str) {
    assert!(
        !numero.trim().is_empty(),
        "numero emitido no debe estar vacio"
    );
    let digitos = numero
        .strip_prefix(prefijo)
        .unwrap_or_else(|| panic!("numero emitido sin prefijo esperado {prefijo}: {numero}"));
    assert!(
        !digitos.is_empty() && digitos.chars().all(|c| c.is_ascii_digit()),
        "numero emitido inesperado para prefijo {prefijo}: {numero}"
    );
}

#[tokio::test]
#[ignore]
async fn e2e_matias_sandbox_ciclo_completo_http() {
    let Some(entorno) = leer_entorno_sandbox() else {
        return;
    };

    let (contexto, recursos) = iniciar_entorno_e2e(&entorno.database_url).await;
    let clave_sandbox = entorno.clave_sandbox;
    let resultado = tokio::spawn(async move {
        ejecutar_flujo_e2e(contexto, &clave_sandbox).await;
    })
    .await;

    recursos.servidor.abort();
    let _ = recursos.servidor.await;
    recursos.bases.eliminar().await;

    if let Err(error) = resultado {
        if error.is_panic() {
            std::panic::resume_unwind(error.into_panic());
        }
        panic!("tarea E2E cancelada inesperadamente: {error}");
    }
}

async fn ejecutar_flujo_e2e(app: ContextoE2e, clave_sandbox: &str) {
    let fecha_hoy = fecha_colombia_hoy();

    let (status_setup, setup) = app.json_request(Method::GET, "/setup", None, None).await;
    assert_eq!(
        status_setup,
        StatusCode::OK,
        "setup fallo: {}",
        sanear_valor(&setup, clave_sandbox)
    );
    assert_eq!(setup["can_create_company"], true);

    let (status_empresa, empresa) = app
        .json_request(
            Method::POST,
            "/companies",
            Some(json!({
                "nit": NIT_SANDBOX,
                "dv": DV_SANDBOX,
                "legal_name": "Empresa Sandbox E2E SAS",
                "environment": "sandbox",
                "resolution": resolucion_json(PREFIJO_FEV),
                "credit_note_resolution": resolucion_json(PREFIJO_NC),
                "debit_note_resolution": resolucion_json(PREFIJO_ND)
            })),
            None,
        )
        .await;
    assert_eq!(
        status_empresa,
        StatusCode::CREATED,
        "crear empresa fallo: {}",
        sanear_valor(&empresa, clave_sandbox)
    );
    let company_id = empresa["id"].as_str().expect("id de empresa").to_owned();
    assert_eq!(empresa["environment"], "sandbox");
    assert_eq!(empresa["resolution"]["prefix"], PREFIJO_FEV);
    assert_eq!(empresa["credit_note_resolution"]["prefix"], PREFIJO_NC);
    assert_eq!(empresa["debit_note_resolution"]["prefix"], PREFIJO_ND);

    let ruta_token = format!("/companies/{company_id}/matias-token");
    let (status_token, resp_token) = app
        .json_request(
            Method::PUT,
            &ruta_token,
            Some(json!({
                "token": clave_sandbox,
                "environment": "sandbox"
            })),
            None,
        )
        .await;
    afirmar_sin_secreto(&resp_token, clave_sandbox, "PUT matias-token");
    assert_eq!(
        status_token,
        StatusCode::OK,
        "guardar token sandbox fallo: {}",
        sanear_valor(&resp_token, clave_sandbox)
    );
    assert_eq!(resp_token["configured"], true);
    assert_eq!(resp_token["environment"], "sandbox");

    let (status_token_get, resp_token_get) =
        app.json_request(Method::GET, &ruta_token, None, None).await;
    afirmar_sin_secreto(&resp_token_get, clave_sandbox, "GET matias-token");
    assert_eq!(
        status_token_get,
        StatusCode::OK,
        "consultar token sandbox fallo: {}",
        sanear_valor(&resp_token_get, clave_sandbox)
    );
    assert_eq!(resp_token_get["configured"], true);

    let cifrado: Vec<u8> = sqlx::query_scalar(
        "SELECT valor_cifrado FROM secretos_empresa WHERE empresa_id = $1::uuid AND tipo = 'matias_token'",
    )
    .bind(&company_id)
    .fetch_one(&app.admin)
    .await
    .expect("leer secreto cifrado en postgres");
    assert!(!cifrado.is_empty());
    assert!(
        !cifrado
            .windows(clave_sandbox.len())
            .any(|ventana| ventana == clave_sandbox.as_bytes()),
        "el token en claro nunca debe aparecer en secretos_empresa.valor_cifrado"
    );

    let ruta_nc_cat = format!("/companies/{company_id}/catalogs/correction-notes?document_id=5");
    let ruta_nd_cat = format!("/companies/{company_id}/catalogs/correction-notes?document_id=4");
    let (st_cat_nc_1, cat_nc_1) = app
        .json_request(Method::GET, &ruta_nc_cat, None, None)
        .await;
    afirmar_sin_secreto(&cat_nc_1, clave_sandbox, "catalogo NC");
    assert_eq!(
        st_cat_nc_1,
        StatusCode::OK,
        "catalogo NC fallo: {}",
        sanear_valor(&cat_nc_1, clave_sandbox)
    );
    let codigos_nc = extraer_codigos_motivos(&cat_nc_1);
    for esperado in ["1", "2", "3", "4", "5", "6"] {
        assert!(
            codigos_nc.iter().any(|c| c == esperado),
            "falta codigo NC {esperado} en {codigos_nc:?}"
        );
    }

    let (st_cat_nd_1, cat_nd_1) = app
        .json_request(Method::GET, &ruta_nd_cat, None, None)
        .await;
    afirmar_sin_secreto(&cat_nd_1, clave_sandbox, "catalogo ND");
    assert_eq!(
        st_cat_nd_1,
        StatusCode::OK,
        "catalogo ND fallo: {}",
        sanear_valor(&cat_nd_1, clave_sandbox)
    );
    let codigos_nd = extraer_codigos_motivos(&cat_nd_1);
    for esperado in ["1", "2", "3", "4"] {
        assert!(
            codigos_nd.iter().any(|c| c == esperado),
            "falta codigo ND {esperado} en {codigos_nd:?}"
        );
    }

    let (st_cat_nc_2, cat_nc_2) = app
        .json_request(Method::GET, &ruta_nc_cat, None, None)
        .await;
    afirmar_sin_secreto(&cat_nc_2, clave_sandbox, "catalogo NC segunda lectura");
    assert_eq!(st_cat_nc_2, StatusCode::OK);
    assert_eq!(cat_nc_1, cat_nc_2);
    let (st_cat_nd_2, cat_nd_2) = app
        .json_request(Method::GET, &ruta_nd_cat, None, None)
        .await;
    afirmar_sin_secreto(&cat_nd_2, clave_sandbox, "catalogo ND segunda lectura");
    assert_eq!(st_cat_nd_2, StatusCode::OK);
    assert_eq!(cat_nd_1, cat_nd_2);

    let (st_fev_draft, fev_draft) = app
        .json_request(
            Method::POST,
            &format!("/companies/{company_id}/invoices"),
            Some(borrador_sandbox_json(
                &fecha_hoy,
                "Servicio de prueba E2E sandbox coral",
                "2",
                "50000",
                "Factura E2E sandbox",
            )),
            None,
        )
        .await;
    afirmar_sin_secreto(&fev_draft, clave_sandbox, "borrador FEV");
    assert_eq!(
        st_fev_draft,
        StatusCode::CREATED,
        "crear borrador FEV fallo: {}",
        sanear_valor(&fev_draft, clave_sandbox)
    );
    let invoice_id = fev_draft["id"].as_str().expect("id factura").to_owned();
    assert_eq!(fev_draft["status"], "draft");
    assert_eq!(fev_draft["totals"]["total"], "119000.00");

    let fev_idempotency_key = Uuid::new_v4().to_string();
    let ruta_fev_issue = format!("/companies/{company_id}/invoices/{invoice_id}/issue");
    let (st_fev_issue, fev_emitida) = app
        .json_request(
            Method::POST,
            &ruta_fev_issue,
            Some(json!({})),
            Some(&fev_idempotency_key),
        )
        .await;
    afirmar_sin_secreto(&fev_emitida, clave_sandbox, "emision FEV");
    assert!(
        st_fev_issue == StatusCode::ACCEPTED || st_fev_issue == StatusCode::OK,
        "emitir FEV fallo ({st_fev_issue}): {}",
        sanear_valor(&fev_emitida, clave_sandbox)
    );
    assert_eq!(
        fev_emitida["status"],
        "authorized",
        "FEV no quedo authorized: {}",
        sanear_valor(&fev_emitida, clave_sandbox)
    );
    let numero_fev = fev_emitida["number"]
        .as_str()
        .expect("FEV debe devolver numero")
        .to_owned();
    verificar_numero_con_prefijo(&numero_fev, PREFIJO_FEV);
    assert_eq!(fev_emitida["documents"]["pdf"], true);
    assert_eq!(fev_emitida["documents"]["xml"], true);

    let (estado_db_fev, cufe_db_fev, numero_db_fev): (String, Option<String>, Option<String>) =
        sqlx::query_as(
            "SELECT estado, cufe, numero FROM facturas WHERE id = $1::uuid AND empresa_id = $2::uuid",
        )
        .bind(&invoice_id)
        .bind(&company_id)
        .fetch_one(&app.admin)
        .await
        .expect("leer factura en postgres");
    assert_eq!(estado_db_fev, "authorized");
    let cufe_fev = cufe_db_fev
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .expect("FEV debe persistir CUFE no vacio en postgres")
        .to_owned();
    assert_eq!(numero_db_fev.as_deref(), Some(numero_fev.as_str()));

    let intentos_fev: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM facturas_intentos WHERE factura_id = $1::uuid AND empresa_id = $2::uuid",
    )
    .bind(&invoice_id)
    .bind(&company_id)
    .fetch_one(&app.admin)
    .await
    .expect("contar facturas_intentos");
    assert!(intentos_fev >= 1);

    let (st_fev_replay, fev_replay) = app
        .json_request(
            Method::POST,
            &ruta_fev_issue,
            Some(json!({})),
            Some(&fev_idempotency_key),
        )
        .await;
    afirmar_sin_secreto(&fev_replay, clave_sandbox, "reintento idempotente FEV");
    assert_eq!(
        st_fev_replay,
        StatusCode::ACCEPTED,
        "reintento idempotente FEV fallo ({st_fev_replay}): {}",
        sanear_valor(&fev_replay, clave_sandbox)
    );
    assert_eq!(fev_replay["id"], invoice_id);
    assert_eq!(fev_replay["status"], "authorized");
    assert_eq!(fev_replay["number"], numero_fev);
    let cufe_db_fev_post_replay: Option<String> = sqlx::query_scalar(
        "SELECT cufe FROM facturas WHERE id = $1::uuid AND empresa_id = $2::uuid",
    )
    .bind(&invoice_id)
    .bind(&company_id)
    .fetch_one(&app.admin)
    .await
    .expect("leer cufe tras reintento idempotente");
    assert_eq!(cufe_db_fev_post_replay.as_deref(), Some(cufe_fev.as_str()));
    let intentos_fev_post_replay: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM facturas_intentos WHERE factura_id = $1::uuid AND empresa_id = $2::uuid",
    )
    .bind(&invoice_id)
    .bind(&company_id)
    .fetch_one(&app.admin)
    .await
    .expect("contar facturas_intentos tras reintento idempotente");
    assert_eq!(intentos_fev_post_replay, intentos_fev);

    let eventos_fev: Vec<String> = sqlx::query_scalar(
        "SELECT evento FROM facturas_eventos WHERE factura_id = $1::uuid AND empresa_id = $2::uuid",
    )
    .bind(&invoice_id)
    .bind(&company_id)
    .fetch_all(&app.admin)
    .await
    .expect("leer facturas_eventos");
    assert!(
        eventos_fev.iter().any(|e| e == "emision_autorizada"),
        "eventos FEV inesperados: {eventos_fev:?}"
    );

    let (st_pdf, ct_pdf, bytes_pdf) = app
        .get_bytes(&format!(
            "/companies/{company_id}/invoices/{invoice_id}/documents/pdf"
        ))
        .await;
    assert_eq!(st_pdf, StatusCode::OK, "descarga PDF fallo");
    assert_eq!(ct_pdf, "application/pdf");
    assert!(bytes_pdf.starts_with(b"%PDF"));

    let (st_pdf_regen, ct_pdf_regen, bytes_pdf_regen) = app
        .get_bytes(&format!(
            "/companies/{company_id}/invoices/{invoice_id}/documents/pdf?regenerate=true"
        ))
        .await;
    assert_eq!(st_pdf_regen, StatusCode::OK, "descarga PDF regen fallo");
    assert_eq!(ct_pdf_regen, "application/pdf");
    assert!(bytes_pdf_regen.starts_with(b"%PDF"));

    let (st_xml, ct_xml, bytes_xml) = app
        .get_bytes(&format!(
            "/companies/{company_id}/invoices/{invoice_id}/documents/xml"
        ))
        .await;
    assert_eq!(st_xml, StatusCode::OK, "descarga XML fallo");
    assert_eq!(ct_xml, "application/xml");
    assert!(String::from_utf8_lossy(&bytes_xml)
        .trim_start()
        .starts_with('<'));

    let (st_att, ct_att, bytes_att) = app
        .get_bytes(&format!(
            "/companies/{company_id}/invoices/{invoice_id}/documents/attached"
        ))
        .await;
    assert_eq!(st_att, StatusCode::OK, "descarga Attached fallo");
    assert!(
        ct_att == "application/xml" || ct_att == "application/zip",
        "content-type attached inesperado: {ct_att}"
    );
    if ct_att == "application/xml" {
        assert!(String::from_utf8_lossy(&bytes_att)
            .trim_start()
            .starts_with('<'));
    }
    assert!(!bytes_att.is_empty());

    let (st_mail, resp_mail) = app
        .json_request(
            Method::POST,
            &format!("/companies/{company_id}/invoices/{invoice_id}/send-email"),
            Some(json!({ "emails": [CORREO_PRUEBA_SANDBOX] })),
            None,
        )
        .await;
    afirmar_sin_secreto(&resp_mail, clave_sandbox, "send-email");
    assert_eq!(
        st_mail,
        StatusCode::OK,
        "send-email fallo ({st_mail}): {}",
        sanear_valor(&resp_mail, clave_sandbox)
    );
    assert_eq!(resp_mail["sent"], true);
    assert_eq!(resp_mail["recipients_count"], 1);

    let (st_nc_draft, nc_draft) = app
        .json_request(
            Method::POST,
            &format!("/companies/{company_id}/invoices/{invoice_id}/credit-notes"),
            Some(json!({
                "correction_reason_id": "1",
                "observations": "Devolucion parcial E2E sandbox",
                "payload": borrador_sandbox_json(
                    &fecha_hoy,
                    "Devolucion parcial servicio E2E sandbox",
                    "1",
                    "50000",
                    "Nota credito parcial E2E sandbox",
                )
            })),
            None,
        )
        .await;
    afirmar_sin_secreto(&nc_draft, clave_sandbox, "borrador NC");
    assert_eq!(
        st_nc_draft,
        StatusCode::CREATED,
        "crear borrador NC fallo: {}",
        sanear_valor(&nc_draft, clave_sandbox)
    );
    let nc_id = nc_draft["id"].as_str().expect("id NC").to_owned();
    assert_eq!(nc_draft["totals"]["total"], "59500.00");

    let (st_nc_issue, nc_emitida) = app
        .json_request(
            Method::POST,
            &format!("/companies/{company_id}/credit-notes/{nc_id}/issue"),
            Some(json!({})),
            Some(&Uuid::new_v4().to_string()),
        )
        .await;
    afirmar_sin_secreto(&nc_emitida, clave_sandbox, "emision NC");
    assert!(
        st_nc_issue == StatusCode::ACCEPTED || st_nc_issue == StatusCode::OK,
        "emitir NC fallo ({st_nc_issue}): {}",
        sanear_valor(&nc_emitida, clave_sandbox)
    );
    assert_eq!(
        nc_emitida["status"],
        "authorized",
        "NC no quedo authorized: {}",
        sanear_valor(&nc_emitida, clave_sandbox)
    );
    let cude_nc = nc_emitida["cude"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .expect("NC debe devolver CUDE no vacio")
        .to_owned();
    let numero_nc = nc_emitida["number"]
        .as_str()
        .expect("NC debe devolver numero")
        .to_owned();
    verificar_numero_con_prefijo(&numero_nc, PREFIJO_NC);

    let (st_nc_list, nc_list) = app
        .json_request(
            Method::GET,
            &format!("/companies/{company_id}/invoices/{invoice_id}/credit-notes"),
            None,
            None,
        )
        .await;
    afirmar_sin_secreto(&nc_list, clave_sandbox, "listar NC");
    assert_eq!(
        st_nc_list,
        StatusCode::OK,
        "listar NC fallo: {}",
        sanear_valor(&nc_list, clave_sandbox)
    );
    assert_eq!(nc_list["invoice_total"], "119000.00");
    assert_eq!(nc_list["credited_total"], "59500.00");
    assert_eq!(nc_list["available_balance"], "59500.00");

    let (estado_db_nc, cude_db_nc, numero_db_nc): (String, Option<String>, Option<String>) =
        sqlx::query_as(
            "SELECT estado, referencia_proveedor, numero_proveedor FROM notas_credito WHERE id = $1::uuid AND empresa_id = $2::uuid",
        )
        .bind(&nc_id)
        .bind(&company_id)
        .fetch_one(&app.admin)
        .await
        .expect("leer nota_credito en postgres");
    assert_eq!(estado_db_nc, "authorized");
    assert_eq!(cude_db_nc.as_deref(), Some(cude_nc.as_str()));
    assert_eq!(numero_db_nc.as_deref(), Some(numero_nc.as_str()));

    let intentos_nc: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM notas_credito_intentos WHERE nota_credito_id = $1::uuid AND empresa_id = $2::uuid",
    )
    .bind(&nc_id)
    .bind(&company_id)
    .fetch_one(&app.admin)
    .await
    .expect("contar notas_credito_intentos");
    assert!(intentos_nc >= 1);

    let (st_nd_draft, nd_draft) = app
        .json_request(
            Method::POST,
            &format!("/companies/{company_id}/invoices/{invoice_id}/debit-notes"),
            Some(json!({
                "correction_reason_id": "1",
                "observations": "Cargo adicional E2E sandbox",
                "payload": borrador_sandbox_json(
                    &fecha_hoy,
                    "Cargo adicional servicio E2E sandbox",
                    "1",
                    "10000",
                    "Nota debito E2E sandbox",
                )
            })),
            None,
        )
        .await;
    afirmar_sin_secreto(&nd_draft, clave_sandbox, "borrador ND");
    assert_eq!(
        st_nd_draft,
        StatusCode::CREATED,
        "crear borrador ND fallo: {}",
        sanear_valor(&nd_draft, clave_sandbox)
    );
    let nd_id = nd_draft["id"].as_str().expect("id ND").to_owned();
    assert_eq!(nd_draft["totals"]["total"], "11900.00");

    let (st_nd_issue, nd_emitida) = app
        .json_request(
            Method::POST,
            &format!("/companies/{company_id}/debit-notes/{nd_id}/issue"),
            Some(json!({})),
            Some(&Uuid::new_v4().to_string()),
        )
        .await;
    afirmar_sin_secreto(&nd_emitida, clave_sandbox, "emision ND");
    assert!(
        st_nd_issue == StatusCode::ACCEPTED || st_nd_issue == StatusCode::OK,
        "emitir ND fallo ({st_nd_issue}): {}",
        sanear_valor(&nd_emitida, clave_sandbox)
    );
    assert_eq!(
        nd_emitida["status"],
        "authorized",
        "ND no quedo authorized: {}",
        sanear_valor(&nd_emitida, clave_sandbox)
    );
    let cude_nd = nd_emitida["cude"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .expect("ND debe devolver CUDE no vacio")
        .to_owned();
    let numero_nd = nd_emitida["number"]
        .as_str()
        .expect("ND debe devolver numero")
        .to_owned();
    verificar_numero_con_prefijo(&numero_nd, PREFIJO_ND);

    let (st_nd_list, nd_list) = app
        .json_request(
            Method::GET,
            &format!("/companies/{company_id}/invoices/{invoice_id}/debit-notes"),
            None,
            None,
        )
        .await;
    afirmar_sin_secreto(&nd_list, clave_sandbox, "listar ND");
    assert_eq!(
        st_nd_list,
        StatusCode::OK,
        "listar ND fallo: {}",
        sanear_valor(&nd_list, clave_sandbox)
    );
    assert_eq!(nd_list["invoice_total"], "119000.00");
    assert_eq!(nd_list["debited_total"], "11900.00");
    let ids_nd: Vec<&str> = nd_list["items"]
        .as_array()
        .expect("items ND debe ser arreglo")
        .iter()
        .filter_map(|item| item["id"].as_str())
        .collect();
    assert!(
        ids_nd.contains(&nd_id.as_str()),
        "lista de notas debito no contiene el id emitido {nd_id}: {}",
        sanear_valor(&nd_list, clave_sandbox)
    );

    let (estado_db_nd, cude_db_nd, numero_db_nd): (String, Option<String>, Option<String>) =
        sqlx::query_as(
            "SELECT estado, referencia_proveedor, numero_proveedor FROM notas_debito WHERE id = $1::uuid AND empresa_id = $2::uuid",
        )
        .bind(&nd_id)
        .bind(&company_id)
        .fetch_one(&app.admin)
        .await
        .expect("leer nota_debito en postgres");
    assert_eq!(estado_db_nd, "authorized");
    assert_eq!(cude_db_nd.as_deref(), Some(cude_nd.as_str()));
    assert_eq!(numero_db_nd.as_deref(), Some(numero_nd.as_str()));

    let intentos_nd: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM notas_debito_intentos WHERE nota_debito_id = $1::uuid AND empresa_id = $2::uuid",
    )
    .bind(&nd_id)
    .bind(&company_id)
    .fetch_one(&app.admin)
    .await
    .expect("contar notas_debito_intentos");
    assert!(intentos_nd >= 1);

    println!("=== RESUMEN E2E MATIAS SANDBOX (FULL STACK HTTP + POSTGRES) ===");
    println!("Catalogos: NC={} ND={}", codigos_nc.len(), codigos_nd.len());
    println!("FEV: numero={numero_fev} cufe={cufe_fev} intentos={intentos_fev}");
    println!(
        "Descargas FEV: pdf={}B pdf_regen={}B xml={}B attached={}B ({ct_att})",
        bytes_pdf.len(),
        bytes_pdf_regen.len(),
        bytes_xml.len(),
        bytes_att.len()
    );
    println!("Correo: status={st_mail} sent=true recipients_count=1 to={CORREO_PRUEBA_SANDBOX}");
    println!(
        "NC : numero={numero_nc} cude={cude_nc} credited_total={} available_balance={}",
        nc_list["credited_total"], nc_list["available_balance"]
    );
    println!(
        "ND : numero={numero_nd} cude={cude_nd} debited_total={}",
        nd_list["debited_total"]
    );
}
