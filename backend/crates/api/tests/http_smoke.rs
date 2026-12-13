mod support;

use std::collections::HashMap;

use axum::http::{header, HeaderValue, StatusCode};
use coral_domain::{Ambiente, Empresa, MembresiaEmpresa, RolEmpresa};
use serde_json::{json, Value};
use support::{
    ahora_unix, crear_verificador_y_clave, estado_falso_membresias, firmar_token, servir,
    ORIGEN_PERMITIDO,
};
use uuid::Uuid;

#[tokio::test]
async fn smoke_http_real_verifica_health_me_jwt_y_cors() {
    let (verificador, clave) = crear_verificador_y_clave();
    let usuario_id = Uuid::new_v4();
    let empresa_id = Uuid::new_v4();

    let membresia = MembresiaEmpresa {
        empresa: Empresa {
            id: empresa_id,
            nit: "900987654".to_owned(),
            dv: "3".to_owned(),
            razon_social: "Coral Smoke SAS".to_owned(),
            ambiente: Ambiente::Habilitacion,
        },
        rol: RolEmpresa::Admin,
    };

    let datos = HashMap::from([(usuario_id, vec![membresia])]);
    let (base_url, servidor) = servir(
        estado_falso_membresias(verificador, datos),
        vec![HeaderValue::from_static(ORIGEN_PERMITIDO)],
    )
    .await;

    let cliente = reqwest::Client::new();

    let resp_health = cliente
        .get(format!("{base_url}/health"))
        .send()
        .await
        .expect("GET /health");
    assert_eq!(resp_health.status(), StatusCode::OK);
    let request_id = resp_health
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .expect("cabecera x-request-id presente");
    assert!(Uuid::parse_str(request_id).is_ok());

    let cuerpo_health: Value = resp_health.json().await.expect("json /health");
    assert_eq!(
        cuerpo_health,
        json!({
            "status": "ok",
            "version": env!("CARGO_PKG_VERSION")
        })
    );

    let resp_sin_auth = cliente
        .get(format!("{base_url}/me"))
        .send()
        .await
        .expect("GET /me sin token");
    assert_eq!(resp_sin_auth.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        resp_sin_auth
            .headers()
            .get(header::WWW_AUTHENTICATE)
            .and_then(|v| v.to_str().ok()),
        Some("Bearer")
    );

    let token = firmar_token(
        &clave,
        usuario_id,
        Some("smoke@coral.test"),
        ahora_unix() + 300,
    );
    let resp_me = cliente
        .get(format!("{base_url}/me"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("GET /me con JWT");
    assert_eq!(resp_me.status(), StatusCode::OK);
    let cuerpo_me: Value = resp_me.json().await.expect("json /me");
    assert_eq!(
        cuerpo_me,
        json!({
            "user_id": usuario_id,
            "email": "smoke@coral.test",
            "companies": [{
                "id": empresa_id,
                "nit": "900987654",
                "dv": "3",
                "legal_name": "Coral Smoke SAS",
                "environment": "sandbox",
                "role": "admin",
                "can_issue": false,
                "issue_block_reason": "falta_token_proveedor",
                "can_view_provider_history": false
            }]
        })
    );

    let resp_cors = cliente
        .request(reqwest::Method::OPTIONS, format!("{base_url}/me"))
        .header(header::ORIGIN, ORIGEN_PERMITIDO)
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "GET")
        .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "authorization")
        .send()
        .await
        .expect("OPTIONS /me preflight");
    assert!(resp_cors.status().is_success());
    assert_eq!(
        resp_cors
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .and_then(|v| v.to_str().ok()),
        Some(ORIGEN_PERMITIDO)
    );

    servidor.abort();
}
