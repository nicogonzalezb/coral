use std::collections::BTreeMap;

use coral_domain::facturas::{
    redondear_a_centavos, validar_borrador, validar_motivo_correccion, validar_referencia_factura,
    Borrador, FormaPago, Totales,
};
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::value::RawValue;

use super::super::{
    ErrorProveedor, SolicitudEmision, SolicitudEmisionNotaCredito, SolicitudEmisionNotaDebito,
};
use super::catalogos::{
    id_forma_pago, id_medio_pago, id_tipo_organizacion, ID_IDENTIFICACION_ITEM, ID_IMPUESTO_IVA,
    ID_NIVEL_FISCAL, ID_OPERACION_ESTANDAR, ID_OPERACION_NC_FEV, ID_OPERACION_ND_FEV,
    ID_PAIS_COLOMBIA, ID_PRECIO_REFERENCIA, ID_REGIMEN_CONTABLE, ID_TIPO_DOCUMENTO_FEV,
    ID_TIPO_DOCUMENTO_NC, ID_TIPO_DOCUMENTO_ND, ID_UNIDAD_MEDIDA,
};

#[derive(Clone)]
struct JsonNumero(Decimal);

impl JsonNumero {
    fn dos(valor: Decimal) -> Result<Self, ErrorProveedor> {
        Ok(Self(redondear_a_centavos(valor)))
    }

    fn valor(&self) -> Decimal {
        self.0
    }
}

impl Serialize for JsonNumero {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let texto = format!("{:.2}", self.0);
        let raw = RawValue::from_string(texto).map_err(serde::ser::Error::custom)?;
        raw.serialize(serializer)
    }
}

#[derive(Serialize)]
struct CuerpoEmision {
    uuid: String,
    resolution_number: String,
    prefix: String,
    operation_type_id: i64,
    type_document_id: i64,
    graphic_representation: i32,
    send_email: i32,
    date: String,
    currency_id: String,
    payments: Vec<PagoEmision>,
    customer: ClienteEmision,
    lines: Vec<LineaEmision>,
    tax_totals: Vec<ImpuestoCabecera>,
    legal_monetary_totals: TotalesMonetarios,
    notes: String,
}

#[derive(Serialize)]
struct DiscrepanciaNotaCredito {
    reference_id: String,
    response_id: String,
}

#[derive(Serialize)]
struct ReferenciaFacturaNotaCredito {
    number: String,
    date: String,
    uuid: String,
}

#[derive(Serialize)]
struct CuerpoEmisionNotaCredito {
    uuid: String,
    resolution_number: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    prefix: Option<String>,
    operation_type_id: i64,
    type_document_id: i64,
    graphic_representation: i32,
    send_email: i32,
    date: String,
    currency_id: String,
    discrepancy_response: DiscrepanciaNotaCredito,
    billing_reference: ReferenciaFacturaNotaCredito,
    payments: Vec<PagoEmision>,
    customer: ClienteEmision,
    lines: Vec<LineaEmision>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tax_totals: Option<Vec<ImpuestoCabecera>>,
    legal_monetary_totals: TotalesMonetarios,
    notes: String,
}

#[derive(Serialize)]
struct PagoEmision {
    payment_method_id: i64,
    means_payment_id: i64,
    value_paid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    payment_due_date: Option<String>,
}

#[derive(Serialize)]
struct ClienteEmision {
    company_name: String,
    dni: String,
    email: String,
    identity_document_id: String,
    type_organization_id: i64,
    tax_regime_id: i64,
    tax_level_id: i64,
    country_id: String,
    address: String,
    mobile: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    city_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    city_name: Option<String>,
}

#[derive(Clone, Serialize)]
struct LineaEmision {
    invoiced_quantity: String,
    quantity_units_id: String,
    line_extension_amount: String,
    free_of_charge_indicator: bool,
    description: String,
    code: String,
    type_item_identifications_id: String,
    reference_price_id: String,
    price_amount: String,
    base_quantity: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    allowance_charges: Option<Vec<DescuentoLinea>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tax_totals: Option<Vec<ImpuestoLinea>>,
}

