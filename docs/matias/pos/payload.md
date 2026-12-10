# Payload — POS electrónico (`type_document_id: 20`)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Schema OA: `InvoiceRequest` (mismo núcleo que FEV en rutas compartidas). `point_of_sale`, `software_manufacturer` y `point_of_sale.sub_total` existen en **BF** pero no aparecen en propiedades **OA** `InvoiceRequest` (**O** OA:14966-15096). Obligatoriedad fina en **BF**; contrastar con **JN**/**PN**.

## Matriz BF (identificadores en encabezados)

La tabla **BF:59-77** usa identificadores mixtos/legados en columnas (ej. «Documento Soporte (7)», «POS (9)»), no `type_document_id` ni siempre el code DIAN (**C** **CP2**). La columna «POS (9)» corresponde al documento equivalente con **`type_document_id` 20**, code DIAN **20**. Leer 🔴/🟡/🟢 por esa columna. `prefix` aparece 🔴 en **BF:62** y 🟡 en **BF:97** (**C** con matriz).

| Campo | POS (col. BF) | Coral (`type_document_id` 20) | Tag | Fuente |
|-------|---------------|-------------------------------|-----|--------|
| `resolution_number`, `prefix`, `document_number` | 🔴 | Sí manual; sin `document_number` en autoincremento | O | BF:61-62, BF:64, AI |
| `operation_type_id` | 🔴 | Sí; **1** estándar en ejemplos | O | BF:146, JN |
| `type_document_id` | 🔴 | **20** | O | BF:225 |
| `payments`, `customer`, `lines`, `legal_monetary_totals` | 🔴 | Sí | O | BF:67-70, OA |
| `point_of_sale` | 🔴 en matriz | Obligatorio objeto completo | O | BF:72, BF:787 |
| `software_manufacturer` | 🟡 encabezado BF:790 (sin fila en matriz BF:59-77) | Obligatorio (tres subcampos) | O | BF:790-810 |
| `billing_reference` | 🟢 | Solo notas 94/93, no en POS venta | O | BF:73 |
| `document_signature` | — | Opcional (`cashier`, `seller`, títulos) | O | BF:714-735 |
| `notes`, `date`, `time`, `rounding`, `allowance_charges` | 🟢 | Opcional; descuentos en línea o global | O | BF |
| `tax_totals` (cabecera) | — | Obligatorio si hay impuestos en documento | O | BF:1465 |

En `POST /auto-increment/pos-documents`: **no** `document_number` (**O** AI).

## Cabecera y numeración

