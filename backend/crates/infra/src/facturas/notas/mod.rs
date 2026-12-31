mod borradores;
mod liberacion;
mod logs;
mod mapeo;
mod politica;
mod repositorio;
mod reserva;
mod resultado;
mod transacciones;

use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use coral_domain::facturas::{
    validar_referencia_factura, Borrador, EstadoFactura, ReferenciaFacturaAutorizada, Totales,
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
pub use politica::{
    estado_cuenta_para_acumulado, ErrorValidacionSaldoNota, PoliticaSaldoNota, TipoNota,
};
pub use repositorio::RepositorioNotasPostgres;
use reserva::*;
use resultado::*;
use transacciones::*;

pub(super) const COLS_NOTA: &str =
    "id, empresa_id, factura_id, estado, motivo_correccion_id, observaciones, borrador,
    subtotal, descuento, impuesto, total, clave_idempotencia, contenido_bloqueado, intento_actual,
    referencia_proveedor, numero_proveedor, envio_proveedor_uuid, mensaje_proveedor,
    codigo_resultado, detalle_validacion, tiene_pdf, tiene_xml, emitida_en,
    created_by, created_at, updated_at";
pub(super) const SEL_NOTA: &str =
    "n.id, n.empresa_id, n.factura_id, n.estado, n.motivo_correccion_id, n.observaciones,
    n.borrador, n.subtotal, n.descuento, n.impuesto, n.total, n.clave_idempotencia,
    n.contenido_bloqueado, n.intento_actual, n.referencia_proveedor, n.numero_proveedor,
    n.envio_proveedor_uuid, n.mensaje_proveedor, n.codigo_resultado, n.detalle_validacion,
    n.tiene_pdf, n.tiene_xml, n.emitida_en, n.created_by, n.created_at, n.updated_at";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotaRegistro {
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

impl NotaRegistro {
    pub fn admite_conciliacion(&self) -> bool {
        self.estado.admite_conciliacion() || self.esta_liberada()
    }

    pub fn esta_liberada(&self) -> bool {
        self.estado == EstadoFactura::Draft && self.contenido_bloqueado
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumenNotasFactura {
    pub invoice_total: Decimal,
    pub acumulado_total: Decimal,
    pub available_balance: Option<Decimal>,
    pub items: Vec<NotaRegistro>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NuevaNota {
    pub motivo_correccion_id: String,
    pub observaciones: Option<String>,
    pub borrador: Borrador,
    pub totales: Totales,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoCrearNota {
    Creada(Box<NotaRegistro>),
    FacturaNoEncontrada,
    FacturaNoAutorizada,
    TotalNoPositivo,
    ExcedeSaldoDisponible {
        total_factura: Decimal,
        total_acreditado: Decimal,
        saldo_disponible: Decimal,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoEdicionNota {
    Actualizada(Box<NotaRegistro>),
    NoEncontrada,
    NoEditable,
    ContenidoBloqueado,
    FacturaNoAutorizada,
    TotalNoPositivo,
    ExcedeSaldoDisponible {
        total_factura: Decimal,
        total_acreditado: Decimal,
        saldo_disponible: Decimal,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoReservaNota {
    Reservada {
        nota: Box<NotaRegistro>,
        referencia_factura: ReferenciaFacturaAutorizada,
    },
    YaSolicitada(Box<NotaRegistro>),
    NoEncontrada,
    FacturaNoAutorizada,
    ReferenciaFacturaIncompleta,
    Conflicto,
    ClaveEnOtraNota,
    Desactualizada,
    ExcedeSaldoDisponible {
        total_factura: Decimal,
        total_acreditado: Decimal,
        saldo_disponible: Decimal,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoActualizacionNota {
    Actualizada(Box<NotaRegistro>),
    NoEncontrada,
    EstadoNoAdmitido,
}

#[async_trait]
pub trait RepositorioNotas: Send + Sync {
    async fn listar_por_factura(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Option<ResumenNotasFactura>, InfraError>;

    async fn crear_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        nueva: &NuevaNota,
    ) -> Result<ResultadoCrearNota, InfraError>;

    async fn obtener(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
    ) -> Result<Option<NotaRegistro>, InfraError>;

    async fn reemplazar_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        nueva: &NuevaNota,
    ) -> Result<ResultadoEdicionNota, InfraError>;

    async fn reservar_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        clave: &str,
        updated_at_esperado: DateTime<Utc>,
    ) -> Result<ResultadoReservaNota, InfraError>;

    async fn registrar_resultado_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        actualizacion: &ActualizacionEmision,
    ) -> Result<ResultadoActualizacionNota, InfraError>;

    async fn registrar_evento(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        evento: &str,
        detalle: &str,
    ) -> Result<(), InfraError>;

    async fn clave_ya_usada(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        clave: &str,
    ) -> Result<bool, InfraError>;

    async fn intento_vigente(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
    ) -> Result<Option<IntentoVigente>, InfraError>;

    async fn liberar_por_administrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_id: Uuid,
        clave_esperada: Option<&str>,
        motivo: &str,
    ) -> Result<ResultadoActualizacionNota, InfraError>;
}
