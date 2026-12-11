use std::fmt;
#[cfg(any(test, feature = "pruebas"))]
use std::net::{Ipv4Addr, Ipv6Addr};
use std::time::Duration;

use coral_domain::Ambiente;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, CONTENT_TYPE};
use reqwest::redirect::Policy;
#[cfg(any(test, feature = "pruebas"))]
use reqwest::Url;
#[cfg(any(test, feature = "pruebas"))]
use url::Host;

use super::error::MaticertsError;
use super::tipos::TokenMaticerts;
use super::validacion::validar_cuenta_id;

const URL_SANDBOX: &str = "https://sandbox-api.maticerts.com/api/v1";
const URL_PRODUCCION: &str = "https://api.maticerts.com/api/v1";
const TIMEOUT_SEGUNDOS: u64 = 20;

pub fn url_base_para_ambiente(ambiente: Ambiente) -> &'static str {
    match ambiente {
        Ambiente::Habilitacion => URL_SANDBOX,
        Ambiente::Produccion => URL_PRODUCCION,
    }
}

pub struct ClienteMaticerts {
    pub(super) base_url: String,
    pub(super) cuenta_id: i64,
    pub(super) token: TokenMaticerts,
    pub(super) http: reqwest::Client,
}

impl fmt::Debug for ClienteMaticerts {
    fn fmt(&self, formateador: &mut fmt::Formatter<'_>) -> fmt::Result {
        formateador
            .debug_struct("ClienteMaticerts")
            .field("base_url", &self.base_url)
            .field("cuenta_id", &self.cuenta_id)
            .field("token", &self.token)
            .finish()
    }
}

impl ClienteMaticerts {
    pub fn nuevo(
        ambiente: Ambiente,
        cuenta_id: i64,
        token: TokenMaticerts,
    ) -> Result<Self, MaticertsError> {
        Self::construir(
            url_base_para_ambiente(ambiente).to_owned(),
            cuenta_id,
            token,
        )
    }

    #[cfg(any(test, feature = "pruebas"))]
    pub fn con_url_base_para_pruebas(
        url: &str,
        cuenta_id: i64,
        token: TokenMaticerts,
    ) -> Result<Self, MaticertsError> {
        validar_url_local(url)?;
        Self::construir(url.trim_end_matches('/').to_owned(), cuenta_id, token)
    }

    #[cfg(any(test, feature = "pruebas"))]
    pub fn con_timeout_para_pruebas(mut self, timeout: Duration) -> Result<Self, MaticertsError> {
        self.http = construir_http(timeout)?;
        Ok(self)
    }

    fn construir(
        base_url: String,
        cuenta_id: i64,
        token: TokenMaticerts,
    ) -> Result<Self, MaticertsError> {
        validar_cuenta_id(cuenta_id)?;
        let http = construir_http(Duration::from_secs(TIMEOUT_SEGUNDOS))?;
        tracing::info!(cuenta_id, "cliente MATICERTS creado");
        Ok(Self {
            base_url,
            cuenta_id,
            token,
            http,
        })
    }
}

#[cfg(any(test, feature = "pruebas"))]
fn validar_url_local(url: &str) -> Result<(), MaticertsError> {
    let analizada = Url::parse(url).map_err(|_| rechazar_url_no_local())?;
    if es_url_local(&analizada) {
        Ok(())
    } else {
        Err(rechazar_url_no_local())
    }
}

#[cfg(any(test, feature = "pruebas"))]
fn es_url_local(url: &Url) -> bool {
    url.scheme() == "http" && es_host_local(url.host())
}

#[cfg(any(test, feature = "pruebas"))]
fn es_host_local(host: Option<Host<&str>>) -> bool {
    match host {
        Some(Host::Ipv4(ip)) => ip == Ipv4Addr::LOCALHOST,
        Some(Host::Ipv6(ip)) => ip == Ipv6Addr::LOCALHOST,
        Some(Host::Domain(nombre)) => nombre == "localhost",
        None => false,
    }
}

