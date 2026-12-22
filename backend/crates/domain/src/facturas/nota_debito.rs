use rust_decimal::Decimal;

use super::nota_credito::validar_observaciones_nota_credito;
use super::validacion::ErrorCampo;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorTotalNotaDebito {
    TotalNoPositivo,
}

pub fn validar_observaciones_nota_debito(
    observaciones: Option<&str>,
) -> Result<Option<String>, Vec<ErrorCampo>> {
    validar_observaciones_nota_credito(observaciones)
}

pub fn validar_total_nota_debito(total: Decimal) -> Result<(), ErrorTotalNotaDebito> {
    if total <= Decimal::ZERO {
        return Err(ErrorTotalNotaDebito::TotalNoPositivo);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use rust_decimal::Decimal;
    use serde_json::json;

    use super::super::nota_credito::{
        validar_motivo_correccion, validar_referencia_factura, ErrorReferenciaFactura,
        ReferenciaFacturaAutorizada,
    };
    use super::{
        validar_observaciones_nota_debito, validar_total_nota_debito, ErrorTotalNotaDebito,
    };

    fn referencia_valida() -> ReferenciaFacturaAutorizada {
        ReferenciaFacturaAutorizada {
            numero: "SETT1001".to_owned(),
            fecha: "2026-10-27".to_owned(),
            cufe: "cufe-demo-123456".to_owned(),
        }
    }

    #[test]
    fn total_nota_debito_permite_cualquier_monto_positivo_incluso_mayor_a_factura() {
        let total_factura = Decimal::new(10000, 2);
        let mayor_que_factura = total_factura + Decimal::new(50000, 2);
        let monto_alto = Decimal::new(99_999_999_999, 2);

        assert_eq!(validar_total_nota_debito(Decimal::new(1, 2)), Ok(()));
        assert_eq!(validar_total_nota_debito(total_factura), Ok(()));
        assert_eq!(validar_total_nota_debito(mayor_que_factura), Ok(()));
        assert_eq!(validar_total_nota_debito(monto_alto), Ok(()));
    }

    #[test]
    fn total_nota_debito_rechaza_cero_y_negativos() {
        assert_eq!(
            validar_total_nota_debito(Decimal::ZERO),
            Err(ErrorTotalNotaDebito::TotalNoPositivo)
        );
        assert_eq!(
            validar_total_nota_debito(Decimal::new(-1, 2)),
            Err(ErrorTotalNotaDebito::TotalNoPositivo)
        );
        assert_eq!(
            validar_total_nota_debito(Decimal::new(-10000, 2)),
            Err(ErrorTotalNotaDebito::TotalNoPositivo)
        );
    }

    #[test]
    fn motivo_correccion_nota_debito_valido_y_errores() {
        assert_eq!(validar_motivo_correccion("  1  "), Ok("1".to_owned()));
        let limite = "d".repeat(32);
        assert_eq!(validar_motivo_correccion(&limite), Ok(limite));

        let vacio = validar_motivo_correccion("   ").expect_err("vacio");
        assert_eq!(
            vacio[0].loc,
            vec![json!("body"), json!("correction_reason_id")]
        );

        let largo = validar_motivo_correccion(&"x".repeat(33)).expect_err("largo");
        assert_eq!(
            largo[0].loc,
            vec![json!("body"), json!("correction_reason_id")]
        );

        let control = validar_motivo_correccion("1\t2").expect_err("control");
        assert_eq!(
            control[0].loc,
            vec![json!("body"), json!("correction_reason_id")]
        );
    }

    #[test]
    fn observaciones_nota_debito_opcionales_validas_y_errores() {
        assert_eq!(validar_observaciones_nota_debito(None), Ok(None));
        assert_eq!(validar_observaciones_nota_debito(Some("")), Ok(None));
        assert_eq!(validar_observaciones_nota_debito(Some("   ")), Ok(None));
        assert_eq!(
            validar_observaciones_nota_debito(Some("  Intereses de mora  ")),
            Ok(Some("Intereses de mora".to_owned()))
        );
        let limite = "o".repeat(1000);
        assert_eq!(
            validar_observaciones_nota_debito(Some(&limite)),
            Ok(Some(limite))
        );

        let largo = validar_observaciones_nota_debito(Some(&"o".repeat(1001))).expect_err("largo");
        assert_eq!(largo[0].loc, vec![json!("body"), json!("observations")]);

        let control =
            validar_observaciones_nota_debito(Some("linea1\0linea2")).expect_err("control");
        assert_eq!(control[0].loc, vec![json!("body"), json!("observations")]);
    }

    #[test]
    fn referencia_factura_nota_debito_valida_numero_fecha_y_cufe() {
        assert_eq!(validar_referencia_factura(&referencia_valida()), Ok(()));

        let mut sin_numero = referencia_valida();
        sin_numero.numero = "   ".to_owned();
        assert_eq!(
            validar_referencia_factura(&sin_numero),
            Err(ErrorReferenciaFactura::NumeroVacio)
        );

        let mut fecha_invalida = referencia_valida();
        fecha_invalida.fecha = "2026-02-30".to_owned();
        assert_eq!(
            validar_referencia_factura(&fecha_invalida),
            Err(ErrorReferenciaFactura::FechaInvalida)
        );

        let mut sin_cufe = referencia_valida();
        sin_cufe.cufe = "  ".to_owned();
        assert_eq!(
            validar_referencia_factura(&sin_cufe),
            Err(ErrorReferenciaFactura::CufeVacio)
        );
    }
}
