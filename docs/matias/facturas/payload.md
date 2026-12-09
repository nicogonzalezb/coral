# Payload `POST /invoice` — factura de venta (`type_document_id: 7`)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver C9) · Tags y siglas: README.md

Schema OA: `InvoiceRequest` (+ `attachments` opcional en `/invoice`). Muchos campos de emisión solo están en **BF**; confirmar en sandbox.

## Obligatoriedad consolidada

| Ámbito | Campos obligatorios FEV | Tag | Fuente |
|--------|-------------------------|-----|--------|
| OA `InvoiceRequest.required` | `resolution_number`, `type_document_id`, `payments`, `customer`, `lines`, `legal_monetary_totals` | O | OA |
| BF | Además: `document_number`, `operation_type_id`, `prefix` si la resolución tiene prefijo | O | BF |
| Práctica coral | OA ∪ BF + `uuid` UUID v4 (idempotencia) | O | AG, SK |

En `POST /auto-increment/invoices`: **no** enviar `document_number` (**O** AI).

No enviar `send_to_queue`: con `1` responde **400** y no consume consecutivo; emisión asíncrona → `POST /bulk/documents` (otra área) (**O** BF, RJ).

---

## Cabecera y numeración

| Campo | Tipo | Oblig. | Catálogo / enum | Tag | Fuente |
|-------|------|--------|-----------------|-----|--------|
| `resolution_number` | string | Sí | `GET /resolutions` | O | OA, BF |
| `prefix` | string | Condicional | Resolución activa | O | BF |
| `document_number` | int/string | Sí manual | Sin prefijo, en rango; no está en schema **OA** `InvoiceRequest` | O | BF, PM |
| `uuid` | string (UUID) | Recomendado | Anti-duplicados | O | BF (no en OA schema) |
| `type_document_id` | int | Sí | **7** FEV (**C1**) | C | BF, S1 |
| `operation_type_id` | int | Sí | **1** estándar; no **3** (**C7**) | O | BF (no en OA required) |
| `date` | string | No | `YYYY-MM-DD`; default hoy | O | BF (no OA) |
| `time` | string | No | `HH:mm:ss`; default hora servidor | O | BF (no OA) |
| `notes` | string | No | XML/PDF | O | OA |
| `currency_id` | int | No | Resolver con `GET /currencies` (**C12**) | C | BF, OA |
| `payment_exchange_rate` | object | Condicional | Moneda ≠ COP / exportación | O | BF (no OA) |
| `graphic_representation` | int 0\|1 | No | PDF en respuesta (**C5**) | O | BF (no OA) |
| `send_email` | int 0\|1 | No | Email automático (**C5**) | C | BF, OA |
| `rounding` | number | No | Alias `payable_rounding_amount` | O | BF |
| `companyId` | uuid | No | Multi-cliente | O | OA |
| `order_reference` | object | No | | O | OA |
| `document_signature` | object | No | PDF | O | OA |
| `report_header` | object | No | Plantilla PDF | O | OA |
| `allowance_charges` | array | No | Descuentos/cargos globales | O | BF (no OA) |
| `deliveries`, `delivery_terms` | — | No | Logística | O | BF |
| `shareholders` | array | No | Consorcio UT | O | OA |
| `health`, `prepaid_payments` | — | No | Sector salud | — | Fuera alcance |
| `point_of_sale`, `software_manufacturer` | — | Cond. | Solo tipo 20 | — | Fuera alcance |
| `additional_document_reference` | array | Cond. | Obligatorio tipo **9** (03); opcional tipo **10** (04) | O | BF |

---

## `customer`

| Campo | Tipo | Oblig. | Catálogo | Tag | Fuente |
|-------|------|--------|----------|-----|--------|
| `company_name` | string | Sí | — | O | BF, OA |
| `dni` | string | Sí | Solo dígitos, sin DV | O | BF, AG |
| `email` | string | Sí | Oblig. **BF**; opcional en **CE** | O | BF, OA |
| `identity_document_id` | int/string | No (3) | `GET /identity-documents` (**C13**) | C | BF, OA |
| `type_organization_id` | int | No (2) | `GET /organization-type` | O | BF (no OA Customer) |
| `tax_regime_id` | int | No (2) | `GET /accounting-regime` | O | BF (no OA Customer) |
| `tax_level_id` | int | No (5) | `GET /fiscal-regime` | O | BF (no OA Customer) |
| `country_id` | int/string | No (45) | `GET /countries` | O | BF |
| `city_id` | int/string | No* | `GET /cities` | O | BF |
| `address` | string | No | Exportación / no residente | O | BF |
| `postal_code` | string | No | | O | BF |
| `mobile` | string | No | | O | BF (no OA Customer) |
| `city_name` | string | No | Extranjeros | O | BF |
| `extra_data` | array | No | Solo PDF | O | BF (no OA) |