#[derive(Clone, Serialize)]
struct DescuentoLinea {
    amount: String,
    base_amount: String,
    charge_indicator: bool,
    discount_id: i32,
    allowance_charge_reason: &'static str,
}

#[derive(Clone, Serialize)]
struct ImpuestoLinea {
    tax_id: String,
    tax_amount: JsonNumero,
    taxable_amount: JsonNumero,
    percent: JsonNumero,
}

#[derive(Serialize)]
struct ImpuestoCabecera {
    tax_id: String,
    tax_amount: JsonNumero,
    taxable_amount: JsonNumero,
    percent: JsonNumero,
}

#[derive(Serialize)]
struct TotalesMonetarios {
    line_extension_amount: String,
    tax_exclusive_amount: String,
    tax_inclusive_amount: String,
    payable_amount: String,
}

struct LineaImpuesto {
    gravable: Decimal,
    impuesto: Decimal,
    percent: Decimal,
}

struct LineaConstruida {
    linea: LineaEmision,
    extension: Decimal,
    impuesto: LineaImpuesto,
}

pub fn construir_cuerpo_emision(
    solicitud: &SolicitudEmision,
    currency_id: &str,
    identity_document_id: &str,
) -> Result<Vec<u8>, ErrorProveedor> {
    let validado = validar_borrador(&solicitud.borrador)
        .map_err(|_| ErrorProveedor::ConfiguracionIncompleta("borrador de factura inválido"))?;
    let lineas = lineas_desde_borrador(&validado)?;
    let tax_totals = agrupar_impuestos(&lineas)?;
    let monetary = totales_monetarios(&lineas, &tax_totals, &solicitud.totales)?;
    let cuerpo = armar_cuerpo_emision(
        solicitud,
        currency_id,
        identity_document_id,
        &lineas,
        tax_totals,
        monetary,
    )?;
    serde_json::to_vec(&cuerpo).map_err(|_| ErrorProveedor::RespuestaInvalida)
}

struct EntradaCuerpoNota<'a> {
    nota_id: uuid::Uuid,
    motivo_correccion_id: &'a str,
    observaciones: Option<&'a str>,
    referencia_factura: &'a coral_domain::facturas::ReferenciaFacturaAutorizada,
    borrador: &'a Borrador,
    totales: &'a Totales,
    resolucion: &'a crate::configuracion_emision::ResolucionEmpresa,
    operation_type_id: i64,
    type_document_id: i64,
    error_referencia: &'static str,
    error_borrador: &'static str,
}

pub fn construir_cuerpo_emision_nota_credito(
    solicitud: &SolicitudEmisionNotaCredito,
    currency_id: &str,
    identity_document_id: &str,
) -> Result<Vec<u8>, ErrorProveedor> {
    construir_cuerpo_emision_nota(
        &EntradaCuerpoNota {
            nota_id: solicitud.nota_credito_id,
            motivo_correccion_id: &solicitud.motivo_correccion_id,
            observaciones: solicitud.observaciones.as_deref(),
            referencia_factura: &solicitud.referencia_factura,
            borrador: &solicitud.borrador,
            totales: &solicitud.totales,
            resolucion: &solicitud.resolucion,
            operation_type_id: ID_OPERACION_NC_FEV,
            type_document_id: ID_TIPO_DOCUMENTO_NC,
            error_referencia: "referencia de factura inválida para nota crédito",
            error_borrador: "borrador de nota crédito inválido",
        },
        currency_id,
        identity_document_id,
    )
}

