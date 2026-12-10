# Payload — `POST /ds/*` y autoincremento

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Schema **OA**: `InvoiceRequest` en `/ds/document`, `/ds/adjustment-note` y rutas autoincrement — el schema `InvoiceRequest` de **OA** no incluye `billing_reference`, `discrepancy_response`, `currency_id`, `payment_exchange_rate`, `document_number` ni `lines[].invoice_period` (estos últimos solo en otros schemas de **OA**). Reglas en **BF**; ejemplos en **PK**.

Campos compartidos (`payments`, `legal_monetary_totals`, `lines`, …): [facturas/payload.md](../facturas/payload.md). Tipos flexibles **facturas:C5**.

## Rol de `customer`

En el DS el **comprador** es la empresa autenticada; `customer` describe al **vendedor no obligado** a facturar (**O** GL:157, **I** alineación PK/SP).

## Obligatoriedad consolidada

| Ámbito | Campos | Tag | Fuente |
|--------|--------|-----|--------|
| OA `InvoiceRequest.required` | `resolution_number`, `type_document_id`, `payments`, `customer`, `lines`, `legal_monetary_totals` | O | OA |
| BF (matriz general) | + `document_number`, `operation_type_id`, `prefix` si la resolución tiene prefijo (**CD4**) | C | BF:59-77, BF:97 |
| BF tipo 11 | + `lines[].invoice_period` en cada línea | O | BF:218, BF:1342 |
| BF tipo 15 | + `billing_reference`; + `scheme_name` `CUDS-SHA384` | O | BF:219, BF:1140 |
| BF retenciones DS | Solo `tax_id` 5 y 6 en DS; no `7` (**DSAY13**) | O | BF:1539, OA |
| BF `discrepancy_response` | Texto: obligatorio en notas de ajuste; matriz general 🟢 | C | BF:1095-1112 (**CD6**) |
| BF `tax_totals` | Obligatorio solo con impuestos en el documento | C | BF:1463 (**CD5**) |
| Práctica coral | OA ∪ BF + `uuid` UUID v4 | O | AG, SK |

En autoincremento: **no** `document_number` (**O** AI).

## Matriz por `type_document_id`

Leyenda: 🔴 obligatorio · 🟢 opcional · 🟡 condicional. Encabezados BF usan **code DIAN** (columna «Documento Soporte» en BF:59 es etiqueta interna confusa — **CD3**).

| Campo | 11 (DS) | 15 (nota ajuste) | Tag | Fuente |
|-------|:-------:|:----------------:|-----|--------|
| `resolution_number`, `document_number` | 🔴 | 🔴 | O | BF |
| `prefix` | 🟡 | 🟡 | C | BF:97-99 (**CD4**) |
| `operation_type_id` | 🔴 (9 o 10) | 🔴 | C | BF, PK (**CD7**) |
| `type_document_id` | 11 | 15 | O | BF |
| `payments`, `customer`, `lines`, `legal_monetary_totals` | 🔴 | 🔴 | O | BF |
| `lines[].invoice_period` | 🔴 | 🔴 | C | BF:218, BF:1342 (**CD23**) |
| `billing_reference` | 🟢 | 🔴 | C | BF:73 vs BF:219 (**CD6**) |
| `discrepancy_response` | 🟢 | 🟡 | C | BF (**CD6**) |
| `billing_reference.scheme_name` | 🟢 | 🔴 (`CUDS-SHA384`) | O | BF:1140, PK |
| `tax_totals` | 🟡 | 🟡 | C | BF (**CD5**) |
| `tax_retentions` | 🟢 | 🟢 | O | BF:1531-1539 |
| `payment_exchange_rate` | 🟡 (no residente) | 🟡 | C | BF:171, BF:292-297, 739 (**CD8**, **CD20**, **facturas:C12**) |
| `currency_id` | 🟡 | 🟡 | C | BF:292-305, PK (**CD8**, **CD20**, **facturas:C12**) |
| `invoice_period` (raíz) | 🟢 | 🟢 | O | BF:388-393 |
| `date`, `time` | 🟢 | 🟢 | O | BF |

### `operation_type_id` en DS y nota

