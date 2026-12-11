use std::time::Instant;

use reqwest::Method;
use serde::de::DeserializeOwned;
use zeroize::Zeroize;

use super::super::ErrorProveedor;
use super::cliente::ClienteMatias;

pub(super) struct Peticion {
    metodo: Method,
    operacion: &'static str,
    plantilla: &'static str,
    ruta: String,
    cuerpo: Option<Vec<u8>>,
    reintentar_conexion: bool,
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
        }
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
        let url = format!("{}{}", self.base_url, peticion.ruta);
        let mut solicitud = self.http.request(peticion.metodo.clone(), &url);
        if con_token {
            solicitud = solicitud.bearer_auth(self.token.valor());
        }
        solicitud = solicitud.header(reqwest::header::ACCEPT, "application/json");
        if let Some(cuerpo) = peticion.cuerpo.take() {
            solicitud = solicitud
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(cuerpo);
        }
        let respuesta = solicitud.send().await.map_err(|err| {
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
        })?;
        let estado = respuesta.status().as_u16();
        if estado == 429 {
            tracing::warn!(
                operacion = peticion.operacion,
                ruta = peticion.plantilla,
                empresa_id = %self.empresa_id,
                "límite de solicitudes al proveedor de facturación"
            );
            return Err(ErrorProveedor::Limite);
        }
        let latencia_ms = u64::try_from(inicio.elapsed().as_millis()).unwrap_or(u64::MAX);
        let cuerpo = respuesta
            .bytes()
            .await
            .map_err(|_| ErrorProveedor::NoDisponible)?;
        tracing::info!(
            operacion = peticion.operacion,
            metodo = %peticion.metodo,
            ruta = peticion.plantilla,
            estado,
            latencia_ms,
            empresa_id = %self.empresa_id,
            "llamada al proveedor de facturación completada"
        );
        Ok(RespuestaHttp {
            estado,
            cuerpo: cuerpo.to_vec(),
        })
    }
}