#[cfg(any(test, feature = "pruebas"))]
fn rechazar_url_no_local() -> MaticertsError {
    tracing::warn!("url de pruebas de MATICERTS rechazada: no es local o no es http");
    MaticertsError::Validacion("la url de pruebas debe ser local")
}

fn construir_http(timeout: Duration) -> Result<reqwest::Client, MaticertsError> {
    let mut cabeceras = HeaderMap::new();
    cabeceras.insert(ACCEPT, HeaderValue::from_static("application/json"));
    cabeceras.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    reqwest::Client::builder()
        .default_headers(cabeceras)
        .redirect(Policy::none())
        .timeout(timeout)
        .build()
        .map_err(|_| MaticertsError::ClienteHttp)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN_FICTICIO: &str = "token-ficticio-maticerts-no-real";

    fn token() -> TokenMaticerts {
        TokenMaticerts::nuevo(TOKEN_FICTICIO).unwrap()
    }

    #[test]
    fn url_base_depende_del_ambiente() {
        assert_eq!(
            url_base_para_ambiente(Ambiente::Habilitacion),
            "https://sandbox-api.maticerts.com/api/v1"
        );
        assert_eq!(
            url_base_para_ambiente(Ambiente::Produccion),
            "https://api.maticerts.com/api/v1"
        );
    }

    #[test]
    fn nuevo_usa_la_url_fija_del_ambiente() {
        let cliente = ClienteMaticerts::nuevo(Ambiente::Produccion, 42, token()).unwrap();

        assert_eq!(cliente.base_url, URL_PRODUCCION);
        assert_eq!(cliente.cuenta_id, 42);
    }

    #[test]
    fn url_de_pruebas_quita_barra_final() {
        let cliente =
            ClienteMaticerts::con_url_base_para_pruebas("http://127.0.0.1:9/api/v1/", 7, token())
                .unwrap();

        assert_eq!(cliente.base_url, "http://127.0.0.1:9/api/v1");
    }

    #[test]
    fn cuenta_invalida_se_rechaza_al_construir() {
        assert!(matches!(
            ClienteMaticerts::nuevo(Ambiente::Habilitacion, 0, token()),
            Err(MaticertsError::Validacion(_))
        ));
    }

    #[test]
    fn debug_del_cliente_no_expone_el_token() {
        let cliente = ClienteMaticerts::nuevo(Ambiente::Habilitacion, 5, token()).unwrap();
        let texto = format!("{cliente:?}");

        assert!(texto.contains("[REDACTED]"));
        assert!(!texto.contains(TOKEN_FICTICIO));
    }

    #[test]
    fn url_de_pruebas_acepta_loopback_http() {
        for url in [
            "http://127.0.0.1:1234",
            "http://localhost:1234/api/v1",
            "http://[::1]:1234/api/v1",
        ] {
            assert!(
                ClienteMaticerts::con_url_base_para_pruebas(url, 7, token()).is_ok(),
                "debe aceptar {url}"
            );
        }
    }

    #[test]
    fn url_de_pruebas_rechaza_destinos_no_locales() {
        for url in [
            "https://api.maticerts.com/api/v1",
            "https://127.0.0.1:1234",
            "http://127.0.0.1.evil.test:80",
            "http://10.0.0.1:80",
            "http://127.0.0.1@evil.test:80",
            "ftp://127.0.0.1",
            "no es una url",
        ] {
            assert!(
                matches!(
                    ClienteMaticerts::con_url_base_para_pruebas(url, 7, token()),
                    Err(MaticertsError::Validacion(
                        "la url de pruebas debe ser local"
                    ))
                ),
                "debe rechazar {url}"
            );
        }
    }

    #[tokio::test]
    async fn validacion_local_no_abre_conexion_http() {
        let cliente =
            ClienteMaticerts::con_url_base_para_pruebas("http://127.0.0.1:1", 5, token()).unwrap();

        assert!(matches!(
            cliente.cotizar(0, 1).await,
            Err(MaticertsError::Validacion(_))
        ));
        assert!(matches!(
            cliente.crear_orden(1, 3).await,
            Err(MaticertsError::Validacion(_))
        ));
    }
}
