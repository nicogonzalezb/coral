use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use coral_domain::UsuarioAutenticado;
use coral_infra::jwks::ClienteJwks;
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{decode, decode_header, Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use serde_json::json;
use thiserror::Error;
use tokio::sync::{Mutex, RwLock};
use uuid::Uuid;

use crate::app::AppState;

const TTL_CACHE_JWKS_SEGUNDOS: u64 = 300;
const ESPERA_MINIMA_REFRESCO_FORZADO_SEGUNDOS: u64 = 30;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AuthError {
    #[error("token de autorizacion faltante")]
    TokenFaltante,
    #[error("algoritmo de firma no permitido")]
    AlgoritmoNoPermitido,
    #[error("clave publica de firma no encontrada")]
    ClaveNoEncontrada,
    #[error("el conjunto de claves JWKS es invalido")]
    JwksInvalido,
    #[error("el token JWT es invalido o expiro")]
    TokenInvalido,
    #[error("el claim sub no es un UUID valido")]
    SubNoEsUuid,
}

#[async_trait]
pub trait ProveedorJwks: Send + Sync {
    async fn descargar_jwks(&self) -> Result<JwkSet, AuthError>;
}

#[async_trait]
impl ProveedorJwks for ClienteJwks {
    async fn descargar_jwks(&self) -> Result<JwkSet, AuthError> {
        self.descargar().await.map_err(|_| AuthError::JwksInvalido)
    }
}

#[derive(Default)]
struct EstadoCache {
    claves: HashMap<String, DecodingKey>,
    clave_unica: Option<DecodingKey>,
    actualizado_en: Option<Instant>,
}

#[derive(Default)]
struct EstadoRefresco {
    ultimo_refresco_forzado: Option<Instant>,
    ultimo_fallo: Option<Instant>,
}

impl EstadoCache {
    fn esta_vigente(&self, ttl: Duration) -> bool {
        self.actualizado_en
            .is_some_and(|instante| instante.elapsed() < ttl)
    }

    fn buscar(&self, kid: Option<&str>) -> Option<DecodingKey> {
        match kid {
            Some(id) => self.claves.get(id).cloned(),
            None => self.clave_unica.clone(),
        }
    }

    fn desde_jwks(jwks: &JwkSet) -> Self {
        let mut claves = HashMap::new();
        let mut claves_validas = Vec::new();

        for jwk in &jwks.keys {
            match DecodingKey::from_jwk(jwk) {
                Ok(clave) => {
                    if let Some(ref kid) = jwk.common.key_id {
                        claves.insert(kid.clone(), clave.clone());
                    }
                    claves_validas.push(clave);
                }
                Err(err) => {
                    tracing::warn!(
                        kid = ?jwk.common.key_id,
                        error = %err,
                        "clave JWK ignorada por no ser decodificable"
                    );
                }
            }
        }

        let clave_unica = if claves_validas.len() == 1 {
            claves_validas.into_iter().next()
        } else {
            None
        };

        Self {
            claves,
            clave_unica,
            actualizado_en: Some(Instant::now()),
        }
    }
}

pub struct CacheJwks {
    proveedor: Arc<dyn ProveedorJwks>,
    ttl: Duration,
    estado: RwLock<EstadoCache>,
    refresco: Mutex<EstadoRefresco>,
}

impl CacheJwks {
    pub fn nuevo(proveedor: Arc<dyn ProveedorJwks>) -> Self {
        Self::con_ttl(proveedor, Duration::from_secs(TTL_CACHE_JWKS_SEGUNDOS))
    }

    pub fn con_ttl(proveedor: Arc<dyn ProveedorJwks>, ttl: Duration) -> Self {
        Self {
            proveedor,
            ttl,
            estado: RwLock::new(EstadoCache::default()),
            refresco: Mutex::new(EstadoRefresco::default()),
        }
    }

    async fn buscar_en_cache(&self, kid: Option<&str>) -> (bool, Option<DecodingKey>) {
        let lectura = self.estado.read().await;
        (lectura.esta_vigente(self.ttl), lectura.buscar(kid))
    }

    pub async fn obtener_clave(&self, kid: Option<&str>) -> Result<DecodingKey, AuthError> {
        if let (true, Some(clave)) = self.buscar_en_cache(kid).await {
            return Ok(clave);
        }

        let mut refresco = self.refresco.lock().await;

        let (vigente, clave_en_cache) = self.buscar_en_cache(kid).await;
        if let (true, Some(clave)) = (vigente, clave_en_cache.clone()) {
            return Ok(clave);
        }

        if vigente && ocurrio_hace_poco(refresco.ultimo_refresco_forzado) {
            tracing::warn!(
                kid = ?kid,
                "clave desconocida durante la espera minima entre refrescos de JWKS"
            );
            return Err(AuthError::ClaveNoEncontrada);
        }

        if ocurrio_hace_poco(refresco.ultimo_fallo) {
            return clave_en_cache.ok_or(AuthError::JwksInvalido).inspect(|_| {
                tracing::warn!(kid = ?kid, "usando clave vencida de JWKS durante falla reciente");
            });
        }

        if vigente {
            tracing::info!(kid = ?kid, "clave no encontrada en cache vigente de JWKS, forzando refresco");
            refresco.ultimo_refresco_forzado = Some(Instant::now());
        } else {
            tracing::debug!(kid = ?kid, "cache de JWKS vacia o expirada, refrescando");
        }

        let nuevo_estado = match self.descargar_estado().await {
            Ok(nuevo_estado) => nuevo_estado,
            Err(err) => {
                refresco.ultimo_fallo = Some(Instant::now());
                return clave_en_cache.ok_or(err).inspect(|_| {
                    tracing::warn!(kid = ?kid, "usando clave vencida de JWKS tras falla de descarga");
                });
            }
        };
        refresco.ultimo_fallo = None;

        let clave = nuevo_estado.buscar(kid);
        *self.estado.write().await = nuevo_estado;

        clave.ok_or_else(|| {
            tracing::warn!(kid = ?kid, "clave solicitada no existe en el JWKS actualizado");
            AuthError::ClaveNoEncontrada
        })
    }

    async fn descargar_estado(&self) -> Result<EstadoCache, AuthError> {
        let jwks = self.proveedor.descargar_jwks().await?;
        let nuevo_estado = EstadoCache::desde_jwks(&jwks);

        if nuevo_estado.claves.is_empty() && nuevo_estado.clave_unica.is_none() {
            tracing::error!(
                "JWKS descargado sin claves utilizables; se conserva la cache anterior"
            );
            return Err(AuthError::JwksInvalido);
        }

        tracing::info!(
            claves_con_kid = nuevo_estado.claves.len(),
            tiene_clave_unica = nuevo_estado.clave_unica.is_some(),
            "cache de JWKS actualizado"
        );
        Ok(nuevo_estado)
    }
}

fn ocurrio_hace_poco(instante: Option<Instant>) -> bool {
    instante.is_some_and(|instante| {
        instante.elapsed() < Duration::from_secs(ESPERA_MINIMA_REFRESCO_FORZADO_SEGUNDOS)
    })
}

#[derive(Clone)]
pub struct VerificadorJwt {
    cache: Arc<CacheJwks>,
    issuer: String,
    audience: String,
}

#[derive(Deserialize)]
struct ClaimsJwt {
    sub: String,
    email: Option<String>,
}

impl VerificadorJwt {
    pub fn nuevo(proveedor: Arc<dyn ProveedorJwks>, issuer: String, audience: String) -> Self {
        Self {
            cache: Arc::new(CacheJwks::nuevo(proveedor)),
            issuer,
            audience,
        }
    }

    pub fn con_ttl(
        proveedor: Arc<dyn ProveedorJwks>,
        issuer: String,
        audience: String,
        ttl: Duration,
    ) -> Self {
        Self {
            cache: Arc::new(CacheJwks::con_ttl(proveedor, ttl)),
            issuer,
            audience,
        }
    }

    pub async fn verificar(&self, token: &str) -> Result<UsuarioAutenticado, AuthError> {
        let encabezado = decode_header(token).map_err(|_| AuthError::TokenInvalido)?;

        if !matches!(
            encabezado.alg,
            Algorithm::ES256 | Algorithm::RS256 | Algorithm::EdDSA
        ) {
            return Err(AuthError::AlgoritmoNoPermitido);
        }

        let clave = self.cache.obtener_clave(encabezado.kid.as_deref()).await?;

        let mut validacion = Validation::new(encabezado.alg);
        validacion.set_issuer(&[&self.issuer]);
        validacion.set_audience(&[&self.audience]);
        validacion.set_required_spec_claims(&["exp", "sub", "iss", "aud"]);
        validacion.validate_exp = true;
        validacion.leeway = 0;

        let datos = decode::<ClaimsJwt>(token, &clave, &validacion)
            .map_err(|_| AuthError::TokenInvalido)?;

        let usuario_id = Uuid::parse_str(&datos.claims.sub).map_err(|_| AuthError::SubNoEsUuid)?;

        Ok(UsuarioAutenticado {
            usuario_id,
            email: datos.claims.email,
        })
    }
}

pub enum RechazoAuth {
    NoAutorizado,
    ServicioNoDisponible,
}

impl IntoResponse for RechazoAuth {
    fn into_response(self) -> Response {
        match self {
            Self::NoAutorizado => respuesta_no_autorizado(),
            Self::ServicioNoDisponible => (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "detail": "Autenticación no disponible temporalmente." })),
            )
                .into_response(),
        }
    }
}