pub fn construir_cuerpo_emision_nota_debito(
    solicitud: &SolicitudEmisionNotaDebito,
    currency_id: &str,
    identity_document_id: &str,
) -> Result<Vec<u8>, ErrorProveedor> {
    construir_cuerpo_emision_nota(
        &EntradaCuerpoNota {
            nota_id: solicitud.nota_debito_id,
            motivo_correccion_id: &solicitud.motivo_correccion_id,
            observaciones: solicitud.observaciones.as_deref(),
            referencia_factura: &solicitud.referencia_factura,
            borrador: &solicitud.borrador,
            totales: &solicitud.totales,
            resolucion: &solicitud.resolucion,
            operation_type_id: ID_OPERACION_ND_FEV,
            type_document_id: ID_TIPO_DOCUMENTO_ND,
            error_referencia: "referencia de factura inválida para nota débito",
            error_borrador: "borrador de nota débito inválido",
        },
        currency_id,
        identity_document_id,
    )
}

fn construir_cuerpo_emision_nota(
    entrada: &EntradaCuerpoNota<'_>,
    currency_id: &str,
    identity_document_id: &str,
) -> Result<Vec<u8>, ErrorProveedor> {
    validar_referencia_factura(entrada.referencia_factura)
        .map_err(|_| ErrorProveedor::ConfiguracionIncompleta(entrada.error_referencia))?;
    let motivo_limpio = validar_motivo_correccion(entrada.motivo_correccion_id)
        .map_err(|_| ErrorProveedor::ConfiguracionIncompleta("motivo de corrección inválido"))?;
    let validado = validar_borrador(entrada.borrador)
        .map_err(|_| ErrorProveedor::ConfiguracionIncompleta(entrada.error_borrador))?;
    let lineas = lineas_desde_borrador(&validado)?;
    let tax_totals = agrupar_impuestos(&lineas)?;
    let monetary = totales_monetarios(&lineas, &tax_totals, entrada.totales)?;
    let pagos = pagos_desde(entrada.borrador, entrada.totales)?;
    let cliente = cliente_desde(entrada.borrador, identity_document_id)?;
    let prefijo = entrada.resolucion.prefijo.trim();
    let prefix = if prefijo.is_empty() {
        None
    } else {
        Some(prefijo.to_owned())
    };
    let numero_ref = entrada.referencia_factura.numero.trim().to_owned();
    let tax_totals_opcional = if tax_totals.is_empty() {
        None
    } else {
        Some(tax_totals)
    };
    let notes = entrada
        .observaciones
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| entrada.borrador.notes.trim())
        .to_owned();
    let cuerpo = CuerpoEmisionNotaCredito {
        uuid: entrada.nota_id.to_string(),
        resolution_number: entrada.resolucion.numero.clone(),
        prefix,
        operation_type_id: entrada.operation_type_id,
        type_document_id: entrada.type_document_id,
        graphic_representation: 0,
        send_email: 0,
        date: entrada.borrador.issue_date.clone(),
        currency_id: currency_id.to_owned(),
        discrepancy_response: DiscrepanciaNotaCredito {
            reference_id: numero_ref.clone(),
            response_id: motivo_limpio,
        },
        billing_reference: ReferenciaFacturaNotaCredito {
            number: numero_ref,
            date: entrada.referencia_factura.fecha.clone(),
            uuid: entrada.referencia_factura.cufe.trim().to_owned(),
        },
        payments: pagos,
        customer: cliente,
        lines: lineas_emision_json(&lineas),
        tax_totals: tax_totals_opcional,
        legal_monetary_totals: monetary,
        notes,
    };
    serde_json::to_vec(&cuerpo).map_err(|_| ErrorProveedor::RespuestaInvalida)
}

fn armar_cuerpo_emision(
    solicitud: &SolicitudEmision,
    currency_id: &str,
    identity_document_id: &str,
    lineas: &[LineaConstruida],
    tax_totals: Vec<ImpuestoCabecera>,
    monetary: TotalesMonetarios,
) -> Result<CuerpoEmision, ErrorProveedor> {
    let pagos = pagos_desde(&solicitud.borrador, &solicitud.totales)?;
    let cliente = cliente_desde(&solicitud.borrador, identity_document_id)?;
    Ok(ensamblar_cuerpo_emision(
        solicitud,
        currency_id,
        lineas,
        tax_totals,
        monetary,
        pagos,
        cliente,
    ))
}

