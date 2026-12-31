use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::{json, Value};

use super::borrador::{Borrador, ClienteBorrador, FormaPago, ItemBorrador};
use super::iva::{IvaSolicitado, TarifaIva};
use super::totales::calcular_totales_documento;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErrorCampo {
    pub loc: Vec<Value>,
    pub msg: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed: Option<Vec<&'static str>>,
}

impl ErrorCampo {
    pub fn nuevo(loc: Vec<Value>, msg: impl Into<String>) -> Self {
        Self {
            loc,
            msg: msg.into(),
            allowed: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemValidado {
    pub description: String,
    pub quantity: Decimal,
    pub unit_price: Decimal,
    pub discount_percent: Decimal,
    pub tax_percent: TarifaIva,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BorradorValidado {
    pub items: Vec<ItemValidado>,
}

const MAX_ITEMS: usize = 500;
const MAX_CANTIDAD: i64 = 1_000_000_000;
const MAX_PRECIO_UNITARIO: i64 = 1_000_000_000_000;
const MAX_DESC_ITEM: usize = 500;
const MAX_NOTAS: usize = 2000;
const MAX_CAMPO_CLIENTE: usize = 200;
pub fn validar_borrador(borrador: &Borrador) -> Result<BorradorValidado, Vec<ErrorCampo>> {
    let mut errores = Vec::new();
    validar_moneda(borrador, &mut errores);
    validar_notas(borrador, &mut errores);
    validar_fechas(borrador, &mut errores);
    validar_cliente(borrador, &mut errores);
    let items = validar_items(borrador, &mut errores);
    if errores.is_empty() && items.len() == borrador.items.len() {
        validar_totales_con_tope(
            &BorradorValidado {
                items: items.clone(),
            },
            &mut errores,
        );
    }
    if !errores.is_empty() {
        return Err(errores);
    }
    Ok(BorradorValidado { items })
}

fn prefijo_body(mut segmentos: Vec<Value>) -> Vec<Value> {
    let mut loc = vec![json!("body")];
    loc.append(&mut segmentos);
    loc
}

fn push_error(errores: &mut Vec<ErrorCampo>, loc: Vec<Value>, msg: impl Into<String>) {
    errores.push(ErrorCampo::nuevo(loc, msg));
}

fn validar_moneda(borrador: &Borrador, errores: &mut Vec<ErrorCampo>) {
    if borrador.currency != "COP" {
        push_error(
            errores,
            prefijo_body(vec![json!("currency")]),
            "La moneda debe ser COP.",
        );
    }
}

fn validar_notas(borrador: &Borrador, errores: &mut Vec<ErrorCampo>) {
    if borrador.notes.chars().count() > MAX_NOTAS {
        push_error(
            errores,
            prefijo_body(vec![json!("notes")]),
            "Las notas superan la longitud máxima.",
        );
    }
}

fn validar_fecha_emision(issue_date: &str, errores: &mut Vec<ErrorCampo>) -> Option<NaiveDate> {
    match parsear_fecha(issue_date) {
        Some(f) => Some(f),
        None => {
            push_error(
                errores,
                prefijo_body(vec![json!("issue_date")]),
                "Fecha de emisión inválida.",
            );
            None
        }
    }
}

fn validar_fecha_vencimiento_parse(
    due_date: &Option<String>,
    errores: &mut Vec<ErrorCampo>,
) -> Option<Option<NaiveDate>> {
    match due_date {
        None => Some(None),
        Some(s) if s.trim().is_empty() => Some(None),
        Some(s) => match parsear_fecha(s) {
            Some(f) => Some(Some(f)),
            None => {
                push_error(
                    errores,
                    prefijo_body(vec![json!("due_date")]),
                    "Fecha de vencimiento inválida.",
                );
                None
            }
        },
    }
}

fn validar_fechas_vencimiento_reglas(
    borrador: &Borrador,
    issue: NaiveDate,
    due: Option<NaiveDate>,
    errores: &mut Vec<ErrorCampo>,
) {
    if matches!(borrador.payment_form, FormaPago::Credit) && due.is_none() {
        push_error(
            errores,
            prefijo_body(vec![json!("due_date")]),
            "La fecha de vencimiento es obligatoria para crédito.",
        );
    }
    if let Some(d) = due {
        if d < issue {
            push_error(
                errores,
                prefijo_body(vec![json!("due_date")]),
                "La fecha de vencimiento no puede ser anterior a la emisión.",
            );
        }
    }
}

fn validar_fechas(borrador: &Borrador, errores: &mut Vec<ErrorCampo>) {
    let issue = match validar_fecha_emision(&borrador.issue_date, errores) {
        Some(f) => f,
        None => return,
    };
    let due = match validar_fecha_vencimiento_parse(&borrador.due_date, errores) {
        Some(d) => d,
        None => return,
    };
    validar_fechas_vencimiento_reglas(borrador, issue, due, errores);
}

fn validar_largo_campo(
    valor: &str,
    loc: Vec<Value>,
    max: usize,
    mensaje: &str,
    errores: &mut Vec<ErrorCampo>,
) {
    if valor.chars().count() > max {
        push_error(errores, loc, mensaje);
    }
}

fn loc_cliente(campo: &str) -> Vec<Value> {
    prefijo_body(vec![json!("customer"), json!(campo)])
}

fn validar_cliente_longitudes_opcionales(c: &ClienteBorrador, errores: &mut Vec<ErrorCampo>) {
    for (campo, valor) in [
        ("email", c.email.as_str()),
        ("address", c.address.as_str()),
        ("city", c.city.as_str()),
        ("phone", c.phone.as_str()),
        ("dv", c.dv.as_str()),
        ("document_type", c.document_type.as_str()),
    ] {
        validar_largo_campo(
            valor,
            loc_cliente(campo),
            MAX_CAMPO_CLIENTE,
            "El campo del cliente supera la longitud máxima.",
            errores,
        );
    }
}

fn validar_cliente_longitudes(c: &ClienteBorrador, errores: &mut Vec<ErrorCampo>) {
    validar_largo_campo(
        &c.name,
        loc_cliente("name"),
        MAX_CAMPO_CLIENTE,
        "El nombre del cliente supera la longitud máxima.",
        errores,
    );
    validar_largo_campo(
        &c.document_number,
        loc_cliente("document_number"),
        MAX_CAMPO_CLIENTE,
        "El documento del cliente supera la longitud máxima.",
        errores,
    );
    validar_cliente_longitudes_opcionales(c, errores);
}

fn validar_cliente_requeridos(c: &ClienteBorrador, errores: &mut Vec<ErrorCampo>) {
    if c.name.trim().is_empty() {
        push_error(
            errores,
            prefijo_body(vec![json!("customer"), json!("name")]),
            "El nombre del cliente es obligatorio.",
        );
    }
    if c.document_number.trim().is_empty() {
        push_error(
            errores,
            prefijo_body(vec![json!("customer"), json!("document_number")]),
            "El documento del cliente es obligatorio.",
        );
    }
}

fn validar_cliente(borrador: &Borrador, errores: &mut Vec<ErrorCampo>) {
    let c = &borrador.customer;
    validar_cliente_longitudes(c, errores);
    validar_cliente_requeridos(c, errores);
}

fn validar_items_cantidad(borrador: &Borrador, errores: &mut Vec<ErrorCampo>) -> bool {
    if borrador.items.is_empty() {
        push_error(
            errores,
            prefijo_body(vec![json!("items")]),
            "Debe incluir al menos un ítem.",
        );
        return false;
    }
    if borrador.items.len() > MAX_ITEMS {
        push_error(
            errores,
            prefijo_body(vec![json!("items")]),
            "El documento supera el número máximo de ítems.",
        );
        return false;
    }
    true
}

fn validar_items(borrador: &Borrador, errores: &mut Vec<ErrorCampo>) -> Vec<ItemValidado> {
    if !validar_items_cantidad(borrador, errores) {
        return Vec::new();
    }
    let mut validados = Vec::with_capacity(borrador.items.len());
    for (idx, item) in borrador.items.iter().enumerate() {
        if let Some(v) = validar_item(item, idx, errores) {
            validados.push(v);
        }
    }
    validados
}

fn loc_item(idx: usize, campo: &str) -> Vec<Value> {
    prefijo_body(vec![json!("items"), json!(idx), json!(campo)])
}

fn rechazar_decimal(
    errores: &mut Vec<ErrorCampo>,
    loc: Vec<Value>,
    msg: impl Into<String>,
) -> Option<Decimal> {
    push_error(errores, loc, msg);
    None
}

fn validar_descripcion(item: &ItemBorrador, idx: usize, errores: &mut Vec<ErrorCampo>) -> bool {
    let mut ok = true;
    if item.description.trim().is_empty() {
        push_error(
            errores,
            loc_item(idx, "description"),
            "La descripción es obligatoria.",
        );
        ok = false;
    }
    if item.description.chars().count() > MAX_DESC_ITEM {
        push_error(
            errores,
            loc_item(idx, "description"),
            "La descripción supera la longitud máxima.",
        );
        ok = false;
    }
    ok
}

fn validar_cantidad(raw: &str, idx: usize, errores: &mut Vec<ErrorCampo>) -> Option<Decimal> {
    let loc = loc_item(idx, "quantity");
    let d = parsear_decimal_campo(raw, loc.clone(), 6, errores)?;
    if d <= Decimal::ZERO {
        return rechazar_decimal(errores, loc, "La cantidad debe ser mayor que cero.");
    }
    if excede_cantidad_maxima(d) {
        return rechazar_decimal(errores, loc, "La cantidad supera el máximo permitido.");
    }
    Some(d)
}

fn validar_precio_unitario(
    raw: &str,
    idx: usize,
    errores: &mut Vec<ErrorCampo>,
) -> Option<Decimal> {
    let loc = loc_item(idx, "unit_price");
    let d = parsear_decimal_campo(raw, loc.clone(), 2, errores)?;
    if d < Decimal::ZERO {
        return rechazar_decimal(errores, loc, "El precio no puede ser negativo.");
    }
    if excede_precio_maximo(d) {
        return rechazar_decimal(
            errores,
            loc_item(idx, "unit_price"),
            "El precio supera el máximo permitido.",
        );
    }
    Some(d)
}

fn validar_porcentaje(
    raw: &str,
    idx: usize,
    campo: &str,
    mensaje_rango: &str,
    errores: &mut Vec<ErrorCampo>,
) -> Option<Decimal> {
    let loc = loc_item(idx, campo);
    let d = parsear_decimal_campo(raw, loc.clone(), 2, errores)?;
    if !rango_porcentaje(d) {
        return rechazar_decimal(errores, loc_item(idx, campo), mensaje_rango);
    }
    Some(d)
}

fn validar_tarifa_iva(
    solicitado: &IvaSolicitado,
    idx: usize,
    errores: &mut Vec<ErrorCampo>,
) -> Option<TarifaIva> {
    let tarifa = solicitado.tarifa();
    if tarifa.is_none() {
        errores.push(ErrorCampo {
            loc: loc_item(idx, "tax_percent"),
            msg: "El IVA debe ser 0, 5 o 19.".to_owned(),
            allowed: Some(TarifaIva::valores_permitidos()),
        });
    }
    tarifa
}

fn validar_item_porcentajes(
    item: &ItemBorrador,
    idx: usize,
    errores: &mut Vec<ErrorCampo>,
) -> (Option<Decimal>, Option<TarifaIva>) {
    let discount_percent = validar_porcentaje(
        &item.discount_percent,
        idx,
        "discount_percent",
        "El descuento debe estar entre 0 y 100.",
        errores,
    );
    let tax_percent = validar_tarifa_iva(&item.tax_percent, idx, errores);
    (discount_percent, tax_percent)
}

fn validar_item_decimales(
    item: &ItemBorrador,
    idx: usize,
    errores: &mut Vec<ErrorCampo>,
) -> Option<(Decimal, Decimal, Decimal, TarifaIva)> {
    let quantity = validar_cantidad(&item.quantity, idx, errores);
    let unit_price = validar_precio_unitario(&item.unit_price, idx, errores);
    let (discount_percent, tax_percent) = validar_item_porcentajes(item, idx, errores);
    match (quantity, unit_price, discount_percent, tax_percent) {
        (Some(q), Some(u), Some(d), Some(t)) => Some((q, u, d, t)),
        _ => None,
    }
}

fn validar_item(
    item: &ItemBorrador,
    idx: usize,
    errores: &mut Vec<ErrorCampo>,
) -> Option<ItemValidado> {
    let descripcion_ok = validar_descripcion(item, idx, errores);
    let decimales = validar_item_decimales(item, idx, errores);
    if !descripcion_ok || decimales.is_none() {
        return None;
    }
    let (quantity, unit_price, discount_percent, tax_percent) = decimales?;
    Some(ItemValidado {
        description: item.description.clone(),
        quantity,
        unit_price,
        discount_percent,
        tax_percent,
    })
}

fn excede_cantidad_maxima(cantidad: Decimal) -> bool {
    cantidad > Decimal::from(MAX_CANTIDAD)
}

fn excede_precio_maximo(precio: Decimal) -> bool {
    precio > Decimal::from(MAX_PRECIO_UNITARIO)
}

fn validar_totales_con_tope(borrador: &BorradorValidado, errores: &mut Vec<ErrorCampo>) {
    let max = Decimal::new(999_999_999_999_999_999, 2);
    let totales = calcular_totales_documento(borrador);
    if valor_supera_tope(&totales.subtotal, &max)
        || valor_supera_tope(&totales.descuento, &max)
        || valor_supera_tope(&totales.impuesto, &max)
        || valor_supera_tope(&totales.total, &max)
    {
        push_error(
            errores,
            prefijo_body(vec![json!("items")]),
            "El total excede el máximo permitido.",
        );
    }
}

fn valor_supera_tope(valor: &Decimal, max: &Decimal) -> bool {
    valor.abs() > *max
}

fn rango_porcentaje(valor: Decimal) -> bool {
    valor >= Decimal::ZERO && valor <= Decimal::ONE_HUNDRED
}

fn parsear_fecha(s: &str) -> Option<NaiveDate> {
    if s.len() != 10 || s.bytes().any(|b| b.is_ascii_whitespace()) {
        return None;
    }
    let b = s.as_bytes();
    if b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    if !es_segmento_fecha(&s[0..4], 4)
        || !es_segmento_fecha(&s[5..7], 2)
        || !es_segmento_fecha(&s[8..10], 2)
    {
        return None;
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

fn es_segmento_fecha(s: &str, largo: usize) -> bool {
    s.len() == largo && s.chars().all(|c| c.is_ascii_digit())
}

fn parsear_decimal_campo(
    raw: &str,
    loc: Vec<Value>,
    max_decimales: u32,
    errores: &mut Vec<ErrorCampo>,
) -> Option<Decimal> {
    if !es_cadena_decimal_plana(raw) {
        push_error(errores, loc, "Valor numérico inválido.");
        return None;
    }
    if !decimales_permitidos(raw, max_decimales) {
        push_error(errores, loc, "Demasiados decimales en el valor.");
        return None;
    }
    match Decimal::from_str_exact(raw) {
        Ok(d) => Some(d),
        Err(_) => {
            push_error(errores, loc, "Valor numérico inválido.");
            None
        }
    }
}

fn es_cadena_decimal_plana(raw: &str) -> bool {
    if raw.is_empty() || raw.chars().any(char::is_whitespace) {
        return false;
    }
    if raw.contains(['e', 'E', '+', ',']) {
        return false;
    }
    es_cadena_decimal_plana_cuerpo(raw.strip_prefix('-').unwrap_or(raw))
}

fn es_cadena_decimal_plana_cuerpo(cuerpo: &str) -> bool {
    if cuerpo.is_empty() {
        return false;
    }
    let (entero, fraccion) = match cuerpo.split_once('.') {
        None => (cuerpo, ""),
        Some((a, b)) => (a, b),
    };
    if entero.is_empty() && fraccion.is_empty() {
        return false;
    }
    entero.chars().all(|c| c.is_ascii_digit()) && fraccion.chars().all(|c| c.is_ascii_digit())
}

fn decimales_permitidos(raw: &str, max: u32) -> bool {
    match raw.find('.') {
        None => true,
        Some(pos) => {
            let frac = &raw[pos + 1..];
            frac.len() <= max as usize && frac.chars().all(|c| c.is_ascii_digit())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facturas::{MetodoPago, TipoOrganizacion};

    fn item_borrador() -> ItemBorrador {
        ItemBorrador {
            description: "Servicio".to_owned(),
            quantity: "1".to_owned(),
            unit_price: "10".to_owned(),
            discount_percent: "0".to_owned(),
            tax_percent: "19".into(),
        }
    }

    fn borrador() -> Borrador {
        Borrador {
            issue_date: "2026-10-27".to_owned(),
            due_date: None,
            currency: "COP".to_owned(),
            payment_form: FormaPago::Cash,
            payment_method: MetodoPago::Cash,
            customer: ClienteBorrador {
                document_type: "NIT".to_owned(),
                document_number: "900111222".to_owned(),
                name: "Cliente".to_owned(),
                email: "cliente@example.com".to_owned(),
                address: "Calle 10".to_owned(),
                city: "149".to_owned(),
                phone: "3001234567".to_owned(),
                dv: "7".to_owned(),
                type_organization: TipoOrganizacion::Company,
            },
            items: vec![item_borrador()],
            notes: String::new(),
        }
    }

    fn errores_de(borrador: &Borrador) -> Vec<ErrorCampo> {
        validar_borrador(borrador).err().unwrap_or_default()
    }

    fn error_en_body(segmentos: &[&str], msg: &str) -> ErrorCampo {
        ErrorCampo::nuevo(
            prefijo_body(segmentos.iter().map(|s| json!(s)).collect()),
            msg,
        )
    }

    #[test]
    fn notas_admiten_el_maximo_y_rechazan_uno_mas() {
        let mut b = borrador();
        b.notes = "ñ".repeat(MAX_NOTAS);
        assert_eq!(errores_de(&b), vec![]);
        b.notes.push('ñ');
        assert_eq!(
            errores_de(&b),
            vec![error_en_body(
                &["notes"],
                "Las notas superan la longitud máxima."
            )]
        );
    }

    #[test]
    fn vencimiento_igual_a_emision_es_valido_y_el_dia_anterior_no() {
        for forma in [FormaPago::Cash, FormaPago::Credit] {
            let mut b = borrador();
            b.payment_form = forma;
            b.due_date = Some(b.issue_date.clone());
            assert_eq!(errores_de(&b), vec![]);
            b.due_date = Some("2026-10-26".to_owned());
            assert_eq!(
                errores_de(&b),
                vec![error_en_body(
                    &["due_date"],
                    "La fecha de vencimiento no puede ser anterior a la emisión."
                )]
            );
        }
    }

    #[test]
    fn largo_de_campo_cuenta_caracteres_con_limite_inclusivo() {
        for (largo, esperado) in [(2, 0), (3, 0), (4, 1), (5, 1)] {
            let mut errores = Vec::new();
            validar_largo_campo(
                &"é".repeat(largo),
                vec![json!("campo")],
                3,
                "largo",
                &mut errores,
            );
            assert_eq!(errores.len(), esperado, "largo {largo}");
        }
    }

    #[test]
    fn loc_de_cliente_incluye_body_customer_y_campo() {
        assert_eq!(
            loc_cliente("email"),
            vec![json!("body"), json!("customer"), json!("email")]
        );
    }

    type EditorCliente = fn(&mut ClienteBorrador, String);

    #[test]
    fn cada_campo_del_cliente_tiene_limite_de_longitud() {
        let opcional = "El campo del cliente supera la longitud máxima.";
        let campos: [(&str, &str, EditorCliente); 8] = [
            (
                "name",
                "El nombre del cliente supera la longitud máxima.",
                |c, v| c.name = v,
            ),
            (
                "document_number",
                "El documento del cliente supera la longitud máxima.",
                |c, v| c.document_number = v,
            ),
            ("email", opcional, |c, v| c.email = v),
            ("address", opcional, |c, v| c.address = v),
            ("city", opcional, |c, v| c.city = v),
            ("phone", opcional, |c, v| c.phone = v),
            ("dv", opcional, |c, v| c.dv = v),
            ("document_type", opcional, |c, v| c.document_type = v),
        ];
        for (campo, mensaje, editar) in campos {
            let mut b = borrador();
            editar(&mut b.customer, "1".repeat(MAX_CAMPO_CLIENTE));
            assert_eq!(errores_de(&b), vec![], "{campo}");
            editar(&mut b.customer, "1".repeat(MAX_CAMPO_CLIENTE + 1));
            assert_eq!(
                errores_de(&b),
                vec![error_en_body(&["customer", campo], mensaje)]
            );
        }
    }

    #[test]
    fn cantidad_de_items_admite_el_maximo_exacto() {
        let mut b = borrador();
        b.items = vec![item_borrador(); MAX_ITEMS];
        let validado = validar_borrador(&b).expect("maximo de items");
        assert_eq!(validado.items.len(), MAX_ITEMS);
        b.items.push(item_borrador());
        assert_eq!(
            errores_de(&b),
            vec![error_en_body(
                &["items"],
                "El documento supera el número máximo de ítems."
            )]
        );
    }

    #[test]
    fn descripcion_admite_el_maximo_exacto() {
        let mut item = item_borrador();
        item.description = "á".repeat(MAX_DESC_ITEM);
        let mut errores = Vec::new();
        assert!(validar_descripcion(&item, 0, &mut errores));
        assert_eq!(errores, vec![]);
        item.description.push('á');
        assert!(!validar_descripcion(&item, 0, &mut errores));
        assert_eq!(errores.len(), 1);
        assert_eq!(errores[0].loc, loc_item(0, "description"));
    }

    #[test]
    fn item_con_descripcion_invalida_y_decimales_validos_se_descarta() {
        let mut item = item_borrador();
        item.description = "  ".to_owned();
        let mut errores = Vec::new();
        assert_eq!(validar_item(&item, 0, &mut errores), None);
        assert_eq!(errores.len(), 1);
    }

    #[test]
    fn item_valido_conserva_sus_valores() {
        let mut errores = Vec::new();
        assert_eq!(
            validar_item(&item_borrador(), 0, &mut errores),
            Some(ItemValidado {
                description: "Servicio".to_owned(),
                quantity: Decimal::ONE,
                unit_price: Decimal::TEN,
                discount_percent: Decimal::ZERO,
                tax_percent: TarifaIva::Diecinueve,
            })
        );
        assert_eq!(errores, vec![]);
    }

    #[test]
    fn con_errores_previos_no_se_revisa_el_tope_de_totales() {
        let mut b = borrador();
        b.items[0].quantity = MAX_CANTIDAD.to_string();
        b.items[0].unit_price = MAX_PRECIO_UNITARIO.to_string();
        b.currency = "USD".to_owned();
        assert_eq!(
            errores_de(&b),
            vec![error_en_body(&["currency"], "La moneda debe ser COP.")]
        );
    }

    fn errores_de_tope(precio: i64, descuento: i64, tarifa: TarifaIva) -> Vec<ErrorCampo> {
        let borrador = BorradorValidado {
            items: vec![ItemValidado {
                description: "Servicio".to_owned(),
                quantity: Decimal::ONE,
                unit_price: Decimal::from(precio),
                discount_percent: Decimal::from(descuento),
                tax_percent: tarifa,
            }],
        };
        let mut errores = Vec::new();
        validar_totales_con_tope(&borrador, &mut errores);
        errores
    }

    fn excedido() -> Vec<ErrorCampo> {
        vec![error_en_body(
            &["items"],
            "El total excede el máximo permitido.",
        )]
    }

    #[test]
    fn tope_se_aplica_cuando_solo_el_subtotal_lo_supera() {
        assert_eq!(
            errores_de_tope(12_000_000_000_000_000, 50, TarifaIva::Cero),
            excedido()
        );
    }

    #[test]
    fn tope_se_aplica_cuando_solo_el_descuento_lo_supera() {
        assert_eq!(
            errores_de_tope(4_000_000_000_000_000, 300, TarifaIva::Cero),
            excedido()
        );
    }

    #[test]
    fn tope_se_aplica_cuando_solo_el_impuesto_lo_supera() {
        let item = |precio: i64, tarifa: TarifaIva| ItemValidado {
            description: "Servicio".to_owned(),
            quantity: Decimal::ONE,
            unit_price: Decimal::from(precio),
            discount_percent: Decimal::ZERO,
            tax_percent: tarifa,
        };
        let borrador = BorradorValidado {
            items: vec![
                item(60_000_000_000_000_000, TarifaIva::Diecinueve),
                item(-65_000_000_000_000_000, TarifaIva::Cero),
            ],
        };
        let max = Decimal::new(999_999_999_999_999_999, 2);
        let totales = calcular_totales_documento(&borrador);
        assert!(!valor_supera_tope(&totales.subtotal, &max));
        assert!(!valor_supera_tope(&totales.descuento, &max));
        assert!(!valor_supera_tope(&totales.total, &max));
        assert!(valor_supera_tope(&totales.impuesto, &max));

        let mut errores = Vec::new();
        validar_totales_con_tope(&borrador, &mut errores);
        assert_eq!(errores, excedido());
    }

    #[test]
    fn tope_se_aplica_cuando_solo_el_total_lo_supera() {
        assert_eq!(
            errores_de_tope(9_000_000_000_000_000, 0, TarifaIva::Diecinueve),
            excedido()
        );
    }

    #[test]
    fn tope_no_se_aplica_por_debajo_del_maximo() {
        assert_eq!(
            errores_de_tope(8_000_000_000_000_000, 0, TarifaIva::Diecinueve),
            vec![]
        );
    }

    #[test]
    fn valor_igual_al_tope_no_lo_supera() {
        let max = Decimal::new(100, 2);
        assert!(!valor_supera_tope(&max, &max));
        assert!(!valor_supera_tope(&-max, &max));
        assert!(valor_supera_tope(&Decimal::new(101, 2), &max));
        assert!(valor_supera_tope(&Decimal::new(-101, 2), &max));
    }

    #[test]
    fn rango_porcentaje_es_de_cero_a_cien_inclusive() {
        assert!(rango_porcentaje(Decimal::ZERO));
        assert!(rango_porcentaje(Decimal::ONE_HUNDRED));
        assert!(!rango_porcentaje(Decimal::new(-1, 2)));
        assert!(!rango_porcentaje(Decimal::new(10001, 2)));
    }

    #[test]
    fn parsear_fecha_acepta_solo_iso_estricto() {
        assert_eq!(
            parsear_fecha("2024-02-29"),
            NaiveDate::from_ymd_opt(2024, 2, 29)
        );
        for fecha in [
            "",
            "2026",
            "2026-10-2",
            "2026-10-270",
            "2026/10-27",
            "2026-10/27",
            "2026/10/27",
            "202é10-27",
            "+026-10-27",
            "-026-10-27",
            "2026-\u{b}1-27",
            "2026-10-\u{b}7",
            "2026-13-01",
            "2026-00-01",
            "2026-01-00",
            "2025-02-29",
            "2026-aa-01",
        ] {
            assert_eq!(parsear_fecha(fecha), None, "{fecha:?}");
        }
    }

    #[test]
    fn segmento_de_fecha_exige_largo_y_solo_digitos() {
        assert!(es_segmento_fecha("2026", 4));
        assert!(!es_segmento_fecha("26", 4));
        assert!(!es_segmento_fecha("20a6", 4));
        assert!(!es_segmento_fecha("+026", 4));
    }

    #[test]
    fn cadena_decimal_plana_rechaza_formatos_ajenos() {
        for raw in ["0", "12.50", "-3", ".5", "5."] {
            assert!(es_cadena_decimal_plana(raw), "{raw:?}");
        }
        for raw in [
            "", " ", "1 ", "\u{a0}1", "-", ".", "--1", "1e5", "1E5", "+1", "1,5", "1.2.3", "abc",
        ] {
            assert!(!es_cadena_decimal_plana(raw), "{raw:?}");
        }
    }

    #[test]
    fn cuerpo_decimal_exige_digitos_en_entero_y_fraccion() {
        assert!(es_cadena_decimal_plana_cuerpo("10.25"));
        for cuerpo in ["", ".", "a", "a.1", "1.a", "-1"] {
            assert!(!es_cadena_decimal_plana_cuerpo(cuerpo), "{cuerpo:?}");
        }
    }
}
