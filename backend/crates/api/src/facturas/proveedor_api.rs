use coral_app::proveedor;
use coral_infra::facturacion::{ErrorProveedor, TipoDocumento};

use super::errores::ErrorApi;

pub fn tipo_documento_desde_kind(kind: &str) -> Result<TipoDocumento, ErrorApi> {
    match kind {
        "pdf" => Ok(TipoDocumento::Pdf),
        "xml" => Ok(TipoDocumento::Xml),
        "attached" => Ok(TipoDocumento::Attached),
        _ => Err(ErrorApi::no_encontrado()),
    }
}

pub fn error_proveedor_consulta(err: ErrorProveedor) -> ErrorApi {
    proveedor::error_proveedor_consulta(err).into()
}

pub fn sanitizar_nombre_archivo(valor: &str) -> String {
    valor
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}
