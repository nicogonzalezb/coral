# Endpoints — factura electrónica de venta (type_document_id 7)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver C9) · Tags y siglas: README.md

Rutas relativas a `https://sandbox-api.matias-api.com/api/ubl2.1` (sandbox) o `{{url}}` (producción).

En **OA** las rutas incluyen `/api/ubl2.1`; aquí se omiten como en la documentación Matías.

## Emisión y numeración

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| POST | `/invoice` | Emitir FEV con `document_number` manual | Body: [payload.md](payload.md). Query: `client_uuid` opcional | 200: `uuid`, `XmlDocumentKey`, `response`; 409/503 con `code` | O | OA, IP |
| POST | `/auto-increment/invoices` | FEV; Matías asigna consecutivo | Como `/invoice` **sin** `document_number`; `resolution_number`, `prefix` si aplica | Como `/invoice` | O | AI, OA |
| PATCH | `/auto-increment/invoices/{uuid}` | Reenviar FEV autoincrement rechazada | `uuid` del envío; body corregido | Como emisión; 404 inexistente; 400 si ya validado (C2) | O | AI, OA |

- **OA** `InvoiceRequest.required` no lista `document_number` ni `operation_type_id`; **BF** los exige en manual (**O** BF, **I** priorizar BF).
- Autoincremento con `document_number` → 422 (**O** AI).
- Sin resolución activa → 404 (**O** AI); sin `prefix` en sandbox → **S2**.

## Consulta y listado

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| GET | `/documents/{uuid}` | Detalle por uuid de envío o del body | `uuid` path | `dataRecord` o `null` (**C3**); 400 uuid mal formado | C | QS, OA |
| GET | `/documents` | Listado/búsqueda | Auth; filtros: ver nota C8 | `dataRecords.data[]` | C | QS, OA |
| GET | `/documents/last` | Último documento válido | `resolution` (+ `prefix` en QS); OA solo `client_uuid` (**C8**) | Último válido | C | QS, OA |
| GET | `/status` | Estado interno Matías + QR | Query: `number` **con prefijo** (ej. `LZT836`, **OA**), `prefix`, `resolution`, … | `document.validation_state`, `document.document_key`, `document.is_valid` | O | QS, OA |
| POST | `/status/document/{trackId}` | Estado en **producción** vía DIAN | `trackId` = CUFE | `response` DIAN, `is_valid` | O | OA, QS |

Parámetros **QS** para `GET /documents` (no todos en **OA**): `order_number`, `query`, `number`, `prefix`, `resolution`, `document_type`, `document_key`, `document_status`, `limit` (máx. 50), `start_date`, `end_date`, `client_uuid` vs **OA** `page`/`per_page` (default 15) — ver **C8**. En `GET /status`, `number` incluye prefijo (distinto de `document_number` en `POST /invoice`).

Endpoints de habilitación (no flujo sandbox estándar): `POST /status/zip/{trackId}`, `POST /status/document/test/{trackId}` (**O** OA).

## Descargas y correo

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| POST | `/documents/pdf/{trackId}` | PDF | `trackId` = CUFE; query `regenerate` 0\|1 (default 0) | **OA:** `pdf.path`, `pdf.outputName`; **QS:** también `pdf.url`, `pdf.data` (**C16**) | C | QS, OA |
| GET | `/documents/xml/{trackId}` | XML firmado | `trackId` | XML / archivo | C | OA, QS (**C4**); plan de pago (403 FREE) |
| POST | `/documents/attached/{trackId}` | Archivos adjuntos | `trackId` | ZIP ApplicationResponse (**QS**) | O | QS, OA |
| POST | `/documents/sendmail/{trackId}` | Reenviar correo adquirente | `trackId`; body JSON obligatorio (**C15**) | Mensaje éxito/error | C | OA, ES |
| POST | `/documents/{uuid}/resend` | Reconstruir y retransmitir | `uuid` envío; sin body | Como emisión; ver nota abajo | O | AI, OA |

