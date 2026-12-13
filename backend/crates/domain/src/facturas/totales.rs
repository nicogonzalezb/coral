use rust_decimal::Decimal;
use rust_decimal::RoundingStrategy;
use serde::Serialize;

use super::validacion::{BorradorValidado, ItemValidado};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Totales {
    pub subtotal: Decimal,
    pub descuento: Decimal,
    pub impuesto: Decimal,
    pub total: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TotalesFront {
    pub subtotal: String,
    pub discount: String,
    pub tax: String,
    pub total: String,
}

pub fn redondear_a_centavos(valor: Decimal) -> Decimal {
    valor.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

struct LineaCalculada {
    base: Decimal,
    descuento: Decimal,
    impuesto: Decimal,
}

fn calcular_linea(item: &ItemValidado) -> LineaCalculada {
    let base = redondear_a_centavos(item.quantity * item.unit_price);
    let descuento = redondear_a_centavos(base * item.discount_percent / Decimal::ONE_HUNDRED);
    let gravable = base - descuento;
    let impuesto =
        redondear_a_centavos(gravable * item.tax_percent.porcentaje() / Decimal::ONE_HUNDRED);
    LineaCalculada {
        base,
        descuento,
        impuesto,
    }
}

pub fn calcular_totales_documento(borrador: &BorradorValidado) -> Totales {
    let mut subtotal = Decimal::ZERO;
    let mut descuento = Decimal::ZERO;
    let mut impuesto = Decimal::ZERO;
    for item in &borrador.items {
        let linea = calcular_linea(item);
        subtotal += linea.base;
        descuento += linea.descuento;
        impuesto += linea.impuesto;
    }
    let total = subtotal - descuento + impuesto;
    Totales {
        subtotal,
        descuento,
        impuesto,
        total,
    }
}

pub fn totales_a_front(totales: &Totales) -> TotalesFront {
    TotalesFront {
        subtotal: formatear_dos_decimales(totales.subtotal),
        discount: formatear_dos_decimales(totales.descuento),
        tax: formatear_dos_decimales(totales.impuesto),
        total: formatear_dos_decimales(totales.total),
    }
}

fn formatear_dos_decimales(valor: Decimal) -> String {
    format!("{:.2}", redondear_a_centavos(valor))
}
