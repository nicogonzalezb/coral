use std::collections::HashMap;
use std::env;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;

use http::HeaderValue;
use thiserror::Error;
use uuid::Uuid;

const DIRECCION_POR_DEFECTO: &str = "127.0.0.1:8000";
const AUDIENCIA_POR_DEFECTO: &str = "authenticated";

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConfigError {
    #[error("falta la variable de entorno requerida: {0}")]
    VariableFaltante(&'static str),
    #[error("direccion de enlace invalida '{valor}'")]
    DireccionInvalida { valor: String },
    #[error("origen CORS invalido '{valor}'")]
    OrigenCorsInvalido { valor: String },
    #[error("la variable {0} debe ser un UUID")]
    IdentificadorInvalido(&'static str),
}

#[derive(Clone, PartialEq, Eq)]
pub struct Configuracion {
    pub database_url: String,
    pub bind_addr: SocketAddr,
    pub cors_origins: Vec<HeaderValue>,
    pub jwks_url: String,
    pub jwt_issuer: String,
    pub jwt_audience: String,
    pub bootstrap_admin_id: Option<Uuid>,
    pub static_dir: Option<PathBuf>,
}

impl fmt::Debug for Configuracion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Configuracion")
            .field("database_url", &"[REDACTED]")
            .field("bind_addr", &self.bind_addr)
            .field("cors_origins", &self.cors_origins)
            .field("jwks_url", &self.jwks_url)
            .field("jwt_issuer", &self.jwt_issuer)
            .field("jwt_audience", &self.jwt_audience)
            .field("bootstrap_admin_id", &self.bootstrap_admin_id)
            .field("static_dir", &self.static_dir)
            .finish()
    }
}

impl Configuracion {
    pub fn desde_entorno() -> Result<Self, ConfigError> {
        Self::desde_lookup(|nombre| env::var(nombre).ok())
    }

    pub fn desde_mapa(valores: &HashMap<&str, &str>) -> Result<Self, ConfigError> {
        Self::desde_lookup(|nombre| valores.get(nombre).map(|valor| (*valor).to_owned()))
    }

    pub fn desde_lookup<F>(mut obtener: F) -> Result<Self, ConfigError>
    where
        F: FnMut(&str) -> Option<String>,
    {
        let database_url = leer_requerida(&mut obtener, "DATABASE_URL")?;
        let jwks_url = leer_requerida(&mut obtener, "CORAL_JWKS_URL")?;
        let jwt_issuer = leer_requerida(&mut obtener, "CORAL_JWT_ISSUER")?;

        let bind_addr = resolver_bind_addr(&mut obtener)?;

        let cors_origins = match leer_opcional(&mut obtener, "CORAL_CORS_ORIGIN") {
            Some(raw) => parsear_origenes_cors(&raw)?,
            None => Vec::new(),
        };

        let jwt_audience = leer_opcional(&mut obtener, "CORAL_JWT_AUDIENCE")
            .unwrap_or_else(|| AUDIENCIA_POR_DEFECTO.to_owned());

        let bootstrap_admin_id = leer_opcional(&mut obtener, "CORAL_BOOTSTRAP_ADMIN_ID")
            .map(|valor| {
                Uuid::parse_str(&valor)
                    .map_err(|_| ConfigError::IdentificadorInvalido("CORAL_BOOTSTRAP_ADMIN_ID"))
            })
            .transpose()?;

        let static_dir = leer_opcional(&mut obtener, "CORAL_STATIC_DIR").map(PathBuf::from);

        Ok(Self {
            bootstrap_admin_id,
            database_url,
            bind_addr,
            cors_origins,
            jwks_url,
            jwt_issuer,
            jwt_audience,
            static_dir,
        })
    }
}