| Método | Ruta | Notas | Tag | Fuente |
|--------|------|-------|-----|--------|
| POST | `/documents/sendmail/to` | Correo libre con adjuntos base64 | O | OA, ES |
| GET | `/documents/{uuid}/files` | Archivos por uuid | O | OA |
| DELETE | `/documents/{id}` | Solo no validados; `id` numérico | O | OA, QS |

**`POST /documents/{uuid}/resend`:** reconstruye desde historial; fuerza email+PDF. Si transmite, **CUFE nuevo**; no conserva fecha/hora original ni `health` / `extra_data` (**O** AI). No confundir con PATCH autoincrement.

## Resoluciones DIAN

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| GET | `/resolutions` | Listar resoluciones | Auth; filtros opcionales **DR**; **OA** solo `client_uuid` | **OA:** `{data:[]}`; **DR:** paginado — **C8** | C | DR, OA |
| GET | `/resolutions/{id}` | Detalle por id interno | `id` | Objeto (**DR**) vs array en **OA** — **C8** | C | DR, OA |
| GET | `/numbering-range` | Sincronizar rango DIAN | Auth; QS: `type_id`, `sync`; OA: `client_uuid` | Tres formatos de respuesta — **C8**, **C16**; sandbox 403 `NOT_AVAILABLE_IN_SANDBOX` | C | OA, DR, QS, QK |

`GET /numbering-range` **sincroniza** con la DIAN; no usarlo como lectura ligera. En sandbox registrar con `POST /resolutions` (**O** DR, QK).

`POST /resolutions` (también sandbox pruebas), `PUT /resolutions/{id}` (objeto completo; falta campo → 500), `DELETE /resolutions/{id}`: onboarding producción (**O** DR); no existe `PATCH`.

## Catálogos públicos (sin token)

Patrón: `dataRecords.data[]` con `id`, `code`, `name` (**O** PD).

| Método | Ruta | Uso en FEV | En OA | Tag | Fuente |
|--------|------|------------|-------|-----|--------|
| GET | `/document-type` | Confirmar id 7 (C1, S1) | Sí | C | OA, PD |
| GET | `/operation-type` | `operation_type_id` (1 estándar; no 3 en FEV, **C7**) | Sí | O | BF, OA, RJ |
| GET | `/payment-methods` | `payment_method_id` | Sí | O | OA |
| GET | `/payment-means` | `means_payment_id` | Sí | O | OA |
| GET | `/taxes` | `tax_id` líneas/cabecera | Sí | O | OA |
| GET | `/quantity-units` | `quantity_units_id` | Sí | O | OA |
| GET | `/identity-documents` | `customer.identity_document_id` | Sí | O | OA |
| GET | `/organization-type` | `customer.type_organization_id` | Sí | O | OA |
| GET | `/fiscal-regime` | `customer.tax_level_id` | Sí | O | OA |
| GET | `/accounting-regime` | `customer.tax_regime_id` | Sí | O | OA |
| GET | `/cities` | `customer.city_id` | Sí | O | OA |
| GET | `/countries` | `customer.country_id` | Sí | O | OA |
| GET | `/currencies` | `currency_id` | Sí | O | OA |
| GET | `/type-item-identifications` | `lines.type_item_identifications_id` | Sí | O | OA |
| GET | `/reference-price` | `lines.reference_price_id` | Sí | O | OA |
| GET | `/discount-codes` | Descuentos/cargos | Sí | O | OA |
| GET | `/delivery-conditions` | Exportación INCOTERMS | Sí | O | OA |

Auxiliares públicos (**C10**):

| Método | Ruta | Uso | Tag | Fuente |
|--------|------|-----|-----|--------|
| GET | `/digit-verification?Number=` (alias `/dv/{nit}` en PD) | DV módulo 11 | C | PD, OA |
| GET | `/numbers-to-letters` | Leyenda PDF; query `number`, `money`, `money2`; alias `/numbersToLetters/{numero}` (**PD**) | C | PD, OA (**C16**) |

Rutas contrastadas contra OA; auxiliares pueden colgar de `/api/` sin `/ubl2.1`.