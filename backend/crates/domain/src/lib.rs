use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DomainError {
    #[error("ambiente invalido: {0}")]
    AmbienteInvalido(String),
    #[error("tipo de secreto invalido: {0}")]
    TipoSecretoInvalido(String),
    #[error("rol invalido: {0}")]
    RolInvalido(String),
    #[error("estado de factura invalido: {0}")]
    EstadoFacturaInvalido(String),
    #[error("paginacion invalida")]
    PaginacionInvalida,
}

pub mod administracion;
pub mod facturas;
pub mod logo;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RolEmpresa {
    Admin,
    Facturador,
}

impl RolEmpresa {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Facturador => "facturador",
        }
    }

    pub fn puede_escribir_facturas(&self) -> bool {
        matches!(self, Self::Admin | Self::Facturador)
    }
}

impl FromStr for RolEmpresa {
    type Err = DomainError;

    fn from_str(valor: &str) -> Result<Self, Self::Err> {
        match valor {
            "admin" => Ok(Self::Admin),
            "facturador" => Ok(Self::Facturador),
            _ => Err(DomainError::RolInvalido(valor.to_owned())),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ambiente {
    Habilitacion,
    Produccion,
}

impl Ambiente {
    pub fn desde_db(valor: &str) -> Result<Self, DomainError> {
        match valor {
            "habilitacion" => Ok(Self::Habilitacion),
            "produccion" => Ok(Self::Produccion),
            _ => Err(DomainError::AmbienteInvalido(valor.to_owned())),
        }
    }

    pub fn como_db(&self) -> &'static str {
        match self {
            Self::Habilitacion => "habilitacion",
            Self::Produccion => "produccion",
        }
    }

    pub fn como_api(&self) -> &'static str {
        match self {
            Self::Habilitacion => "sandbox",
            Self::Produccion => "production",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TipoSecreto {
    #[serde(rename = "matias_token")]
    MatiasToken,
    #[serde(rename = "certificado_p12")]
    CertificadoP12,
    #[serde(rename = "clave_p12")]
    ClaveP12,
    #[serde(rename = "clave_tecnica")]
    ClaveTecnica,
    #[serde(rename = "maticerts_token")]
    MaticertsToken,
}

impl TipoSecreto {
    pub fn desde_str(valor: &str) -> Result<Self, DomainError> {
        match valor {
            "matias_token" => Ok(Self::MatiasToken),
            "certificado_p12" => Ok(Self::CertificadoP12),
            "clave_p12" => Ok(Self::ClaveP12),
            "clave_tecnica" => Ok(Self::ClaveTecnica),
            "maticerts_token" => Ok(Self::MaticertsToken),
            _ => Err(DomainError::TipoSecretoInvalido(valor.to_owned())),
        }
    }

    pub fn como_str(&self) -> &'static str {
        match self {
            Self::MatiasToken => "matias_token",
            Self::CertificadoP12 => "certificado_p12",
            Self::ClaveP12 => "clave_p12",
            Self::ClaveTecnica => "clave_tecnica",
            Self::MaticertsToken => "maticerts_token",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Empresa {
    pub id: Uuid,
    pub nit: String,
    pub dv: String,
    pub razon_social: String,
    pub ambiente: Ambiente,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MembresiaEmpresa {
    pub empresa: Empresa,
    pub rol: RolEmpresa,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsuarioAutenticado {
    pub usuario_id: Uuid,
    pub email: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ContextoTenant {
    empresa_id: Option<Uuid>,
    usuario_id: Option<Uuid>,
}

impl ContextoTenant {
    pub const fn solo_usuario(usuario_id: Uuid) -> Self {
        Self {
            empresa_id: None,
            usuario_id: Some(usuario_id),
        }
    }

    pub const fn solo_empresa(empresa_id: Uuid) -> Self {
        Self {
            empresa_id: Some(empresa_id),
            usuario_id: None,
        }
    }

    pub const fn empresa_y_usuario(empresa_id: Uuid, usuario_id: Uuid) -> Self {
        Self {
            empresa_id: Some(empresa_id),
            usuario_id: Some(usuario_id),
        }
    }

    pub const fn vacio() -> Self {
        Self {
            empresa_id: None,
            usuario_id: None,
        }
    }

    pub const fn empresa_id(&self) -> Option<Uuid> {
        self.empresa_id
    }

    pub const fn usuario_id(&self) -> Option<Uuid> {
        self.usuario_id
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct EstadoEmision {
    pub puede_emitir: bool,
    pub motivo_bloqueo: Option<&'static str>,
    pub puede_ver_historial_proveedor: bool,
}

impl EstadoEmision {
    pub fn evaluar(rol: RolEmpresa, tiene_token_proveedor: bool, tiene_resolucion: bool) -> Self {
        Self::evaluar_condiciones(
            rol.puede_escribir_facturas(),
            tiene_token_proveedor,
            tiene_resolucion,
        )
    }

    pub(crate) const fn evaluar_condiciones(
        puede_escribir_facturas: bool,
        tiene_token_proveedor: bool,
        tiene_resolucion: bool,
    ) -> Self {
        let puede_ver_historial_proveedor = tiene_token_proveedor;
        if !puede_escribir_facturas {
            return Self {
                puede_emitir: false,
                motivo_bloqueo: Some("rol_sin_permiso"),
                puede_ver_historial_proveedor,
            };
        }
        if !tiene_token_proveedor {
            return Self {
                puede_emitir: false,
                motivo_bloqueo: Some("falta_token_proveedor"),
                puede_ver_historial_proveedor: false,
            };
        }
        if !tiene_resolucion {
            return Self {
                puede_emitir: false,
                motivo_bloqueo: Some("falta_resolucion"),
                puede_ver_historial_proveedor: true,
            };
        }
        Self {
            puede_emitir: true,
            motivo_bloqueo: None,
            puede_ver_historial_proveedor: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ErrorEmpresaActiva {
    #[error("el usuario no tiene empresas asociadas")]
    SinEmpresas,
    #[error("el usuario tiene varias empresas asociadas")]
    VariasEmpresas,
}

pub fn resolver_empresa_unica(membresias: &[MembresiaEmpresa]) -> Result<Uuid, ErrorEmpresaActiva> {
    match membresias {
        [] => Err(ErrorEmpresaActiva::SinEmpresas),
        [unica] => Ok(unica.empresa.id),
        _ => Err(ErrorEmpresaActiva::VariasEmpresas),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empresa_de_prueba(id: Uuid) -> Empresa {
        Empresa {
            id,
            nit: "900123456".to_owned(),
            dv: "7".to_owned(),
            razon_social: "Empresa Demo SAS".to_owned(),
            ambiente: Ambiente::Habilitacion,
        }
    }

    fn membresia_de_prueba(id: Uuid, rol: RolEmpresa) -> MembresiaEmpresa {
        MembresiaEmpresa {
            empresa: empresa_de_prueba(id),
            rol,
        }
    }

    #[test]
    fn ambiente_convierte_desde_y_hacia_db_y_api() {
        assert_eq!(
            Ambiente::desde_db("habilitacion"),
            Ok(Ambiente::Habilitacion)
        );
        assert_eq!(Ambiente::desde_db("produccion"), Ok(Ambiente::Produccion));
        assert_eq!(
            Ambiente::desde_db("sandbox"),
            Err(DomainError::AmbienteInvalido("sandbox".to_owned()))
        );

        assert_eq!(Ambiente::Habilitacion.como_db(), "habilitacion");
        assert_eq!(Ambiente::Produccion.como_db(), "produccion");
        assert_eq!(Ambiente::Habilitacion.como_api(), "sandbox");
        assert_eq!(Ambiente::Produccion.como_api(), "production");
    }

    #[test]
    fn tipo_secreto_convierte_desde_y_hacia_str() {
        assert_eq!(
            TipoSecreto::desde_str("matias_token"),
            Ok(TipoSecreto::MatiasToken)
        );
        assert_eq!(
            TipoSecreto::desde_str("certificado_p12"),
            Ok(TipoSecreto::CertificadoP12)
        );
        assert_eq!(
            TipoSecreto::desde_str("clave_p12"),
            Ok(TipoSecreto::ClaveP12)
        );
        assert_eq!(
            TipoSecreto::desde_str("otro"),
            Err(DomainError::TipoSecretoInvalido("otro".to_owned()))
        );

        assert_eq!(TipoSecreto::MatiasToken.como_str(), "matias_token");
        assert_eq!(TipoSecreto::CertificadoP12.como_str(), "certificado_p12");
        assert_eq!(TipoSecreto::ClaveP12.como_str(), "clave_p12");
    }

    #[test]
    fn tipo_secreto_nuevos_valores_convierten_desde_y_hacia_str() {
        assert_eq!(
            TipoSecreto::desde_str("clave_tecnica"),
            Ok(TipoSecreto::ClaveTecnica)
        );
        assert_eq!(
            TipoSecreto::desde_str("maticerts_token"),
            Ok(TipoSecreto::MaticertsToken)
        );
        assert_eq!(TipoSecreto::ClaveTecnica.como_str(), "clave_tecnica");
        assert_eq!(TipoSecreto::MaticertsToken.como_str(), "maticerts_token");

        for tipo in [TipoSecreto::ClaveTecnica, TipoSecreto::MaticertsToken] {
            assert_eq!(TipoSecreto::desde_str(tipo.como_str()), Ok(tipo));
        }
    }

    #[test]
    fn rol_empresa_convierte_desde_y_hacia_str() {
        assert_eq!("admin".parse::<RolEmpresa>(), Ok(RolEmpresa::Admin));
        assert_eq!(
            "facturador".parse::<RolEmpresa>(),
            Ok(RolEmpresa::Facturador)
        );
        assert_eq!(
            "operador".parse::<RolEmpresa>(),
            Err(DomainError::RolInvalido("operador".to_owned()))
        );
        assert_eq!(RolEmpresa::Admin.as_str(), "admin");
        assert_eq!(RolEmpresa::Facturador.as_str(), "facturador");
        assert!("solo_lectura".parse::<RolEmpresa>().is_err());
        assert!(RolEmpresa::Admin.puede_escribir_facturas());
    }

    #[test]
    fn contexto_tenant_construye_y_expone_ids() {
        let empresa_id = Uuid::new_v4();
        let usuario_id = Uuid::new_v4();

        let vacio = ContextoTenant::vacio();
        assert_eq!(vacio.empresa_id(), None);
        assert_eq!(vacio.usuario_id(), None);

        let solo_usuario = ContextoTenant::solo_usuario(usuario_id);
        assert_eq!(solo_usuario.empresa_id(), None);
        assert_eq!(solo_usuario.usuario_id(), Some(usuario_id));

        let solo_empresa = ContextoTenant::solo_empresa(empresa_id);
        assert_eq!(solo_empresa.empresa_id(), Some(empresa_id));
        assert_eq!(solo_empresa.usuario_id(), None);

        let ambos = ContextoTenant::empresa_y_usuario(empresa_id, usuario_id);
        assert_eq!(ambos.empresa_id(), Some(empresa_id));
        assert_eq!(ambos.usuario_id(), Some(usuario_id));
    }

    #[test]
    fn estado_emision_evaluar_cubre_todas_las_banderas() {
        let casos = [
            (false, false, false, false, Some("rol_sin_permiso"), false),
            (false, false, true, false, Some("rol_sin_permiso"), false),
            (false, true, false, false, Some("rol_sin_permiso"), true),
            (false, true, true, false, Some("rol_sin_permiso"), true),
            (
                true,
                false,
                false,
                false,
                Some("falta_token_proveedor"),
                false,
            ),
            (
                true,
                false,
                true,
                false,
                Some("falta_token_proveedor"),
                false,
            ),
            (true, true, false, false, Some("falta_resolucion"), true),
            (true, true, true, true, None, true),
        ];
        for (escribe, token, res, emite, motivo, historial) in casos {
            let estado = EstadoEmision::evaluar_condiciones(escribe, token, res);
            assert_eq!(
                estado.puede_emitir, emite,
                "emite escribe={escribe} token={token} res={res}"
            );
            assert_eq!(estado.motivo_bloqueo, motivo);
            assert_eq!(estado.puede_ver_historial_proveedor, historial);
        }
    }

    #[test]
    fn estado_emision_evaluar_admin_y_facturador_emiten_con_token_y_resolucion() {
        for rol in [RolEmpresa::Admin, RolEmpresa::Facturador] {
            let listo = EstadoEmision::evaluar(rol, true, true);
            assert!(listo.puede_emitir);
            assert_eq!(listo.motivo_bloqueo, None);
            assert!(listo.puede_ver_historial_proveedor);
            let sin_token = EstadoEmision::evaluar(rol, false, true);
            assert_eq!(sin_token.motivo_bloqueo, Some("falta_token_proveedor"));
        }
    }

    #[test]
    fn resolver_empresa_unica_valida_cantidad_de_membresias() {
        let id_uno = Uuid::new_v4();
        let id_dos = Uuid::new_v4();

        assert_eq!(
            resolver_empresa_unica(&[]),
            Err(ErrorEmpresaActiva::SinEmpresas)
        );

        let una = [membresia_de_prueba(id_uno, RolEmpresa::Admin)];
        assert_eq!(resolver_empresa_unica(&una), Ok(id_uno));

        let varias = [
            membresia_de_prueba(id_uno, RolEmpresa::Admin),
            membresia_de_prueba(id_dos, RolEmpresa::Facturador),
        ];
        assert_eq!(
            resolver_empresa_unica(&varias),
            Err(ErrorEmpresaActiva::VariasEmpresas)
        );
    }
}
