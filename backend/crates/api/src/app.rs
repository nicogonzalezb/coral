use std::sync::Arc;
use std::time::Instant;

use axum::body::Body;
use axum::extract::State;
use axum::http::{header, HeaderName, HeaderValue, Method, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use coral_domain::{EstadoEmision, MembresiaEmpresa};
use coral_infra::configuracion_emision::RepositorioConfiguracionEmision;
use coral_infra::facturacion::FabricaProveedor;
use coral_infra::facturas::RepositorioFacturas;
use coral_infra::membresias::RepositorioMembresias;
use serde::Serialize;
use serde_json::json;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tracing::Instrument;
use uuid::Uuid;

use crate::auth::{ExtractorUsuario, VerificadorJwt};

const HEADER_REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");
const MAX_REQUEST_ID_LEN: usize = 128;

#[derive(Clone)]
pub struct AppState {
    pub verificador_jwt: VerificadorJwt,
    pub membresias: Arc<dyn RepositorioMembresias>,
    pub facturas: Arc<dyn RepositorioFacturas>,
    pub fabrica_proveedor: Arc<dyn FabricaProveedor>,
    pub configuracion_emision: Arc<dyn RepositorioConfiguracionEmision>,
}

#[derive(Serialize)]
struct RespuestaSalud {
    status: &'static str,
    version: &'static str,
}

#[derive(Serialize)]
struct RespuestaMe {
    user_id: Uuid,
    email: Option<String>,
    companies: Vec<EmpresaRespuesta>,
}

#[derive(Serialize)]
struct EmpresaRespuesta {
    id: Uuid,
    nit: String,
    dv: String,
    legal_name: String,
    environment: &'static str,
    role: String,
    can_issue: bool,
    issue_block_reason: Option<&'static str>,
    can_view_provider_history: bool,
}

impl From<MembresiaEmpresa> for EmpresaRespuesta {
    fn from(membresia: MembresiaEmpresa) -> Self {
        let estado_emision = EstadoEmision::no_disponible();
        Self {
            id: membresia.empresa.id,
            nit: membresia.empresa.nit,
            dv: membresia.empresa.dv,
            legal_name: membresia.empresa.razon_social,
            environment: membresia.empresa.ambiente.como_api(),
            role: membresia.rol.as_str().to_owned(),
            can_issue: estado_emision.puede_emitir,
            issue_block_reason: estado_emision.motivo_bloqueo,
            can_view_provider_history: estado_emision.puede_ver_historial_proveedor,
        }
    }
}

pub fn construir_router(estado: AppState, cors_origins: Vec<HeaderValue>) -> Router {
    let router = Router::new()
        .route("/health", get(health))
        .route("/me", get(me))
        .merge(crate::facturas::rutas_facturas())
        .with_state(estado);

    let router = if cors_origins.is_empty() {
        router
    } else {
        let idempotency = HeaderName::from_static("idempotency-key");
        let cors = CorsLayer::new()
            .allow_origin(AllowOrigin::list(cors_origins))
            .allow_methods([Method::GET, Method::POST, Method::PATCH, Method::OPTIONS])
            .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE, idempotency]);
        router.layer(cors)
    };

    router.layer(middleware::from_fn(registrar_solicitud))
}

async fn health() -> (StatusCode, Json<RespuestaSalud>) {
    (
        StatusCode::OK,
        Json(RespuestaSalud {
            status: "ok",
            version: env!("CARGO_PKG_VERSION"),
        }),
    )
}

async fn me(
    State(estado): State<AppState>,
    ExtractorUsuario(usuario): ExtractorUsuario,
) -> Response {
    match estado
        .membresias
        .listar_por_usuario(usuario.usuario_id)
        .await
    {
        Ok(membresias) => {
            let companies = membresias.into_iter().map(EmpresaRespuesta::from).collect();
            (
                StatusCode::OK,
                Json(RespuestaMe {
                    user_id: usuario.usuario_id,
                    email: usuario.email,
                    companies,
                }),
            )
                .into_response()
        }
        Err(err) => {
            tracing::error!(
                usuario_id = %usuario.usuario_id,
                error = %err,
                "error al consultar membresias para /me"
            );
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "detail": "Error interno del servidor." })),
            )
                .into_response()
        }
    }
}