| Campo | Tipo | Oblig. | Notas | Tag | Fuente |
|-------|------|--------|-------|-----|--------|
| `resolution_number` | string | Sí | De `GET /resolutions` para tipo **20** | O | BF, OA |
| `prefix` | string | Cond. | Si la resolución tiene prefijo | O | BF:97 |
| `document_number` | int/string | Sí manual | Sin prefijo; **BF** entero; **JN**/**PN** string | O | BF:117-119, JN |
| `uuid` | UUID | Recomendado | Idempotencia | O | BF:127, AG |
| `type_document_id` | int | Sí | **20** | O | BF:225 |
| `operation_type_id` | int | Sí | **1** en JN/PN POS | O | BF:146 |
| `graphic_representation` | 0\|1 | No | PDF en respuesta | O | BF |
| `send_email` | 0\|1 | No | Si `1`, validar correo del cliente en sandbox; tipo bool/int: **facturas:C5** (**CP14**) | O | BF:284 |
| `expiration_date` | string | No | Principalmente documentos equivalentes | O | BF:107 |
| `send_to_queue` | — | No enviar | Con valor `1` → HTTP **400** | O | BF:331 |
| `currency_id`, `payment_exchange_rate` | — | Cond. | Moneda extranjera (misma regla FEV) | O | BF |

## `point_of_sale` (solo tipo 20)

| Campo | Tipo | Oblig. | Tag | Fuente |
|-------|------|--------|-----|--------|
| `cashier_name` | string | Sí | O | BF:780 |
| `terminal_number` | string | Sí | O | BF:781 |
| `cashier_type` | string | Sí | O | BF:782 |
| `sales_code` | string | Sí | O | BF:783 |
| `address` | string | Sí | O | BF:784 |
| `sub_total` | string | Sí | C | BF:785 (**CP7**) |

## `software_manufacturer` (solo tipo 20)

| Campo | Tipo | Oblig. | Tag | Fuente |
|-------|------|--------|-----|--------|
| `owner_name` | string | Sí | O | BF:805 |
| `company_name` | string | Sí | O | BF:807 |
| `software_name` | string | Sí | O | BF:809 |

## `customer` (POS)

| Campo | Tipo | Oblig. | Tag | Fuente |
|-------|------|--------|-----|--------|
| `company_name` | string | Sí | O | BF:1044 |
| `dni` | string | Sí; sin DV | O | BF:1045 |
| `email` | string | No | O | BF:1046 |
| `points` | int | No (default **0**) | O | BF:1047 |

Variante «consumidor final» sin objeto `customer`: **PN** pos-final-consumer (**C** **CP6** vs OA `customer` required y **BF**).

## `document_signature`, líneas, impuestos, pagos

- **`document_signature`**: opcional; nombres de cajero/vendedor para PDF (**O** BF:714).
- **`lines[]`**: mismas reglas de cálculo que FEV (`line_extension_amount`, `tax_totals`, `allowance_charges` en línea) — [facturas/payload.md](../facturas/payload.md). En sandbox, omitir `free_of_charge_indicator` o `type_item_identifications_id` produjo **422** (**S** **SP9**, OV **2026-09-17**). Impuestos nominales POS (bolsas, INC): reglas **DEAX07** (línea) y **DEAS07** (global), `percent: 0`, `taxable_amount: 0`, `tax_amount = per_unit_amount × base_unit_measure` (**O** BF:1474-1475).
- **`base_quantity` vs UBL**: **BF:1231** recomienda `base_quantity` igual a `invoiced_quantity`; la fórmula UBL `LineExtensionAmount = (PriceAmount / BaseQuantity) × InvoicedQuantity` puede contradecir `line_extension_amount` del ejemplo **PN** pos-final-consumer (**C** interna BF vs UBL). Verificar XML en sandbox/habilitación antes de producción.
- **`tax_totals` (raíz)**: el adaptador debe calcularlo y validarlo si hay IVA en líneas; omitirlo no siempre da **422** pero puede dejar impuestos vacíos en respuesta (**S** **SP5**, OV **2026-09-17** / **2026-09-29**).
- **`legal_monetary_totals`**: `line_extension_amount`, `tax_exclusive_amount`, `tax_inclusive_amount`, `payable_amount`; sin impuestos usar `tax_exclusive_amount: "0"` (**O** BF:1202); alias redondeo `payable_rounding_amount` / `rounding` (**O** BF).
- **`payments[]`**: uno o varios; `payment_due_date` obligatorio si `payment_method_id` es crédito (**2**) (**O** BF:644); suma `value_paid` = `payable_amount` (**I** BF:617-646).
- **Tolerancia sandbox (no regla normativa)**: tipos mixtos string/número y `cashier_type` sin tilde (**S** **SP10**, OV **2026-09-17**).

## Tipos 25 y 60

| `type_document_id` | Fuente | Campos documentados | Tag |
|--------------------|--------|---------------------|-----|
| **25** | IP:298-307 | Solo `POST /invoice` + `type_document_id: 25`; **PMv3** añade `software_manufacturer`, `showroomInformation` | C |
| **60** | IP:309-318 | Solo `POST /invoice` + `type_document_id: 60`; **PMv3** añade `software_manufacturer`, `reference_number_payment`, `mandate` | C |

**BF:250-262** los marca 🔜 inactivos (**C** **CP8**). **PMv3** incluye ejemplo erróneo `PATCH` autoincrement con `type_document_id: 7`. No emitir en coral hasta activación en `GET /document-type` (**S** **SP4**).

---

## Ejemplo 1 — POS simple (cliente, un pago, IVA 19 %)

```json
{
  "uuid": "a1b2c3d4-e5f6-4789-a012-3456789abcde",
  "resolution_number": "RESOLUCION_SANDBOX",
  "prefix": "PREF",
  "document_number": "1",
  "operation_type_id": 1,
  "type_document_id": 20,
  "graphic_representation": 0,
  "send_email": 0,
  "document_signature": {
    "cashier": "Cajero ejemplo",
    "seller": "Vendedor ejemplo"
  },
  "customer": {
    "company_name": "Cliente ejemplo",
    "dni": "900000001",
    "email": "correo@example.com",
    "points": 0
  },
  "point_of_sale": {
    "cashier_name": "Cajero ejemplo",
    "terminal_number": "TERM01",
    "cashier_type": "GENÉRICA",
    "sales_code": "V001",
    "address": "Dirección punto de venta",
    "sub_total": "100.00"
  },
  "software_manufacturer": {
    "owner_name": "Propietario software",
    "company_name": "Fabricante software",
    "software_name": "POS coral"
  },
  "lines": [
    {
      "invoiced_quantity": "1",
      "quantity_units_id": "1093",
      "line_extension_amount": "100.00",
      "free_of_charge_indicator": false,
      "description": "Producto ejemplo",
      "code": "SKU001",
      "type_item_identifications_id": "4",
      "reference_price_id": "1",
      "price_amount": "100",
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
  "legal_monetary_totals": {
    "line_extension_amount": "100.00",
    "tax_exclusive_amount": "100.00",
    "tax_inclusive_amount": "119.00",
    "payable_amount": "119.00"
  },
  "tax_totals": [
    {
      "tax_id": "1",
      "tax_amount": 19,
      "taxable_amount": 100,
      "percent": 19
    }
  ],
  "payments": [
    {
      "payment_method_id": 1,
      "means_payment_id": 10,
      "value_paid": "119.00"
    }
  ]
}
```

## Ejemplo 2 — POS con descuento en línea y dos pagos

```json
{
  "uuid": "b2c3d4e5-f6a7-4890-b123-456789abcdef",
  "resolution_number": "RESOLUCION_SANDBOX",
  "prefix": "PREF",
  "document_number": "2",
  "operation_type_id": 1,
  "type_document_id": 20,
  "customer": {
    "company_name": "Cliente ejemplo",
    "dni": "900000001"
  },
  "point_of_sale": {
    "cashier_name": "Cajero ejemplo",
    "terminal_number": "TERM01",
    "cashier_type": "Caja de apoyo",
    "sales_code": "V002",
    "address": "Dirección punto de venta",
    "sub_total": "50.00"
  },
  "software_manufacturer": {
    "owner_name": "Propietario software",
    "company_name": "Fabricante software",
    "software_name": "POS coral"
  },
  "lines": [
    {
      "invoiced_quantity": "1",
      "quantity_units_id": "1093",
      "line_extension_amount": "50",
      "free_of_charge_indicator": false,
      "description": "Producto con promoción",
      "code": "SKU002",
      "type_item_identifications_id": "4",
      "reference_price_id": "1",
      "price_amount": "100",
      "base_quantity": "1",
      "allowance_charges": [
        {
          "charge_indicator": false,
          "allowance_charge_reason": "Descuento promoción",
          "base_amount": "100",
          "amount": "50"
        }
      ],
      "tax_totals": [
        {
          "tax_id": "1",
          "tax_amount": 9.5,
          "taxable_amount": 50,
          "percent": 19
        }
      ]
    }
  ],
  "legal_monetary_totals": {
    "line_extension_amount": "50",
    "tax_exclusive_amount": "50",
    "tax_inclusive_amount": "59.5",
    "payable_amount": "59.50"
  },
  "tax_totals": [
    {
      "tax_id": "1",
      "tax_amount": 9.5,
      "taxable_amount": 50,
      "percent": 19
    }
  ],
  "payments": [
    {
      "payment_method_id": 1,
      "means_payment_id": 10,
      "value_paid": "30.00"
    },
    {
      "payment_method_id": 1,
      "means_payment_id": 48,
      "value_paid": "29.50"
    }
  ]
}
```

## Ejemplo 3 — Variante sin `customer` (solo si sandbox lo acepta)

Basado en **PN** pos-final-consumer; validar antes de producción (**C** **CP6**).

```json
{
  "uuid": "c3d4e5f6-a7b8-4901-8234-56789abcdef0",
  "resolution_number": "RESOLUCION_SANDBOX",
  "prefix": "PREF",
  "document_number": "3",
  "operation_type_id": 1,
  "type_document_id": 20,
  "send_email": 0,
  "point_of_sale": {
    "cashier_name": "Cajero ejemplo",
    "terminal_number": "TERM01",
    "cashier_type": "GENÉRICA",
    "sales_code": "V003",
    "address": "Dirección punto de venta",
    "sub_total": "200.00"
  },
  "software_manufacturer": {
    "owner_name": "Propietario software",
    "company_name": "Fabricante software",
    "software_name": "POS coral"
  },
  "lines": [
    {
      "invoiced_quantity": "2",
      "quantity_units_id": "1093",
      "line_extension_amount": "100.00",
      "free_of_charge_indicator": false,
      "description": "Ítem A",
      "code": "A1",
      "type_item_identifications_id": "4",
      "reference_price_id": "1",
      "price_amount": "50",
      "base_quantity": "2",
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
      "invoiced_quantity": "2",
      "quantity_units_id": "1093",
      "line_extension_amount": "100.00",
      "free_of_charge_indicator": false,
      "description": "Ítem B",
      "code": "B1",
      "type_item_identifications_id": "4",
      "reference_price_id": "1",
      "price_amount": "50",
      "base_quantity": "2",
      "tax_totals": [
        {
          "tax_id": "1",
          "tax_amount": 5,
          "taxable_amount": 100,
          "percent": 5
        }
      ]
    }
  ],
  "legal_monetary_totals": {
    "line_extension_amount": "200.00",
    "tax_exclusive_amount": "200.00",
    "tax_inclusive_amount": "224.00",
    "payable_amount": "224.00"
  },
  "tax_totals": [
    {
      "tax_id": "1",
      "tax_amount": 19,
      "taxable_amount": 100,
      "percent": 19
    },
    {
      "tax_id": "1",
      "tax_amount": 5,
      "taxable_amount": 100,
      "percent": 5
    }
  ],
  "payments": [
    {
      "payment_method_id": 1,
      "means_payment_id": 10,
      "value_paid": "224.00"
    }
  ]
}
```