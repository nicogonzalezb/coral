use async_trait::async_trait;
use coral_domain::Ambiente;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DisponibilidadCasaSoftware {
    pub habilitacion: bool,
    pub produccion: bool,
}

impl DisponibilidadCasaSoftware {
    pub fn para(self, ambiente: Ambiente) -> bool {
        match ambiente {
            Ambiente::Habilitacion => self.habilitacion,
            Ambiente::Produccion => self.produccion,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolicitudSubcuenta {
    pub nit: String,
    pub razon_social: String,
    pub correo: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subcuenta {
    pub uuid: Uuid,
    pub correo: String,
    pub activa: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ErrorCasaSoftware {
    #[error("Casa de Software no esta configurada para el ambiente")]
    NoConfigurada,
    #[error("Matias rechazo el token de Casa de Software")]
    NoAutenticado,
    #[error("la cuenta Casa de Software no tiene permiso")]
    NoAutorizado,
    #[error("Matias no encontro la empresa principal")]
    EmpresaPrincipalNoEncontrada,
    #[error("Matias rechazo los datos de la subcuenta")]
    DatosInvalidos,
    #[error("el NIT o el correo ya existen en Matias")]
    Duplicado,
    #[error("limite de solicitudes de Matias")]
    Limite,
    #[error("Matias no esta disponible")]
    NoDisponible,
    #[error("respuesta de Matias invalida")]
    RespuestaInvalida,
}

impl ErrorCasaSoftware {
    pub fn codigo(self) -> &'static str {
        match self {
            Self::NoConfigurada => "matias_casa_software_no_configurada",
            Self::NoAutenticado => "matias_casa_software_no_autenticado",
            Self::NoAutorizado => "matias_casa_software_no_autorizado",
            Self::EmpresaPrincipalNoEncontrada => "matias_empresa_principal_no_encontrada",
            Self::DatosInvalidos => "matias_datos_invalidos",
            Self::Duplicado => "matias_datos_duplicados",
            Self::Limite => "matias_limite_solicitudes",
            Self::NoDisponible => "matias_proveedor_no_disponible",
            Self::RespuestaInvalida => "matias_respuesta_invalida",
        }
    }

    pub fn puede_haber_creado_la_subcuenta(self) -> bool {
        matches!(
            self,
            Self::Limite | Self::NoDisponible | Self::RespuestaInvalida
        )
    }
}

#[async_trait]
pub trait AprovisionadorMatias: Send + Sync {
    async fn buscar_subcuentas(
        &self,
        ambiente: Ambiente,
        empresa_id: Uuid,
        nit: &str,
    ) -> Result<Vec<Subcuenta>, ErrorCasaSoftware>;

    async fn crear_subcuenta(
        &self,
        ambiente: Ambiente,
        empresa_id: Uuid,
        solicitud: &SolicitudSubcuenta,
    ) -> Result<Uuid, ErrorCasaSoftware>;
}
