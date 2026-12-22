use serde_json::{Map, Value};
use uuid::Uuid;

use super::super::{ErrorProveedor, MotivoCorreccion};
use super::cliente::ClienteMatias;
use super::transporte::Peticion;

pub async fn consultar_motivos_correccion(
    cliente: &ClienteMatias,
    document_id: Option<i64>,
) -> Result<Vec<MotivoCorreccion>, ErrorProveedor> {
    {
        let cache = cliente.catalogos.lock().await;
        if let Some(motivos) = cache.motivos_correccion(cliente.ambiente, &cliente.base_url) {
            let filtrados = filtrar_motivos(motivos, document_id);
            tracing::info!(
                operacion = "consultar_motivos_correccion",
                empresa_id = %cliente.empresa_id,
                ambiente = cliente.ambiente.como_api(),
                desde_cache = true,
                cantidad = filtrados.len(),
                "motivos de corrección servidos desde caché"
            );
            return Ok(filtrados);
        }
    }

    let mut peticion = Peticion::get(
        "consultar_motivos_correccion",
        "/correction-notes",
        "/correction-notes",
    );
    let resp = cliente.enviar_publico(&mut peticion).await?;
    match resp.estado {
        200 => {
            let motivos = parsear_respuesta_con_empresa(Some(cliente.empresa_id), &resp.cuerpo)?;
            {
                let mut cache = cliente.catalogos.lock().await;
                cache.guardar_motivos_correccion(
                    cliente.ambiente,
                    cliente.base_url.clone(),
                    motivos.clone(),
                );
            }
            let filtrados = filtrar_motivos(motivos, document_id);
            tracing::info!(
                operacion = "consultar_motivos_correccion",
                empresa_id = %cliente.empresa_id,
                ambiente = cliente.ambiente.como_api(),
                estado = resp.estado,
                desde_cache = false,
                cantidad = filtrados.len(),
                "motivos de corrección consultados en proveedor"
            );
            Ok(filtrados)
        }
        401 | 403 => {
            tracing::warn!(
                operacion = "consultar_motivos_correccion",
                empresa_id = %cliente.empresa_id,
                ambiente = cliente.ambiente.como_api(),
                estado = resp.estado,
                "proveedor rechazó acceso al catálogo de motivos de corrección"
            );
            Err(ErrorProveedor::TokenInvalido)
        }
        429 => Err(ErrorProveedor::Limite {
            retry_after_secs: None,
        }),
        500..=599 => {
            tracing::warn!(
                operacion = "consultar_motivos_correccion",
                empresa_id = %cliente.empresa_id,
                ambiente = cliente.ambiente.como_api(),
                estado = resp.estado,
                "error transitorio del proveedor en consulta de motivos de corrección"
            );
            Err(ErrorProveedor::NoDisponible)
        }
        otro => {
            tracing::warn!(
                operacion = "consultar_motivos_correccion",
                empresa_id = %cliente.empresa_id,
                ambiente = cliente.ambiente.como_api(),
                estado = otro,
                "estado HTTP inesperado en consulta de motivos de corrección"
            );
            Err(ErrorProveedor::RespuestaInvalida)
        }
    }
}

fn filtrar_motivos(
    motivos: Vec<MotivoCorreccion>,
    document_id: Option<i64>,
) -> Vec<MotivoCorreccion> {
    match document_id {
        Some(doc_id) => motivos
            .into_iter()
            .filter(|m| m.document_id == doc_id)
            .collect(),
        None => motivos,
    }
}

fn registrar_respuesta_invalida(empresa_id: Option<Uuid>, motivo: &'static str) {
    tracing::warn!(
        operacion = "consultar_motivos_correccion",
        empresa_id = ?empresa_id,
        motivo,
        "respuesta inválida en consulta de motivos de corrección del proveedor"
    );
}

#[cfg(test)]
fn parsear_respuesta(cuerpo: &[u8]) -> Result<Vec<MotivoCorreccion>, ErrorProveedor> {
    parsear_respuesta_con_empresa(None, cuerpo)
}

fn parsear_respuesta_con_empresa(
    empresa_id: Option<Uuid>,
    cuerpo: &[u8],
) -> Result<Vec<MotivoCorreccion>, ErrorProveedor> {
    let valor: Value = match serde_json::from_slice(cuerpo) {
        Ok(v) => v,
        Err(_) => {
            registrar_respuesta_invalida(empresa_id, "json_invalido");
            return Err(ErrorProveedor::RespuestaInvalida);
        }
    };
    let Some(objeto) = valor.as_object() else {
        registrar_respuesta_invalida(empresa_id, "envoltorio_no_objeto");
        return Err(ErrorProveedor::RespuestaInvalida);
    };
    if let Some(success) = objeto.get("success") {
        if success != &Value::Bool(true) {
            registrar_respuesta_invalida(empresa_id, "success_no_verdadero");
            return Err(ErrorProveedor::RespuestaInvalida);
        }
    }
    let Some(data_records) = objeto.get("dataRecords").and_then(Value::as_object) else {
        registrar_respuesta_invalida(empresa_id, "data_records_invalido");
        return Err(ErrorProveedor::RespuestaInvalida);
    };
    let Some(filas) = data_records.get("data").and_then(Value::as_array) else {
        registrar_respuesta_invalida(empresa_id, "data_no_arreglo");
        return Err(ErrorProveedor::RespuestaInvalida);
    };
    let mut motivos = Vec::with_capacity(filas.len());
    for fila in filas {
        let Some(mapa) = fila.as_object() else {
            registrar_respuesta_invalida(empresa_id, "fila_no_objeto");
            return Err(ErrorProveedor::RespuestaInvalida);
        };
        let Some(motivo) = parsear_fila(mapa) else {
            registrar_respuesta_invalida(empresa_id, "fila_invalida");
            return Err(ErrorProveedor::RespuestaInvalida);
        };
        motivos.push(motivo);
    }
    Ok(motivos)
}