fn ensamblar_cuerpo_emision(
    solicitud: &SolicitudEmision,
    currency_id: &str,
    lineas: &[LineaConstruida],
    tax_totals: Vec<ImpuestoCabecera>,
    monetary: TotalesMonetarios,
    payments: Vec<PagoEmision>,
    customer: ClienteEmision,
) -> CuerpoEmision {
    let mut base = plantilla_cuerpo_emision(solicitud, currency_id);
    base.payments = payments;
    base.customer = customer;
    base.lines = lineas_emision_json(lineas);
    base.tax_totals = tax_totals;
    base.legal_monetary_totals = monetary;
    base
}

fn plantilla_cuerpo_emision(solicitud: &SolicitudEmision, currency_id: &str) -> CuerpoEmision {
    let (uuid, resolution_number, prefix) = identificadores_cuerpo(solicitud);
    CuerpoEmision {
        uuid,
        resolution_number,
        prefix,
        operation_type_id: ID_OPERACION_ESTANDAR,
        type_document_id: ID_TIPO_DOCUMENTO_FEV,
        graphic_representation: 0,
        send_email: 0,
        date: solicitud.borrador.issue_date.clone(),
        currency_id: currency_id.to_owned(),
        payments: Vec::new(),
        customer: cliente_plantilla(),
        lines: Vec::new(),
        tax_totals: Vec::new(),
        legal_monetary_totals: totales_monetarios_plantilla(),
        notes: solicitud.borrador.notes.clone(),
    }
}

fn cliente_plantilla() -> ClienteEmision {
    ClienteEmision {
        company_name: String::new(),
        dni: String::new(),
        email: String::new(),
        identity_document_id: String::new(),
        type_organization_id: 0,
        tax_regime_id: 0,
        tax_level_id: 0,
        country_id: String::new(),
        address: String::new(),
        mobile: String::new(),
        city_id: None,
        city_name: None,
    }
}

fn totales_monetarios_plantilla() -> TotalesMonetarios {
    TotalesMonetarios {
        line_extension_amount: String::new(),
        tax_exclusive_amount: String::new(),
        tax_inclusive_amount: String::new(),
        payable_amount: String::new(),
    }
}

fn identificadores_cuerpo(solicitud: &SolicitudEmision) -> (String, String, String) {
    (
        solicitud.factura_id.to_string(),
        solicitud.resolucion.numero.clone(),
        solicitud.resolucion.prefijo.clone(),
    )
}

fn lineas_emision_json(lineas: &[LineaConstruida]) -> Vec<LineaEmision> {
    lineas.iter().map(|l| l.linea.clone()).collect()
}

fn lineas_desde_borrador(
    validado: &coral_domain::facturas::BorradorValidado,
) -> Result<Vec<LineaConstruida>, ErrorProveedor> {
    let mut salida = Vec::with_capacity(validado.items.len());
    for (idx, item) in validado.items.iter().enumerate() {
        salida.push(linea_individual(item, idx)?);
    }
    Ok(salida)
}

fn linea_individual(
    item: &coral_domain::facturas::ItemValidado,
    idx: usize,
) -> Result<LineaConstruida, ErrorProveedor> {
    let montos = montos_linea(item);
    let tax_totals = impuesto_linea(item, &montos)?;
    let linea = emision_linea(
        item,
        idx,
        &montos,
        descuento_linea(montos.base, montos.descuento),
        tax_totals,
    );
    Ok(linea_construida(
        linea,
        &montos,
        item.tax_percent.porcentaje(),
    ))
}

