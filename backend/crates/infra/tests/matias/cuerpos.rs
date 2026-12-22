use coral_domain::facturas::{
    calcular_totales_documento, validar_borrador, Borrador, ClienteBorrador, FormaPago,
    ItemBorrador, MetodoPago, ReferenciaFacturaAutorizada, TipoOrganizacion,
};
use coral_infra::configuracion_emision::ResolucionEmpresa;
use coral_infra::facturacion::{
    SolicitudEmision, SolicitudEmisionNotaCredito, SolicitudEmisionNotaDebito,
};
use serde_json::json;
use uuid::Uuid;

pub const RUTA_EMISION: &str = "/auto-increment/invoices";
pub const RUTA_EMISION_NC: &str = "/auto-increment/credit-notes";
pub const RUTA_EMISION_ND: &str = "/auto-increment/debit-notes";
pub const RUTA_MONEDAS: &str = "/currencies";
pub const RUTA_IDENTIDAD: &str = "/identity-documents";

pub fn monedas() -> String {
    json!({
        "dataRecords": {
            "data": [
                {"id": 4242, "CurrencyISO": "COP"},
                {"id": 5151, "CurrencyISO": "USD"}
            ]
        }
    })
    .to_string()
}

pub fn identidades() -> String {
    json!({
        "dataRecords": {
            "data": [{"id": 77, "code": "13"}]
        }
    })
    .to_string()
}

pub fn emision_autorizada(numero: &str, cufe: &str, referencia: &str) -> String {
    json!({
        "response": {"StatusCode": "00", "IsValid": "true"},
        "number": numero,
        "uuid": referencia,
        "XmlDocumentKey": cufe
    })
    .to_string()
}

pub fn solicitud_dos_por_ciento_cinco(factura_id: Uuid, empresa_id: Uuid) -> SolicitudEmision {
    let borrador = Borrador {
        issue_date: "2026-03-01".to_owned(),
        due_date: None,
        currency: "COP".to_owned(),
        payment_form: FormaPago::Cash,
        payment_method: MetodoPago::Cash,
        customer: ClienteBorrador {
            document_type: "CC".to_owned(),
            document_number: "900111222".to_owned(),
            name: "Nombre Cliente Secreto".to_owned(),
            email: "cliente@example.com".to_owned(),
            address: "Calle 9".to_owned(),
            city: "Medellín".to_owned(),
            phone: "3001002003".to_owned(),
            dv: String::new(),
            type_organization: TipoOrganizacion::Person,
        },
        items: vec![ItemBorrador {
            description: "Servicio".to_owned(),
            quantity: "2".to_owned(),
            unit_price: "100.05".to_owned(),
            discount_percent: "0".to_owned(),
            tax_percent: "19".into(),
        }],
        notes: String::new(),
    };
    let validado = validar_borrador(&borrador).expect("borrador válido");
    let totales = calcular_totales_documento(&validado);
    SolicitudEmision {
        factura_id,
        empresa_id,
        borrador,
        totales,
        resolucion: ResolucionEmpresa {
            numero: "18760000001".to_owned(),
            prefijo: "SETT".to_owned(),
            rango_desde: 1,
            rango_hasta: 5000,
            fecha_desde: chrono::NaiveDate::from_ymd_opt(2019, 1, 19).unwrap(),
            fecha_hasta: chrono::NaiveDate::from_ymd_opt(2030, 1, 19).unwrap(),
        },
        envio_anterior: None,
    }
}

