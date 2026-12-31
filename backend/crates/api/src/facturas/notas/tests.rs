use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, NaiveDate, Utc};
use coral_domain::facturas::{
    Borrador, ClienteBorrador, EstadoFactura, FormaPago, ItemBorrador, IvaSolicitado, MetodoPago,
    ReferenciaFacturaAutorizada, TarifaIva, TipoOrganizacion, Totales,
};
use coral_domain::{Ambiente, Empresa, MembresiaEmpresa, RolEmpresa};
use coral_infra::configuracion_emision::{
    ConfiguracionEmision, RepositorioConfiguracionEmision, ResolucionEmpresa,
};
use coral_infra::error::InfraError;
use coral_infra::facturacion::{
    ConsultaEstadoInterno, ConsultaUltimoDocumento, ConsultasProveedor, DatosAutorizacion,
    DescargaDocumentos, Documento, EmisionPreparada, EmisorDocumentos, ErrorProveedor,
    EstadoDianDocumento, EstadoInternoDocumento, EstadoRemoto, FabricaProveedor, FiltroHistorial,
    MotivoCorreccion, OpcionesDescarga, PaginaHistorial, ProveedorFacturacion, ReferenciaDocumento,
    RegimenContable, ResultadoEmision, ResultadoReenvioCorreo, SolicitudEmision,
    SolicitudEmisionNotaCredito, SolicitudEmisionNotaDebito, TipoDocumento, TokenCandidato,
    UltimoDocumentoValido,
};
use coral_infra::facturas::notas::{
    NotaRegistro, ResultadoCrearNota, ResultadoEdicionNota, ResumenNotasFactura, TipoNota,
};
use coral_infra::facturas::{
    ActualizacionEmision, FacturaRegistro, IntentoVigente, NotaCreditoRegistro, NotaDebitoRegistro,
    NuevaNotaCredito, NuevaNotaDebito, RepositorioFacturas, RepositorioNotasCredito,
    RepositorioNotasDebito, ResultadoActualizacion, ResultadoActualizacionNotaCredito,
    ResultadoActualizacionNotaDebito, ResultadoCrearNotaCredito, ResultadoCrearNotaDebito,
    ResultadoEdicion, ResultadoEdicionNotaCredito, ResultadoEdicionNotaDebito, ResultadoReserva,
    ResultadoReservaNotaCredito, ResultadoReservaNotaDebito, ResumenNotasCreditoFactura,
    ResumenNotasDebitoFactura,
};
use coral_infra::membresias::RepositorioMembresias;
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

use crate::app::{construir_router, AppState};
use crate::auth::{AuthError, ProveedorJwks, VerificadorJwt};

use super::super::errores::{CodigoError, ErrorApi};
use super::borradores::{mapear_creacion, mapear_edicion};
use super::conciliacion::detalle_evento_pendiente_nota;
use super::liberacion::validar_motivo;
use super::respuestas::{respuesta_lista_notas, respuesta_nota};
use super::ConfigNota;

const ISSUER_PRUEBA: &str = "https://auth.coral.test/auth/v1";
const AUDIENCE_PRUEBA: &str = "authenticated";
const KID_PRUEBA: &str = "test-notas-ec-1";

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

fn firmar_token(clave: &EncodingKey, usuario_id: Uuid) -> String {
    let mut header = Header::new(Algorithm::ES256);
    header.kid = Some(KID_PRUEBA.to_owned());
    let sub = usuario_id.to_string();
    let exp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("reloj")
        .as_secs()
        + 3600;
    let claims = ClaimsPrueba {
        sub: &sub,
        email: Some("operador@coral.test"),
        iss: ISSUER_PRUEBA,
        aud: AUDIENCE_PRUEBA,
        exp,
    };
    encode(&header, &claims, clave).expect("firmar")
}

async fn leer_respuesta(respuesta: Response) -> (StatusCode, Value) {
    let status = respuesta.status();
    let bytes = to_bytes(respuesta.into_body(), usize::MAX)
        .await
        .expect("leer cuerpo");
    let cuerpo: Value = serde_json::from_slice(&bytes).expect("json valido");
    (status, cuerpo)
}

fn borrador_valido() -> Borrador {
    Borrador {
        issue_date: "2026-03-15".to_owned(),
        due_date: Some("2026-04-15".to_owned()),
        currency: "COP".to_owned(),
        payment_form: FormaPago::Cash,
        payment_method: MetodoPago::Cash,
        customer: ClienteBorrador {
            document_type: "NIT".to_owned(),
            document_number: "900123456".to_owned(),
            name: "Cliente Ficticio SAS".to_owned(),
            email: "cliente@ejemplo.test".to_owned(),
            address: "Calle 10 # 20-30".to_owned(),
            city: "Bogota".to_owned(),
            phone: "3001234567".to_owned(),
            dv: "7".to_owned(),
            type_organization: TipoOrganizacion::Company,
        },
        items: vec![ItemBorrador {
            description: "Servicio de consultoria".to_owned(),
            quantity: "1".to_owned(),
            unit_price: "100000".to_owned(),
            discount_percent: "0".to_owned(),
            tax_percent: IvaSolicitado::Permitido(TarifaIva::Diecinueve),
        }],
        notes: "Ajuste de prueba".to_owned(),
    }
}

fn totales_prueba(total: i64) -> Totales {
    Totales {
        subtotal: Decimal::from(total),
        descuento: Decimal::ZERO,
        impuesto: Decimal::ZERO,
        total: Decimal::from(total),
    }
}

fn fecha_fija() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-03-15T12:00:00Z")
        .expect("fecha valida")
        .with_timezone(&Utc)
}

fn nota_registro_prueba(
    empresa_id: Uuid,
    factura_id: Uuid,
    nota_id: Uuid,
    estado: EstadoFactura,
) -> NotaRegistro {
    let ahora = fecha_fija();
    NotaRegistro {
        id: nota_id,
        empresa_id,
        factura_id,
        estado,
        motivo_correccion_id: "2".to_owned(),
        observaciones: Some("Observacion de prueba".to_owned()),
        borrador: borrador_valido(),
        totales: totales_prueba(119000),
        clave_idempotencia: None,
        contenido_bloqueado: false,
        intento_actual: 1,
        referencia_proveedor: None,
        numero_proveedor: None,
        envio_proveedor_uuid: None,
        mensaje_proveedor: None,
        codigo_resultado: None,
        errores_validacion: vec!["Error de validacion DIAN".to_owned()],
        tiene_pdf: false,
        tiene_xml: false,
        emitida_en: None,
        created_by: Uuid::new_v4(),
        created_at: ahora,
        updated_at: ahora,
    }
}

