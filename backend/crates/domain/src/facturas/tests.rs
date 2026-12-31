use rust_decimal::Decimal;
use serde_json::json;

use super::borrador::{
    Borrador, ClienteBorrador, FormaPago, ItemBorrador, MetodoPago, TipoOrganizacion,
};
use super::emitibilidad::{motivo_no_emitible, MotivoNoEmitible};
use super::estado::EstadoFactura;
use super::totales::{calcular_totales_documento, redondear_a_centavos, totales_a_front};
use super::validacion::{validar_borrador, ErrorCampo};
use crate::{DomainError, RolEmpresa};

fn cliente_base() -> ClienteBorrador {
    ClienteBorrador {
        document_type: "NIT".to_owned(),
        document_number: "900111222".to_owned(),
        name: "Cliente de prueba".to_owned(),
        email: "cliente@example.com".to_owned(),
        address: "Calle 10".to_owned(),
        city: "149".to_owned(),
        phone: "3001234567".to_owned(),
        dv: "7".to_owned(),
        type_organization: TipoOrganizacion::Company,
    }
}

fn borrador_base(items: Vec<ItemBorrador>) -> Borrador {
    Borrador {
        issue_date: "2026-10-27".to_owned(),
        due_date: None,
        currency: "COP".to_owned(),
        payment_form: FormaPago::Cash,
        payment_method: MetodoPago::Cash,
        customer: cliente_base(),
        items,
        notes: String::new(),
    }
}

fn item(qty: &str, price: &str, disc: &str, tax: &str) -> ItemBorrador {
    ItemBorrador {
        description: "Servicio".to_owned(),
        quantity: qty.to_owned(),
        unit_price: price.to_owned(),
        discount_percent: disc.to_owned(),
        tax_percent: tax.into(),
    }
}

fn totales_front(borrador: &Borrador) -> super::totales::TotalesFront {
    let validado = validar_borrador(borrador).expect("borrador valido");
    let t = calcular_totales_documento(&validado);
    totales_a_front(&t)
}

#[test]
fn ejemplo_frontend_dos_por_cien_cinco() {
    let b = borrador_base(vec![item("2", "100.05", "0", "19")]);
    let f = totales_front(&b);
    assert_eq!(f.subtotal, "200.10");
    assert_eq!(f.discount, "0.00");
    assert_eq!(f.tax, "38.02");
    assert_eq!(f.total, "238.12");
}

#[test]
fn ejemplo_frontend_diez_mil() {
    let b = borrador_base(vec![item("1", "10000", "0", "19")]);
    let f = totales_front(&b);
    assert_eq!(f.subtotal, "10000.00");
    assert_eq!(f.discount, "0.00");
    assert_eq!(f.tax, "1900.00");
    assert_eq!(f.total, "11900.00");
}

#[test]
fn redondeo_medio_alejado_de_cero() {
    let r = redondear_a_centavos(Decimal::new(5, 3));
    assert_eq!(r, Decimal::new(1, 2));
    let b = borrador_base(vec![item("0.125", "1", "0", "0")]);
    let f = totales_front(&b);
    assert_eq!(f.subtotal, "0.13");
    assert_eq!(f.total, "0.13");
}

#[test]
fn descuento_con_redondeo() {
    let b = borrador_base(vec![item("3", "10.01", "33.33", "19")]);
    let f = totales_front(&b);
    assert_eq!(f.subtotal, "30.03");
    assert_eq!(f.discount, "10.01");
    assert_eq!(f.tax, "3.80");
    assert_eq!(f.total, "23.82");
}

#[test]
fn varias_tarifas_impuesto_en_un_documento() {
    let b = borrador_base(vec![
        item("1", "100", "0", "0"),
        item("1", "100", "0", "5"),
        item("1", "100", "0", "19"),
    ]);
    let f = totales_front(&b);
    assert_eq!(f.subtotal, "300.00");
    assert_eq!(f.tax, "24.00");
    assert_eq!(f.total, "324.00");
}

