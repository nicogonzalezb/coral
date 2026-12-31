use async_trait::async_trait;
use chrono::{DateTime, Utc};
use coral_domain::facturas::ReferenciaFacturaAutorizada;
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

pub type NotaDebitoRegistro = NotaRegistro;
pub type NuevaNotaDebito = NuevaNota;
pub type ResultadoActualizacionNotaDebito = ResultadoActualizacionNota;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumenNotasDebitoFactura {
    pub invoice_total: Decimal,
    pub debited_total: Decimal,
    pub items: Vec<NotaDebitoRegistro>,
}

impl From<ResumenNotasFactura> for ResumenNotasDebitoFactura {
    fn from(resumen: ResumenNotasFactura) -> Self {
        Self {
            invoice_total: resumen.invoice_total,
            debited_total: resumen.acumulado_total,
            items: resumen.items,
        }
    }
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

fn convertir_resultado_crear(
    resultado: ResultadoCrearNota,
) -> Result<ResultadoCrearNotaDebito, InfraError> {
    match resultado {
        ResultadoCrearNota::Creada(nota) => Ok(ResultadoCrearNotaDebito::Creada(nota)),
        ResultadoCrearNota::FacturaNoEncontrada => {
            Ok(ResultadoCrearNotaDebito::FacturaNoEncontrada)
        }
        ResultadoCrearNota::FacturaNoAutorizada => {
            Ok(ResultadoCrearNotaDebito::FacturaNoAutorizada)
        }
        ResultadoCrearNota::TotalNoPositivo => Ok(ResultadoCrearNotaDebito::TotalNoPositivo),
        ResultadoCrearNota::ExcedeSaldoDisponible { .. } => {
            Err(InfraError::SaldoNotaCreditoExcedido)
        }
    }
}

fn convertir_resultado_edicion(
    resultado: ResultadoEdicionNota,
) -> Result<ResultadoEdicionNotaDebito, InfraError> {
    match resultado {
        ResultadoEdicionNota::Actualizada(nota) => {
            Ok(ResultadoEdicionNotaDebito::Actualizada(nota))
        }
        ResultadoEdicionNota::NoEncontrada => Ok(ResultadoEdicionNotaDebito::NoEncontrada),
        ResultadoEdicionNota::NoEditable => Ok(ResultadoEdicionNotaDebito::NoEditable),
        ResultadoEdicionNota::ContenidoBloqueado => {
            Ok(ResultadoEdicionNotaDebito::ContenidoBloqueado)
        }
        ResultadoEdicionNota::FacturaNoAutorizada => {
            Ok(ResultadoEdicionNotaDebito::FacturaNoAutorizada)
        }
        ResultadoEdicionNota::TotalNoPositivo => Ok(ResultadoEdicionNotaDebito::TotalNoPositivo),
        ResultadoEdicionNota::ExcedeSaldoDisponible { .. } => {
            Err(InfraError::SaldoNotaCreditoExcedido)
        }
    }
}

fn convertir_resultado_reserva(
    resultado: ResultadoReservaNota,
) -> Result<ResultadoReservaNotaDebito, InfraError> {
    match resultado {
        ResultadoReservaNota::Reservada {
            nota,
            referencia_factura,
        } => Ok(ResultadoReservaNotaDebito::Reservada {
            nota,
            referencia_factura,
        }),
        ResultadoReservaNota::YaSolicitada(nota) => {
            Ok(ResultadoReservaNotaDebito::YaSolicitada(nota))
        }
        ResultadoReservaNota::NoEncontrada => Ok(ResultadoReservaNotaDebito::NoEncontrada),
        ResultadoReservaNota::FacturaNoAutorizada => {
            Ok(ResultadoReservaNotaDebito::FacturaNoAutorizada)
        }
        ResultadoReservaNota::ReferenciaFacturaIncompleta => {
            Ok(ResultadoReservaNotaDebito::ReferenciaFacturaIncompleta)
        }
        ResultadoReservaNota::Conflicto => Ok(ResultadoReservaNotaDebito::Conflicto),
        ResultadoReservaNota::ClaveEnOtraNota => Ok(ResultadoReservaNotaDebito::ClaveEnOtraNota),
        ResultadoReservaNota::Desactualizada => Ok(ResultadoReservaNotaDebito::Desactualizada),
        ResultadoReservaNota::ExcedeSaldoDisponible { .. } => {
            Err(InfraError::SaldoNotaCreditoExcedido)
        }
    }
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

#[derive(Clone)]
pub struct RepositorioNotasDebitoPostgres {
    inner: RepositorioNotasPostgres,
}

impl RepositorioNotasDebitoPostgres {
    pub fn nuevo(pool: PgPool) -> Self {
        Self {
            inner: RepositorioNotasPostgres::para_debito(pool),
        }
    }
}

#[async_trait]
impl RepositorioNotasDebito for RepositorioNotasDebitoPostgres {
    async fn listar_por_factura(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
    ) -> Result<Option<ResumenNotasDebitoFactura>, InfraError> {
        Ok(self
            .inner
            .listar_por_factura(empresa_id, usuario_id, factura_id)
            .await?
            .map(ResumenNotasDebitoFactura::from))
    }

    async fn crear_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        factura_id: Uuid,
        nueva: &NuevaNotaDebito,
    ) -> Result<ResultadoCrearNotaDebito, InfraError> {
        convertir_resultado_crear(
            self.inner
                .crear_borrador(empresa_id, usuario_id, factura_id, nueva)
                .await?,
        )
    }

    async fn obtener(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
    ) -> Result<Option<NotaDebitoRegistro>, InfraError> {
        self.inner
            .obtener(empresa_id, usuario_id, nota_debito_id)
            .await
    }

    async fn reemplazar_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        nueva: &NuevaNotaDebito,
    ) -> Result<ResultadoEdicionNotaDebito, InfraError> {
        convertir_resultado_edicion(
            self.inner
                .reemplazar_borrador(empresa_id, usuario_id, nota_debito_id, nueva)
                .await?,
        )
    }

