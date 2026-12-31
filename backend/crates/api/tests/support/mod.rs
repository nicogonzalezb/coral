#![allow(dead_code, unused_imports)]

mod emision_seed;
mod escenario;
mod proveedor_falso;

pub use escenario::{
    crear_borrador, emitir, emitir_desconocido, emitir_rechazado, preparar_emision,
    preparar_emision_con_espera, EscenarioEmision,
};

pub use emision_seed::{
    sembrar_resolucion_nota_credito, sembrar_resolucion_nota_debito,
    sembrar_resolucion_nota_debito_con_fechas, sembrar_resolucion_y_token, sembrar_solo_resolucion,
};
pub use proveedor_falso::{
    documento_attached_xml, documento_attached_zip, documento_pdf, emitir_autorizada_sin_cufe,
    resultado_autorizado_default, resultado_desconocido, resultado_iva_vacio, resultado_rechazado,
    CompuertaConsulta, ContadoresProveedor, EstadoProveedorFalso, FabricaProveedorFalsa,
};

use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use axum::http::HeaderValue;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Utc};
use coral_api::app::{construir_router, AppState};
use coral_api::auth::{AuthError, ProveedorJwks, VerificadorJwt};
use coral_domain::facturas::{Borrador, Totales};
use coral_domain::{Ambiente, MembresiaEmpresa, RolEmpresa};
use coral_infra::configuracion_emision::{
    ConfiguracionEmision, PostgresRepositorioConfiguracionEmision, RepositorioConfiguracionEmision,
};
use coral_infra::error::InfraError;
use coral_infra::facturas::{
    ActualizacionEmision, FacturaRegistro, IntentoVigente, NotaCreditoRegistro, NotaDebitoRegistro,
    NuevaNotaCredito, NuevaNotaDebito, RepositorioFacturas, RepositorioFacturasPostgres,
    RepositorioNotasCredito, RepositorioNotasCreditoPostgres, RepositorioNotasDebito,
    RepositorioNotasDebitoPostgres, ResultadoActualizacion, ResultadoActualizacionNotaCredito,
    ResultadoActualizacionNotaDebito, ResultadoCrearNotaCredito, ResultadoCrearNotaDebito,
    ResultadoEdicion, ResultadoEdicionNotaCredito, ResultadoEdicionNotaDebito, ResultadoReserva,
    ResultadoReservaNotaCredito, ResultadoReservaNotaDebito, ResumenNotasCreditoFactura,
    ResumenNotasDebitoFactura,
};
use coral_infra::membresias::{PostgresRepositorioMembresias, RepositorioMembresias};
use coral_infra::pruebas::preparar_pool_app as preparar_pool_app_pruebas;
pub use coral_infra::pruebas::url_base_de_pruebas;
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};
use serde::Serialize;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

pub const ISSUER_PRUEBA: &str = "https://auth.coral.test/auth/v1";
pub const AUDIENCE_PRUEBA: &str = "authenticated";
pub const KID_PRUEBA: &str = "test-ec-1";
pub const ORIGEN_PERMITIDO: &str = "https://app.coral.test";
struct ProveedorJwksFijo {
    jwks: JwkSet,
}