fn nota_credito_desde_registro(nota: &NotaRegistro) -> NotaCreditoRegistro {
    NotaCreditoRegistro {
        id: nota.id,
        empresa_id: nota.empresa_id,
        factura_id: nota.factura_id,
        estado: nota.estado,
        motivo_correccion_id: nota.motivo_correccion_id.clone(),
        observaciones: nota.observaciones.clone(),
        borrador: nota.borrador.clone(),
        totales: nota.totales.clone(),
        clave_idempotencia: nota.clave_idempotencia.clone(),
        contenido_bloqueado: nota.contenido_bloqueado,
        intento_actual: nota.intento_actual,
        referencia_proveedor: nota.referencia_proveedor.clone(),
        numero_proveedor: nota.numero_proveedor.clone(),
        envio_proveedor_uuid: nota.envio_proveedor_uuid.clone(),
        mensaje_proveedor: nota.mensaje_proveedor.clone(),
        codigo_resultado: nota.codigo_resultado.clone(),
        errores_validacion: nota.errores_validacion.clone(),
        tiene_pdf: nota.tiene_pdf,
        tiene_xml: nota.tiene_xml,
        emitida_en: nota.emitida_en,
        created_by: nota.created_by,
        created_at: nota.created_at,
        updated_at: nota.updated_at,
    }
}

fn nota_debito_desde_registro(nota: &NotaRegistro) -> NotaDebitoRegistro {
    NotaDebitoRegistro {
        id: nota.id,
        empresa_id: nota.empresa_id,
        factura_id: nota.factura_id,
        estado: nota.estado,
        motivo_correccion_id: nota.motivo_correccion_id.clone(),
        observaciones: nota.observaciones.clone(),
        borrador: nota.borrador.clone(),
        totales: nota.totales.clone(),
        clave_idempotencia: nota.clave_idempotencia.clone(),
        contenido_bloqueado: nota.contenido_bloqueado,
        intento_actual: nota.intento_actual,
        referencia_proveedor: nota.referencia_proveedor.clone(),
        numero_proveedor: nota.numero_proveedor.clone(),
        envio_proveedor_uuid: nota.envio_proveedor_uuid.clone(),
        mensaje_proveedor: nota.mensaje_proveedor.clone(),
        codigo_resultado: nota.codigo_resultado.clone(),
        errores_validacion: nota.errores_validacion.clone(),
        tiene_pdf: nota.tiene_pdf,
        tiene_xml: nota.tiene_xml,
        emitida_en: nota.emitida_en,
        created_by: nota.created_by,
        created_at: nota.created_at,
        updated_at: nota.updated_at,
    }
}

fn factura_autorizada_prueba(empresa_id: Uuid, factura_id: Uuid) -> FacturaRegistro {
    let ahora = fecha_fija();
    FacturaRegistro {
        id: factura_id,
        empresa_id,
        estado: EstadoFactura::Authorized,
        numero: Some("SETT100".to_owned()),
        payload: borrador_valido(),
        totales: totales_prueba(500000),
        clave_idempotencia: Some("clave-fev".to_owned()),
        referencia_proveedor: Some("prov-fev-uuid".to_owned()),
        cufe: Some("cufe-fev-0001".to_owned()),
        mensaje_proveedor: None,
        tiene_pdf: true,
        tiene_xml: true,
        created_at: ahora,
        updated_at: ahora,
        created_by: Uuid::new_v4(),
        contenido_bloqueado: false,
        codigo_resultado: None,
        errores_validacion: Vec::new(),
    }
}

fn solicitud_nota_json_valido() -> Value {
    json!({
        "correction_reason_id": "2",
        "observations": "Ajuste parcial de prueba",
        "payload": borrador_valido()
    })
}

fn config_emision_habilitacion(empresa_id: Uuid) -> ConfiguracionEmision {
    let resolucion = ResolucionEmpresa {
        numero: "18760000001".to_owned(),
        prefijo: "SETT".to_owned(),
        rango_desde: 1,
        rango_hasta: 5000,
        fecha_desde: NaiveDate::from_ymd_opt(2025, 1, 1).expect("fecha"),
        fecha_hasta: NaiveDate::from_ymd_opt(2027, 12, 31).expect("fecha"),
    };
    ConfiguracionEmision {
        empresa_id,
        nit: "900123456".to_owned(),
        dv: "7".to_owned(),
        razon_social: "Empresa Demo SAS".to_owned(),
        ambiente: Ambiente::Habilitacion,
        matias_client_uuid: None,
        resolucion: Some(resolucion),
        resolucion_nota_credito: None,
        resolucion_nota_debito: None,
        tiene_token_matias: true,
        modo_casa_software: false,
        casa_software_disponible: false,
    }
}

struct MembresiasFalsas {
    roles: HashMap<(Uuid, Uuid), RolEmpresa>,
}

impl MembresiasFalsas {
    fn con_rol(usuario_id: Uuid, empresa_id: Uuid, rol: RolEmpresa) -> Arc<Self> {
        let mut roles = HashMap::new();
        roles.insert((usuario_id, empresa_id), rol);
        Arc::new(Self { roles })
    }
}

#[async_trait]
impl RepositorioMembresias for MembresiasFalsas {
    async fn listar_por_usuario(
        &self,
        usuario_id: Uuid,
    ) -> Result<Vec<MembresiaEmpresa>, InfraError> {
        let lista = self
            .roles
            .iter()
            .filter(|((uid, _), _)| *uid == usuario_id)
            .map(|((_, empresa_id), rol)| MembresiaEmpresa {
                empresa: Empresa {
                    id: *empresa_id,
                    nit: "900123456".to_owned(),
                    dv: "7".to_owned(),
                    razon_social: "Empresa Demo SAS".to_owned(),
                    ambiente: Ambiente::Habilitacion,
                },
                rol: *rol,
            })
            .collect();
        Ok(lista)
    }

    async fn rol_en_empresa(
        &self,
        usuario_id: Uuid,
        empresa_id: Uuid,
    ) -> Result<Option<RolEmpresa>, InfraError> {
        Ok(self.roles.get(&(usuario_id, empresa_id)).copied())
    }
}

struct ConfigEmisionFalsa {
    config: Option<ConfiguracionEmision>,
}

#[async_trait]
impl RepositorioConfiguracionEmision for ConfigEmisionFalsa {
    async fn cargar(&self, _: Uuid, _: Uuid) -> Result<Option<ConfiguracionEmision>, InfraError> {
        Ok(self.config.clone())
    }
}

struct FacturasFalsas {
    factura: Option<FacturaRegistro>,
}

