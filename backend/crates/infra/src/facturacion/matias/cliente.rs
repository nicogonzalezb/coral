use std::fmt;
#[cfg(any(test, feature = "pruebas"))]
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use coral_domain::Ambiente;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT};
use reqwest::redirect::Policy;
#[cfg(any(test, feature = "pruebas"))]
use reqwest::Url;
use serde::Deserialize;
use url::form_urlencoded;
#[cfg(any(test, feature = "pruebas"))]
use url::Host;
use uuid::Uuid;

use super::super::{
    ConsultasProveedor, DescargaDocumentos, EmisionPreparada, EmisorDocumentos, ErrorProveedor,
    EstadoRemoto, MotivoCorreccion, MotivoNoEnvio, OpcionesDescarga, ReferenciaDocumento,
    ResultadoEmision, SolicitudEmision, SolicitudEmisionNotaCredito, SolicitudEmisionNotaDebito,
    TipoDocumento, TipoEmisionPreparada,
};
use super::cache_catalogo::CacheCatalogosMatias;
use super::catalogos::codigo_dian_documento_ui;
use super::correo::reenviar_correo;
use super::documentos::descargar;
use super::estado_dian::consultar_estado_dian;
use super::estado_interno::consultar_estado_interno;
use super::historial::consultar_historial;
use super::limite::LimitadorMatias;
use super::motivos_correccion::consultar_motivos_correccion;
use super::payload::{
    construir_cuerpo_emision, construir_cuerpo_emision_nota_credito,
    construir_cuerpo_emision_nota_debito,
};
use super::respuestas::{
    clasificar_emision_http, consulta_indica_ausencia, desconocida_emision, estado_desde_registro,
    registro_desde_consulta,
};
use super::titular::interpretar_titular;
use super::token::TokenMatias;
use super::transporte::Peticion;
use super::ultimo_documento::consultar_ultimo_documento;

const URL_SANDBOX: &str = "https://sandbox-api.matias-api.com/api/ubl2.1";
pub(super) const TIMEOUT_SEGUNDOS: u64 = 20;
pub struct ClienteMatias {
    pub(super) ambiente: Ambiente,
    pub(super) base_url: String,
    pub(super) empresa_id: Uuid,
    pub(super) token: TokenMatias,
    pub(super) http: reqwest::Client,
    pub(super) limitador: LimitadorMatias,
    client_uuid: Option<String>,
    pub(super) catalogos: Arc<tokio::sync::Mutex<CacheCatalogosMatias>>,
}

impl fmt::Debug for ClienteMatias {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClienteMatias")
            .field("ambiente", &self.ambiente)
            .field("base_url", &self.base_url)
            .field("empresa_id", &self.empresa_id)
            .field("token", &self.token)
            .finish_non_exhaustive()
    }
}

impl ClienteMatias {
    pub fn nuevo(
        ambiente: Ambiente,
        empresa_id: Uuid,
        token: TokenMatias,
        client_uuid: Option<String>,
        limitador: LimitadorMatias,
        catalogos: Arc<tokio::sync::Mutex<CacheCatalogosMatias>>,
        url_produccion: Option<&str>,
    ) -> Result<Self, ErrorProveedor> {
        let base = url_base(ambiente, url_produccion)?;
        let http = construir_http(Duration::from_secs(TIMEOUT_SEGUNDOS))?;
        Ok(Self {
            ambiente,
            base_url: base,
            empresa_id,
            token,
            http,
            limitador,
            client_uuid,
            catalogos,
        })
    }

    #[cfg(any(test, feature = "pruebas"))]
    #[allow(dead_code)]
    pub fn con_url_para_pruebas(
        url: &str,
        empresa_id: Uuid,
        token: TokenMatias,
        limitador: LimitadorMatias,
        catalogos: Arc<tokio::sync::Mutex<CacheCatalogosMatias>>,
    ) -> Result<Self, ErrorProveedor> {
        Self::con_url_para_pruebas_config(
            url,
            empresa_id,
            token,
            limitador,
            catalogos,
            None,
            Duration::from_millis(300),
        )
    }

    #[cfg(any(test, feature = "pruebas"))]
    #[allow(dead_code)]
    pub fn con_url_para_pruebas_config(
        url: &str,
        empresa_id: Uuid,
        token: TokenMatias,
        limitador: LimitadorMatias,
        catalogos: Arc<tokio::sync::Mutex<CacheCatalogosMatias>>,
        client_uuid: Option<String>,
        timeout: Duration,
    ) -> Result<Self, ErrorProveedor> {
        validar_url_local(url)?;
        let http = construir_http(timeout)?;
        Ok(Self {
            ambiente: Ambiente::Produccion,
            base_url: url.trim_end_matches('/').to_owned(),
            empresa_id,
            token,
            http,
            limitador,
            client_uuid,
            catalogos,
        })
    }

