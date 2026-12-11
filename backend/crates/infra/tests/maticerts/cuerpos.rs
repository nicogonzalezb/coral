use uuid::Uuid;

pub const ORDEN_ID: &str = "00000000-0000-0000-0000-000000000001";
pub const RUTA_ORDEN: &str = "/orders/00000000-0000-0000-0000-000000000001";
pub const RUTA_PAGO: &str = "/orders/00000000-0000-0000-0000-000000000001/pay";

pub fn orden_id() -> Uuid {
    Uuid::parse_str(ORDEN_ID).expect("uuid de prueba valido")
}

pub fn cuenta(id: i64) -> String {
    format!(r#"{{"success":true,"dataRecords":{{"data":[{{"id":{id}}}]}}}}"#)
}

pub fn dos_cuentas() -> String {
    r#"{"success":true,"dataRecords":{"data":[{"id":42},{"id":43}]}}"#.to_owned()
}

pub fn cotizacion(total_crudo: &str) -> String {
    format!(
        r#"{{"success":true,"dataRecords":{{"data":{{"currency":"COP","quantity":1,"vigencia":1,"total":{total_crudo}}}}}}}"#
    )
}

pub fn orden_creada(total_crudo: &str) -> String {
    format!(r#"{{"success":true,"data":{{"order_id":"{ORDEN_ID}","total_amount":{total_crudo}}}}}"#)
}

pub fn orden(estado: &str, empresa_id: i64, moneda: &str, total_crudo: &str) -> String {
    format!(
        r#"{{"success":true,"dataRecords":{{"data":{{"uuid":"{ORDEN_ID}","company_id":{empresa_id},"quantity":1,"vigencia":1,"currency":"{moneda}","status":"{estado}","total_amount":{total_crudo}}}}}}}"#
    )
}

pub fn pago_aceptado() -> String {
    r#"{"success":true,"data":{"status":"PENDING"}}"#.to_owned()
}
