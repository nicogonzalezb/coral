#![allow(dead_code)]

mod support;

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Request, State};
use axum::http::{header, StatusCode};
use axum::response::Response;
use coral_api::administracion::{Administracion, DecodificadorLogo, ServicioCasaSoftware};
use coral_infra::administracion::RepositorioAdministracion;
use coral_infra::configuracion_emision::PostgresRepositorioConfiguracionEmision;
use coral_infra::facturacion::{
    CredencialesCasaSoftware, ErrorProveedor, FabricaProveedor, FabricaProveedorMatias,
};
use coral_infra::pruebas::{preparar_base_aislada, BaseAislada};
use coral_infra::secretos::{AlmacenSecretosPostgres, CifradorSecretos};
use jsonwebtoken::EncodingKey;
use reqwest::Method;
use serde_json::{json, Value};
use support::{
    ahora_unix, crear_verificador_y_clave, firmar_token, servir, url_base_de_pruebas,
    FabricaProveedorFalsa,
};
use uuid::Uuid;

const TOKEN_PLATAFORMA: &str = "secreto-plataforma-ficticio";
const TOKEN_PROPIO: &str = "secreto-propio-ficticio";
const PRINCIPAL: &str = "c9bf9b52-3c24-4a86-a716-446655440000";
const SUBCUENTA: &str = "1f3a0b11-b698-11f1-a6c7-d843ae899220";
const CORREO: &str = "persona@ejemplo.test";
const NIT: &str = "900123456";
const CLIENTES: &str = "GET /company/customers";

#[derive(Clone)]
struct Peticion {
    clave: String,
    consulta: String,
    autorizacion: String,
    cuerpo: String,
}

#[derive(Default)]
struct Interior {
    colas: HashMap<String, VecDeque<(u16, String, Duration)>>,
    registro: Vec<Peticion>,
}

#[derive(Clone, Default)]
struct Matias(Arc<Mutex<Interior>>);

impl Matias {
    async fn iniciar(&self) -> String {
        let app = axum::Router::new()
            .fallback(atender)
            .with_state(self.clone());
        let escucha = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let url = format!("http://{}", escucha.local_addr().expect("direccion"));
        tokio::spawn(async move {
            axum::serve(escucha, app).await.expect("servir");
        });
        url
    }

    fn responder(&self, clave: &str, estado: u16, cuerpo: Value) {
        self.encolar(clave, estado, cuerpo, Duration::ZERO);
    }

    fn encolar(&self, clave: &str, estado: u16, cuerpo: Value, retraso: Duration) {
        self.0
            .lock()
            .expect("mock")
            .colas
            .entry(clave.to_owned())
            .or_default()
            .push_back((estado, cuerpo.to_string(), retraso));
    }

    fn sin_subcuentas(&self) {
        self.listado(json!([]), json!([]));
    }

    fn listado(&self, activas: Value, inactivas: Value) {
        for filas in [activas, inactivas] {
            let cuerpo =
                json!({ "success": true, "dataRecords": { "data": filas, "last_page": 1 } });
            self.responder(CLIENTES, 200, cuerpo);
        }
    }

    fn con_subcuenta(&self, correo: &str) {
        let fila = json!({
            "uuid": SUBCUENTA, "dni": NIT, "email": correo, "company": { "active": 1 }
        });
        self.listado(json!([fila]), json!([]));
    }

    fn alta(&self, estado: u16, cuerpo: Value) {
        self.responder(&alta(), estado, cuerpo);
    }

    fn alta_exitosa(&self) {
        self.alta(200, creada());
    }

    fn peticiones(&self) -> Vec<Peticion> {
        self.0.lock().expect("mock").registro.clone()
    }

    fn cuantas(&self, clave: &str) -> usize {
        self.peticiones()
            .iter()
            .filter(|peticion| peticion.clave == clave)
            .count()
    }
}

fn alta() -> String {
    format!("POST /company/{PRINCIPAL}/customer")
}

fn creada() -> Value {
    json!({ "success": true, "dataRecords": { "uuid": SUBCUENTA } })
}

