use chrono::NaiveDate;

use super::borrador::{Borrador, ClienteBorrador};
use super::totales::Totales;

const DOCUMENTOS_NUMERICOS: &[&str] = &["NIT", "CC", "TI"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotivoNoEmitible {
    CorreoInvalido,
    DocumentoNoNumerico,
    TotalEnCero,
    FueraDeVigencia,
    IvaNoPermitido,
}

impl MotivoNoEmitible {
    pub fn detalle(self) -> &'static str {
        match self {
            Self::CorreoInvalido => "Para emitir complete un correo válido del cliente.",
            Self::DocumentoNoNumerico => {
                "El documento del cliente debe tener solo dígitos, sin puntos ni dígito de verificación."
            }
            Self::TotalEnCero => "El total de la factura debe ser mayor que cero para emitir.",
            Self::FueraDeVigencia => {
                "La fecha de emisión está fuera de la vigencia de la resolución de numeración."
            }
            Self::IvaNoPermitido => "Para emitir, cada línea debe tener IVA 0, 5 o 19.",
        }
    }
}

pub fn motivo_no_emitible(
    borrador: &Borrador,
    totales: &Totales,
    vigente_desde: NaiveDate,
    vigente_hasta: NaiveDate,
) -> Option<MotivoNoEmitible> {
    if borrador
        .items
        .iter()
        .any(|item| item.tax_percent.tarifa().is_none())
    {
        return Some(MotivoNoEmitible::IvaNoPermitido);
    }
    if !correo_valido(&borrador.customer.email) {
        return Some(MotivoNoEmitible::CorreoInvalido);
    }
    if !documento_valido(&borrador.customer) {
        return Some(MotivoNoEmitible::DocumentoNoNumerico);
    }
    if totales.total.is_zero() {
        return Some(MotivoNoEmitible::TotalEnCero);
    }
    if !fecha_vigente(&borrador.issue_date, vigente_desde, vigente_hasta) {
        return Some(MotivoNoEmitible::FueraDeVigencia);
    }
    None
}

fn correo_valido(correo: &str) -> bool {
    if correo.chars().any(char::is_whitespace) {
        return false;
    }
    correo
        .split_once('@')
        .is_some_and(|(usuario, dominio)| !usuario.is_empty() && dominio.contains('.'))
}

fn documento_valido(cliente: &ClienteBorrador) -> bool {
    if !DOCUMENTOS_NUMERICOS.contains(&cliente.document_type.as_str()) {
        return true;
    }
    cliente.document_number.chars().all(|c| c.is_ascii_digit())
}

fn fecha_vigente(fecha: &str, desde: NaiveDate, hasta: NaiveDate) -> bool {
    NaiveDate::parse_from_str(fecha, "%Y-%m-%d")
        .is_ok_and(|emision| emision >= desde && emision <= hasta)
}
