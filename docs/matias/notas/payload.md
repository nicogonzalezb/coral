# Payload notas — `POST /notes/*` y autoincremento

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Schema **OA**: `InvoiceRequest` en `/notes/credit` y autoincremento (sin propiedades `billing_reference` / `discrepancy_response` en OA). Reglas normativas en **BF**; ejemplos en **JN**.

Campos compartidos con FEV (`customer`, `lines`, `legal_monetary_totals`, `payments`, …): [facturas/payload.md](../facturas/payload.md). Tipos flexibles **facturas:C5**.

## Obligatoriedad consolidada

| Ámbito | Campos | Tag | Fuente |
|--------|--------|-----|--------|
| OA `InvoiceRequest.required` | `resolution_number`, `type_document_id`, `payments`, `customer`, `lines`, `legal_monetary_totals` | O | OA |
| BF (todos los tipos tabla) | + `document_number`, `operation_type_id`, `prefix` si la resolución tiene prefijo | O | BF |
| BF (notas 5/4 con referencia) | + `billing_reference`, `discrepancy_response` | C | BF, JN (**CN2**, **CN3**) |
| BF (notas POS 94/93) | + `billing_reference.scheme_name` (**CN4**) | C | BF |
| BF | + `tax_totals` (🔴 en encabezado, solo si hay impuestos en el texto; ver [facturas/payload.md](../facturas/payload.md)) | C | BF (**CN11**) |
| BF (sin referencia FE) | `operation_type_id` 15/16 + `invoice_period` | O | BF |
| Práctica coral | OA ∪ BF + `uuid` UUID v4 | O | AG, SK |

En autoincremento: **no** `document_number` (**O** AI).

## Matriz por `type_document_id`

Leyenda (columnas = `type_document_id`; los encabezados 91/92 de BF son code DIAN, **CN6**): 🔴 obligatorio · 🟢 opcional · 🟡 condicional (según **BF** matriz; columnas 91/92 = NC/ND FEV).

| Campo | 5 (NC) | 4 (ND) | 94 (NC POS) | 93 (ND POS) | Tag | Fuente |
|-------|:------:|:------:|:-----------:|:-----------:|-----|--------|
| `resolution_number`, `document_number` | 🔴 | 🔴 | 🔴 | 🔴 | O | BF |
| `prefix` | 🟡 | 🟡 | 🟡 | 🟡 | O | BF:97-99 (solo si la resolución tiene prefijo) |
| `operation_type_id` | 🔴 | 🔴 | 🔴 | 🔴 | O | BF |
| `type_document_id` | 5 | 4 | 94 | 93 | O | BF |
| `payments`, `customer`, `lines`, `legal_monetary_totals` | 🔴 | 🔴 | 🔴 | 🔴 | O | BF |
| `billing_reference` | 🔴 | 🔴 | 🔴 | 🔴 | C | BF, JN (**CN3**) |
| `discrepancy_response` | 🔴 | 🔴 | 🔴 | 🔴 | C | BF (**CN2**; en 94/93 es inferencia) |
| `tax_totals` | 🟡 | 🟡 | 🟡 | 🟡 | C | BF (**CN11**) |
| `billing_reference.scheme_name` | 🟢 | 🟢 | 🔴 | 🔴 | C | BF, JN (**CN4**) |
| `point_of_sale`, `software_manufacturer` | 🟢 | 🟢 | 🟢 | 🟢 | I | BF (solo 🔴 en tipo 20) |
| `invoice_period` | 🟢 | 🟢 | 🟢 | 🟢 | O | BF:388 (🔴 solo si `operation_type_id` 15/16, BF:395) |
| `additional_document_reference` | 🟢 | 🟢 | 🟢 | 🟢 | O | BF |

### `operation_type_id` recomendados

| Situación | ID (API) | Tag | Fuente |
|-----------|----------|-----|--------|
| NC con referencia a FEV | **12** | O | BF, JN |
| ND con referencia a FEV | **14** | C | BF (**CN5**; JN y PM 5.2 usan `1`) |
| NC POS referenciando POS | **11** | O | BF (11 = nota ajuste POS), JN |
| ND POS | **14** en ejemplo **JN** | C | JN vs BF (**CN5**) |
| NC sin referencia FE | **15** | O | BF, JN |
| ND sin referencia FE | **16** | O | BF |
| Estándar `1` en ejemplos **JN** débito | — | C | **CN5** |

---

## `billing_reference`

Referencia al documento que se ajusta (**O** BF).

| Campo | Tipo | Oblig. | Descripción | Tag | Fuente |
|-------|------|--------|-------------|-----|--------|
| `number` | string | Sí | Número **con prefijo** (ej. `PREF1001`) | O | BF |
| `date` | string | Sí | `YYYY-MM-DD` del documento referenciado | O | BF |
| `uuid` | string | Sí | CUFE (FEV 7) o CUDE (POS 20) del original; para contingencia 03 validada ver **CN8** | C | BF, JN (**CN8**) |
| `scheme_name` | string | Cond. | Obligatorio en notas POS 94/93 y ajuste DS (BF:1140): `CUFE-SHA384`, `CUDE-SHA384`, `CUDS-SHA384` | C | BF, JN (**CN4**) |

