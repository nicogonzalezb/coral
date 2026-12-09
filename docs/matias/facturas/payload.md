# Payload `POST /invoice` — factura de venta (`type_document_id: 7`)

Schema OpenAPI: `InvoiceRequest` (+ `attachments` opcional en `/invoice`). [oficial] `openapi.json`

Leyenda: [oficial] | [inferido] | [verificado en sandbox] | [no documentado]

## Obligatoriedad consolidada

| Ámbito | Campos obligatorios FEV | Fuente |
|--------|-------------------------|--------|
| OpenAPI `InvoiceRequest.required` | `resolution_number`, `type_document_id`, `payments`, `customer`, `lines`, `legal_monetary_totals` | [oficial] |
| Guía de campos (`docs_billing-fields`) | Además: `document_number`, `operation_type_id`, `prefix` si la resolución tiene prefijo | [oficial] |
| Práctica recomendada coral | Tratar como obligatorios en manual: OpenAPI ∪ guía de campos + `uuid` v4 (idempotencia) | [inferido] de `ai/AGENTS.md` |

En `POST /auto-increment/invoices`: **no** enviar `document_number`. [oficial]

---

## Cabecera y numeración

| Campo | Tipo | Oblig. | Catálogo / enum | Etiqueta |
|-------|------|--------|-----------------|----------|
| `resolution_number` | string | Sí | Resolución DIAN en Matías (`GET /resolutions`) | [oficial] |
| `prefix` | string | Condicional | Debe coincidir con resolución activa | [oficial] |
| `document_number` | int/string | Sí en manual | Entero sin prefijo, dentro del rango | [oficial] |
| `uuid` | string (UUID) | Recomendado | Anti-duplicados; reintento seguro | [oficial] |
| `type_document_id` | int | Sí | **7** = FEV | [oficial]; no usar **1** de ejemplos viejos [verificado en sandbox] |
| `operation_type_id` | int | Sí | **1** estándar (`GET /operation-type`) | [oficial] campos; ausente en OpenAPI required [inferido] |
| `date` | string `YYYY-MM-DD` | No | Default: hoy servidor | [oficial] |
| `time` | string `HH:mm:ss` | No | Default: hora servidor | [oficial] |
| `notes` | string | No | Observación cabecera → XML/PDF | [oficial] |
| `currency_id` | int | No | Default COP **272**; extranjera: `GET /currencies` | [oficial] |
| `payment_exchange_rate` | object | Condicional | Moneda ≠ COP o exportación (`type_document_id` 8) | [oficial] |
| `graphic_representation` | int 0\|1 | No | PDF en respuesta | [oficial] |
| `send_email` | int 0\|1 | No | Email a `customer.email` | [oficial] |
| `rounding` | number | No | Alias de `legal_monetary_totals.payable_rounding_amount` | [oficial] |
| `companyId` | uuid | No | Multi-cliente (alternativa a `client_uuid` query) | [oficial] OpenAPI |
| `order_reference` | object | No | `reference_number`, `reference_date` | [oficial] OpenAPI |
| `document_signature` | object | No | `cashier`, `seller` (PDF) | [oficial] |
| `report_header` | object | No | Plantilla PDF | [oficial] |
| `allowance_charges` | array | No | Descuentos/cargos globales no base | [oficial] |
| `deliveries`, `delivery_terms` | — | No | Logística / exportación | [oficial] |
| `shareholders` | array | No | Consorcio UT | [oficial] |
| `health`, `prepaid_payments` | — | No | Sector salud | Fuera alcance FEV estándar |
| `point_of_sale`, `software_manufacturer` | — | Cond. | Solo `type_document_id` 20 | Fuera alcance |
| `additional_document_reference` | array | Cond. | Contingencia tipo 9 | Solo si `type_document_id` 9/10 |

---

## `customer`

| Campo | Tipo | Oblig. | Catálogo | Etiqueta |
|-------|------|--------|----------|----------|
| `company_name` | string | Sí | — | [oficial] |
| `dni` | string | Sí | Solo dígitos, **sin** DV | [oficial] |
| `email` | string | Sí | Placeholder: `correo@example.com` | [oficial] |
| `identity_document_id` | int/string | No (default 3 NIT) | `GET /identity-documents` | [oficial] |
| `type_organization_id` | int | No (default 2 natural) | `GET /organization-type` | [oficial] |
| `tax_regime_id` | int | No (default 2) | `GET /accounting-regime` | [oficial] |
| `tax_level_id` | int | No (default 5) | `GET /fiscal-regime` | [oficial] |
| `country_id` | int/string | No (45 CO) | `GET /countries` | [oficial] |
| `city_id` | int/string | No* | `GET /cities` | [oficial] |
| `address` | string | No | Requerida lógica export/no residente | [oficial] |
| `postal_code` | string | No | | [oficial] |
| `mobile` | string | No | | [oficial] |
| `city_name` | string | No | Extranjeros sin `city_id` | [oficial] |
| `extra_data` | array | No | Solo PDF, no DIAN | [oficial] |

