use std::time::Instant;

use reqwest::Method;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use super::cliente::ClienteMaticerts;
use super::error::MaticertsError;

pub(super) struct Peticion {
    metodo: Method,
    operacion: &'static str,
    plantilla: &'static str,
    ruta: String,
    cuerpo: Option<Vec<u8>>,
}

impl Drop for Peticion {
    fn drop(&mut self) {
        if let Some(cuerpo) = self.cuerpo.as_mut() {
            cuerpo.zeroize();
        }
    }
}

impl Peticion {
    pub(super) fn consulta(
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
        }
    }

    pub(super) fn mutacion(
        operacion: &'static str,
        plantilla: &'static str,
        ruta: impl Into<String>,
        cuerpo: &impl Serialize,
    ) -> Result<Self, MaticertsError> {
        let bytes = serde_json::to_vec(cuerpo)
            .map_err(|_| MaticertsError::Validacion("cuerpo de solicitud invalido"))?;
        Ok(Self {
            metodo: Method::POST,
            operacion,
            plantilla,
            ruta: ruta.into(),
            cuerpo: Some(bytes),
        })
    }
}

#[derive(Deserialize)]
struct SobreExito {
    success: Option<bool>,
}

#[derive(Clone, Copy)]
enum Fallo {
    Red { tiempo_agotado: bool },
    Estado(u16),
    Respuesta,
}

impl Fallo {
    fn puede_tener_efecto(self) -> bool {
        match self {
            Self::Red { .. } | Self::Respuesta => true,
            Self::Estado(codigo) => {
                codigo >= 500 || (300..400).contains(&codigo) || codigo == 408 || codigo == 409
            }
        }
    }

    fn estado(self) -> Option<u16> {
        match self {
            Self::Estado(codigo) => Some(codigo),
            _ => None,
        }
    }

    fn motivo(self) -> &'static str {
        match self {
            Self::Red {
                tiempo_agotado: true,
            } => "tiempo agotado",
            Self::Red { .. } => "error de red",
            Self::Estado(_) => "estado HTTP no exitoso",
            Self::Respuesta => "respuesta invalida o no confirmada",
        }
    }

    fn a_error(self) -> MaticertsError {
        match self {
            Self::Red { .. } => MaticertsError::Red,
            Self::Estado(codigo) => MaticertsError::Http(codigo),
            Self::Respuesta => MaticertsError::RespuestaInvalida,
        }
    }
}

impl ClienteMaticerts {
    pub(super) async fn ejecutar<T: DeserializeOwned>(
        &self,
        peticion: &mut Peticion,
    ) -> Result<T, MaticertsError> {
        let cuerpo = self.enviar(peticion).await?;
        self.decodificar(peticion, &cuerpo)
    }

    pub(super) async fn enviar(&self, peticion: &mut Peticion) -> Result<Vec<u8>, MaticertsError> {
        let inicio = Instant::now();
        let url = format!("{}{}", self.base_url, peticion.ruta);
        let mut solicitud = self
            .http
            .request(peticion.metodo.clone(), url)
            .bearer_auth(self.token.valor());
        if let Some(cuerpo) = peticion.cuerpo.take() {
            solicitud = solicitud.body(cuerpo);
        }

        let respuesta = match solicitud.send().await {
            Ok(respuesta) => respuesta,
            Err(err) => {
                let fallo = Fallo::Red {
                    tiempo_agotado: err.is_timeout(),
                };
                return Err(self.fallo(peticion, fallo, Some(latencia_desde(inicio))));
            }
        };
        let estado = respuesta.status();
        let latencia_ms = latencia_desde(inicio);
        if !estado.is_success() {
            return Err(self.fallo(peticion, Fallo::Estado(estado.as_u16()), Some(latencia_ms)));
        }

        let cuerpo = match respuesta.bytes().await {
            Ok(bytes) => bytes.to_vec(),
            Err(err) => {
                let fallo = Fallo::Red {
                    tiempo_agotado: err.is_timeout(),
                };
                return Err(self.fallo(peticion, fallo, Some(latencia_ms)));
            }
        };
        if !es_exitosa(&cuerpo) {
            return Err(self.fallo(peticion, Fallo::Respuesta, Some(latencia_ms)));
        }

        tracing::info!(
            operacion = peticion.operacion,
            metodo = %peticion.metodo,
            ruta = peticion.plantilla,
            estado = estado.as_u16(),
            latencia_ms,
            cuenta_id = self.cuenta_id,
            "llamada a MATICERTS completada"
        );
        Ok(cuerpo)
    }

    pub(super) fn decodificar<T: DeserializeOwned>(
        &self,
        peticion: &Peticion,
        cuerpo: &[u8],
    ) -> Result<T, MaticertsError> {
        serde_json::from_slice(cuerpo).map_err(|_| self.fallo(peticion, Fallo::Respuesta, None))
    }

    pub(super) fn fallo_de_contenido(&self, peticion: &Peticion) -> MaticertsError {
        self.fallo(peticion, Fallo::Respuesta, None)
    }

    fn fallo(&self, peticion: &Peticion, fallo: Fallo, latencia_ms: Option<u64>) -> MaticertsError {
        let mutacion = peticion.metodo == Method::POST;
        if mutacion && fallo.puede_tener_efecto() {
            tracing::warn!(
                operacion = peticion.operacion,
                metodo = %peticion.metodo,
                ruta = peticion.plantilla,
                estado = ?fallo.estado(),
                latencia_ms = ?latencia_ms,
                cuenta_id = self.cuenta_id,
                motivo = fallo.motivo(),
                "resultado desconocido de mutacion MATICERTS; consultar antes de repetir"
            );
            return MaticertsError::ResultadoDesconocido;
        }
        tracing::warn!(
            operacion = peticion.operacion,
            metodo = %peticion.metodo,
            ruta = peticion.plantilla,
            estado = ?fallo.estado(),
            latencia_ms = ?latencia_ms,
            cuenta_id = self.cuenta_id,
            motivo = fallo.motivo(),
            "llamada a MATICERTS fallida"
        );
        fallo.a_error()
    }
}

fn es_exitosa(cuerpo: &[u8]) -> bool {
    serde_json::from_slice::<SobreExito>(cuerpo).is_ok_and(|sobre| sobre.success == Some(true))
}

fn latencia_desde(inicio: Instant) -> u64 {
    u64::try_from(inicio.elapsed().as_millis()).unwrap_or(u64::MAX)
}
