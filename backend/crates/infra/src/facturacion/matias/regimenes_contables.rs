use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use coral_domain::Ambiente;
use reqwest::header::ACCEPT;
use serde_json::{Map, Value};

use super::super::{ErrorProveedor, RegimenContable};
use super::cache_catalogo::CacheCatalogosMatias;
#[cfg(any(test, feature = "pruebas"))]
use super::cliente::validar_url_local;
use super::cliente::{construir_http, url_base, TIMEOUT_SEGUNDOS};
use super::limite::LimitadorMatias;
use super::transporte::{extraer_retry_after_secs, MAX_BYTES_JSON};

const OPERACION: &str = "consultar_regimenes_contables";
const RUTA_REGIMENES_CONTABLES: &str = "/accounting-regime";

pub struct ClienteCatalogosPublicosMatias {
    ambiente: Ambiente,
    base_url: String,
    http: reqwest::Client,
    limitador: LimitadorMatias,
    catalogos: Arc<tokio::sync::Mutex<CacheCatalogosMatias>>,
}

impl fmt::Debug for ClienteCatalogosPublicosMatias {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClienteCatalogosPublicosMatias")
            .field("ambiente", &self.ambiente)
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl ClienteCatalogosPublicosMatias {
    pub fn nuevo(
        ambiente: Ambiente,
        limitador: LimitadorMatias,
        catalogos: Arc<tokio::sync::Mutex<CacheCatalogosMatias>>,
        url_produccion: Option<&str>,
    ) -> Result<Self, ErrorProveedor> {
        let base_url = url_base(ambiente, url_produccion)?;
        let http = construir_http(Duration::from_secs(TIMEOUT_SEGUNDOS))?;
        Ok(Self {
            ambiente,
            base_url,
            http,
            limitador,
            catalogos,
        })
    }

    #[cfg(any(test, feature = "pruebas"))]
    pub fn con_url_para_pruebas(
        url: &str,
        ambiente: Ambiente,
        limitador: LimitadorMatias,
        catalogos: Arc<tokio::sync::Mutex<CacheCatalogosMatias>>,
        timeout: Duration,
    ) -> Result<Self, ErrorProveedor> {
        validar_url_local(url)?;
        let http = construir_http(timeout)?;
        Ok(Self {
            ambiente,
            base_url: url.trim_end_matches('/').to_owned(),
            http,
            limitador,
            catalogos,
        })
    }

    pub async fn consultar_regimenes_contables(
        &self,
    ) -> Result<Vec<RegimenContable>, ErrorProveedor> {
        {
            let cache = self.catalogos.lock().await;
            if let Some(regimenes) = cache.regimenes_contables(self.ambiente, &self.base_url) {
                tracing::info!(
                    operacion = OPERACION,
                    ambiente = self.ambiente.como_api(),
                    desde_cache = true,
                    cantidad = regimenes.len(),
                    "regímenes contables servidos desde caché"
                );
                return Ok(regimenes);
            }
        }

        let (estado, cuerpo) = self.enviar_peticion().await?;
        match estado {
            200 => {
                let regimenes = parsear_respuesta(self.ambiente, &cuerpo)?;
                if !regimenes.is_empty() {
                    let mut cache = self.catalogos.lock().await;
                    cache.guardar_regimenes_contables(
                        self.ambiente,
                        self.base_url.clone(),
                        regimenes.clone(),
                    );
                }
                tracing::info!(
                    operacion = OPERACION,
                    ambiente = self.ambiente.como_api(),
                    desde_cache = false,
                    estado = 200,
                    cantidad = regimenes.len(),
                    "regímenes contables consultados en proveedor"
                );
                Ok(regimenes)
            }
            401 | 403 | 500..=599 => {
                tracing::warn!(
                    operacion = OPERACION,
                    ambiente = self.ambiente.como_api(),
                    estado,
                    "proveedor no disponible en consulta de regímenes contables"
                );
                Err(ErrorProveedor::NoDisponible)
            }
            otro => {
                tracing::warn!(
                    operacion = OPERACION,
                    ambiente = self.ambiente.como_api(),
                    estado = otro,
                    "estado HTTP inesperado en consulta de regímenes contables"
                );
                Err(ErrorProveedor::RespuestaInvalida)
            }
        }
    }

    async fn enviar_peticion(&self) -> Result<(u16, Vec<u8>), ErrorProveedor> {
        let mut intentos: u8 = 2;
        let mut ultimo_red = None;
        while intentos > 0 {
            intentos -= 1;
            self.limitador.esperar_cupo(&self.base_url).await;
            match self.un_envio().await {
                Ok(resp) => return Ok(resp),
                Err(ErrorProveedor::NoDisponible) if intentos > 0 => {
                    tracing::warn!(
                        operacion = OPERACION,
                        ruta = RUTA_REGIMENES_CONTABLES,
                        ambiente = self.ambiente.como_api(),
                        "reintento por error de conexión al proveedor"
                    );
                    ultimo_red = Some(ErrorProveedor::NoDisponible);
                }
                Err(err) => return Err(err),
            }
        }
        Err(ultimo_red.unwrap_or(ErrorProveedor::NoDisponible))
    }

    async fn un_envio(&self) -> Result<(u16, Vec<u8>), ErrorProveedor> {
        let inicio = Instant::now();
        let url = format!("{}{}", self.base_url, RUTA_REGIMENES_CONTABLES);
        let mut respuesta = self
            .http
            .get(&url)
            .header(ACCEPT, "application/json")
            .send()
            .await
            .map_err(|err| clasificar_error_envio(self.ambiente, err))?;
        let estado = respuesta.status().as_u16();
        if estado == 429 {
            let retry_after_secs = extraer_retry_after_secs(respuesta.headers());
            tracing::warn!(
                operacion = OPERACION,
                ruta = RUTA_REGIMENES_CONTABLES,
                ambiente = self.ambiente.como_api(),
                estado,
                retry_after_secs,
                "límite de solicitudes al proveedor de facturación"
            );
            return Err(ErrorProveedor::Limite { retry_after_secs });
        }
        if respuesta
            .content_length()
            .is_some_and(|content_length| content_length > MAX_BYTES_JSON as u64)
        {
            registrar_respuesta_excesiva(self.ambiente, estado);
            return Err(ErrorProveedor::RespuestaInvalida);
        }
        let mut cuerpo = Vec::new();
        while let Some(chunk) = respuesta
            .chunk()
            .await
            .map_err(|_| ErrorProveedor::NoDisponible)?
        {
            if cuerpo.len().saturating_add(chunk.len()) > MAX_BYTES_JSON {
                registrar_respuesta_excesiva(self.ambiente, estado);
                return Err(ErrorProveedor::RespuestaInvalida);
            }
            cuerpo.extend_from_slice(&chunk);
        }
        let latencia_ms = u64::try_from(inicio.elapsed().as_millis()).unwrap_or(u64::MAX);
        tracing::info!(
            operacion = OPERACION,
            metodo = "GET",
            ruta = RUTA_REGIMENES_CONTABLES,
            ambiente = self.ambiente.como_api(),
            estado,
            latencia_ms,
            "llamada pública al proveedor de facturación completada"
        );
        Ok((estado, cuerpo))
    }
}

fn clasificar_error_envio(ambiente: Ambiente, err: reqwest::Error) -> ErrorProveedor {
    if err.is_timeout() || err.is_connect() {
        tracing::warn!(
            operacion = OPERACION,
            ruta = RUTA_REGIMENES_CONTABLES,
            ambiente = ambiente.como_api(),
            tiempo_agotado = err.is_timeout(),
            "error de red hacia proveedor de facturación"
        );
    } else {
        tracing::warn!(
            operacion = OPERACION,
            ruta = RUTA_REGIMENES_CONTABLES,
            ambiente = ambiente.como_api(),
            "error de envío hacia proveedor de facturación"
        );
    }
    ErrorProveedor::NoDisponible
}

fn registrar_respuesta_excesiva(ambiente: Ambiente, estado: u16) {
    tracing::warn!(
        operacion = OPERACION,
        ruta = RUTA_REGIMENES_CONTABLES,
        ambiente = ambiente.como_api(),
        estado,
        max_bytes = MAX_BYTES_JSON,
        "respuesta del proveedor excede el tamaño máximo permitido"
    );
}

fn registrar_respuesta_invalida(ambiente: Ambiente, motivo: &'static str) {
    tracing::warn!(
        operacion = OPERACION,
        ambiente = ambiente.como_api(),
        motivo,
        "respuesta inválida en consulta de regímenes contables del proveedor"
    );
}

fn parsear_respuesta(
    ambiente: Ambiente,
    cuerpo: &[u8],
) -> Result<Vec<RegimenContable>, ErrorProveedor> {
    let valor: Value = match serde_json::from_slice(cuerpo) {
        Ok(v) => v,
        Err(_) => {
            registrar_respuesta_invalida(ambiente, "json_invalido");
            return Err(ErrorProveedor::RespuestaInvalida);
        }
    };
    let Some(objeto) = valor.as_object() else {
        registrar_respuesta_invalida(ambiente, "envoltorio_no_objeto");
        return Err(ErrorProveedor::RespuestaInvalida);
    };
    if objeto
        .get("success")
        .is_some_and(|success| success != &Value::Bool(true))
    {
        registrar_respuesta_invalida(ambiente, "success_no_verdadero");
        return Err(ErrorProveedor::RespuestaInvalida);
    }
    let Some(data_records) = objeto.get("dataRecords").and_then(Value::as_object) else {
        registrar_respuesta_invalida(ambiente, "data_records_invalido");
        return Err(ErrorProveedor::RespuestaInvalida);
    };
    let Some(filas) = data_records.get("data").and_then(Value::as_array) else {
        registrar_respuesta_invalida(ambiente, "data_no_arreglo");
        return Err(ErrorProveedor::RespuestaInvalida);
    };
    let mut regimenes = Vec::with_capacity(filas.len());
    for fila in filas {
        let Some(mapa) = fila.as_object() else {
            registrar_respuesta_invalida(ambiente, "fila_no_objeto");
            return Err(ErrorProveedor::RespuestaInvalida);
        };
        let Some((regimen, activo)) = parsear_fila(mapa) else {
            registrar_respuesta_invalida(ambiente, "fila_invalida");
            return Err(ErrorProveedor::RespuestaInvalida);
        };
        if activo {
            regimenes.push(regimen);
        }
    }
    Ok(regimenes)
}

fn parsear_fila(fila: &Map<String, Value>) -> Option<(RegimenContable, bool)> {
    let code = leer_texto_o_entero(fila.get("code")?)?;
    let description = leer_texto_no_vacio(fila.get("description")?)?;
    let active = leer_activo(fila.get("active")?)?;
    Some((RegimenContable { code, description }, active))
}

fn leer_texto_o_entero(valor: &Value) -> Option<String> {
    match valor {
        Value::String(texto) => {
            let limpio = texto.trim();
            if limpio.is_empty() {
                None
            } else {
                Some(limpio.to_owned())
            }
        }
        Value::Number(numero) => {
            if let Some(entero) = numero.as_i64() {
                Some(entero.to_string())
            } else {
                numero.as_u64().map(|entero| entero.to_string())
            }
        }
        _ => None,
    }
}

fn leer_texto_no_vacio(valor: &Value) -> Option<String> {
    let limpio = valor.as_str()?.trim();
    if limpio.is_empty() {
        None
    } else {
        Some(limpio.to_owned())
    }
}

fn leer_activo(valor: &Value) -> Option<bool> {
    match valor {
        Value::Bool(activo) => Some(*activo),
        Value::Number(numero) => match numero.as_u64() {
            Some(1) => Some(true),
            Some(0) => Some(false),
            _ => None,
        },
        Value::String(texto) => match texto.trim() {
            "1" | "true" => Some(true),
            "0" | "false" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsea_activos_en_distintos_formatos_y_filtra_inactivos() {
        let cuerpo = br#"{
            "success": true,
            "dataRecords": {
                "data": [
                    { "code": " 48 ", "description": "  Responsable de IVA  ", "active": 1 },
                    { "code": 49, "description": "No responsable de IVA", "active": true },
                    { "code": "O-47", "description": "Regimen Simple", "active": "1" },
                    { "code": "04", "description": "Regimen Especial", "active": "true" },
                    { "code": "99", "description": "Inactivo cero", "active": 0 },
                    { "code": "98", "description": "Inactivo falso", "active": false },
                    { "code": "97", "description": "Inactivo texto cero", "active": "0" },
                    { "code": "96", "description": "Inactivo texto falso", "active": "false" }
                ]
            }
        }"#;

        let regimenes = parsear_respuesta(Ambiente::Habilitacion, cuerpo).expect("parseo valido");
        assert_eq!(
            regimenes,
            vec![
                RegimenContable {
                    code: "48".to_owned(),
                    description: "Responsable de IVA".to_owned(),
                },
                RegimenContable {
                    code: "49".to_owned(),
                    description: "No responsable de IVA".to_owned(),
                },
                RegimenContable {
                    code: "O-47".to_owned(),
                    description: "Regimen Simple".to_owned(),
                },
                RegimenContable {
                    code: "04".to_owned(),
                    description: "Regimen Especial".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn lista_vacia_devuelve_vec_vacio() {
        let cuerpo = br#"{"success":true,"dataRecords":{"data":[]}}"#;
        let regimenes =
            parsear_respuesta(Ambiente::Produccion, cuerpo).expect("lista vacia valida");
        assert!(regimenes.is_empty());
    }

    #[test]
    fn rechaza_envoltorio_invalido_y_json_malformado() {
        let casos: &[&[u8]] = &[
            b"no-es-json",
            b"[]",
            br#"{"success":false,"dataRecords":{"data":[]}}"#,
            br#"{"success":true}"#,
            br#"{"dataRecords":{}}"#,
            br#"{"dataRecords":{"data":{}}}"#,
        ];

        for caso in casos {
            assert!(matches!(
                parsear_respuesta(Ambiente::Habilitacion, caso),
                Err(ErrorProveedor::RespuestaInvalida)
            ));
        }
    }

    #[test]
    fn rechaza_filas_invalidas_en_code_description_o_active() {
        let casos: &[&[u8]] = &[
            br#"{"dataRecords":{"data":[{"code":"48","description":"Sin active"}]}}"#,
            br#"{"dataRecords":{"data":[{"code":"48","description":"Active dos","active":2}]}}"#,
            br#"{"dataRecords":{"data":[{"code":"48","description":"Active texto","active":"si"}]}}"#,
            br#"{"dataRecords":{"data":[{"code":"48","description":"Active nulo","active":null}]}}"#,
            br#"{"dataRecords":{"data":[{"code":"","description":"Codigo vacio","active":1}]}}"#,
            br#"{"dataRecords":{"data":[{"code":"   ","description":"Codigo espacios","active":1}]}}"#,
            br#"{"dataRecords":{"data":[{"code":1.5,"description":"Codigo flotante","active":1}]}}"#,
            br#"{"dataRecords":{"data":[{"code":"48","description":"","active":1}]}}"#,
            br#"{"dataRecords":{"data":[{"code":"48","description":"   ","active":1}]}}"#,
            br#"{"dataRecords":{"data":["no-objeto"]}}"#,
        ];

        for caso in casos {
            assert!(matches!(
                parsear_respuesta(Ambiente::Habilitacion, caso),
                Err(ErrorProveedor::RespuestaInvalida)
            ));
        }
    }
}