\*Consumidor final en Colombia: sandbox Postman envía ciudad y datos completos; mínimos estrictos para persona natural [no documentado] en una sola tabla — validar 422 en integración.

**DV:** campo `customer.dv` no está en schema OpenAPI `Customer`; consorciados sí admiten `dv`. [oficial] OpenAPI. Cálculo NIT: módulo 11 en `ai/AGENTS.md`.

---

## `payments[]`

| Campo | Tipo | Oblig. | Catálogo | Etiqueta |
|-------|------|--------|----------|----------|
| `payment_method_id` | int | Sí | **1** contado, **2** crédito (`GET /payment-methods`) | [oficial] |
| `means_payment_id` | int | Sí | `GET /payment-means` (ej. **10** efectivo) | [oficial] |
| `value_paid` | string/number | Sí | Debe cuadrar con `payable_amount` | [oficial] |
| `payment_due_date` | string | Cond. | Obligatorio si crédito | [oficial] |
| `duration_measure` | string | No | Días crédito | [oficial] |

---

## `lines[]` (mínimo 1)

| Campo | Tipo | Oblig. | Catálogo | Etiqueta |
|-------|------|--------|----------|----------|
| `invoiced_quantity` | string/number | Sí | | [oficial] |
| `line_extension_amount` | string | Sí | Ver reglas cálculo | [oficial] |
| `description` | string | Sí | | [oficial] |
| `code` | string | Sí | Código ítem (integrador) | [oficial] |
| `price_amount` | string | Sí | Unitario | [oficial] |
| `base_quantity` | string | Sí | Típico = `invoiced_quantity` | [oficial] |
| `quantity_units_id` | string | No (default 1093) | `GET /quantity-units` | [oficial] |
| `type_item_identifications_id` | string | No (default 4) | `GET /type-item-identifications` | [oficial] |
| `reference_price_id` | string | No (default 1) | `GET /reference-price` | [oficial] |
| `free_of_charge_indicator` | bool | No | | [oficial] |
| `tax_totals[]` | array | Si hay impuesto | Misma forma que cabecera | [oficial] |
| `tax_retentions[]` | array | No | Retenciones informativas línea | [oficial] |
| `allowance_charges[]` | array | No | Descuento/cargo línea | [oficial] |
| `notes` | string | Cond. | AIU `operation_type_id` 2 | [oficial] |

---

## `tax_totals[]` (cabecera y línea)

Obligatorio cuando hay impuestos. [oficial]

| Campo | Tipo | Oblig. | Notas | Etiqueta |
|-------|------|--------|-------|----------|
| `tax_id` | string | Sí | ej. **"1"** IVA; `GET /taxes` | [oficial] |
| `tax_amount` | number | Sí | Suma por `tax_id` en cabecera | [oficial] |
| `taxable_amount` | number | Sí | Base; **0** en impuestos nominales | [oficial] |
| `percent` | number | Sí | ej. 19; **0** nominal | [oficial] |
| `per_unit_amount`, `base_unit_measure`, `quantity_units_id` | — | Nominal | `tax_amount = per_unit × base` exacto | [oficial] |

`tax_retentions[]` (cabecera o línea): `tax_id` 5 ReteIVA, 6 Retefuente, 7 ReteICA — **no** reducen `payable_amount`. [oficial]

---

## `legal_monetary_totals`

| Campo | Tipo | Oblig. | Etiqueta |
|-------|------|--------|----------|
| `line_extension_amount` | string | Sí | Suma líneas (bruto ítems) | [oficial] |
| `tax_exclusive_amount` | string | Sí | Base imponible total | [oficial] |
| `tax_inclusive_amount` | string | Sí | Bruto + tributos (sin retenciones) | [oficial] |
| `payable_amount` | string/number | Sí | Total a pagar | [oficial] |
| `total_allowance`, `total_charges` | string | No | Descuentos/cargos globales | [oficial] |
| `pre_paid_amount` | string | No | Anticipos (salud) | [oficial] |
| `payable_rounding_amount` / `rounding` | number | No | Ajuste VLR01; ± | [oficial] |

### Reglas de cálculo

| Regla | Fórmula | Etiqueta |
|-------|---------|----------|
| Línea | `line_extension_amount` = `(invoiced_quantity × price_amount) − descuentos_línea + cargos_línea` | [oficial] `ai/AGENTS.md` |
| Cabecera bruto | `legal_monetary_totals.line_extension_amount` = Σ líneas | [oficial] |
| Base | `tax_exclusive_amount` = Σ bases / líneas menos descuentos globales que afecten base | [oficial] `ai/AGENTS.md` |
| Con impuestos | `tax_inclusive_amount` = `tax_exclusive_amount` + Σ `tax_totals[].tax_amount` (excluye retenciones) | [oficial] |
| Pagar | `payable_amount` = `tax_inclusive_amount` − allowances + charges ± `payable_rounding_amount` (− `pre_paid_amount` si aplica) | [oficial] |
| IVA línea | `tax_amount` = `taxable_amount × percent / 100` (redondeo consistente con DIAN) | [inferido] de los ejemplos Postman; el error DIAN FAS01A (`ERROR_MATH_ROUNDING`) sanciona totales mal redondeados [oficial] |
| Exportación | `type_document_id` 8: sin IVA (`tax_totals: []`), moneda ≠ COP | [oficial] `ai/AGENTS.md` |

