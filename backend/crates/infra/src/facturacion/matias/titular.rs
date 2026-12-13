use coral_domain::administracion::nit_sin_digito_verificacion;
use serde_json::Value;

use super::super::ErrorProveedor;

pub(super) fn interpretar_titular(estado: u16, cuerpo: &[u8]) -> Result<String, ErrorProveedor> {
    match estado {
        200 => leer_nit(cuerpo).ok_or(ErrorProveedor::RespuestaInvalida),
        401 | 403 => Err(ErrorProveedor::TokenInvalido),
        _ => Err(ErrorProveedor::NoDisponible),
    }
}

fn leer_nit(cuerpo: &[u8]) -> Option<String> {
    let cuerpo: Value = serde_json::from_slice(cuerpo).ok()?;
    if cuerpo.get("success") == Some(&Value::Bool(false)) {
        return None;
    }
    match unico_registro(cuerpo.get("dataRecords")?.get("data")?)?.get("dni")? {
        Value::String(texto) => nit_sin_digito_verificacion(texto),
        Value::Number(numero) => nit_sin_digito_verificacion(&numero.to_string()),
        _ => None,
    }
}

fn unico_registro(datos: &Value) -> Option<&Value> {
    match datos {
        Value::Array(registros) if registros.len() == 1 => registros.first(),
        Value::Object(_) => Some(datos),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_un_registro_con_nit_legible_identifica_al_titular() {
        for cuerpo in [
            r#"{"success":true,"dataRecords":{"data":{"dni":"900123456","dv":8}}}"#,
            r#"{"dataRecords":{"data":[{"dni":900123456}]}}"#,
            r#"{"dataRecords":{"data":{"dni":"900.123.456-8"}}}"#,
        ] {
            assert_eq!(
                interpretar_titular(200, cuerpo.as_bytes()).expect("nit"),
                "900123456",
                "{cuerpo}"
            );
        }
        for cuerpo in [
            "",
            "no es json",
            r#"{"success":false,"dataRecords":{"data":{"dni":"900123456"}}}"#,
            r#"{"dni":"900123456"}"#,
            r#"{"dataRecords":{"data":[]}}"#,
            r#"{"dataRecords":{"data":[{"dni":"900123456"},{"dni":"900123456"}]}}"#,
            r#"{"dataRecords":{"data":{"dni":null}}}"#,
            r#"{"dataRecords":{"data":{"dni":"sin nit"}}}"#,
        ] {
            assert!(
                matches!(
                    interpretar_titular(200, cuerpo.as_bytes()),
                    Err(ErrorProveedor::RespuestaInvalida)
                ),
                "{cuerpo}"
            );
        }
    }
}