async fn atender(State(matias): State<Matias>, solicitud: Request) -> Response {
    let (partes, cuerpo) = solicitud.into_parts();
    let bytes = axum::body::to_bytes(cuerpo, 1 << 20)
        .await
        .unwrap_or_default();
    let clave = format!("{} {}", partes.method, partes.uri.path());
    let siguiente = {
        let mut interior = matias.0.lock().expect("mock");
        interior.registro.push(Peticion {
            clave: clave.clone(),
            consulta: partes.uri.query().unwrap_or_default().to_owned(),
            autorizacion: partes
                .headers
                .get(header::AUTHORIZATION)
                .and_then(|valor| valor.to_str().ok())
                .unwrap_or_default()
                .to_owned(),
            cuerpo: String::from_utf8_lossy(&bytes).into_owned(),
        });
        interior.colas.get_mut(&clave).and_then(VecDeque::pop_front)
    };
    let (estado, cuerpo, retraso) =
        siguiente.unwrap_or_else(|| (500, "{}".to_owned(), Duration::ZERO));
    tokio::time::sleep(retraso).await;
    Response::builder()
        .status(estado)
        .header(header::CONTENT_TYPE, "application/json")
        .body(cuerpo.into())
        .expect("respuesta")
}

#[derive(Clone, Default)]
struct Registros(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Registros {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("registros").extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn capturar_logs() -> (Registros, tracing::subscriber::DefaultGuard) {
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::sink)
        .with_env_filter("trace")
        .try_init();
    let registros = Registros::default();
    let escritor = registros.clone();
    let suscriptor = tracing_subscriber::fmt()
        .with_writer(move || escritor.clone())
        .with_env_filter("trace")
        .finish();
    (registros, tracing::subscriber::set_default(suscriptor))
}

struct Instalacion {
    base: String,
    cliente: reqwest::Client,
    clave: EncodingKey,
    inicial: Uuid,
    correo_sesion: Option<&'static str>,
    bases: BaseAislada,
    fabrica: Arc<FabricaProveedorMatias>,
    matias: Matias,
}

impl Instalacion {
    async fn nueva() -> Option<Self> {
        let database_url = url_base_de_pruebas()?;
        let bases = preparar_base_aislada(&database_url).await;
        let matias = Matias::default();
        let url_matias = matias.iniciar().await;
        let (verificador, clave) = crear_verificador_y_clave();
        let inicial = Uuid::new_v4();
        let credenciales = CredencialesCasaSoftware::desde_lookup(|nombre| match nombre {
            "CORAL_MATIAS_CASA_SOFTWARE_TOKEN_SANDBOX" => Some(TOKEN_PLATAFORMA.to_owned()),
            "CORAL_MATIAS_CASA_SOFTWARE_COMPANY_UUID_SANDBOX" => Some(PRINCIPAL.to_owned()),
            _ => None,
        });
        let disponibilidad = credenciales.disponibilidad();
        let almacen = AlmacenSecretosPostgres::nuevo(
            bases.app.clone(),
            CifradorSecretos::desde_bytes([7; 32]),
        );
        let fabrica = Arc::new(
            FabricaProveedorMatias::nuevo(bases.app.clone(), almacen.clone())
                .con_casa_software(credenciales)
                .con_url_para_pruebas(&url_matias, Duration::from_millis(300)),
        );
        let mut estado = support::estado_con_postgres(
            verificador,
            bases.app.clone(),
            FabricaProveedorFalsa::nueva(),
        );
        estado.fabrica_proveedor = fabrica.clone();
        estado.configuracion_emision = Arc::new(
            PostgresRepositorioConfiguracionEmision::nuevo(bases.app.clone())
                .con_casa_software(disponibilidad),
        );
        estado.administracion = Some(Administracion {
            repositorio: Arc::new(
                RepositorioAdministracion::nuevo(bases.app.clone(), almacen)
                    .con_casa_software(disponibilidad),
            ),
            bootstrap_admin_id: Some(inicial),
            decodificador_logo: DecodificadorLogo::default(),
            casa_software: Some(ServicioCasaSoftware::nuevo(Arc::new(
                fabrica.aprovisionador(),
            ))),
        });
        let (base, _servidor) = servir(estado, Vec::new()).await;
        Some(Self {
            base,
            cliente: reqwest::Client::new(),
            clave,
            inicial,
            correo_sesion: Some(CORREO),
            bases,
            fabrica,
            matias,
        })
    }

    async fn pedir(
        &self,
        usuario: Uuid,
        metodo: Method,
        ruta: &str,
        cuerpo: Option<Value>,
    ) -> (StatusCode, Value) {
        let token = firmar_token(&self.clave, usuario, self.correo_sesion, ahora_unix() + 600);
        let mut solicitud = self
            .cliente
            .request(metodo, format!("{}{ruta}", self.base))
            .bearer_auth(token);
        if let Some(cuerpo) = cuerpo {
            solicitud = solicitud.json(&cuerpo);
        }
        let respuesta = solicitud.send().await.expect("respuesta");
        let estado = respuesta.status();
        let cuerpo: Value = respuesta.json().await.unwrap_or(Value::Null);
        let texto = cuerpo.to_string();
        for secreto in [TOKEN_PLATAFORMA, TOKEN_PROPIO, SUBCUENTA] {
            assert!(!texto.contains(secreto), "{texto}");
        }
        (estado, cuerpo)
    }

    async fn crear_empresa(&self) -> String {
        let (estado, cuerpo) = self
            .pedir(self.inicial, Method::POST, "/companies", Some(empresa()))
            .await;
        assert_eq!(estado, StatusCode::CREATED, "{cuerpo}");
        format!("/companies/{}", cuerpo["id"].as_str().expect("id"))
    }

    async fn estado(&self, empresa: &str) -> Value {
        let ruta = format!("{empresa}/matias-token");
        let (estado, cuerpo) = self.pedir(self.inicial, Method::GET, &ruta, None).await;
        assert_eq!(estado, StatusCode::OK, "{cuerpo}");
        cuerpo
    }

    async fn reintentar(&self, empresa: &str) -> Value {
        let ruta = format!("{empresa}/matias-connection/retry");
        let (estado, cuerpo) = self.pedir(self.inicial, Method::POST, &ruta, None).await;
        assert_eq!(estado, StatusCode::OK, "{cuerpo}");
        cuerpo
    }

    async fn client_uuid(&self) -> Option<Uuid> {
        sqlx::query_scalar("SELECT matias_client_uuid FROM empresas")
            .fetch_one(&self.bases.admin)
            .await
            .expect("uuid")
    }

    async fn usar_proveedor(&self, empresa: &str) -> Result<Peticion, ErrorProveedor> {
        self.matias.responder(
            "GET /company",
            200,
            json!({ "dataRecords": { "data": { "dni": NIT } } }),
        );
        let proveedor = self
            .fabrica
            .para_empresa(identificador(empresa), self.inicial)
            .await?;
        proveedor.nit_titular().await?;
        Ok(self.matias.peticiones().pop().expect("peticion"))
    }

    async fn exigir_listados_sin_client_uuid(&self) {
        for peticion in self.matias.peticiones() {
            if peticion.clave.contains("/customer") {
                assert!(!peticion.consulta.contains("client_uuid"));
                assert!(!peticion.consulta.contains("companyId"));
                assert!(!peticion.cuerpo.contains("client_uuid"));
            }
        }
    }
}

fn identificador(empresa: &str) -> Uuid {
    empresa
        .rsplit('/')
        .next()
        .expect("id")
        .parse()
        .expect("uuid")
}

fn empresa() -> Value {
    json!({
        "nit": NIT,
        "dv": "8",
        "legal_name": "Empresa Ficticia SAS",
        "environment": "sandbox"
    })
}

fn assert_conectada(estado: &Value) {
    assert_eq!(estado["connection_mode"], "casa_software", "{estado}");
    assert_eq!(estado["provisioning_status"], "conectado", "{estado}");
    assert_eq!(estado["provisioning_error_code"], Value::Null);
    assert_eq!(estado["casa_software_available"], true);
    assert_eq!(estado["has_client_uuid"], true);
    assert_eq!(estado["configured"], true);
}

#[tokio::test]
async fn crear_la_empresa_conecta_la_subcuenta_una_sola_vez_y_emite_con_ella() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let (registros, _guarda) = capturar_logs();
    instalacion.matias.sin_subcuentas();
    instalacion.matias.alta_exitosa();

    let empresa = instalacion.crear_empresa().await;

    assert_conectada(&instalacion.estado(&empresa).await);
    assert_eq!(
        instalacion.client_uuid().await,
        Some(SUBCUENTA.parse().expect("uuid"))
    );
    let llamadas = instalacion.matias.peticiones().len();
    assert_conectada(&instalacion.reintentar(&empresa).await);
    assert_eq!(instalacion.matias.peticiones().len(), llamadas);
    assert_eq!(instalacion.matias.cuantas(&alta()), 1);
    instalacion.exigir_listados_sin_client_uuid().await;

    let (_, me) = instalacion
        .pedir(instalacion.inicial, Method::GET, "/me", None)
        .await;
    assert_eq!(me["companies"][0]["can_view_provider_history"], true);
    let peticion = instalacion
        .usar_proveedor(&empresa)
        .await
        .expect("proveedor");
    assert_eq!(peticion.autorizacion, format!("Bearer {TOKEN_PLATAFORMA}"));
    assert_eq!(peticion.consulta, format!("client_uuid={SUBCUENTA}"));

    let guardados: i64 = sqlx::query_scalar("SELECT count(*) FROM secretos_empresa")
        .fetch_one(&instalacion.bases.admin)
        .await
        .expect("secretos");
    assert_eq!(guardados, 0);
    let auditoria: String =
        sqlx::query_scalar("SELECT string_agg(detalle::text, ' ') FROM auditoria")
            .fetch_one(&instalacion.bases.admin)
            .await
            .expect("auditoria");
    let logs = String::from_utf8_lossy(&registros.0.lock().expect("logs")).into_owned();
    assert!(logs.contains("subcuenta creada en Matias"));
    for secreto in [TOKEN_PLATAFORMA, "Bearer ", "Cr1-"] {
        assert!(!logs.contains(secreto), "{secreto}");
        assert!(!auditoria.contains(secreto), "{secreto}");
    }
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn un_resultado_incierto_se_reconcilia_por_nit_y_correo() {
    for (estado, cuerpo, retraso) in [
        (500, json!({}), Duration::ZERO),
        (200, creada(), Duration::from_secs(1)),
    ] {
        let Some(instalacion) = Instalacion::nueva().await else {
            return;
        };
        instalacion.matias.sin_subcuentas();
        instalacion.matias.encolar(&alta(), estado, cuerpo, retraso);
        instalacion.matias.con_subcuenta(CORREO);

        let empresa = instalacion.crear_empresa().await;

        assert_conectada(&instalacion.estado(&empresa).await);
        assert_eq!(instalacion.matias.cuantas(&alta()), 1);
        instalacion.exigir_listados_sin_client_uuid().await;
        instalacion.bases.eliminar().await;
    }
}

#[tokio::test]
async fn una_subcuenta_preexistente_con_mismo_nit_y_correo_no_se_adopta_sin_alta_propia() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    instalacion.matias.con_subcuenta(CORREO);

    let empresa = instalacion.crear_empresa().await;

    let estado = instalacion.estado(&empresa).await;
    assert_eq!(estado["provisioning_status"], "error_requiere_revision");
    assert_eq!(
        estado["provisioning_error_code"],
        "matias_subcuenta_conflicto_nit"
    );
    assert_eq!(estado["has_client_uuid"], false);
    assert_eq!(estado["configured"], false);
    assert_eq!(instalacion.client_uuid().await, None);
    assert_eq!(instalacion.matias.cuantas(&alta()), 0);
    instalacion.bases.eliminar().await;

    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    let duplicado = json!({ "errors": { "dni": ["El NIT ya existe"] } });
    instalacion.matias.sin_subcuentas();
    instalacion.matias.alta(422, duplicado);

    let empresa = instalacion.crear_empresa().await;

    let estado = instalacion.estado(&empresa).await;
    assert_eq!(estado["provisioning_status"], "error_requiere_revision");
    assert_eq!(
        estado["provisioning_error_code"],
        "matias_subcuenta_conflicto_nit"
    );
    assert_eq!(estado["has_client_uuid"], false);
    assert_eq!(estado["configured"], false);
    assert_eq!(instalacion.matias.cuantas(&alta()), 1);

    instalacion.matias.con_subcuenta(CORREO);
    let reintento = instalacion.reintentar(&empresa).await;
    assert_eq!(reintento["provisioning_status"], "error_requiere_revision");
    assert_eq!(
        reintento["provisioning_error_code"],
        "matias_subcuenta_conflicto_nit"
    );
    assert_eq!(instalacion.client_uuid().await, None);
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn un_fallo_no_pierde_la_empresa_y_el_reintento_no_duplica() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    instalacion.matias.sin_subcuentas();
    instalacion.matias.alta(500, json!({}));
    instalacion.matias.sin_subcuentas();

    let empresa = instalacion.crear_empresa().await;

    let estado = instalacion.estado(&empresa).await;
    assert_eq!(estado["provisioning_status"], "error_reintentable");
    assert_eq!(
        estado["provisioning_error_code"],
        "matias_proveedor_no_disponible"
    );
    assert_eq!(estado["configured"], false);
    assert_eq!(instalacion.client_uuid().await, None);
    assert!(matches!(
        instalacion.usar_proveedor(&empresa).await,
        Err(ErrorProveedor::TokenFaltante)
    ));

    instalacion.matias.con_subcuenta(CORREO);
    assert_conectada(&instalacion.reintentar(&empresa).await);
    assert_eq!(instalacion.matias.cuantas(&alta()), 1);
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn una_subcuenta_con_otro_correo_nunca_se_adopta() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    instalacion.matias.con_subcuenta("otra@ejemplo.test");

    let empresa = instalacion.crear_empresa().await;

    let estado = instalacion.estado(&empresa).await;
    assert_eq!(estado["provisioning_status"], "error_requiere_revision");
    assert_eq!(
        estado["provisioning_error_code"],
        "matias_subcuenta_conflicto_nit"
    );
    assert_eq!(estado["has_client_uuid"], false);
    assert_eq!(estado["configured"], false);
    assert_eq!(instalacion.matias.cuantas(&alta()), 0);
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn los_rechazos_de_la_plataforma_quedan_con_su_codigo() {
    for (estado_http, mensaje, codigo) in [
        (
            401,
            "Unauthenticated.",
            "matias_casa_software_no_autenticado",
        ),
        (
            403,
            "Solo los usuarios DESARROLLADORES pueden crear clientes.",
            "matias_casa_software_no_autorizado",
        ),
        (
            403,
            "El plan FREE no permite agregar clientes.",
            "matias_casa_software_no_autorizado",
        ),
        (
            403,
            "La relación no está activa.",
            "matias_casa_software_no_autorizado",
        ),
        (422, "La ciudad es inválida", "matias_datos_invalidos"),
    ] {
        let Some(instalacion) = Instalacion::nueva().await else {
            return;
        };
        instalacion.matias.sin_subcuentas();
        instalacion
            .matias
            .alta(estado_http, json!({ "message": mensaje }));

        let empresa = instalacion.crear_empresa().await;

        let estado = instalacion.estado(&empresa).await;
        assert_eq!(estado["provisioning_status"], "error_reintentable");
        assert_eq!(estado["provisioning_error_code"], codigo, "{mensaje}");
        assert!(!estado.to_string().contains(mensaje));
        instalacion.bases.eliminar().await;
    }
}

#[tokio::test]
async fn solo_un_administrador_de_la_empresa_consulta_y_reintenta() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    instalacion.matias.sin_subcuentas();
    instalacion.matias.alta_exitosa();
    let empresa = instalacion.crear_empresa().await;
    let facturador = Uuid::new_v4();
    let (estado, _) = instalacion
        .pedir(
            instalacion.inicial,
            Method::POST,
            &format!("{empresa}/users"),
            Some(json!({ "user_id": facturador, "role": "facturador" })),
        )
        .await;
    assert_eq!(estado, StatusCode::CREATED);
    let llamadas = instalacion.matias.peticiones().len();

    for (usuario, esperado) in [
        (facturador, StatusCode::FORBIDDEN),
        (Uuid::new_v4(), StatusCode::NOT_FOUND),
    ] {
        for (metodo, ruta) in [
            (Method::GET, "matias-token"),
            (Method::POST, "matias-connection/retry"),
        ] {
            let ruta = format!("{empresa}/{ruta}");
            let (estado, _) = instalacion.pedir(usuario, metodo, &ruta, None).await;
            assert_eq!(estado, esperado, "{ruta}");
        }
    }
    assert_eq!(instalacion.matias.peticiones().len(), llamadas);
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn el_token_propio_reemplaza_la_subcuenta_y_respeta_las_facturas_en_curso() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    instalacion.matias.sin_subcuentas();
    instalacion.matias.alta_exitosa();
    let empresa = instalacion.crear_empresa().await;
    let ruta = format!("{empresa}/matias-token");
    let propio = json!({ "token": TOKEN_PROPIO, "environment": "sandbox" });
    let (_, factura) = instalacion
        .pedir(
            instalacion.inicial,
            Method::POST,
            &format!("{empresa}/invoices"),
            Some(support::borrador_ejemplo("1", "100", "19")),
        )
        .await;
    let marcar = |estado: &'static str| {
        sqlx::query("UPDATE facturas SET estado = $2 WHERE id = $1::uuid")
            .bind(factura["id"].as_str().expect("factura").to_owned())
            .bind(estado)
            .execute(&instalacion.bases.admin)
    };

    marcar("submitting").await.expect("en curso");
    let (estado, cuerpo) = instalacion
        .pedir(
            instalacion.inicial,
            Method::PUT,
            &ruta,
            Some(propio.clone()),
        )
        .await;
    assert_eq!(estado, StatusCode::CONFLICT);
    assert_eq!(cuerpo["code"], "invoices_in_flight");
    assert_conectada(&instalacion.estado(&empresa).await);
    let bloqueos_cambio: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auditoria WHERE accion = 'token.cambio_bloqueado'",
    )
    .fetch_one(&instalacion.bases.admin)
    .await
    .expect("auditoria bloqueo cambio");
    assert_eq!(bloqueos_cambio, 1);

    marcar("rejected").await.expect("resuelta");
    let (estado, cuerpo) = instalacion
        .pedir(instalacion.inicial, Method::PUT, &ruta, Some(propio))
        .await;
    assert_eq!(estado, StatusCode::OK, "{cuerpo}");
    assert_eq!(cuerpo["connection_mode"], "manual");
    assert_eq!(cuerpo["provisioning_status"], "no_aplica");
    assert_eq!(cuerpo["has_client_uuid"], false);
    assert_eq!(cuerpo["configured"], true);
    let peticion = instalacion
        .usar_proveedor(&empresa)
        .await
        .expect("proveedor");
    assert_eq!(peticion.autorizacion, format!("Bearer {TOKEN_PROPIO}"));
    assert_eq!(peticion.consulta, "");

    for estado_factura in ["submitting", "unknown"] {
        marcar(estado_factura).await.expect("en curso");
        let (estado, cuerpo) = instalacion
            .pedir(instalacion.inicial, Method::DELETE, &ruta, None)
            .await;
        assert_eq!(estado, StatusCode::CONFLICT, "{estado_factura}");
        assert_eq!(cuerpo["code"], "invoices_in_flight");
    }
    marcar("rejected").await.expect("resuelta");
    let (estado, cuerpo) = instalacion
        .pedir(instalacion.inicial, Method::DELETE, &ruta, None)
        .await;
    assert_eq!(estado, StatusCode::OK);
    assert_eq!(cuerpo["configured"], false);

    instalacion.matias.con_subcuenta(CORREO);
    assert_conectada(&instalacion.reintentar(&empresa).await);
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn cambiar_de_ambiente_o_de_nit_descarta_la_subcuenta() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    instalacion.matias.sin_subcuentas();
    instalacion.matias.alta_exitosa();
    let ruta = instalacion.crear_empresa().await;
    let mut produccion = empresa();
    produccion["environment"] = json!("production");

    let (estado, cuerpo) = instalacion
        .pedir(instalacion.inicial, Method::PUT, &ruta, Some(produccion))
        .await;
    assert_eq!(estado, StatusCode::OK, "{cuerpo}");

    assert_eq!(instalacion.client_uuid().await, None);
    let estado = instalacion.estado(&ruta).await;
    assert_eq!(estado["provisioning_status"], "pendiente");
    assert_eq!(estado["casa_software_available"], false);
    assert_eq!(estado["configured"], false);
    let (estado, cuerpo) = instalacion
        .pedir(
            instalacion.inicial,
            Method::POST,
            &format!("{ruta}/matias-connection/retry"),
            None,
        )
        .await;
    assert_eq!(estado, StatusCode::CONFLICT);
    assert_eq!(cuerpo["code"], "casa_software_unavailable");
    instalacion.bases.eliminar().await;
}

