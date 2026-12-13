use axum::http::{header, HeaderMap, StatusCode};

use super::errores::ErrorApi;

const MIN_CLAVE: usize = 1;
const MAX_CLAVE: usize = 128;
const DETALLE_FALTA_CLAVE: &str = "Falta el encabezado Idempotency-Key.";
const DETALLE_CLAVE_INVALIDA: &str = "Idempotency-Key inválido.";

pub fn leer_clave_idempotencia(mapa: &HeaderMap) -> Result<String, ErrorApi> {
    let cabecera = mapa.get(header::HeaderName::from_static("idempotency-key"));
    let limpio = cabecera
        .map(|valor| valor.to_str())
        .transpose()
        .map_err(|_| ErrorApi::Detalle(StatusCode::BAD_REQUEST, DETALLE_CLAVE_INVALIDA))?
        .unwrap_or("")
        .trim();
    if limpio.is_empty() {
        return Err(ErrorApi::Detalle(
            StatusCode::BAD_REQUEST,
            DETALLE_FALTA_CLAVE,
        ));
    }
    if !(MIN_CLAVE..=MAX_CLAVE).contains(&limpio.len()) || !limpio.chars().all(es_ascii_visible) {
        return Err(ErrorApi::Detalle(
            StatusCode::BAD_REQUEST,
            DETALLE_CLAVE_INVALIDA,
        ));
    }
    Ok(limpio.to_owned())
}

fn es_ascii_visible(ch: char) -> bool {
    ch.is_ascii() && !ch.is_ascii_control()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clave_unicode_no_es_ascii_visible() {
        assert!(!"clave-ñ".chars().all(es_ascii_visible));
    }

    #[test]
    fn clave_con_bytes_no_ascii_se_reporta_invalida() {
        let mut mapa = HeaderMap::new();
        mapa.insert(
            header::HeaderName::from_static("idempotency-key"),
            header::HeaderValue::from_bytes("clave-ñ".as_bytes()).expect("cabecera"),
        );
        let err = leer_clave_idempotencia(&mapa).expect_err("debe fallar");
        assert!(matches!(err, ErrorApi::Detalle(_, DETALLE_CLAVE_INVALIDA)));
    }

    #[test]
    fn clave_con_control_rechazada() {
        let mut mapa = HeaderMap::new();
        mapa.insert(
            header::HeaderName::from_static("idempotency-key"),
            header::HeaderValue::from_static("clave\trota"),
        );
        let err = leer_clave_idempotencia(&mapa).expect_err("debe fallar");
        match err {
            ErrorApi::Detalle(status, detalle) => {
                assert_eq!(status, StatusCode::BAD_REQUEST);
                assert_eq!(detalle, DETALLE_CLAVE_INVALIDA);
            }
            _ => panic!("detalle"),
        }
    }
}
