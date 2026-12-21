use serde_json::Value;
use url::form_urlencoded;

use super::super::{
    normalizar_destinatarios_correo, normalizar_track_id, ErrorProveedor, ResultadoReenvioCorreo,
};
use super::cliente::ClienteMatias;
use super::transporte::Peticion;

pub async fn reenviar_correo(
    cliente: &ClienteMatias,
    track_id: &str,
    destinatarios: &[String],
) -> Result<Option<ResultadoReenvioCorreo>, ErrorProveedor> {
    let Some(track_limpio) = normalizar_track_id(track_id) else {
        tracing::warn!(
            operacion = "reenviar_correo",
            empresa_id = %cliente.empresa_id,
            motivo = "track_id_invalido",
            "track_id inválido en reenvío de correo"
        );
        return Err(ErrorProveedor::ConfiguracionIncompleta("CUFE inválido"));
    };
    let Ok(normalizados) = normalizar_destinatarios_correo(destinatarios) else {
        tracing::warn!(
            operacion = "reenviar_correo",
            empresa_id = %cliente.empresa_id,
            motivo = "destinatarios_invalidos",
            "destinatarios de correo inválidos en reenvío"
        );
        return Err(ErrorProveedor::ConfiguracionIncompleta(
            "destinatarios de correo inválidos",
        ));
    };
    let recipients_count = normalizados.len();
    let lista = normalizados.join(",");
    let cuerpo = serde_json::to_vec(&serde_json::json!({
        "email_to": lista,
        "email": lista,
    }))
    .map_err(|_| ErrorProveedor::RespuestaInvalida)?;
    let codificado: String = form_urlencoded::byte_serialize(track_limpio.as_bytes()).collect();
    let ruta = cliente.ruta_privada(&format!("/documents/sendmail/{codificado}"));
    let mut peticion = Peticion::post_json(
        "reenviar_correo",
        "/documents/sendmail/{trackId}",
        ruta,
        cuerpo,
    );
    let resp = cliente.enviar(&mut peticion).await?;
    match resp.estado {
        200 | 202 => {
            if !resp.cuerpo.is_empty() {
                let Ok(parsed) = serde_json::from_slice::<Value>(&resp.cuerpo) else {
                    tracing::warn!(
                        operacion = "reenviar_correo",
                        empresa_id = %cliente.empresa_id,
                        destinatarios_count = recipients_count,
                        status = resp.estado,
                        "respuesta JSON inválida al reenviar correo"
                    );
                    return Err(ErrorProveedor::RespuestaInvalida);
                };
                if parsed.get("success").and_then(Value::as_bool) == Some(false) {
                    tracing::warn!(
                        operacion = "reenviar_correo",
                        empresa_id = %cliente.empresa_id,
                        destinatarios_count = recipients_count,
                        status = resp.estado,
                        "el proveedor respondió success=false al reenviar correo"
                    );
                    return Err(ErrorProveedor::RespuestaInvalida);
                }
            }
            tracing::info!(
                operacion = "reenviar_correo",
                empresa_id = %cliente.empresa_id,
                destinatarios_count = recipients_count,
                status = resp.estado,
                "correo de documento reenviado por el proveedor"
            );
            Ok(Some(ResultadoReenvioCorreo { recipients_count }))
        }
        400 => {
            tracing::warn!(
                operacion = "reenviar_correo",
                empresa_id = %cliente.empresa_id,
                destinatarios_count = recipients_count,
                status = resp.estado,
                "el proveedor rechazó los destinatarios de correo"
            );
            Err(ErrorProveedor::CorreoRechazado)
        }
        401 => Err(ErrorProveedor::TokenInvalido),
        403 => {
            tracing::warn!(
                operacion = "reenviar_correo",
                empresa_id = %cliente.empresa_id,
                destinatarios_count = recipients_count,
                status = resp.estado,
                "el proveedor prohibió el reenvío de correo"
            );
            Err(ErrorProveedor::Prohibido)
        }
        404 => {
            tracing::info!(
                operacion = "reenviar_correo",
                empresa_id = %cliente.empresa_id,
                destinatarios_count = recipients_count,
                status = resp.estado,
                "documento no encontrado al reenviar correo"
            );
            Ok(None)
        }
        429 => Err(ErrorProveedor::Limite {
            retry_after_secs: None,
        }),
        500..=599 => {
            tracing::warn!(
                operacion = "reenviar_correo",
                empresa_id = %cliente.empresa_id,
                destinatarios_count = recipients_count,
                status = resp.estado,
                "error transitorio del proveedor al reenviar correo"
            );
            Err(ErrorProveedor::NoDisponible)
        }
        otro => {
            tracing::warn!(
                operacion = "reenviar_correo",
                empresa_id = %cliente.empresa_id,
                destinatarios_count = recipients_count,
                status = otro,
                "estado HTTP inesperado al reenviar correo"
            );
            Err(ErrorProveedor::RespuestaInvalida)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{
        normalizar_destinatarios_correo, ErrorDestinatariosCorreo, MAX_DESTINATARIOS_CORREO,
    };

    fn lista(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn rechaza_lista_vacia() {
        assert_eq!(
            normalizar_destinatarios_correo(&[]),
            Err(ErrorDestinatariosCorreo::ListaVacia)
        );
    }

    #[test]
    fn rechaza_mas_de_veinte_destinatarios() {
        let muchos: Vec<String> = (0..=MAX_DESTINATARIOS_CORREO)
            .map(|i| format!("usuario{i}@ejemplo.com"))
            .collect();
        assert_eq!(
            normalizar_destinatarios_correo(&muchos),
            Err(ErrorDestinatariosCorreo::DemasiadosDestinatarios)
        );
    }

    #[test]
    fn normaliza_trim_minusculas_y_deduplica_preservando_orden() {
        let entrada = lista(&[
            "  Ana.Perez+fe@Empresa.COM  ",
            "contabilidad@cliente.co",
            "ana.perez+fe@empresa.com",
            "  CONTABILIDAD@CLIENTE.CO ",
            "tercero_1@sub.dominio-test.org",
        ]);
        let resultado = normalizar_destinatarios_correo(&entrada).unwrap();
        assert_eq!(
            resultado,
            vec![
                "ana.perez+fe@empresa.com",
                "contabilidad@cliente.co",
                "tercero_1@sub.dominio-test.org",
            ]
        );
    }

    #[test]
    fn valida_longitud_minima_de_cadena_de_correos() {
        assert_eq!(
            normalizar_destinatarios_correo(&lista(&["a@b.co"])),
            Err(ErrorDestinatariosCorreo::LongitudInsuficiente)
        );
        assert_eq!(
            normalizar_destinatarios_correo(&lista(&["ab@cde.com"])),
            Err(ErrorDestinatariosCorreo::LongitudInsuficiente)
        );
        assert_eq!(
            normalizar_destinatarios_correo(&lista(&["abc@cde.com"])),
            Ok(vec!["abc@cde.com".to_owned()])
        );
        assert_eq!(
            normalizar_destinatarios_correo(&lista(&["a@b.co", "c@d.co"])),
            Ok(vec!["a@b.co".to_owned(), "c@d.co".to_owned()])
        );
    }

    #[test]
    fn rechaza_espacios_control_comas_punto_y_coma_y_formatos_invalidos() {
        let invalidos = [
            "",
            "   ",
            "usuario con@espacio.com",
            "usuario@dom inio.com",
            "usuario@ejemplo.com\n",
            "usuario@ejemplo.com\r\n",
            "usu\0ario@ejemplo.com",
            "usu\tario@ejemplo.com",
            "a@ejemplo.com,b@ejemplo.com",
            "a@ejemplo.com;b@ejemplo.com",
            "sin-arroba.com",
            "doble@@ejemplo.com",
            "@ejemplo.com",
            "usuario@",
            ".usuario@ejemplo.com",
            "usuario.@ejemplo.com",
            "usu..ario@ejemplo.com",
            "usuario@ejemplo",
            "usuario@.ejemplo.com",
            "usuario@ejemplo.com.",
            "usuario@ejem..plo.com",
            "usuario@-ejemplo.com",
            "usuario@ejemplo-.com",
            "usuario@ejemplo.c",
            "usuario@ejemplo.12",
            "usuario@ejemplo.c0m",
            "usu*ario@ejemplo.com",
            "usuario@ejem_plo.com",
        ];
        for correo in invalidos {
            assert_eq!(
                normalizar_destinatarios_correo(&lista(&[correo])),
                Err(ErrorDestinatariosCorreo::FormatoInvalido),
                "debió rechazar: {correo:?}"
            );
        }
    }

    #[test]
    fn rechaza_limites_de_longitud_rfc() {
        let local_65 = format!("{}@ejemplo.com", "a".repeat(65));
        assert_eq!(
            normalizar_destinatarios_correo(&lista(&[&local_65])),
            Err(ErrorDestinatariosCorreo::FormatoInvalido)
        );
        let etiqueta_64 = format!("usuario@{}.com", "a".repeat(64));
        assert_eq!(
            normalizar_destinatarios_correo(&lista(&[&etiqueta_64])),
            Err(ErrorDestinatariosCorreo::FormatoInvalido)
        );
        let dominio_largo = format!(
            "u@{}.{}.{}.{}.com",
            "a".repeat(63),
            "b".repeat(63),
            "c".repeat(63),
            "d".repeat(63)
        );
        assert_eq!(
            normalizar_destinatarios_correo(&lista(&[&dominio_largo])),
            Err(ErrorDestinatariosCorreo::FormatoInvalido)
        );
    }

    #[test]
    fn mensajes_de_error_no_estan_vacios() {
        for err in [
            ErrorDestinatariosCorreo::ListaVacia,
            ErrorDestinatariosCorreo::DemasiadosDestinatarios,
            ErrorDestinatariosCorreo::FormatoInvalido,
            ErrorDestinatariosCorreo::LongitudInsuficiente,
        ] {
            assert!(!err.mensaje().is_empty());
        }
    }
}
