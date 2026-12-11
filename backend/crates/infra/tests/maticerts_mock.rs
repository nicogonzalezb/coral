mod common;
mod maticerts;

use std::str::FromStr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use coral_domain::{Ambiente, ContextoTenant, TipoSecreto};
use coral_infra::db::{crear_pool, iniciar_tx_tenant};
use coral_infra::maticerts::{
    url_base_para_ambiente, ClienteMaticerts, MaticertsError, Orden, PagoAceptadoPorProveedor,
    TokenMaticerts, TokenPagoWompi,
};
use coral_infra::secretos::{AlmacenSecretosPostgres, CifradorSecretos};
use rust_decimal::Decimal;
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

use maticerts::cuerpos::{
    cotizacion, cuenta, dos_cuentas, orden, orden_creada, orden_id, pago_aceptado, RUTA_ORDEN,
    RUTA_PAGO,
};
use maticerts::logs::captura_global;
use maticerts::servidor::{MockMaticerts, Respuesta, PREFIJO};
use maticerts::{PAGO_FALSO, TOKEN_FALSO};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const RUTA_COMPANY: &str = "/company";
const RUTA_PRICING: &str = "/pricing";
const RUTA_ORDENES: &str = "/orders";
const URL_SANDBOX: &str = "https://sandbox-api.maticerts.com/api/v1";
const URL_PRODUCCION: &str = "https://api.maticerts.com/api/v1";

fn decimal(texto: &str) -> Decimal {
    Decimal::from_str(texto).expect("decimal de prueba valido")
}

fn json_del_cuerpo(cuerpo: &str) -> Value {
    serde_json::from_str(cuerpo).expect("cuerpo JSON enviado")
}

fn assert_sin_secretos(texto: &str) {
    assert!(!texto.contains(TOKEN_FALSO), "token en: {texto}");
    assert!(!texto.contains(PAGO_FALSO), "pago en: {texto}");
}

fn token_pago() -> TokenPagoWompi {
    TokenPagoWompi::nuevo(PAGO_FALSO).expect("token de pago falso valido")
}

fn preparar_orden_pagable(mock: &MockMaticerts, estado: &str, total: &str) {
    mock.responder("GET", RUTA_COMPANY, Respuesta::ok(&cuenta(42)));
    mock.responder(
        "GET",
        RUTA_ORDEN,
        Respuesta::ok(&orden(estado, 42, "COP", total)),
    );
}

async fn pagar_autorizado(
    cliente: &ClienteMaticerts,
    total: &str,
) -> Result<PagoAceptadoPorProveedor, MaticertsError> {
    cliente
        .pagar_orden(orden_id(), &token_pago(), decimal(total))
        .await
}

fn assert_sin_cobro(mock: &MockMaticerts) {
    assert_eq!(mock.cuantas("POST"), 0, "no debe enviarse ningun POST");
}

#[tokio::test]
async fn cotizar_y_crear_orden_por_http_real_preservan_decimal() {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    mock.responder("GET", RUTA_COMPANY, Respuesta::ok(&cuenta(42)));
    mock.responder("GET", RUTA_PRICING, Respuesta::ok(&cotizacion("135000.01")));

    let cotizado = cliente.cotizar(1, 1).await.expect("cotizacion");
    assert_eq!(cotizado.total_cop, decimal("135000.01"));

    mock.responder("GET", RUTA_COMPANY, Respuesta::ok(&cuenta(42)));
    mock.responder(
        "POST",
        RUTA_ORDENES,
        Respuesta::ok(&orden_creada("135000.01")),
    );
    let creada = cliente.crear_orden(1, 1).await.expect("orden creada");
    assert_eq!(creada.orden_id, orden_id());
    assert_eq!(creada.total_cop, cotizado.total_cop);

    let crear = &mock.peticiones_de("POST", RUTA_ORDENES)[0];
    assert_eq!(
        json_del_cuerpo(&crear.cuerpo),
        json!({"quantity": 1, "vigencia": 1})
    );
    assert!(mock
        .peticiones()
        .iter()
        .all(|p| p.autorizacion.as_deref() == Some("Bearer token-falso-de-prueba")));
    assert_sin_secretos(&format!("{creada:?} {cliente:?}"));
}

