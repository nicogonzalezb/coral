use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{MatchedPath, State};
use axum::http::{header, HeaderName, HeaderValue, Method, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use coral_app::Dependencias;
pub use coral_app::ESPERA_LIBERACION;
use coral_domain::{EstadoEmision, MembresiaEmpresa};
use coral_infra::configuracion_emision::RepositorioConfiguracionEmision;
use coral_infra::error::InfraError;
use coral_infra::facturacion::FabricaProveedor;
use coral_infra::facturas::{RepositorioFacturas, RepositorioNotasCredito, RepositorioNotasDebito};
use coral_infra::membresias::RepositorioMembresias;
use serde::Serialize;
use serde_json::json;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tracing::Instrument;
use uuid::Uuid;

use crate::administracion::{rutas_administracion, Administracion};
use crate::auth::{ExtractorUsuario, VerificadorJwt};
use crate::facturas::VerificadorTitularMatias;
use crate::static_files::servir_estatico_o_spa;

const HEADER_REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");
const MAX_REQUEST_ID_LEN: usize = 128;

#[derive(Clone)]
pub struct AppState {
    pub verificador_jwt: VerificadorJwt,
    pub membresias: Arc<dyn RepositorioMembresias>,
    pub facturas: Arc<dyn RepositorioFacturas>,
    pub notas_credito: Arc<dyn RepositorioNotasCredito>,
    pub notas_debito: Arc<dyn RepositorioNotasDebito>,
    pub fabrica_proveedor: Arc<dyn FabricaProveedor>,
    pub configuracion_emision: Arc<dyn RepositorioConfiguracionEmision>,
    pub administracion: Option<Administracion>,
    pub espera_liberacion: Duration,
}

impl AppState {
    pub(crate) fn dependencias(&self) -> Dependencias {
        Dependencias {
            membresias: self.membresias.clone(),
            facturas: self.facturas.clone(),
            notas_credito: self.notas_credito.clone(),
            notas_debito: self.notas_debito.clone(),
            fabrica_proveedor: self.fabrica_proveedor.clone(),
            configuracion_emision: self.configuracion_emision.clone(),
            verificador_titular: Arc::new(VerificadorTitularMatias),
            espera_liberacion: self.espera_liberacion,
        }
    }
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

fn empresa_respuesta_desde(
    membresia: MembresiaEmpresa,
    estado_emision: EstadoEmision,
) -> EmpresaRespuesta {
    EmpresaRespuesta {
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

async fn banderas_configuracion_emision(
    estado: &AppState,
    empresa_id: Uuid,
    usuario_id: Uuid,
) -> Result<(bool, bool), InfraError> {
    match estado
        .configuracion_emision
        .cargar(empresa_id, usuario_id)
        .await?
    {
        Some(config) => Ok((config.tiene_conexion_matias(), config.resolucion.is_some())),
        None => Ok((false, false)),
    }
}

async fn construir_empresa_respuesta(
    estado: &AppState,
    usuario_id: Uuid,
    membresia: MembresiaEmpresa,
) -> Result<EmpresaRespuesta, InfraError> {
    let (tiene_token, tiene_resolucion) =
        banderas_configuracion_emision(estado, membresia.empresa.id, usuario_id).await?;
    let estado_emision = EstadoEmision::evaluar(membresia.rol, tiene_token, tiene_resolucion);
    Ok(empresa_respuesta_desde(membresia, estado_emision))
}

pub fn construir_router(estado: AppState, cors_origins: Vec<HeaderValue>) -> Router {
    construir_router_con_estaticos(estado, cors_origins, None)
}

pub fn construir_router_con_estaticos(
    estado: AppState,
    cors_origins: Vec<HeaderValue>,
    static_dir: Option<PathBuf>,
) -> Router {
    let router = Router::new()
        .route("/health", get(health))
        .route("/me", get(me))
        .merge(crate::facturas::rutas_facturas());
    let router = match estado.administracion.clone() {
        Some(administracion) => router.merge(rutas_administracion(administracion)),
        None => router,
    };
    let router = router.with_state(estado);
    let router = match static_dir {
        Some(dir) => router.fallback(move |request| servir_estatico_o_spa(dir.clone(), request)),
        None => router,
    };

    let router = if cors_origins.is_empty() {
        router
    } else {
        let idempotency = HeaderName::from_static("idempotency-key");
        let cors = CorsLayer::new()
            .allow_origin(AllowOrigin::list(cors_origins))
            .allow_methods([
                Method::GET,
                Method::POST,
                Method::PUT,
                Method::PATCH,
                Method::DELETE,
                Method::OPTIONS,
            ])
            .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE, idempotency])
            .expose_headers([header::RETRY_AFTER]);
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

fn respuesta_error_interno() -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "detail": "Error interno del servidor." })),
    )
        .into_response()
}

