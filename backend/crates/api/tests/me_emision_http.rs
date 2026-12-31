mod support;

use axum::http::{header, StatusCode};
use coral_infra::db::crear_pool;
use serde_json::Value;
use support::{
    ahora_unix, crear_verificador_y_clave, estado_con_postgres, firmar_token, insertar_empresa,
    preparar_pool_app, sembrar_resolucion_y_token, servir, url_base_de_pruebas,
    FabricaProveedorFalsa, ORIGEN_PERMITIDO,
};
use uuid::Uuid;

struct Escenario {
    base: String,
    _servidor: tokio::task::JoinHandle<()>,
    cliente: reqwest::Client,
    token: String,
    empresa_lista: Uuid,
    empresa_pendiente: Uuid,
    usuario: Uuid,
    admin: sqlx::PgPool,
}

async fn preparar() -> Option<Escenario> {
    let database_url = url_base_de_pruebas()?;
    let admin = crear_pool(&database_url).await.expect("admin pool");
    let app_pool = preparar_pool_app(&admin, &database_url).await;
    let (verificador, clave) = crear_verificador_y_clave();
    let empresa_lista = Uuid::new_v4();
    let empresa_pendiente = Uuid::new_v4();
    let usuario = Uuid::new_v4();
    insertar_empresa(
        &app_pool,
        empresa_lista,
        &format!("{:09}", empresa_lista.as_u128() % 1_000_000_000),
        usuario,
        "admin",
    )
    .await;
    insertar_empresa(
        &app_pool,
        empresa_pendiente,
        &format!("{:09}", empresa_pendiente.as_u128() % 1_000_000_000),
        usuario,
        "facturador",
    )
    .await;
    let fabrica = FabricaProveedorFalsa::nueva();
    let estado = estado_con_postgres(verificador, app_pool, fabrica);
    let (base, servidor) = servir(
        estado,
        vec![header::HeaderValue::from_static(ORIGEN_PERMITIDO)],
    )
    .await;
    let token = firmar_token(&clave, usuario, Some("me@coral.test"), ahora_unix() + 600);
    Some(Escenario {
        base,
        _servidor: servidor,
        cliente: reqwest::Client::new(),
        token,
        empresa_lista,
        empresa_pendiente,
        usuario,
        admin,
    })
}

fn empresa_en_me(cuerpo: &Value, empresa_id: Uuid) -> &Value {
    cuerpo["companies"]
        .as_array()
        .expect("companies")
        .iter()
        .find(|e| e["id"] == empresa_id.to_string())
        .unwrap_or_else(|| panic!("empresa {empresa_id} ausente en /me"))
}

#[tokio::test]
async fn me_can_issue_solo_en_empresa_con_token_y_resolucion() {
    let Some(e) = preparar().await else {
        return;
    };
    let resp_ini = e
        .cliente
        .get(format!("{}/me", e.base))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("me inicial");
    assert_eq!(resp_ini.status(), StatusCode::OK);
    let me_ini: Value = resp_ini.json().await.expect("json");
    assert_eq!(me_ini["user_id"], e.usuario.to_string());
    let lista_ini = empresa_en_me(&me_ini, e.empresa_lista);
    let pend_ini = empresa_en_me(&me_ini, e.empresa_pendiente);
    assert_eq!(lista_ini["can_issue"], false);
    assert_eq!(lista_ini["issue_block_reason"], "falta_token_proveedor");
    assert_eq!(pend_ini["can_issue"], false);
    assert_eq!(pend_ini["issue_block_reason"], "falta_token_proveedor");

    sembrar_resolucion_y_token(&e.admin, e.empresa_lista).await;

    let resp_fin = e
        .cliente
        .get(format!("{}/me", e.base))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("me final");
    assert_eq!(resp_fin.status(), StatusCode::OK);
    let me_fin: Value = resp_fin.json().await.expect("json");
    let lista_fin = empresa_en_me(&me_fin, e.empresa_lista);
    let pend_fin = empresa_en_me(&me_fin, e.empresa_pendiente);
    assert_eq!(lista_fin["can_issue"], true);
    assert!(lista_fin["issue_block_reason"].is_null());
    assert_eq!(lista_fin["can_view_provider_history"], true);
    assert_eq!(pend_fin["can_issue"], false);
    assert_eq!(pend_fin["issue_block_reason"], "falta_token_proveedor");
    assert_eq!(pend_fin["can_view_provider_history"], false);
}

#[tokio::test]
async fn me_can_issue_sin_cuenta_maticerts() {
    let Some(e) = preparar().await else {
        return;
    };
    sembrar_resolucion_y_token(&e.admin, e.empresa_lista).await;
    let cuenta: Option<i64> =
        sqlx::query_scalar("SELECT maticerts_cuenta_id FROM empresas WHERE id = $1")
            .bind(e.empresa_lista)
            .fetch_one(&e.admin)
            .await
            .expect("cuenta maticerts");
    assert_eq!(cuenta, None);

    let respuesta = e
        .cliente
        .get(format!("{}/me", e.base))
        .bearer_auth(&e.token)
        .send()
        .await
        .expect("me");
    assert_eq!(respuesta.status(), StatusCode::OK);
    let cuerpo: Value = respuesta.json().await.expect("json");
    let empresa = empresa_en_me(&cuerpo, e.empresa_lista);
    assert_eq!(empresa["can_issue"], true);
    assert!(empresa["issue_block_reason"].is_null());
}