`document_number` en cabecera de la nota va **sin** prefijo; `billing_reference.number` y `discrepancy_response.reference_id` llevan prefijo (**O** BF).

---

## `discrepancy_response`

| Campo | Tipo | Oblig. | Descripción | Tag | Fuente |
|-------|------|--------|-------------|-----|--------|
| `reference_id` | string | Sí | Mismo número con prefijo que el documento ajustado | O | BF |
| `response_id` | string | Sí | Valor de `GET /correction-notes` como string (`id` o `code`: **CN10**) | C | BF, PMv3 (**CN10**) |

Motivos citados en JN (tipo 03): `1` devolución parcial; `2` anulación FE; `3` rebaja total; `4` descuento total; `5` rescisión. El catálogo real los describe distinto y los ND/POS tienen sus propios ids (**CN10**): confirmar siempre con `GET /correction-notes`.

---

## Parcial vs total

| Tipo | Líneas / totales | `response_id` típico | Tag | Fuente |
|------|------------------|----------------------|-----|--------|
| Parcial | Solo ítems/cantidades/montos del ajuste; `legal_monetary_totals` de **la nota**, no de la factura | `1` u otro según catálogo | I | JN, GL |
| Total / anulación | Suma que iguala el efecto sobre la FEV (en práctica, líneas que cubren el valor anulado) | `2` en ejemplos de anulación | I | JN, GL |
| ND (cargo) | Líneas con incremento; totales de la nota | `9` en ejemplo **JN** débito | O | JN |

Tope DIAN (no exceder saldo del documento referenciado): **N** en fuentes Matías revisadas.

---

## Reglas de cálculo