struct ContextoSolicitudHttp {
    metodo: Method,
    ruta: String,
    request_id_header: HeaderValue,
    request_id_log: String,
    inicio: Instant,
}

fn preparar_contexto_solicitud(request: &Request<Body>) -> ContextoSolicitudHttp {
    let request_id_header = resolver_request_id(request.headers().get(&HEADER_REQUEST_ID));
    let request_id_log = request_id_header
        .to_str()
        .unwrap_or("request-id-invalido")
        .to_owned();
    ContextoSolicitudHttp {
        metodo: request.method().clone(),
        ruta: request.uri().path().to_owned(),
        request_id_header,
        request_id_log,
        inicio: Instant::now(),
    }
}

fn registrar_latencia_solicitud(ctx: &ContextoSolicitudHttp, status: StatusCode, latency_ms: u64) {
    if status.is_server_error() {
        tracing::error!(
            method = %ctx.metodo,
            path = %ctx.ruta,
            status = status.as_u16(),
            latency_ms,
            request_id = %ctx.request_id_log,
            "solicitud HTTP completada con error de servidor"
        );
    } else if status.is_client_error() {
        tracing::warn!(
            method = %ctx.metodo,
            path = %ctx.ruta,
            status = status.as_u16(),
            latency_ms,
            request_id = %ctx.request_id_log,
            "solicitud HTTP completada con error de cliente"
        );
    } else {
        tracing::info!(
            method = %ctx.metodo,
            path = %ctx.ruta,
            status = status.as_u16(),
            latency_ms,
            request_id = %ctx.request_id_log,
            "solicitud HTTP completada"
        );
    }
}

async fn registrar_solicitud(request: Request<Body>, next: Next) -> Response {
    let ctx = preparar_contexto_solicitud(&request);
    let span = tracing::info_span!(
        "http_request",
        request_id = %ctx.request_id_log,
        method = %ctx.metodo,
        path = %ctx.ruta
    );
    let mut respuesta = next.run(request).instrument(span).await;
    let status = respuesta.status();
    let latency_ms = ctx.inicio.elapsed().as_millis() as u64;
    respuesta
        .headers_mut()
        .insert(HEADER_REQUEST_ID, ctx.request_id_header.clone());
    registrar_latencia_solicitud(&ctx, status, latency_ms);
    respuesta
}

