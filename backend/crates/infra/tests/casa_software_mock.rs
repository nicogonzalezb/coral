#![allow(dead_code)]

mod matias;

use std::sync::Arc;
use std::time::Duration;

use coral_domain::Ambiente;
use coral_infra::facturacion::{
    AdaptadorCasaSoftware, AprovisionadorProveedor, CredencialesCasaSoftware, ErrorCasaSoftware,
    FabricaProveedorMatias, SolicitudSubcuenta,
};
use coral_infra::secretos::{AlmacenSecretosPostgres, CifradorSecretos};
use matias::logs::captura_global;
use matias::servidor::{MockMatias, Respuesta};
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

const TOKEN_PLATAFORMA: &str = "token-ficticio-plataforma";
const PRINCIPAL: &str = "c9bf9b52-3c24-4a86-a716-446655440000";
const SUBCUENTA: &str = "1f3a0b11-b698-11f1-a6c7-d843ae899220";
const NIT: &str = "900123456";

fn adaptador(mock: &MockMatias, uuid_principal: Option<&str>) -> AdaptadorCasaSoftware {
    let principal = uuid_principal.map(str::to_owned);
    let credenciales = CredencialesCasaSoftware::desde_lookup(move |nombre| match nombre {
        "CORAL_MATIAS_CASA_SOFTWARE_TOKEN_SANDBOX" => Some(TOKEN_PLATAFORMA.to_owned()),
        "CORAL_MATIAS_CASA_SOFTWARE_COMPANY_UUID_SANDBOX" => principal.clone(),
        _ => None,
    });
    let pool = PgPool::connect_lazy("postgres://sin-uso@127.0.0.1:1/sin_uso").expect("pool");
    let almacen =
        AlmacenSecretosPostgres::nuevo(pool.clone(), CifradorSecretos::desde_bytes([7; 32]));
    FabricaProveedorMatias::nuevo(pool, almacen)
        .con_casa_software(credenciales)
        .con_url_para_pruebas(&mock.url_base(), Duration::from_millis(300))
        .aprovisionador()
}

fn solicitud() -> SolicitudSubcuenta {
    SolicitudSubcuenta {
        nit: NIT.to_owned(),
        razon_social: "Empresa Ficticia SAS".to_owned(),
        correo: "facturacion@ejemplo.test".to_owned(),
    }
}

fn pagina(filas: Value, ultima: u64) -> String {
    json!({ "success": true, "dataRecords": { "data": filas, "last_page": ultima } }).to_string()
}

fn fila(nit: &str, uuid: &str, activa: u8) -> Value {
    json!({
        "uuid": uuid,
        "dni": nit,
        "email": "facturacion@ejemplo.test",
        "company": { "id": 845, "active": activa }
    })
}

fn creada() -> String {
    json!({ "success": true, "dataRecords": { "uuid": SUBCUENTA } }).to_string()
}

#[tokio::test]
async fn la_busqueda_recorre_paginas_y_nunca_envia_client_uuid() {
    let mock = MockMatias::iniciar().await;
    let ruta = "/company/customers";
    let parcial = fila("9001234560", PRINCIPAL, 1);
    mock.responder("GET", ruta, Respuesta::ok(&pagina(json!([parcial]), 2)));
    let exacta = fila(NIT, SUBCUENTA, 1);
    mock.responder("GET", ruta, Respuesta::ok(&pagina(json!([exacta]), 2)));
    mock.responder("GET", ruta, Respuesta::ok(&pagina(json!([]), 1)));

    let encontradas = adaptador(&mock, None)
        .buscar_subcuentas(Ambiente::Habilitacion, Uuid::new_v4(), NIT)
        .await
        .expect("busqueda");

    assert_eq!(encontradas.len(), 1);
    assert_eq!(encontradas[0].uuid.to_string(), SUBCUENTA);
    assert!(encontradas[0].activa);
    let consultas: Vec<String> = mock
        .peticiones()
        .into_iter()
        .map(|peticion| peticion.consulta.expect("consulta"))
        .collect();
    assert_eq!(
        consultas,
        [
            "is_active=1&search=900123456&page=1",
            "is_active=1&search=900123456&page=2",
            "is_active=0&search=900123456&page=1",
        ]
    );
    for peticion in mock.peticiones() {
        assert_eq!(
            peticion.autorizacion.as_deref(),
            Some(format!("Bearer {TOKEN_PLATAFORMA}").as_str())
        );
        assert_eq!(peticion.accept.as_deref(), Some("application/json"));
    }
}