#[tokio::test]
async fn montos_exactos_y_secretos_fuera_de_logs_errores_y_debug() {
    let logs = captura_global();
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);

    mock.responder("GET", RUTA_COMPANY, Respuesta::ok(&cuenta(42)));
    mock.responder(
        "GET",
        RUTA_PRICING,
        Respuesta::ok(&cotizacion("123456789.12")),
    );
    let cotizado = cliente.cotizar(1, 1).await.expect("cotizacion");
    assert_eq!(cotizado.total_cop.to_string(), "123456789.12");

    mock.responder("GET", RUTA_COMPANY, Respuesta::ok(&cuenta(42)));
    mock.responder("POST", RUTA_ORDENES, Respuesta::ok(&orden_creada("0.10")));
    let creada = cliente.crear_orden(1, 1).await.expect("orden creada");
    assert_eq!(creada.total_cop.to_string(), "0.10");

    preparar_orden_pagable(&mock, "PENDING", "0.10");
    mock.responder(
        "POST",
        RUTA_PAGO,
        Respuesta::estado(
            500,
            r#"{"detalle":"token-falso-de-prueba pago-falso-de-prueba"}"#,
        ),
    );
    let error_pago = pagar_autorizado(&cliente, "0.10").await.unwrap_err();
    assert!(matches!(error_pago, MaticertsError::ResultadoDesconocido));

    mock.responder(
        "GET",
        RUTA_COMPANY,
        Respuesta::estado(401, r#"{"detalle":"token-falso-de-prueba"}"#),
    );
    let error_auth = cliente.cotizar(1, 1).await.unwrap_err();
    assert!(matches!(error_auth, MaticertsError::Http(401)));

    let textos = format!(
        "{error_pago} {error_pago:?} {error_auth} {error_auth:?} {cliente:?} {creada:?} {cotizado:?}"
    );
    assert_sin_secretos(&textos);
    assert_sin_secretos(&logs.texto());
    assert!(logs.texto().contains("llamada a MATICERTS completada"));
    assert!(logs
        .texto()
        .contains("resultado desconocido de mutacion MATICERTS"));
}

#[tokio::test]
async fn aceptacion_de_pago_no_es_confirmacion() {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    preparar_orden_pagable(&mock, "PENDING", "135000");
    mock.responder("POST", RUTA_PAGO, Respuesta::ok(&pago_aceptado()));

    let PagoAceptadoPorProveedor { orden_id: aceptada } = pagar_autorizado(&cliente, "135000")
        .await
        .expect("pago aceptado");
    assert_eq!(aceptada, orden_id());
    assert_eq!(mock.llamadas("GET", RUTA_ORDEN), 1);

    let pago = &mock.peticiones_de("POST", RUTA_PAGO)[0];
    assert_eq!(
        json_del_cuerpo(&pago.cuerpo),
        json!({"payment_token": PAGO_FALSO})
    );
    assert_sin_secretos(&format!("{aceptada:?}"));

    mock.responder("GET", RUTA_COMPANY, Respuesta::ok(&cuenta(42)));
    mock.responder(
        "GET",
        RUTA_ORDEN,
        Respuesta::ok(&orden("PAID", 42, "COP", "135000")),
    );
    let consultada: Orden = cliente.consultar_orden(aceptada).await.expect("reconsulta");
    assert_eq!(mock.llamadas("GET", RUTA_ORDEN), 2);
    assert_eq!(consultada.estado, "PAID");
}

#[tokio::test]
async fn no_cobra_si_la_orden_ya_esta_pagada() {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    preparar_orden_pagable(&mock, "PAID", "135000");

    let error = pagar_autorizado(&cliente, "135000").await.unwrap_err();
    assert!(matches!(error, MaticertsError::OrdenNoPagable(_)));
    assert_sin_cobro(&mock);
}

#[tokio::test]
async fn no_cobra_si_el_total_cambio() {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    preparar_orden_pagable(&mock, "PENDING", "135000.01");

    let error = pagar_autorizado(&cliente, "135000").await.unwrap_err();
    assert!(matches!(error, MaticertsError::OrdenNoPagable(_)));
    assert_sin_cobro(&mock);
}

