use std::collections::BTreeMap;
use std::fmt;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;
use uuid::Uuid;
use zeroize::Zeroize;

use crate::facturas::ErrorCampo;
use crate::{Ambiente, RolEmpresa};

const LONGITUD_MINIMA_NIT: usize = 6;
const LONGITUD_MAXIMA_NIT: usize = 15;
const LONGITUD_MAXIMA_TOKEN: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AmbientePublico {
    Sandbox,
    Production,
}

impl From<Ambiente> for AmbientePublico {
    fn from(ambiente: Ambiente) -> Self {
        match ambiente {
            Ambiente::Habilitacion => Self::Sandbox,
            Ambiente::Produccion => Self::Production,
        }
    }
}

impl From<AmbientePublico> for Ambiente {
    fn from(ambiente: AmbientePublico) -> Self {
        match ambiente {
            AmbientePublico::Sandbox => Self::Habilitacion,
            AmbientePublico::Production => Self::Produccion,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatosResolucion {
    pub number: String,
    pub prefix: String,
    pub range_from: i64,
    pub range_to: i64,
    pub valid_from: NaiveDate,
    pub valid_to: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatosEmpresa {
    pub nit: String,
    pub dv: String,
    pub legal_name: String,
    pub environment: AmbientePublico,
    #[serde(default)]
    pub regime: Option<String>,
    #[serde(default)]
    pub logo_url: Option<String>,
    #[serde(default)]
    pub contact_email: Option<String>,
    #[serde(default)]
    pub contact_phone: Option<String>,
    #[serde(default)]
    pub contact_address: Option<String>,
    #[serde(default)]
    pub maticerts_account_id: Option<i64>,
    #[serde(default)]
    pub resolution: Option<DatosResolucion>,
    #[serde(default)]
    pub credit_note_resolution: Option<DatosResolucion>,
    #[serde(default)]
    pub debit_note_resolution: Option<DatosResolucion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NuevaEmpresa {
    pub nit: String,
    pub dv: String,
    pub legal_name: String,
    #[serde(default = "ambiente_de_creacion")]
    pub environment: AmbientePublico,
    #[serde(default)]
    pub regime: Option<String>,
    #[serde(default)]
    pub logo_url: Option<String>,
    #[serde(default)]
    pub contact_email: Option<String>,
    #[serde(default)]
    pub contact_phone: Option<String>,
    #[serde(default)]
    pub contact_address: Option<String>,
    #[serde(default)]
    pub maticerts_account_id: Option<i64>,
    #[serde(default)]
    pub resolution: Option<DatosResolucion>,
    #[serde(default)]
    pub credit_note_resolution: Option<DatosResolucion>,
    #[serde(default)]
    pub debit_note_resolution: Option<DatosResolucion>,
}

fn ambiente_de_creacion() -> AmbientePublico {
    AmbientePublico::Sandbox
}

impl From<NuevaEmpresa> for DatosEmpresa {
    fn from(nueva: NuevaEmpresa) -> Self {
        Self {
            nit: nueva.nit,
            dv: nueva.dv,
            legal_name: nueva.legal_name,
            environment: nueva.environment,
            regime: nueva.regime,
            logo_url: nueva.logo_url,
            contact_email: nueva.contact_email,
            contact_phone: nueva.contact_phone,
            contact_address: nueva.contact_address,
            maticerts_account_id: nueva.maticerts_account_id,
            resolution: nueva.resolution,
            credit_note_resolution: nueva.credit_note_resolution,
            debit_note_resolution: nueva.debit_note_resolution,
        }
    }
}

fn resolucion_enviada<'de, D>(
    deserializador: D,
) -> Result<Option<Option<DatosResolucion>>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::deserialize(deserializador).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CuerpoCambiosEmpresa {
    nit: String,
    dv: String,
    legal_name: String,
    environment: AmbientePublico,
    #[serde(default)]
    regime: Option<String>,
    #[serde(default)]
    logo_url: Option<String>,
    #[serde(default)]
    contact_email: Option<String>,
    #[serde(default)]
    contact_phone: Option<String>,
    #[serde(default)]
    contact_address: Option<String>,
    #[serde(default)]
    maticerts_account_id: Option<i64>,
    #[serde(default)]
    resolution: Option<DatosResolucion>,
    #[serde(default, deserialize_with = "resolucion_enviada")]
    credit_note_resolution: Option<Option<DatosResolucion>>,
    #[serde(default, deserialize_with = "resolucion_enviada")]
    debit_note_resolution: Option<Option<DatosResolucion>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(from = "CuerpoCambiosEmpresa")]
pub struct CambiosEmpresa {
    pub datos: DatosEmpresa,
    conserva_resolucion_nc: bool,
    conserva_resolucion_nd: bool,
}

impl From<CuerpoCambiosEmpresa> for CambiosEmpresa {
    fn from(cuerpo: CuerpoCambiosEmpresa) -> Self {
        Self {
            conserva_resolucion_nc: cuerpo.credit_note_resolution.is_none(),
            conserva_resolucion_nd: cuerpo.debit_note_resolution.is_none(),
            datos: DatosEmpresa {
                nit: cuerpo.nit,
                dv: cuerpo.dv,
                legal_name: cuerpo.legal_name,
                environment: cuerpo.environment,
                regime: cuerpo.regime,
                logo_url: cuerpo.logo_url,
                contact_email: cuerpo.contact_email,
                contact_phone: cuerpo.contact_phone,
                contact_address: cuerpo.contact_address,
                maticerts_account_id: cuerpo.maticerts_account_id,
                resolution: cuerpo.resolution,
                credit_note_resolution: cuerpo.credit_note_resolution.flatten(),
                debit_note_resolution: cuerpo.debit_note_resolution.flatten(),
            },
        }
    }
}

impl CambiosEmpresa {
    pub fn validar(self) -> Result<Self, Vec<ErrorCampo>> {
        Ok(Self {
            datos: self.datos.validar()?,
            ..self
        })
    }

    pub fn aplicar_a(self, anterior: &DatosEmpresa) -> DatosEmpresa {
        let mut datos = self.datos;
        if self.conserva_resolucion_nc {
            datos
                .credit_note_resolution
                .clone_from(&anterior.credit_note_resolution);
        }
        if self.conserva_resolucion_nd {
            datos
                .debit_note_resolution
                .clone_from(&anterior.debit_note_resolution);
        }
        datos
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NuevoUsuario {
    pub user_id: Uuid,
    pub role: RolEmpresa,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CambioUsuario {
    #[serde(default)]
    pub role: Option<RolEmpresa>,
    #[serde(default)]
    pub active: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UsuarioEmpresa {
    pub user_id: Uuid,
    pub role: RolEmpresa,
    pub active: bool,
    pub email: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EmpresaDetalle {
    pub id: Uuid,
    #[serde(flatten)]
    pub datos: DatosEmpresa,
}

pub struct TokenProveedor(String);

impl TokenProveedor {
    pub fn exponer(&self) -> &[u8] {
        self.0.trim().as_bytes()
    }

    fn es_valido(&self) -> bool {
        let limpio = self.0.trim();
        !limpio.is_empty()
            && limpio.len() <= LONGITUD_MAXIMA_TOKEN
            && limpio.bytes().all(|byte| byte.is_ascii_graphic())
    }
}

impl<'de> Deserialize<'de> for TokenProveedor {
    fn deserialize<D: Deserializer<'de>>(deserializador: D) -> Result<Self, D::Error> {
        String::deserialize(deserializador).map(Self)
    }
}

impl fmt::Debug for TokenProveedor {
    fn fmt(&self, formateador: &mut fmt::Formatter<'_>) -> fmt::Result {
        formateador.write_str("[REDACTADO]")
    }
}

impl Drop for TokenProveedor {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NuevoToken {
    pub token: TokenProveedor,
    pub environment: AmbientePublico,
}

impl NuevoToken {
    pub fn validar(self) -> Result<Self, Vec<ErrorCampo>> {
        let mut revision = Revision::nueva();
        revision.exigir(
            self.token.es_valido(),
            &["token"],
            "El token no puede estar vacío ni tener espacios, y admite hasta 4096 caracteres.",
        );
        revision.terminar(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModoConexion {
    Manual,
    CasaSoftware,
}

impl ModoConexion {
    pub fn desde_db(valor: &str) -> Self {
        match valor {
            "casa_software" => Self::CasaSoftware,
            _ => Self::Manual,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoAprovisionamiento {
    NoAplica,
    Pendiente,
    Conectado,
    ErrorReintentable,
    ErrorRequiereRevision,
}

impl EstadoAprovisionamiento {
    pub fn como_db(self) -> &'static str {
        match self {
            Self::NoAplica => "no_aplica",
            Self::Pendiente => "pendiente",
            Self::Conectado => "conectado",
            Self::ErrorReintentable => "error_reintentable",
            Self::ErrorRequiereRevision => "error_requiere_revision",
        }
    }

    pub fn desde_db(valor: &str) -> Self {
        match valor {
            "pendiente" => Self::Pendiente,
            "conectado" => Self::Conectado,
            "error_reintentable" => Self::ErrorReintentable,
            "error_requiere_revision" => Self::ErrorRequiereRevision,
            _ => Self::NoAplica,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EstadoToken {
    pub configured: bool,
    pub environment: Option<AmbientePublico>,
    pub updated_at: Option<DateTime<Utc>>,
    pub connection_mode: ModoConexion,
    pub casa_software_available: bool,
    pub provisioning_status: EstadoAprovisionamiento,
    pub provisioning_error_code: Option<String>,
    pub has_client_uuid: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EmpresaResumen {
    pub id: Uuid,
    pub nit: String,
    pub dv: String,
    pub legal_name: String,
    pub environment: AmbientePublico,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RegistroAuditoria {
    pub actor_id: Uuid,
    pub actor_type: String,
    pub action: String,
    pub detail: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EmpresaPlataforma {
    pub company: EmpresaDetalle,
    pub users: Vec<UsuarioEmpresa>,
    pub matias_token: EstadoToken,
    pub invoices_by_status: BTreeMap<String, i64>,
    pub audit: Vec<RegistroAuditoria>,
}

struct Revision {
    errores: Vec<ErrorCampo>,
}

impl Revision {
    fn nueva() -> Self {
        Self {
            errores: Vec::new(),
        }
    }

    fn exigir(&mut self, condicion: bool, campo: &[&str], mensaje: &str) {
        if !condicion {
            let mut loc = vec![json!("body")];
            loc.extend(campo.iter().map(|segmento| json!(segmento)));
            self.errores.push(ErrorCampo::nuevo(loc, mensaje));
        }
    }

    fn terminar<T>(self, valor: T) -> Result<T, Vec<ErrorCampo>> {
        if self.errores.is_empty() {
            Ok(valor)
        } else {
            Err(self.errores)
        }
    }
}

fn opcional(valor: Option<String>) -> Option<String> {
    valor
        .map(|texto| texto.trim().to_owned())
        .filter(|texto| !texto.is_empty())
}

fn cabe(valor: &Option<String>, maximo: usize) -> bool {
    valor
        .as_ref()
        .is_none_or(|texto| texto.chars().count() <= maximo)
}

fn correo_con_forma_valida(correo: &str) -> bool {
    !correo.chars().any(char::is_whitespace)
        && correo
            .split_once('@')
            .is_some_and(|(usuario, dominio)| !usuario.is_empty() && dominio.contains('.'))
}

fn solo_digitos(valor: &str) -> bool {
    !valor.is_empty() && valor.chars().all(|c| c.is_ascii_digit())
}

pub fn nit_sin_digito_verificacion(crudo: &str) -> Option<String> {
    let base = crudo.split('-').next().unwrap_or_default();
    let nit: String = base
        .chars()
        .filter(|caracter| *caracter != '.' && !caracter.is_whitespace())
        .collect();
    (!nit.is_empty() && solo_digitos(&nit)).then_some(nit)
}

fn nit_valido(nit: &str) -> bool {
    solo_digitos(nit)
        && (LONGITUD_MINIMA_NIT..=LONGITUD_MAXIMA_NIT).contains(&nit.len())
        && !nit.starts_with('0')
}

impl DatosEmpresa {
    pub fn validar(self) -> Result<Self, Vec<ErrorCampo>> {
        let datos = self.normalizar();
        let revision = datos.revisar();
        revision.terminar(datos)
    }

    pub fn validar_creacion(self) -> Result<Self, Vec<ErrorCampo>> {
        let datos = self.normalizar();
        let mut revision = datos.revisar();
        revision.exigir(
            datos.environment == AmbientePublico::Sandbox,
            &["environment"],
            "La empresa se crea en el ambiente de pruebas.",
        );
        revision.terminar(datos)
    }

    fn revisar(&self) -> Revision {
        let mut revision = Revision::nueva();
        self.revisar_identidad(&mut revision);
        self.revisar_contacto(&mut revision);
        if let Some(resolucion) = &self.resolution {
            resolucion.revisar("resolution", &mut revision);
        }
        if let Some(resolucion) = &self.credit_note_resolution {
            resolucion.revisar("credit_note_resolution", &mut revision);
        }
        if let Some(resolucion) = &self.debit_note_resolution {
            resolucion.revisar("debit_note_resolution", &mut revision);
        }
        revision
    }

    fn normalizar(self) -> Self {
        Self {
            nit: self.nit.trim().to_owned(),
            dv: self.dv.trim().to_owned(),
            legal_name: self.legal_name.trim().to_owned(),
            regime: opcional(self.regime),
            logo_url: opcional(self.logo_url),
            contact_email: opcional(self.contact_email),
            contact_phone: opcional(self.contact_phone),
            contact_address: opcional(self.contact_address),
            resolution: self.resolution.map(DatosResolucion::normalizar),
            credit_note_resolution: self.credit_note_resolution.map(DatosResolucion::normalizar),
            debit_note_resolution: self.debit_note_resolution.map(DatosResolucion::normalizar),
            ..self
        }
    }

    fn revisar_identidad(&self, revision: &mut Revision) {
        revision.exigir(
            nit_valido(&self.nit),
            &["nit"],
            "El NIT debe tener de 6 a 15 dígitos, sin puntos, guion ni dígito de verificación.",
        );
        revision.exigir(
            self.dv.len() == 1 && solo_digitos(&self.dv),
            &["dv"],
            "El dígito de verificación debe ser un solo dígito.",
        );
        let largo = self.legal_name.chars().count();
        revision.exigir(
            (1..=200).contains(&largo),
            &["legal_name"],
            "La razón social es obligatoria y admite hasta 200 caracteres.",
        );
    }

    fn revisar_contacto(&self, revision: &mut Revision) {
        revision.exigir(
            cabe(&self.regime, 100),
            &["regime"],
            "Máximo 100 caracteres.",
        );
        revision.exigir(
            self.logo_url
                .as_ref()
                .is_none_or(|url| url.starts_with("https://") && url.len() <= 500),
            &["logo_url"],
            "El logo debe ser una dirección https de hasta 500 caracteres.",
        );
        revision.exigir(
            self.contact_email
                .as_ref()
                .is_none_or(|correo| correo_con_forma_valida(correo) && correo.len() <= 200),
            &["contact_email"],
            "Correo de contacto inválido.",
        );
        revision.exigir(
            cabe(&self.contact_phone, 50),
            &["contact_phone"],
            "Máximo 50 caracteres.",
        );
        revision.exigir(
            cabe(&self.contact_address, 200),
            &["contact_address"],
            "Máximo 200 caracteres.",
        );
        revision.exigir(
            self.maticerts_account_id.is_none_or(|id| id > 0),
            &["maticerts_account_id"],
            "La cuenta de certificados debe ser un número positivo.",
        );
    }
}

impl DatosResolucion {
    fn normalizar(self) -> Self {
        Self {
            number: self.number.trim().to_owned(),
            prefix: self.prefix.trim().to_owned(),
            ..self
        }
    }

    fn revisar(&self, campo: &str, revision: &mut Revision) {
        revision.exigir(
            solo_digitos(&self.number) && self.number.len() <= 30,
            &[campo, "number"],
            "El número de resolución debe tener solo dígitos.",
        );
        revision.exigir(
            (1..=10).contains(&self.prefix.len())
                && self.prefix.chars().all(|c| c.is_ascii_alphanumeric()),
            &[campo, "prefix"],
            "El prefijo admite de 1 a 10 letras o números.",
        );
        revision.exigir(
            self.range_from >= 1,
            &[campo, "range_from"],
            "El rango inicial debe ser mayor que cero.",
        );
        revision.exigir(
            self.range_to >= self.range_from,
            &[campo, "range_to"],
            "El rango final no puede ser menor que el inicial.",
        );
        revision.exigir(
            self.valid_to >= self.valid_from,
            &[campo, "valid_to"],
            "La vigencia no puede terminar antes de empezar.",
        );
    }
}

impl NuevoUsuario {
    pub fn validar(self) -> Result<Self, Vec<ErrorCampo>> {
        let usuario = Self {
            email: opcional(self.email),
            name: opcional(self.name),
            ..self
        };
        let mut revision = Revision::nueva();
        revision.exigir(
            !usuario.user_id.is_nil(),
            &["user_id"],
            "Identificador de usuario inválido.",
        );
        revision.exigir(
            usuario
                .email
                .as_ref()
                .is_none_or(|correo| correo_con_forma_valida(correo) && correo.len() <= 200),
            &["email"],
            "Correo inválido.",
        );
        revision.exigir(
            cabe(&usuario.name, 200),
            &["name"],
            "Máximo 200 caracteres.",
        );
        revision.terminar(usuario)
    }
}

impl CambioUsuario {
    pub fn validar(self) -> Result<Self, Vec<ErrorCampo>> {
        let mut revision = Revision::nueva();
        revision.exigir(
            self.role.is_some() || self.active.is_some(),
            &[],
            "Indica el rol o el estado que quieres cambiar.",
        );
        revision.terminar(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn datos() -> DatosEmpresa {
        DatosEmpresa {
            nit: " 900123456 ".to_owned(),
            dv: "8".to_owned(),
            legal_name: "Empresa Ficticia SAS".to_owned(),
            environment: AmbientePublico::Sandbox,
            regime: Some("  ".to_owned()),
            logo_url: None,
            contact_email: None,
            contact_phone: None,
            contact_address: None,
            maticerts_account_id: None,
            resolution: None,
            credit_note_resolution: None,
            debit_note_resolution: None,
        }
    }

    fn campos(errores: Vec<ErrorCampo>) -> Vec<String> {
        errores
            .into_iter()
            .map(|error| {
                error
                    .loc
                    .iter()
                    .skip(1)
                    .map(|v| v.as_str().unwrap_or_default().to_owned())
                    .collect::<Vec<_>>()
                    .join(".")
            })
            .collect()
    }

    #[test]
    fn normaliza_espacios_y_campos_opcionales_vacios() {
        let validos = datos().validar().expect("validos");
        assert_eq!(validos.nit, "900123456");
        assert_eq!(validos.regime, None);
    }

    #[test]
    fn rechaza_nit_dv_y_resolucion_invalidos() {
        for nit in ["900.123.456", "900123456-8", "12345", "0900123456", ""] {
            let mut invalidos = datos();
            invalidos.nit = nit.to_owned();
            assert_eq!(campos(invalidos.validar().unwrap_err()), ["nit"], "{nit}");
        }
        let mut invalidos = datos();
        invalidos.dv = "12".to_owned();
        invalidos.resolution = Some(DatosResolucion {
            number: "18760000001".to_owned(),
            prefix: "SE TT".to_owned(),
            range_from: 10,
            range_to: 5,
            valid_from: NaiveDate::from_ymd_opt(2026, 2, 1).expect("fecha"),
            valid_to: NaiveDate::from_ymd_opt(2026, 1, 1).expect("fecha"),
        });
        assert_eq!(
            campos(invalidos.validar().unwrap_err()),
            [
                "dv",
                "resolution.prefix",
                "resolution.range_to",
                "resolution.valid_to"
            ]
        );
    }

    #[test]
    fn el_token_se_recorta_se_valida_y_no_aparece_en_debug() {
        let nuevo: NuevoToken = serde_json::from_value(serde_json::json!({
            "token": "  ficticio-abc  ",
            "environment": "sandbox"
        }))
        .expect("deserializa");
        assert!(!format!("{nuevo:?}").contains("ficticio-abc"));
        assert_eq!(
            nuevo.validar().expect("valido").token.exponer(),
            b"ficticio-abc"
        );
        for invalido in ["", "  ", "con espacio", "ñ"] {
            let nuevo = NuevoToken {
                token: TokenProveedor(invalido.to_owned()),
                environment: AmbientePublico::Sandbox,
            };
            assert!(nuevo.validar().is_err(), "{invalido}");
        }
    }

    #[test]
    fn el_nit_se_normaliza_sin_puntos_ni_digito_de_verificacion() {
        for crudo in ["900123456", " 900.123.456 ", "900123456-8", "900.123.456-8"] {
            assert_eq!(
                nit_sin_digito_verificacion(crudo).as_deref(),
                Some("900123456"),
                "{crudo}"
            );
        }
        for invalido in ["", "-8", "NIT900123456", "900,123,456"] {
            assert_eq!(nit_sin_digito_verificacion(invalido), None, "{invalido}");
        }
    }

    #[test]
    fn un_cambio_de_usuario_vacio_no_es_valido() {
        let vacio = CambioUsuario {
            role: None,
            active: None,
        };
        assert!(vacio.validar().is_err());
    }

    #[test]
    fn valida_y_normaliza_credit_note_resolution() {
        let mut valido = datos();
        valido.credit_note_resolution = Some(DatosResolucion {
            number: " 18769999999 ".to_owned(),
            prefix: " NC ".to_owned(),
            range_from: 1,
            range_to: 500,
            valid_from: NaiveDate::from_ymd_opt(2026, 1, 1).expect("fecha"),
            valid_to: NaiveDate::from_ymd_opt(2026, 12, 31).expect("fecha"),
        });
        let normalizado = valido.validar().expect("valido");
        let nc = normalizado.credit_note_resolution.expect("nc");
        assert_eq!(nc.number, "18769999999");
        assert_eq!(nc.prefix, "NC");

        let mut invalido = datos();
        invalido.credit_note_resolution = Some(DatosResolucion {
            number: "ABC".to_owned(),
            prefix: "NC-1".to_owned(),
            range_from: 0,
            range_to: 10,
            valid_from: NaiveDate::from_ymd_opt(2026, 5, 1).expect("fecha"),
            valid_to: NaiveDate::from_ymd_opt(2026, 4, 1).expect("fecha"),
        });
        assert_eq!(
            campos(invalido.validar().unwrap_err()),
            [
                "credit_note_resolution.number",
                "credit_note_resolution.prefix",
                "credit_note_resolution.range_from",
                "credit_note_resolution.valid_to"
            ]
        );
    }

    #[test]
    fn valida_y_normaliza_debit_note_resolution() {
        let mut valido = datos();
        valido.debit_note_resolution = Some(DatosResolucion {
            number: " 18768888888 ".to_owned(),
            prefix: " ND ".to_owned(),
            range_from: 1,
            range_to: 500,
            valid_from: NaiveDate::from_ymd_opt(2026, 1, 1).expect("fecha"),
            valid_to: NaiveDate::from_ymd_opt(2026, 12, 31).expect("fecha"),
        });
        let normalizado = valido.validar().expect("valido");
        let nd = normalizado.debit_note_resolution.expect("nd");
        assert_eq!(nd.number, "18768888888");
        assert_eq!(nd.prefix, "ND");

        let mut invalido = datos();
        invalido.debit_note_resolution = Some(DatosResolucion {
            number: "ABC".to_owned(),
            prefix: "ND-1".to_owned(),
            range_from: 0,
            range_to: 10,
            valid_from: NaiveDate::from_ymd_opt(2026, 5, 1).expect("fecha"),
            valid_to: NaiveDate::from_ymd_opt(2026, 4, 1).expect("fecha"),
        });
        assert_eq!(
            campos(invalido.validar().unwrap_err()),
            [
                "debit_note_resolution.number",
                "debit_note_resolution.prefix",
                "debit_note_resolution.range_from",
                "debit_note_resolution.valid_to"
            ]
        );
    }
}