pub fn solicitud_nota_credito_ejemplo(
    nota_credito_id: Uuid,
    empresa_id: Uuid,
    tax_percent: &str,
    prefijo: &str,
) -> SolicitudEmisionNotaCredito {
    let borrador = Borrador {
        issue_date: "2026-03-02".to_owned(),
        due_date: None,
        currency: "COP".to_owned(),
        payment_form: FormaPago::Cash,
        payment_method: MetodoPago::Cash,
        customer: ClienteBorrador {
            document_type: "CC".to_owned(),
            document_number: "900111222".to_owned(),
            name: "Nombre Cliente Secreto".to_owned(),
            email: "cliente@example.com".to_owned(),
            address: "Calle 9".to_owned(),
            city: "Medellín".to_owned(),
            phone: "3001002003".to_owned(),
            dv: String::new(),
            type_organization: TipoOrganizacion::Person,
        },
        items: vec![ItemBorrador {
            description: "Devolución servicio".to_owned(),
            quantity: "1".to_owned(),
            unit_price: "100.00".to_owned(),
            discount_percent: "0".to_owned(),
            tax_percent: tax_percent.into(),
        }],
        notes: "Nota desde borrador".to_owned(),
    };
    let validado = validar_borrador(&borrador).expect("borrador válido");
    let totales = calcular_totales_documento(&validado);
    SolicitudEmisionNotaCredito {
        nota_credito_id,
        empresa_id,
        motivo_correccion_id: "2".to_owned(),
        observaciones: Some("Anulación por error en factura".to_owned()),
        referencia_factura: ReferenciaFacturaAutorizada {
            numero: "SETT900".to_owned(),
            fecha: "2026-03-01".to_owned(),
            cufe: "CUFE-ORIG-123".to_owned(),
        },
        borrador,
        totales,
        resolucion: ResolucionEmpresa {
            numero: "18760000001".to_owned(),
            prefijo: prefijo.to_owned(),
            rango_desde: 1,
            rango_hasta: 5000,
            fecha_desde: chrono::NaiveDate::from_ymd_opt(2019, 1, 19).unwrap(),
            fecha_hasta: chrono::NaiveDate::from_ymd_opt(2030, 1, 19).unwrap(),
        },
        envio_anterior: None,
    }
}

pub fn solicitud_nota_debito_ejemplo(
    nota_debito_id: Uuid,
    empresa_id: Uuid,
    tax_percent: &str,
    prefijo: &str,
) -> SolicitudEmisionNotaDebito {
    let borrador = Borrador {
        issue_date: "2026-03-03".to_owned(),
        due_date: None,
        currency: "COP".to_owned(),
        payment_form: FormaPago::Cash,
        payment_method: MetodoPago::Cash,
        customer: ClienteBorrador {
            document_type: "CC".to_owned(),
            document_number: "900111222".to_owned(),
            name: "Nombre Cliente Secreto".to_owned(),
            email: "cliente@example.com".to_owned(),
            address: "Calle 9".to_owned(),
            city: "Medellín".to_owned(),
            phone: "3001002003".to_owned(),
            dv: String::new(),
            type_organization: TipoOrganizacion::Person,
        },
        items: vec![ItemBorrador {
            description: "Intereses de mora".to_owned(),
            quantity: "1".to_owned(),
            unit_price: "100.00".to_owned(),
            discount_percent: "0".to_owned(),
            tax_percent: tax_percent.into(),
        }],
        notes: "Nota desde borrador".to_owned(),
    };
    let validado = validar_borrador(&borrador).expect("borrador válido");
    let totales = calcular_totales_documento(&validado);
    SolicitudEmisionNotaDebito {
        nota_debito_id,
        empresa_id,
        motivo_correccion_id: "1".to_owned(),
        observaciones: Some("Cobro de intereses por mora".to_owned()),
        referencia_factura: ReferenciaFacturaAutorizada {
            numero: "SETT900".to_owned(),
            fecha: "2026-03-01".to_owned(),
            cufe: "CUFE-ORIG-123".to_owned(),
        },
        borrador,
        totales,
        resolucion: ResolucionEmpresa {
            numero: "18760000002".to_owned(),
            prefijo: prefijo.to_owned(),
            rango_desde: 1,
            rango_hasta: 5000,
            fecha_desde: chrono::NaiveDate::from_ymd_opt(2019, 1, 19).unwrap(),
            fecha_hasta: chrono::NaiveDate::from_ymd_opt(2030, 1, 19).unwrap(),
        },
        envio_anterior: None,
    }
}