fn respuesta_no_autorizado() -> Response {
    let mut respuesta = (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "detail": "Token inválido o expirado." })),
    )
        .into_response();
    respuesta
        .headers_mut()
        .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
    respuesta
}

fn extraer_token_bearer(cabecera: &str) -> Option<&str> {
    let (esquema, token) = cabecera.split_once(' ')?;
    let token = token.trim();
    if esquema.eq_ignore_ascii_case("bearer") && !token.is_empty() {
        Some(token)
    } else {
        None
    }
}

pub struct ExtractorUsuario(pub UsuarioAutenticado);

impl FromRequestParts<AppState> for ExtractorUsuario {
    type Rejection = RechazoAuth;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let cabecera = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|valor| valor.to_str().ok());

        let token = match cabecera.and_then(extraer_token_bearer) {
            Some(token) => token,
            None => {
                tracing::warn!(
                    motivo = %AuthError::TokenFaltante,
                    "solicitud rechazada por falta de token bearer"
                );
                return Err(RechazoAuth::NoAutorizado);
            }
        };

        match state.verificador_jwt.verificar(token).await {
            Ok(usuario) => Ok(Self(usuario)),
            Err(AuthError::JwksInvalido) => {
                tracing::error!(
                    motivo = %AuthError::JwksInvalido,
                    "no se pudo obtener el JWKS para verificar el token"
                );
                Err(RechazoAuth::ServicioNoDisponible)
            }
            Err(err) => {
                tracing::warn!(motivo = %err, "verificacion JWT rechazada");
                Err(RechazoAuth::NoAutorizado)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine;
    use jsonwebtoken::{encode, EncodingKey, Header};
    use ring::rand::SystemRandom;
    use ring::signature::{
        EcdsaKeyPair, Ed25519KeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING,
        ECDSA_P384_SHA384_FIXED_SIGNING,
    };
    use rsa::pkcs1::EncodeRsaPrivateKey;
    use rsa::traits::PublicKeyParts;
    use rsa::RsaPrivateKey;
    use serde::Serialize;

    use super::*;

    const ISSUER_PRUEBA: &str = "https://auth.coral.test/auth/v1";
    const AUDIENCE_PRUEBA: &str = "authenticated";

    struct ProveedorJwksFalso {
        respuestas: std::sync::Mutex<Vec<JwkSet>>,
        llamadas: AtomicUsize,
    }

    impl ProveedorJwksFalso {
        fn con_unico(jwks: JwkSet) -> Arc<Self> {
            Arc::new(Self {
                respuestas: std::sync::Mutex::new(vec![jwks]),
                llamadas: AtomicUsize::new(0),
            })
        }

        fn con_secuencia(respuestas: Vec<JwkSet>) -> Arc<Self> {
            Arc::new(Self {
                respuestas: std::sync::Mutex::new(respuestas),
                llamadas: AtomicUsize::new(0),
            })
        }

        fn total_llamadas(&self) -> usize {
            self.llamadas.load(Ordering::SeqCst)
        }
    }

    #[async_trait]
    impl ProveedorJwks for ProveedorJwksFalso {
        async fn descargar_jwks(&self) -> Result<JwkSet, AuthError> {
            let indice = self.llamadas.fetch_add(1, Ordering::SeqCst);
            let guard = self.respuestas.lock().expect("lock respuestas");
            let jwks = guard
                .get(indice)
                .or_else(|| guard.last())
                .ok_or(AuthError::JwksInvalido)?;
            Ok(jwks.clone())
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

    fn generar_par_es256(kid: &str) -> (EncodingKey, serde_json::Value) {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
            .expect("generar pkcs8");
        let par = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &rng)
            .expect("cargar par es256");
        let pub_bytes = par.public_key().as_ref();
        assert_eq!(pub_bytes.len(), 65);
        assert_eq!(pub_bytes[0], 0x04);

        let x = URL_SAFE_NO_PAD.encode(&pub_bytes[1..33]);
        let y = URL_SAFE_NO_PAD.encode(&pub_bytes[33..65]);
        let encoding = EncodingKey::from_ec_der(pkcs8.as_ref());
        let jwk = json!({
            "kty": "EC",
            "crv": "P-256",
            "x": x,
            "y": y,
            "alg": "ES256",
            "use": "sig",
            "kid": kid
        });

        (encoding, jwk)
    }

    fn generar_par_rs256(kid: &str) -> (EncodingKey, serde_json::Value) {
        let mut rng = rand::thread_rng();
        let privada = RsaPrivateKey::new(&mut rng, 2048).expect("generar rsa");
        let publica = privada.to_public_key();
        let der = privada.to_pkcs1_der().expect("der rsa");
        let encoding = EncodingKey::from_rsa_der(der.as_bytes());
        let n = URL_SAFE_NO_PAD.encode(publica.n().to_bytes_be());
        let e = URL_SAFE_NO_PAD.encode(publica.e().to_bytes_be());
        let jwk = json!({
            "kty": "RSA",
            "n": n,
            "e": e,
            "alg": "RS256",
            "use": "sig",
            "kid": kid
        });

        (encoding, jwk)
    }

    fn generar_par_ed25519(kid: &str) -> (EncodingKey, serde_json::Value) {
        let rng = SystemRandom::new();
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).expect("generar pkcs8 ed25519");
        let par = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).expect("cargar par ed25519");
        let x = URL_SAFE_NO_PAD.encode(par.public_key().as_ref());
        let encoding = EncodingKey::from_ed_der(pkcs8.as_ref());
        let jwk = json!({
            "kty": "OKP",
            "crv": "Ed25519",
            "x": x,
            "alg": "EdDSA",
            "use": "sig",
            "kid": kid
        });

        (encoding, jwk)
    }

    fn construir_jwks(claves: Vec<serde_json::Value>) -> JwkSet {
        serde_json::from_value(json!({ "keys": claves })).expect("jwks valido")
    }

    fn firmar_token(
        alg: Algorithm,
        kid: Option<&str>,
        clave: &EncodingKey,
        claims: &ClaimsPrueba<'_>,
    ) -> String {
        let mut header = Header::new(alg);
        header.kid = kid.map(str::to_owned);
        encode(&header, claims, clave).expect("firmar token")
    }

    #[tokio::test]
    async fn verifica_token_es256_y_rs256_validos() {
        let (ec_key, ec_jwk) = generar_par_es256("ec-1");
        let (rsa_key, rsa_jwk) = generar_par_rs256("rsa-1");
        let proveedor = ProveedorJwksFalso::con_unico(construir_jwks(vec![ec_jwk, rsa_jwk]));
        let verificador = VerificadorJwt::nuevo(
            proveedor,
            ISSUER_PRUEBA.to_owned(),
            AUDIENCE_PRUEBA.to_owned(),
        );

        let usuario_ec = Uuid::new_v4();
        let sub_ec = usuario_ec.to_string();
        let token_ec = firmar_token(
            Algorithm::ES256,
            Some("ec-1"),
            &ec_key,
            &ClaimsPrueba {
                sub: &sub_ec,
                email: Some("ec@coral.test"),
                iss: ISSUER_PRUEBA,
                aud: AUDIENCE_PRUEBA,
                exp: ahora_unix() + 300,
            },
        );
        let autenticado_ec = verificador
            .verificar(&token_ec)
            .await
            .expect("es256 valido");
        assert_eq!(autenticado_ec.usuario_id, usuario_ec);
        assert_eq!(autenticado_ec.email.as_deref(), Some("ec@coral.test"));

        let usuario_rsa = Uuid::new_v4();
        let sub_rsa = usuario_rsa.to_string();
        let token_rsa = firmar_token(
            Algorithm::RS256,
            Some("rsa-1"),
            &rsa_key,
            &ClaimsPrueba {
                sub: &sub_rsa,
                email: None,
                iss: ISSUER_PRUEBA,
                aud: AUDIENCE_PRUEBA,
                exp: ahora_unix() + 300,
            },
        );
        let autenticado_rsa = verificador
            .verificar(&token_rsa)
            .await
            .expect("rs256 valido");
        assert_eq!(autenticado_rsa.usuario_id, usuario_rsa);
        assert_eq!(autenticado_rsa.email, None);
    }

    #[tokio::test]
    async fn rechaza_token_expirado_issuer_audiencia_y_firma_incorrecta() {
        let (ec_key, ec_jwk) = generar_par_es256("ec-1");
        let (otra_key, _) = generar_par_es256("ec-1");
        let proveedor = ProveedorJwksFalso::con_unico(construir_jwks(vec![ec_jwk]));
        let verificador = VerificadorJwt::nuevo(
            proveedor,
            ISSUER_PRUEBA.to_owned(),
            AUDIENCE_PRUEBA.to_owned(),
        );
        let sub = Uuid::new_v4().to_string();

        let expirado = firmar_token(
            Algorithm::ES256,
            Some("ec-1"),
            &ec_key,
            &ClaimsPrueba {
                sub: &sub,
                email: None,
                iss: ISSUER_PRUEBA,
                aud: AUDIENCE_PRUEBA,
                exp: ahora_unix() - 120,
            },
        );
        assert_eq!(
            verificador.verificar(&expirado).await,
            Err(AuthError::TokenInvalido)
        );

        let mal_issuer = firmar_token(
            Algorithm::ES256,
            Some("ec-1"),
            &ec_key,
            &ClaimsPrueba {
                sub: &sub,
                email: None,
                iss: "https://otro-issuer.test",
                aud: AUDIENCE_PRUEBA,
                exp: ahora_unix() + 300,
            },
        );
        assert_eq!(
            verificador.verificar(&mal_issuer).await,
            Err(AuthError::TokenInvalido)
        );

        let mala_audiencia = firmar_token(
            Algorithm::ES256,
            Some("ec-1"),
            &ec_key,
            &ClaimsPrueba {
                sub: &sub,
                email: None,
                iss: ISSUER_PRUEBA,
                aud: "otra-audiencia",
                exp: ahora_unix() + 300,
            },
        );
        assert_eq!(
            verificador.verificar(&mala_audiencia).await,
            Err(AuthError::TokenInvalido)
        );

        let firma_invalida = firmar_token(
            Algorithm::ES256,
            Some("ec-1"),
            &otra_key,
            &ClaimsPrueba {
                sub: &sub,
                email: None,
                iss: ISSUER_PRUEBA,
                aud: AUDIENCE_PRUEBA,
                exp: ahora_unix() + 300,
            },
        );
        assert_eq!(
            verificador.verificar(&firma_invalida).await,
            Err(AuthError::TokenInvalido)
        );
    }

    #[tokio::test]
    async fn rechaza_confusion_de_algoritmo_hs256_y_sub_no_uuid() {
        let (ec_key, ec_jwk) = generar_par_es256("ec-1");
        let proveedor = ProveedorJwksFalso::con_unico(construir_jwks(vec![ec_jwk]));
        let verificador = VerificadorJwt::nuevo(
            proveedor,
            ISSUER_PRUEBA.to_owned(),
            AUDIENCE_PRUEBA.to_owned(),
        );

        let sub_valido = Uuid::new_v4().to_string();
        let token_hs256 = firmar_token(
            Algorithm::HS256,
            Some("ec-1"),
            &EncodingKey::from_secret(b"secreto-hmac"),
            &ClaimsPrueba {
                sub: &sub_valido,
                email: None,
                iss: ISSUER_PRUEBA,
                aud: AUDIENCE_PRUEBA,
                exp: ahora_unix() + 300,
            },
        );
        assert_eq!(
            verificador.verificar(&token_hs256).await,
            Err(AuthError::AlgoritmoNoPermitido)
        );

        let token_sub_invalido = firmar_token(
            Algorithm::ES256,
            Some("ec-1"),
            &ec_key,
            &ClaimsPrueba {
                sub: "usuario-no-uuid",
                email: None,
                iss: ISSUER_PRUEBA,
                aud: AUDIENCE_PRUEBA,
                exp: ahora_unix() + 300,
            },
        );
        assert_eq!(
            verificador.verificar(&token_sub_invalido).await,
            Err(AuthError::SubNoEsUuid)
        );
    }

    #[tokio::test]
    async fn kid_desconocido_refresca_jwks_y_verifica_tras_rotacion() {
        let (key_v1, jwk_v1) = generar_par_es256("kid-1");
        let (key_v2, jwk_v2) = generar_par_es256("kid-2");

        let proveedor = ProveedorJwksFalso::con_secuencia(vec![
            construir_jwks(vec![jwk_v1.clone()]),
            construir_jwks(vec![jwk_v1, jwk_v2]),
        ]);

        let verificador = VerificadorJwt::nuevo(
            proveedor.clone(),
            ISSUER_PRUEBA.to_owned(),
            AUDIENCE_PRUEBA.to_owned(),
        );

        let usuario = Uuid::new_v4();
        let sub = usuario.to_string();

        let token_v1 = firmar_token(
            Algorithm::ES256,
            Some("kid-1"),
            &key_v1,
            &ClaimsPrueba {
                sub: &sub,
                email: None,
                iss: ISSUER_PRUEBA,
                aud: AUDIENCE_PRUEBA,
                exp: ahora_unix() + 300,
            },
        );
        verificador
            .verificar(&token_v1)
            .await
            .expect("token v1 valido");
        assert_eq!(proveedor.total_llamadas(), 1);

        verificador.verificar(&token_v1).await.expect("usa cache");
        assert_eq!(proveedor.total_llamadas(), 1);

        let token_v2 = firmar_token(
            Algorithm::ES256,
            Some("kid-2"),
            &key_v2,
            &ClaimsPrueba {
                sub: &sub,
                email: None,
                iss: ISSUER_PRUEBA,
                aud: AUDIENCE_PRUEBA,
                exp: ahora_unix() + 300,
            },
        );
        let autenticado = verificador
            .verificar(&token_v2)
            .await
            .expect("token v2 tras rotacion");
        assert_eq!(autenticado.usuario_id, usuario);
        assert_eq!(proveedor.total_llamadas(), 2);
    }

    #[tokio::test]
    async fn rechaza_token_expirado_hace_pocos_segundos_sin_tolerancia() {
        let (ec_key, ec_jwk) = generar_par_es256("ec-1");
        let proveedor = ProveedorJwksFalso::con_unico(construir_jwks(vec![ec_jwk]));
        let verificador = VerificadorJwt::nuevo(
            proveedor,
            ISSUER_PRUEBA.to_owned(),
            AUDIENCE_PRUEBA.to_owned(),
        );
        let sub = Uuid::new_v4().to_string();
        let recien_expirado = firmar_token(
            Algorithm::ES256,
            Some("ec-1"),
            &ec_key,
            &ClaimsPrueba {
                sub: &sub,
                email: None,
                iss: ISSUER_PRUEBA,
                aud: AUDIENCE_PRUEBA,
                exp: ahora_unix() - 5,
            },
        );
        assert_eq!(
            verificador.verificar(&recien_expirado).await,
            Err(AuthError::TokenInvalido)
        );
    }

    #[test]
    fn extrae_token_bearer_sin_distinguir_mayusculas() {
        assert_eq!(extraer_token_bearer("Bearer abc"), Some("abc"));
        assert_eq!(extraer_token_bearer("bearer abc"), Some("abc"));
        assert_eq!(extraer_token_bearer("BEARER abc"), Some("abc"));
        assert_eq!(extraer_token_bearer("Basic abc"), None);
        assert_eq!(extraer_token_bearer("Bearer "), None);
        assert_eq!(extraer_token_bearer("Bearer"), None);
    }

    #[tokio::test]
    async fn fallo_del_jwks_no_se_confunde_con_token_invalido() {
        let (ec_key, _) = generar_par_es256("ec-1");
        let proveedor = ProveedorJwksFalso::con_secuencia(Vec::new());
        let verificador = VerificadorJwt::nuevo(
            proveedor,
            ISSUER_PRUEBA.to_owned(),
            AUDIENCE_PRUEBA.to_owned(),
        );
        let sub = Uuid::new_v4().to_string();
        let token = firmar_token(
            Algorithm::ES256,
            Some("ec-1"),
            &ec_key,
            &ClaimsPrueba {
                sub: &sub,
                email: None,
                iss: ISSUER_PRUEBA,
                aud: AUDIENCE_PRUEBA,
                exp: ahora_unix() + 300,
            },
        );
        assert_eq!(
            verificador.verificar(&token).await,
            Err(AuthError::JwksInvalido)
        );
        assert_eq!(
            RechazoAuth::ServicioNoDisponible.into_response().status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
        assert_eq!(
            RechazoAuth::NoAutorizado.into_response().status(),
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn kid_desconocido_repetido_no_descarga_jwks_durante_la_espera_minima() {
        let (_, ec_jwk) = generar_par_es256("ec-1");
        let (otra_key, _) = generar_par_es256("ec-falso");
        let proveedor = ProveedorJwksFalso::con_unico(construir_jwks(vec![ec_jwk]));
        let verificador = VerificadorJwt::nuevo(
            proveedor.clone(),
            ISSUER_PRUEBA.to_owned(),
            AUDIENCE_PRUEBA.to_owned(),
        );
        let sub = Uuid::new_v4().to_string();
        let token = firmar_token(
            Algorithm::ES256,
            Some("ec-falso"),
            &otra_key,
            &ClaimsPrueba {
                sub: &sub,
                email: None,
                iss: ISSUER_PRUEBA,
                aud: AUDIENCE_PRUEBA,
                exp: ahora_unix() + 300,
            },
        );
        for _ in 0..5 {
            assert_eq!(
                verificador.verificar(&token).await,
                Err(AuthError::ClaveNoEncontrada)
            );
        }
        assert_eq!(proveedor.total_llamadas(), 2);
    }

    struct ProveedorJwksLento {
        jwks: JwkSet,
        llamadas: AtomicUsize,
    }

    #[async_trait]
    impl ProveedorJwks for ProveedorJwksLento {
        async fn descargar_jwks(&self) -> Result<JwkSet, AuthError> {
            self.llamadas.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(50)).await;
            Ok(self.jwks.clone())
        }
    }

    #[tokio::test]
    async fn peticiones_simultaneas_descargan_jwks_una_sola_vez() {
        let (_, ec_jwk) = generar_par_es256("ec-1");
        let proveedor = Arc::new(ProveedorJwksLento {
            jwks: construir_jwks(vec![ec_jwk]),
            llamadas: AtomicUsize::new(0),
        });
        let cache = CacheJwks::nuevo(proveedor.clone());

        let (a, b, c) = tokio::join!(
            cache.obtener_clave(Some("ec-1")),
            cache.obtener_clave(Some("ec-1")),
            cache.obtener_clave(Some("ec-1")),
        );
        assert!(a.is_ok() && b.is_ok() && c.is_ok());
        assert_eq!(proveedor.llamadas.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn falla_de_descarga_no_se_repite_durante_la_espera_minima() {
        let proveedor = ProveedorJwksFalso::con_secuencia(Vec::new());
        let cache = CacheJwks::nuevo(proveedor.clone());

        for _ in 0..3 {
            assert_eq!(
                cache.obtener_clave(Some("ec-1")).await.err(),
                Some(AuthError::JwksInvalido)
            );
        }
        assert_eq!(proveedor.total_llamadas(), 1);
    }

    #[tokio::test]
    async fn jwks_sin_claves_se_trata_como_falla_del_proveedor() {
        let proveedor = ProveedorJwksFalso::con_unico(construir_jwks(Vec::new()));
        let cache = CacheJwks::nuevo(proveedor);

        assert_eq!(
            cache.obtener_clave(Some("ec-1")).await.err(),
            Some(AuthError::JwksInvalido)
        );
    }

    #[tokio::test]
    async fn verifica_token_eddsa_valido_con_clave_okp() {
        let (ed_key, ed_jwk) = generar_par_ed25519("ed-1");
        let proveedor = ProveedorJwksFalso::con_unico(construir_jwks(vec![ed_jwk]));
        let verificador = VerificadorJwt::nuevo(
            proveedor,
            ISSUER_PRUEBA.to_owned(),
            AUDIENCE_PRUEBA.to_owned(),
        );

        let usuario_id = Uuid::new_v4();
        let sub = usuario_id.to_string();
        let token = firmar_token(
            Algorithm::EdDSA,
            Some("ed-1"),
            &ed_key,
            &ClaimsPrueba {
                sub: &sub,
                email: Some("eddsa@coral.test"),
                iss: ISSUER_PRUEBA,
                aud: AUDIENCE_PRUEBA,
                exp: ahora_unix() + 300,
            },
        );

        let autenticado = verificador.verificar(&token).await.expect("eddsa valido");
        assert_eq!(autenticado.usuario_id, usuario_id);
        assert_eq!(autenticado.email.as_deref(), Some("eddsa@coral.test"));
    }

    #[tokio::test]
    async fn rechaza_token_eddsa_por_firma_issuer_audiencia_o_expiracion() {
        let (ed_key, ed_jwk) = generar_par_ed25519("ed-1");
        let (otra_key, _) = generar_par_ed25519("ed-1");
        let proveedor = ProveedorJwksFalso::con_unico(construir_jwks(vec![ed_jwk]));
        let verificador = VerificadorJwt::nuevo(
            proveedor,
            ISSUER_PRUEBA.to_owned(),
            AUDIENCE_PRUEBA.to_owned(),
        );
        let sub = Uuid::new_v4().to_string();

        let firma_invalida = firmar_token(
            Algorithm::EdDSA,
            Some("ed-1"),
            &otra_key,
            &ClaimsPrueba {
                sub: &sub,
                email: None,
                iss: ISSUER_PRUEBA,
                aud: AUDIENCE_PRUEBA,
                exp: ahora_unix() + 300,
            },
        );
        assert_eq!(
            verificador.verificar(&firma_invalida).await,
            Err(AuthError::TokenInvalido)
        );

        let mal_issuer = firmar_token(
            Algorithm::EdDSA,
            Some("ed-1"),
            &ed_key,
            &ClaimsPrueba {
                sub: &sub,
                email: None,
                iss: "https://otro-issuer.test",
                aud: AUDIENCE_PRUEBA,
                exp: ahora_unix() + 300,
            },
        );
        assert_eq!(
            verificador.verificar(&mal_issuer).await,
            Err(AuthError::TokenInvalido)
        );

        let mala_audiencia = firmar_token(
            Algorithm::EdDSA,
            Some("ed-1"),
            &ed_key,
            &ClaimsPrueba {
                sub: &sub,
                email: None,
                iss: ISSUER_PRUEBA,
                aud: "otra-audiencia",
                exp: ahora_unix() + 300,
            },
        );
        assert_eq!(
            verificador.verificar(&mala_audiencia).await,
            Err(AuthError::TokenInvalido)
        );

        let expirado = firmar_token(
            Algorithm::EdDSA,
            Some("ed-1"),
            &ed_key,
            &ClaimsPrueba {
                sub: &sub,
                email: None,
                iss: ISSUER_PRUEBA,
                aud: AUDIENCE_PRUEBA,
                exp: ahora_unix() - 10,
            },
        );
        assert_eq!(
            verificador.verificar(&expirado).await,
            Err(AuthError::TokenInvalido)
        );
    }

    #[test]
    fn cache_no_esta_vigente_cuando_la_edad_iguala_el_ttl() {
        let estado = EstadoCache {
            actualizado_en: Some(Instant::now() + Duration::from_secs(3600)),
            ..EstadoCache::default()
        };
        assert!(!estado.esta_vigente(Duration::ZERO));
        assert!(estado.esta_vigente(Duration::from_nanos(1)));
    }

    #[test]
    fn solo_un_jwks_de_una_clave_permite_buscar_sin_kid() {
        let (_, primera) = generar_par_ed25519("ed-1");
        let (_, segunda) = generar_par_ed25519("ed-2");

        let con_una = EstadoCache::desde_jwks(&construir_jwks(vec![primera.clone()]));
        assert!(con_una.buscar(None).is_some());

        let con_dos = EstadoCache::desde_jwks(&construir_jwks(vec![primera, segunda]));
        assert!(con_dos.buscar(None).is_none());
        assert!(con_dos.buscar(Some("ed-1")).is_some());
        assert!(con_dos.buscar(Some("ed-2")).is_some());
    }

    #[tokio::test]
    async fn rechaza_algoritmos_no_permitidos_hs256_hs384_hs512_y_es384() {
        let (_, ed_jwk) = generar_par_ed25519("ed-1");
        let proveedor = ProveedorJwksFalso::con_unico(construir_jwks(vec![ed_jwk]));
        let verificador = VerificadorJwt::nuevo(
            proveedor,
            ISSUER_PRUEBA.to_owned(),
            AUDIENCE_PRUEBA.to_owned(),
        );
        let sub = Uuid::new_v4().to_string();
        let claims = ClaimsPrueba {
            sub: &sub,
            email: None,
            iss: ISSUER_PRUEBA,
            aud: AUDIENCE_PRUEBA,
            exp: ahora_unix() + 300,
        };

        for algoritmo in [Algorithm::HS256, Algorithm::HS384, Algorithm::HS512] {
            let token = firmar_token(
                algoritmo,
                Some("ed-1"),
                &EncodingKey::from_secret(b"secreto-hmac-no-permitido"),
                &claims,
            );
            assert_eq!(
                verificador.verificar(&token).await,
                Err(AuthError::AlgoritmoNoPermitido)
            );
        }

        let rng = SystemRandom::new();
        let pkcs8_es384 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P384_SHA384_FIXED_SIGNING, &rng)
            .expect("generar pkcs8 es384");
        let es384_key = EncodingKey::from_ec_der(pkcs8_es384.as_ref());
        let token_es384 = firmar_token(Algorithm::ES384, Some("ed-1"), &es384_key, &claims);
        assert_eq!(
            verificador.verificar(&token_es384).await,
            Err(AuthError::AlgoritmoNoPermitido)
        );
    }
}