#[test]
fn totales_grandes_sin_desborde() {
    let b = borrador_base(vec![item("1000000", "99999999.99", "0", "19")]);
    let f = totales_front(&b);
    assert_eq!(f.subtotal, "99999999990000.00");
    assert_eq!(f.tax, "18999999998100.00");
    assert_eq!(f.total, "118999999988100.00");
}

#[test]
fn validacion_items_vacios_y_campos_invalidos() {
    let mut b = borrador_base(vec![]);
    let err = validar_borrador(&b).expect_err("sin items");
    assert!(tiene_loc(&err, &["body", "items"]));
    assert!(err
        .iter()
        .any(|e| e.msg == "Debe incluir al menos un ítem."));

    b.items.push(item("1,5", "10", "0", "0"));
    let err = validar_borrador(&b).expect_err("cantidad invalida");
    assert!(tiene_loc(&err, &["body", "items", "0", "quantity"]));

    b.items[0].quantity = "-1".to_owned();
    let err = validar_borrador(&b).expect_err("cantidad negativa");
    assert!(err.iter().any(|e| e.msg.contains("mayor que cero")));

    b.items[0].quantity = "1".to_owned();
    b.items[0].tax_percent = "101".into();
    let err = validar_borrador(&b).expect_err("impuesto fuera de rango");
    assert!(tiene_loc(&err, &["body", "items", "0", "tax_percent"]));

    b.items[0].tax_percent = "0".into();
    b.items[0].unit_price = "1.234".to_owned();
    let err = validar_borrador(&b).expect_err("precio tres decimales");
    assert!(tiene_loc(&err, &["body", "items", "0", "unit_price"]));

    b.items[0].unit_price = "10".to_owned();
    b.payment_form = FormaPago::Credit;
    b.due_date = None;
    let err = validar_borrador(&b).expect_err("credito sin vencimiento");
    assert!(tiene_loc(&err, &["body", "due_date"]));

    b.customer.name = "  ".to_owned();
    let err = validar_borrador(&b).expect_err("nombre vacio");
    assert!(tiene_loc(&err, &["body", "customer", "name"]));
}

fn tiene_loc(errores: &[ErrorCampo], segmentos: &[&str]) -> bool {
    errores.iter().any(|e| loc_coincide(&e.loc, segmentos))
}

fn loc_coincide(loc: &[serde_json::Value], segmentos: &[&str]) -> bool {
    if loc.len() != segmentos.len() {
        return false;
    }
    segmentos.iter().enumerate().all(|(i, s)| {
        let esperado = json!(s);
        loc[i] == esperado
            || (s.parse::<u64>().ok().is_some() && loc[i] == json!(s.parse::<u64>().unwrap()))
    })
}

#[test]
fn estado_factura_ayudantes() {
    assert!(EstadoFactura::Draft.admite_edicion());
    assert!(!EstadoFactura::Authorized.admite_edicion());
    assert!(EstadoFactura::Draft.admite_emision());
    assert!(EstadoFactura::Rejected.admite_emision());
    assert!(EstadoFactura::ValidationError.admite_emision());
    assert!(!EstadoFactura::Unknown.admite_emision());
    assert!(EstadoFactura::Unknown.admite_conciliacion());
    assert!(EstadoFactura::Submitting.admite_conciliacion());
    assert!(!EstadoFactura::Draft.admite_conciliacion());
    assert_eq!(
        "authorized".parse::<EstadoFactura>().unwrap(),
        EstadoFactura::Authorized
    );
}

#[test]
fn validacion_varios_errores_en_el_mismo_item() {
    let b = borrador_base(vec![item("abc", "10", "0", "101")]);
    let err = validar_borrador(&b).expect_err("varios errores item");
    assert!(tiene_loc(&err, &["body", "items", "0", "quantity"]));
    assert!(tiene_loc(&err, &["body", "items", "0", "tax_percent"]));
}

