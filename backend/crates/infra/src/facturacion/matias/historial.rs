use rust_decimal::Decimal;
use serde_json::Value;
use url::form_urlencoded;

use coral_domain::facturas::redondear_a_centavos;

use super::super::{ErrorProveedor, FiltroHistorial, PaginaHistorial, RegistroHistorial};
use super::cliente::ClienteMatias;
use super::transporte::Peticion;

pub async fn consultar_historial(
    cliente: &ClienteMatias,
    filtro: &FiltroHistorial,
) -> Result<PaginaHistorial, ErrorProveedor> {
    let limit = filtro.limit.clamp(1, 50);
    let query = query_desde_filtro(filtro, limit);
    let ruta = cliente.ruta_privada(&format!("/documents{query}"));
    let mut peticion = Peticion::get("historial_documentos", "/documents", ruta);
    let resp = cliente.enviar(&mut peticion).await?;
    if resp.estado != 200 {
        return Err(ErrorProveedor::RespuestaInvalida);
    }
    mapear_pagina(&resp.cuerpo, filtro.page.max(1), limit)
}

fn query_desde_filtro(filtro: &FiltroHistorial, limit: u32) -> String {
    let mut buf = String::new();
    {
        let mut serializador = form_urlencoded::Serializer::new(&mut buf);
        serializador.append_pair("page", &filtro.page.max(1).to_string());
        serializador.append_pair("limit", &limit.to_string());
        if let Some(v) = &filtro.start_date {
            serializador.append_pair("start_date", v);
        }
        if let Some(v) = &filtro.end_date {
            serializador.append_pair("end_date", v);
        }
        if let Some(v) = &filtro.number {
            serializador.append_pair("number", v);
        }
        if let Some(v) = &filtro.prefix {
            serializador.append_pair("prefix", v);
        }
        if let Some(v) = &filtro.resolution {
            serializador.append_pair("resolution", v);
        }
        serializador.finish();
    }
    format!("?{buf}")
}

fn mapear_pagina(cuerpo: &[u8], page: u32, limit: u32) -> Result<PaginaHistorial, ErrorProveedor> {
    let valor: Value =
        serde_json::from_slice(cuerpo).map_err(|_| ErrorProveedor::RespuestaInvalida)?;
    let items_raw = valor
        .pointer("/dataRecords/data")
        .or_else(|| valor.get("data"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let items: Vec<RegistroHistorial> = items_raw.iter().map(mapear_item).collect();
    let total = valor
        .pointer("/dataRecords/total")
        .or_else(|| valor.pointer("/meta/total"))
        .and_then(|v| v.as_u64())
        .map(|n| u32::try_from(n).unwrap_or(0))
        .unwrap_or(items.len() as u32);
    Ok(PaginaHistorial {
        items,
        page,
        limit,
        total,
    })
}

fn mapear_item(fila: &Value) -> RegistroHistorial {
    let (customer_name, customer_document) = cliente_historial(fila);
    RegistroHistorial {
        provider_reference: texto_json(fila.get("uuid")),
        number: texto_json(fila.get("document_number")),
        issue_date: fecha_historial(fila),
        customer_name,
        customer_document,
        total: total_desde_fila(fila),
        status: estado_historial(fila),
    }
}

fn texto_json(valor: Option<&Value>) -> Option<String> {
    valor.and_then(|v| v.as_str()).map(str::to_owned)
}

fn fecha_historial(fila: &Value) -> Option<String> {
    fila.get("invoice_date")
        .or_else(|| fila.get("issue_date"))
        .and_then(|v| v.as_str())
        .map(str::to_owned)
}

fn cliente_historial(fila: &Value) -> (Option<String>, Option<String>) {
    (
        texto_json(fila.pointer("/jsonData/customer/company_name")),
        texto_json(fila.pointer("/jsonData/customer/dni")),
    )
}

fn estado_historial(fila: &Value) -> Option<String> {
    fila.get("validation_state")
        .or_else(|| fila.get("status"))
        .and_then(texto_estado_json)
}

fn texto_estado_json(valor: &Value) -> Option<String> {
    if let Some(s) = valor.as_str() {
        return Some(s.to_owned());
    }
    if let Some(n) = valor.as_u64() {
        return Some(mapear_estado_numerico(n));
    }
    if let Some(n) = valor.as_i64() {
        return u64::try_from(n).ok().map(mapear_estado_numerico);
    }
    None
}

fn mapear_estado_numerico(n: u64) -> String {
    match n {
        1 => "valid".to_owned(),
        0 => "invalid".to_owned(),
        otro => otro.to_string(),
    }
}

fn total_desde_fila(fila: &Value) -> Option<String> {
    let valor = fila
        .pointer("/jsonData/legal_monetary_totals/payable_amount")
        .or_else(|| fila.get("total"))?;
    decimal_desde_json(valor).map(|d| format!("{:.2}", redondear_a_centavos(d)))
}

fn decimal_desde_json(valor: &Value) -> Option<Decimal> {
    if let Some(s) = valor.as_str() {
        return Decimal::from_str_exact(s).ok();
    }
    let numero = valor.as_number()?;
    Decimal::from_str_exact(&numero.to_string()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn estado_historial_sin_comillas_json() {
        let fila = json!({"status":"PENDING"});
        assert_eq!(estado_historial(&fila).as_deref(), Some("PENDING"));
    }

    #[test]
    fn estado_historial_numero_uno_valido() {
        let fila = json!({"is_valid":1});
        assert_eq!(estado_historial(&fila), None);
        let fila_status = json!({"status":1});
        assert_eq!(estado_historial(&fila_status).as_deref(), Some("valid"));
        let fila_cero = json!({"validation_state":0});
        assert_eq!(estado_historial(&fila_cero).as_deref(), Some("invalid"));
    }

    #[test]
    fn total_historial_string_y_numero() {
        let fila_str = json!({"total":"12.5"});
        assert_eq!(total_desde_fila(&fila_str).as_deref(), Some("12.50"));
        let fila_num = json!({"total":99.9});
        assert_eq!(total_desde_fila(&fila_num).as_deref(), Some("99.90"));
    }

    #[test]
    fn total_numerico_grande_no_pasa_por_coma_flotante() {
        let fila: Value = serde_json::from_str(r#"{"total":9007199254740993.01}"#).unwrap();
        assert_eq!(
            total_desde_fila(&fila).as_deref(),
            Some("9007199254740993.01")
        );
        let medio: Value = serde_json::from_str(r#"{"total":2.675}"#).unwrap();
        assert_eq!(total_desde_fila(&medio).as_deref(), Some("2.68"));
    }

    #[test]
    fn pagina_json_invalida_falla() {
        assert!(matches!(
            mapear_pagina(b"{", 1, 50),
            Err(ErrorProveedor::RespuestaInvalida)
        ));
    }
}
