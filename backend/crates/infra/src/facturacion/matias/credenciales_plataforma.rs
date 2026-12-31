use coral_domain::Ambiente;
use uuid::Uuid;
use zeroize::Zeroize;

use super::super::DisponibilidadCasaSoftware;
use super::token::TokenMatias;

const ENV_TOKEN_SANDBOX: &str = "CORAL_MATIAS_CASA_SOFTWARE_TOKEN_SANDBOX";
const ENV_TOKEN_PRODUCCION: &str = "CORAL_MATIAS_CASA_SOFTWARE_TOKEN_PRODUCCION";
const ENV_UUID_SANDBOX: &str = "CORAL_MATIAS_CASA_SOFTWARE_COMPANY_UUID_SANDBOX";
const ENV_UUID_PRODUCCION: &str = "CORAL_MATIAS_CASA_SOFTWARE_COMPANY_UUID_PRODUCCION";

#[derive(Debug, Clone)]
pub(super) struct CredencialPlataforma {
    pub(super) token: TokenMatias,
    pub(super) empresa_principal: Option<Uuid>,
}

#[derive(Debug, Clone, Default)]
pub struct CredencialesCasaSoftware {
    habilitacion: Option<CredencialPlataforma>,
    produccion: Option<CredencialPlataforma>,
}

impl CredencialesCasaSoftware {
    pub fn desde_entorno() -> Self {
        Self::desde_lookup(|nombre| std::env::var(nombre).ok())
    }

    pub fn desde_lookup(obtener: impl Fn(&str) -> Option<String>) -> Self {
        Self {
            habilitacion: leer(&obtener, ENV_TOKEN_SANDBOX, ENV_UUID_SANDBOX),
            produccion: leer(&obtener, ENV_TOKEN_PRODUCCION, ENV_UUID_PRODUCCION),
        }
    }

    pub fn disponibilidad(&self) -> DisponibilidadCasaSoftware {
        DisponibilidadCasaSoftware {
            habilitacion: self.habilitacion.is_some(),
            produccion: self.produccion.is_some(),
        }
    }

    pub(super) fn para(&self, ambiente: Ambiente) -> Option<&CredencialPlataforma> {
        match ambiente {
            Ambiente::Habilitacion => self.habilitacion.as_ref(),
            Ambiente::Produccion => self.produccion.as_ref(),
        }
    }
}

fn leer(
    obtener: &impl Fn(&str) -> Option<String>,
    variable_token: &'static str,
    variable_uuid: &'static str,
) -> Option<CredencialPlataforma> {
    let mut crudo = obtener(variable_token).filter(|valor| !valor.trim().is_empty())?;
    let token = TokenMatias::nuevo(&crudo);
    crudo.zeroize();
    let Ok(token) = token else {
        tracing::warn!(
            operacion = "configurar_casa_software",
            variable = variable_token,
            "token de plataforma ignorado por formato invalido"
        );
        return None;
    };
    let empresa_principal = leer_uuid(obtener, variable_uuid);
    tracing::info!(
        operacion = "configurar_casa_software",
        variable = variable_token,
        "credencial de Casa de Software configurada"
    );
    Some(CredencialPlataforma {
        token,
        empresa_principal,
    })
}

fn leer_uuid(obtener: &impl Fn(&str) -> Option<String>, variable: &'static str) -> Option<Uuid> {
    let valor = obtener(variable).filter(|valor| !valor.trim().is_empty())?;
    let uuid = Uuid::parse_str(valor.trim()).ok();
    if uuid.is_none() {
        tracing::warn!(
            operacion = "configurar_casa_software",
            variable,
            "uuid de la empresa principal invalido; se consultara a Matias"
        );
    }
    uuid
}

#[cfg(test)]
mod tests {
    use super::*;

    const MARCA_PROCESO_HIJO: &str = "CORAL_PRUEBA_ENTORNO_CASA_SOFTWARE";
    const PRUEBA_ENTORNO: &str = concat!(
        module_path!(),
        "::desde_entorno_lee_las_credenciales_del_proceso"
    );

    #[test]
    fn desde_entorno_lee_las_credenciales_del_proceso() {
        if std::env::var_os(MARCA_PROCESO_HIJO).is_some() {
            let credenciales = CredencialesCasaSoftware::desde_entorno();
            assert_eq!(
                credenciales.disponibilidad(),
                DisponibilidadCasaSoftware {
                    habilitacion: true,
                    produccion: true
                }
            );
            let produccion = credenciales.para(Ambiente::Produccion).expect("produccion");
            assert_eq!(produccion.empresa_principal, Some(Uuid::from_u128(2)));
            return;
        }
        let (_, nombre) = PRUEBA_ENTORNO.split_once("::").expect("ruta de la prueba");
        let salida = std::process::Command::new(std::env::current_exe().expect("binario"))
            .args([nombre, "--exact", "--test-threads=1"])
            .env(MARCA_PROCESO_HIJO, "1")
            .env(ENV_TOKEN_SANDBOX, "token-ficticio-sandbox")
            .env(ENV_TOKEN_PRODUCCION, "token-ficticio-produccion")
            .env(ENV_UUID_SANDBOX, Uuid::from_u128(1).to_string())
            .env(ENV_UUID_PRODUCCION, Uuid::from_u128(2).to_string())
            .output()
            .expect("proceso hijo");
        let texto = String::from_utf8_lossy(&salida.stdout);
        assert!(salida.status.success(), "{texto}");
        assert!(texto.contains("1 passed"), "{texto}");
    }

    #[test]
    fn cada_ambiente_usa_solo_su_variable_y_no_expone_el_token() {
        let credenciales = CredencialesCasaSoftware::desde_lookup(|nombre| {
            (nombre == ENV_TOKEN_SANDBOX).then(|| "secreto-plataforma-ficticio".to_owned())
        });

        assert!(credenciales.para(Ambiente::Habilitacion).is_some());
        assert!(credenciales.para(Ambiente::Produccion).is_none());
        assert_eq!(
            credenciales.disponibilidad(),
            DisponibilidadCasaSoftware {
                habilitacion: true,
                produccion: false
            }
        );
        assert!(!format!("{credenciales:?}").contains("secreto-plataforma-ficticio"));
    }
}