| Situación | ID (API) | Tag | Fuente |
|-----------|----------|-----|--------|
| DS proveedor residente | **9** | O | BF:170, PK |
| DS proveedor no residente | **10** | O | BF:171, OA, PK |
| Nota ajuste residente (ejemplo PK) | **1** en PK | C | PK vs BF (**CD7**) |
| Nota ajuste no residente (ejemplo PK) | **10** | C | PK (**CD7**) |

**BF:173-182** lista ids de notas (11–16; códigos DIAN 20/22/24/30/32), no incluye ids propios del tipo **15** DS; **BF:170-171** reserva **9** y **10** para DS. Para nota **15**: residente preferir **1** (**O** PK:632); no residente **10** (**O** PK:771); **9** solo tras prueba en sandbox (**I**). Ver **CD7**.

---

## `lines[].invoice_period`

| Campo | Tipo | Oblig. (DS/15) | Descripción | Tag | Fuente |
|-------|------|----------------|-------------|-----|--------|
| `start_date` | string | Sí | Inicio prestación / periodo (`YYYY-MM-DD`) | O | BF:1355 |
| `description_code` | int/string | Sí | Código de periodo (ej. `1` en PK) | C | BF:1357, PK (**CD13**) |

---

## `customer` (vendedor)

Residente: `country_id` `45`, `city_id` DANE, campos BF estándar (**O** BF:1001-1017). `identity_document_id`: resolver con `GET /identity-documents` — **BF:1008** usa **3** como NIT; el valor **3** en otras tablas puede ser distinto (**facturas:C13**).

No residente (**DSAJ17b**):

| Campo | Oblig. | Tag | Fuente |
|-------|--------|-----|--------|
| `country_id` | Opcional (default `45`); en no residente, informar país | O | BF:1012, SP:55 |
| `city_id` | No enviar | O | SP, BF:1013 |
| `address` | Sí | O | SP, BF:1014 |
| `email` | Sí (matriz BF factura/DS) | C | BF:1007, PK sin campo (**CD22**) |
| `city_name` | Opcional (recomendado en no residente) | O | BF:1017, SP |
| `postal_code` | Opcional (default `000000`; recomendado en no residente) | O | BF:1015, SP |

---

## `currency_id` y `payment_exchange_rate`

| Campo | Tipo | Oblig. | Descripción | Tag | Fuente |
|-------|------|--------|-------------|-----|--------|
| `currency_id` | int | Cond. | Moneda del documento; si se omite, **BF** asume COP (`id` **272**, **BF:294-305**). Resolver ids con `GET /currencies` (**facturas:C12**). **PK** usa `272` en todos sus ejemplos DS (incl. no residente) | C | BF:292-297, PK, PMv3 (**CD8**, **CD20**, **facturas:C12**) |
| `payment_exchange_rate` | object | Cond. | **BF:171** con `operation_type_id` **10**; **BF:739** si moneda ≠ COP. **272** es COP, no extranjera. Estructura oficial: | C | BF:171, BF:739 (**CD8**, **CD20**) |
| `payment_exchange_rate.exchange_rate` | string | Sí (si va el objeto) | Valor de **1** unidad extranjera en COP | O | BF:752-753 |
| `payment_exchange_rate.rate_date` | string | Sí (si va el objeto) | `YYYY-MM-DD` | O | BF:754-755 |
| `payment_exchange_rate.currency_id` | int | Sí (si va el objeto) | Id de la moneda extranjera | O | BF:756-757 |

