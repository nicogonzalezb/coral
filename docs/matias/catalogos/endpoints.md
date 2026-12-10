# Endpoints — catálogos públicos y utilidades

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Rutas de catálogos relativas a `https://sandbox-api.matias-api.com/api/ubl2.1` salvo utilidades (base `/api`). Prefijo `/api/ubl2.1` omitido como en la documentación Matías.

**Auth:** ninguna en esta sección (**O** PD). **Respuesta:** ver [payload.md](payload.md); ningún catálogo UBL en **OA** define schema de **200** (solo las 2 utilidades) (**N**).

## Tablas maestras DIAN (documentos y líneas)

| Método | Ruta | Propósito | Query / path | Respuesta esencial | En OA | Tag | Fuente |
|--------|------|-----------|--------------|-------------------|-------|-----|--------|
| GET | `/destination-environment` | Ambiente DIAN destino (producción/pruebas) | `client_uuid` opcional | `data[]`: `id`, `code`, `environment_name`; **PMv3**: `1`/`1` «Producción», `2`/`2` «Pruebas» (coherente con `environment_id`=1 producción en `/software`) | Sí | S | OA, PD, PMv3 (**CT1**; OV **2026-10-02**) |
| GET | `/document-type` | Tipos electrónicos (`type_document_id`) | `client_uuid` opcional | `id`, `code`, `voucher_name`, `cufe_algorithm`, `prefix`, flags | Sí | C | OA, PD, PMv3 (**CT1**) |
| GET | `/operation-type` | `operation_type_id` | `client_uuid` opcional | `id`, `code`, `name` (varios `code` repetidos, **CT8**) | Sí | C | OA, PD, PMv3 |
| GET | `/payment-methods` | Forma de pago (`payment_method_id`) | `client_uuid` opcional | `id`, `code`, `payment_method`, metadatos crédito | Sí | C | OA, PD, PMv3 (**CT1**) |
| GET | `/payment-means` | Medio de pago (`means_payment_id`) | `client_uuid` opcional | `id`, `code`, `payment_method` (nombre del medio) | Sí | C | OA, PD, PMv3 (**CT9**) |
| GET | `/taxes` | Tributos (`tax_id`) | `client_uuid` opcional | `id`, `name_taxe`, `description`, `code`, `is_retention` | Sí | C | OA, PD, PMv3 (**CT1**) |
| GET | `/tax-rates` | Tarifas por tributo | `client_uuid` opcional | no documentado | Sí | N | OA (ausente en **PMv3**) |
| GET | `/quantity-units` | Unidad de medida (`quantity_units_id`) | `client_uuid` opcional | `id`, `name`, `code` | Sí | C | OA, PD, PMv3 (**CT1**) |
| GET | `/type-item-identifications` | Esquema ítem (`type_item_identifications_id`) | `client_uuid` opcional | `id`, `name`, `code`, `code_agency` | Sí | C | OA, PD, PMv3 (**CT1**) |
| GET | `/reference-price` | Precio referencia línea (`reference_price_id`) | `client_uuid` opcional | `id`, `code`, `description`, `active` | Sí | C | OA, PD, PMv3 (**CT1**) |
| GET | `/discount-codes` | Tipo descuento/cargo (`discount_id` / allowance) | `client_uuid` opcional | `id`, `code`, `description`, `active` | Sí | C | OA, PD, PMv3 (**CT1**) |
| GET | `/delivery-conditions` | INCOTERMS exportación | `client_uuid` opcional | `id`, `code`, `name` | Sí | C | OA, PD, PMv3 (**CT1**) |
| GET | `/correction-notes` | Motivos NC/ND (`discrepancy_response`) | `client_uuid` opcional | `id`, `document_id`, `code`, `description`, `document{…}` | Sí | C | OA, PD; detalle [notas](../notas/endpoints.md) (**notas:CN10**) |

## Adquiriente e impuestos (cliente)

| Método | Ruta | Propósito | Query | Respuesta esencial | En OA | Tag | Fuente |
|--------|------|-----------|-------|-------------------|-------|-----|--------|
| GET | `/identity-documents` | `identity_document_id` | `client_uuid` opcional | `id`, `code`, `document_name`, `abbreviation`, `scheme_name` | Sí | C | OA, PD, PMv3 (**CT6**) |
| GET | `/organization-type` | `type_organization_id` | `client_uuid` opcional | `id`, `code`, `description` | Sí | C | OA, PD, PMv3 (**CT1**) |
| GET | `/fiscal-regime` | `tax_level_id` (responsabilidades fiscales) | `client_uuid` opcional | `id`, `code`, `description` | Sí | C | OA, PD, PMv3, BF (**CT13**) |
| GET | `/accounting-regime` | `tax_regime_id` (régimen contable) | `client_uuid` opcional | `id`, `code`, `description`, `active` | Sí | C | OA, PD, PMv3, BF (**CT13**) |
| GET | `/tax-level` | Solo tabla **consorciados** (`shareholders`) en **BF**, no cliente estándar | — | no documentado | no OA | N | BF:1083 (**CT13**) |
| GET | `/tax-regime` | Solo **consorciados** en **BF** (conflicto con mapeo cliente en **CT13**) | — | no documentado | no OA | N | BF:1084 (**CT13**) |