\*Consumidor final: omitir `customer` (**pack**), `customer` required en **OA**, o datos mínimos con nombre genérico — **C14**; validar en sandbox.

**DV:** `customer.dv` no está en OA `Customer`; consorcio sí. Módulo 11 en **AG**.

---

## `payments[]`

| Campo | Tipo | Oblig. | Catálogo | Tag | Fuente |
|-------|------|--------|----------|-----|--------|
| `payment_method_id` | int | Sí | 1 contado, 2 crédito | O | BF |
| `means_payment_id` | int | Sí | ej. 10 efectivo | O | BF |
| `value_paid` | string/number | Sí | Suma de pagos = `payable_amount` | O | BF |
| `payment_due_date` | string | Cond. | Si crédito; `YYYY-MM-DD` | O | BF |
| `duration_measure` | string | No | Días crédito | O | BF |

---

## `lines[]` (mínimo 1)

| Campo | Tipo | Oblig. | Catálogo | Tag | Fuente |
|-------|------|--------|----------|-----|--------|
| `invoiced_quantity` | string/number | Sí | **BF** string; **OA** number (**C5**) | C | BF, OA |
| `line_extension_amount` | string | Sí | Tras descuentos línea | O | BF, AG |
| `description` | string | Sí | | O | BF, OA |
| `code` | string | Sí | Código ítem integrador | O | BF |
| `price_amount` | string/number | Sí | Unitario (**C5**) | C | BF, OA |
| `base_quantity` | string/number | Sí | Típico = cantidad (**C5**) | C | BF, OA |
| `quantity_units_id` | string | No (1093) | `GET /quantity-units` | O | BF |
| `type_item_identifications_id` | string | No (4) | `GET /type-item-identifications` | O | BF |
| `reference_price_id` | string | No (1) | `GET /reference-price` | O | BF (no OA) |
| `free_of_charge_indicator` | bool | No | | O | OA |
| `tax_totals[]` | array | Si hay impuesto | | O | OA |
| `tax_retentions[]` | array | No | Informativas | O | BF |
| `allowance_charges[]` | array | No | Descuento/cargo línea | O | BF |
| `notes` | string | Cond. | AIU tipo 2 | O | BF |

---

## `tax_totals[]` (cabecera y línea)

| Campo | Tipo | Oblig. | Notas | Tag | Fuente |
|-------|------|--------|-------|-----|--------|
| `tax_id` | string/int | Sí | ej. `"1"` IVA (**C5**) | C | BF, OA |
| `tax_amount` | number | Sí | Cabecera: una entrada por par `(tax_id, percent)`; **BF** agrupa por mismo `tax_id` en texto | O | BF, PM |
| `taxable_amount` | number | Sí | Base; 0 nominal | O | BF |
| `percent` | number | Sí | ej. 19 | O | BF |
| `per_unit_amount`, … | — | Nominal | Impuestos por unidad | O | BF |

`tax_retentions` 5/6/7: no reducen `payable_amount` (**O** OA, BF).

---

## `legal_monetary_totals`

| Campo | Tipo | Oblig. | Tag | Fuente |
|-------|------|--------|-----|--------|
| `line_extension_amount` | string | Sí | O | AG, BF |
| `tax_exclusive_amount` | string | Sí | `"0"` si no hay impuestos | O | AG, BF |
| `tax_inclusive_amount` | string | Sí | **C6** | AG, BF |
| `payable_amount` | string/number | Sí | O | AG, BF |
| `total_allowance`, `total_charges` | string | No | O | BF (no OA) |
| `pre_paid_amount` | string | No | O | BF (no OA) |
| `payable_rounding_amount` / `rounding` | number | No | O | BF |

### Reglas de cálculo

| Regla | Fórmula | Tag | Fuente |
|-------|---------|-----|--------|
| Línea | `(invoiced_quantity × price_amount) − descuentos_línea + cargos_línea` → `line_extension_amount` | O | AG |
| Cabecera bruto | Σ `line_extension_amount` | O | AG |
| Base | `tax_exclusive_amount` según bases / descuentos globales | O | AG |
| Con impuestos | **AG:** `tax_exclusive_amount` + Σ `tax_amount`; **BF:** bruto líneas + tributos (**C6**) | C | AG, BF |
| Pagar | `tax_inclusive_amount` − allowances + charges ± redondeo (− `pre_paid_amount`) | O | AG |
| IVA línea | `tax_amount` = `taxable_amount × percent / 100` | O | BF |
| FAS01A | Error en cálculo de impuestos / base imponible IVA (**MV**, **RJ**); no afirmar solo «redondeo» | O | MV, RJ |
| Exportación | Tipo 8: sin IVA, moneda ≠ COP | O | AG |