    #[cfg(any(test, feature = "pruebas"))]
    pub(super) fn con_base_para_pruebas(
        mut self,
        url: &str,
        timeout: Duration,
    ) -> Result<Self, ErrorProveedor> {
        validar_url_local(url)?;
        self.base_url = url.trim_end_matches('/').to_owned();
        self.http = construir_http(timeout)?;
        Ok(self)
    }

    #[cfg(any(test, feature = "pruebas"))]
    #[allow(dead_code)]
    pub fn con_ambiente_para_pruebas(mut self, ambiente: Ambiente) -> Self {
        self.ambiente = ambiente;
        self
    }

    #[cfg(any(test, feature = "pruebas"))]
    #[allow(dead_code)]
    pub fn con_timeout_para_pruebas(mut self, timeout: Duration) -> Result<Self, ErrorProveedor> {
        self.http = construir_http(timeout)?;
        Ok(self)
    }

    fn peticion_de_emision(&self, preparada: &EmisionPreparada) -> Peticion {
        let cuerpo = preparada.cuerpo_json.clone();
        match (preparada.tipo, &preparada.envio_anterior) {
            (TipoEmisionPreparada::Factura, None) => Peticion::post_json(
                "emitir_factura",
                "/auto-increment/invoices",
                self.ruta_privada("/auto-increment/invoices"),
                cuerpo,
            ),
            (TipoEmisionPreparada::Factura, Some(envio)) => {
                let envio: String = form_urlencoded::byte_serialize(envio.as_bytes()).collect();
                Peticion::patch_json(
                    "reenviar_factura",
                    "/auto-increment/invoices/{uuid}",
                    self.ruta_privada(&format!("/auto-increment/invoices/{envio}")),
                    cuerpo,
                )
            }
            (TipoEmisionPreparada::NotaCredito, None) => Peticion::post_json(
                "emitir_nota_credito",
                "/auto-increment/credit-notes",
                self.ruta_privada("/auto-increment/credit-notes"),
                cuerpo,
            ),
            (TipoEmisionPreparada::NotaCredito, Some(envio)) => {
                let envio: String = form_urlencoded::byte_serialize(envio.as_bytes()).collect();
                Peticion::patch_json(
                    "reenviar_nota_credito",
                    "/auto-increment/credit-notes/{uuid}",
                    self.ruta_privada(&format!("/auto-increment/credit-notes/{envio}")),
                    cuerpo,
                )
            }
            (TipoEmisionPreparada::NotaDebito, None) => Peticion::post_json(
                "emitir_nota_debito",
                "/auto-increment/debit-notes",
                self.ruta_privada("/auto-increment/debit-notes"),
                cuerpo,
            ),
            (TipoEmisionPreparada::NotaDebito, Some(envio)) => {
                let envio: String = form_urlencoded::byte_serialize(envio.as_bytes()).collect();
                Peticion::patch_json(
                    "reenviar_nota_debito",
                    "/auto-increment/debit-notes/{uuid}",
                    self.ruta_privada(&format!("/auto-increment/debit-notes/{envio}")),
                    cuerpo,
                )
            }
        }
    }

    pub(super) fn ruta_privada(&self, ruta: &str) -> String {
        if let Some(uuid) = &self.client_uuid {
            let codificado: String = form_urlencoded::byte_serialize(uuid.as_bytes()).collect();
            if ruta.contains('?') {
                format!("{ruta}&client_uuid={codificado}")
            } else {
                format!("{ruta}?client_uuid={codificado}")
            }
        } else {
            ruta.to_owned()
        }
    }

    async fn id_moneda_cop(&self) -> Result<String, ErrorProveedor> {
        {
            let cache = self.catalogos.lock().await;
            if let Some(id) = cache.id_moneda_cop(&self.base_url) {
                return Ok(id);
            }
        }
        let lista: RespuestaCatalogo = self
            .ejecutar_catalogo("catalogo_monedas", "/currencies")
            .await?;
        let id = lista
            .fila_por_campo("CurrencyISO", "COP")
            .ok_or(ErrorProveedor::NoDisponible)?;
        let mut cache = self.catalogos.lock().await;
        cache.guardar_moneda_cop(self.base_url.clone(), id.clone());
        Ok(id)
    }