## Ubicación y moneda

| Método | Ruta | Propósito | Query | Respuesta esencial | En OA | Tag | Fuente |
|--------|------|-----------|-------|-------------------|-------|-----|--------|
| GET | `/countries` | `country_id` (ISO α-2 en `abbreviation_A2`) | `client_uuid` opcional | Muchos campos (`country_name`, `id`, …); **PD:51** ~249 países; snapshot **PMv3** devolvió **27** filas (**CT1**) | Sí | C | OA, PD, PMv3 (**CT1**) |
| GET | `/departments` | Departamentos Colombia | `client_uuid` opcional | Petición en **PMv3** sin respuesta guardada (**CT12**) | Sí | N | OA, PD, PMv3 (**CT12**) |
| GET | `/cities` | Municipios; `city_id` en emisión = **id** fila Matías (no código DANE; ver **CT3**) | `department_id` (**OA**); `client_uuid` opcional; **PD:49** / **PMv3** `?code=` (DANE); ejemplo deshabilitado `query=dosquebradas` en **PMv3** | Petición en **PMv3** sin respuesta guardada (**CT12**) | Sí | C | OA, PD, PMv3 (**CT3**, **CT12**) |
| GET | `/currencies` | `currency_id` en documento | `client_uuid` opcional | `id`, `CurrencyISO`, `CurrencyName`, `Money`, `Symbol`, … | Sí | C | OA, PD, PMv3 (**CT7**) |

Monedas con token (`/currency`, `/currency/all`): fuera de alcance; ver **CUR** y [README.md](README.md).

## Utilidades públicas (base `/api`)

| Método | Ruta | Propósito | Parámetros | Respuesta esencial | En OA | Tag | Fuente |
|--------|------|-----------|------------|-------------------|-------|-----|--------|
| GET | `/digit-verification` | DV módulo 11 DIAN | Query `Number` (entero, obligatorio); `client_uuid` opcional | `{ "digit", "nit" }` | Sí | O | OA:1984, PD:128-172 |
| GET | `/dv/{nit}` | Alias documentado | Path `nit` sin DV | Igual que anterior; **PMv3** petición sin respuesta guardada, Bearer heredado | no OA | C | PD:132, PMv3 (**CT4**) |
| GET | `/numbers-to-letters` | Importe en letras (PDF) | Query `number` float obligatorio (**OA:1933-1934**), `money`, `money2` (defaults **OA**); `client_uuid` opcional | **OA:** string plano; **PD:** `{ "letters", "success" }` | Sí | C | OA:1919, PD (**CT5**, **facturas:C16**) |
| GET | `/numbers-to-letters/{n}` | Alias **PMv3** (guión) | Path `n` | Igual que query; **PMv3** petición sin respuesta guardada, Bearer heredado | no OA | C | PMv3 (**CT5**) |
| GET | `/numbersToLetters/{numero}` | Alias **PD:83** (camelCase) | Path `numero` | no documentado en **OA**; ausente en **PMv3** | no OA | C | PD:83 (**CT5**) |

## Solo listados (fuera de alcance coral)

| Método | Ruta | Propósito | En OA | Tag | Fuente |
|--------|------|-----------|-------|-----|--------|
| GET | `/claim-concepts` | Motivos reclamo RADIAN (`claim_code` evento 031) | Sí | O | OA, PMv3 |
| GET | `/health/user-type` | Tipo usuario salud | Sí | O | OA, PD, PMv3 |
| GET | `/health/contracting` | Modalidad contratación salud | Sí | O | OA, PD, PMv3 |
| GET | `/health/coverage` | Plan de beneficios | Sí | N | OA, PD, PMv3 (**CT11**; snapshot **PMv3**: 15 filas `01`–`15`, sin `16`/`17`) |
| GET | `/health/collection-concepts` | Conceptos recaudo SISPRO | Sí | O | OA, PD:61 |
| GET | `/health/invoice-without-contract-justifications` | Factura sin contrato | Sí | O | OA, PMv3 |
| GET | `/health/operation-types` | Operaciones acreditación salud | Sí | O | OA, PMv3 |
| GET | `/ep/adjustment-note-type` | Ajuste nómina | Sí | O | OA, PD:67 |
| GET | `/ep/contract-type` | Tipo contrato nómina | Sí | O | OA, PD:68 |
| GET | `/ep/disability-type` | Discapacidad nómina | Sí | O | OA, PD:69 |
| GET | `/ep/extra-hours` | Horas extra nómina | Sí | O | OA, PD:70 |
| GET | `/ep/payroll-period` | Periodicidad nómina | Sí | O | OA, PD:71 |
| GET | `/ep/worker-type` | Tipo trabajador | Sí | O | OA, PD:72 |
| GET | `/ep/worker-subtype` | Subtipo trabajador | Sí | O | OA, PD:73 |