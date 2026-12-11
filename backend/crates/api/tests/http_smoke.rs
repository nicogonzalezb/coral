use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use axum::http::{header, HeaderValue, StatusCode};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use coral_api::app::{construir_router, AppState};
use coral_api::auth::{AuthError, ProveedorJwks, VerificadorJwt};
use coral_domain::{Ambiente, Empresa, MembresiaEmpresa, RolEmpresa};
use coral_infra::error::InfraError;
use coral_infra::membresias::RepositorioMembresias;
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};
use serde::Serialize;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use uuid::Uuid;

const ISSUER_PRUEBA: &str = "https://auth.coral.test/auth/v1";
const AUDIENCE_PRUEBA: &str = "authenticated";
const KID_PRUEBA: &str = "smoke-ec-1";
const ORIGEN_PERMITIDO: &str = "https://app.coral.test";

struct ProveedorJwksFijo {
    jwks: JwkSet,
}

#[async_trait]
impl ProveedorJwks for ProveedorJwksFijo {
    async fn descargar_jwks(&self) -> Result<JwkSet, AuthError> {
        Ok(self.jwks.clone())
    }
}

struct RepositorioMembresiasFalso {
    datos: HashMap<Uuid, Vec<MembresiaEmpresa>>,
}

#[async_trait]
impl RepositorioMembresias for RepositorioMembresiasFalso {
    async fn listar_por_usuario(
        &self,
        usuario_id: Uuid,
    ) -> Result<Vec<MembresiaEmpresa>, InfraError> {
        Ok(self.datos.get(&usuario_id).cloned().unwrap_or_default())
    }

    async fn rol_en_empresa(
        &self,
        usuario_id: Uuid,
        empresa_id: Uuid,
    ) -> Result<Option<coral_domain::RolEmpresa>, InfraError> {
        let rol = self.datos.get(&usuario_id).and_then(|membresias| {
            membresias
                .iter()
                .find(|m| m.empresa.id == empresa_id)
                .map(|m| m.rol)
        });
        Ok(rol)
    }
}

#[derive(Serialize)]
struct ClaimsPrueba<'a> {
    sub: &'a str,
    email: Option<&'a str>,
    iss: &'a str,
    aud: &'a str,
    exp: u64,
}

fn ahora_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("reloj valido")
        .as_secs()
}

fn crear_verificador_y_clave() -> (VerificadorJwt, EncodingKey) {
    let rng = SystemRandom::new();
    let pkcs8 =
        EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).expect("pkcs8");
    let par = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &rng)
        .expect("par");
    let pub_bytes = par.public_key().as_ref();
    let x = URL_SAFE_NO_PAD.encode(&pub_bytes[1..33]);
    let y = URL_SAFE_NO_PAD.encode(&pub_bytes[33..65]);

    let jwks: JwkSet = serde_json::from_value(json!({
        "keys": [{
            "kty": "EC",
            "crv": "P-256",
            "x": x,
            "y": y,
            "alg": "ES256",
            "use": "sig",
            "kid": KID_PRUEBA
        }]
    }))
    .expect("jwks");

    let verificador = VerificadorJwt::nuevo(
        Arc::new(ProveedorJwksFijo { jwks }),
        ISSUER_PRUEBA.to_owned(),
        AUDIENCE_PRUEBA.to_owned(),
    );
    (verificador, EncodingKey::from_ec_der(pkcs8.as_ref()))
}

fn firmar_token(clave: &EncodingKey, usuario_id: Uuid, email: Option<&str>, exp: u64) -> String {
    let mut header = Header::new(Algorithm::ES256);
    header.kid = Some(KID_PRUEBA.to_owned());
    let sub = usuario_id.to_string();
    let claims = ClaimsPrueba {
        sub: &sub,
        email,
        iss: ISSUER_PRUEBA,
        aud: AUDIENCE_PRUEBA,
        exp,
    };
    encode(&header, &claims, clave).expect("firmar")
}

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
    let app = construir_router(
        AppState {
            verificador_jwt: verificador,
            membresias: Arc::new(RepositorioMembresiasFalso { datos }),
        },
        vec![HeaderValue::from_static(ORIGEN_PERMITIDO)],
    );

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("enlazar socket efimero");
    let direccion = listener.local_addr().expect("direccion local");
    let servidor = tokio::spawn(async move {
        axum::serve(listener, app).await.expect("servir router");
    });

    let cliente = reqwest::Client::new();
    let base_url = format!("http://{direccion}");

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
                "issue_block_reason": "emision_no_disponible",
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
