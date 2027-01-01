use async_trait::async_trait;
use coral_domain::administracion::{
    CambiosEmpresa, DatosEmpresa, EmpresaDetalle, EstadoToken, NuevoToken,
};
use uuid::Uuid;

use super::{
    ErrorAdministracion, InicioAprovisionamiento, Intento, RepositorioAdministracion,
    ResultadoAprovisionamiento, ValidacionRegimen,
};

#[async_trait]
pub trait OperacionesAdministracion: Send + Sync {
    async fn existe_empresa_instalada(&self) -> Result<bool, ErrorAdministracion>;

    async fn crear_empresa(
        &self,
        actor_id: Uuid,
        email: Option<&str>,
        datos: DatosEmpresa,
    ) -> Result<EmpresaDetalle, ErrorAdministracion>;

    async fn actualizar_empresa(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
        cambios: CambiosEmpresa,
        validacion_regimen: ValidacionRegimen,
    ) -> Result<EmpresaDetalle, ErrorAdministracion>;

    async fn estado_token(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
    ) -> Result<EstadoToken, ErrorAdministracion>;

    async fn guardar_token(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
        nuevo: NuevoToken,
        titular_verificado: Option<String>,
    ) -> Result<EstadoToken, ErrorAdministracion>;

    async fn iniciar_aprovisionamiento(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
        email: Option<&str>,
    ) -> Result<InicioAprovisionamiento, ErrorAdministracion>;

    async fn registrar_alta_propia(
        &self,
        actor_id: Uuid,
        intento: &Intento,
    ) -> Result<bool, ErrorAdministracion>;

    async fn registrar_aprovisionamiento(
        &self,
        actor_id: Uuid,
        intento: &Intento,
        resultado: ResultadoAprovisionamiento,
        conservar_alta_propia: bool,
    ) -> Result<EstadoToken, ErrorAdministracion>;
}

#[async_trait]
impl OperacionesAdministracion for RepositorioAdministracion {
    async fn existe_empresa_instalada(&self) -> Result<bool, ErrorAdministracion> {
        RepositorioAdministracion::existe_empresa_instalada(self).await
    }

    async fn crear_empresa(
        &self,
        actor_id: Uuid,
        email: Option<&str>,
        datos: DatosEmpresa,
    ) -> Result<EmpresaDetalle, ErrorAdministracion> {
        RepositorioAdministracion::crear_empresa(self, actor_id, email, datos).await
    }

    async fn actualizar_empresa(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
        cambios: CambiosEmpresa,
        validacion_regimen: ValidacionRegimen,
    ) -> Result<EmpresaDetalle, ErrorAdministracion> {
        RepositorioAdministracion::actualizar_empresa(
            self,
            empresa_id,
            actor_id,
            cambios,
            validacion_regimen,
        )
        .await
    }

    async fn estado_token(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
    ) -> Result<EstadoToken, ErrorAdministracion> {
        RepositorioAdministracion::estado_token(self, empresa_id, actor_id).await
    }

    async fn guardar_token(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
        nuevo: NuevoToken,
        titular_verificado: Option<String>,
    ) -> Result<EstadoToken, ErrorAdministracion> {
        RepositorioAdministracion::guardar_token(
            self,
            empresa_id,
            actor_id,
            nuevo,
            titular_verificado,
        )
        .await
    }

    async fn iniciar_aprovisionamiento(
        &self,
        empresa_id: Uuid,
        actor_id: Uuid,
        email: Option<&str>,
    ) -> Result<InicioAprovisionamiento, ErrorAdministracion> {
        RepositorioAdministracion::iniciar_aprovisionamiento(self, empresa_id, actor_id, email)
            .await
    }

    async fn registrar_alta_propia(
        &self,
        actor_id: Uuid,
        intento: &Intento,
    ) -> Result<bool, ErrorAdministracion> {
        RepositorioAdministracion::registrar_alta_propia(self, actor_id, intento).await
    }

    async fn registrar_aprovisionamiento(
        &self,
        actor_id: Uuid,
        intento: &Intento,
        resultado: ResultadoAprovisionamiento,
        conservar_alta_propia: bool,
    ) -> Result<EstadoToken, ErrorAdministracion> {
        RepositorioAdministracion::registrar_aprovisionamiento(
            self,
            actor_id,
            intento,
            resultado,
            conservar_alta_propia,
        )
        .await
    }
}
