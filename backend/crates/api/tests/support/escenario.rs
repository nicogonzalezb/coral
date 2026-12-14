use std::sync::Arc;
use std::time::Duration;

use axum::http::header;
use coral_infra::db::crear_pool;
use coral_infra::facturacion::ResultadoEmision;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    ahora_unix, borrador_ejemplo, crear_verificador_y_clave, firmar_token, insertar_empresa,
    preparar_pool_app, sembrar_resolucion_y_token, servir, url_base_de_pruebas,
    FabricaProveedorFalsa, ORIGEN_PERMITIDO,
};

pub struct EscenarioEmision {
    pub base: String,
    pub _servidor: tokio::task::JoinHandle<()>,
    pub cliente: reqwest::Client,
    pub token: String,
    pub token_ext: String,
    pub token_facturador: String,
    pub empresa: Uuid,
    pub usuario: Uuid,
    pub externo: Uuid,
    pub fabrica: Arc<FabricaProveedorFalsa>,
    pub admin: PgPool,
}

pub async fn preparar_emision() -> Option<EscenarioEmision> {
    preparar_emision_con_espera(coral_api::app::ESPERA_LIBERACION).await
}

pub async fn preparar_emision_con_espera(espera: Duration) -> Option<EscenarioEmision> {
    let database_url = url_base_de_pruebas()?;
    let admin = crear_pool(&database_url).await.expect("admin");
    let app_pool = preparar_pool_app(&admin, &database_url).await;
    let (verificador, clave) = crear_verificador_y_clave();
    let empresa = Uuid::new_v4();
    let usuario = Uuid::new_v4();
    let externo = Uuid::new_v4();
    insertar_empresa(
        &app_pool,
        empresa,
        &nit_aleatorio(empresa),
        usuario,
        "admin",
    )
    .await;
    sembrar_resolucion_y_token(&admin, empresa).await;
    let facturador = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO usuarios_empresa (empresa_id, usuario_id, rol) VALUES ($1, $2, 'facturador')",
    )
    .bind(empresa)
    .bind(facturador)
    .execute(&admin)
    .await
    .expect("facturador");
    let fabrica = FabricaProveedorFalsa::nueva();
    let mut estado = super::estado_con_postgres(verificador, app_pool, Arc::clone(&fabrica));
    estado.espera_liberacion = espera;
    let (base, servidor) = servir(
        estado,
        vec![header::HeaderValue::from_static(ORIGEN_PERMITIDO)],
    )
    .await;
    let token = firmar_token(&clave, usuario, Some("emi@coral.test"), ahora_unix() + 600);
    let token_facturador = firmar_token(&clave, facturador, None, ahora_unix() + 600);
    let token_ext = firmar_token(&clave, externo, None, ahora_unix() + 600);
    Some(EscenarioEmision {
        base,
        _servidor: servidor,
        cliente: reqwest::Client::new(),
        token,
        token_ext,
        token_facturador,
        empresa,
        usuario,
        externo,
        fabrica,
        admin,
    })
}

fn nit_aleatorio(empresa: Uuid) -> String {
    format!("{:09}", empresa.as_u128() % 1_000_000_000)
}

pub async fn crear_borrador(e: &EscenarioEmision) -> Value {
    let resp = e
        .cliente
        .post(format!("{}/companies/{}/invoices", e.base, e.empresa))
        .bearer_auth(&e.token)
        .json(&borrador_ejemplo("1", "10000", "19"))
        .send()
        .await
        .expect("crear");
    assert!(resp.status().is_success());
    resp.json().await.expect("json")
}

pub async fn emitir(e: &EscenarioEmision, id: &str, clave: &str) -> reqwest::Response {
    e.cliente
        .post(format!(
            "{}/companies/{}/invoices/{}/issue",
            e.base, e.empresa, id
        ))
        .bearer_auth(&e.token)
        .header("Idempotency-Key", clave)
        .json(&serde_json::json!({}))
        .send()
        .await
        .expect("issue")
}

pub fn emitir_rechazado() -> Vec<ResultadoEmision> {
    vec![super::resultado_rechazado("envio-1")]
}

pub fn emitir_desconocido() -> Vec<ResultadoEmision> {
    vec![super::resultado_desconocido()]
}