#[async_trait]
impl RepositorioFacturas for FacturasFalsas {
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
        id: Uuid,
    ) -> Result<Option<FacturaRegistro>, InfraError> {
        Ok(self.factura.clone().filter(|f| f.id == id))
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
        Ok(())
    }

    async fn clave_ya_usada(&self, _: Uuid, _: Uuid, _: Uuid, _: &str) -> Result<bool, InfraError> {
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

struct ProveedorFalso {
    estado_remoto: EstadoRemoto,
    resultado_emision: ResultadoEmision,
}

impl Default for ProveedorFalso {
    fn default() -> Self {
        Self {
            estado_remoto: EstadoRemoto::NoEncontrada,
            resultado_emision: ResultadoEmision::Autorizada(DatosAutorizacion {
                numero: Some("NC-1".to_owned()),
                cufe: Some("cude-autorizado-001".to_owned()),
                referencia_proveedor: Some("envio-uuid-001".to_owned()),
                tiene_pdf: true,
                tiene_xml: true,
                impuestos_reportados_vacios: false,
            }),
        }
    }
}

#[async_trait]
impl EmisorDocumentos for ProveedorFalso {
    async fn preparar_emision(
        &self,
        _: &SolicitudEmision,
    ) -> Result<EmisionPreparada, ErrorProveedor> {
        Err(ErrorProveedor::NoDisponible)
    }

    async fn preparar_emision_nota_credito(
        &self,
        solicitud: &SolicitudEmisionNotaCredito,
    ) -> Result<EmisionPreparada, ErrorProveedor> {
        Ok(EmisionPreparada::para_pruebas_nota_credito(
            solicitud.nota_credito_id,
            solicitud.empresa_id,
            solicitud.totales.impuesto,
        ))
    }

    async fn preparar_emision_nota_debito(
        &self,
        solicitud: &SolicitudEmisionNotaDebito,
    ) -> Result<EmisionPreparada, ErrorProveedor> {
        Ok(EmisionPreparada::para_pruebas_nota_debito(
            solicitud.nota_debito_id,
            solicitud.empresa_id,
            solicitud.totales.impuesto,
        ))
    }

    async fn emitir(&self, _: &EmisionPreparada) -> ResultadoEmision {
        self.resultado_emision.clone()
    }
}

#[async_trait]
impl ConsultasProveedor for ProveedorFalso {
    async fn consultar_estado(
        &self,
        _: &ReferenciaDocumento,
    ) -> Result<EstadoRemoto, ErrorProveedor> {
        Ok(self.estado_remoto.clone())
    }

    async fn consultar_estado_interno(
        &self,
        _: &ConsultaEstadoInterno,
    ) -> Result<Option<EstadoInternoDocumento>, ErrorProveedor> {
        Ok(None)
    }

    async fn consultar_estado_dian(
        &self,
        _: &str,
    ) -> Result<Option<EstadoDianDocumento>, ErrorProveedor> {
        Ok(None)
    }

    async fn consultar_ultimo_documento(
        &self,
        _: &ConsultaUltimoDocumento,
    ) -> Result<Option<UltimoDocumentoValido>, ErrorProveedor> {
        Ok(None)
    }

    async fn historial(&self, filtro: &FiltroHistorial) -> Result<PaginaHistorial, ErrorProveedor> {
        Ok(PaginaHistorial {
            items: Vec::new(),
            page: filtro.page,
            limit: filtro.limit,
            total: 0,
        })
    }

    async fn consultar_motivos_correccion(
        &self,
        _: Option<i64>,
    ) -> Result<Vec<MotivoCorreccion>, ErrorProveedor> {
        Ok(Vec::new())
    }

    async fn nit_titular(&self) -> Result<String, ErrorProveedor> {
        Ok("900123456".to_owned())
    }
}

#[async_trait]
impl DescargaDocumentos for ProveedorFalso {
    async fn descargar_documento(
        &self,
        _: &ReferenciaDocumento,
        _: TipoDocumento,
        _: OpcionesDescarga,
    ) -> Result<Option<Documento>, ErrorProveedor> {
        Ok(None)
    }

    async fn reenviar_correo(
        &self,
        _: &str,
        _: &[String],
    ) -> Result<Option<ResultadoReenvioCorreo>, ErrorProveedor> {
        Ok(None)
    }
}

struct FabricaProveedorFalsa {
    proveedor: Arc<dyn ProveedorFacturacion>,
}

impl Default for FabricaProveedorFalsa {
    fn default() -> Self {
        Self {
            proveedor: Arc::new(ProveedorFalso::default()),
        }
    }
}

#[async_trait]
impl FabricaProveedor for FabricaProveedorFalsa {
    async fn para_empresa(
        &self,
        _: Uuid,
        _: Uuid,
    ) -> Result<Arc<dyn ProveedorFacturacion>, ErrorProveedor> {
        Ok(self.proveedor.clone())
    }

    async fn para_token(
        &self,
        _: TokenCandidato<'_>,
    ) -> Result<Arc<dyn ProveedorFacturacion>, ErrorProveedor> {
        Ok(self.proveedor.clone())
    }

    async fn consultar_regimenes_contables(
        &self,
        _: Ambiente,
    ) -> Result<Vec<RegimenContable>, ErrorProveedor> {
        Err(ErrorProveedor::NoDisponible)
    }
}

#[derive(Default)]
struct RepoNotasCreditoFalso {
    resumen: Option<ResumenNotasCreditoFactura>,
    crear: Option<ResultadoCrearNotaCredito>,
    obtener: Option<NotaCreditoRegistro>,
    reservar: Option<ResultadoReservaNotaCredito>,
    actualizar: Option<ResultadoActualizacionNotaCredito>,
    intento: Option<IntentoVigente>,
    liberar: Option<ResultadoActualizacionNotaCredito>,
    eventos: Arc<Mutex<Vec<(String, String)>>>,
}

#[async_trait]
impl RepositorioNotasCredito for RepoNotasCreditoFalso {
    async fn listar_por_factura(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
    ) -> Result<Option<ResumenNotasCreditoFactura>, InfraError> {
        Ok(self.resumen.clone())
    }

    async fn crear_borrador(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
        _: &NuevaNotaCredito,
    ) -> Result<ResultadoCrearNotaCredito, InfraError> {
        Ok(self
            .crear
            .clone()
            .unwrap_or(ResultadoCrearNotaCredito::FacturaNoEncontrada))
    }

    async fn obtener(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
    ) -> Result<Option<NotaCreditoRegistro>, InfraError> {
        Ok(self.obtener.clone())
    }

    async fn reemplazar_borrador(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
        _: &NuevaNotaCredito,
    ) -> Result<ResultadoEdicionNotaCredito, InfraError> {
        Ok(ResultadoEdicionNotaCredito::NoEncontrada)
    }

    async fn reservar_emision(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
        _: &str,
        _: DateTime<Utc>,
    ) -> Result<ResultadoReservaNotaCredito, InfraError> {
        Ok(self
            .reservar
            .clone()
            .unwrap_or(ResultadoReservaNotaCredito::NoEncontrada))
    }

    async fn registrar_resultado_emision(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
        _: &ActualizacionEmision,
    ) -> Result<ResultadoActualizacionNotaCredito, InfraError> {
        Ok(self
            .actualizar
            .clone()
            .unwrap_or(ResultadoActualizacionNotaCredito::NoEncontrada))
    }

    async fn registrar_evento(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
        evento: &str,
        detalle: &str,
    ) -> Result<(), InfraError> {
        self.eventos
            .lock()
            .expect("lock")
            .push((evento.to_owned(), detalle.to_owned()));
        Ok(())
    }

    async fn clave_ya_usada(&self, _: Uuid, _: Uuid, _: Uuid, _: &str) -> Result<bool, InfraError> {
        Ok(false)
    }

    async fn intento_vigente(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
    ) -> Result<Option<IntentoVigente>, InfraError> {
        Ok(self.intento)
    }

    async fn liberar_por_administrador(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
        _: Option<&str>,
        _: &str,
    ) -> Result<ResultadoActualizacionNotaCredito, InfraError> {
        Ok(self
            .liberar
            .clone()
            .unwrap_or(ResultadoActualizacionNotaCredito::NoEncontrada))
    }
}

#[derive(Default)]
struct RepoNotasDebitoFalso {
    resumen: Option<ResumenNotasDebitoFactura>,
    crear: Option<ResultadoCrearNotaDebito>,
    obtener: Option<NotaDebitoRegistro>,
    reservar: Option<ResultadoReservaNotaDebito>,
    actualizar: Option<ResultadoActualizacionNotaDebito>,
    intento: Option<IntentoVigente>,
    liberar: Option<ResultadoActualizacionNotaDebito>,
    eventos: Arc<Mutex<Vec<(String, String)>>>,
}

#[async_trait]
impl RepositorioNotasDebito for RepoNotasDebitoFalso {
    async fn listar_por_factura(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
    ) -> Result<Option<ResumenNotasDebitoFactura>, InfraError> {
        Ok(self.resumen.clone())
    }

    async fn crear_borrador(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
        _: &NuevaNotaDebito,
    ) -> Result<ResultadoCrearNotaDebito, InfraError> {
        Ok(self
            .crear
            .clone()
            .unwrap_or(ResultadoCrearNotaDebito::FacturaNoEncontrada))
    }

    async fn obtener(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
    ) -> Result<Option<NotaDebitoRegistro>, InfraError> {
        Ok(self.obtener.clone())
    }

    async fn reemplazar_borrador(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
        _: &NuevaNotaDebito,
    ) -> Result<ResultadoEdicionNotaDebito, InfraError> {
        Ok(ResultadoEdicionNotaDebito::NoEncontrada)
    }

    async fn reservar_emision(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
        _: &str,
        _: DateTime<Utc>,
    ) -> Result<ResultadoReservaNotaDebito, InfraError> {
        Ok(self
            .reservar
            .clone()
            .unwrap_or(ResultadoReservaNotaDebito::NoEncontrada))
    }

    async fn registrar_resultado_emision(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
        _: &ActualizacionEmision,
    ) -> Result<ResultadoActualizacionNotaDebito, InfraError> {
        Ok(self
            .actualizar
            .clone()
            .unwrap_or(ResultadoActualizacionNotaDebito::NoEncontrada))
    }

    async fn registrar_evento(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
        evento: &str,
        detalle: &str,
    ) -> Result<(), InfraError> {
        self.eventos
            .lock()
            .expect("lock")
            .push((evento.to_owned(), detalle.to_owned()));
        Ok(())
    }

    async fn clave_ya_usada(&self, _: Uuid, _: Uuid, _: Uuid, _: &str) -> Result<bool, InfraError> {
        Ok(false)
    }

    async fn intento_vigente(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
    ) -> Result<Option<IntentoVigente>, InfraError> {
        Ok(self.intento)
    }

    async fn liberar_por_administrador(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
        _: Option<&str>,
        _: &str,
    ) -> Result<ResultadoActualizacionNotaDebito, InfraError> {
        Ok(self
            .liberar
            .clone()
            .unwrap_or(ResultadoActualizacionNotaDebito::NoEncontrada))
    }
}

fn construir_app(
    verificador: VerificadorJwt,
    membresias: Arc<dyn RepositorioMembresias>,
    facturas: Arc<dyn RepositorioFacturas>,
    notas_credito: Arc<dyn RepositorioNotasCredito>,
    notas_debito: Arc<dyn RepositorioNotasDebito>,
    configuracion_emision: Arc<dyn RepositorioConfiguracionEmision>,
    espera_liberacion: Duration,
) -> axum::Router {
    let estado = AppState {
        verificador_jwt: verificador,
        membresias,
        facturas,
        notas_credito,
        notas_debito,
        fabrica_proveedor: Arc::new(FabricaProveedorFalsa::default()),
        configuracion_emision,
        administracion: None,
        espera_liberacion,
    };
    construir_router(estado, Vec::new())
}

#[test]
fn config_nota_distingue_operaciones_codigos_y_mensajes_entre_credito_y_debito() {
    let nc = ConfigNota::para(TipoNota::Credito);
    let nd = ConfigNota::para(TipoNota::Debito);

    assert_eq!(nc.operacion_listar, "listar_notas_credito");
    assert_eq!(nd.operacion_listar, "listar_notas_debito");
    assert_eq!(nc.operacion_crear, "crear_nota_credito");
    assert_eq!(nd.operacion_crear, "crear_nota_debito");
    assert_eq!(nc.operacion_emitir, "emitir_nota_credito");
    assert_eq!(nd.operacion_emitir, "emitir_nota_debito");
    assert_eq!(nc.operacion_conciliar, "conciliar_nota_credito");
    assert_eq!(nd.operacion_conciliar, "conciliar_nota_debito");
    assert_eq!(nc.operacion_liberar, "liberar_nota_credito");
    assert_eq!(nd.operacion_liberar, "liberar_nota_debito");

    assert_eq!(nc.codigo_no_emitible, CodigoError::CreditNoteNotIssuable);
    assert_eq!(nd.codigo_no_emitible, CodigoError::DebitNoteNotIssuable);
    assert_eq!(nc.codigo_desactualizada, CodigoError::CreditNoteOutdated);
    assert_eq!(nd.codigo_desactualizada, CodigoError::DebitNoteOutdated);
    assert_eq!(
        nc.codigo_estado_cambiado,
        CodigoError::CreditNoteStateChanged
    );
    assert_eq!(
        nd.codigo_estado_cambiado,
        CodigoError::DebitNoteStateChanged
    );

    assert!(nc.detalle_total_no_positivo.contains("nota crédito"));
    assert!(nd.detalle_total_no_positivo.contains("nota débito"));
    assert!(nc.detalle_contenido_bloqueado.contains("nota crédito"));
    assert!(nd.detalle_contenido_bloqueado.contains("nota débito"));
    assert!(nc.detalle_nota_desactualizada.contains("nota crédito"));
    assert!(nd.detalle_nota_desactualizada.contains("nota débito"));
    assert!(nc.detalle_estado_cambiado.contains("nota crédito"));
    assert!(nd.detalle_estado_cambiado.contains("nota débito"));
    assert!(nc.mensaje_no_registrada.contains("nota crédito"));
    assert!(nd.mensaje_no_registrada.contains("nota débito"));
}

#[test]
fn detalle_evento_pendiente_nota_usa_clave_dian_como_cude_y_no_filtra_envio_uuid() {
    let mut actualizacion = ActualizacionEmision::nueva(
        EstadoFactura::Authorized,
        "emision_autorizada",
        "autorizada fuera de ventana",
    );
    actualizacion.clave_documento_dian = Some("cude-real-987654".to_owned());
    actualizacion.envio_proveedor_uuid = Some("uuid-envio-interno-secreto".to_owned());
    actualizacion.numero = Some("NC-42".to_owned());

    let detalle = detalle_evento_pendiente_nota(&actualizacion);
    assert_eq!(
        detalle,
        "autorizada fuera de ventana; cude=cude-real-987654; numero=NC-42"
    );
    assert!(!detalle.contains("uuid-envio-interno-secreto"));

    let mut solo_envio = ActualizacionEmision::nueva(
        EstadoFactura::Unknown,
        "emision_desconocida",
        "sin clave dian",
    );
    solo_envio.envio_proveedor_uuid = Some("uuid-envio-solo".to_owned());
    let detalle_sin_cude = detalle_evento_pendiente_nota(&solo_envio);
    assert_eq!(detalle_sin_cude, "sin clave dian");
    assert!(!detalle_sin_cude.contains("uuid-envio-solo"));
}

#[tokio::test]
async fn respuesta_lista_notas_emite_esquemas_distintos_para_credito_y_debito() {
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let nota = nota_registro_prueba(empresa_id, factura_id, Uuid::new_v4(), EstadoFactura::Draft);

    let resumen_nc = ResumenNotasFactura {
        invoice_total: Decimal::new(50000000, 2),
        acumulado_total: Decimal::new(11900000, 2),
        available_balance: Some(Decimal::new(38100000, 2)),
        items: vec![nota.clone()],
    };
    let (status_nc, json_nc) =
        leer_respuesta(respuesta_lista_notas(TipoNota::Credito, &resumen_nc)).await;
    assert_eq!(status_nc, StatusCode::OK);
    assert_eq!(json_nc["invoice_total"], "500000.00");
    assert_eq!(json_nc["credited_total"], "119000.00");
    assert_eq!(json_nc["available_balance"], "381000.00");
    assert!(json_nc.get("debited_total").is_none());
    assert_eq!(json_nc["items"].as_array().expect("items").len(), 1);

    let resumen_nd = ResumenNotasFactura {
        invoice_total: Decimal::new(50000000, 2),
        acumulado_total: Decimal::new(5000000, 2),
        available_balance: None,
        items: vec![nota],
    };
    let (status_nd, json_nd) =
        leer_respuesta(respuesta_lista_notas(TipoNota::Debito, &resumen_nd)).await;
    assert_eq!(status_nd, StatusCode::OK);
    assert_eq!(json_nd["invoice_total"], "500000.00");
    assert_eq!(json_nd["debited_total"], "50000.00");
    assert!(json_nd.get("credited_total").is_none());
    assert!(json_nd.get("available_balance").is_none());
    assert_eq!(json_nd["items"].as_array().expect("items").len(), 1);
}

#[tokio::test]
async fn respuesta_nota_oculta_validation_errors_salvo_en_estado_validation_error() {
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let nota_id = Uuid::new_v4();

    let borrador = nota_registro_prueba(empresa_id, factura_id, nota_id, EstadoFactura::Draft);
    let (_, json_borrador) = leer_respuesta(respuesta_nota(StatusCode::OK, &borrador)).await;
    assert!(json_borrador.get("validation_errors").is_none());

    let rechazada = nota_registro_prueba(
        empresa_id,
        factura_id,
        nota_id,
        EstadoFactura::ValidationError,
    );
    let (_, json_rechazada) = leer_respuesta(respuesta_nota(StatusCode::OK, &rechazada)).await;
    assert_eq!(
        json_rechazada["validation_errors"],
        json!(["Error de validacion DIAN"])
    );
}

#[tokio::test]
async fn mapear_creacion_y_edicion_diferencian_credito_y_debito() {
    let excede_crear_nc = mapear_creacion(
        TipoNota::Credito,
        ResultadoCrearNota::ExcedeSaldoDisponible {
            total_factura: Decimal::from(500000),
            total_acreditado: Decimal::from(400000),
            saldo_disponible: Decimal::from(100000),
        },
    )
    .expect_err("debe fallar");
    let (status, cuerpo) = leer_respuesta(excede_crear_nc.into_response()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(cuerpo["code"], "credit_note_exceeds_balance");

    let excede_crear_nd = mapear_creacion(
        TipoNota::Debito,
        ResultadoCrearNota::ExcedeSaldoDisponible {
            total_factura: Decimal::from(500000),
            total_acreditado: Decimal::ZERO,
            saldo_disponible: Decimal::from(500000),
        },
    )
    .expect_err("debe fallar");
    let (status, cuerpo) = leer_respuesta(excede_crear_nd.into_response()).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(cuerpo["code"], "internal_error");

    for (tipo, texto_esperado) in [
        (TipoNota::Credito, "nota crédito"),
        (TipoNota::Debito, "nota débito"),
    ] {
        let no_autorizada = mapear_creacion(tipo, ResultadoCrearNota::FacturaNoAutorizada)
            .expect_err("debe fallar");
        let (status, cuerpo) = leer_respuesta(no_autorizada.into_response()).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(cuerpo["code"], "invoice_not_authorized");

        let total_invalido =
            mapear_creacion(tipo, ResultadoCrearNota::TotalNoPositivo).expect_err("debe fallar");
        let (status, cuerpo) = leer_respuesta(total_invalido.into_response()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(cuerpo["code"], "validation_failed");
        assert!(cuerpo["detail"][0]["msg"]
            .as_str()
            .expect("msg")
            .contains(texto_esperado));

        let bloqueada = mapear_edicion(tipo, ResultadoEdicionNota::ContenidoBloqueado)
            .expect_err("debe fallar");
        let (status, cuerpo) = leer_respuesta(bloqueada.into_response()).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(cuerpo["code"], "content_locked");
        assert!(cuerpo["detail"]
            .as_str()
            .expect("detail")
            .contains(texto_esperado));

        let no_editable =
            mapear_edicion(tipo, ResultadoEdicionNota::NoEditable).expect_err("debe fallar");
        let (status, cuerpo) = leer_respuesta(no_editable.into_response()).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(cuerpo["code"], "invoice_not_editable");
    }

    let excede_edicion_nc = mapear_edicion(
        TipoNota::Credito,
        ResultadoEdicionNota::ExcedeSaldoDisponible {
            total_factura: Decimal::from(500000),
            total_acreditado: Decimal::from(450000),
            saldo_disponible: Decimal::from(50000),
        },
    )
    .expect_err("debe fallar");
    let (status, cuerpo) = leer_respuesta(excede_edicion_nc.into_response()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(cuerpo["code"], "credit_note_exceeds_balance");

    let excede_edicion_nd = mapear_edicion(
        TipoNota::Debito,
        ResultadoEdicionNota::ExcedeSaldoDisponible {
            total_factura: Decimal::from(500000),
            total_acreditado: Decimal::ZERO,
            saldo_disponible: Decimal::from(500000),
        },
    )
    .expect_err("debe fallar");
    let (status, cuerpo) = leer_respuesta(excede_edicion_nd.into_response()).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(cuerpo["code"], "internal_error");
}

#[test]
fn validar_motivo_acepta_texto_recortado_y_rechaza_corto_control_o_secreto() {
    let ok = validar_motivo("   Envio verificado en portal sin registro   ").expect("valido");
    assert_eq!(ok, "Envio verificado en portal sin registro");

    assert!(matches!(
        validar_motivo("corto"),
        Err(ErrorApi::Validacion(_))
    ));
    assert!(matches!(
        validar_motivo("Motivo con salto\nde linea prohibido"),
        Err(ErrorApi::Validacion(_))
    ));
    assert!(matches!(
        validar_motivo("Se intento con Bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.aaa.bbb"),
        Err(ErrorApi::Validacion(_))
    ));
}

#[tokio::test]
async fn http_get_listar_notas_retorna_esquemas_distintos_para_credito_y_debito() {
    let (verificador, clave) = crear_verificador_y_clave();
    let usuario_id = Uuid::new_v4();
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let token = firmar_token(&clave, usuario_id);

    let nota = nota_registro_prueba(empresa_id, factura_id, Uuid::new_v4(), EstadoFactura::Draft);
    let repo_nc = RepoNotasCreditoFalso {
        resumen: Some(ResumenNotasCreditoFactura {
            invoice_total: Decimal::from(500000),
            credited_total: Decimal::from(119000),
            available_balance: Decimal::from(381000),
            items: vec![nota_credito_desde_registro(&nota)],
        }),
        ..Default::default()
    };
    let repo_nd = RepoNotasDebitoFalso {
        resumen: Some(ResumenNotasDebitoFactura {
            invoice_total: Decimal::from(500000),
            debited_total: Decimal::from(119000),
            items: vec![nota_debito_desde_registro(&nota)],
        }),
        ..Default::default()
    };

    let app = construir_app(
        verificador,
        MembresiasFalsas::con_rol(usuario_id, empresa_id, RolEmpresa::Facturador),
        Arc::new(FacturasFalsas { factura: None }),
        Arc::new(repo_nc),
        Arc::new(repo_nd),
        Arc::new(ConfigEmisionFalsa { config: None }),
        Duration::from_secs(600),
    );

    let resp_nc = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/companies/{empresa_id}/invoices/{factura_id}/credit-notes"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("respuesta");
    let (status_nc, json_nc) = leer_respuesta(resp_nc).await;
    assert_eq!(status_nc, StatusCode::OK);
    assert_eq!(json_nc["invoice_total"], "500000.00");
    assert_eq!(json_nc["credited_total"], "119000.00");
    assert_eq!(json_nc["available_balance"], "381000.00");
    assert!(json_nc.get("debited_total").is_none());

    let resp_nd = app
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/companies/{empresa_id}/invoices/{factura_id}/debit-notes"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("respuesta");
    let (status_nd, json_nd) = leer_respuesta(resp_nd).await;
    assert_eq!(status_nd, StatusCode::OK);
    assert_eq!(json_nd["invoice_total"], "500000.00");
    assert_eq!(json_nd["debited_total"], "119000.00");
    assert!(json_nd.get("credited_total").is_none());
    assert!(json_nd.get("available_balance").is_none());
}

#[tokio::test]
async fn http_post_crear_notas_retorna_409_saldo_en_nc_y_201_en_nd() {
    let (verificador, clave) = crear_verificador_y_clave();
    let usuario_id = Uuid::new_v4();
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let token = firmar_token(&clave, usuario_id);

    let nota_nd =
        nota_registro_prueba(empresa_id, factura_id, Uuid::new_v4(), EstadoFactura::Draft);
    let repo_nc = RepoNotasCreditoFalso {
        crear: Some(ResultadoCrearNotaCredito::ExcedeSaldoDisponible {
            total_factura: Decimal::from(500000),
            total_acreditado: Decimal::from(450000),
            saldo_disponible: Decimal::from(50000),
        }),
        ..Default::default()
    };
    let repo_nd = RepoNotasDebitoFalso {
        crear: Some(ResultadoCrearNotaDebito::Creada(Box::new(
            nota_debito_desde_registro(&nota_nd),
        ))),
        ..Default::default()
    };

    let app = construir_app(
        verificador,
        MembresiasFalsas::con_rol(usuario_id, empresa_id, RolEmpresa::Facturador),
        Arc::new(FacturasFalsas { factura: None }),
        Arc::new(repo_nc),
        Arc::new(repo_nd),
        Arc::new(ConfigEmisionFalsa { config: None }),
        Duration::from_secs(600),
    );

    let cuerpo = serde_json::to_vec(&solicitud_nota_json_valido()).expect("json");
    let resp_nc = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!(
                    "/companies/{empresa_id}/invoices/{factura_id}/credit-notes"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(cuerpo.clone()))
                .expect("request"),
        )
        .await
        .expect("respuesta");
    let (status_nc, json_nc) = leer_respuesta(resp_nc).await;
    assert_eq!(status_nc, StatusCode::CONFLICT);
    assert_eq!(json_nc["code"], "credit_note_exceeds_balance");

    let resp_nd = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!(
                    "/companies/{empresa_id}/invoices/{factura_id}/debit-notes"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(cuerpo))
                .expect("request"),
        )
        .await
        .expect("respuesta");
    let (status_nd, json_nd) = leer_respuesta(resp_nd).await;
    assert_eq!(status_nd, StatusCode::CREATED);
    assert_eq!(json_nd["id"], nota_nd.id.to_string());
    assert_eq!(json_nd["status"], "draft");
}

#[tokio::test]
async fn http_post_precedencia_json_cuerpo_antes_de_ruta_diferida() {
    let (verificador, clave) = crear_verificador_y_clave();
    let usuario_id = Uuid::new_v4();
    let token = firmar_token(&clave, usuario_id);

    let app = construir_app(
        verificador,
        Arc::new(MembresiasFalsas {
            roles: HashMap::new(),
        }),
        Arc::new(FacturasFalsas { factura: None }),
        Arc::new(RepoNotasCreditoFalso::default()),
        Arc::new(RepoNotasDebitoFalso::default()),
        Arc::new(ConfigEmisionFalsa { config: None }),
        Duration::from_secs(600),
    );

    let cuerpo_valido = serde_json::to_vec(&solicitud_nota_json_valido()).expect("json");

    for segmento in ["credit-notes", "debit-notes"] {
        let uri = format!("/companies/no-es-uuid/invoices/no-es-uuid/{segmento}");

        let resp_invalido = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(&uri)
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from("{json-roto"))
                    .expect("request"),
            )
            .await
            .expect("respuesta");
        let (status_invalido, json_invalido) = leer_respuesta(resp_invalido).await;
        assert_eq!(status_invalido, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(json_invalido["code"], "validation_failed");

        let resp_valido = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(&uri)
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(cuerpo_valido.clone()))
                    .expect("request"),
            )
            .await
            .expect("respuesta");
        let (status_valido, json_valido) = leer_respuesta(resp_valido).await;
        assert_eq!(status_valido, StatusCode::NOT_FOUND);
        assert_eq!(json_valido["code"], "not_found");
    }
}