const CORREO_CONTACTO: &str = "facturas@ejemplo.test";
const CODIGO_SIN_CORREO: &str = "matias_correo_subcuenta_faltante";

fn empresa_con_contacto() -> Value {
    let mut datos = empresa();
    datos["contact_email"] = json!(CORREO_CONTACTO);
    datos
}

fn assert_sin_correo(estado: &Value) {
    assert_eq!(estado["connection_mode"], "casa_software", "{estado}");
    assert_eq!(
        estado["provisioning_status"], "error_reintentable",
        "{estado}"
    );
    assert_eq!(estado["provisioning_error_code"], CODIGO_SIN_CORREO);
    assert_eq!(estado["has_client_uuid"], false);
    assert_eq!(estado["configured"], false);
}

impl Instalacion {
    async fn agregar_correo_de_contacto(&self, empresa: &str) {
        let (estado, cuerpo) = self
            .pedir(
                self.inicial,
                Method::PUT,
                empresa,
                Some(empresa_con_contacto()),
            )
            .await;
        assert_eq!(estado, StatusCode::OK, "{cuerpo}");
    }

    fn correo_del_ultimo_alta(&self) -> String {
        let peticion = self
            .matias
            .peticiones()
            .into_iter()
            .rfind(|peticion| peticion.clave == alta())
            .expect("alta");
        let cuerpo: Value = serde_json::from_str(&peticion.cuerpo).expect("cuerpo");
        cuerpo["email"].as_str().expect("correo").to_owned()
    }
}

