fn contiene_jwt(texto: &str) -> bool {
    texto
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.'))
        .any(|palabra| palabra.starts_with("eyJ") && palabra.len() >= 32)
}

pub fn parece_secreto(texto: &str) -> bool {
    if contiene_jwt(texto) {
        return true;
    }
    let limpio = texto.trim();
    limpio.len() >= 48
        && limpio
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

#[cfg(test)]
mod tests {
    use super::parece_secreto;

    #[test]
    fn detecta_jwt_dentro_de_un_mensaje() {
        let jwt = format!("eyJ{}", "a".repeat(29));

        assert!(parece_secreto(&format!("token rechazado: {jwt}")));
        assert!(!parece_secreto(&jwt[..31]));
    }

    #[test]
    fn detecta_cadena_opaca_desde_48_caracteres() {
        assert!(parece_secreto(&"a".repeat(48)));
        assert!(parece_secreto(&format!("  {}  ", "a".repeat(48))));
        assert!(!parece_secreto(&"a".repeat(47)));
    }

    #[test]
    fn conserva_mensajes_legibles_aunque_sean_largos() {
        assert!(!parece_secreto(
            "El documento fue rechazado porque la resolución no está vigente"
        ));
    }
}
