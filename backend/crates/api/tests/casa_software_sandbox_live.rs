mod support;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::StatusCode;
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use coral_api::administracion::{Administracion, DecodificadorLogo, ServicioCasaSoftware};
use coral_api::app::{AppState, ESPERA_LIBERACION};
use coral_infra::administracion::RepositorioAdministracion;
use coral_infra::configuracion_emision::PostgresRepositorioConfiguracionEmision;
use coral_infra::facturacion::{CredencialesCasaSoftware, FabricaProveedorMatias};
use coral_infra::facturas::{
    RepositorioFacturasPostgres, RepositorioNotasCreditoPostgres, RepositorioNotasDebitoPostgres,
};
use coral_infra::membresias::PostgresRepositorioMembresias;
use coral_infra::pruebas::{preparar_base_aislada, BaseAislada};
use coral_infra::secretos::{AlmacenSecretosPostgres, CifradorSecretos};
use reqwest::Method;
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::{json, Value};
use support::{ahora_unix, crear_verificador_y_clave, firmar_token, servir};
use uuid::Uuid;

const ENV_EJECUTAR_SANDBOX: &str = "CORAL_RUN_SANDBOX_TESTS";
const ENV_TOKEN_PLATAFORMA: &str = "CORAL_MATIAS_CASA_SOFTWARE_TOKEN_SANDBOX";
const ENV_DATABASE_URL: &str = "CORAL_TEST_DATABASE_URL";

const URL_SANDBOX: &str = "https://sandbox-api.matias-api.com/api/ubl2.1";
const PREFIJO_NIT_FICTICIO: &str = "9990";
const PESOS_DV: [u32; 15] = [3, 7, 13, 17, 19, 23, 29, 37, 41, 43, 47, 53, 59, 67, 71];
const CORREO_ADMIN: &str = "coral.sandbox.ficticio.admin@condorco.co";
const CORREO_RECEPTOR: &str = "coral.sandbox.ficticio.receptor@condorco.co";
const MAX_PAGINAS: u64 = 20;

struct Entorno {
    token_plataforma: String,
    database_url: String,
}

fn leer_entorno() -> Option<Entorno> {
    if std::env::var(ENV_EJECUTAR_SANDBOX).ok().as_deref() != Some("1") {
        eprintln!("[casa-software-live] omitido: definir {ENV_EJECUTAR_SANDBOX}=1");
        return None;
    }
    let leer = |variable: &str| {
        let valor = std::env::var(variable)
            .ok()
            .map(|valor| valor.trim().to_owned())
            .filter(|valor| !valor.is_empty());
        if valor.is_none() {
            eprintln!("[casa-software-live] omitido: falta la variable {variable}");
        }
        valor
    };
    Some(Entorno {
        token_plataforma: leer(ENV_TOKEN_PLATAFORMA)?,
        database_url: leer(ENV_DATABASE_URL)?,
    })
}

fn nit_ficticio_aleatorio() -> String {
    let mut bytes = [0u8; 4];
    SystemRandom::new().fill(&mut bytes).expect("aleatorio");
    let sufijo = u32::from_be_bytes(bytes) % 100_000;
    format!("{PREFIJO_NIT_FICTICIO}{sufijo:05}")
}

fn digito_verificacion(nit: &str) -> u32 {
    let suma: u32 = nit
        .chars()
        .rev()
        .zip(PESOS_DV)
        .map(|(digito, peso)| digito.to_digit(10).expect("digito") * peso)
        .sum();
    match suma % 11 {
        resto @ (0 | 1) => resto,
        resto => 11 - resto,
    }
}

#[test]
fn el_digito_de_verificacion_sigue_el_modulo_once_de_la_dian() {
    assert_eq!(digito_verificacion("800197268"), 4);
    assert_eq!(digito_verificacion("900123456"), 8);
}

#[derive(Clone, Default)]
struct Registros(Arc<Mutex<Vec<u8>>>);

impl Registros {
    fn texto(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().expect("logs")).into_owned()
    }

    fn altas_enviadas(&self) -> usize {
        self.texto()
            .lines()
            .filter_map(|linea| serde_json::from_str::<Value>(linea).ok())
            .filter(|linea| {
                linea["fields"]["operacion"] == "crear_subcuenta_matias"
                    && linea["fields"]["metodo"] == "POST"
            })
            .count()
    }
}