#[test]
fn validacion_limites_items_y_campos() {
    let mut items = Vec::new();
    for _ in 0..501 {
        items.push(item("1", "1", "0", "0"));
    }
    let err = validar_borrador(&borrador_base(items)).expect_err("501 items");
    assert!(tiene_loc(&err, &["body", "items"]));

    let err = validar_borrador(&borrador_base(vec![item("1000000001", "1", "0", "0")]))
        .expect_err("cantidad max");
    assert!(tiene_loc(&err, &["body", "items", "0", "quantity"]));

    let err = validar_borrador(&borrador_base(vec![item("1", "1000000000001", "0", "0")]))
        .expect_err("precio max");
    assert!(tiene_loc(&err, &["body", "items", "0", "unit_price"]));

    let larga = "x".repeat(501);
    let mut it = item("1", "1", "0", "0");
    it.description = larga;
    let err = validar_borrador(&borrador_base(vec![it])).expect_err("desc larga");
    assert!(tiene_loc(&err, &["body", "items", "0", "description"]));
}

#[test]
fn validacion_notacion_cientifica_rechazada() {
    let b = borrador_base(vec![item("1e5", "10", "0", "0")]);
    let err = validar_borrador(&b).expect_err("1e5");
    assert!(tiene_loc(&err, &["body", "items", "0", "quantity"]));
}

#[test]
fn validacion_maximos_permitidos_sin_panico() {
    let b = borrador_base(vec![item("1000000000", "1000000000000", "0", "0")]);
    let err = validar_borrador(&b).expect_err("total excedido");
    assert!(tiene_loc(&err, &["body", "items"]));
    assert!(err
        .iter()
        .any(|e| e.msg.contains("El total excede el máximo permitido.")));
}

#[test]
fn validacion_decimal_plano_espacios_y_signo_mas() {
    let err =
        validar_borrador(&borrador_base(vec![item(" 5", "1", "0", "0")])).expect_err("espacio");
    assert!(tiene_loc(&err, &["body", "items", "0", "quantity"]));
    let err = validar_borrador(&borrador_base(vec![item("+5", "1", "0", "0")])).expect_err("mas");
    assert!(tiene_loc(&err, &["body", "items", "0", "quantity"]));
}

#[test]
fn solo_admin_y_facturador_escriben_facturas() {
    assert!(RolEmpresa::Admin.puede_escribir_facturas());
    assert!(RolEmpresa::Facturador.puede_escribir_facturas());
    assert!("solo_lectura".parse::<RolEmpresa>().is_err());
}

#[test]
fn validacion_fechas_estrictas_y_vencimiento_vacio() {
    let mut b = borrador_base(vec![item("1", "10", "0", "0")]);
    b.issue_date = "2026-2-3".to_owned();
    let err = validar_borrador(&b).expect_err("fecha corta");
    assert!(tiene_loc(&err, &["body", "issue_date"]));

    b.issue_date = " 2026-10-27".to_owned();
    let err = validar_borrador(&b).expect_err("fecha con espacio");
    assert!(tiene_loc(&err, &["body", "issue_date"]));

    b.issue_date = "2026-02-30".to_owned();
    let err = validar_borrador(&b).expect_err("fecha inexistente");
    assert!(tiene_loc(&err, &["body", "issue_date"]));

    b.issue_date = "2026-10-27".to_owned();
    b.due_date = Some("".to_owned());
    assert!(validar_borrador(&b).is_ok());

    b.due_date = Some("2026-10-01".to_owned());
    let err = validar_borrador(&b).expect_err("vencimiento anterior");
    assert!(tiene_loc(&err, &["body", "due_date"]));

    b.payment_form = FormaPago::Credit;
    b.due_date = Some("2026-11-01".to_owned());
    assert!(validar_borrador(&b).is_ok());
}