#[async_trait]
impl ProveedorJwks for ProveedorJwksFijo {
    async fn descargar_jwks(&self) -> Result<JwkSet, AuthError> {
        Ok(self.jwks.clone())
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

pub fn ahora_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("reloj valido")
        .as_secs()
}

pub fn crear_verificador_y_clave() -> (VerificadorJwt, EncodingKey) {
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

pub fn firmar_token(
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

pub async fn preparar_pool_app(admin_pool: &PgPool, database_url: &str) -> PgPool {
    preparar_pool_app_pruebas(admin_pool, database_url).await
}

pub fn estado_con_postgres(
    verificador: VerificadorJwt,
    pool: PgPool,
    fabrica: Arc<FabricaProveedorFalsa>,
) -> AppState {
    AppState {
        verificador_jwt: verificador,
        membresias: Arc::new(PostgresRepositorioMembresias::nuevo(pool.clone())),
        facturas: Arc::new(RepositorioFacturasPostgres::nuevo(pool.clone())),
        notas_credito: Arc::new(RepositorioNotasCreditoPostgres::nuevo(pool.clone())),
        notas_debito: Arc::new(RepositorioNotasDebitoPostgres::nuevo(pool.clone())),
        fabrica_proveedor: fabrica,
        configuracion_emision: Arc::new(PostgresRepositorioConfiguracionEmision::nuevo(pool)),
        administracion: None,
        espera_liberacion: coral_api::app::ESPERA_LIBERACION,
    }
}

pub fn estado_falso_membresias(
    verificador: VerificadorJwt,
    datos: HashMap<Uuid, Vec<MembresiaEmpresa>>,
) -> AppState {
    struct MembresiasMapa {
        datos: HashMap<Uuid, Vec<MembresiaEmpresa>>,
    }
    #[async_trait]
    impl RepositorioMembresias for MembresiasMapa {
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
        ) -> Result<Option<RolEmpresa>, InfraError> {
            let rol = self
                .datos
                .get(&usuario_id)
                .and_then(|m| m.iter().find(|x| x.empresa.id == empresa_id).map(|x| x.rol));
            Ok(rol)
        }
    }
    struct FacturasVacio;
    #[async_trait]
    impl RepositorioFacturas for FacturasVacio {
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
            Ok(vec![])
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
            _: DateTime<Utc>,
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
    struct NotasCreditoVacio;
    #[async_trait]
    impl RepositorioNotasCredito for NotasCreditoVacio {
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
            _: DateTime<Utc>,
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
    struct NotasDebitoVacio;
    #[async_trait]
    impl RepositorioNotasDebito for NotasDebitoVacio {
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
            _: DateTime<Utc>,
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
    struct ConfigVacia;
    #[async_trait]
    impl RepositorioConfiguracionEmision for ConfigVacia {
        async fn cargar(
            &self,
            _: Uuid,
            _: Uuid,
        ) -> Result<Option<ConfiguracionEmision>, InfraError> {
            Ok(None)
        }
    }
    AppState {
        verificador_jwt: verificador,
        membresias: Arc::new(MembresiasMapa { datos }),
        facturas: Arc::new(FacturasVacio),
        notas_credito: Arc::new(NotasCreditoVacio),
        notas_debito: Arc::new(NotasDebitoVacio),
        fabrica_proveedor: FabricaProveedorFalsa::nueva(),
        configuracion_emision: Arc::new(ConfigVacia),
        administracion: None,
        espera_liberacion: coral_api::app::ESPERA_LIBERACION,
    }
}

pub async fn servir(
    estado: AppState,
    origenes: Vec<HeaderValue>,
) -> (String, tokio::task::JoinHandle<()>) {
    let app = construir_router(estado, origenes);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let base = format!("http://{}", listener.local_addr().unwrap());
    let servidor = tokio::spawn(async move {
        axum::serve(listener, app).await.expect("serve");
    });
    (base, servidor)
}

pub async fn insertar_empresa(
    pool: &PgPool,
    empresa_id: Uuid,
    nit: &str,
    usuario_id: Uuid,
    rol: &str,
) {
    use coral_domain::ContextoTenant;
    use coral_infra::db::iniciar_tx_tenant;
    let mut tx = iniciar_tx_tenant(pool, ContextoTenant::solo_empresa(empresa_id))
        .await
        .expect("tx");
    sqlx::query(
        "INSERT INTO empresas (id, nit, dv, razon_social, ambiente) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(empresa_id)
    .bind(nit)
    .bind("7")
    .bind("Empresa API Prueba")
    .bind(Ambiente::Habilitacion.como_db())
    .execute(&mut *tx)
    .await
    .expect("empresa");
    sqlx::query("INSERT INTO usuarios_empresa (empresa_id, usuario_id, rol) VALUES ($1, $2, $3)")
        .bind(empresa_id)
        .bind(usuario_id)
        .bind(rol)
        .execute(&mut *tx)
        .await
        .expect("membresia");
    tx.commit().await.expect("commit");
}

pub fn borrador_ejemplo(cantidad: &str, precio: &str, impuesto: &str) -> serde_json::Value {
    json!({
        "issue_date": "2026-10-27",
        "due_date": null,
        "currency": "COP",
        "payment_form": "cash",
        "payment_method": "cash",
        "customer": {
            "document_type": "NIT",
            "document_number": "900111222",
            "name": "Cliente Prueba",
            "email": "c@example.com",
            "address": "Calle 1",
            "city": "149",
            "phone": "300",
            "dv": "7",
            "type_organization": "company"
        },
        "items": [{
            "description": "Item",
            "quantity": cantidad,
            "unit_price": precio,
            "discount_percent": "0",
            "tax_percent": impuesto
        }],
        "notes": ""
    })
}

pub const CUERPO_NO_ENCONTRADO: &str = r#"{"code":"not_found","detail":"No encontrado."}"#;