fn parsear_fila(fila: &Map<String, Value>) -> Option<MotivoCorreccion> {
    let id = leer_texto_o_entero(fila.get("id")?)?;
    let document_id = leer_entero_i64(fila.get("document_id")?)?;
    let code = leer_texto_o_entero(fila.get("code")?)?;
    let description = leer_texto_no_vacio(fila.get("description")?)?;
    Some(MotivoCorreccion {
        id,
        document_id,
        code,
        description,
    })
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

fn leer_entero_i64(valor: &Value) -> Option<i64> {
    match valor {
        Value::Number(numero) => numero.as_i64(),
        Value::String(texto) => texto.trim().parse::<i64>().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsea_motivos_con_numeros_y_cadenas_y_preserva_campos() {
        let cuerpo = br#"{
            "success": true,
            "dataRecords": {
                "data": [
                    {
                        "id": 1,
                        "document_id": 5,
                        "code": 1,
                        "description": "  Devolucion parcial de los bienes  ",
                        "document": { "id": 5, "name": "Nota Credito" }
                    },
                    {
                        "id": " 2 ",
                        "document_id": "4",
                        "code": " 2 ",
                        "description": "Intereses",
                        "document": { "id": 4, "name": "Nota Debito" }
                    }
                ]
            }
        }"#;

        let motivos = parsear_respuesta(cuerpo).expect("parseo valido");
        assert_eq!(
            motivos,
            vec![
                MotivoCorreccion {
                    id: "1".to_owned(),
                    document_id: 5,
                    code: "1".to_owned(),
                    description: "Devolucion parcial de los bienes".to_owned(),
                },
                MotivoCorreccion {
                    id: "2".to_owned(),
                    document_id: 4,
                    code: "2".to_owned(),
                    description: "Intereses".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn filtra_por_document_id_y_sin_filtro() {
        let motivos = vec![
            MotivoCorreccion {
                id: "1".to_owned(),
                document_id: 5,
                code: "1".to_owned(),
                description: "Devolucion".to_owned(),
            },
            MotivoCorreccion {
                id: "6".to_owned(),
                document_id: 4,
                code: "1".to_owned(),
                description: "Intereses".to_owned(),
            },
            MotivoCorreccion {
                id: "10".to_owned(),
                document_id: 94,
                code: "1".to_owned(),
                description: "Ajuste".to_owned(),
            },
        ];

        assert_eq!(filtrar_motivos(motivos.clone(), None).len(), 3);
        let solo_nc = filtrar_motivos(motivos.clone(), Some(5));
        assert_eq!(solo_nc.len(), 1);
        assert_eq!(solo_nc[0].id, "1");
        assert!(filtrar_motivos(motivos, Some(15)).is_empty());
    }

    #[test]
    fn lista_vacia_devuelve_vec_vacio() {
        let cuerpo = br#"{"dataRecords":{"data":[]}}"#;
        let motivos = parsear_respuesta(cuerpo).expect("lista vacia valida");
        assert!(motivos.is_empty());
    }

    #[test]
    fn rechaza_filas_invalidas_sin_descartarlas() {
        let casos: &[&[u8]] = &[
            br#"{"dataRecords":{"data":[{"id":1,"document_id":5,"code":"1","description":""}]}}"#,
            br#"{"dataRecords":{"data":[{"id":"","document_id":5,"code":"1","description":"Ok"}]}}"#,
            br#"{"dataRecords":{"data":[{"id":1,"document_id":"abc","code":"1","description":"Ok"}]}}"#,
            br#"{"dataRecords":{"data":[{"id":1,"document_id":5,"description":"Sin code"}]}}"#,
            br#"{"dataRecords":{"data":[{"id":1.5,"document_id":5,"code":"1","description":"Flotante"}]}}"#,
            br#"{"dataRecords":{"data":["no-objeto"]}}"#,
            br#"{"dataRecords":{"data":[{"id":1,"document_id":5,"code":"1","description":"Valida"},{"id":2,"document_id":5,"code":"","description":"Invalida"}]}}"#,
        ];

        for caso in casos {
            assert!(matches!(
                parsear_respuesta(caso),
                Err(ErrorProveedor::RespuestaInvalida)
            ));
        }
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
                parsear_respuesta(caso),
                Err(ErrorProveedor::RespuestaInvalida)
            ));
        }
    }
}