impl std::io::Write for Registros {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("logs").extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct App {
    base: String,
    cliente: reqwest::Client,
    token_admin: String,
    token_plataforma: String,
    admin: sqlx::PgPool,
    respuestas: Mutex<Vec<String>>,
}

impl App {
    async fn pedir(
        &self,
        metodo: Method,
        ruta: &str,
        cuerpo: Option<Value>,
        idempotencia: Option<&str>,
    ) -> (StatusCode, Value) {
        let mut solicitud = self
            .cliente
            .request(metodo, format!("{}{ruta}", self.base))
            .bearer_auth(&self.token_admin);
        if let Some(clave) = idempotencia {
            solicitud = solicitud.header("Idempotency-Key", clave);
        }
        if let Some(cuerpo) = cuerpo {
            solicitud = solicitud.json(&cuerpo);
        }
        let respuesta = solicitud.send().await.expect("respuesta");
        let estado = respuesta.status();
        let texto = respuesta.text().await.expect("cuerpo");
        assert!(
            !texto.contains(&self.token_plataforma),
            "una respuesta filtro el token de plataforma"
        );
        self.respuestas
            .lock()
            .expect("respuestas")
            .push(texto.clone());
        (
            estado,
            serde_json::from_str(&texto).unwrap_or(Value::String(texto)),
        )
    }

    async fn exigir_conectada(&self, empresa: &str) {
        let ruta = format!("{empresa}/matias-token");
        let (estado, cuerpo) = self.pedir(Method::GET, &ruta, None, None).await;
        assert_eq!(estado, StatusCode::OK, "{cuerpo}");
        assert_conectada(&cuerpo);
    }

    async fn reintentar(&self, empresa: &str) {
        let ruta = format!("{empresa}/matias-connection/retry");
        let (estado, cuerpo) = self.pedir(Method::POST, &ruta, None, None).await;
        assert_eq!(estado, StatusCode::OK, "{cuerpo}");
        assert_conectada(&cuerpo);
    }

    async fn client_uuid(&self) -> Option<Uuid> {
        sqlx::query_scalar("SELECT matias_client_uuid FROM empresas")
            .fetch_one(&self.admin)
            .await
            .expect("client_uuid")
    }

    async fn alta_enviada_en(&self) -> DateTime<Utc> {
        sqlx::query_scalar(
            "SELECT matias_aprovisionamiento_alta_enviada_en FROM empresas
             WHERE matias_aprovisionamiento_alta_nit = nit
               AND matias_aprovisionamiento_alta_ambiente = ambiente
               AND matias_aprovisionamiento_alta_correo = matias_aprovisionamiento_correo",
        )
        .fetch_one(&self.admin)
        .await
        .expect("evidencia de alta propia")
    }

    async fn simular_caida_antes_de_guardar_el_uuid(&self) {
        let filas = sqlx::query(
            "UPDATE empresas SET matias_client_uuid = NULL,
                 matias_aprovisionamiento_estado = 'pendiente',
                 matias_aprovisionamiento_codigo_error = NULL",
        )
        .execute(&self.admin)
        .await
        .expect("simular caida")
        .rows_affected();
        assert_eq!(filas, 1);
    }

    async fn subcuentas_en_matias(&self, nit: &str) -> usize {
        let mut encontradas = std::collections::HashSet::new();
        for activa in [1, 0] {
            for pagina in 1..=MAX_PAGINAS {
                let respuesta = self
                    .cliente
                    .get(format!(
                        "{URL_SANDBOX}/company/customers?is_active={activa}&search={nit}&page={pagina}"
                    ))
                    .header(reqwest::header::ACCEPT, "application/json")
                    .bearer_auth(&self.token_plataforma)
                    .send()
                    .await
                    .expect("listar subcuentas");
                assert_eq!(respuesta.status(), StatusCode::OK, "listar subcuentas");
                let cuerpo: Value = respuesta.json().await.expect("listado");
                let filas = cuerpo["dataRecords"]["data"].as_array().expect("filas");
                for fila in filas {
                    let dni = fila["dni"]
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| fila["dni"].to_string());
                    if dni.split('-').next() == Some(nit) {
                        encontradas.insert(fila["uuid"].as_str().expect("uuid").to_owned());
                    }
                }
                if pagina
                    >= cuerpo["dataRecords"]["last_page"]
                        .as_u64()
                        .expect("paginas")
                {
                    break;
                }
            }
        }
        encontradas.len()
    }
}

