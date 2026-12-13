use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use coral_domain::facturas::ErrorCampo;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use super::errores::{registrar_resultado, ErrorApi};

const LIMITE_POR_DEFECTO: i64 = 100;

#[derive(Deserialize)]
pub struct ParametrosListaEntrada {
    pub limit: Option<String>,
    pub offset: Option<String>,
}

#[derive(Deserialize)]
pub struct ParametrosLista {
    pub limit: i64,
    pub offset: i64,
}

pub fn parsear_parametros_lista(
    entrada: ParametrosListaEntrada,
) -> Result<ParametrosLista, ErrorApi> {
    let limit = parsear_i64_query(entrada.limit.as_deref(), "limit")?.unwrap_or(LIMITE_POR_DEFECTO);
    let offset = parsear_i64_query(entrada.offset.as_deref(), "offset")?.unwrap_or(0);
    validar_paginacion_lista(limit, offset)?;
    Ok(ParametrosLista { limit, offset })
}

pub fn parsear_u32_query(
    valor: Option<&str>,
    nombre: &'static str,
) -> Result<Option<u32>, ErrorApi> {
    let Some(texto) = valor else {
        return Ok(None);
    };
    let limpio = texto.trim();
    if limpio.is_empty() {
        return Ok(None);
    }
    let numero: i64 = limpio
        .parse()
        .map_err(|_| campo_query_numero(nombre, "Valor inválido."))?;
    if numero < 0 {
        return Err(campo_query_numero(nombre, "Valor inválido."));
    }
    u32::try_from(numero)
        .map(Some)
        .map_err(|_| campo_query_numero(nombre, "Valor inválido."))
}

fn parsear_i64_query(valor: Option<&str>, nombre: &'static str) -> Result<Option<i64>, ErrorApi> {
    let Some(texto) = valor else {
        return Ok(None);
    };
    let limpio = texto.trim();
    if limpio.is_empty() {
        return Ok(None);
    }
    limpio
        .parse::<i64>()
        .map(Some)
        .map_err(|_| campo_query_numero(nombre, "Valor inválido."))
}

fn campo_query_numero(nombre: &'static str, msg: &str) -> ErrorApi {
    ErrorApi::Validacion(vec![ErrorCampo {
        loc: vec![json!("query"), json!(nombre)],
        msg: msg.to_owned(),
    }])
}

pub fn validar_paginacion_lista(limit: i64, offset: i64) -> Result<(), ErrorApi> {
    if !(1..=100).contains(&limit) {
        return Err(ErrorApi::Validacion(vec![ErrorCampo {
            loc: vec![json!("query"), json!("limit")],
            msg: "El límite debe estar entre 1 y 100.".to_owned(),
        }]));
    }
    if offset < 0 {
        return Err(ErrorApi::Validacion(vec![ErrorCampo {
            loc: vec![json!("query"), json!("offset")],
            msg: "El desplazamiento no puede ser negativo.".to_owned(),
        }]));
    }
    Ok(())
}

pub fn responder_error(
    operacion: &'static str,
    empresa_id: Uuid,
    factura_id: Option<Uuid>,
    usuario_id: Uuid,
    error: ErrorApi,
) -> Response {
    let status = StatusCode::from(&error);
    let kind = clase_error(&error);
    registrar_resultado(operacion, empresa_id, factura_id, usuario_id, status, kind);
    error.into_response()
}

pub fn responder_ok(
    operacion: &'static str,
    empresa_id: Uuid,
    factura_id: Option<Uuid>,
    usuario_id: Uuid,
    status: StatusCode,
    respuesta: Response,
) -> Response {
    registrar_resultado(operacion, empresa_id, factura_id, usuario_id, status, None);
    respuesta
}

fn clase_error(error: &ErrorApi) -> Option<&'static str> {
    match error {
        ErrorApi::Interno => Some("interno"),
        ErrorApi::Proveedor => Some("proveedor"),
        _ => None,
    }
}