#[tokio::test]
async fn no_cobra_si_la_orden_es_de_otra_cuenta() {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    mock.responder("GET", RUTA_COMPANY, Respuesta::ok(&cuenta(42)));
    mock.responder(
        "GET",
        RUTA_ORDEN,
        Respuesta::ok(&orden("PENDING", 99, "COP", "135000")),
    );

    let error = pagar_autorizado(&cliente, "135000").await.unwrap_err();
    assert!(matches!(error, MaticertsError::OrdenInvalida));
    assert_sin_cobro(&mock);
}

#[tokio::test]
async fn no_cobra_si_la_credencial_pertenece_a_otra_cuenta() {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    mock.responder("GET", RUTA_COMPANY, Respuesta::ok(&cuenta(99)));
    mock.responder(
        "GET",
        RUTA_ORDEN,
        Respuesta::ok(&orden("PENDING", 42, "COP", "135000")),
    );

    let error = pagar_autorizado(&cliente, "135000").await.unwrap_err();
    assert!(matches!(error, MaticertsError::CuentaAjena));
    assert_sin_cobro(&mock);
}

#[tokio::test]
async fn no_cobra_si_hay_varias_empresas_en_la_credencial() {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    mock.responder("GET", RUTA_COMPANY, Respuesta::ok(&dos_cuentas()));
    mock.responder(
        "GET",
        RUTA_ORDEN,
        Respuesta::ok(&orden("PENDING", 42, "COP", "135000")),
    );

    let error = pagar_autorizado(&cliente, "135000").await.unwrap_err();
    assert!(matches!(error, MaticertsError::CuentaAjena));
    assert_sin_cobro(&mock);
}