#[tokio::test]
async fn sin_ningun_correo_no_se_llama_a_matias_hasta_agregar_el_de_contacto() {
    let Some(mut instalacion) = Instalacion::nueva().await else {
        return;
    };
    instalacion.correo_sesion = None;

    let empresa = instalacion.crear_empresa().await;

    assert_sin_correo(&instalacion.estado(&empresa).await);
    assert_sin_correo(&instalacion.reintentar(&empresa).await);
    assert!(instalacion.matias.peticiones().is_empty());
    let correo: Option<String> =
        sqlx::query_scalar("SELECT matias_aprovisionamiento_correo FROM empresas")
            .fetch_one(&instalacion.bases.admin)
            .await
            .expect("correo");
    assert_eq!(correo, None);

    instalacion.agregar_correo_de_contacto(&empresa).await;
    instalacion.matias.sin_subcuentas();
    instalacion.matias.alta_exitosa();

    assert_conectada(&instalacion.reintentar(&empresa).await);
    assert_eq!(instalacion.matias.cuantas(&alta()), 1);
    assert_eq!(instalacion.correo_del_ultimo_alta(), CORREO_CONTACTO);
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn tras_un_rechazo_y_quedar_sin_correo_el_reintento_usa_el_nuevo() {
    let Some(mut instalacion) = Instalacion::nueva().await else {
        return;
    };
    instalacion.matias.sin_subcuentas();
    instalacion
        .matias
        .alta(422, json!({ "message": "El correo no es valido" }));
    let empresa = instalacion.crear_empresa().await;
    assert_eq!(
        instalacion.estado(&empresa).await["provisioning_error_code"],
        "matias_datos_invalidos"
    );
    let llamadas = instalacion.matias.peticiones().len();

    instalacion.correo_sesion = None;
    assert_sin_correo(&instalacion.reintentar(&empresa).await);
    assert_eq!(instalacion.matias.peticiones().len(), llamadas);

    instalacion.agregar_correo_de_contacto(&empresa).await;
    instalacion.matias.sin_subcuentas();
    instalacion.matias.alta_exitosa();

    assert_conectada(&instalacion.reintentar(&empresa).await);
    assert_eq!(instalacion.correo_del_ultimo_alta(), CORREO_CONTACTO);
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn un_correo_de_respaldo_antiguo_no_se_envia_a_matias() {
    let Some(mut instalacion) = Instalacion::nueva().await else {
        return;
    };
    instalacion.correo_sesion = None;
    let empresa = instalacion.crear_empresa().await;
    let respaldo_antiguo = format!("facturacion-{NIT}@example.com");
    sqlx::query(
        "UPDATE empresas SET matias_aprovisionamiento_correo = $1,
             matias_aprovisionamiento_estado = 'error_reintentable',
             matias_aprovisionamiento_codigo_error = 'matias_proveedor_no_disponible'",
    )
    .bind(&respaldo_antiguo)
    .execute(&instalacion.bases.admin)
    .await
    .expect("respaldo antiguo");

    assert_sin_correo(&instalacion.reintentar(&empresa).await);
    assert!(instalacion.matias.peticiones().is_empty());
    let correo: Option<String> =
        sqlx::query_scalar("SELECT matias_aprovisionamiento_correo FROM empresas")
            .fetch_one(&instalacion.bases.admin)
            .await
            .expect("correo");
    assert_eq!(correo, None);

    instalacion.agregar_correo_de_contacto(&empresa).await;
    instalacion.matias.sin_subcuentas();
    instalacion.matias.alta_exitosa();

    assert_conectada(&instalacion.reintentar(&empresa).await);
    assert_eq!(instalacion.correo_del_ultimo_alta(), CORREO_CONTACTO);
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn borrar_el_correo_de_contacto_sin_alta_previa_detiene_y_con_alta_previa_recupera() {
    let Some(mut instalacion) = Instalacion::nueva().await else {
        return;
    };
    instalacion.correo_sesion = None;
    instalacion.matias.responder(CLIENTES, 500, json!({}));
    let (estado, creada) = instalacion
        .pedir(
            instalacion.inicial,
            Method::POST,
            "/companies",
            Some(empresa_con_contacto()),
        )
        .await;
    assert_eq!(estado, StatusCode::CREATED, "{creada}");
    let ruta = format!("/companies/{}", creada["id"].as_str().expect("id"));
    assert_eq!(
        instalacion.estado(&ruta).await["provisioning_error_code"],
        "matias_proveedor_no_disponible"
    );
    let llamadas = instalacion.matias.peticiones().len();

    let (estado, _) = instalacion
        .pedir(instalacion.inicial, Method::PUT, &ruta, Some(empresa()))
        .await;
    assert_eq!(estado, StatusCode::OK);

    assert_sin_correo(&instalacion.reintentar(&ruta).await);
    assert_eq!(instalacion.matias.peticiones().len(), llamadas);
    instalacion.bases.eliminar().await;

    let Some(mut instalacion) = Instalacion::nueva().await else {
        return;
    };
    instalacion.correo_sesion = None;
    instalacion.matias.sin_subcuentas();
    instalacion.matias.alta(500, json!({}));
    instalacion.matias.sin_subcuentas();
    let (estado, creada) = instalacion
        .pedir(
            instalacion.inicial,
            Method::POST,
            "/companies",
            Some(empresa_con_contacto()),
        )
        .await;
    assert_eq!(estado, StatusCode::CREATED, "{creada}");
    let ruta = format!("/companies/{}", creada["id"].as_str().expect("id"));
    assert_eq!(
        instalacion.estado(&ruta).await["provisioning_error_code"],
        "matias_proveedor_no_disponible"
    );

    let (estado, _) = instalacion
        .pedir(instalacion.inicial, Method::PUT, &ruta, Some(empresa()))
        .await;
    assert_eq!(estado, StatusCode::OK);

    instalacion.matias.con_subcuenta(CORREO_CONTACTO);
    assert_conectada(&instalacion.reintentar(&ruta).await);
    assert_eq!(instalacion.matias.cuantas(&alta()), 1);
    instalacion.bases.eliminar().await;
}

const CODIGO_CONFLICTO: &str = "matias_subcuenta_conflicto_nit";

fn assert_requiere_revision(estado: &Value, codigo: &str) {
    assert_eq!(
        estado["provisioning_status"], "error_requiere_revision",
        "{estado}"
    );
    assert_eq!(estado["provisioning_error_code"], codigo, "{estado}");
    assert_eq!(estado["has_client_uuid"], false);
    assert_eq!(estado["configured"], false);
}

#[tokio::test]
async fn un_duplicado_tras_un_alta_propia_previa_recupera_la_subcuenta() {
    let Some(instalacion) = Instalacion::nueva().await else {
        return;
    };
    instalacion.matias.sin_subcuentas();
    instalacion.matias.alta(500, json!({}));
    instalacion.matias.sin_subcuentas();
    let empresa = instalacion.crear_empresa().await;
    assert_eq!(
        instalacion.estado(&empresa).await["provisioning_status"],
        "error_reintentable"
    );

    instalacion.matias.sin_subcuentas();
    instalacion
        .matias
        .alta(422, json!({ "errors": { "dni": ["El NIT ya existe"] } }));
    instalacion.matias.con_subcuenta(CORREO);

    assert_conectada(&instalacion.reintentar(&empresa).await);
    assert_eq!(instalacion.matias.cuantas(&alta()), 2);
    assert_eq!(
        instalacion.client_uuid().await,
        Some(SUBCUENTA.parse().expect("uuid"))
    );
    instalacion.bases.eliminar().await;
}

#[tokio::test]
async fn un_rechazo_definitivo_no_reconcilia_ni_habilita_adoptar_despues() {
    for (estado_http, codigo) in [
        (401, "matias_casa_software_no_autenticado"),
        (403, "matias_casa_software_no_autorizado"),
        (422, "matias_datos_invalidos"),
    ] {
        let Some(instalacion) = Instalacion::nueva().await else {
            return;
        };
        instalacion.matias.sin_subcuentas();
        instalacion.matias.alta(estado_http, json!({}));
        instalacion.matias.con_subcuenta(CORREO);

        let empresa = instalacion.crear_empresa().await;

        let estado = instalacion.estado(&empresa).await;
        assert_eq!(estado["provisioning_status"], "error_reintentable");
        assert_eq!(estado["provisioning_error_code"], codigo);
        assert_eq!(instalacion.client_uuid().await, None);
        assert_eq!(instalacion.matias.cuantas(CLIENTES), 2);

        let reintento = instalacion.reintentar(&empresa).await;

        assert_requiere_revision(&reintento, CODIGO_CONFLICTO);
        assert_eq!(instalacion.client_uuid().await, None);
        assert_eq!(instalacion.matias.cuantas(&alta()), 1);
        instalacion.bases.eliminar().await;
    }
}

#[tokio::test]
async fn tras_un_alta_incierta_solo_se_adopta_una_subcuenta_propia_y_activa() {
    let fila = |correo: &str, activa: u8| {
        json!([{
            "uuid": SUBCUENTA, "dni": NIT, "email": correo, "company": { "active": activa }
        }])
    };
    for (filas, codigo) in [
        (fila("otra@ejemplo.test", 1), CODIGO_CONFLICTO),
        (fila(CORREO, 0), "matias_subcuenta_inactiva"),
    ] {
        let Some(instalacion) = Instalacion::nueva().await else {
            return;
        };
        instalacion.matias.sin_subcuentas();
        instalacion.matias.alta(500, json!({}));
        instalacion.matias.listado(filas, json!([]));

        let empresa = instalacion.crear_empresa().await;

        assert_requiere_revision(&instalacion.estado(&empresa).await, codigo);
        assert_eq!(instalacion.client_uuid().await, None);
        assert_eq!(instalacion.matias.cuantas(&alta()), 1);
        instalacion.bases.eliminar().await;
    }
}