fn resolver_request_id(valor: Option<&HeaderValue>) -> HeaderValue {
    if let Some(cabecera) = valor {
        if let Ok(texto) = cabecera.to_str() {
            let limpio = texto.trim();
            if !limpio.is_empty() && limpio.len() <= MAX_REQUEST_ID_LEN {
                if let Ok(header_valido) = HeaderValue::from_str(limpio) {
                    return header_valido;
                }
            }
        }
    }

    let generado = Uuid::new_v4().to_string();
    HeaderValue::from_str(&generado).expect("uuid ascii valido")
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::time::{SystemTime, UNIX_EPOCH};

    use async_trait::async_trait;
    use axum::body::to_bytes;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine;
    use coral_domain::facturas::{Borrador, Totales};
    use coral_domain::{Ambiente, Empresa, MembresiaEmpresa, RolEmpresa};
    use coral_infra::configuracion_emision::{
        ConfiguracionEmision, RepositorioConfiguracionEmision,
    };
    use coral_infra::error::{InfraError, SecretoError};
    use coral_infra::facturacion::{ErrorProveedor, FabricaProveedor, ProveedorFacturacion};
    use coral_infra::facturas::{
        ActualizacionEmision, FacturaRegistro, RepositorioFacturas, ResultadoActualizacion,
        ResultadoEdicion, ResultadoReserva,
    };
    use jsonwebtoken::jwk::JwkSet;
    use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
    use ring::rand::SystemRandom;
    use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};
    use serde::Serialize;
    use serde_json::Value;
    use tower::ServiceExt;

    use super::*;
    use crate::auth::{AuthError, ProveedorJwks};

    const ISSUER_PRUEBA: &str = "https://auth.coral.test/auth/v1";
    const AUDIENCE_PRUEBA: &str = "authenticated";
    const KID_PRUEBA: &str = "test-ec-1";

    struct ProveedorJwksFijo {
        jwks: JwkSet,
    }

    #[async_trait]
    impl ProveedorJwks for ProveedorJwksFijo {
        async fn descargar_jwks(&self) -> Result<JwkSet, AuthError> {
            Ok(self.jwks.clone())
        }
    }

    struct RepositorioFacturasFalso;

    #[async_trait]
    impl RepositorioFacturas for RepositorioFacturasFalso {
        async fn crear_borrador(
            &self,
            _: Uuid,
            _: Uuid,
            _: &Borrador,
            _: &Totales,
        ) -> Result<FacturaRegistro, InfraError> {
            Err(InfraError::PayloadInvalido)
        }

        async fn listar(
            &self,
            _: Uuid,
            _: Uuid,
            _: i64,
            _: i64,
        ) -> Result<Vec<FacturaRegistro>, InfraError> {
            Ok(Vec::new())
        }

        async fn obtener(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
        ) -> Result<Option<FacturaRegistro>, InfraError> {
            Ok(None)
        }

        async fn reemplazar_borrador(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: &Borrador,
            _: &Totales,
        ) -> Result<ResultadoEdicion, InfraError> {
            Err(InfraError::PayloadInvalido)
        }

        async fn reservar_emision(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: &str,
            _: chrono::DateTime<chrono::Utc>,
        ) -> Result<ResultadoReserva, InfraError> {
            Err(InfraError::PayloadInvalido)
        }

        async fn registrar_resultado_emision(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: &ActualizacionEmision,
        ) -> Result<ResultadoActualizacion, InfraError> {
            Err(InfraError::PayloadInvalido)
        }

        async fn registrar_evento(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: &str,
            _: &str,
        ) -> Result<(), InfraError> {
            Err(InfraError::PayloadInvalido)
        }
    }

    struct FabricaProveedorFalsa;

    #[async_trait]
    impl FabricaProveedor for FabricaProveedorFalsa {
        async fn para_empresa(
            &self,
            _: Uuid,
            _: Uuid,
        ) -> Result<Arc<dyn ProveedorFacturacion>, ErrorProveedor> {
            Err(ErrorProveedor::NoDisponible)
        }
    }

    struct ConfiguracionEmisionFalsa;

    #[async_trait]
    impl RepositorioConfiguracionEmision for ConfiguracionEmisionFalsa {
        async fn cargar(
            &self,
            _: Uuid,
            _: Uuid,
        ) -> Result<Option<ConfiguracionEmision>, InfraError> {
            Ok(None)
        }
    }

    fn estado_prueba(
        verificador: VerificadorJwt,
        membresias: Arc<dyn RepositorioMembresias>,
        configuracion_emision: Arc<dyn RepositorioConfiguracionEmision>,
    ) -> AppState {
        AppState {
            verificador_jwt: verificador,
            membresias,
            facturas: Arc::new(RepositorioFacturasFalso),
            fabrica_proveedor: Arc::new(FabricaProveedorFalsa),
            configuracion_emision,
        }
    }

    struct RepositorioMembresiasFalso {
        datos: HashMap<Uuid, Vec<MembresiaEmpresa>>,
        fallar: bool,
    }

    impl RepositorioMembresiasFalso {
        fn con_datos(datos: HashMap<Uuid, Vec<MembresiaEmpresa>>) -> Arc<Self> {
            Arc::new(Self {
                datos,
                fallar: false,
            })
        }

        fn con_error() -> Arc<Self> {
            Arc::new(Self {
                datos: HashMap::new(),
                fallar: true,
            })
        }
    }

    #[async_trait]
    impl RepositorioMembresias for RepositorioMembresiasFalso {
        async fn listar_por_usuario(
            &self,
            usuario_id: Uuid,
        ) -> Result<Vec<MembresiaEmpresa>, InfraError> {
            if self.fallar {
                return Err(InfraError::Secreto(SecretoError::ClaveFaltante));
            }
            Ok(self.datos.get(&usuario_id).cloned().unwrap_or_default())
        }

        async fn rol_en_empresa(
            &self,
            usuario_id: Uuid,
            empresa_id: Uuid,
        ) -> Result<Option<coral_domain::RolEmpresa>, InfraError> {
            if self.fallar {
                return Err(InfraError::Secreto(SecretoError::ClaveFaltante));
            }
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

    fn firmar_token(
        clave: &EncodingKey,
        usuario_id: Uuid,
        email: Option<&str>,
        exp: u64,
    ) -> String {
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

    async fn leer_json(respuesta: Response) -> Value {
        let bytes = to_bytes(respuesta.into_body(), usize::MAX)
            .await
            .expect("leer cuerpo");
        serde_json::from_slice(&bytes).expect("json valido")
    }

    fn empresa_prueba(id: Uuid, razon_social: &str, ambiente: Ambiente) -> MembresiaEmpresa {
        MembresiaEmpresa {
            empresa: Empresa {
                id,
                nit: "900123456".to_owned(),
                dv: "7".to_owned(),
                razon_social: razon_social.to_owned(),
                ambiente,
            },
            rol: RolEmpresa::Admin,
        }
    }

    #[tokio::test]
    async fn health_responde_ok_con_version_y_request_id() {
        let (verificador, _) = crear_verificador_y_clave();
        let app = construir_router(
            estado_prueba(
                verificador,
                RepositorioMembresiasFalso::con_datos(HashMap::new()),
                Arc::new(ConfiguracionEmisionFalsa),
            ),
            Vec::new(),
        );

        let respuesta = app
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(respuesta.status(), StatusCode::OK);
        let request_id = respuesta
            .headers()
            .get(&HEADER_REQUEST_ID)
            .and_then(|v| v.to_str().ok())
            .expect("x-request-id presente");
        assert!(Uuid::parse_str(request_id).is_ok());

        let cuerpo = leer_json(respuesta).await;
        assert_eq!(cuerpo["status"], "ok");
        assert_eq!(cuerpo["version"], env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn resolver_request_id_rechaza_cabecera_demasiado_larga() {
        let largo = "a".repeat(MAX_REQUEST_ID_LEN + 1);
        let valor = HeaderValue::from_str(&largo).unwrap();
        let resuelto = resolver_request_id(Some(&valor));
        let texto = resuelto.to_str().unwrap();
        assert!(Uuid::parse_str(texto).is_ok());

        let exacto = "b".repeat(MAX_REQUEST_ID_LEN);
        let valor_exacto = HeaderValue::from_str(&exacto).unwrap();
        assert_eq!(resolver_request_id(Some(&valor_exacto)), valor_exacto);
    }

    #[tokio::test]
    async fn me_rechaza_sin_autorizacion_o_con_token_invalido_y_expirado() {
        let (verificador, clave) = crear_verificador_y_clave();
        let app = construir_router(
            estado_prueba(
                verificador,
                RepositorioMembresiasFalso::con_datos(HashMap::new()),
                Arc::new(ConfiguracionEmisionFalsa),
            ),
            Vec::new(),
        );

        let sin_header = app
            .clone()
            .oneshot(Request::builder().uri("/me").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(sin_header.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            sin_header.headers().get(header::WWW_AUTHENTICATE).unwrap(),
            "Bearer"
        );
        assert_eq!(
            leer_json(sin_header).await,
            json!({ "detail": "Token inválido o expirado." })
        );

        let malformado = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/me")
                    .header(header::AUTHORIZATION, "Bearer no-es-jwt")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(malformado.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            malformado.headers().get(header::WWW_AUTHENTICATE).unwrap(),
            "Bearer"
        );

        let token_expirado = firmar_token(&clave, Uuid::new_v4(), None, ahora_unix() - 120);
        let expirado = app
            .oneshot(
                Request::builder()
                    .uri("/me")
                    .header(header::AUTHORIZATION, format!("Bearer {token_expirado}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(expirado.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            expirado.headers().get(header::WWW_AUTHENTICATE).unwrap(),
            "Bearer"
        );
    }

    #[tokio::test]
    async fn me_retorna_empresas_con_campos_exactos_y_aislamiento_por_usuario() {
        let (verificador, clave) = crear_verificador_y_clave();
        let usuario_a = Uuid::new_v4();
        let usuario_b = Uuid::new_v4();
        let usuario_sin_empresas = Uuid::new_v4();
        let empresa_a_id = Uuid::new_v4();
        let empresa_b_id = Uuid::new_v4();

        let datos = HashMap::from([
            (
                usuario_a,
                vec![empresa_prueba(
                    empresa_a_id,
                    "Empresa Sandbox SAS",
                    Ambiente::Habilitacion,
                )],
            ),
            (
                usuario_b,
                vec![empresa_prueba(
                    empresa_b_id,
                    "Empresa Produccion SAS",
                    Ambiente::Produccion,
                )],
            ),
        ]);

        let app = construir_router(
            estado_prueba(
                verificador,
                RepositorioMembresiasFalso::con_datos(datos),
                Arc::new(ConfiguracionEmisionFalsa),
            ),
            Vec::new(),
        );

        let token_a = firmar_token(&clave, usuario_a, Some("a@coral.test"), ahora_unix() + 300);
        let resp_a = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/me")
                    .header(header::AUTHORIZATION, format!("Bearer {token_a}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp_a.status(), StatusCode::OK);
        assert_eq!(
            leer_json(resp_a).await,
            json!({
                "user_id": usuario_a,
                "email": "a@coral.test",
                "companies": [{
                    "id": empresa_a_id,
                    "nit": "900123456",
                    "dv": "7",
                    "legal_name": "Empresa Sandbox SAS",
                    "environment": "sandbox",
                    "role": "admin",
                    "can_issue": false,
                    "issue_block_reason": "emision_no_disponible",
                    "can_view_provider_history": false
                }]
            })
        );

        let token_b = firmar_token(&clave, usuario_b, None, ahora_unix() + 300);
        let resp_b = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/me")
                    .header(header::AUTHORIZATION, format!("Bearer {token_b}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp_b.status(), StatusCode::OK);
        let json_b = leer_json(resp_b).await;
        assert_eq!(json_b["companies"].as_array().unwrap().len(), 1);
        assert_eq!(json_b["companies"][0]["id"], empresa_b_id.to_string());
        assert_eq!(json_b["companies"][0]["environment"], "production");

        let token_vacio = firmar_token(
            &clave,
            usuario_sin_empresas,
            Some("vacio@coral.test"),
            ahora_unix() + 300,
        );
        let resp_vacio = app
            .oneshot(
                Request::builder()
                    .uri("/me")
                    .header(header::AUTHORIZATION, format!("Bearer {token_vacio}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp_vacio.status(), StatusCode::OK);
        assert_eq!(
            leer_json(resp_vacio).await,
            json!({
                "user_id": usuario_sin_empresas,
                "email": "vacio@coral.test",
                "companies": []
            })
        );
    }

    #[tokio::test]
    async fn me_oculta_detalle_interno_cuando_repositorio_falla() {
        let (verificador, clave) = crear_verificador_y_clave();
        let app = construir_router(
            estado_prueba(
                verificador,
                RepositorioMembresiasFalso::con_error(),
                Arc::new(ConfiguracionEmisionFalsa),
            ),
            Vec::new(),
        );

        let token = firmar_token(&clave, Uuid::new_v4(), None, ahora_unix() + 300);
        let respuesta = app
            .oneshot(
                Request::builder()
                    .uri("/me")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(respuesta.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let cuerpo = leer_json(respuesta).await;
        assert_eq!(cuerpo, json!({ "detail": "Error interno del servidor." }));
        let texto = cuerpo.to_string();
        assert!(!texto.contains("clave"));
        assert!(!texto.contains("secreto"));
    }
}