    async fn id_documento_identidad(&self, document_type: &str) -> Result<String, ErrorProveedor> {
        let codigo = codigo_dian_documento_ui(document_type)?;
        {
            let cache = self.catalogos.lock().await;
            if let Some(id) = cache.id_identidad(&self.base_url, codigo) {
                return Ok(id);
            }
        }
        let lista: RespuestaCatalogo = self
            .ejecutar_catalogo("catalogo_identidades", "/identity-documents")
            .await?;
        let id = lista
            .fila_por_campo("code", codigo)
            .ok_or(ErrorProveedor::NoDisponible)?;
        let mut cache = self.catalogos.lock().await;
        cache.guardar_identidad(self.base_url.clone(), codigo.to_owned(), id.clone());
        Ok(id)
    }

    async fn ejecutar_catalogo(
        &self,
        operacion: &'static str,
        ruta: &'static str,
    ) -> Result<RespuestaCatalogo, ErrorProveedor> {
        let mut peticion = Peticion::get(operacion, ruta, ruta);
        self.ejecutar_publico(&mut peticion).await
    }

    pub async fn consultar_motivos_correccion(
        &self,
        document_id: Option<i64>,
    ) -> Result<Vec<MotivoCorreccion>, ErrorProveedor> {
        consultar_motivos_correccion(self, document_id).await
    }
}

#[async_trait]
impl EmisorDocumentos for ClienteMatias {
    async fn preparar_emision(
        &self,
        solicitud: &SolicitudEmision,
    ) -> Result<EmisionPreparada, ErrorProveedor> {
        let currency_id = self.id_moneda_cop().await?;
        let identity_id = self
            .id_documento_identidad(&solicitud.borrador.customer.document_type)
            .await?;
        let cuerpo_json = construir_cuerpo_emision(solicitud, &currency_id, &identity_id)?;
        tracing::info!(
            operacion = "preparar_emision",
            factura_id = %solicitud.factura_id,
            empresa_id = %solicitud.empresa_id,
            "emisión preparada sin solicitud HTTP de emisión"
        );
        Ok(EmisionPreparada {
            tipo: TipoEmisionPreparada::Factura,
            factura_id: solicitud.factura_id,
            empresa_id: solicitud.empresa_id,
            impuesto_calculado: solicitud.totales.impuesto,
            cuerpo_json,
            envio_anterior: solicitud.envio_anterior.clone(),
        })
    }

    async fn preparar_emision_nota_credito(
        &self,
        solicitud: &SolicitudEmisionNotaCredito,
    ) -> Result<EmisionPreparada, ErrorProveedor> {
        let currency_id = self.id_moneda_cop().await?;
        let identity_id = self
            .id_documento_identidad(&solicitud.borrador.customer.document_type)
            .await?;
        let cuerpo_json =
            construir_cuerpo_emision_nota_credito(solicitud, &currency_id, &identity_id)?;
        tracing::info!(
            operacion = "preparar_emision_nota_credito",
            nota_credito_id = %solicitud.nota_credito_id,
            empresa_id = %solicitud.empresa_id,
            "emisión de nota crédito preparada sin solicitud HTTP de emisión"
        );
        Ok(EmisionPreparada {
            tipo: TipoEmisionPreparada::NotaCredito,
            factura_id: solicitud.nota_credito_id,
            empresa_id: solicitud.empresa_id,
            impuesto_calculado: solicitud.totales.impuesto,
            cuerpo_json,
            envio_anterior: solicitud.envio_anterior.clone(),
        })
    }

    async fn preparar_emision_nota_debito(
        &self,
        solicitud: &SolicitudEmisionNotaDebito,
    ) -> Result<EmisionPreparada, ErrorProveedor> {
        let currency_id = self.id_moneda_cop().await?;
        let identity_id = self
            .id_documento_identidad(&solicitud.borrador.customer.document_type)
            .await?;
        let cuerpo_json =
            construir_cuerpo_emision_nota_debito(solicitud, &currency_id, &identity_id)?;
        tracing::info!(
            operacion = "preparar_emision_nota_debito",
            nota_debito_id = %solicitud.nota_debito_id,
            empresa_id = %solicitud.empresa_id,
            "emisión de nota débito preparada sin solicitud HTTP de emisión"
        );
        Ok(EmisionPreparada {
            tipo: TipoEmisionPreparada::NotaDebito,
            factura_id: solicitud.nota_debito_id,
            empresa_id: solicitud.empresa_id,
            impuesto_calculado: solicitud.totales.impuesto,
            cuerpo_json,
            envio_anterior: solicitud.envio_anterior.clone(),
        })
    }