Mismas que FEV: [facturas/payload.md — Reglas de cálculo](../facturas/payload.md#reglas-de-cálculo) (**O** AG, BF; divergencia **facturas:C6**).

| Regla | Notas | Tag | Fuente |
|-------|-------|-----|--------|
| Σ pagos `value_paid` = `payable_amount` | Igual (regla de cierre de FEV; BF no la formula para notas) | I | JN, facturas |
| NC/ND parcial | Totales reflejan solo la nota; ningún JN con referencia es parcial (todos usan `response_id` 2) y no hay regla explícita de tope | I | JN, GL |
| ND XML | Totales en `RequestedMonetaryTotal` | O | BF (texto `rounding`) |

Fechas: `billing_reference.date` = fecha del documento original (BF:1138). La relación entre la fecha de la nota y la de la factura no está documentada (**CN9**, **N**); el magic `ERROR_DATE_OUT_OF_RANGE` (FAD11) habla de fecha de emisión fuera de los días permitidos (**O** MV, genérico).

---

## Ejemplo — NC total (anulación, 1 línea)

Factura referenciada ficticia `PREF1001`. Totales de la nota = valor anulado.

| Concepto | Importe |
|----------|---------|
| Línea | 100,00 |
| IVA 19 % | 19,00 |
| `payable_amount` / `value_paid` | **119,00** |

```json
{
  "uuid": "b2c3d4e5-f6a7-4890-b123-456789abcdef",
  "resolution_number": "RESOLUCION_SANDBOX",
  "prefix": "PREF",
  "document_number": "5001",
  "operation_type_id": 12,
  "type_document_id": 5,
  "graphic_representation": 0,
  "send_email": 0,
  "notes": "Anulacion total factura referenciada",
  "discrepancy_response": {
    "reference_id": "PREF1001",
    "response_id": "2"
  },
  "billing_reference": {
    "number": "PREF1001",
    "date": "2025-06-01",
    "uuid": "CUFE_FACTURA_ORIGINAL"
  },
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
    "city_id": "149"
  },
  "lines": [
    {
      "invoiced_quantity": "1",
      "quantity_units_id": "1093",
      "line_extension_amount": "100.00",
      "free_of_charge_indicator": false,
      "description": "DEVOLUCION TOTAL LINEA",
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

## Ejemplo — NC parcial (1 línea)

| Concepto | Importe |
|----------|---------|
| Línea | 40,00 |
| IVA 19 % | 7,60 |
| `payable_amount` | **47,60** |

Misma referencia; `response_id` `1` (devolución parcial).

```json
{
  "uuid": "c3d4e5f6-a7b8-4901-8234-567890abcdef",
  "resolution_number": "RESOLUCION_SANDBOX",
  "prefix": "PREF",
  "document_number": "5002",
  "operation_type_id": 12,
  "type_document_id": 5,
  "graphic_representation": 0,
  "send_email": 0,
  "discrepancy_response": {
    "reference_id": "PREF1001",
    "response_id": "1"
  },
  "billing_reference": {
    "number": "PREF1001",
    "date": "2025-06-01",
    "uuid": "CUFE_FACTURA_ORIGINAL"
  },
  "payments": [
    {
      "payment_method_id": 1,
      "means_payment_id": 10,
      "value_paid": "47.60"
    }
  ],
  "customer": {
    "company_name": "CLIENTE EJEMPLO SAS",
    "dni": "900000001",
    "email": "correo@example.com"
  },
  "lines": [
    {
      "invoiced_quantity": "1",
      "quantity_units_id": "1093",
      "free_of_charge_indicator": false,
      "line_extension_amount": "40.00",
      "description": "DEVOLUCION PARCIAL",
      "code": "SKU-002",
      "type_item_identifications_id": "4",
      "reference_price_id": "1",
      "price_amount": "40.00",
      "base_quantity": "1",
      "tax_totals": [
        {
          "tax_id": "1",
          "tax_amount": 7.6,
          "taxable_amount": 40,
          "percent": 19
        }
      ]
    }
  ],
  "tax_totals": [
    {
      "tax_id": "1",
      "tax_amount": 7.6,
      "taxable_amount": 40,
      "percent": 19
    }
  ],
  "legal_monetary_totals": {
    "line_extension_amount": "40.00",
    "tax_exclusive_amount": "40.00",
    "tax_inclusive_amount": "47.60",
    "payable_amount": "47.60"
  }
}
```

---

## Ejemplo — ND (cargo / intereses, 1 línea)

| Concepto | Importe |
|----------|---------|
| Base | 100,00 |
| IVA 19 % | 19,00 |
| `payable_amount` | **119,00** |

```json
{
  "uuid": "d4e5f6a7-b8c9-4012-9345-678901abcdef",
  "resolution_number": "RESOLUCION_SANDBOX",
  "prefix": "PREF",
  "document_number": "4001",
  "operation_type_id": 14,
  "type_document_id": 4,
  "graphic_representation": 0,
  "send_email": 0,
  "discrepancy_response": {
    "reference_id": "PREF1001",
    "response_id": "9"
  },
  "billing_reference": {
    "number": "PREF1001",
    "date": "2025-06-01",
    "uuid": "CUFE_FACTURA_ORIGINAL"
  },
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
    "email": "correo@example.com"
  },
  "lines": [
    {
      "invoiced_quantity": "1",
      "quantity_units_id": "1093",
      "free_of_charge_indicator": false,
      "line_extension_amount": "100.00",
      "description": "CARGO ADICIONAL",
      "code": "CARGO-01",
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

Notas sobre los ejemplos: `customer`, `lines` y `legal_monetary_totals` de los ejemplos 2 y 3 están abreviados (omiten p. ej. `type_organization_id`, cuyo default es `2` según BF:1009); usar el ejemplo 1 y [facturas/payload.md](../facturas/payload.md) como forma completa. El `response_id` `9` del ejemplo 3 es «Otros» en el catálogo ND (**CN10**).

Diferencias de notas respecto a FEV (**O** BF): el cliente de notas POS lleva `email` opcional y `points` (BF:1040-1047); las líneas de NC/ND siguen usando `invoiced_quantity` (BF:1226); `operation_type_id` **13** (code 24, «Nota Ajuste → FE Aceptada») existe en BF:179 y queda fuera de alcance de esta sección.

## Variantes (sin JSON completo)

| Variante | `type_document_id` | Endpoint | Campos distintivos | Tag | Fuente |
|----------|-------------------|----------|-------------------|-----|--------|
| NC POS | 94 | `/notes/credit` (IP; otras rutas en **CN7**) | `operation_type_id` 11; `scheme_name`: `CUDE-SHA384`; referencia CUDE del POS | C | IP, BF, JN (**CN7**) |
| ND POS | 93 | `/notes/debit` (no OA, **CN1**; otras rutas en **CN7**) | Como NC POS; `operation_type_id` 14 en **JN** (**CN5**); `scheme_name` ausente en **JN** (**CN4**) | C | IP, JN (**CN1**, **CN4**, **CN5**, **CN7**) |
| Sin referencia FE | 5 / 4 | `/notes/credit` o `/debit` | `operation_type_id` 15/16; `invoice_period` (`start_date`, `start_time`, `end_date`, `end_time`; BF:401-406); **JN** omite `billing_reference` **y** `discrepancy_response` | C | JN, BF (**CN3**) |
| Sobre FEV contingencia 03 | 5 (o 4, JN: sin esquema de contingencia) | `/notes/credit` o `/notes/debit` | Tras tipo **9** validado; `uuid` = clave DIAN de la 03 (**CN8**) | C | JN, BF (**CN8**) |
| Autoincremento FEV | 5/4 | `/auto-increment/credit-notes` o `debit-notes` | Sin `document_number` | O | AI, OA |
| Autoincremento POS | 94/93 | Mismas rutas generales (**CN7**) | Sin `document_number` | C | AI, MV (**CN7**) |