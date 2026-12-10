# Payload — respuestas de catálogos y parámetros de utilidades

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

**OA** no publica schema JSON en ningún catálogo UBL (**N**; solo las 2 utilidades). Esta sección sigue **PMv3** (respuestas guardadas) y **PD** para utilidades. Campos de emisión que consumen cada catálogo: **BF** y [facturas/payload.md](../facturas/payload.md).

## Envoltorio común

| Campo | Tipo | Descripción | Tag | Fuente |
|-------|------|-------------|-----|--------|
| `success` | boolean | `true` en éxito catálogo | O | PD, PMv3 |
| `dataRecords.data` | array | Filas de catálogos UBL facturación/ubicación/salud/RADIAN | C | PD (**CT1**), PMv3 |
| `records` + `total` | array | Siete `GET /ep/*` de nómina (**PMv3**): `{ success, records[], total }` | O | PMv3 |
| Filas sin `id` | object | `/claim-concepts` y `GET /health/*`: solo `code`, `description` | O | PMv3 |
| `dataRecords` alternativo | — | Endpoints privados autenticados pueden usar `data`; distinto de los públicos anteriores | I | facturas:C16 |

**PD** ejemplifica filas con `id`, `code`, `name`; muchos catálogos usan otros nombres (**CT1**).

## Bloques por catálogo (filas de `data[]`)

### Documentos y operación

| Ruta | Campos típicos en fila | Campo emisión | Tag | Fuente |
|------|------------------------|---------------|-----|--------|
| `/destination-environment` | `id`, `code`, `environment_name` | Config DIAN / ambiente; filas **PMv3**: `{id:1, code:1, environment_name:"Producción"}`, `{id:2, code:2, environment_name:"Pruebas"}` | S | PMv3 (**CT1**; OV **2026-10-02**) |
| `/document-type` | `id`, `code`, `voucher_name`, `cufe_algorithm`, `prefix`, `electronic`, `apply_notes`, `invoice`, `active` | `type_document_id` ← **id** | C | PMv3, BF (**CT1**) |
| `/operation-type` | `id`, `code`, `name` | `operation_type_id` ← **id** | C | PMv3, BF (**CT8**) |
| `/correction-notes` | `id`, `document_id`, `code`, `description`, `document` | `discrepancy_response.response_id` — ver [notas/payload.md](../notas/payload.md) | C | PMv3, notas:CN10 |

### Pagos e impuestos

| Ruta | Campos típicos | Campo emisión | Tag | Fuente |
|------|----------------|---------------|-----|--------|
| `/payment-methods` | `id`, `code`, `payment_method`, `payment_id`, `duration_measure_unit_code`, … | `payments[].payment_method_id` | C | PMv3, BF (**CT1**) |
| `/payment-means` | `id`, `code`, `payment_method`, `active` | `payments[].means_payment_id` | C | PMv3, BF (**CT9**) |
| `/taxes` | `id`, `name_taxe`, `description`, `code`, `is_retention` | `tax_id` en línea/cabecera (**facturas:C5**); retenciones informativas (**BF:1537**); ReteICA (`tax_id` 7) no admitida en DS (**BF:1539**, [documento-soporte](../documento-soporte/README.md)) | C | PMv3, BF (**CT10**) |
| `/tax-rates` | no documentado | Tasas / porcentajes | N | OA |

### Líneas

| Ruta | Campos típicos | Campo emisión | Tag | Fuente |
|------|----------------|---------------|-----|--------|
| `/quantity-units` | `id`, `name`, `code` | `quantity_units_id` | C | PMv3, BF (**CT1**) |
| `/type-item-identifications` | `id`, `name`, `code`, `code_agency` | `type_item_identifications_id`; obligatorio en emisión (**CT16**) | C | PMv3, BF, OV |
| `/reference-price` | `id`, `code`, `description`, `active` | `reference_price_id` | C | PD, PMv3 (**CT1**) |
| `/discount-codes` | `id`, `code`, `description`, `active` | `allowance_charges[].discount_id` | C | PD, PMv3 (**CT1**) |
| `/delivery-conditions` | `id`, `code`, `name` | `delivery_terms.delivery_id` | C | PD, PMv3, BF:507 (**CT1**) |

### Cliente / ubicación

