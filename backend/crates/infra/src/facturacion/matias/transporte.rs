use std::time::Instant;

use chrono::{DateTime, Utc};
use reqwest::header::{HeaderMap, RETRY_AFTER};
use reqwest::Method;
use serde::de::DeserializeOwned;
use zeroize::Zeroize;

use super::super::ErrorProveedor;
use super::cliente::ClienteMatias;

const MAX_RETRY_AFTER_SECS: u64 = 3600;
pub(super) const MAX_BYTES_JSON: usize = 1024 * 1024;
pub(super) const MAX_BYTES_DOCUMENTO: usize = 20 * 1024 * 1024;

pub(super) struct Peticion {
    metodo: Method,
    operacion: &'static str,
    plantilla: &'static str,
    ruta: String,
    cuerpo: Option<Vec<u8>>,
    reintentar_conexion: bool,
    max_bytes: usize,
}

impl Drop for Peticion {
    fn drop(&mut self) {
        if let Some(cuerpo) = self.cuerpo.as_mut() {
            cuerpo.zeroize();
        }
    }
}

impl Peticion {
    pub(super) fn get(
        operacion: &'static str,
        plantilla: &'static str,
        ruta: impl Into<String>,
    ) -> Self {
        Self {
            metodo: Method::GET,
            operacion,
            plantilla,
            ruta: ruta.into(),
            cuerpo: None,
            reintentar_conexion: true,
            max_bytes: MAX_BYTES_JSON,
        }
    }

    pub(super) fn post_json(
        operacion: &'static str,
        plantilla: &'static str,
        ruta: impl Into<String>,
        cuerpo: Vec<u8>,
    ) -> Self {
        Self {
            metodo: Method::POST,
            operacion,
            plantilla,
            ruta: ruta.into(),
            cuerpo: Some(cuerpo),
            reintentar_conexion: false,
            max_bytes: MAX_BYTES_JSON,
        }
    }

    pub(super) fn patch_json(
        operacion: &'static str,
        plantilla: &'static str,
        ruta: impl Into<String>,
        cuerpo: Vec<u8>,
    ) -> Self {
        Self {
            metodo: Method::PATCH,
            operacion,
            plantilla,
            ruta: ruta.into(),
            cuerpo: Some(cuerpo),
            reintentar_conexion: false,
            max_bytes: MAX_BYTES_JSON,
        }
    }

    pub(super) fn post_vacio(
        operacion: &'static str,
        plantilla: &'static str,
        ruta: impl Into<String>,
    ) -> Self {
        Self {
            metodo: Method::POST,
            operacion,
            plantilla,
            ruta: ruta.into(),
            cuerpo: None,
            reintentar_conexion: true,
            max_bytes: MAX_BYTES_JSON,
        }
    }

    pub(super) fn con_max_bytes(mut self, max_bytes: usize) -> Self {
        self.max_bytes = max_bytes;
        self
    }
}

pub(super) struct RespuestaHttp {
    pub estado: u16,
    pub cuerpo: Vec<u8>,
}

impl ClienteMatias {
    pub(super) async fn ejecutar_publico<T: DeserializeOwned>(
        &self,
        peticion: &mut Peticion,
    ) -> Result<T, ErrorProveedor> {
        let resp = self.enviar_interno(peticion, false).await?;
        serde_json::from_slice(&resp.cuerpo).map_err(|_| ErrorProveedor::RespuestaInvalida)
    }

    pub(super) async fn enviar_publico(
        &self,
        peticion: &mut Peticion,
    ) -> Result<RespuestaHttp, ErrorProveedor> {
        self.enviar_interno(peticion, false).await
    }

    pub(super) async fn enviar(
        &self,
        peticion: &mut Peticion,
    ) -> Result<RespuestaHttp, ErrorProveedor> {
        self.enviar_interno(peticion, true).await
    }

    async fn enviar_interno(
        &self,
        peticion: &mut Peticion,
        con_token: bool,
    ) -> Result<RespuestaHttp, ErrorProveedor> {
        let mut intentos = if peticion.reintentar_conexion { 2 } else { 1 };
        let mut ultimo_red = None;
        while intentos > 0 {
            intentos -= 1;
            self.limitador.esperar_cupo(&self.base_url).await;
            match self.un_envio(peticion, con_token).await {
                Ok(resp) => return Ok(resp),
                Err(ErrorProveedor::NoDisponible) if intentos > 0 => {
                    tracing::warn!(
                        operacion = peticion.operacion,
                        ruta = peticion.plantilla,
                        "reintento por error de conexión al proveedor"
                    );
                    ultimo_red = Some(ErrorProveedor::NoDisponible);
                }
                Err(err) => return Err(err),
            }
        }
        Err(ultimo_red.unwrap_or(ErrorProveedor::NoDisponible))
    }

    async fn un_envio(
        &self,
        peticion: &mut Peticion,
        con_token: bool,
    ) -> Result<RespuestaHttp, ErrorProveedor> {
        let inicio = Instant::now();
        let solicitud = construir_solicitud(
            &self.http,
            &self.base_url,
            peticion,
            con_token,
            self.token.valor(),
        );
        let respuesta = solicitud
            .send()
            .await
            .map_err(|err| clasificar_error_envio(peticion, err))?;
        if respuesta.status().as_u16() == 429 {
            let retry_after_secs = extraer_retry_after_secs(respuesta.headers());
            return Err(limite_proveedor(
                peticion,
                self.empresa_id,
                retry_after_secs,
            ));
        }
        leer_respuesta(self, peticion, inicio, respuesta).await
    }
}