    async fn emitir(&self, preparada: &EmisionPreparada) -> ResultadoEmision {
        let mut peticion = self.peticion_de_emision(preparada);
        let resp = match self.enviar(&mut peticion).await {
            Ok(r) => r,
            Err(ErrorProveedor::Limite { .. }) => {
                return ResultadoEmision::NoEnviada(MotivoNoEnvio::Limite)
            }
            Err(_) => return desconocida_emision(),
        };
        if resp.estado == 404 && preparada.envio_anterior.is_some() {
            return ResultadoEmision::Desconocida {
                codigo: "provider_not_found",
                motivo: "el proveedor no encontró el envío anterior",
                referencia_proveedor: None,
            };
        }
        clasificar_emision_http(
            resp.estado,
            &resp.cuerpo,
            preparada.factura_id,
            preparada.empresa_id,
            preparada.impuesto_calculado,
        )
    }
}

#[async_trait]
impl ConsultasProveedor for ClienteMatias {
    async fn consultar_estado(
        &self,
        referencia: &ReferenciaDocumento,
    ) -> Result<EstadoRemoto, ErrorProveedor> {
        let ruta = self.ruta_privada(&format!("/documents/{}", referencia.factura_id));
        let mut peticion = Peticion::get("consultar_documento", "/documents/{uuid}", ruta);
        let resp = self.enviar(&mut peticion).await?;
        if resp.estado == 404 {
            return Ok(EstadoRemoto::NoEncontrada);
        }
        if matches!(resp.estado, 401 | 403) {
            return Err(ErrorProveedor::TokenInvalido);
        }
        if resp.estado != 200 {
            return Err(ErrorProveedor::RespuestaInvalida);
        }
        if consulta_indica_ausencia(&resp.cuerpo) {
            return Ok(EstadoRemoto::NoEncontrada);
        }
        let parsed = match registro_desde_consulta(&resp.cuerpo) {
            Some(r) => r,
            None => return Err(ErrorProveedor::RespuestaInvalida),
        };
        Ok(estado_desde_registro(
            &parsed.registro,
            parsed.referencia_proveedor,
        ))
    }

    async fn consultar_estado_interno(
        &self,
        consulta: &super::super::ConsultaEstadoInterno,
    ) -> Result<Option<super::super::EstadoInternoDocumento>, ErrorProveedor> {
        consultar_estado_interno(self, consulta).await
    }

    async fn consultar_estado_dian(
        &self,
        track_id: &str,
    ) -> Result<Option<super::super::EstadoDianDocumento>, ErrorProveedor> {
        consultar_estado_dian(self, track_id).await
    }

    async fn consultar_ultimo_documento(
        &self,
        consulta: &super::super::ConsultaUltimoDocumento,
    ) -> Result<Option<super::super::UltimoDocumentoValido>, ErrorProveedor> {
        consultar_ultimo_documento(self, consulta).await
    }

    async fn historial(
        &self,
        filtro: &super::super::FiltroHistorial,
    ) -> Result<super::super::PaginaHistorial, ErrorProveedor> {
        consultar_historial(self, filtro).await
    }

    async fn consultar_motivos_correccion(
        &self,
        document_id: Option<i64>,
    ) -> Result<Vec<MotivoCorreccion>, ErrorProveedor> {
        Self::consultar_motivos_correccion(self, document_id).await
    }

    async fn nit_titular(&self) -> Result<String, ErrorProveedor> {
        let ruta = self.ruta_privada("/company");
        let mut peticion = Peticion::get("consultar_titular", "/company", ruta);
        let resp = self.enviar(&mut peticion).await?;
        interpretar_titular(resp.estado, &resp.cuerpo)
    }
}

#[async_trait]
impl DescargaDocumentos for ClienteMatias {
    async fn descargar_documento(
        &self,
        referencia: &ReferenciaDocumento,
        tipo: TipoDocumento,
        opciones: OpcionesDescarga,
    ) -> Result<Option<super::super::Documento>, ErrorProveedor> {
        descargar(self, referencia, tipo, opciones).await
    }

    async fn reenviar_correo(
        &self,
        track_id: &str,
        destinatarios: &[String],
    ) -> Result<Option<super::super::ResultadoReenvioCorreo>, ErrorProveedor> {
        reenviar_correo(self, track_id, destinatarios).await
    }
}