| Ruta | Campos típicos | Campo emisión | Tag | Fuente |
|------|----------------|---------------|-----|--------|
| `/identity-documents` | `id`, `code`, `document_name`, `abbreviation`, `scheme_name`, `active` | `identity_document_id`: int en tabla `customer` (**BF:1008**, **OA**); string en `delivery_party` (**BF:476**) y ejemplo mínimo (**BF:1790**) | C | PMv3, BF (**CT6**, **CT15**, facturas:C13) |
| `/organization-type` | `id`, `code`, `description` | `type_organization_id` | C | PMv3 (**CT1**) |
| `/fiscal-regime` | `id`, `code`, `description` | `tax_level_id` (**CT13**) | C | PMv3, BF |
| `/accounting-regime` | `id`, `code`, `description`, `active` | `tax_regime_id` (**CT13**) | C | PMv3, BF |
| `/tax-level` | no en **OA** ni **PMv3** | Solo consorciados en **BF**; cliente usa `/fiscal-regime` | N | BF:1083 (**CT13**) |
| `/tax-regime` | no en **OA** ni **PMv3** | Solo consorciados en **BF**; cliente usa `/accounting-regime` | N | BF:1084 (**CT13**) |
| `/countries` | `id`, `abbreviation_A2`, `country_name`, … | `country_id` | C | PMv3, CE (**CT1**) |
| `/departments` | petición **PMv3** sin respuesta | Filtro ciudades | N | OA, PD, PMv3 (**CT12**) |
| `/cities` | petición **PMv3** sin respuesta | `city_id` = **id** de fila Matías (ej. **149** en emisión, no el código DANE); filtro **OA**: `department_id`; **PD:49** / **PMv3** petición `?code=` filtra por código DANE (**CT3**) | C | OA, PD, PMv3 (**CT3**, **CT12**) |
| `/currencies` | `id`, `CurrencyISO`, `CurrencyName`, `Money`, `Symbol`, `Format`, `Language`, `image`, `active` | `currency_id` opcional (default COP **BF**); COP **272**, USD **188** en **PMv3** (**CT7**) | C | PMv3, CUR, OV (**2026-09-30**) |

## Utilidades — petición y respuesta

### `GET /digit-verification` (base `/api/`)

| Parámetro | Ubicación | Obligatorio | Descripción | Tag | Fuente |
|-----------|-----------|-------------|-------------|-----|--------|
| `Number` | query | Sí | NIT sin DV ni guiones | O | OA:1993, PD:141 |
| `client_uuid` | query | No | **OA** lo lista; innecesario en público (**CT2**) | C | OA |

| Campo respuesta | Tipo | Ejemplo | Tag | Fuente |
|-----------------|------|---------|-----|--------|
| `digit` | integer | `8` (ejemplo coral; **OA:2022** ejemplo `7`) | C | OA:2022-2026, PD, AG (**facturas:C17**) |
| `nit` | string | `"900123456-8"` (calculado con pesos **AG:38**; **OA** ejemplo `"900123456-7"`) | C | OA:2024-2026, PD, AG |

Algoritmo: módulo 11 DIAN con pesos **AG:38** de derecha a izquierda; suma para `900123456` → 586, residuo 3, DV = **8**. Los ejemplos **OA**/**PD**/**CE** no cuadran con ese algoritmo (**facturas:C17**); no usarlos como fixture de prueba.

### `GET /numbers-to-letters` (base `/api/`)

| Parámetro | Ubicación | Obligatorio | Default **OA** | Tag | Fuente |
|-----------|-----------|-------------|----------------|-----|--------|
| `number` | query | Sí | Tipo **float** en **OA:1933-1934** | O | OA:1928-1934, PD:92 |
| `money` | query | No | Default **OA:1944** `PESOS`; **PD:93** ejemplifica solo `PESO` | C | OA, PD (**CT5**) |
| `money2` | query | No | Default **OA:1954** `CENTAVOS`; **PD:94** ejemplifica `CENTAVO` (singular) | C | OA, PD (**CT5**) |
| `client_uuid` | query | No | **OA** lo lista; innecesario en público (**CT2**) | C | OA |

| Forma respuesta | Contenido | Tag | Fuente |
|-----------------|-----------|-----|--------|
| **OA** | Cuerpo JSON tipo `string` (texto directo) | C | OA:1974-1977 (**CT5**, **facturas:C16**) |
| **PD** | `{ "letters": "…", "success": true }` | C | PD:121-125 |

El adaptador debe aceptar **ambas** formas.

## Enumeraciones útiles (code DIAN en fila, id en emisión)

Extracto **PMv3**; lista completa en runtime.

| Catálogo | Ejemplos `code` → uso | id Matías (ej.) | Tag | Fuente |
|----------|----------------------|-----------------|-----|--------|
| `/document-type` | `01` FEV, `05` DS, `91` NC | 7, 11, 5 | O | PMv3 (**ST1**) |
| `/taxes` | `01` IVA, `05` ReteIVA | 1, 5 | O | PMv3 (**ST1**) |
| `/payment-means` | `10` Efectivo | 10 | O | PMv3 (**ST1**) |
| `/identity-documents` | `31` NIT, `13` CC | 3, 1 | O | PMv3 (**ST1**) |

## Ejemplos JSON

### 1 — Envoltorio catálogo (taxes, recortado)

```json
{
  "dataRecords": {
    "data": [
      {
        "id": 1,
        "name_taxe": "IVA",
        "description": "Impuesto sobre la Ventas",
        "code": "01",
        "is_retention": 0
      },
      {
        "id": 5,
        "name_taxe": "ReteIVA",
        "description": "Retención sobre el IVA",
        "code": "05",
        "is_retention": 1
      }
    ]
  },
  "success": true
}
```

### 2 — Dígito de verificación

```json
{
  "digit": 8,
  "nit": "900123456-8"
}
```

### 3 — Números a letras (forma **PD**, **PD:121-125**)

```json
{
  "letters": "CINCUENTA Y OCHO MILLONES QUINIENTOS CUARENTA Y SIETE MIL CIENTO VEINTICINCO PESOS M/CTE",
  "success": true
}
```