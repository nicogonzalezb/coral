mod borradores;
mod liberacion;
mod logs;
mod mapeo;
pub mod notas;
pub mod notas_credito;
pub mod notas_debito;
mod repositorio;
mod reserva;
mod resultado;
mod transacciones;

use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use coral_domain::facturas::{Borrador, EstadoFactura, Totales};
use coral_domain::{ContextoTenant, DomainError};
use serde_json::Value;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::administracion::registrar_liberacion_en_auditoria;
use crate::db::{compartir_bloqueo_de_emision, iniciar_tx_tenant};
use crate::error::InfraError;

use borradores::*;
use liberacion::*;
use logs::*;
use mapeo::*;
pub use notas_credito::{
    NotaCreditoRegistro, NuevaNotaCredito, RepositorioNotasCredito,
    RepositorioNotasCreditoPostgres, ResultadoActualizacionNotaCredito, ResultadoCrearNotaCredito,
    ResultadoEdicionNotaCredito, ResultadoReservaNotaCredito, ResumenNotasCreditoFactura,
};
pub use notas_debito::{
    NotaDebitoRegistro, NuevaNotaDebito, RepositorioNotasDebito, RepositorioNotasDebitoPostgres,
    ResultadoActualizacionNotaDebito, ResultadoCrearNotaDebito, ResultadoEdicionNotaDebito,
    ResultadoReservaNotaDebito, ResumenNotasDebitoFactura,
};
pub use repositorio::RepositorioFacturasPostgres;
use reserva::*;
use resultado::*;
use transacciones::*;

const COLS_FACTURA: &str =
    "id, empresa_id, estado, numero, payload, subtotal, descuento, impuesto, total,
    clave_idempotencia, referencia_proveedor, cufe, mensaje_proveedor, tiene_pdf, tiene_xml,
    created_at, updated_at, created_by, contenido_bloqueado, codigo_resultado, detalle_validacion";
const SEL_FACTURA: &str =
    "f.id, f.empresa_id, f.estado, f.numero, f.payload, f.subtotal, f.descuento,
    f.impuesto, f.total, f.clave_idempotencia, f.referencia_proveedor, f.cufe, f.mensaje_proveedor,
    f.tiene_pdf, f.tiene_xml, f.created_at, f.updated_at, f.created_by, f.contenido_bloqueado,
    f.codigo_resultado, f.detalle_validacion";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacturaRegistro {
    pub id: Uuid,
    pub empresa_id: Uuid,
    pub estado: EstadoFactura,
    pub numero: Option<String>,
    pub payload: Borrador,
    pub totales: Totales,
    pub clave_idempotencia: Option<String>,
    pub referencia_proveedor: Option<String>,
    pub cufe: Option<String>,
    pub mensaje_proveedor: Option<String>,
    pub tiene_pdf: bool,
    pub tiene_xml: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub created_by: Uuid,
    pub contenido_bloqueado: bool,
    pub codigo_resultado: Option<String>,
    pub errores_validacion: Vec<String>,
}

impl FacturaRegistro {
    pub fn admite_conciliacion(&self) -> bool {
        self.estado.admite_conciliacion() || self.esta_liberada()
    }

    pub fn esta_liberada(&self) -> bool {
        self.estado == EstadoFactura::Draft && self.contenido_bloqueado
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoEdicion {
    Actualizada(Box<FacturaRegistro>),
    NoEncontrada,
    NoEditable,
    ContenidoBloqueado,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoReserva {
    Reservada(Box<FacturaRegistro>),
    YaSolicitada(Box<FacturaRegistro>),
    NoEncontrada,
    Conflicto,
    ClaveEnOtraFactura,
    Desactualizada,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActualizacionEmision {
    pub estado: EstadoFactura,
    pub numero: Option<String>,
    pub clave_documento_dian: Option<String>,
    pub envio_proveedor_uuid: Option<String>,
    pub mensaje_proveedor: Option<String>,
    pub tiene_pdf: Option<bool>,
    pub tiene_xml: Option<bool>,
    pub evento: String,
    pub detalle: String,
    pub codigo: Option<&'static str>,
    pub errores_validacion: Vec<String>,
    pub clave_intento: Option<String>,
    pub modo: ModoResultado,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModoResultado {
    Aplicar,
    RestaurarEstadoPrevio,
    Liberar,
}

impl ActualizacionEmision {
    pub fn nueva(estado: EstadoFactura, evento: &str, detalle: &str) -> Self {
        Self {
            estado,
            numero: None,
            clave_documento_dian: None,
            envio_proveedor_uuid: None,
            mensaje_proveedor: None,
            tiene_pdf: None,
            tiene_xml: None,
            evento: evento.to_owned(),
            detalle: detalle.to_owned(),
            codigo: None,
            errores_validacion: Vec::new(),
            clave_intento: None,
            modo: ModoResultado::Aplicar,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntentoVigente {
    pub es_reenvio: bool,
    pub antiguedad: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoActualizacion {
    Actualizada(Box<FacturaRegistro>),
    NoEncontrada,
    EstadoNoAdmitido,
}

#[async_trait]
pub trait RepositorioFacturas: Send + Sync {
    async fn crear_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        borrador: &Borrador,
        totales: &Totales,
    ) -> Result<FacturaRegistro, InfraError>;

    async fn listar(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<FacturaRegistro>, InfraError>;

    async fn obtener(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Option<FacturaRegistro>, InfraError>;

    async fn reemplazar_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        borrador: &Borrador,
        totales: &Totales,
    ) -> Result<ResultadoEdicion, InfraError>;

    async fn reservar_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        clave: &str,
        updated_at_esperado: DateTime<Utc>,
    ) -> Result<ResultadoReserva, InfraError>;

    async fn registrar_resultado_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        actualizacion: &ActualizacionEmision,
    ) -> Result<ResultadoActualizacion, InfraError>;

    async fn registrar_evento(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        evento: &str,
        detalle: &str,
    ) -> Result<(), InfraError>;

    async fn clave_ya_usada(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        clave: &str,
    ) -> Result<bool, InfraError>;

    async fn intento_vigente(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Option<IntentoVigente>, InfraError>;

    async fn liberar_por_administrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        clave_esperada: Option<&str>,
        motivo: &str,
    ) -> Result<ResultadoActualizacion, InfraError>;
}