#[tokio::test]
async fn http_post_emitir_sin_clave_idempotencia_retorna_400() {
    let (verificador, clave) = crear_verificador_y_clave();
    let usuario_id = Uuid::new_v4();
    let empresa_id = Uuid::new_v4();
    let nota_id = Uuid::new_v4();
    let token = firmar_token(&clave, usuario_id);

    let app = construir_app(
        verificador,
        MembresiasFalsas::con_rol(usuario_id, empresa_id, RolEmpresa::Facturador),
        Arc::new(FacturasFalsas { factura: None }),
        Arc::new(RepoNotasCreditoFalso::default()),
        Arc::new(RepoNotasDebitoFalso::default()),
        Arc::new(ConfigEmisionFalsa { config: None }),
        Duration::from_secs(600),
    );

    for segmento in ["credit-notes", "debit-notes"] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!(
                        "/companies/{empresa_id}/{segmento}/{nota_id}/issue"
                    ))
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("respuesta");
        let (status, cuerpo) = leer_respuesta(resp).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(cuerpo["code"], "idempotency_key_required");
    }
}

#[tokio::test]
async fn http_post_emitir_desactualizada_y_excede_saldo_retornan_409_especificos() {
    let (verificador, clave) = crear_verificador_y_clave();
    let usuario_id = Uuid::new_v4();
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let nota_nc_id = Uuid::new_v4();
    let nota_nd_id = Uuid::new_v4();
    let token = firmar_token(&clave, usuario_id);

    let nota_nc = nota_registro_prueba(empresa_id, factura_id, nota_nc_id, EstadoFactura::Draft);
    let nota_nd = nota_registro_prueba(empresa_id, factura_id, nota_nd_id, EstadoFactura::Draft);

    let app_desactualizada = construir_app(
        verificador.clone(),
        MembresiasFalsas::con_rol(usuario_id, empresa_id, RolEmpresa::Facturador),
        Arc::new(FacturasFalsas {
            factura: Some(factura_autorizada_prueba(empresa_id, factura_id)),
        }),
        Arc::new(RepoNotasCreditoFalso {
            obtener: Some(nota_credito_desde_registro(&nota_nc)),
            reservar: Some(ResultadoReservaNotaCredito::Desactualizada),
            ..Default::default()
        }),
        Arc::new(RepoNotasDebitoFalso {
            obtener: Some(nota_debito_desde_registro(&nota_nd)),
            reservar: Some(ResultadoReservaNotaDebito::Desactualizada),
            ..Default::default()
        }),
        Arc::new(ConfigEmisionFalsa {
            config: Some(config_emision_habilitacion(empresa_id)),
        }),
        Duration::from_secs(600),
    );

    let resp_nc = app_desactualizada
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!(
                    "/companies/{empresa_id}/credit-notes/{nota_nc_id}/issue"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header("Idempotency-Key", "clave-nc-1")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("respuesta");
    let (status_nc, json_nc) = leer_respuesta(resp_nc).await;
    assert_eq!(status_nc, StatusCode::CONFLICT);
    assert_eq!(json_nc["code"], "credit_note_outdated");

    let resp_nd = app_desactualizada
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!(
                    "/companies/{empresa_id}/debit-notes/{nota_nd_id}/issue"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header("Idempotency-Key", "clave-nd-1")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("respuesta");
    let (status_nd, json_nd) = leer_respuesta(resp_nd).await;
    assert_eq!(status_nd, StatusCode::CONFLICT);
    assert_eq!(json_nd["code"], "debit_note_outdated");

    let app_saldo = construir_app(
        verificador,
        MembresiasFalsas::con_rol(usuario_id, empresa_id, RolEmpresa::Facturador),
        Arc::new(FacturasFalsas {
            factura: Some(factura_autorizada_prueba(empresa_id, factura_id)),
        }),
        Arc::new(RepoNotasCreditoFalso {
            obtener: Some(nota_credito_desde_registro(&nota_nc)),
            reservar: Some(ResultadoReservaNotaCredito::ExcedeSaldoDisponible {
                total_factura: Decimal::from(500000),
                total_acreditado: Decimal::from(450000),
                saldo_disponible: Decimal::from(50000),
            }),
            ..Default::default()
        }),
        Arc::new(RepoNotasDebitoFalso::default()),
        Arc::new(ConfigEmisionFalsa {
            config: Some(config_emision_habilitacion(empresa_id)),
        }),
        Duration::from_secs(600),
    );

    let resp_saldo = app_saldo
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!(
                    "/companies/{empresa_id}/credit-notes/{nota_nc_id}/issue"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header("Idempotency-Key", "clave-nc-saldo")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("respuesta");
    let (status_saldo, json_saldo) = leer_respuesta(resp_saldo).await;
    assert_eq!(status_saldo, StatusCode::CONFLICT);
    assert_eq!(json_saldo["code"], "credit_note_exceeds_balance");
}

#[tokio::test]
async fn http_post_emitir_estado_no_admitido_al_persistir_retorna_409_y_registra_evento() {
    let (verificador, clave) = crear_verificador_y_clave();
    let usuario_id = Uuid::new_v4();
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let nota_nc_id = Uuid::new_v4();
    let nota_nd_id = Uuid::new_v4();
    let token = firmar_token(&clave, usuario_id);

    let nota_nc = nota_registro_prueba(empresa_id, factura_id, nota_nc_id, EstadoFactura::Draft);
    let nota_nd = nota_registro_prueba(empresa_id, factura_id, nota_nd_id, EstadoFactura::Draft);
    let referencia = ReferenciaFacturaAutorizada {
        numero: "SETT100".to_owned(),
        fecha: "2026-03-15".to_owned(),
        cufe: "cufe-fev-0001".to_owned(),
    };

    let eventos_nc = Arc::new(Mutex::new(Vec::new()));
    let eventos_nd = Arc::new(Mutex::new(Vec::new()));

    let app = construir_app(
        verificador,
        MembresiasFalsas::con_rol(usuario_id, empresa_id, RolEmpresa::Facturador),
        Arc::new(FacturasFalsas {
            factura: Some(factura_autorizada_prueba(empresa_id, factura_id)),
        }),
        Arc::new(RepoNotasCreditoFalso {
            obtener: Some(nota_credito_desde_registro(&nota_nc)),
            reservar: Some(ResultadoReservaNotaCredito::Reservada {
                nota: Box::new(nota_credito_desde_registro(&nota_nc)),
                referencia_factura: referencia.clone(),
            }),
            actualizar: Some(ResultadoActualizacionNotaCredito::EstadoNoAdmitido),
            eventos: eventos_nc.clone(),
            ..Default::default()
        }),
        Arc::new(RepoNotasDebitoFalso {
            obtener: Some(nota_debito_desde_registro(&nota_nd)),
            reservar: Some(ResultadoReservaNotaDebito::Reservada {
                nota: Box::new(nota_debito_desde_registro(&nota_nd)),
                referencia_factura: referencia,
            }),
            actualizar: Some(ResultadoActualizacionNotaDebito::EstadoNoAdmitido),
            eventos: eventos_nd.clone(),
            ..Default::default()
        }),
        Arc::new(ConfigEmisionFalsa {
            config: Some(config_emision_habilitacion(empresa_id)),
        }),
        Duration::from_secs(600),
    );

    let resp_nc = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!(
                    "/companies/{empresa_id}/credit-notes/{nota_nc_id}/issue"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header("Idempotency-Key", "clave-nc-estado")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("respuesta");
    let (status_nc, json_nc) = leer_respuesta(resp_nc).await;
    assert_eq!(status_nc, StatusCode::CONFLICT);
    assert_eq!(json_nc["code"], "credit_note_state_changed");
    assert_eq!(eventos_nc.lock().expect("lock").len(), 1);
    assert!(eventos_nc.lock().expect("lock")[0]
        .1
        .contains("cude=cude-autorizado-001"));

    let resp_nd = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!(
                    "/companies/{empresa_id}/debit-notes/{nota_nd_id}/issue"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header("Idempotency-Key", "clave-nd-estado")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("respuesta");
    let (status_nd, json_nd) = leer_respuesta(resp_nd).await;
    assert_eq!(status_nd, StatusCode::CONFLICT);
    assert_eq!(json_nd["code"], "debit_note_state_changed");
    assert_eq!(eventos_nd.lock().expect("lock").len(), 1);
    assert!(eventos_nd.lock().expect("lock")[0]
        .1
        .contains("cude=cude-autorizado-001"));
}

#[tokio::test]
async fn http_post_liberar_valida_rol_espera_y_permite_admin_tras_espera() {
    let (verificador, clave) = crear_verificador_y_clave();
    let operador_id = Uuid::new_v4();
    let admin_id = Uuid::new_v4();
    let empresa_id = Uuid::new_v4();
    let factura_id = Uuid::new_v4();
    let nota_nc_id = Uuid::new_v4();
    let nota_nd_id = Uuid::new_v4();

    let token_operador = firmar_token(&clave, operador_id);
    let token_admin = firmar_token(&clave, admin_id);
    let cuerpo = serde_json::to_vec(&json!({
        "reason": "Envio verificado manualmente sin registro en el proveedor"
    }))
    .expect("json");

    let mut roles = HashMap::new();
    roles.insert((operador_id, empresa_id), RolEmpresa::Facturador);
    roles.insert((admin_id, empresa_id), RolEmpresa::Admin);
    let membresias = Arc::new(MembresiasFalsas { roles });

    let nota_nc_pendiente =
        nota_registro_prueba(empresa_id, factura_id, nota_nc_id, EstadoFactura::Unknown);
    let nota_nd_pendiente =
        nota_registro_prueba(empresa_id, factura_id, nota_nd_id, EstadoFactura::Unknown);

    let mut nota_nc_liberada =
        nota_registro_prueba(empresa_id, factura_id, nota_nc_id, EstadoFactura::Draft);
    nota_nc_liberada.contenido_bloqueado = true;
    let mut nota_nd_liberada =
        nota_registro_prueba(empresa_id, factura_id, nota_nd_id, EstadoFactura::Draft);
    nota_nd_liberada.contenido_bloqueado = true;

    let app_reciente = construir_app(
        verificador.clone(),
        membresias.clone(),
        Arc::new(FacturasFalsas { factura: None }),
        Arc::new(RepoNotasCreditoFalso {
            obtener: Some(nota_credito_desde_registro(&nota_nc_pendiente)),
            intento: Some(IntentoVigente {
                es_reenvio: false,
                antiguedad: Duration::from_secs(60),
            }),
            ..Default::default()
        }),
        Arc::new(RepoNotasDebitoFalso {
            obtener: Some(nota_debito_desde_registro(&nota_nd_pendiente)),
            intento: Some(IntentoVigente {
                es_reenvio: false,
                antiguedad: Duration::from_secs(60),
            }),
            ..Default::default()
        }),
        Arc::new(ConfigEmisionFalsa { config: None }),
        Duration::from_secs(600),
    );

    for (segmento, nota_id) in [("credit-notes", nota_nc_id), ("debit-notes", nota_nd_id)] {
        let uri = format!("/companies/{empresa_id}/{segmento}/{nota_id}/release");

        let resp_operador = app_reciente
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(&uri)
                    .header(header::AUTHORIZATION, format!("Bearer {token_operador}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(cuerpo.clone()))
                    .expect("request"),
            )
            .await
            .expect("respuesta");
        let (status_op, json_op) = leer_respuesta(resp_operador).await;
        assert_eq!(status_op, StatusCode::FORBIDDEN);
        assert_eq!(json_op["code"], "forbidden");

        let resp_reciente = app_reciente
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(&uri)
                    .header(header::AUTHORIZATION, format!("Bearer {token_admin}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(cuerpo.clone()))
                    .expect("request"),
            )
            .await
            .expect("respuesta");
        let (status_rec, json_rec) = leer_respuesta(resp_reciente).await;
        assert_eq!(status_rec, StatusCode::CONFLICT);
        assert_eq!(json_rec["code"], "emission_in_progress");
    }

    let app_lista = construir_app(
        verificador,
        membresias,
        Arc::new(FacturasFalsas { factura: None }),
        Arc::new(RepoNotasCreditoFalso {
            obtener: Some(nota_credito_desde_registro(&nota_nc_pendiente)),
            intento: Some(IntentoVigente {
                es_reenvio: false,
                antiguedad: Duration::from_secs(900),
            }),
            liberar: Some(ResultadoActualizacionNotaCredito::Actualizada(Box::new(
                nota_credito_desde_registro(&nota_nc_liberada),
            ))),
            ..Default::default()
        }),
        Arc::new(RepoNotasDebitoFalso {
            obtener: Some(nota_debito_desde_registro(&nota_nd_pendiente)),
            intento: Some(IntentoVigente {
                es_reenvio: false,
                antiguedad: Duration::from_secs(900),
            }),
            liberar: Some(ResultadoActualizacionNotaDebito::Actualizada(Box::new(
                nota_debito_desde_registro(&nota_nd_liberada),
            ))),
            ..Default::default()
        }),
        Arc::new(ConfigEmisionFalsa { config: None }),
        Duration::from_secs(600),
    );

    for (segmento, nota_id) in [("credit-notes", nota_nc_id), ("debit-notes", nota_nd_id)] {
        let uri = format!("/companies/{empresa_id}/{segmento}/{nota_id}/release");
        let resp_ok = app_lista
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(&uri)
                    .header(header::AUTHORIZATION, format!("Bearer {token_admin}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(cuerpo.clone()))
                    .expect("request"),
            )
            .await
            .expect("respuesta");
        let (status_ok, json_ok) = leer_respuesta(resp_ok).await;
        assert_eq!(status_ok, StatusCode::OK);
        assert_eq!(json_ok["id"], nota_id.to_string());
        assert_eq!(json_ok["status"], "draft");
        assert_eq!(json_ok["content_locked"], true);
    }
}
