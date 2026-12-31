use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde_json::json;

use super::validacion::ErrorCampo;

const MAX_MOTIVO_CORRECCION: usize = 32;
const MAX_OBSERVACIONES_NOTA_CREDITO: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenciaFacturaAutorizada {
    pub numero: String,
    pub fecha: String,
    pub cufe: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorSaldoNotaCredito {
    TotalNoPositivo,
    ExcedeSaldoDisponible {
        total: Decimal,
        saldo_disponible: Decimal,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorReferenciaFactura {
    NumeroVacio,
    FechaInvalida,
    CufeVacio,
}

pub fn validar_motivo_correccion(motivo: &str) -> Result<String, Vec<ErrorCampo>> {
    let recortado = motivo.trim();
    let loc = || vec![json!("body"), json!("correction_reason_id")];
    let mut errores = Vec::new();
    if recortado.is_empty() {
        errores.push(ErrorCampo::nuevo(
            loc(),
            "El motivo de corrección es obligatorio.",
        ));
    }
    if recortado.chars().count() > MAX_MOTIVO_CORRECCION {
        errores.push(ErrorCampo::nuevo(
            loc(),
            "El motivo de corrección supera la longitud máxima.",
        ));
    }
    if recortado.chars().any(char::is_control) {
        errores.push(ErrorCampo::nuevo(
            loc(),
            "El motivo de corrección contiene caracteres no permitidos.",
        ));
    }
    if !errores.is_empty() {
        return Err(errores);
    }
    Ok(recortado.to_owned())
}

pub fn validar_observaciones_nota_credito(
    observaciones: Option<&str>,
) -> Result<Option<String>, Vec<ErrorCampo>> {
    let Some(texto) = observaciones else {
        return Ok(None);
    };
    let recortado = texto.trim();
    if recortado.is_empty() {
        return Ok(None);
    }
    let loc = || vec![json!("body"), json!("observations")];
    let mut errores = Vec::new();
    if recortado.chars().count() > MAX_OBSERVACIONES_NOTA_CREDITO {
        errores.push(ErrorCampo::nuevo(
            loc(),
            "Las observaciones superan la longitud máxima.",
        ));
    }
    if recortado.chars().any(char::is_control) {
        errores.push(ErrorCampo::nuevo(
            loc(),
            "Las observaciones contienen caracteres no permitidos.",
        ));
    }
    if !errores.is_empty() {
        return Err(errores);
    }
    Ok(Some(recortado.to_owned()))
}

pub fn validar_total_nota_credito(
    total: Decimal,
    saldo_disponible: Decimal,
) -> Result<(), ErrorSaldoNotaCredito> {
    if total <= Decimal::ZERO {
        return Err(ErrorSaldoNotaCredito::TotalNoPositivo);
    }
    if total > saldo_disponible {
        return Err(ErrorSaldoNotaCredito::ExcedeSaldoDisponible {
            total,
            saldo_disponible,
        });
    }
    Ok(())
}

pub fn validar_referencia_factura(
    referencia: &ReferenciaFacturaAutorizada,
) -> Result<(), ErrorReferenciaFactura> {
    if referencia.numero.trim().is_empty() {
        return Err(ErrorReferenciaFactura::NumeroVacio);
    }
    if !es_fecha_iso_valida(&referencia.fecha) {
        return Err(ErrorReferenciaFactura::FechaInvalida);
    }
    if referencia.cufe.trim().is_empty() {
        return Err(ErrorReferenciaFactura::CufeVacio);
    }
    Ok(())
}

fn es_fecha_iso_valida(fecha: &str) -> bool {
    if fecha.len() != 10 || fecha.bytes().any(|b| b.is_ascii_whitespace()) {
        return false;
    }
    let bytes = fecha.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    if !es_digitos(&fecha[0..4], 4) || !es_digitos(&fecha[5..7], 2) || !es_digitos(&fecha[8..10], 2)
    {
        return false;
    }
    NaiveDate::parse_from_str(fecha, "%Y-%m-%d").is_ok()
}

fn es_digitos(s: &str, largo: usize) -> bool {
    s.len() == largo && s.chars().all(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use rust_decimal::Decimal;
    use serde_json::json;

    use super::{
        es_digitos, es_fecha_iso_valida, validar_motivo_correccion,
        validar_observaciones_nota_credito, validar_referencia_factura, validar_total_nota_credito,
        ErrorReferenciaFactura, ErrorSaldoNotaCredito, ReferenciaFacturaAutorizada,
    };

    fn referencia_valida() -> ReferenciaFacturaAutorizada {
        ReferenciaFacturaAutorizada {
            numero: "SETT1001".to_owned(),
            fecha: "2026-10-27".to_owned(),
            cufe: "cufe-demo-123456".to_owned(),
        }
    }

    #[test]
    fn motivo_correccion_valido_se_recorta() {
        assert_eq!(validar_motivo_correccion("  2  "), Ok("2".to_owned()));
        let limite = "a".repeat(32);
        assert_eq!(validar_motivo_correccion(&limite), Ok(limite));
    }

    #[test]
    fn motivo_correccion_rechaza_vacio_largo_y_control() {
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

        let control = validar_motivo_correccion("1\n2").expect_err("control");
        assert_eq!(
            control[0].loc,
            vec![json!("body"), json!("correction_reason_id")]
        );
    }

    #[test]
    fn observaciones_opcionales_blancas_y_validas() {
        assert_eq!(validar_observaciones_nota_credito(None), Ok(None));
        assert_eq!(validar_observaciones_nota_credito(Some("")), Ok(None));
        assert_eq!(validar_observaciones_nota_credito(Some("   ")), Ok(None));
        assert_eq!(
            validar_observaciones_nota_credito(Some("  Devolucion parcial  ")),
            Ok(Some("Devolucion parcial".to_owned()))
        );
        let limite = "o".repeat(1000);
        assert_eq!(
            validar_observaciones_nota_credito(Some(&limite)),
            Ok(Some(limite))
        );
    }

    #[test]
    fn observaciones_rechaza_largo_y_control() {
        let largo = validar_observaciones_nota_credito(Some(&"o".repeat(1001))).expect_err("largo");
        assert_eq!(largo[0].loc, vec![json!("body"), json!("observations")]);

        let control =
            validar_observaciones_nota_credito(Some("linea1\0linea2")).expect_err("control");
        assert_eq!(control[0].loc, vec![json!("body"), json!("observations")]);
    }

    #[test]
    fn total_nota_credito_valida_positivo_y_saldo() {
        let saldo = Decimal::new(10000, 2);
        assert_eq!(
            validar_total_nota_credito(Decimal::new(1, 2), saldo),
            Ok(())
        );
        assert_eq!(validar_total_nota_credito(saldo, saldo), Ok(()));

        assert_eq!(
            validar_total_nota_credito(Decimal::ZERO, saldo),
            Err(ErrorSaldoNotaCredito::TotalNoPositivo)
        );
        assert_eq!(
            validar_total_nota_credito(Decimal::new(-100, 2), saldo),
            Err(ErrorSaldoNotaCredito::TotalNoPositivo)
        );

        let excedido = Decimal::new(10001, 2);
        assert_eq!(
            validar_total_nota_credito(excedido, saldo),
            Err(ErrorSaldoNotaCredito::ExcedeSaldoDisponible {
                total: excedido,
                saldo_disponible: saldo,
            })
        );
        assert_eq!(
            validar_total_nota_credito(Decimal::new(1, 2), Decimal::ZERO),
            Err(ErrorSaldoNotaCredito::ExcedeSaldoDisponible {
                total: Decimal::new(1, 2),
                saldo_disponible: Decimal::ZERO,
            })
        );
    }

    #[test]
    fn referencia_factura_valida_numero_fecha_y_cufe() {
        assert_eq!(validar_referencia_factura(&referencia_valida()), Ok(()));

        let mut sin_numero = referencia_valida();
        sin_numero.numero = "   ".to_owned();
        assert_eq!(
            validar_referencia_factura(&sin_numero),
            Err(ErrorReferenciaFactura::NumeroVacio)
        );

        for fecha_invalida in ["", "2026-2-3", "2026-02-30", " 2026-10-27", "27-10-2026"] {
            let mut con_fecha = referencia_valida();
            con_fecha.fecha = fecha_invalida.to_owned();
            assert_eq!(
                validar_referencia_factura(&con_fecha),
                Err(ErrorReferenciaFactura::FechaInvalida)
            );
        }

        let mut sin_cufe = referencia_valida();
        sin_cufe.cufe = "  ".to_owned();
        assert_eq!(
            validar_referencia_factura(&sin_cufe),
            Err(ErrorReferenciaFactura::CufeVacio)
        );
    }

    #[test]
    fn fecha_iso_acepta_solo_formato_estricto() {
        assert!(es_fecha_iso_valida("2024-02-29"));
        for fecha in [
            "",
            "2026-10-2",
            "2026-10-270",
            "2026/10-27",
            "2026-10/27",
            "202é10-27",
            "+026-10-27",
            "2026-\u{b}1-27",
            "2026-10-\u{b}7",
            "2026-13-01",
            "2026-00-10",
            "2026-10-32",
            "2025-02-29",
            "2026-1a-01",
        ] {
            assert!(!es_fecha_iso_valida(fecha), "{fecha:?}");
        }
    }

    #[test]
    fn digitos_exige_largo_exacto_y_solo_digitos() {
        assert!(es_digitos("07", 2));
        assert!(!es_digitos("7", 2));
        assert!(!es_digitos("007", 2));
        assert!(!es_digitos("a7", 2));
        assert!(!es_digitos("+7", 2));
    }
}