---

## Ejemplo mínimo (IVA 19 %, placeholders)

`resolution_number` y `prefix` son **placeholders**; el JSON no es ejecutable tal cual. En **PM** §3.1 hay resolución de pruebas del sandbox.

Una línea, contado: 100 + 19 = 119.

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

---

## Ejemplo dos líneas, descuento línea, IVA 19 % y 5 %

Misma advertencia de placeholders. Dos tasas de IVA (`tax_id` `"1"`) como en **PM** §3.1.

| Concepto | Cálculo | Importe |
|----------|---------|---------|
| Línea A bruta | 2 × 55,00 | 110,00 |
| Descuento línea A | cargo `charge_indicator: false` | −10,00 |
| `line_extension_amount` línea A | 110 − 10 | **100,00** |
| IVA 19 % línea A | 100 × 0,19 | **19,00** |
| Línea B | 1 × 80,00 | **80,00** |
| IVA 5 % línea B | 80 × 0,05 | **4,00** |
| Σ `line_extension_amount` | 100 + 80 | **180,00** |
| `tax_exclusive_amount` | | **180,00** |
| Σ impuestos | 19 + 4 | **23,00** |
| `tax_inclusive_amount` / `payable_amount` | 180 + 23 | **203,00** |

```json
{
  "uuid": "a1b2c3d4-e5f6-4789-a012-3456789abcde",
  "resolution_number": "RESOLUCION_SANDBOX",
  "prefix": "PREF",
  "document_number": "1002",
  "operation_type_id": 1,
  "type_document_id": 7,
  "graphic_representation": 0,
  "send_email": 0,
  "payments": [
    {
      "payment_method_id": 1,
      "means_payment_id": 10,
      "value_paid": "203.00"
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
    "address": "Calle 1 # 2-3"
  },
  "lines": [
    {
      "invoiced_quantity": "2",
      "quantity_units_id": "1093",
      "line_extension_amount": "100.00",
      "free_of_charge_indicator": false,
      "description": "PRODUCTO A",
      "code": "SKU-A",
      "type_item_identifications_id": "4",
      "reference_price_id": "1",
      "price_amount": "55.00",
      "base_quantity": "2",
      "allowance_charges": [
        {
          "amount": "10.00",
          "base_amount": "110.00",
          "charge_indicator": false,
          "discount_id": 1,
          "allowance_charge_reason": "Descuento linea"
        }
      ],
      "tax_totals": [
        {
          "tax_id": "1",
          "tax_amount": 19,
          "taxable_amount": 100,
          "percent": 19
        }
      ]
    },
    {
      "invoiced_quantity": "1",
      "quantity_units_id": "1093",
      "line_extension_amount": "80.00",
      "free_of_charge_indicator": false,
      "description": "PRODUCTO B",
      "code": "SKU-B",
      "type_item_identifications_id": "4",
      "reference_price_id": "1",
      "price_amount": "80.00",
      "base_quantity": "1",
      "tax_totals": [
        {
          "tax_id": "1",
          "tax_amount": 4,
          "taxable_amount": 80,
          "percent": 5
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
    },
    {
      "tax_id": "1",
      "tax_amount": 4,
      "taxable_amount": 80,
      "percent": 5
    }
  ],
  "legal_monetary_totals": {
    "line_extension_amount": "180.00",
    "tax_exclusive_amount": "180.00",
    "tax_inclusive_amount": "203.00",
    "payable_amount": "203.00"
  }
}
```

---

## Variantes útiles (referencia)

| Variante | Campos clave | Tag | Fuente |
|----------|--------------|-----|--------|
| Consumidor final | Omitir `customer`, o datos mínimos / `CONSUMIDOR FINAL` | C | **C14**, PM |
| Crédito | `payment_method_id` 2, `payment_due_date` | O | BF |
| Descuentos globales | `allowance_charges[]`, totales allowance | O | BF |
| Retenciones | `tax_id` 5/6/7; no bajan `payable_amount` | O | OA |
| Moneda extranjera / exportación | `currency_id`, tipo 8 | O | AG |
| Notas crédito/débito | `/notes/credit`, `/notes/debit` | O | IP |

Campos avanzados: **BF**, pack invoicing-pos-notes.