#[tokio::test]
async fn credenciales_incorrectas_no_crean_orden() {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    mock.responder(
        "GET",
        RUTA_COMPANY,
        Respuesta::estado(401, r#"{"success":false}"#),
    );

    let error = cliente.crear_orden(1, 1).await.unwrap_err();
    assert!(matches!(error, MaticertsError::Http(401)));
    assert_eq!(mock.cuantas("POST"), 0);
}

#[tokio::test]
async fn cuenta_ajena_no_crea_orden() {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    mock.responder("GET", RUTA_COMPANY, Respuesta::ok(&cuenta(99)));

    let error = cliente.crear_orden(1, 1).await.unwrap_err();
    assert!(matches!(error, MaticertsError::CuentaAjena));
    assert_eq!(mock.cuantas("POST"), 0);
}

async fn assert_creacion_ambigua(respuesta: Respuesta) {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    mock.responder("GET", RUTA_COMPANY, Respuesta::ok(&cuenta(42)));
    mock.responder("POST", RUTA_ORDENES, respuesta);

    let error = cliente.crear_orden(1, 1).await.unwrap_err();
    assert!(matches!(error, MaticertsError::ResultadoDesconocido));
    assert_eq!(mock.llamadas("POST", RUTA_ORDENES), 1);
    assert_sin_secretos(&format!("{error} {error:?}"));
    assert_sin_secretos(&captura_global().texto());
}

#[tokio::test]
async fn creacion_con_500_es_ambigua_y_no_se_reintenta() {
    assert_creacion_ambigua(Respuesta::estado(
        500,
        r#"{"secret":"token-falso-de-prueba"}"#,
    ))
    .await;
}

#[tokio::test]
async fn creacion_con_409_es_ambigua_y_no_se_reintenta() {
    assert_creacion_ambigua(Respuesta::estado(409, r#"{"success":false}"#)).await;
}

#[tokio::test]
async fn creacion_con_408_es_ambigua_y_no_se_reintenta() {
    assert_creacion_ambigua(Respuesta::estado(408, "")).await;
}

async fn assert_creacion_ambigua_con_redireccion(codigo: u16) {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    mock.responder("GET", RUTA_COMPANY, Respuesta::ok(&cuenta(42)));
    mock.responder(
        "POST",
        RUTA_ORDENES,
        Respuesta::estado(codigo, "").con_cabecera("location", &mock.url("/otro")),
    );
    mock.responder("POST", "/otro", Respuesta::ok(&orden_creada("135000")));

    let error = cliente.crear_orden(1, 1).await.unwrap_err();
    assert!(matches!(error, MaticertsError::ResultadoDesconocido));
    assert_eq!(mock.cuantas("POST"), 1);
    assert_eq!(mock.llamadas("POST", "/otro"), 0);
    assert_sin_secretos(&format!("{error} {error:?}"));
    assert_sin_secretos(&captura_global().texto());
}

#[tokio::test]
async fn creacion_con_302_es_ambigua_y_no_se_reintenta() {
    assert_creacion_ambigua_con_redireccion(302).await;
}

#[tokio::test]
async fn creacion_con_307_es_ambigua_y_no_se_reintenta() {
    assert_creacion_ambigua_con_redireccion(307).await;
}

#[tokio::test]
async fn creacion_con_json_invalido_es_ambigua_y_no_se_reintenta() {
    assert_creacion_ambigua(Respuesta::ok("respuesta-rota-no-json")).await;
}

#[tokio::test]
async fn creacion_con_success_falso_es_ambigua_y_no_se_reintenta() {
    assert_creacion_ambigua(Respuesta::ok(
        r#"{"success":false,"message":"token-falso-de-prueba"}"#,
    ))
    .await;
}

#[tokio::test]
async fn creacion_con_datos_vacios_es_ambigua_y_no_se_reintenta() {
    assert_creacion_ambigua(Respuesta::ok(r#"{"success":true,"data":{}}"#)).await;
}

#[tokio::test]
async fn creacion_con_order_id_no_uuid_es_ambigua_y_no_se_reintenta() {
    assert_creacion_ambigua(Respuesta::ok(
        r#"{"success":true,"data":{"order_id":123,"total_amount":135000}}"#,
    ))
    .await;
}

#[tokio::test]
async fn creacion_con_cuerpo_cortado_tras_200_es_ambigua_y_no_se_reintenta() {
    assert_creacion_ambigua(Respuesta::cortada()).await;
}

fn respuesta_http_company(cuerpo: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
        cuerpo.len(),
        cuerpo
    )
}

fn es_solicitud_post_ordenes(primera: &str) -> bool {
    primera.starts_with("POST ") && primera.contains("/orders") && !primera.contains("/pay")
}

async fn atender_conexion_sin_respuesta(
    mut stream: TcpStream,
    posts: Arc<AtomicUsize>,
    cuerpo_company: String,
) {
    let solicitud = leer_solicitud_http(&mut stream).await;
    let texto = String::from_utf8_lossy(&solicitud);
    let primera = texto.lines().next().unwrap_or_default();
    if es_solicitud_post_ordenes(primera) {
        posts.fetch_add(1, Ordering::SeqCst);
        return;
    }
    if primera.starts_with("GET ") && primera.contains("/company") {
        let respuesta = respuesta_http_company(&cuerpo_company);
        let _ = stream.write_all(respuesta.as_bytes()).await;
    }
}

async fn escucha_corte_post_ordenes() -> (String, Arc<AtomicUsize>) {
    let escucha = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind de escucha sin respuesta");
    let direccion = escucha
        .local_addr()
        .expect("direccion escucha sin respuesta");
    let posts = Arc::new(AtomicUsize::new(0));
    let posts_tarea = posts.clone();
    let cuerpo_company = cuenta(42);
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = escucha.accept().await else {
                break;
            };
            let posts_conn = posts_tarea.clone();
            let cuerpo = cuerpo_company.clone();
            atender_conexion_sin_respuesta(stream, posts_conn, cuerpo).await;
        }
    });
    (format!("http://{direccion}{PREFIJO}"), posts)
}

async fn leer_solicitud_http(stream: &mut TcpStream) -> Vec<u8> {
    let mut buf = Vec::new();
    let mut trozo = [0u8; 4096];
    loop {
        let leidos = stream.read(&mut trozo).await.unwrap_or(0);
        if leidos == 0 {
            break;
        }
        buf.extend_from_slice(&trozo[..leidos]);
        let Some(inicio_cuerpo) = buf.windows(4).position(|w| w == b"\r\n\r\n") else {
            continue;
        };
        let fin_cabeceras = inicio_cuerpo + 4;
        let cabeceras = String::from_utf8_lossy(&buf[..inicio_cuerpo]);
        let largo = cabeceras
            .lines()
            .skip(1)
            .filter_map(|linea| {
                let (nombre, valor) = linea.split_once(':')?;
                nombre
                    .eq_ignore_ascii_case("content-length")
                    .then(|| valor.trim().parse::<usize>().ok())?
            })
            .next()
            .unwrap_or(0);
        if buf.len() >= fin_cabeceras + largo {
            break;
        }
    }
    buf
}

#[tokio::test]
async fn creacion_con_corte_antes_de_cabeceras_es_ambigua_y_no_se_reintenta() {
    captura_global();
    let (url_base, posts) = escucha_corte_post_ordenes().await;
    let token = TokenMaticerts::nuevo(TOKEN_FALSO).expect("token falso valido");
    let cliente =
        ClienteMaticerts::con_url_base_para_pruebas(&url_base, 42, token).expect("cliente");

    let error = cliente.crear_orden(1, 1).await.unwrap_err();
    assert!(matches!(error, MaticertsError::ResultadoDesconocido));
    assert_eq!(posts.load(Ordering::SeqCst), 1);
    assert_sin_secretos(&format!("{error} {error:?}"));
    assert_sin_secretos(&captura_global().texto());
}

#[tokio::test]
async fn pago_con_502_es_ambiguo_y_no_se_reintenta() {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    preparar_orden_pagable(&mock, "PENDING", "135000");
    mock.responder(
        "POST",
        RUTA_PAGO,
        Respuesta::estado(502, r#"{"message":"pago-falso-de-prueba"}"#),
    );

    let error = pagar_autorizado(&cliente, "135000").await.unwrap_err();
    assert!(matches!(error, MaticertsError::ResultadoDesconocido));
    assert_eq!(mock.llamadas("POST", RUTA_PAGO), 1);
    assert_sin_secretos(&format!("{error} {error:?}"));
    assert_sin_secretos(&captura_global().texto());
}

async fn assert_pago_ambiguo_con_redireccion(codigo: u16) {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    preparar_orden_pagable(&mock, "PENDING", "135000");
    mock.responder(
        "POST",
        RUTA_PAGO,
        Respuesta::estado(codigo, "").con_cabecera("location", &mock.url("/otro")),
    );
    mock.responder("POST", "/otro", Respuesta::ok(&pago_aceptado()));

    let error = pagar_autorizado(&cliente, "135000").await.unwrap_err();
    assert!(matches!(error, MaticertsError::ResultadoDesconocido));
    assert_eq!(mock.cuantas("POST"), 1);
    assert_eq!(mock.llamadas("POST", "/otro"), 0);
    assert_sin_secretos(&format!("{error} {error:?}"));
    assert_sin_secretos(&captura_global().texto());
}

#[tokio::test]
async fn pago_con_302_es_ambiguo_y_no_se_reintenta() {
    assert_pago_ambiguo_con_redireccion(302).await;
}

#[tokio::test]
async fn pago_con_307_es_ambiguo_y_no_se_reintenta() {
    assert_pago_ambiguo_con_redireccion(307).await;
}

#[tokio::test]
async fn pago_con_conexion_cortada_es_ambiguo_y_no_se_reintenta() {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    preparar_orden_pagable(&mock, "PENDING", "135000");
    mock.responder("POST", RUTA_PAGO, Respuesta::cortada());

    let error = pagar_autorizado(&cliente, "135000").await.unwrap_err();
    assert!(matches!(error, MaticertsError::ResultadoDesconocido));
    assert_eq!(mock.llamadas("POST", RUTA_PAGO), 1);
}

const TIMEOUT_PRUEBA: Duration = Duration::from_millis(300);
const RETRASO_PRUEBA: Duration = Duration::from_secs(3);

#[tokio::test]
async fn creacion_con_timeout_es_ambigua_y_no_se_reintenta() {
    let captura = captura_global();
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente_con_timeout(42, TIMEOUT_PRUEBA);
    mock.responder("GET", RUTA_COMPANY, Respuesta::ok(&cuenta(42)));
    mock.responder(
        "POST",
        RUTA_ORDENES,
        Respuesta::ok(&orden_creada("135000")).con_retraso(RETRASO_PRUEBA),
    );

    let error = cliente.crear_orden(1, 1).await.unwrap_err();
    assert!(matches!(error, MaticertsError::ResultadoDesconocido));
    assert_eq!(mock.llamadas("POST", RUTA_ORDENES), 1);
    assert!(captura.texto().contains("tiempo agotado"));
    assert_sin_secretos(&format!("{error} {error:?}"));
}

#[tokio::test]
async fn pago_con_timeout_es_ambiguo_y_no_se_reintenta() {
    let captura = captura_global();
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente_con_timeout(42, TIMEOUT_PRUEBA);
    preparar_orden_pagable(&mock, "PENDING", "135000");
    mock.responder(
        "POST",
        RUTA_PAGO,
        Respuesta::ok(r#"{"success":true}"#).con_retraso(RETRASO_PRUEBA),
    );

    let error = pagar_autorizado(&cliente, "135000").await.unwrap_err();
    assert!(matches!(error, MaticertsError::ResultadoDesconocido));
    assert_eq!(mock.llamadas("POST", RUTA_PAGO), 1);
    assert!(captura.texto().contains("tiempo agotado"));
    assert_sin_secretos(&format!("{error} {error:?}"));
}

#[tokio::test]
async fn orden_malformada_es_orden_invalida_y_no_se_cobra() {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    mock.responder("GET", RUTA_COMPANY, Respuesta::ok(&cuenta(42)));
    for _ in 0..2 {
        mock.responder(
            "GET",
            RUTA_ORDEN,
            Respuesta::ok(r#"{"success":true,"dataRecords":{"data":{"uuid":"malo"}}}"#),
        );
    }

    let error = cliente.consultar_orden(orden_id()).await.unwrap_err();
    assert!(matches!(error, MaticertsError::OrdenInvalida));
    let error = pagar_autorizado(&cliente, "135000").await.unwrap_err();
    assert!(matches!(error, MaticertsError::OrdenInvalida));
    assert_sin_cobro(&mock);
}

#[tokio::test]
async fn rechazo_de_pago_queda_en_logs_sin_secretos() {
    let logs = captura_global();
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    mock.responder("GET", RUTA_COMPANY, Respuesta::ok(&cuenta(99)));

    let error = pagar_autorizado(&cliente, "135000").await.unwrap_err();
    assert!(matches!(error, MaticertsError::CuentaAjena));
    let texto = logs.texto();
    assert!(texto.contains("MATICERTS rechazo la operacion"));
    assert!(texto.contains("pagar_orden"));
    assert_sin_secretos(&texto);
}

#[tokio::test]
async fn cantidad_cero_no_envia_http() {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);

    assert!(matches!(
        cliente.cotizar(0, 1).await,
        Err(MaticertsError::Validacion(_))
    ));
    assert!(matches!(
        cliente.crear_orden(0, 1).await,
        Err(MaticertsError::Validacion(_))
    ));
    assert_eq!(mock.total(), 0);
}

#[tokio::test]
async fn vigencia_tres_no_envia_http() {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);

    assert!(matches!(
        cliente.cotizar(1, 3).await,
        Err(MaticertsError::Validacion(_))
    ));
    assert!(matches!(
        cliente.crear_orden(1, 3).await,
        Err(MaticertsError::Validacion(_))
    ));
    assert_eq!(mock.total(), 0);
}

async fn error_de_orden_con_total(total_crudo: &str) -> MaticertsError {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    mock.responder(
        "GET",
        RUTA_ORDEN,
        Respuesta::ok(&orden("PENDING", 42, "COP", total_crudo)),
    );
    cliente.consultar_orden(orden_id()).await.unwrap_err()
}

#[tokio::test]
async fn dinero_con_tres_decimales_se_rechaza() {
    for total in ["135000.001", r#""12.345""#] {
        let error = error_de_orden_con_total(total).await;
        assert!(
            matches!(error, MaticertsError::OrdenInvalida),
            "acepto {total}"
        );
    }
}

#[tokio::test]
async fn dinero_negativo_se_rechaza() {
    for total in ["-1", "-0.01", r#""-1.00""#] {
        let error = error_de_orden_con_total(total).await;
        assert!(
            matches!(error, MaticertsError::OrdenInvalida),
            "acepto {total}"
        );
    }
}

#[tokio::test]
async fn dinero_con_exponente_no_se_acepta() {
    for total in ["1E99", "1e3", "1.5e2", r#""1E99""#] {
        let error = error_de_orden_con_total(total).await;
        assert!(
            matches!(error, MaticertsError::OrdenInvalida),
            "acepto {total}"
        );
    }
}

#[tokio::test]
async fn dinero_como_texto_basura_se_rechaza() {
    for total in [r#""NaN""#, r#""Infinity""#, r#""""#, "true", "null"] {
        let error = error_de_orden_con_total(total).await;
        assert!(
            matches!(error, MaticertsError::OrdenInvalida),
            "acepto {total}"
        );
    }
}

#[tokio::test]
async fn moneda_no_cop_se_rechaza() {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    mock.responder("GET", RUTA_COMPANY, Respuesta::ok(&cuenta(42)));
    mock.responder(
        "GET",
        RUTA_PRICING,
        Respuesta::ok(
            r#"{"success":true,"dataRecords":{"data":{"currency":"USD","quantity":1,"vigencia":1,"total":135000}}}"#,
        ),
    );
    assert!(matches!(
        cliente.cotizar(1, 1).await,
        Err(MaticertsError::RespuestaInvalida)
    ));

    mock.responder(
        "GET",
        RUTA_ORDEN,
        Respuesta::ok(&orden("PENDING", 42, "USD", "135000")),
    );
    assert!(matches!(
        cliente.consultar_orden(orden_id()).await,
        Err(MaticertsError::OrdenInvalida)
    ));
}

#[tokio::test]
async fn destino_de_ambiente_es_fijo_y_token_redactado() {
    assert_eq!(url_base_para_ambiente(Ambiente::Habilitacion), URL_SANDBOX);
    assert_eq!(url_base_para_ambiente(Ambiente::Produccion), URL_PRODUCCION);

    let token = || TokenMaticerts::nuevo(TOKEN_FALSO).expect("token falso valido");
    let sandbox = ClienteMaticerts::nuevo(Ambiente::Habilitacion, 42, token()).expect("cliente");
    let texto_sandbox = format!("{sandbox:?}");
    assert!(texto_sandbox.contains(URL_SANDBOX));
    assert!(texto_sandbox.contains("[REDACTED]"));
    assert_sin_secretos(&texto_sandbox);

    let produccion = ClienteMaticerts::nuevo(Ambiente::Produccion, 42, token()).expect("cliente");
    let texto_produccion = format!("{produccion:?}");
    assert!(texto_produccion.contains(URL_PRODUCCION));
    assert!(!texto_produccion.contains("sandbox"));
    assert_sin_secretos(&texto_produccion);
}

#[tokio::test]
async fn redireccion_en_consulta_no_se_sigue() {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    mock.responder(
        "GET",
        RUTA_COMPANY,
        Respuesta::estado(307, "").con_cabecera("location", &mock.url("/capturado")),
    );
    mock.responder("GET", "/capturado", Respuesta::ok(&cuenta(42)));

    let error = cliente.cotizar(1, 1).await.unwrap_err();
    assert!(matches!(error, MaticertsError::Http(307)));
    assert_eq!(mock.llamadas("GET", "/capturado"), 0);
    assert_eq!(mock.total(), 1);
}

#[tokio::test]
async fn redireccion_en_mutacion_no_se_sigue() {
    let mock = MockMaticerts::iniciar().await;
    let cliente = mock.cliente(42);
    mock.responder("GET", RUTA_COMPANY, Respuesta::ok(&cuenta(42)));
    mock.responder(
        "POST",
        RUTA_ORDENES,
        Respuesta::estado(307, "").con_cabecera("location", &mock.url("/capturado")),
    );
    mock.responder("POST", "/capturado", Respuesta::ok(&orden_creada("135000")));

    let error = cliente.crear_orden(1, 1).await.unwrap_err();
    assert!(matches!(error, MaticertsError::ResultadoDesconocido));
    assert_eq!(mock.llamadas("POST", "/capturado"), 0);
    assert_eq!(mock.llamadas("POST", RUTA_ORDENES), 1);
}

async fn preparar_empresa(pool: &PgPool, con_cuenta: bool) -> Uuid {
    let empresa_id = Uuid::new_v4();
    let nit = format!("{:09}", Uuid::new_v4().as_u128() % 1_000_000_000);
    let cuenta_id: Option<i64> = con_cuenta.then_some(42);
    let mut tx = iniciar_tx_tenant(pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx de empresa");
    sqlx::query(
        "INSERT INTO empresas (id, nit, dv, razon_social, ambiente, maticerts_cuenta_id)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(empresa_id)
    .bind(nit)
    .bind("7")
    .bind("Empresa Falsa de Prueba")
    .bind(Ambiente::Habilitacion.como_db())
    .bind(cuenta_id)
    .execute(&mut *tx)
    .await
    .expect("insertar empresa de prueba");
    tx.commit().await.expect("commit empresa de prueba");
    empresa_id
}

async fn preparar_almacen_y_pool() -> Option<(PgPool, AlmacenSecretosPostgres)> {
    let url = common::url_base_de_pruebas()?;
    let admin_pool = crear_pool(&url).await.expect("pool admin de pruebas");
    let pool = common::preparar_pool_app(&admin_pool, &url).await;
    let almacen =
        AlmacenSecretosPostgres::nuevo(pool.clone(), CifradorSecretos::desde_bytes([0x5a; 32]));
    Some((pool, almacen))
}

#[tokio::test]
async fn desde_empresa_con_configuracion_completa_prepara_cliente() {
    let Some((pool, almacen)) = preparar_almacen_y_pool().await else {
        return;
    };
    let empresa_id = preparar_empresa(&pool, true).await;
    almacen
        .guardar(
            empresa_id,
            TipoSecreto::MaticertsToken,
            TOKEN_FALSO.as_bytes(),
        )
        .await
        .expect("guardar token de prueba");

    let cliente = ClienteMaticerts::desde_empresa(&pool, &almacen, empresa_id)
        .await
        .expect("cliente preparado");
    let texto = format!("{cliente:?}");
    assert!(texto.contains(URL_SANDBOX));
    assert_sin_secretos(&texto);
}

#[tokio::test]
async fn desde_empresa_sin_token_falla_sin_revelar_secretos() {
    let Some((pool, almacen)) = preparar_almacen_y_pool().await else {
        return;
    };
    let empresa_id = preparar_empresa(&pool, true).await;

    let error = ClienteMaticerts::desde_empresa(&pool, &almacen, empresa_id)
        .await
        .unwrap_err();
    assert!(matches!(error, MaticertsError::TokenFaltante));
    assert_eq!(
        error.to_string(),
        "la empresa no tiene token de MATICERTS configurado"
    );
    assert_sin_secretos(&format!("{error} {error:?}"));
}

fn bytes_token_invalido() -> Vec<u8> {
    let mut bytes = TOKEN_FALSO.as_bytes().to_vec();
    bytes.push(0x7f);
    bytes
}

#[tokio::test]
async fn desde_empresa_con_token_invalido_falla_sin_revelar_secretos() {
    let logs = captura_global();
    let Some((pool, almacen)) = preparar_almacen_y_pool().await else {
        return;
    };
    let empresa_id = preparar_empresa(&pool, true).await;
    almacen
        .guardar(
            empresa_id,
            TipoSecreto::MaticertsToken,
            &bytes_token_invalido(),
        )
        .await
        .expect("guardar token invalido de prueba");

    let error = ClienteMaticerts::desde_empresa(&pool, &almacen, empresa_id)
        .await
        .unwrap_err();
    assert!(matches!(error, MaticertsError::TokenInvalido));
    assert_eq!(
        error.to_string(),
        "el token de MATICERTS tiene un formato invalido"
    );
    assert_sin_secretos(&format!("{error} {error:?}"));
    assert_sin_secretos(&logs.texto());
}

#[tokio::test]
async fn desde_empresa_sin_cuenta_falla_con_error_claro() {
    let Some((pool, almacen)) = preparar_almacen_y_pool().await else {
        return;
    };
    let empresa_id = preparar_empresa(&pool, false).await;
    almacen
        .guardar(
            empresa_id,
            TipoSecreto::MaticertsToken,
            TOKEN_FALSO.as_bytes(),
        )
        .await
        .expect("guardar token de prueba");

    let error = ClienteMaticerts::desde_empresa(&pool, &almacen, empresa_id)
        .await
        .unwrap_err();
    assert!(matches!(error, MaticertsError::CuentaFaltante));
    assert_eq!(
        error.to_string(),
        "la empresa no tiene cuenta de MATICERTS configurada"
    );
    assert_sin_secretos(&format!("{error} {error:?}"));
}

#[tokio::test]
async fn desde_empresa_inexistente_falla_con_empresa_no_encontrada() {
    let Some((pool, almacen)) = preparar_almacen_y_pool().await else {
        return;
    };

    let error = ClienteMaticerts::desde_empresa(&pool, &almacen, Uuid::new_v4())
        .await
        .unwrap_err();
    assert!(matches!(error, MaticertsError::EmpresaNoEncontrada));
    assert_sin_secretos(&format!("{error} {error:?}"));
}