fn emision_linea(
    item: &coral_domain::facturas::ItemValidado,
    idx: usize,
    montos: &MontosLinea,
    allowance: Option<Vec<DescuentoLinea>>,
    tax_totals: Option<Vec<ImpuestoLinea>>,
) -> LineaEmision {
    LineaEmision {
        invoiced_quantity: decimal_a_texto(item.quantity),
        quantity_units_id: ID_UNIDAD_MEDIDA.to_owned(),
        line_extension_amount: decimal_a_dos(montos.gravable),
        free_of_charge_indicator: false,
        description: item.description.clone(),
        code: formato_codigo_linea(idx),
        type_item_identifications_id: ID_IDENTIFICACION_ITEM.to_owned(),
        reference_price_id: ID_PRECIO_REFERENCIA.to_owned(),
        price_amount: decimal_a_dos(item.unit_price),
        base_quantity: decimal_a_texto(item.quantity),
        allowance_charges: allowance,
        tax_totals,
    }
}

fn linea_construida(
    linea: LineaEmision,
    montos: &MontosLinea,
    percent: Decimal,
) -> LineaConstruida {
    LineaConstruida {
        linea,
        extension: montos.gravable,
        impuesto: LineaImpuesto {
            gravable: montos.gravable,
            impuesto: montos.impuesto_monto,
            percent,
        },
    }
}

struct MontosLinea {
    base: Decimal,
    descuento: Decimal,
    gravable: Decimal,
    impuesto_monto: Decimal,
}

fn montos_linea(item: &coral_domain::facturas::ItemValidado) -> MontosLinea {
    let base = redondear_a_centavos(item.quantity * item.unit_price);
    let descuento = redondear_a_centavos(base * item.discount_percent / Decimal::ONE_HUNDRED);
    let gravable = base - descuento;
    let impuesto_monto =
        redondear_a_centavos(gravable * item.tax_percent.porcentaje() / Decimal::ONE_HUNDRED);
    MontosLinea {
        base,
        descuento,
        gravable,
        impuesto_monto,
    }
}

fn descuento_linea(base: Decimal, descuento: Decimal) -> Option<Vec<DescuentoLinea>> {
    if descuento > Decimal::ZERO {
        Some(vec![DescuentoLinea {
            amount: decimal_a_dos(descuento),
            base_amount: decimal_a_dos(base),
            charge_indicator: false,
            discount_id: 1,
            allowance_charge_reason: "Descuento línea",
        }])
    } else {
        None
    }
}

fn impuesto_linea(
    item: &coral_domain::facturas::ItemValidado,
    montos: &MontosLinea,
) -> Result<Option<Vec<ImpuestoLinea>>, ErrorProveedor> {
    if item.tax_percent.porcentaje() <= Decimal::ZERO {
        return Ok(None);
    }
    Ok(Some(vec![ImpuestoLinea {
        tax_id: ID_IMPUESTO_IVA.to_owned(),
        tax_amount: JsonNumero::dos(montos.impuesto_monto)?,
        taxable_amount: JsonNumero::dos(montos.gravable)?,
        percent: JsonNumero::dos(item.tax_percent.porcentaje())?,
    }]))
}

fn agrupar_impuestos(lineas: &[LineaConstruida]) -> Result<Vec<ImpuestoCabecera>, ErrorProveedor> {
    let mut mapa: BTreeMap<String, (Decimal, Decimal, Decimal)> = BTreeMap::new();
    for linea in lineas {
        if linea.impuesto.percent <= Decimal::ZERO {
            continue;
        }
        let clave = linea.impuesto.percent.normalize().to_string();
        let entry =
            mapa.entry(clave)
                .or_insert((Decimal::ZERO, Decimal::ZERO, linea.impuesto.percent));
        entry.0 += linea.impuesto.gravable;
        entry.1 += linea.impuesto.impuesto;
    }
    mapa.into_values()
        .map(|(gravable, impuesto, percent)| {
            Ok(ImpuestoCabecera {
                tax_id: ID_IMPUESTO_IVA.to_owned(),
                tax_amount: JsonNumero::dos(impuesto)?,
                taxable_amount: JsonNumero::dos(gravable)?,
                percent: JsonNumero::dos(percent)?,
            })
        })
        .collect()
}