#[tokio::test]
async fn la_busqueda_deduplica_subcuentas_repetidas_por_uuid() {
    let mock = MockMatias::iniciar().await;
    let ruta = "/company/customers";
    let activa = fila(NIT, SUBCUENTA, 1);
    let inactiva = fila(NIT, SUBCUENTA, 0);
    mock.responder("GET", ruta, Respuesta::ok(&pagina(json!([activa]), 1)));
    mock.responder("GET", ruta, Respuesta::ok(&pagina(json!([inactiva]), 1)));

    let encontradas = adaptador(&mock, None)
        .buscar_subcuentas(Ambiente::Habilitacion, Uuid::new_v4(), NIT)
        .await
        .expect("busqueda");

    assert_eq!(encontradas.len(), 1);
    assert_eq!(encontradas[0].uuid.to_string(), SUBCUENTA);
    assert!(encontradas[0].activa);
}

#[tokio::test]
async fn una_respuesta_ambigua_no_se_toma_como_ausencia() {
    let mock = MockMatias::iniciar().await;
    mock.responder("GET", "/company/customers", Respuesta::ok(r#"{"data":[]}"#));

    let resultado = adaptador(&mock, None)
        .buscar_subcuentas(Ambiente::Habilitacion, Uuid::new_v4(), NIT)
        .await;

    assert_eq!(resultado, Err(ErrorCasaSoftware::RespuestaInvalida));
}

#[tokio::test]
async fn crear_envia_cuerpo_plano_y_consulta_la_empresa_principal_una_sola_vez() {
    let mock = MockMatias::iniciar().await;
    let principal = json!({ "success": true, "dataRecords": { "data": { "uuid": PRINCIPAL } } });
    mock.responder("GET", "/company", Respuesta::ok(&principal.to_string()));
    let ruta_alta = format!("/company/{PRINCIPAL}/customer");
    mock.responder("POST", &ruta_alta, Respuesta::ok(&creada()));
    mock.responder("POST", &ruta_alta, Respuesta::ok(&creada()));
    let adaptador = adaptador(&mock, None);

    for _ in 0..2 {
        let uuid = adaptador
            .crear_subcuenta(Ambiente::Habilitacion, Uuid::new_v4(), &solicitud())
            .await
            .expect("alta");
        assert_eq!(uuid.to_string(), SUBCUENTA);
    }

    assert_eq!(mock.llamadas("GET", "/company"), 1);
    assert!(mock
        .peticiones()
        .iter()
        .all(|peticion| peticion.consulta.is_none()));
    let altas = mock.peticiones_de("POST", &ruta_alta);
    let cuerpo: Value = serde_json::from_str(&altas[0].cuerpo).expect("json plano");
    assert!(cuerpo.get("records").is_none());
    assert_eq!(cuerpo["dni"], NIT);
    assert_eq!(cuerpo["email"], "facturacion@ejemplo.test");
    assert_eq!(cuerpo["password"], cuerpo["password_confirmation"]);
    let clave = cuerpo["password"].as_str().expect("clave");
    let otra: Value = serde_json::from_str(&altas[1].cuerpo).expect("json");
    assert_ne!(otra["password"], cuerpo["password"]);
    let logs = captura_global().texto();
    assert!(!logs.contains(clave));
    assert!(!logs.contains(TOKEN_PLATAFORMA));
}

#[tokio::test]
async fn los_errores_del_alta_tienen_codigos_estables() {
    let casos = [
        (401, "{}", ErrorCasaSoftware::NoAutenticado),
        (
            403,
            r#"{"message":"El plan FREE no permite agregar clientes."}"#,
            ErrorCasaSoftware::NoAutorizado,
        ),
        (404, "{}", ErrorCasaSoftware::EmpresaPrincipalNoEncontrada),
        (
            422,
            r#"{"errors":{"dni":["El NIT ya existe"]}}"#,
            ErrorCasaSoftware::Duplicado,
        ),
        (
            422,
            r#"{"errors":{"email":["El correo no es v\u00e1lido"]}}"#,
            ErrorCasaSoftware::DatosInvalidos,
        ),
        (429, "{}", ErrorCasaSoftware::Limite),
        (500, "{}", ErrorCasaSoftware::NoDisponible),
        (302, "{}", ErrorCasaSoftware::NoDisponible),
        (200, "no es json", ErrorCasaSoftware::RespuestaInvalida),
    ];
    for (estado, cuerpo, esperado) in casos {
        let mock = MockMatias::iniciar().await;
        let ruta = format!("/company/{PRINCIPAL}/customer");
        mock.responder("POST", &ruta, Respuesta::estado(estado, cuerpo));

        let resultado = adaptador(&mock, Some(PRINCIPAL))
            .crear_subcuenta(Ambiente::Habilitacion, Uuid::new_v4(), &solicitud())
            .await;

        assert_eq!(resultado, Err(esperado), "{estado} {cuerpo}");
        assert_eq!(mock.cuantas("POST"), 1);
    }
}

#[tokio::test]
async fn un_alta_sin_respuesta_no_se_repite() {
    let mock = MockMatias::iniciar().await;
    let ruta = format!("/company/{PRINCIPAL}/customer");
    mock.responder(
        "POST",
        &ruta,
        Respuesta::ok(&creada()).con_retraso(Duration::from_secs(1)),
    );

    let resultado = adaptador(&mock, Some(PRINCIPAL))
        .crear_subcuenta(Ambiente::Habilitacion, Uuid::new_v4(), &solicitud())
        .await;

    assert_eq!(resultado, Err(ErrorCasaSoftware::NoDisponible));
    assert_eq!(mock.cuantas("POST"), 1);
}

#[tokio::test]
async fn el_token_de_un_ambiente_no_sirve_para_el_otro() {
    let mock = MockMatias::iniciar().await;

    let resultado = adaptador(&mock, Some(PRINCIPAL))
        .crear_subcuenta(Ambiente::Produccion, Uuid::new_v4(), &solicitud())
        .await;

    assert_eq!(resultado, Err(ErrorCasaSoftware::NoConfigurada));
    assert!(mock.peticiones().is_empty());
}

#[tokio::test]
async fn adaptador_casa_software_funciona_polimorficamente_detras_de_arc_dyn_aprovisionador() {
    let mock = MockMatias::iniciar().await;
    let ruta_busqueda = "/company/customers";
    let exacta = fila(NIT, SUBCUENTA, 1);
    mock.responder(
        "GET",
        ruta_busqueda,
        Respuesta::ok(&pagina(json!([exacta]), 1)),
    );
    mock.responder("GET", ruta_busqueda, Respuesta::ok(&pagina(json!([]), 1)));
    let ruta_alta = format!("/company/{PRINCIPAL}/customer");
    mock.responder("POST", &ruta_alta, Respuesta::ok(&creada()));

    let aprovisionador: Arc<dyn AprovisionadorProveedor> =
        Arc::new(adaptador(&mock, Some(PRINCIPAL)));

    let encontradas = aprovisionador
        .buscar_subcuentas(Ambiente::Habilitacion, Uuid::new_v4(), NIT)
        .await
        .expect("busqueda polimorfica");
    assert_eq!(encontradas.len(), 1);
    assert_eq!(encontradas[0].uuid.to_string(), SUBCUENTA);
    assert!(encontradas[0].activa);

    let uuid = aprovisionador
        .crear_subcuenta(Ambiente::Habilitacion, Uuid::new_v4(), &solicitud())
        .await
        .expect("creacion polimorfica");
    assert_eq!(uuid.to_string(), SUBCUENTA);
}