**PK** no residente (`operation_type_id` **10**) incluye `currency_id` **272** (COP en **BF**/**PMv3**) y **no** envía `payment_exchange_rate` (**O** PK:563-613) — contradice **BF:171**, no **BF:739**. **PMv3** `document-no-resident` sí envía `payment_exchange_rate` con `currency_id` **188** (USD). Con id **10** preferir **BF:171**; si la moneda del documento no es COP, también **BF:739** (**CD8**, **CD20**, **facturas:C12**).

---

## Retenciones (`tax_retentions` / `tax_totals`)

| Regla | Detalle | Tag | Fuente |
|-------|---------|-----|--------|
| Permitidas en DS | `tax_id` **5** (ReteIVA), **6** (ReteRenta) | O | BF:1539, OA |
| Prohibida | `tax_id` **7** (ReteICA) → rechazo `DSAY13` | O | BF, MV, CE |
| Efecto en totales | Informativas; **no** restan de `payable_amount` | O | BF:1537, OA |
| Ubicación | Documento o línea; deduplicación si se repite en `tax_totals` | O | BF:1536 |

---

## `billing_reference` (tipo 15)

Referencia al DS autorizado que se ajusta (**O** BF).

| Campo | Tipo | Oblig. | Descripción | Tag | Fuente |
|-------|------|--------|-------------|-----|--------|
| `number` | string | Sí | Número del DS **con prefijo** (ej. `DS100`) | O | BF |
| `date` | string | Sí | `YYYY-MM-DD` del DS original | O | BF |
| `uuid` | string | Sí | **CUDS** del DS (`XmlDocumentKey` al autorizar; BF:1139 dice CUFE/CUDE — ver **CD17**) | O | BF:1140, PK:650 |
| `scheme_name` | string | Sí | `CUDS-SHA384` | O | BF:1140, PK |

`document_number` de la nota va **sin** prefijo; `billing_reference.number` y `discrepancy_response.reference_id` llevan prefijo (**O** BF).

---

## `discrepancy_response` (tipo 15)

| Campo | Tipo | Oblig. | Descripción | Tag | Fuente |
|-------|------|--------|-------------|-----|--------|
| `reference_id` | string | Cond. | Mismo número con prefijo que el DS | C | BF (**CD6**) |
| `response_id` | string | Cond. | Motivo; catálogo `GET /correction-notes` filtrando `document_id` **15** | C | BF, PK, PMv3 (**CD11**) |
| `description` | string | Opcional | Texto libre en PK | I | PK |

**PMv3** (`GET /correction-notes`, 200) para `document_id` **15** (**O** **CD11**):

| `id` | `code` | Descripción (resumen) |
|------|--------|------------------------|
| 10 | 1 | Devolución parcial / no aceptación parcial del servicio |
| 11 | 2 | Anulación del documento soporte |
| 12 | 3 | Rebaja o descuento parcial o total |
| 13 | 4 | Ajuste de precio |
| 14 | 5 | Otros |

PK usa `response_id` `"11"` (anulación). Confirmar en sandbox si `response_id` corresponde a `id` o a `code` (**N** parcial, como **notas:CN10**).

---

## Variantes (tabla resumen)

| Variante | `type_document_id` | Endpoint | Notas | Tag | Fuente |
|----------|-------------------|----------|-------|-----|--------|
| DS residente manual | 11 | `POST /ds/document` | `operation_type_id` 9 | O | SP, PK |
| DS no residente manual | 11 | `POST /ds/document` | `operation_type_id` 10 | O | SP, PK |
| DS autoincrement | 11 | `POST /auto-increment/support-documents` | Sin `document_number` | O | AI |
| Nota ajuste manual | 15 | `POST /ds/adjustment-note` | `billing_reference` + CUDS | O | SP, PK |
| Nota ajuste autoincrement | 15 | `POST /auto-increment/adjustment-notes` | Igual | O | AI |
| DS con IVA + ReteIVA informativa | 11 | `POST /ds/document` | `payable_amount` sin descontar retención | I | BF:1537-1539, SP (ejemplo construido; no JSON de PK) |

---

## Reglas de cálculo

Mismas que FEV salvo retenciones informativas: [facturas/payload.md — Reglas de cálculo](../facturas/payload.md#reglas-de-cálculo) (**O** AG, BF; **facturas:C6**).

| Regla | DS / nota | Tag | Fuente |
|-------|-----------|-----|--------|
| Σ pagos `value_paid` = `payable_amount` | Igual | I | PK, facturas |
| Retenciones 5/6 | No modifican `payable_amount` | O | BF:1537 |
| `tax_exclusive_amount` | Base imponible total (Σ `taxable_amount` con impuesto; si no hay impuestos = `"0"`) | O | BF:1202, PK:532 |
| `tax_inclusive_amount` | Valor bruto (`line_extension_amount` global) + Σ `tax_totals[].tax_amount` (no retenciones) | C | BF:1203, PK:530-535 (**CD19**; **AG:44** difiere) |

---

## Ejemplo — DS residente (2 líneas, IVA 19 %)

| Concepto | Importe |
|----------|---------|
| Línea 1 (sin IVA) | 100 000,00 |
| Línea 2 base | 20 000,00 |
| IVA 19 % línea 2 | 3 800,00 |
| `payable_amount` / `value_paid` | **123 800,00** |

```json
{
  "uuid": "a1b2c3d4-e5f6-4789-a012-3456789abcde",
  "resolution_number": "RESOLUCION_SANDBOX",
  "prefix": "DS",
  "document_number": "1001",
  "operation_type_id": 9,
  "type_document_id": 11,
  "graphic_representation": 0,
  "send_email": 0,
  "payments": [
    {
      "payment_method_id": 1,
      "means_payment_id": 10,
      "value_paid": "123800.00"
    }
  ],
  "customer": {
    "company_name": "VENDEDOR PERSONA NATURAL",
    "dni": "900000001",
    "email": "correo@example.com",
    "identity_document_id": "3",
    "type_organization_id": 2,
    "tax_regime_id": 2,
    "tax_level_id": 5,
    "country_id": "45",
    "city_id": "149",
    "address": "Calle ejemplo 1",
    "postal_code": "110111"
  },
  "lines": [
    {
      "invoiced_quantity": "2",
      "quantity_units_id": "1093",
      "line_extension_amount": "100000.00",
      "free_of_charge_indicator": false,
      "description": "SERVICIO SIN IVA",
      "code": "SRV-01",
      "type_item_identifications_id": "4",
      "reference_price_id": "1",
      "price_amount": "50000.00",
      "base_quantity": "2",
      "invoice_period": {
        "start_date": "2025-06-01",
        "description_code": 1
      }
    },
    {
      "invoiced_quantity": "1",
      "quantity_units_id": "1093",
      "line_extension_amount": "20000.00",
      "free_of_charge_indicator": false,
      "description": "BIEN CON IVA",
      "code": "SKU-02",
      "type_item_identifications_id": "4",
      "reference_price_id": "1",
      "price_amount": "20000.00",
      "base_quantity": "1",
      "invoice_period": {
        "start_date": "2025-06-01",
        "description_code": 1
      },
      "tax_totals": [
        {
          "tax_id": "1",
          "tax_amount": 3800,
          "taxable_amount": 20000,
          "percent": 19
        }
      ]
    }
  ],
  "tax_totals": [
    {
      "tax_id": "1",
      "tax_amount": 3800,
      "taxable_amount": 20000,
      "percent": 19
    }
  ],
  "legal_monetary_totals": {
    "line_extension_amount": "120000.00",
    "tax_exclusive_amount": "20000.00",
    "tax_inclusive_amount": "123800.00",
    "payable_amount": "123800.00"
  }
}
```

---

## Ejemplo — DS no residente (IVA + ReteIVA informativa)

**I** — Ejemplo construido a partir de **BF:1537-1539** y alineado con **PMv3** `document-no-resident` (**CD8**): incluye `payment_exchange_rate` con moneda extranjera **188** (USD); `currency_id` **272** = COP (**BF:304-305**, **facturas:C12**). No es el JSON literal de **PK** (sin IVA ni retenciones). Verificar en sandbox antes de usarlo.

Base 100 000 + IVA 19 000; ReteIVA 15 % sobre el **IVA** (informativa, no resta del payable).

| Concepto | Importe |
|----------|---------|
| Línea | 100 000,00 |
| IVA 19 % | 19 000,00 |
| ReteIVA informativa (15 % × IVA) | 2 850,00 |
| `payable_amount` | **119 000,00** |

```json
{
  "uuid": "b2c3d4e5-f6a7-4890-b123-456789abcdef",
  "resolution_number": "RESOLUCION_SANDBOX",
  "prefix": "DS",
  "document_number": "1002",
  "operation_type_id": 10,
  "type_document_id": 11,
  "currency_id": 272,
  "payment_exchange_rate": {
    "exchange_rate": "3950.00",
    "rate_date": "2025-03-01",
    "currency_id": 188
  },
  "graphic_representation": 0,
  "send_email": 0,
  "payments": [
    {
      "payment_method_id": 1,
      "means_payment_id": 10,
      "value_paid": "119000.00"
    }
  ],
  "customer": {
    "country_id": "239",
    "identity_document_id": "10",
    "company_name": "PROVEEDOR EXTRANJERO EJEMPLO",
    "dni": "900000001",
    "email": "correo@example.com",
    "address": "123 FOREIGN STREET",
    "city_name": "CIUDAD EXTRANJERA",
    "postal_code": "10001"
  },
  "lines": [
    {
      "invoiced_quantity": "1",
      "quantity_units_id": "1093",
      "line_extension_amount": "100000.00",
      "free_of_charge_indicator": false,
      "description": "COMPRA SERVICIO EXTERIOR",
      "code": "IMP-001",
      "type_item_identifications_id": "4",
      "reference_price_id": "1",
      "price_amount": "100000.00",
      "base_quantity": "1",
      "invoice_period": {
        "start_date": "2025-03-01",
        "description_code": 1
      },
      "tax_totals": [
        {
          "tax_id": "1",
          "tax_amount": 19000,
          "taxable_amount": 100000,
          "percent": 19
        }
      ]
    }
  ],
  "tax_totals": [
    {
      "tax_id": "1",
      "tax_amount": 19000,
      "taxable_amount": 100000,
      "percent": 19
    }
  ],
  "tax_retentions": [
    {
      "tax_id": "5",
      "tax_amount": 2850,
      "taxable_amount": 19000,
      "percent": 15
    }
  ],
  "legal_monetary_totals": {
    "line_extension_amount": "100000.00",
    "tax_exclusive_amount": "100000.00",
    "tax_inclusive_amount": "119000.00",
    "payable_amount": "119000.00"
  }
}
```

---

## Ejemplo — Nota de ajuste (anulación total DS ficticio `DS1001`)

Totales de la nota iguales al DS corregido (mismo caso que DS residente de referencia).

```json
{
  "uuid": "c3d4e5f6-a7b8-4901-a234-56789abcdef0",
  "resolution_number": "RESOLUCION_SANDBOX",
  "prefix": "PREF",
  "document_number": "3",
  "operation_type_id": 1,
  "type_document_id": 15,
  "graphic_representation": 0,
  "send_email": 0,
  "discrepancy_response": {
    "reference_id": "DS1001",
    "response_id": "11",
    "description": "Anulacion por datos del vendedor"
  },
  "billing_reference": {
    "number": "DS1001",
    "date": "2025-06-10",
    "uuid": "CUDS_DOCUMENTO_ORIGINAL",
    "scheme_name": "CUDS-SHA384"
  },
  "payments": [
    {
      "payment_method_id": 1,
      "means_payment_id": 10,
      "value_paid": "123800.00"
    }
  ],
  "customer": {
    "company_name": "VENDEDOR PERSONA NATURAL",
    "dni": "900000001",
    "email": "correo@example.com",
    "identity_document_id": "3",
    "type_organization_id": 2,
    "tax_regime_id": 2,
    "tax_level_id": 5,
    "country_id": "45",
    "city_id": "149",
    "address": "Calle ejemplo 1",
    "postal_code": "110111"
  },
  "lines": [
    {
      "invoiced_quantity": "2",
      "quantity_units_id": "1093",
      "line_extension_amount": "100000.00",
      "free_of_charge_indicator": false,
      "description": "SERVICIO SIN IVA",
      "code": "SRV-01",
      "type_item_identifications_id": "4",
      "reference_price_id": "1",
      "price_amount": "50000.00",
      "base_quantity": "2",
      "invoice_period": {
        "start_date": "2025-06-01",
        "description_code": 1
      }
    },
    {
      "invoiced_quantity": "1",
      "quantity_units_id": "1093",
      "line_extension_amount": "20000.00",
      "free_of_charge_indicator": false,
      "description": "BIEN CON IVA",
      "code": "SKU-02",
      "type_item_identifications_id": "4",
      "reference_price_id": "1",
      "price_amount": "20000.00",
      "base_quantity": "1",
      "invoice_period": {
        "start_date": "2025-06-01",
        "description_code": 1
      },
      "tax_totals": [
        {
          "tax_id": "1",
          "tax_amount": 3800,
          "taxable_amount": 20000,
          "percent": 19
        }
      ]
    }
  ],
  "tax_totals": [
    {
      "tax_id": "1",
      "tax_amount": 3800,
      "taxable_amount": 20000,
      "percent": 19
    }
  ],
  "legal_monetary_totals": {
    "line_extension_amount": "120000.00",
    "tax_exclusive_amount": "20000.00",
    "tax_inclusive_amount": "123800.00",
    "payable_amount": "123800.00"
  }
}
```