async fn cargar_empresas_me(
    estado: &AppState,
    usuario_id: Uuid,
    membresias: Vec<MembresiaEmpresa>,
) -> Result<Vec<EmpresaRespuesta>, InfraError> {
    let mut companies = Vec::with_capacity(membresias.len());
    for membresia in membresias {
        companies.push(construir_empresa_respuesta(estado, usuario_id, membresia).await?);
    }
    Ok(companies)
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
            let cantidad = membresias.len();
            match cargar_empresas_me(&estado, usuario.usuario_id, membresias).await {
                Ok(companies) => {
                    tracing::info!(
                        operacion = "me",
                        usuario_id = %usuario.usuario_id,
                        empresas = cantidad,
                        "perfil de usuario consultado"
                    );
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
                        "error al cargar configuracion de emision para /me"
                    );
                    respuesta_error_interno()
                }
            }
        }
        Err(err) => {
            tracing::error!(
                usuario_id = %usuario.usuario_id,
                error = %err,
                "error al consultar membresias para /me"
            );
            respuesta_error_interno()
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

fn ruta_segura_para_log(request: &Request<Body>) -> String {
    let base = request
        .extensions()
        .get::<MatchedPath>()
        .map(MatchedPath::as_str)
        .unwrap_or_else(|| request.uri().path());
    redactar_ruta_sensible(base)
}

fn redactar_ruta_sensible(ruta: &str) -> String {
    const PREFIJO_DIAN: &str = "/dian-status/";
    let minusculas = ruta.to_ascii_lowercase();
    if let Some(pos) = minusculas.find(PREFIJO_DIAN) {
        let corte = pos + PREFIJO_DIAN.len();
        return format!("{}{{track_id}}", &ruta[..corte]);
    }
    ruta.to_owned()
}

fn preparar_contexto_solicitud(request: &Request<Body>) -> ContextoSolicitudHttp {
    let request_id_header = resolver_request_id(request.headers().get(&HEADER_REQUEST_ID));
    let request_id_log = request_id_header
        .to_str()
        .unwrap_or("request-id-invalido")
        .to_owned();
    ContextoSolicitudHttp {
        metodo: request.method().clone(),
        ruta: ruta_segura_para_log(request),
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
    use chrono::NaiveDate;
    use coral_domain::facturas::{Borrador, Totales};
    use coral_domain::{Ambiente, Empresa, MembresiaEmpresa, RolEmpresa};
    use coral_infra::configuracion_emision::{
        ConfiguracionEmision, RepositorioConfiguracionEmision, ResolucionEmpresa,
    };
    use coral_infra::error::{InfraError, SecretoError};
    use coral_infra::facturacion::{
        ErrorProveedor, FabricaProveedor, ProveedorFacturacion, RegimenContable, TokenCandidato,
    };
    use coral_infra::facturas::{
        ActualizacionEmision, FacturaRegistro, IntentoVigente, NotaCreditoRegistro,
        NotaDebitoRegistro, NuevaNotaCredito, NuevaNotaDebito, RepositorioFacturas,
        RepositorioNotasCredito, RepositorioNotasDebito, ResultadoActualizacion,
        ResultadoActualizacionNotaCredito, ResultadoActualizacionNotaDebito,
        ResultadoCrearNotaCredito, ResultadoCrearNotaDebito, ResultadoEdicion,
        ResultadoEdicionNotaCredito, ResultadoEdicionNotaDebito, ResultadoReserva,
        ResultadoReservaNotaCredito, ResultadoReservaNotaDebito, ResumenNotasCreditoFactura,
        ResumenNotasDebitoFactura,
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

        async fn clave_ya_usada(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: &str,
        ) -> Result<bool, InfraError> {
            Ok(false)
        }

        async fn intento_vigente(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
        ) -> Result<Option<IntentoVigente>, InfraError> {
            Ok(None)
        }

        async fn liberar_por_administrador(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: Option<&str>,
            _: &str,
        ) -> Result<ResultadoActualizacion, InfraError> {
            Ok(ResultadoActualizacion::NoEncontrada)
        }
    }

    struct RepositorioNotasCreditoFalso;

    #[async_trait]
    impl RepositorioNotasCredito for RepositorioNotasCreditoFalso {
        async fn listar_por_factura(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
        ) -> Result<Option<ResumenNotasCreditoFactura>, InfraError> {
            Ok(None)
        }

        async fn crear_borrador(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: &NuevaNotaCredito,
        ) -> Result<ResultadoCrearNotaCredito, InfraError> {
            Err(InfraError::PayloadInvalido)
        }

        async fn obtener(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
        ) -> Result<Option<NotaCreditoRegistro>, InfraError> {
            Ok(None)
        }

        async fn reemplazar_borrador(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: &NuevaNotaCredito,
        ) -> Result<ResultadoEdicionNotaCredito, InfraError> {
            Err(InfraError::PayloadInvalido)
        }

        async fn reservar_emision(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: &str,
            _: chrono::DateTime<chrono::Utc>,
        ) -> Result<ResultadoReservaNotaCredito, InfraError> {
            Err(InfraError::PayloadInvalido)
        }

        async fn registrar_resultado_emision(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: &ActualizacionEmision,
        ) -> Result<ResultadoActualizacionNotaCredito, InfraError> {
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

        async fn clave_ya_usada(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: &str,
        ) -> Result<bool, InfraError> {
            Ok(false)
        }

        async fn intento_vigente(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
        ) -> Result<Option<IntentoVigente>, InfraError> {
            Ok(None)
        }

        async fn liberar_por_administrador(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: Option<&str>,
            _: &str,
        ) -> Result<ResultadoActualizacionNotaCredito, InfraError> {
            Ok(ResultadoActualizacionNotaCredito::NoEncontrada)
        }
    }

    struct RepositorioNotasDebitoFalso;

    #[async_trait]
    impl RepositorioNotasDebito for RepositorioNotasDebitoFalso {
        async fn listar_por_factura(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
        ) -> Result<Option<ResumenNotasDebitoFactura>, InfraError> {
            Ok(None)
        }

        async fn crear_borrador(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: &NuevaNotaDebito,
        ) -> Result<ResultadoCrearNotaDebito, InfraError> {
            Err(InfraError::PayloadInvalido)
        }

        async fn obtener(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
        ) -> Result<Option<NotaDebitoRegistro>, InfraError> {
            Ok(None)
        }

        async fn reemplazar_borrador(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: &NuevaNotaDebito,
        ) -> Result<ResultadoEdicionNotaDebito, InfraError> {
            Err(InfraError::PayloadInvalido)
        }

        async fn reservar_emision(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: &str,
            _: chrono::DateTime<chrono::Utc>,
        ) -> Result<ResultadoReservaNotaDebito, InfraError> {
            Err(InfraError::PayloadInvalido)
        }

        async fn registrar_resultado_emision(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: &ActualizacionEmision,
        ) -> Result<ResultadoActualizacionNotaDebito, InfraError> {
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

        async fn clave_ya_usada(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: &str,
        ) -> Result<bool, InfraError> {
            Ok(false)
        }

        async fn intento_vigente(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
        ) -> Result<Option<IntentoVigente>, InfraError> {
            Ok(None)
        }

        async fn liberar_por_administrador(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: Option<&str>,
            _: &str,
        ) -> Result<ResultadoActualizacionNotaDebito, InfraError> {
            Ok(ResultadoActualizacionNotaDebito::NoEncontrada)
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

        async fn para_token(
            &self,
            _: TokenCandidato<'_>,
        ) -> Result<Arc<dyn ProveedorFacturacion>, ErrorProveedor> {
            Err(ErrorProveedor::NoDisponible)
        }

        async fn consultar_regimenes_contables(
            &self,
            _: Ambiente,
        ) -> Result<Vec<RegimenContable>, ErrorProveedor> {
            Err(ErrorProveedor::NoDisponible)
        }
    }

    struct ConfiguracionEmisionFalsa {
        configs: HashMap<Uuid, Option<ConfiguracionEmision>>,
        fallar: bool,
        fallar_empresa: Option<Uuid>,
    }

    impl ConfiguracionEmisionFalsa {
        fn sin_configuracion() -> Arc<Self> {
            Arc::new(Self {
                configs: HashMap::new(),
                fallar: false,
                fallar_empresa: None,
            })
        }

        fn con_mapa(configs: HashMap<Uuid, Option<ConfiguracionEmision>>) -> Arc<Self> {
            Arc::new(Self {
                configs,
                fallar: false,
                fallar_empresa: None,
            })
        }

        fn con_fallo_en(empresa_id: Uuid) -> Arc<Self> {
            Arc::new(Self {
                configs: HashMap::new(),
                fallar: true,
                fallar_empresa: Some(empresa_id),
            })
        }
    }

    #[async_trait]
    impl RepositorioConfiguracionEmision for ConfiguracionEmisionFalsa {
        async fn cargar(
            &self,
            empresa_id: Uuid,
            _: Uuid,
        ) -> Result<Option<ConfiguracionEmision>, InfraError> {
            if self.fallar && self.fallar_empresa == Some(empresa_id) {
                return Err(InfraError::Secreto(SecretoError::ClaveFaltante));
            }
            Ok(self.configs.get(&empresa_id).cloned().flatten())
        }
    }

    fn config_emision_completa(empresa_id: Uuid) -> ConfiguracionEmision {
        ConfiguracionEmision {
            empresa_id,
            nit: "900123456".to_owned(),
            dv: "7".to_owned(),
            razon_social: "Empresa Demo SAS".to_owned(),
            ambiente: Ambiente::Habilitacion,
            matias_client_uuid: None,
            resolucion: Some(ResolucionEmpresa {
                numero: "18760000001".to_owned(),
                prefijo: "SETT".to_owned(),
                rango_desde: 1,
                rango_hasta: 5000,
                fecha_desde: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
                fecha_hasta: NaiveDate::from_ymd_opt(2027, 12, 31).unwrap(),
            }),
            resolucion_nota_credito: None,
            resolucion_nota_debito: None,
            tiene_token_matias: true,
            modo_casa_software: false,
            casa_software_disponible: false,
        }
    }

    fn config_emision_token_sin_resolucion(empresa_id: Uuid) -> ConfiguracionEmision {
        ConfiguracionEmision {
            empresa_id,
            nit: "900123456".to_owned(),
            dv: "7".to_owned(),
            razon_social: "Empresa Demo SAS".to_owned(),
            ambiente: Ambiente::Habilitacion,
            matias_client_uuid: None,
            resolucion: None,
            resolucion_nota_credito: None,
            resolucion_nota_debito: None,
            tiene_token_matias: true,
            modo_casa_software: false,
            casa_software_disponible: false,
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
            notas_credito: Arc::new(RepositorioNotasCreditoFalso),
            notas_debito: Arc::new(RepositorioNotasDebitoFalso),
            fabrica_proveedor: Arc::new(FabricaProveedorFalsa),
            configuracion_emision,
            administracion: None,
            espera_liberacion: super::ESPERA_LIBERACION,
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
                ConfiguracionEmisionFalsa::sin_configuracion(),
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
                ConfiguracionEmisionFalsa::sin_configuracion(),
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
                ConfiguracionEmisionFalsa::sin_configuracion(),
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
                    "issue_block_reason": "falta_token_proveedor",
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
                ConfiguracionEmisionFalsa::sin_configuracion(),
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

    fn membresia_prueba(
        id: Uuid,
        razon_social: &str,
        ambiente: Ambiente,
        rol: RolEmpresa,
    ) -> MembresiaEmpresa {
        MembresiaEmpresa {
            empresa: Empresa {
                id,
                nit: "900123456".to_owned(),
                dv: "7".to_owned(),
                razon_social: razon_social.to_owned(),
                ambiente,
            },
            rol,
        }
    }

    #[tokio::test]
    async fn me_refleja_estado_emision_segun_configuracion_por_empresa() {
        let (verificador, clave) = crear_verificador_y_clave();
        let usuario = Uuid::new_v4();
        let empresa_admin = Uuid::new_v4();
        let empresa_facturador = Uuid::new_v4();
        let empresa_sin_res = Uuid::new_v4();

        let datos = HashMap::from([(
            usuario,
            vec![
                membresia_prueba(
                    empresa_admin,
                    "Admin Lista",
                    Ambiente::Habilitacion,
                    RolEmpresa::Admin,
                ),
                membresia_prueba(
                    empresa_facturador,
                    "Facturador Sin Token",
                    Ambiente::Habilitacion,
                    RolEmpresa::Facturador,
                ),
                membresia_prueba(
                    empresa_sin_res,
                    "Token Sin Resolucion",
                    Ambiente::Habilitacion,
                    RolEmpresa::Admin,
                ),
            ],
        )]);

        let configs = HashMap::from([
            (empresa_admin, Some(config_emision_completa(empresa_admin))),
            (
                empresa_facturador,
                Some(config_emision_completa(empresa_facturador).sin_token_proveedor()),
            ),
            (
                empresa_sin_res,
                Some(config_emision_token_sin_resolucion(empresa_sin_res)),
            ),
        ]);

        let app = construir_router(
            estado_prueba(
                verificador,
                RepositorioMembresiasFalso::con_datos(datos),
                ConfiguracionEmisionFalsa::con_mapa(configs),
            ),
            Vec::new(),
        );

        let token = firmar_token(&clave, usuario, Some("emi@coral.test"), ahora_unix() + 300);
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
        assert_eq!(respuesta.status(), StatusCode::OK);
        let cuerpo = leer_json(respuesta).await;
        let empresas = cuerpo["companies"].as_array().unwrap();
        assert_eq!(empresas.len(), 3);

        let admin = empresas
            .iter()
            .find(|e| e["id"] == empresa_admin.to_string())
            .unwrap();
        assert_eq!(admin["can_issue"], true);
        assert!(admin["issue_block_reason"].is_null());
        assert_eq!(admin["can_view_provider_history"], true);

        let fact = empresas
            .iter()
            .find(|e| e["id"] == empresa_facturador.to_string())
            .unwrap();
        assert_eq!(fact["can_issue"], false);
        assert_eq!(fact["issue_block_reason"], "falta_token_proveedor");
        assert_eq!(fact["can_view_provider_history"], false);

        let sin_res = empresas
            .iter()
            .find(|e| e["id"] == empresa_sin_res.to_string())
            .unwrap();
        assert_eq!(sin_res["can_issue"], false);
        assert_eq!(sin_res["issue_block_reason"], "falta_resolucion");
        assert_eq!(sin_res["can_view_provider_history"], true);
    }

    #[tokio::test]
    async fn me_responde_500_si_falla_la_configuracion_de_emision() {
        let (verificador, clave) = crear_verificador_y_clave();
        let usuario = Uuid::new_v4();
        let empresa_id = Uuid::new_v4();
        let datos = HashMap::from([(
            usuario,
            vec![membresia_prueba(
                empresa_id,
                "Empresa",
                Ambiente::Habilitacion,
                RolEmpresa::Admin,
            )],
        )]);
        let app = construir_router(
            estado_prueba(
                verificador,
                RepositorioMembresiasFalso::con_datos(datos),
                ConfiguracionEmisionFalsa::con_fallo_en(empresa_id),
            ),
            Vec::new(),
        );
        let token = firmar_token(&clave, usuario, None, ahora_unix() + 300);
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
        assert!(!texto.contains("secreto"));
    }

    trait ConfigEmisionPruebaExt {
        fn sin_token_proveedor(self) -> ConfiguracionEmision;
    }

    impl ConfigEmisionPruebaExt for ConfiguracionEmision {
        fn sin_token_proveedor(mut self) -> ConfiguracionEmision {
            self.tiene_token_matias = false;
            self
        }
    }

    #[tokio::test]
    async fn cors_expone_retry_after_con_origen_permitido() {
        let (verificador, _) = crear_verificador_y_clave();
        let app = construir_router(
            estado_prueba(
                verificador,
                RepositorioMembresiasFalso::con_datos(HashMap::new()),
                ConfiguracionEmisionFalsa::sin_configuracion(),
            ),
            vec![HeaderValue::from_static("https://app.coral.test")],
        );

        let respuesta = app
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .header(header::ORIGIN, "https://app.coral.test")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(respuesta.status(), StatusCode::OK);
        let expuestas = respuesta
            .headers()
            .get(header::ACCESS_CONTROL_EXPOSE_HEADERS)
            .and_then(|v| v.to_str().ok())
            .expect("access-control-expose-headers presente");
        assert!(expuestas
            .split(',')
            .any(|h| h.trim().eq_ignore_ascii_case("retry-after")));
    }

    struct BufferLogs(Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for BufferLogs {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn middleware_http_no_registra_track_id_en_logs() {
        use tracing::instrument::WithSubscriber;

        let (verificador, clave) = crear_verificador_y_clave();
        let usuario = Uuid::new_v4();
        let empresa_id = Uuid::new_v4();
        let datos = HashMap::from([(
            usuario,
            vec![membresia_prueba(
                empresa_id,
                "Empresa Prod SAS",
                Ambiente::Produccion,
                RolEmpresa::Admin,
            )],
        )]);
        let mut config = config_emision_completa(empresa_id);
        config.ambiente = Ambiente::Produccion;
        let configs = HashMap::from([(empresa_id, Some(config))]);
        let app = construir_router(
            estado_prueba(
                verificador,
                RepositorioMembresiasFalso::con_datos(datos),
                ConfiguracionEmisionFalsa::con_mapa(configs),
            ),
            Vec::new(),
        );
        let token = firmar_token(&clave, usuario, None, ahora_unix() + 300);

        let track_valido = "CUFE-SECRETO-UNICO-VALIDO-987654321";
        let track_invalido = "CUFE.SECRETO.INVALIDO.112233";
        let track_404 = "CUFE-SECRETO-NO-EXISTE-445566";

        let _ = tracing_subscriber::fmt()
            .with_writer(std::io::sink)
            .with_max_level(tracing::Level::TRACE)
            .try_init();
        let buffer = Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let buffer_writer = Arc::clone(&buffer);
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::INFO)
            .with_writer(move || BufferLogs(Arc::clone(&buffer_writer)))
            .finish();

        async {
            let r1 = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(format!(
                            "/companies/{empresa_id}/invoices/dian-status/{track_valido}"
                        ))
                        .header(header::AUTHORIZATION, format!("Bearer {token}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(r1.status(), StatusCode::BAD_GATEWAY);

            let r2 = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(format!(
                            "/companies/{empresa_id}/invoices/dian-status/{track_invalido}"
                        ))
                        .header(header::AUTHORIZATION, format!("Bearer {token}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(r2.status(), StatusCode::UNPROCESSABLE_ENTITY);

            let r3 = app
                .oneshot(
                    Request::builder()
                        .uri(format!(
                            "/companies/{empresa_id}/invoices/dian-status/{track_404}/extra"
                        ))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(r3.status(), StatusCode::NOT_FOUND);
        }
        .with_subscriber(subscriber)
        .await;

        let salida = String::from_utf8(buffer.lock().unwrap().clone()).expect("utf8");
        assert!(salida.contains("/dian-status/{track_id}"));
        assert!(!salida.contains(track_valido));
        assert!(!salida.contains(track_invalido));
        assert!(!salida.contains(track_404));
    }

    struct DirEstaticoTemporal {
        base: PathBuf,
        dist: PathBuf,
    }

    impl DirEstaticoTemporal {
        fn crear() -> Self {
            let base = std::env::temp_dir().join(format!("coral-static-test-{}", Uuid::new_v4()));
            let dist = base.join("dist");
            let assets = dist.join("assets");
            std::fs::create_dir_all(&assets).expect("crear directorios temporales");
            std::fs::write(base.join("secreto.txt"), "contenido-privado-fuera-de-dist")
                .expect("escribir archivo fuera de dist");
            std::fs::write(dist.join("index.html"), "<!doctype html><html>coral</html>")
                .expect("escribir index.html");
            std::fs::write(assets.join("app-12345.js"), "console.log('coral');")
                .expect("escribir asset");
            std::fs::write(dist.join("favicon.ico"), "ico-bytes").expect("escribir favicon");
            Self { base, dist }
        }
    }

    impl Drop for DirEstaticoTemporal {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.base);
        }
    }

    fn app_con_estaticos(static_dir: Option<PathBuf>) -> Router {
        let (verificador, _) = crear_verificador_y_clave();
        construir_router_con_estaticos(
            estado_prueba(
                verificador,
                RepositorioMembresiasFalso::con_datos(HashMap::new()),
                ConfiguracionEmisionFalsa::sin_configuracion(),
            ),
            Vec::new(),
            static_dir,
        )
    }

    async fn leer_texto(respuesta: Response) -> String {
        let bytes = to_bytes(respuesta.into_body(), usize::MAX)
            .await
            .expect("leer cuerpo");
        String::from_utf8(bytes.to_vec()).expect("utf8 valido")
    }

    #[tokio::test]
    async fn estaticos_sirve_index_assets_otros_y_fallback_spa_con_cache_control() {
        let temp = DirEstaticoTemporal::crear();
        let app = app_con_estaticos(Some(temp.dist.clone()));

        let raiz = app
            .clone()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(raiz.status(), StatusCode::OK);
        assert_eq!(
            raiz.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-cache"
        );
        assert_eq!(leer_texto(raiz).await, "<!doctype html><html>coral</html>");

        let asset = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/assets/app-12345.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(asset.status(), StatusCode::OK);
        assert_eq!(
            asset.headers().get(header::CACHE_CONTROL).unwrap(),
            "public, max-age=31536000, immutable"
        );
        let content_type = asset
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(content_type.contains("javascript"));
        assert_eq!(leer_texto(asset).await, "console.log('coral');");

        let favicon = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/favicon.ico")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(favicon.status(), StatusCode::OK);
        assert_eq!(
            favicon.headers().get(header::CACHE_CONTROL).unwrap(),
            "public, max-age=3600"
        );

        let spa_get = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/alguna-ruta")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(spa_get.status(), StatusCode::OK);
        assert_eq!(
            spa_get.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-cache"
        );
        assert_eq!(
            leer_texto(spa_get).await,
            "<!doctype html><html>coral</html>"
        );

        let spa_head = app
            .oneshot(
                Request::builder()
                    .method(Method::HEAD)
                    .uri("/alguna-ruta")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(spa_head.status(), StatusCode::OK);
        assert_eq!(
            spa_head.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-cache"
        );
        assert!(leer_texto(spa_head).await.is_empty());
    }

    #[tokio::test]
    async fn estaticos_rechaza_metodos_no_seguros_prefijos_api_y_path_traversal() {
        let temp = DirEstaticoTemporal::crear();
        let app = app_con_estaticos(Some(temp.dist.clone()));

        let post_spa = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/alguna-ruta")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(post_spa.status(), StatusCode::NOT_FOUND);
        assert!(!leer_texto(post_spa).await.contains("<!doctype html>"));

        let api_inexistente = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/companies/inexistente/ruta")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(api_inexistente.status(), StatusCode::NOT_FOUND);
        assert!(!leer_texto(api_inexistente)
            .await
            .contains("<!doctype html>"));

        let health_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(health_resp.status(), StatusCode::OK);
        assert_eq!(leer_json(health_resp).await["status"], "ok");

        let me_resp = app
            .clone()
            .oneshot(Request::builder().uri("/me").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(me_resp.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            leer_json(me_resp).await,
            json!({ "detail": "Token inválido o expirado." })
        );

        for ruta_traversal in [
            "/../secreto.txt",
            "/%2e%2e/secreto.txt",
            "/..%2fsecreto.txt",
            "/%2e%2e%2fsecreto.txt",
            "/%2F..%2Fsecreto.txt",
            "/..%5csecreto.txt",
            "/assets/..%2f..%2fsecreto.txt",
        ] {
            let traversal = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(ruta_traversal)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                traversal.status(),
                StatusCode::NOT_FOUND,
                "ruta {ruta_traversal} debio devolver 404"
            );
            assert!(!leer_texto(traversal).await.contains("contenido-privado"));
        }
    }

    #[tokio::test]
    async fn sin_static_dir_raiz_devuelve_404() {
        let app = app_con_estaticos(None);

        let respuesta = app
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(respuesta.status(), StatusCode::NOT_FOUND);
    }

    fn app_con_token_valido() -> (Router, String) {
        let (verificador, clave) = crear_verificador_y_clave();
        let app = construir_router(
            estado_prueba(
                verificador,
                RepositorioMembresiasFalso::con_datos(HashMap::new()),
                ConfiguracionEmisionFalsa::sin_configuracion(),
            ),
            Vec::new(),
        );
        let token = firmar_token(&clave, Uuid::new_v4(), None, ahora_unix() + 300);
        (app, token)
    }

    #[tokio::test]
    async fn rutas_facturas_y_notas_priorizan_422_sobre_404_con_cuerpo_vacio() {
        let (app, token) = app_con_token_valido();
        let rutas = [
            (Method::POST, "/companies/no-es-uuid/invoices"),
            (Method::POST, "/companies/no-es-uuid/invoices/calculate"),
            (Method::PATCH, "/companies/no-es-uuid/invoices/no-es-uuid"),
            (
                Method::POST,
                "/companies/no-es-uuid/invoices/no-es-uuid/release",
            ),
            (
                Method::POST,
                "/companies/no-es-uuid/invoices/no-es-uuid/credit-notes",
            ),
            (
                Method::PATCH,
                "/companies/no-es-uuid/credit-notes/no-es-uuid",
            ),
            (
                Method::POST,
                "/companies/no-es-uuid/credit-notes/no-es-uuid/release",
            ),
            (
                Method::POST,
                "/companies/no-es-uuid/invoices/no-es-uuid/debit-notes",
            ),
            (
                Method::PATCH,
                "/companies/no-es-uuid/debit-notes/no-es-uuid",
            ),
            (
                Method::POST,
                "/companies/no-es-uuid/debit-notes/no-es-uuid/release",
            ),
        ];

        for (method, uri) in rutas {
            let respuesta = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method(method.clone())
                        .uri(uri)
                        .header(header::AUTHORIZATION, format!("Bearer {token}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                respuesta.status(),
                StatusCode::UNPROCESSABLE_ENTITY,
                "{method} {uri} debio devolver 422"
            );
            let cuerpo = leer_json(respuesta).await;
            assert_eq!(
                cuerpo["code"],
                json!("validation_failed"),
                "{method} {uri} debio devolver validation_failed"
            );
        }
    }

    #[tokio::test]
    async fn rutas_facturas_priorizan_400_sobre_404_con_query_invalida() {
        let (app, token) = app_con_token_valido();
        let rutas = [
            "/companies/no-es-uuid/invoices?limit=1&limit=2",
            "/companies/no-es-uuid/invoices/provider-history?page=1&page=2",
            "/companies/no-es-uuid/invoices/provider-status?number=1&number=2",
            "/companies/no-es-uuid/invoices/provider-last?prefix=A&prefix=B",
        ];

        for uri in rutas {
            let respuesta = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .header(header::AUTHORIZATION, format!("Bearer {token}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                respuesta.status(),
                StatusCode::BAD_REQUEST,
                "GET {uri} debio devolver 400"
            );
        }
    }

    #[tokio::test]
    async fn rutas_facturas_devuelven_404_con_uuid_invalido_y_entrada_valida() {
        let (app, token) = app_con_token_valido();

        let respuesta_get = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/companies/no-es-uuid/invoices")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(respuesta_get.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            leer_json(respuesta_get).await,
            json!({ "code": "not_found", "detail": "No encontrado." })
        );

        let respuesta_post = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/companies/no-es-uuid/invoices/no-es-uuid/release")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"reason":"motivo suficientemente largo"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(respuesta_post.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            leer_json(respuesta_post).await,
            json!({ "code": "not_found", "detail": "No encontrado." })
        );
    }

    #[tokio::test]
    async fn rutas_facturas_preservan_400_de_path_con_utf8_invalido() {
        let (app, token) = app_con_token_valido();
        let empresa_id = Uuid::new_v4();
        let documento_id = Uuid::new_v4();
        let casos = [
            (Method::GET, "/companies/%FF/invoices".to_owned()),
            (
                Method::GET,
                format!("/companies/{empresa_id}/invoices/{documento_id}/documents/%FF"),
            ),
            (Method::POST, "/companies/%FF/invoices".to_owned()),
            (
                Method::PATCH,
                format!("/companies/%FF/invoices/{documento_id}"),
            ),
        ];

        for (method, uri) in casos {
            let respuesta = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method(method.clone())
                        .uri(&uri)
                        .header(header::AUTHORIZATION, format!("Bearer {token}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                respuesta.status(),
                StatusCode::BAD_REQUEST,
                "{method} {uri} debio devolver 400"
            );
        }
    }
}
