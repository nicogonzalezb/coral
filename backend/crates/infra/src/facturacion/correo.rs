use std::collections::HashSet;

use super::errores::ErrorDestinatariosCorreo;

pub const MAX_DESTINATARIOS_CORREO: usize = 20;
pub const MIN_LONGITUD_CADENA_CORREOS: usize = 11;

pub fn normalizar_track_id(valor: &str) -> Option<String> {
    let limpio = valor.trim();
    if limpio.is_empty() || limpio.len() > 128 {
        return None;
    }
    if !limpio
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    Some(limpio.to_owned())
}

pub fn normalizar_resolucion(valor: &str) -> Option<String> {
    normalizar_identificador_numeracion(valor)
}

pub fn normalizar_prefijo(valor: &str) -> Option<String> {
    normalizar_identificador_numeracion(valor)
}

fn normalizar_identificador_numeracion(valor: &str) -> Option<String> {
    let limpio = valor.trim();
    if limpio.is_empty() || limpio.chars().count() > 50 {
        return None;
    }
    if !limpio
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+'))
    {
        return None;
    }
    Some(limpio.to_owned())
}

pub fn normalizar_destinatarios_correo(
    destinatarios: &[String],
) -> Result<Vec<String>, ErrorDestinatariosCorreo> {
    if destinatarios.is_empty() {
        return Err(ErrorDestinatariosCorreo::ListaVacia);
    }
    if destinatarios.len() > MAX_DESTINATARIOS_CORREO {
        return Err(ErrorDestinatariosCorreo::DemasiadosDestinatarios);
    }
    let mut vistos = HashSet::with_capacity(destinatarios.len());
    let mut normalizados = Vec::with_capacity(destinatarios.len());
    for item in destinatarios {
        if item.chars().any(char::is_control) {
            return Err(ErrorDestinatariosCorreo::FormatoInvalido);
        }
        let limpio = item.trim().to_ascii_lowercase();
        if !es_correo_valido(&limpio) {
            return Err(ErrorDestinatariosCorreo::FormatoInvalido);
        }
        if vistos.insert(limpio.clone()) {
            normalizados.push(limpio);
        }
    }
    if normalizados.join(",").len() < MIN_LONGITUD_CADENA_CORREOS {
        return Err(ErrorDestinatariosCorreo::LongitudInsuficiente);
    }
    Ok(normalizados)
}

fn es_correo_valido(correo: &str) -> bool {
    if correo.is_empty() || correo.len() > 254 {
        return false;
    }
    if correo
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || c == ',' || c == ';')
    {
        return false;
    }
    let mut partes = correo.split('@');
    let (Some(local), Some(dominio), None) = (partes.next(), partes.next(), partes.next()) else {
        return false;
    };
    es_parte_local_valida(local) && es_dominio_correo_valido(dominio)
}

fn es_parte_local_valida(local: &str) -> bool {
    if local.is_empty() || local.len() > 64 {
        return false;
    }
    if local.starts_with('.') || local.ends_with('.') || local.contains("..") {
        return false;
    }
    local
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-'))
}

