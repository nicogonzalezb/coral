pub use coral_infra::pruebas::{decidir_url_pruebas, preparar_pool_app, url_base_de_pruebas};

#[cfg(test)]
mod tests {
    use super::decidir_url_pruebas;

    #[test]
    fn con_url_usa_la_url_aunque_no_se_requiera() {
        let url = Some("postgres://postgres@127.0.0.1:55432/coral_test".to_owned());
        assert_eq!(decidir_url_pruebas(url.clone(), None), Ok(url.clone()));
        assert_eq!(
            decidir_url_pruebas(url.clone(), Some("0".to_owned())),
            Ok(url.clone())
        );
        assert_eq!(
            decidir_url_pruebas(url.clone(), Some("1".to_owned())),
            Ok(url)
        );
    }

    #[test]
    fn sin_url_y_sin_requerir_omite_la_prueba() {
        assert_eq!(decidir_url_pruebas(None, None), Ok(None));
        assert_eq!(decidir_url_pruebas(None, Some("0".to_owned())), Ok(None));
        assert_eq!(decidir_url_pruebas(Some("   ".to_owned()), None), Ok(None));
    }

    #[test]
    fn sin_url_y_con_requerir_falla_con_mensaje_claro() {
        let resultado = decidir_url_pruebas(None, Some("1".to_owned()));
        let mensaje = resultado.expect_err("debe fallar");
        assert!(mensaje.contains("CORAL_TEST_DATABASE_URL"));
        assert!(mensaje.contains("CORAL_REQUIRE_DB_TESTS=1"));

        assert!(decidir_url_pruebas(Some("  ".to_owned()), Some("1".to_owned())).is_err());
    }
}
