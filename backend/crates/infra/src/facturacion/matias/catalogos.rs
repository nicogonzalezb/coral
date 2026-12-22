use coral_domain::facturas::{FormaPago, MetodoPago, TipoOrganizacion};

use super::super::ErrorProveedor;

pub fn codigo_dian_documento_ui(document_type: &str) -> Result<&'static str, ErrorProveedor> {
    match document_type {
        "NIT" => Ok("31"),
        "CC" => Ok("13"),
        "CE" => Ok("22"),
        "TI" => Ok("12"),
        "PASSPORT" => Ok("41"),
        _ => Err(ErrorProveedor::ConfiguracionIncompleta(
            "tipo de documento del cliente no soportado",
        )),
    }
}

pub fn id_tipo_organizacion(tipo: &TipoOrganizacion) -> i64 {
    match tipo {
        TipoOrganizacion::Company => 1,
        TipoOrganizacion::Person => 2,
    }
}

pub fn id_forma_pago(forma: &FormaPago) -> i64 {
    match forma {
        FormaPago::Cash => 1,
        FormaPago::Credit => 2,
    }
}

pub fn id_medio_pago(metodo: &MetodoPago) -> i64 {
    match metodo {
        MetodoPago::Cash => 10,
        MetodoPago::BankTransfer => 42,
        MetodoPago::Card => 48,
        MetodoPago::Other => 1,
    }
}

pub const ID_IMPUESTO_IVA: &str = "1";
pub const ID_UNIDAD_MEDIDA: &str = "1093";
pub const ID_IDENTIFICACION_ITEM: &str = "4";
pub const ID_PRECIO_REFERENCIA: &str = "1";
pub const ID_PAIS_COLOMBIA: &str = "45";
pub const ID_REGIMEN_CONTABLE: i64 = 2;
pub const ID_NIVEL_FISCAL: i64 = 5;
pub const ID_OPERACION_ESTANDAR: i64 = 1;
pub const ID_TIPO_DOCUMENTO_FEV: i64 = 7;
pub(super) const ID_TIPO_DOCUMENTO_NC: i64 = 5;
pub(super) const ID_OPERACION_NC_FEV: i64 = 12;
pub(super) const ID_TIPO_DOCUMENTO_ND: i64 = 4;
pub(super) const ID_OPERACION_ND_FEV: i64 = 14;