fn totales_monetarios(
    lineas: &[LineaConstruida],
    tax_totals: &[ImpuestoCabecera],
    totales: &Totales,
) -> Result<TotalesMonetarios, ErrorProveedor> {
    let line_extension: Decimal = lineas.iter().map(|l| l.extension).sum();
    let line_extension = redondear_a_centavos(line_extension);
    let suma_impuestos: Decimal = tax_totals.iter().map(|t| t.tax_amount.valor()).sum();
    let payable = redondear_a_centavos(line_extension + suma_impuestos);
    validar_payable(payable, totales.total)?;
    Ok(textos_totales_monetarios(
        line_extension,
        tax_totals,
        payable,
    ))
}

fn validar_payable(payable: Decimal, total_esperado: Decimal) -> Result<(), ErrorProveedor> {
    if payable == total_esperado {
        return Ok(());
    }
    tracing::warn!(
        operacion = "construir_cuerpo_emision",
        payable = %payable,
        total_esperado = %total_esperado,
        "totales monetarios inconsistentes con el documento"
    );
    Err(ErrorProveedor::RespuestaInvalida)
}

fn textos_totales_monetarios(
    line_extension: Decimal,
    tax_totals: &[ImpuestoCabecera],
    payable: Decimal,
) -> TotalesMonetarios {
    let tax_exclusive_texto = if tax_totals.is_empty() {
        "0.00".to_owned()
    } else {
        decimal_a_dos(line_extension)
    };
    TotalesMonetarios {
        line_extension_amount: decimal_a_dos(line_extension),
        tax_exclusive_amount: tax_exclusive_texto,
        tax_inclusive_amount: decimal_a_dos(payable),
        payable_amount: decimal_a_dos(payable),
    }
}

fn pagos_desde(borrador: &Borrador, totales: &Totales) -> Result<Vec<PagoEmision>, ErrorProveedor> {
    let payment_due_date = if borrador.payment_form == FormaPago::Credit {
        let fecha = borrador
            .due_date
            .as_deref()
            .ok_or(ErrorProveedor::ConfiguracionIncompleta(
                "fecha de vencimiento requerida para crédito",
            ))?;
        Some(fecha.to_owned())
    } else {
        None
    };
    Ok(vec![PagoEmision {
        payment_method_id: id_forma_pago(&borrador.payment_form),
        means_payment_id: id_medio_pago(&borrador.payment_method),
        value_paid: decimal_a_dos(totales.total),
        payment_due_date,
    }])
}

fn cliente_desde(
    borrador: &Borrador,
    identity_document_id: &str,
) -> Result<ClienteEmision, ErrorProveedor> {
    let c = &borrador.customer;
    let (city_id, city_name) = ciudad_matias(&c.city);
    Ok(ClienteEmision {
        company_name: c.name.clone(),
        dni: c.document_number.clone(),
        email: c.email.clone(),
        identity_document_id: identity_document_id.to_owned(),
        type_organization_id: id_tipo_organizacion(&c.type_organization),
        tax_regime_id: ID_REGIMEN_CONTABLE,
        tax_level_id: ID_NIVEL_FISCAL,
        country_id: ID_PAIS_COLOMBIA.to_owned(),
        address: c.address.clone(),
        mobile: c.phone.clone(),
        city_id,
        city_name,
    })
}

fn ciudad_matias(ciudad: &str) -> (Option<String>, Option<String>) {
    let ciudad = ciudad.trim();
    if ciudad.is_empty() {
        return (None, None);
    }
    if ciudad.chars().all(|c| c.is_ascii_digit()) {
        (Some(ciudad.to_owned()), None)
    } else {
        (None, Some(ciudad.to_owned()))
    }
}

fn decimal_a_dos(valor: Decimal) -> String {
    format!("{:.2}", redondear_a_centavos(valor))
}

fn decimal_a_texto(valor: Decimal) -> String {
    valor.normalize().to_string()
}

