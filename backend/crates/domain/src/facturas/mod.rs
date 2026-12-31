mod borrador;
mod emitibilidad;
mod estado;
mod iva;
mod nota_credito;
mod nota_debito;
mod totales;
mod validacion;

#[cfg(test)]
mod propiedades;
#[cfg(test)]
mod tests;

pub use borrador::{
    Borrador, ClienteBorrador, FormaPago, ItemBorrador, MetodoPago, TipoOrganizacion,
};
pub use emitibilidad::{motivo_no_emitible, MotivoNoEmitible};
pub use estado::EstadoFactura;
pub use iva::{IvaSolicitado, TarifaIva};
pub use nota_credito::{
    validar_motivo_correccion, validar_observaciones_nota_credito, validar_referencia_factura,
    validar_total_nota_credito, ErrorReferenciaFactura, ErrorSaldoNotaCredito,
    ReferenciaFacturaAutorizada,
};
pub use nota_debito::{
    validar_observaciones_nota_debito, validar_total_nota_debito, ErrorTotalNotaDebito,
};
pub use totales::{
    calcular_totales_documento, redondear_a_centavos, totales_a_front, Totales, TotalesFront,
};
pub use validacion::{validar_borrador, BorradorValidado, ErrorCampo, ItemValidado};