fn es_dominio_correo_valido(dominio: &str) -> bool {
    if dominio.is_empty() || dominio.len() > 253 {
        return false;
    }
    if !dominio.contains('.')
        || dominio.starts_with('.')
        || dominio.ends_with('.')
        || dominio.contains("..")
    {
        return false;
    }
    let etiquetas: Vec<&str> = dominio.split('.').collect();
    for etiqueta in &etiquetas {
        if etiqueta.is_empty() || etiqueta.len() > 63 {
            return false;
        }
        if etiqueta.starts_with('-') || etiqueta.ends_with('-') {
            return false;
        }
        if !etiqueta
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return false;
        }
    }
    let Some(tld) = etiquetas.last() else {
        return false;
    };
    tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::{
        normalizar_destinatarios_correo, normalizar_prefijo, normalizar_resolucion,
        normalizar_track_id, MAX_DESTINATARIOS_CORREO,
    };
    use crate::facturacion::errores::ErrorDestinatariosCorreo;

    #[test]
    fn destinatarios_rechaza_lista_vacia() {
        assert_eq!(
            normalizar_destinatarios_correo(&[]),
            Err(ErrorDestinatariosCorreo::ListaVacia)
        );
    }

    #[test]
    fn destinatarios_rechaza_mas_del_maximo() {
        let lista: Vec<String> = (0..=MAX_DESTINATARIOS_CORREO)
            .map(|i| format!("persona{i}@ejemplo.com"))
            .collect();
        assert_eq!(
            normalizar_destinatarios_correo(&lista),
            Err(ErrorDestinatariosCorreo::DemasiadosDestinatarios)
        );
    }

    #[test]
    fn destinatarios_normaliza_y_deduplica_preservando_orden() {
        let entrada = vec![
            "  Ana.Perez@Ejemplo.COM  ".to_owned(),
            "carlos+ventas@sub.ejemplo.co".to_owned(),
            "ana.perez@ejemplo.com".to_owned(),
            "  LUIS@EJEMPLO.ORG".to_owned(),
        ];
        assert_eq!(
            normalizar_destinatarios_correo(&entrada),
            Ok(vec![
                "ana.perez@ejemplo.com".to_owned(),
                "carlos+ventas@sub.ejemplo.co".to_owned(),
                "luis@ejemplo.org".to_owned(),
            ])
        );
    }

    #[test]
    fn destinatarios_rechaza_caracteres_de_control() {
        for invalido in [
            "ana@ejemplo.com\n",
            "ana\r@ejemplo.com",
            "ana\t@ejemplo.com",
            "ana\0@ejemplo.com",
        ] {
            assert_eq!(
                normalizar_destinatarios_correo(&[invalido.to_owned()]),
                Err(ErrorDestinatariosCorreo::FormatoInvalido),
                "debe rechazar {invalido:?}"
            );
        }
    }

    #[test]
    fn destinatarios_rechaza_formatos_invalidos() {
        let invalidos = [
            "sin-arroba.com",
            "a@b@ejemplo.com",
            "ana..perez@ejemplo.com",
            ".ana@ejemplo.com",
            "ana.@ejemplo.com",
            "ana@ejemplo..com",
            "ana@ejemplo.c",
            "ana@ejemplo.123",
            "ana@-ejemplo.com",
            "ana@ejemplo-.com",
            "ana,bob@ejemplo.com",
            "ana bob@ejemplo.com",
            "ana;bob@ejemplo.com",
        ];
        for invalido in invalidos {
            assert_eq!(
                normalizar_destinatarios_correo(&[invalido.to_owned()]),
                Err(ErrorDestinatariosCorreo::FormatoInvalido),
                "debe rechazar {invalido:?}"
            );
        }
    }

    #[test]
    fn destinatarios_rechaza_longitud_insuficiente() {
        assert_eq!(
            normalizar_destinatarios_correo(&["a@b.co".to_owned()]),
            Err(ErrorDestinatariosCorreo::LongitudInsuficiente)
        );
        assert_eq!(
            normalizar_destinatarios_correo(&["a@b.co".to_owned(), "A@B.CO".to_owned()]),
            Err(ErrorDestinatariosCorreo::LongitudInsuficiente)
        );
    }

    #[test]
    fn track_id_acepta_validos_y_recorta_espacios() {
        assert_eq!(
            normalizar_track_id("  abc123-XYZ_789  "),
            Some("abc123-XYZ_789".to_owned())
        );
        let maximo = "a".repeat(128);
        assert_eq!(normalizar_track_id(&maximo), Some(maximo));
    }

    #[test]
    fn track_id_rechaza_vacio_largo_o_invalido() {
        assert_eq!(normalizar_track_id(""), None);
        assert_eq!(normalizar_track_id("   "), None);
        assert_eq!(normalizar_track_id(&"a".repeat(129)), None);
        assert_eq!(normalizar_track_id("abc/123"), None);
        assert_eq!(normalizar_track_id("abc+123"), None);
        assert_eq!(normalizar_track_id("abc 123"), None);
    }

    #[test]
    fn resolucion_y_prefijo_aceptan_validos_y_recortan_espacios() {
        assert_eq!(
            normalizar_resolucion("  1876-0000_001+A  "),
            Some("1876-0000_001+A".to_owned())
        );
        assert_eq!(
            normalizar_prefijo("  SETT-1_2+3  "),
            Some("SETT-1_2+3".to_owned())
        );
        let maximo = "X".repeat(50);
        assert_eq!(normalizar_resolucion(&maximo), Some(maximo.clone()));
        assert_eq!(normalizar_prefijo(&maximo), Some(maximo));
    }

    #[test]
    fn resolucion_y_prefijo_rechazan_vacios_largos_o_invalidos() {
        let demasiado_largo = "X".repeat(51);
        for invalido in ["", "   ", &demasiado_largo, "SET/1", "SET 1", "SET.1"] {
            assert_eq!(normalizar_resolucion(invalido), None);
            assert_eq!(normalizar_prefijo(invalido), None);
        }
    }
}
