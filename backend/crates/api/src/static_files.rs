use std::path::PathBuf;

use axum::body::Body;
use axum::http::{header, HeaderValue, Method, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use tower_http::services::{ServeDir, ServeFile};

const CACHE_NO_CACHE: HeaderValue = HeaderValue::from_static("no-cache");
const CACHE_INMUTABLE: HeaderValue =
    HeaderValue::from_static("public, max-age=31536000, immutable");
const CACHE_ESTATICO: HeaderValue = HeaderValue::from_static("public, max-age=3600");

const PREFIJOS_API: [&str; 5] = ["/companies/", "/platform/", "/me/", "/setup/", "/health/"];

pub async fn servir_estatico_o_spa(dir: PathBuf, request: Request<Body>) -> Response {
    let metodo = request.method().clone();
    if !matches!(metodo, Method::GET | Method::HEAD) {
        return StatusCode::NOT_FOUND.into_response();
    }

    let ruta = request.uri().path().to_owned();
    if es_ruta_api_no_encontrada(&ruta) || contiene_traversal(&ruta) {
        return StatusCode::NOT_FOUND.into_response();
    }

    let mut servicio = ServeDir::new(&dir).append_index_html_on_directories(true);
    let respuesta = match servicio.try_call(request).await {
        Ok(respuesta) => respuesta.into_response(),
        Err(err) => {
            tracing::error!(path = %ruta, error = %err, "error al leer archivo estatico");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    if respuesta.status() == StatusCode::NOT_FOUND {
        if ruta.starts_with("/assets/") {
            return StatusCode::NOT_FOUND.into_response();
        }
        return servir_index_html(&dir.join("index.html"), metodo, &ruta).await;
    }

    aplicar_cache_control(respuesta, politica_cache_para_ruta(&ruta))
}

async fn servir_index_html(index_path: &PathBuf, metodo: Method, ruta_original: &str) -> Response {
    let solicitud = match Request::builder()
        .method(metodo)
        .uri("/index.html")
        .body(Body::empty())
    {
        Ok(req) => req,
        Err(err) => {
            tracing::error!(
                path = %ruta_original,
                error = %err,
                "error al construir solicitud interna para index.html"
            );
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    let mut servicio_index = ServeFile::new(index_path);
    match servicio_index.try_call(solicitud).await {
        Ok(respuesta) => aplicar_cache_control(respuesta.into_response(), CACHE_NO_CACHE),
        Err(err) => {
            tracing::error!(
                path = %ruta_original,
                error = %err,
                "error al leer index.html para fallback SPA"
            );
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

fn aplicar_cache_control(mut respuesta: Response, valor: HeaderValue) -> Response {
    let status = respuesta.status();
    if status.is_success() || status == StatusCode::NOT_MODIFIED {
        respuesta.headers_mut().insert(header::CACHE_CONTROL, valor);
    }
    respuesta
}

fn politica_cache_para_ruta(ruta: &str) -> HeaderValue {
    if ruta == "/" || ruta == "/index.html" || ruta.ends_with('/') {
        CACHE_NO_CACHE
    } else if ruta.starts_with("/assets/") {
        CACHE_INMUTABLE
    } else {
        CACHE_ESTATICO
    }
}

fn es_ruta_api_no_encontrada(ruta: &str) -> bool {
    PREFIJOS_API.iter().any(|prefijo| ruta.starts_with(prefijo))
        || matches!(
            ruta,
            "/companies" | "/platform" | "/me" | "/setup" | "/health"
        )
}

fn contiene_traversal(ruta: &str) -> bool {
    let minusculas = ruta.to_ascii_lowercase();
    if minusculas.contains('\\') || minusculas.contains("%5c") || minusculas.contains("%2f") {
        return true;
    }
    minusculas
        .split('/')
        .flat_map(|segmento| segmento.split("%2f"))
        .any(|segmento| {
            segmento == ".." || segmento == "%2e%2e" || segmento == ".%2e" || segmento == "%2e."
        })
}