#[test]
fn validacion_moneda_y_decimales_extra() {
    let mut b = borrador_base(vec![item("1", "10", "0", "0")]);
    b.currency = "USD".to_owned();
    let err = validar_borrador(&b).expect_err("moneda");
    assert!(tiene_loc(&err, &["body", "currency"]));

    b.currency = "COP".to_owned();
    b.items[0].quantity = "1.1234567".to_owned();
    let err = validar_borrador(&b).expect_err("cantidad decimales");
    assert!(tiene_loc(&err, &["body", "items", "0", "quantity"]));

    b.items[0].quantity = "1".to_owned();
    b.items[0].discount_percent = "1.234".to_owned();
    let err = validar_borrador(&b).expect_err("porcentaje decimales");
    assert!(tiene_loc(&err, &["body", "items", "0", "discount_percent"]));
}

#[test]
fn estado_factura_rechaza_valor_desconocido() {
    assert!("borrador".parse::<EstadoFactura>().is_err());
}

fn motivo_de(borrador: &Borrador) -> Option<MotivoNoEmitible> {
    let validado = validar_borrador(borrador).expect("borrador valido");
    let totales = calcular_totales_documento(&validado);
    let desde = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    let hasta = chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    motivo_no_emitible(borrador, &totales, desde, hasta)
}

#[test]
fn emision_exige_correo_documento_total_y_vigencia() {
    let base = borrador_base(vec![item("1", "10", "0", "0")]);
    assert_eq!(motivo_de(&base), None);

    for correo in ["", "sin-arroba", "a@b", "a @b.co"] {
        let mut b = base.clone();
        b.customer.email = correo.to_owned();
        assert_eq!(motivo_de(&b), Some(MotivoNoEmitible::CorreoInvalido));
    }

    let mut b = base.clone();
    b.customer.document_number = "900.111.222-7".to_owned();
    assert_eq!(motivo_de(&b), Some(MotivoNoEmitible::DocumentoNoNumerico));
    b.customer.document_type = "PASSPORT".to_owned();
    assert_eq!(motivo_de(&b), None);

    let cero = borrador_base(vec![item("1", "0", "0", "0")]);
    assert_eq!(motivo_de(&cero), Some(MotivoNoEmitible::TotalEnCero));

    for fecha in ["2025-12-31", "2027-01-01"] {
        let mut b = base.clone();
        b.issue_date = fecha.to_owned();
        assert_eq!(motivo_de(&b), Some(MotivoNoEmitible::FueraDeVigencia));
    }
}

#[test]
fn cada_motivo_no_emitible_tiene_su_detalle() {
    for (motivo, detalle) in [
        (
            MotivoNoEmitible::CorreoInvalido,
            "Para emitir complete un correo válido del cliente.",
        ),
        (
            MotivoNoEmitible::DocumentoNoNumerico,
            "El documento del cliente debe tener solo dígitos, sin puntos ni dígito de verificación.",
        ),
        (
            MotivoNoEmitible::TotalEnCero,
            "El total de la factura debe ser mayor que cero para emitir.",
        ),
        (
            MotivoNoEmitible::FueraDeVigencia,
            "La fecha de emisión está fuera de la vigencia de la resolución de numeración.",
        ),
        (
            MotivoNoEmitible::IvaNoPermitido,
            "Para emitir, cada línea debe tener IVA 0, 5 o 19.",
        ),
    ] {
        assert_eq!(motivo.detalle(), detalle);
    }
}

#[test]
fn estado_factura_convierte_ida_y_vuelta() {
    for (estado, texto) in [
        (EstadoFactura::Draft, "draft"),
        (EstadoFactura::Queued, "queued"),
        (EstadoFactura::Submitting, "submitting"),
        (EstadoFactura::Authorized, "authorized"),
        (EstadoFactura::Rejected, "rejected"),
        (EstadoFactura::Unknown, "unknown"),
        (EstadoFactura::ValidationError, "validation_error"),
    ] {
        assert_eq!(estado.as_str(), texto);
        assert_eq!(texto.parse::<EstadoFactura>(), Ok(estado));
    }
    for texto in ["", "Draft", " draft", "xyzzy"] {
        assert_eq!(
            texto.parse::<EstadoFactura>(),
            Err(DomainError::EstadoFacturaInvalido(texto.to_owned()))
        );
    }
}