pub(super) fn extraer_retry_after_secs(cabeceras: &HeaderMap) -> Option<u64> {
    let texto = cabeceras.get(RETRY_AFTER)?.to_str().ok()?.trim();
    parsear_retry_after_secs(texto, Utc::now())
}

fn parsear_retry_after_secs(texto: &str, ahora: DateTime<Utc>) -> Option<u64> {
    if let Ok(segundos) = texto.parse::<u64>() {
        return Some(segundos.min(MAX_RETRY_AFTER_SECS));
    }
    let fecha = DateTime::parse_from_rfc2822(texto)
        .ok()?
        .with_timezone(&Utc);
    let diferencia = fecha.signed_duration_since(ahora).num_seconds();
    let segundos = u64::try_from(diferencia.max(0)).unwrap_or(0);
    Some(segundos.min(MAX_RETRY_AFTER_SECS))
}

fn limite_proveedor(
    peticion: &Peticion,
    empresa_id: uuid::Uuid,
    retry_after_secs: Option<u64>,
) -> ErrorProveedor {
    tracing::warn!(
        operacion = peticion.operacion,
        ruta = peticion.plantilla,
        empresa_id = %empresa_id,
        retry_after_secs,
        "límite de solicitudes al proveedor de facturación"
    );
    ErrorProveedor::Limite { retry_after_secs }
}

fn construir_solicitud(
    http: &reqwest::Client,
    base_url: &str,
    peticion: &mut Peticion,
    con_token: bool,
    token: &str,
) -> reqwest::RequestBuilder {
    let url = format!("{base_url}{}", peticion.ruta);
    let mut solicitud = http.request(peticion.metodo.clone(), &url);
    if con_token {
        solicitud = solicitud.bearer_auth(token);
    }
    solicitud = solicitud.header(reqwest::header::ACCEPT, "application/json");
    if let Some(cuerpo) = peticion.cuerpo.take() {
        solicitud = solicitud
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(cuerpo);
    }
    solicitud
}

fn clasificar_error_envio(peticion: &Peticion, err: reqwest::Error) -> ErrorProveedor {
    if err.is_timeout() || err.is_connect() {
        tracing::warn!(
            operacion = peticion.operacion,
            ruta = peticion.plantilla,
            tiempo_agotado = err.is_timeout(),
            "error de red hacia proveedor de facturación"
        );
    } else {
        tracing::warn!(
            operacion = peticion.operacion,
            ruta = peticion.plantilla,
            "error de envío hacia proveedor de facturación"
        );
    }
    ErrorProveedor::NoDisponible
}

async fn leer_respuesta(
    cliente: &ClienteMatias,
    peticion: &Peticion,
    inicio: Instant,
    mut respuesta: reqwest::Response,
) -> Result<RespuestaHttp, ErrorProveedor> {
    let estado = respuesta.status().as_u16();
    if respuesta
        .content_length()
        .is_some_and(|content_length| content_length > peticion.max_bytes as u64)
    {
        registrar_respuesta_excesiva(cliente, peticion, estado);
        return Err(ErrorProveedor::RespuestaInvalida);
    }
    let mut cuerpo = Vec::new();
    while let Some(chunk) = respuesta
        .chunk()
        .await
        .map_err(|_| ErrorProveedor::NoDisponible)?
    {
        if cuerpo.len().saturating_add(chunk.len()) > peticion.max_bytes {
            registrar_respuesta_excesiva(cliente, peticion, estado);
            return Err(ErrorProveedor::RespuestaInvalida);
        }
        cuerpo.extend_from_slice(&chunk);
    }
    let latencia_ms = u64::try_from(inicio.elapsed().as_millis()).unwrap_or(u64::MAX);
    registrar_llamada(cliente, peticion, estado, latencia_ms);
    Ok(RespuestaHttp { estado, cuerpo })
}

fn registrar_respuesta_excesiva(cliente: &ClienteMatias, peticion: &Peticion, status: u16) {
    tracing::warn!(
        operacion = peticion.operacion,
        ruta = peticion.plantilla,
        status,
        max_bytes = peticion.max_bytes,
        empresa_id = %cliente.empresa_id,
        "respuesta del proveedor excede el tamaño máximo permitido"
    );
}

fn registrar_llamada(cliente: &ClienteMatias, peticion: &Peticion, estado: u16, latencia_ms: u64) {
    tracing::info!(
        operacion = peticion.operacion,
        metodo = %peticion.metodo,
        ruta = peticion.plantilla,
        estado,
        latencia_ms,
        empresa_id = %cliente.empresa_id,
        "llamada al proveedor de facturación completada"
    );
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn parsear_retry_after_soporta_segundos_y_fecha_http() {
        let ahora = DateTime::parse_from_rfc2822("Wed, 21 Oct 2026 07:28:00 GMT")
            .unwrap()
            .with_timezone(&Utc);

        assert_eq!(parsear_retry_after_secs("45", ahora), Some(45));
        assert_eq!(parsear_retry_after_secs("9999", ahora), Some(3600));

        let futura = (ahora + Duration::seconds(120))
            .format("%a, %d %b %Y %H:%M:%S GMT")
            .to_string();
        assert_eq!(parsear_retry_after_secs(&futura, ahora), Some(120));

        let muy_futura = (ahora + Duration::seconds(7200))
            .format("%a, %d %b %Y %H:%M:%S GMT")
            .to_string();
        assert_eq!(parsear_retry_after_secs(&muy_futura, ahora), Some(3600));

        let pasada = (ahora - Duration::seconds(60))
            .format("%a, %d %b %Y %H:%M:%S GMT")
            .to_string();
        assert_eq!(parsear_retry_after_secs(&pasada, ahora), Some(0));

        assert_eq!(parsear_retry_after_secs("no-es-fecha", ahora), None);
    }
}