fn assert_conectada(estado: &Value) {
    assert_eq!(estado["connection_mode"], "casa_software", "{estado}");
    assert_eq!(estado["provisioning_status"], "conectado", "{estado}");
    assert_eq!(estado["provisioning_error_code"], Value::Null, "{estado}");
    assert_eq!(estado["has_client_uuid"], true, "{estado}");
    assert_eq!(estado["configured"], true, "{estado}");
}

fn resolucion(prefijo: &str) -> Value {
    json!({
        "number": "18760000001",
        "prefix": prefijo,
        "range_from": 1,
        "range_to": 1000,
        "valid_from": "2019-01-19",
        "valid_to": "2030-01-19"
    })
}

fn empresa(nit: &str) -> Value {
    json!({
        "nit": nit,
        "dv": digito_verificacion(nit).to_string(),
        "legal_name": "EMPRESA FICTICIA PRUEBA CORAL SAS",
        "environment": "sandbox",
        "contact_email": format!("coral.sandbox.ficticio.{nit}@condorco.co"),
        "resolution": resolucion("FEV"),
        "credit_note_resolution": resolucion("NCFE"),
        "debit_note_resolution": resolucion("NDFE")
    })
}

fn borrador() -> Value {
    let fecha = (Utc::now() - ChronoDuration::hours(5))
        .format("%Y-%m-%d")
        .to_string();
    json!({
        "issue_date": fecha,
        "due_date": null,
        "currency": "COP",
        "payment_form": "cash",
        "payment_method": "cash",
        "customer": {
            "document_type": "CC",
            "document_number": "1012345678",
            "name": "JUAN PEREZ PRUEBA",
            "email": CORREO_RECEPTOR,
            "address": "Calle 10 # 20-30",
            "city": "Bogota",
            "phone": "3001234567",
            "dv": "",
            "type_organization": "person"
        },
        "items": [{
            "description": "Servicio ficticio prueba Casa de Software",
            "quantity": "1",
            "unit_price": "10000",
            "discount_percent": "0",
            "tax_percent": "19"
        }],
        "notes": "Factura ficticia sandbox Casa de Software"
    })
}

async fn iniciar(entorno: Entorno) -> (App, BaseAislada, tokio::task::JoinHandle<()>) {
    let bases = preparar_base_aislada(&entorno.database_url).await;
    let (verificador, clave_jwt) = crear_verificador_y_clave();
    let admin_id = Uuid::new_v4();
    let token_admin = firmar_token(
        &clave_jwt,
        admin_id,
        Some(CORREO_ADMIN),
        ahora_unix() + 1800,
    );
    let almacen =
        AlmacenSecretosPostgres::nuevo(bases.app.clone(), CifradorSecretos::desde_bytes([9; 32]));
    let credenciales = CredencialesCasaSoftware::desde_entorno();
    let disponibilidad = credenciales.disponibilidad();
    assert!(disponibilidad.habilitacion, "token de plataforma invalido");
    let fabrica = FabricaProveedorMatias::nuevo(bases.app.clone(), almacen.clone())
        .con_casa_software(credenciales);
    let servicio = ServicioCasaSoftware::nuevo(Arc::new(fabrica.aprovisionador()));
    let estado = AppState {
        verificador_jwt: verificador,
        membresias: Arc::new(PostgresRepositorioMembresias::nuevo(bases.app.clone())),
        facturas: Arc::new(RepositorioFacturasPostgres::nuevo(bases.app.clone())),
        notas_credito: Arc::new(RepositorioNotasCreditoPostgres::nuevo(bases.app.clone())),
        notas_debito: Arc::new(RepositorioNotasDebitoPostgres::nuevo(bases.app.clone())),
        fabrica_proveedor: Arc::new(fabrica),
        configuracion_emision: Arc::new(
            PostgresRepositorioConfiguracionEmision::nuevo(bases.app.clone())
                .con_casa_software(disponibilidad),
        ),
        administracion: Some(Administracion {
            repositorio: Arc::new(
                RepositorioAdministracion::nuevo(bases.app.clone(), almacen)
                    .con_casa_software(disponibilidad),
            ),
            bootstrap_admin_id: Some(admin_id),
            casa_software: Some(servicio),
            decodificador_logo: DecodificadorLogo::default(),
        }),
        espera_liberacion: ESPERA_LIBERACION,
    };
    let (base, servidor) = servir(estado, Vec::new()).await;
    let app = App {
        base,
        cliente: reqwest::Client::builder()
            .timeout(Duration::from_secs(90))
            .build()
            .expect("cliente"),
        token_admin,
        token_plataforma: entorno.token_plataforma,
        admin: bases.admin.clone(),
        respuestas: Mutex::default(),
    };
    (app, bases, servidor)
}