fn formato_codigo_linea(idx: usize) -> String {
    format!("LINE-{}", idx + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::configuracion_emision::ResolucionEmpresa;
    use coral_domain::facturas::{
        calcular_totales_documento, ClienteBorrador, FormaPago, ItemBorrador, MetodoPago,
        TipoOrganizacion,
    };
    use uuid::Uuid;

    fn solicitud_ejemplo(factura_id: Uuid) -> SolicitudEmision {
        let borrador = Borrador {
            issue_date: "2026-01-15".to_owned(),
            due_date: None,
            currency: "COP".to_owned(),
            payment_form: FormaPago::Cash,
            payment_method: MetodoPago::Cash,
            customer: ClienteBorrador {
                document_type: "CC".to_owned(),
                document_number: "123456".to_owned(),
                name: "Cliente Prueba".to_owned(),
                email: "a@example.com".to_owned(),
                address: "Calle 1".to_owned(),
                city: "Bogotá".to_owned(),
                phone: "300".to_owned(),
                dv: String::new(),
                type_organization: TipoOrganizacion::Person,
            },
            items: vec![
                ItemBorrador {
                    description: "A".to_owned(),
                    quantity: "2".to_owned(),
                    unit_price: "100.00".to_owned(),
                    discount_percent: "10".to_owned(),
                    tax_percent: "19".into(),
                },
                ItemBorrador {
                    description: "B".to_owned(),
                    quantity: "1".to_owned(),
                    unit_price: "80.00".to_owned(),
                    discount_percent: "0".to_owned(),
                    tax_percent: "5".into(),
                },
            ],
            notes: String::new(),
        };
        let validado = validar_borrador(&borrador).unwrap();
        let totales = calcular_totales_documento(&validado);
        SolicitudEmision {
            factura_id,
            empresa_id: Uuid::new_v4(),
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

    #[test]
    fn cuerpo_sin_document_number_ni_client_uuid() {
        let id = Uuid::new_v4();
        let bytes = construir_cuerpo_emision(&solicitud_ejemplo(id), "272", "1").unwrap();
        let texto = String::from_utf8(bytes).unwrap();
        assert!(texto.contains("\"type_document_id\":7"));
        assert!(texto.contains(&format!("\"uuid\":\"{id}\"")));
        assert!(!texto.contains("document_number"));
        assert!(!texto.contains("client_uuid"));
        assert!(texto.contains("\"type_item_identifications_id\":\"4\""));
    }

    #[test]
    fn tax_totals_agrupados_por_tasa() {
        let bytes =
            construir_cuerpo_emision(&solicitud_ejemplo(Uuid::new_v4()), "272", "1").unwrap();
        let texto = String::from_utf8(bytes).unwrap();
        assert!(texto.contains("\"tax_amount\":"));
        assert!(!texto.contains("\"tax_amount\":\"32"));
    }

    #[test]
    fn impuestos_serializados_como_numero_json_sin_comillas() {
        let sol = solicitud_ejemplo(Uuid::new_v4());
        let bytes = construir_cuerpo_emision(&sol, "272", "1").unwrap();
        let texto = String::from_utf8(bytes).unwrap();
        assert!(
            texto.contains("\"tax_amount\":34.20") && texto.contains("\"tax_amount\":4.00"),
            "debe existir tax_amount numérico en bytes: {texto}"
        );
        assert!(!texto.contains("tax_amount\":\""));
    }

    #[test]
    fn tax_exclusive_iguala_line_extension_con_lineas_sin_iva() {
        let borrador = Borrador {
            issue_date: "2026-01-15".to_owned(),
            due_date: None,
            currency: "COP".to_owned(),
            payment_form: FormaPago::Cash,
            payment_method: MetodoPago::Cash,
            customer: ClienteBorrador {
                document_type: "CC".to_owned(),
                document_number: "1".to_owned(),
                name: "X".to_owned(),
                email: "a@b.co".to_owned(),
                address: "c".to_owned(),
                city: "149".to_owned(),
                phone: "1".to_owned(),
                dv: String::new(),
                type_organization: TipoOrganizacion::Person,
            },
            items: vec![
                ItemBorrador {
                    description: "gravado".to_owned(),
                    quantity: "1".to_owned(),
                    unit_price: "100.00".to_owned(),
                    discount_percent: "0".to_owned(),
                    tax_percent: "19".into(),
                },
                ItemBorrador {
                    description: "exento".to_owned(),
                    quantity: "1".to_owned(),
                    unit_price: "80.00".to_owned(),
                    discount_percent: "0".to_owned(),
                    tax_percent: "0".into(),
                },
            ],
            notes: String::new(),
        };
        let id = Uuid::new_v4();
        let validado = validar_borrador(&borrador).unwrap();
        let totales = calcular_totales_documento(&validado);
        let solicitud = SolicitudEmision {
            factura_id: id,
            empresa_id: Uuid::new_v4(),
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
        };
        let bytes = construir_cuerpo_emision(&solicitud, "272", "1").unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let lm = &v["legal_monetary_totals"];
        assert_eq!(lm["line_extension_amount"], lm["tax_exclusive_amount"]);
        assert_eq!(lm["tax_inclusive_amount"].as_str().unwrap(), "199.00");
    }

    #[test]
    fn city_id_numerico_y_sin_dv() {
        let mut sol = solicitud_ejemplo(Uuid::new_v4());
        sol.borrador.customer.city = "149".to_owned();
        sol.borrador.customer.document_type = "NIT".to_owned();
        sol.borrador.customer.dv = "9".to_owned();
        let bytes = construir_cuerpo_emision(&sol, "272", "31").unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["customer"]["city_id"], "149");
        assert!(v["customer"].get("city_name").is_none());
        assert!(v["customer"].get("dv").is_none());
    }

    #[test]
    fn ciudad_vacia_no_se_envia() {
        let mut sol = solicitud_ejemplo(Uuid::new_v4());
        sol.borrador.customer.city = "  ".to_owned();
        let bytes = construir_cuerpo_emision(&sol, "272", "1").unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert!(v["customer"].get("city_id").is_none());
        assert!(v["customer"].get("city_name").is_none());
    }

    #[test]
    fn totales_monetarios_consistentes() {
        let sol = solicitud_ejemplo(Uuid::new_v4());
        let bytes = construir_cuerpo_emision(&sol, "272", "1").unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let lm = &v["legal_monetary_totals"];
        assert_eq!(lm["payable_amount"], decimal_a_dos(sol.totales.total));
        assert_eq!(lm["tax_inclusive_amount"], lm["payable_amount"]);
        let suma_lineas: Decimal = v["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| Decimal::from_str_exact(l["line_extension_amount"].as_str().unwrap()).unwrap())
            .sum();
        assert_eq!(
            lm["line_extension_amount"].as_str().unwrap(),
            decimal_a_dos(suma_lineas)
        );
    }

    #[test]
    fn ct15_tipos_enteros_y_strings() {
        let bytes =
            construir_cuerpo_emision(&solicitud_ejemplo(Uuid::new_v4()), "272", "13").unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert!(v["operation_type_id"].is_i64());
        assert!(v["type_document_id"].is_i64());
        assert!(v["payments"][0]["payment_method_id"].is_i64());
        assert!(v["payments"][0]["means_payment_id"].is_i64());
        assert!(v["customer"]["type_organization_id"].is_i64());
        assert!(v["customer"]["identity_document_id"].is_string());
        assert!(v["customer"]["country_id"].is_string());
        assert!(v["lines"][0]["quantity_units_id"].is_string());
    }

    #[test]
    fn codigo_dian_cc() {
        use super::super::catalogos::codigo_dian_documento_ui;
        assert_eq!(codigo_dian_documento_ui("CC").unwrap(), "13");
        assert_eq!(codigo_dian_documento_ui("NIT").unwrap(), "31");
        assert!(codigo_dian_documento_ui("RUT").is_err());
    }
}