    async fn reservar_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        clave: &str,
        updated_at_esperado: DateTime<Utc>,
    ) -> Result<ResultadoReservaNotaDebito, InfraError> {
        convertir_resultado_reserva(
            self.inner
                .reservar_emision(
                    empresa_id,
                    usuario_id,
                    nota_debito_id,
                    clave,
                    updated_at_esperado,
                )
                .await?,
        )
    }

    async fn registrar_resultado_emision(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        actualizacion: &ActualizacionEmision,
    ) -> Result<ResultadoActualizacionNotaDebito, InfraError> {
        self.inner
            .registrar_resultado_emision(empresa_id, usuario_id, nota_debito_id, actualizacion)
            .await
    }

    async fn registrar_evento(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        evento: &str,
        detalle: &str,
    ) -> Result<(), InfraError> {
        self.inner
            .registrar_evento(empresa_id, usuario_id, nota_debito_id, evento, detalle)
            .await
    }

    async fn clave_ya_usada(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        clave: &str,
    ) -> Result<bool, InfraError> {
        self.inner
            .clave_ya_usada(empresa_id, usuario_id, nota_debito_id, clave)
            .await
    }

    async fn intento_vigente(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
    ) -> Result<Option<IntentoVigente>, InfraError> {
        self.inner
            .intento_vigente(empresa_id, usuario_id, nota_debito_id)
            .await
    }

    async fn liberar_por_administrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        clave_esperada: Option<&str>,
        motivo: &str,
    ) -> Result<ResultadoActualizacionNotaDebito, InfraError> {
        self.inner
            .liberar_por_administrador(
                empresa_id,
                usuario_id,
                nota_debito_id,
                clave_esperada,
                motivo,
            )
            .await
    }
}