async fn ejecutar(app: App, registros: Registros) {
    let nit = nit_ficticio_aleatorio();
    eprintln!("[casa-software-live] NIT ficticio: {nit}");

    let (estado, creada) = app
        .pedir(Method::POST, "/companies", Some(empresa(&nit)), None)
        .await;
    assert_eq!(estado, StatusCode::CREATED, "{creada}");
    let ruta = format!("/companies/{}", creada["id"].as_str().expect("id"));

    app.exigir_conectada(&ruta).await;
    let uuid = app.client_uuid().await.expect("client_uuid");
    assert_eq!(registros.altas_enviadas(), 1);

    app.reintentar(&ruta).await;
    assert_eq!(app.client_uuid().await, Some(uuid));
    assert_eq!(registros.altas_enviadas(), 1);

    assert_eq!(app.subcuentas_en_matias(&nit).await, 1);
    let alta_enviada_en = app.alta_enviada_en().await;
    app.simular_caida_antes_de_guardar_el_uuid().await;
    assert_eq!(app.client_uuid().await, None);

    app.reintentar(&ruta).await;
    assert_eq!(app.client_uuid().await, Some(uuid));
    assert_eq!(app.alta_enviada_en().await, alta_enviada_en);
    assert_eq!(registros.altas_enviadas(), 1);
    assert_eq!(app.subcuentas_en_matias(&nit).await, 1);

    let (estado, factura) = app
        .pedir(
            Method::POST,
            &format!("{ruta}/invoices"),
            Some(borrador()),
            None,
        )
        .await;
    assert_eq!(estado, StatusCode::CREATED, "{factura}");
    let id = factura["id"].as_str().expect("factura");
    let clave = Uuid::new_v4().to_string();
    let (estado, emitida) = app
        .pedir(
            Method::POST,
            &format!("{ruta}/invoices/{id}/issue"),
            Some(json!({})),
            Some(&clave),
        )
        .await;
    assert!(
        estado == StatusCode::OK || estado == StatusCode::ACCEPTED,
        "{estado} {emitida}"
    );
    assert_eq!(emitida["status"], "authorized", "{emitida}");
    let numero = emitida["number"].as_str().expect("numero");
    assert!(numero.starts_with("FEV"), "{numero}");

    let (estado, historial) = app
        .pedir(
            Method::GET,
            &format!("{ruta}/invoices/provider-history"),
            None,
            None,
        )
        .await;
    assert_eq!(estado, StatusCode::OK, "{historial}");
    assert!(
        historial["items"]
            .as_array()
            .expect("items")
            .iter()
            .any(|item| item["number"] == numero),
        "{historial}"
    );

    let auditoria: String =
        sqlx::query_scalar("SELECT string_agg(detalle::text, ' ') FROM auditoria")
            .fetch_one(&app.admin)
            .await
            .expect("auditoria");
    let logs = registros.texto();
    assert!(logs.contains("subcuenta creada en Matias"));
    assert!(
        !logs.contains(&app.token_plataforma),
        "los logs filtraron el token de plataforma"
    );
    assert!(!logs.contains("Bearer "), "los logs incluyen una cabecera");
    assert!(
        !auditoria.contains(&app.token_plataforma),
        "la auditoria filtro el token de plataforma"
    );
    assert!(!app.respuestas.lock().expect("respuestas").is_empty());
}

#[tokio::test]
#[ignore]
async fn casa_software_sandbox_en_vivo() {
    let Some(entorno) = leer_entorno() else {
        return;
    };
    let registros = Registros::default();
    let escritor = registros.clone();
    let suscriptor = tracing_subscriber::fmt()
        .json()
        .with_max_level(tracing::Level::DEBUG)
        .with_writer(move || escritor.clone())
        .finish();
    let _guarda = tracing::subscriber::set_default(suscriptor);

    let (app, bases, servidor) = iniciar(entorno).await;
    let resultado = tokio::spawn(ejecutar(app, registros)).await;

    servidor.abort();
    let _ = servidor.await;
    bases.eliminar().await;

    if let Err(error) = resultado {
        std::panic::resume_unwind(error.into_panic());
    }
}
