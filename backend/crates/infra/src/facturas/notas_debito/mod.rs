mod borradores;
mod liberacion;
mod logs;
mod mapeo;
mod repositorio;
mod reserva;
mod resultado;
mod transacciones;

use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use coral_domain::facturas::{
    validar_referencia_factura, validar_total_nota_debito, Borrador, ErrorTotalNotaDebito,
    EstadoFactura, ReferenciaFacturaAutorizada, Totales,
};
use rust_decimal::Decimal;
use serde_json::Value;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::administracion::registrar_liberacion_en_auditoria;
use crate::db::compartir_bloqueo_de_emision;
use crate::error::InfraError;

use super::transacciones::tx_tenant;
use super::{ActualizacionEmision, IntentoVigente, ModoResultado};

use borradores::*;
use liberacion::*;
use logs::*;
use mapeo::*;
pub use repositorio::RepositorioNotasDebitoPostgres;
use reserva::*;
use resultado::*;
use transacciones::*;

const COLS_NOTA_DEBITO: &str =
    "id, empresa_id, factura_id, estado, motivo_correccion_id, observaciones, borrador,
    subtotal, descuento, impuesto, total, clave_idempotencia, contenido_bloqueado, intento_actual,
    referencia_proveedor, numero_proveedor, envio_proveedor_uuid, mensaje_proveedor,
    codigo_resultado, detalle_validacion, tiene_pdf, tiene_xml, emitida_en,
    created_by, created_at, updated_at";
const SEL_NOTA_DEBITO: &str =
    "n.id, n.empresa_id, n.factura_id, n.estado, n.motivo_correccion_id, n.observaciones,
    n.borrador, n.subtotal, n.descuento, n.impuesto, n.total, n.clave_idempotencia,
    n.contenido_bloqueado, n.intento_actual, n.referencia_proveedor, n.numero_proveedor,
    n.envio_proveedor_uuid, n.mensaje_proveedor, n.codigo_resultado, n.detalle_validacion,
    n.tiene_pdf, n.tiene_xml, n.emitida_en, n.created_by, n.created_at, n.updated_at";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotaDebitoRegistro {
    pub id: Uuid,
    pub empresa_id: Uuid,
    pub factura_id: Uuid,
    pub estado: EstadoFactura,
    pub motivo_correccion_id: String,
    pub observaciones: Option<String>,
    pub borrador: Borrador,
    pub totales: Totales,
    pub clave_idempotencia: Option<String>,
    pub contenido_bloqueado: bool,
    pub intento_actual: i32,
    pub referencia_proveedor: Option<String>,
    pub numero_proveedor: Option<String>,
    pub envio_proveedor_uuid: Option<String>,
    pub mensaje_proveedor: Option<String>,
    pub codigo_resultado: Option<String>,
    pub errores_validacion: Vec<String>,
    pub tiene_pdf: bool,
    pub tiene_xml: bool,
    pub emitida_en: Option<DateTime<Utc>>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl NotaDebitoRegistro {
    pub fn admite_conciliacion(&self) -> bool {
        self.estado.admite_conciliacion() || self.esta_liberada()
    }

    pub fn esta_liberada(&self) -> bool {
        self.estado == EstadoFactura::Draft && self.contenido_bloqueado
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumenNotasDebitoFactura {
    pub invoice_total: Decimal,
    pub debited_total: Decimal,
    pub items: Vec<NotaDebitoRegistro>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NuevaNotaDebito {
    pub motivo_correccion_id: String,
    pub observaciones: Option<String>,
    pub borrador: Borrador,
    pub totales: Totales,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoCrearNotaDebito {
    Creada(Box<NotaDebitoRegistro>),
    FacturaNoEncontrada,
    FacturaNoAutorizada,
    TotalNoPositivo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoEdicionNotaDebito {
    Actualizada(Box<NotaDebitoRegistro>),
    NoEncontrada,
    NoEditable,
    ContenidoBloqueado,
    FacturaNoAutorizada,
    TotalNoPositivo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoReservaNotaDebito {
    Reservada {
        nota: Box<NotaDebitoRegistro>,
        referencia_factura: ReferenciaFacturaAutorizada,
    },
    YaSolicitada(Box<NotaDebitoRegistro>),
    NoEncontrada,
    FacturaNoAutorizada,
    ReferenciaFacturaIncompleta,
    Conflicto,
    ClaveEnOtraNota,
    Desactualizada,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoActualizacionNotaDebito {
    Actualizada(Box<NotaDebitoRegistro>),
    NoEncontrada,
    EstadoNoAdmitido,
}

#[async_trait]
pub trait RepositorioNotasDebito: Send + Sync {
    async fn listar_por_factura(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Option<ResumenNotasDebitoFactura>, InfraError>;

    async fn crear_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        nueva: &NuevaNotaDebito,
    ) -> Result<ResultadoCrearNotaDebito, InfraError>;

    async fn obtener(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
    ) -> Result<Option<NotaDebitoRegistro>, InfraError>;

    async fn reemplazar_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        nueva: &NuevaNotaDebito,
    ) -> Result<ResultadoEdicionNotaDebito, InfraError>;

    async fn reservar_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        clave: &str,
        updated_at_esperado: DateTime<Utc>,
    ) -> Result<ResultadoReservaNotaDebito, InfraError>;

    async fn registrar_resultado_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        actualizacion: &ActualizacionEmision,
    ) -> Result<ResultadoActualizacionNotaDebito, InfraError>;

    async fn registrar_evento(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        evento: &str,
        detalle: &str,
    ) -> Result<(), InfraError>;

    async fn clave_ya_usada(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        clave: &str,
    ) -> Result<bool, InfraError>;

    async fn intento_vigente(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
    ) -> Result<Option<IntentoVigente>, InfraError>;

    async fn liberar_por_administrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        clave_esperada: Option<&str>,
        motivo: &str,
    ) -> Result<ResultadoActualizacionNotaDebito, InfraError>;
}