fn resolver_bind_addr<F>(obtener: &mut F) -> Result<SocketAddr, ConfigError>
where
    F: FnMut(&str) -> Option<String>,
{
    if let Some(bind_raw) = leer_opcional(obtener, "CORAL_BIND_ADDR") {
        return bind_raw
            .parse::<SocketAddr>()
            .map_err(|_| ConfigError::DireccionInvalida { valor: bind_raw });
    }

    if let Some(port_raw) = leer_opcional(obtener, "PORT") {
        let puerto = port_raw
            .parse::<u16>()
            .map_err(|_| ConfigError::DireccionInvalida { valor: port_raw })?;
        return Ok(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), puerto));
    }

    DIRECCION_POR_DEFECTO
        .parse::<SocketAddr>()
        .map_err(|_| ConfigError::DireccionInvalida {
            valor: DIRECCION_POR_DEFECTO.to_owned(),
        })
}

fn leer_requerida<F>(obtener: &mut F, nombre: &'static str) -> Result<String, ConfigError>
where
    F: FnMut(&str) -> Option<String>,
{
    leer_opcional(obtener, nombre).ok_or(ConfigError::VariableFaltante(nombre))
}

fn leer_opcional<F>(obtener: &mut F, nombre: &str) -> Option<String>
where
    F: FnMut(&str) -> Option<String>,
{
    obtener(nombre)
        .map(|valor| valor.trim().to_owned())
        .filter(|valor| !valor.is_empty())
}

fn parsear_origenes_cors(raw: &str) -> Result<Vec<HeaderValue>, ConfigError> {
    let mut origenes = Vec::new();
    for segmento in raw.split(',') {
        let limpio = segmento.trim();
        if limpio.is_empty() {
            continue;
        }
        let header =
            HeaderValue::from_str(limpio).map_err(|_| ConfigError::OrigenCorsInvalido {
                valor: limpio.to_owned(),
            })?;
        origenes.push(header);
    }
    Ok(origenes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mapa_valido() -> HashMap<&'static str, &'static str> {
        HashMap::from([
            ("DATABASE_URL", "postgres://usuario:secreto@localhost/coral"),
            (
                "CORAL_JWKS_URL",
                "https://auth.ejemplo.test/.well-known/jwks.json",
            ),
            ("CORAL_JWT_ISSUER", "https://auth.ejemplo.test/auth/v1"),
        ])
    }

    #[test]
    fn carga_valores_por_defecto_y_redacta_database_url() {
        let config = Configuracion::desde_mapa(&mapa_valido()).expect("config valida");

        assert_eq!(
            config.database_url,
            "postgres://usuario:secreto@localhost/coral"
        );
        assert_eq!(
            config.bind_addr,
            "127.0.0.1:8000".parse::<SocketAddr>().unwrap()
        );
        assert!(config.cors_origins.is_empty());
        assert_eq!(
            config.jwks_url,
            "https://auth.ejemplo.test/.well-known/jwks.json"
        );
        assert_eq!(config.jwt_issuer, "https://auth.ejemplo.test/auth/v1");
        assert_eq!(config.jwt_audience, "authenticated");

        let debug_texto = format!("{config:?}");
        assert!(debug_texto.contains("[REDACTED]"));
        assert!(!debug_texto.contains("secreto"));
        assert!(!debug_texto.contains("postgres://"));
    }

    #[test]
    fn carga_valores_opcionales_personalizados() {
        let mut mapa = mapa_valido();
        mapa.insert("CORAL_BIND_ADDR", "0.0.0.0:9090");
        mapa.insert(
            "CORAL_CORS_ORIGIN",
            "https://app.ejemplo.test, http://localhost:5173",
        );
        mapa.insert("CORAL_JWT_AUDIENCE", "coral-api");

        let config = Configuracion::desde_mapa(&mapa).expect("config valida");
        assert_eq!(
            config.bind_addr,
            "0.0.0.0:9090".parse::<SocketAddr>().unwrap()
        );
        assert_eq!(
            config.cors_origins,
            vec![
                HeaderValue::from_static("https://app.ejemplo.test"),
                HeaderValue::from_static("http://localhost:5173"),
            ]
        );
        assert_eq!(config.jwt_audience, "coral-api");
    }

    #[test]
    fn el_usuario_inicial_es_opcional_y_debe_ser_uuid() {
        let mut mapa = mapa_valido();
        assert_eq!(
            Configuracion::desde_mapa(&mapa)
                .expect("config")
                .bootstrap_admin_id,
            None
        );
        mapa.insert("CORAL_BOOTSTRAP_ADMIN_ID", "no-es-uuid");
        assert_eq!(
            Configuracion::desde_mapa(&mapa),
            Err(ConfigError::IdentificadorInvalido(
                "CORAL_BOOTSTRAP_ADMIN_ID"
            ))
        );
    }

    #[test]
    fn rechaza_variables_requeridas_faltantes_o_vacias() {
        for requerida in ["DATABASE_URL", "CORAL_JWKS_URL", "CORAL_JWT_ISSUER"] {
            let mut mapa = mapa_valido();
            mapa.remove(requerida);
            assert_eq!(
                Configuracion::desde_mapa(&mapa),
                Err(ConfigError::VariableFaltante(requerida))
            );

            let mut mapa_vacio = mapa_valido();
            mapa_vacio.insert(requerida, "   ");
            assert_eq!(
                Configuracion::desde_mapa(&mapa_vacio),
                Err(ConfigError::VariableFaltante(requerida))
            );
        }
    }

    #[test]
    fn rechaza_bind_addr_y_cors_invalidos() {
        let mut mapa_bind = mapa_valido();
        mapa_bind.insert("CORAL_BIND_ADDR", "no-es-una-ip");
        assert_eq!(
            Configuracion::desde_mapa(&mapa_bind),
            Err(ConfigError::DireccionInvalida {
                valor: "no-es-una-ip".to_owned(),
            })
        );

        let mut mapa_cors = mapa_valido();
        mapa_cors.insert("CORAL_CORS_ORIGIN", "https://valido.test,origen\ninvalido");
        assert_eq!(
            Configuracion::desde_mapa(&mapa_cors),
            Err(ConfigError::OrigenCorsInvalido {
                valor: "origen\ninvalido".to_owned(),
            })
        );
    }

    #[test]
    fn usa_port_en_todas_las_interfaces_cuando_no_hay_bind_addr() {
        let mut mapa = mapa_valido();
        mapa.insert("PORT", "3000");

        let config = Configuracion::desde_mapa(&mapa).expect("config valida con PORT");
        assert_eq!(
            config.bind_addr,
            "0.0.0.0:3000".parse::<SocketAddr>().unwrap()
        );

        mapa.insert("CORAL_BIND_ADDR", "   ");
        let config_vacio = Configuracion::desde_mapa(&mapa).expect("config valida con bind vacio");
        assert_eq!(
            config_vacio.bind_addr,
            "0.0.0.0:3000".parse::<SocketAddr>().unwrap()
        );
    }

    #[test]
    fn bind_addr_tiene_prioridad_sobre_port() {
        let mut mapa = mapa_valido();
        mapa.insert("CORAL_BIND_ADDR", "127.0.0.1:9000");
        mapa.insert("PORT", "3000");

        let config = Configuracion::desde_mapa(&mapa).expect("config valida");
        assert_eq!(
            config.bind_addr,
            "127.0.0.1:9000".parse::<SocketAddr>().unwrap()
        );
    }

    #[test]
    fn rechaza_port_invalido() {
        for invalido in ["no-es-puerto", "99999", "-1"] {
            let mut mapa = mapa_valido();
            mapa.insert("PORT", invalido);
            assert_eq!(
                Configuracion::desde_mapa(&mapa),
                Err(ConfigError::DireccionInvalida {
                    valor: invalido.to_owned(),
                })
            );
        }
    }

    #[test]
    fn carga_static_dir_opcional_y_lo_muestra_en_debug() {
        let config_defecto = Configuracion::desde_mapa(&mapa_valido()).expect("config valida");
        assert_eq!(config_defecto.static_dir, None);

        let mut mapa = mapa_valido();
        mapa.insert("CORAL_STATIC_DIR", "/srv/coral/dist");
        let config = Configuracion::desde_mapa(&mapa).expect("config valida");
        assert_eq!(config.static_dir, Some(PathBuf::from("/srv/coral/dist")));

        let debug_texto = format!("{config:?}");
        assert!(debug_texto.contains("static_dir"));
        assert!(debug_texto.contains("/srv/coral/dist"));
    }
}
