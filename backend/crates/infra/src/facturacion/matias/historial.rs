use rust_decimal::Decimal;
use serde_json::Value;
use url::form_urlencoded;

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
    Ok(mapear_pagina(&resp.cuerpo, filtro.page.max(1), limit))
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

fn mapear_pagina(cuerpo: &[u8], page: u32, limit: u32) -> PaginaHistorial {
    let valor: Value = serde_json::from_slice(cuerpo).unwrap_or(Value::Null);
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
    PaginaHistorial {
        items,
        page,
        limit,
        total,
    }
}

fn mapear_item(fila: &Value) -> RegistroHistorial {
    RegistroHistorial {
        provider_reference: fila.get("uuid").and_then(|v| v.as_str()).map(str::to_owned),
        number: fila
            .get("document_number")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
        issue_date: fila
            .get("invoice_date")
            .or_else(|| fila.get("issue_date"))
            .and_then(|v| v.as_str())
            .map(str::to_owned),
        customer_name: fila
            .pointer("/jsonData/customer/company_name")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
        customer_document: fila
            .pointer("/jsonData/customer/dni")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
        total: total_desde_fila(fila),
        status: fila
            .get("validation_state")
            .or_else(|| fila.get("status"))
            .map(|v| v.to_string()),
    }
}

fn total_desde_fila(fila: &Value) -> Option<String> {
    let texto = fila
        .pointer("/jsonData/legal_monetary_totals/payable_amount")
        .or_else(|| fila.get("total"))
        .and_then(|v| v.as_str())?;
    Decimal::from_str_exact(texto)
        .ok()
        .map(|d| format!("{d:.2}"))
}