### NIT y dígito de verificación (módulo 11)

- `dni`: solo dígitos. [oficial]
- Pesos derecha→izquierda: `3,7,13,17,19,23,29,37,41,43,47,53,59,67,71`. [oficial]
- `r = suma % 11`; DV = `r` si `r∈{0,1}` else `11−r`. [oficial]
- API pública: `GET /digit-verification?Number=NIT_EMISOR`. [oficial]

---

## Ejemplo mínimo (IVA 19 %, placeholders, totales cuadrados)

Una línea, contado, FEV:

```json
{
  "uuid": "f47ac10b-58cc-4372-a567-0e02b2c3d479",
  "resolution_number": "RESOLUCION_SANDBOX",
  "prefix": "PREF",
  "document_number": "1001",
  "operation_type_id": 1,
  "type_document_id": 7,
  "graphic_representation": 0,
  "send_email": 0,
  "payments": [
    {
      "payment_method_id": 1,
      "means_payment_id": 10,
      "value_paid": "119.00"
    }
  ],
  "customer": {
    "company_name": "CLIENTE EJEMPLO SAS",
    "dni": "900000001",
    "email": "correo@example.com",
    "identity_document_id": "3",
    "type_organization_id": 1,
    "tax_regime_id": 2,
    "tax_level_id": 5,
    "country_id": "45",
    "city_id": "149",
    "address": "Calle 1 # 2-3",
    "postal_code": "110111"
  },
  "lines": [
    {
      "invoiced_quantity": "1",
      "quantity_units_id": "1093",
      "line_extension_amount": "100.00",
      "free_of_charge_indicator": false,
      "description": "SERVICIO EJEMPLO",
      "code": "SKU-001",
      "type_item_identifications_id": "4",
      "reference_price_id": "1",
      "price_amount": "100.00",
      "base_quantity": "1",
      "tax_totals": [
        {
          "tax_id": "1",
          "tax_amount": 19,
          "taxable_amount": 100,
          "percent": 19
        }
      ]
    }
  ],
  "tax_totals": [
    {
      "tax_id": "1",
      "tax_amount": 19,
      "taxable_amount": 100,
      "percent": 19
    }
  ],
  "legal_monetary_totals": {
    "line_extension_amount": "100.00",
    "tax_exclusive_amount": "100.00",
    "tax_inclusive_amount": "119.00",
    "payable_amount": "119.00"
  }
}
```

Comprobación: 100 + 19 = 119; `value_paid` = `payable_amount`. [inferido] aritmética del ejemplo.

Ejemplo multi-IVA (19 % + 5 %): ver estructura en `sandbox-quickstart.postman_collection.json` §3.1 (totales 200 + 24 = 224). [oficial] Postman; sustituir datos personales por placeholders en integración coral.

---

## Variantes útiles (referencia, no exhaustivo)

| Variante | Campos clave | Fuente |
|----------|--------------|--------|
| Consumidor final | `type_organization_id` 2, `identity_document_id` cédula, `dni` persona natural | [oficial] `docs_billing-fields.md` + Postman |
| Crédito | `payment_method_id` 2, `payment_due_date`, `value_paid` = total | [oficial] |
| Descuentos/cargos globales | `allowance_charges[]`, `total_allowance`/`total_charges` en totales | [oficial] |
| Descuento línea | `lines[].allowance_charges[]`, recalcular `line_extension_amount` | [oficial] |
| Retenciones | `tax_retentions` o `tax_id` 5/6/7 en `tax_totals`; no bajan `payable_amount` | [oficial] |
| Redondeo DIAN | `payable_rounding_amount` / `rounding` | [oficial] + ejemplo `invoice-with-rounding` en docs web |
| Moneda extranjera | `currency_id`, `payment_exchange_rate`, tasas en cuenta | [oficial] `currencies.md` |
| Exportación | `type_document_id` 8, `tax_totals: []`, moneda ≠ COP | [oficial] |
| Notas crédito/débito | Endpoints `POST /notes/credit`, `/notes/debit`; bloques `billing_reference`, `discrepancy_response` | Área aparte [oficial] |

---

## Conteo de campos documentados

- **Cabecera/numeración:** 22 filas en tabla (incl. condicionales).
- **`customer`:** 14.
- **`payments`:** 5.
- **`lines`:** 14.
- **`tax_totals` / retenciones:** 8 + reglas.
- **`legal_monetary_totals`:** 8.

Campos avanzados (mandato, AIU, múltiples impuestos nominales, contingencia): ver `docs_billing-fields.md` y pack `invoicing-pos-notes.md`. [oficial]

---

Fuentes: `openapi.json` (`InvoiceRequest`, `Customer`, `InvoiceLine`, `LegalMonetaryTotals`, `Payment`), `docs/docs_billing-fields.md`, `ai/AGENTS.md`, `ai/SKILL.md`, `sandbox-quickstart.postman_collection.json`.