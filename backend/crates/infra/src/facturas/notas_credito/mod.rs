use async_trait::async_trait;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::InfraError;

use super::notas::{
    NotaRegistro, NuevaNota, RepositorioNotas, RepositorioNotasPostgres,
    ResultadoActualizacionNota, ResultadoCrearNota, ResultadoEdicionNota, ResultadoReservaNota,
    ResumenNotasFactura,
};
use super::{ActualizacionEmision, IntentoVigente};

pub type NotaCreditoRegistro = NotaRegistro;
pub type NuevaNotaCredito = NuevaNota;
pub type ResultadoCrearNotaCredito = ResultadoCrearNota;
pub type ResultadoEdicionNotaCredito = ResultadoEdicionNota;
pub type ResultadoReservaNotaCredito = ResultadoReservaNota;
pub type ResultadoActualizacionNotaCredito = ResultadoActualizacionNota;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumenNotasCreditoFactura {
    pub invoice_total: Decimal,
    pub credited_total: Decimal,
    pub available_balance: Decimal,
    pub items: Vec<NotaCreditoRegistro>,
}

impl From<ResumenNotasFactura> for ResumenNotasCreditoFactura {
    fn from(resumen: ResumenNotasFactura) -> Self {
        Self {
            invoice_total: resumen.invoice_total,
            credited_total: resumen.acumulado_total,
            available_balance: resumen.available_balance.unwrap_or(Decimal::ZERO),
            items: resumen.items,
        }
    }
}

#[async_trait]
pub trait RepositorioNotasCredito: Send + Sync {
    async fn listar_por_factura(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Option<ResumenNotasCreditoFactura>, InfraError>;

    async fn crear_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        nueva: &NuevaNotaCredito,
    ) -> Result<ResultadoCrearNotaCredito, InfraError>;

    async fn obtener(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
    ) -> Result<Option<NotaCreditoRegistro>, InfraError>;

    async fn reemplazar_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        nueva: &NuevaNotaCredito,
    ) -> Result<ResultadoEdicionNotaCredito, InfraError>;

    async fn reservar_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        clave: &str,
        updated_at_esperado: DateTime<Utc>,
    ) -> Result<ResultadoReservaNotaCredito, InfraError>;

    async fn registrar_resultado_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        actualizacion: &ActualizacionEmision,
    ) -> Result<ResultadoActualizacionNotaCredito, InfraError>;

    async fn registrar_evento(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        evento: &str,
        detalle: &str,
    ) -> Result<(), InfraError>;

    async fn clave_ya_usada(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        clave: &str,
    ) -> Result<bool, InfraError>;

    async fn intento_vigente(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
    ) -> Result<Option<IntentoVigente>, InfraError>;

    async fn liberar_por_administrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        clave_esperada: Option<&str>,
        motivo: &str,
    ) -> Result<ResultadoActualizacionNotaCredito, InfraError>;
}

#[derive(Clone)]
pub struct RepositorioNotasCreditoPostgres {
    inner: RepositorioNotasPostgres,
}

impl RepositorioNotasCreditoPostgres {
    pub fn nuevo(pool: PgPool) -> Self {
        Self {
            inner: RepositorioNotasPostgres::para_credito(pool),
        }
    }
}

#[async_trait]
impl RepositorioNotasCredito for RepositorioNotasCreditoPostgres {
    async fn listar_por_factura(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Option<ResumenNotasCreditoFactura>, InfraError> {
        Ok(self
            .inner
            .listar_por_factura(empresa_id, usuario_id, factura_id)
            .await?
            .map(ResumenNotasCreditoFactura::from))
    }

    async fn crear_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        nueva: &NuevaNotaCredito,
    ) -> Result<ResultadoCrearNotaCredito, InfraError> {
        self.inner
            .crear_borrador(empresa_id, usuario_id, factura_id, nueva)
            .await
    }

    async fn obtener(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
    ) -> Result<Option<NotaCreditoRegistro>, InfraError> {
        self.inner
            .obtener(empresa_id, usuario_id, nota_credito_id)
            .await
    }

    async fn reemplazar_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        nueva: &NuevaNotaCredito,
    ) -> Result<ResultadoEdicionNotaCredito, InfraError> {
        self.inner
            .reemplazar_borrador(empresa_id, usuario_id, nota_credito_id, nueva)
            .await
    }

    async fn reservar_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        clave: &str,
        updated_at_esperado: DateTime<Utc>,
    ) -> Result<ResultadoReservaNotaCredito, InfraError> {
        self.inner
            .reservar_emision(
                empresa_id,
                usuario_id,
                nota_credito_id,
                clave,
                updated_at_esperado,
            )
            .await
    }

    async fn registrar_resultado_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        actualizacion: &ActualizacionEmision,
    ) -> Result<ResultadoActualizacionNotaCredito, InfraError> {
        self.inner
            .registrar_resultado_emision(empresa_id, usuario_id, nota_credito_id, actualizacion)
            .await
    }

    async fn registrar_evento(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        evento: &str,
        detalle: &str,
    ) -> Result<(), InfraError> {
        self.inner
            .registrar_evento(empresa_id, usuario_id, nota_credito_id, evento, detalle)
            .await
    }

    async fn clave_ya_usada(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        clave: &str,
    ) -> Result<bool, InfraError> {
        self.inner
            .clave_ya_usada(empresa_id, usuario_id, nota_credito_id, clave)
            .await
    }

    async fn intento_vigente(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
    ) -> Result<Option<IntentoVigente>, InfraError> {
        self.inner
            .intento_vigente(empresa_id, usuario_id, nota_credito_id)
            .await
    }

    async fn liberar_por_administrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_credito_id: Uuid,
        clave_esperada: Option<&str>,
        motivo: &str,
    ) -> Result<ResultadoActualizacionNotaCredito, InfraError> {
        self.inner
            .liberar_por_administrador(
                empresa_id,
                usuario_id,
                nota_credito_id,
                clave_esperada,
                motivo,
            )
            .await
    }
}
