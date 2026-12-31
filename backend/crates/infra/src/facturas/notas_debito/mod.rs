mod tipos;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::InfraError;

use super::notas::{NuevaNota, RepositorioNotas, RepositorioNotasPostgres};
use super::{ActualizacionEmision, IntentoVigente};

use tipos::{convertir_resultado_crear, convertir_resultado_edicion, convertir_resultado_reserva};
pub use tipos::{
    NotaDebitoRegistro, NuevaNotaDebito, ResultadoActualizacionNotaDebito,
    ResultadoCrearNotaDebito, ResultadoEdicionNotaDebito, ResultadoReservaNotaDebito,
    ResumenNotasDebitoFactura,
};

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
        let nueva_nota = NuevaNota::from(nueva);
        convertir_resultado_crear(
            self.inner
                .crear_borrador(empresa_id, usuario_id, factura_id, &nueva_nota)
                .await?,
        )
    }

    async fn obtener(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
    ) -> Result<Option<NotaDebitoRegistro>, InfraError> {
        Ok(self
            .inner
            .obtener(empresa_id, usuario_id, nota_debito_id)
            .await?
            .map(NotaDebitoRegistro::from))
    }

    async fn reemplazar_borrador(
        &self,
        empresa_id: Uuid,
        usuario_id: Uuid,
        nota_debito_id: Uuid,
        nueva: &NuevaNotaDebito,
    ) -> Result<ResultadoEdicionNotaDebito, InfraError> {
        let nueva_nota = NuevaNota::from(nueva);
        convertir_resultado_edicion(
            self.inner
                .reemplazar_borrador(empresa_id, usuario_id, nota_debito_id, &nueva_nota)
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
        Ok(self
            .inner
            .registrar_resultado_emision(empresa_id, usuario_id, nota_debito_id, actualizacion)
            .await?
            .into())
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
        Ok(self
            .inner
            .liberar_por_administrador(
                empresa_id,
                usuario_id,
                nota_debito_id,
                clave_esperada,
                motivo,
            )
            .await?
            .into())
    }
}