pub fn url_base(
    ambiente: Ambiente,
    url_produccion: Option<&str>,
) -> Result<String, ErrorProveedor> {
    match ambiente {
        Ambiente::Habilitacion => Ok(URL_SANDBOX.to_owned()),
        Ambiente::Produccion => {
            let url = url_produccion
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or(ErrorProveedor::ConfiguracionIncompleta(
                    "falta CORAL_MATIAS_URL_PRODUCCION",
                ))?;
            if !url.starts_with("https://") {
                return Err(ErrorProveedor::ConfiguracionIncompleta(
                    "URL de producción debe ser https",
                ));
            }
            Ok(url.trim_end_matches('/').to_owned())
        }
    }
}

pub(super) fn construir_http(timeout: Duration) -> Result<reqwest::Client, ErrorProveedor> {
    let mut cabeceras = HeaderMap::new();
    cabeceras.insert(ACCEPT, HeaderValue::from_static("application/json"));
    reqwest::Client::builder()
        .default_headers(cabeceras)
        .redirect(Policy::none())
        .timeout(timeout)
        .build()
        .map_err(|_| ErrorProveedor::NoDisponible)
}

#[derive(Debug, Deserialize)]
struct FilaCatalogo {
    id: serde_json::Value,
    code: Option<String>,
    #[serde(rename = "CurrencyISO")]
    currency_iso: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DataRecords {
    data: Option<Vec<FilaCatalogo>>,
}

#[derive(Debug, Deserialize)]
struct RespuestaCatalogo {
    #[serde(rename = "dataRecords")]
    data_records: Option<DataRecords>,
}

impl RespuestaCatalogo {
    fn fila_por_campo(self, campo: &str, valor: &str) -> Option<String> {
        let filas = self.data_records?.data?;
        for fila in filas {
            let coincide = match campo {
                "CurrencyISO" => fila.currency_iso.as_deref() == Some(valor),
                "code" => fila.code.as_deref() == Some(valor),
                _ => false,
            };
            if coincide {
                return Some(texto_id(&fila.id));
            }
        }
        None
    }
}

fn texto_id(id: &serde_json::Value) -> String {
    id.as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| id.to_string())
}

#[cfg(any(test, feature = "pruebas"))]
#[allow(dead_code)]
pub(super) fn validar_url_local(url: &str) -> Result<(), ErrorProveedor> {
    let analizada = Url::parse(url)
        .map_err(|_| ErrorProveedor::ConfiguracionIncompleta("url local inválida"))?;
    if analizada.scheme() == "http" && es_host_local(analizada.host()) {
        Ok(())
    } else {
        Err(ErrorProveedor::ConfiguracionIncompleta(
            "la url de pruebas debe ser local http",
        ))
    }
}

#[cfg(any(test, feature = "pruebas"))]
#[allow(dead_code)]
fn es_host_local(host: Option<Host<&str>>) -> bool {
    match host {
        Some(Host::Ipv4(ip)) => ip == Ipv4Addr::LOCALHOST,
        Some(Host::Ipv6(ip)) => ip == Ipv6Addr::LOCALHOST,
        Some(Host::Domain(nombre)) => nombre == "localhost",
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facturacion::matias::cache_catalogo::CacheCatalogosMatias;

    const TOKEN_FICTICIO: &str = "token-ficticio-matias-no-real";

    fn token() -> TokenMatias {
        TokenMatias::nuevo(TOKEN_FICTICIO).unwrap()
    }

    #[test]
    fn id_de_catalogo_en_texto_no_conserva_comillas() {
        assert_eq!(texto_id(&serde_json::json!("272")), "272");
        assert_eq!(texto_id(&serde_json::json!(272)), "272");
    }

    #[test]
    fn url_de_pruebas_solo_loopback() {
        assert!(ClienteMatias::con_url_para_pruebas(
            "http://127.0.0.1:9",
            Uuid::new_v4(),
            token(),
            LimitadorMatias::nuevo(),
            Arc::new(tokio::sync::Mutex::new(CacheCatalogosMatias::default())),
        )
        .is_ok());
        assert!(ClienteMatias::con_url_para_pruebas(
            "https://sandbox-api.matias-api.com",
            Uuid::new_v4(),
            token(),
            LimitadorMatias::nuevo(),
            Arc::new(tokio::sync::Mutex::new(CacheCatalogosMatias::default())),
        )
        .is_err());
    }
}
