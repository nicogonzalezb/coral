# Endpoints — factura electrónica de venta (type_document_id 7)

Rutas relativas a la base `https://sandbox-api.matias-api.com/api/ubl2.1` (sandbox) o `{{url}}` (producción). [oficial]

**Prefijo OpenAPI:** las rutas en `openapi.json` incluyen `/api/ubl2.1`; en esta tabla se omiten por brevedad (como en la documentación Matías). [oficial]

Leyenda: [oficial] | [inferido] | [verificado en sandbox] | [no documentado]

## Emisión y numeración

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Etiqueta |
|--------|------|-----------|----------------------|-------------------|----------|
| POST | `/invoice` | Emitir FEV con `document_number` manual | Body: ver [payload.md](payload.md). Query opcional: `client_uuid` | HTTP 200: `uuid`, `XmlDocumentKey`, `response.IsValid`, `response.StatusCode`; 409/503 con `code` | [oficial] OpenAPI + `invoices-pos.md` |
| POST | `/auto-increment/invoices` | FEV; Matías asigna consecutivo | Igual que `/invoice` **sin** `document_number`; `resolution_number`, `prefix` (si aplica resolución) | Misma forma que `/invoice`; número asignado en respuesta/mensaje DIAN | [oficial] `autoincrement.md` |
| PATCH | `/auto-increment/invoices/{uuid}` | Reenviar FEV autoincrement rechazada | `uuid` = uuid del **envío**; body corregido (sin nuevo consecutivo) | Como emisión; 404 si envío inexistente; 400 si ya validado | [oficial] OpenAPI + `autoincrement.md` |

Notas:

- En OpenAPI, `InvoiceRequest.required` no lista `document_number` ni `operation_type_id`; la guía de campos los exige en `POST /invoice`. [oficial] OpenAPI vs [oficial] `docs_billing-fields.md` — tratar ambos como obligatorios en manual es [inferido] priorizando `docs_billing-fields.md`.
- Autoincremento: enviar `document_number` → HTTP 422. [oficial]
- Autoincremento sin resolución activa (`resolution_number`/`prefix`) → HTTP 404. [oficial]; sin `prefix` en sandbox → 404 en pruebas piloto [verificado en sandbox].

## Consulta y listado

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Etiqueta |
|--------|------|-----------|-----------|-------------------|----------|
| GET | `/documents/{uuid}` | Detalle por uuid de envío o uuid anti-duplicados del body | `uuid` path | `dataRecord` o `null` (200 si no existe); 400 si uuid mal formado | [oficial] `queries-status.md` |
| GET | `/documents` | Listado/búsqueda | Auth; filtros opcionales: `number`, `prefix`, `resolution`, `document_type`, fechas, `limit` (máx. 50) | `dataRecords.data[]` con `uuid`, `document_number`, `is_valid` | [oficial] |
| GET | `/documents/last` | Último documento válido de una resolución | `resolution` query; `prefix` opcional | `dataRecords.data` con último válido | [oficial] |
| GET | `/status` | Estado **interno** Matías + QR | Al menos un criterio (`number`, `prefix`, `resolution`, `order_number`, …) | `document.validation_state`, `document.document_key`, `is_valid` | [oficial] |
| POST | `/status/document/{trackId}` | Estado en **producción** vía DIAN | `trackId` = CUFE/CUDE | `response` DIAN, `is_valid` | [oficial] OpenAPI + `queries-status.md` |

Endpoints de estado en habilitación (no flujo sandbox estándar): `POST /status/zip/{trackId}`, `POST /status/document/test/{trackId}`. [oficial] Solo mención; detalle fuera del alcance piloto salvo integración habilitación.

| Método | Ruta | En OpenAPI | Etiqueta |
|--------|------|------------|----------|
| POST | `/status/zip/{trackId}` | Sí | [oficial] |
| POST | `/status/document/test/{trackId}` | Sí | [oficial] |

## Descargas y correo

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Etiqueta |
|--------|------|-----------|-----------|-------------------|----------|
| POST | `/documents/pdf/{trackId}` | PDF representación gráfica | `trackId` = CUFE; query `regenerate` 0\|1 | `pdf.url`, `pdf.data` base64 | [oficial] |
| GET | `/documents/xml/{trackId}` | XML firmado | `trackId` | Archivo/XML en respuesta | [oficial] OpenAPI + `queries-status.md` (solo GET; no hay POST) |
| POST | `/documents/attached/{trackId}` | ZIP Attached Document | `trackId` | ZIP ApplicationResponse | [oficial] |
| POST | `/documents/sendmail/{trackId}` | Reenviar correo al adquirente | `trackId` | Mensaje éxito/error | [oficial] |
| POST | `/documents/{uuid}/resend` | Reconstruir y retransmitir desde historial | `uuid` envío; sin body | Misma respuesta que emisión; fuerza email+PDF | [oficial] `autoincrement.md` / `queries-status.md` |

| Método | Ruta | Notas | Etiqueta |
|--------|------|-------|----------|
| POST | `/documents/sendmail/to` | Correo libre con adjuntos base64 | Fuera del flujo mínimo FEV; [oficial] en `email-sending.md`, no listado en tarea piloto como obligatorio |
| GET | `/documents/{uuid}/files` | Archivos por uuid | [oficial] OpenAPI |
| DELETE | `/documents/{id}` | Solo no validados | [oficial] OpenAPI; `id` numérico, no uuid |

## Resoluciones DIAN

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Etiqueta |
|--------|------|-----------|-----------|-------------------|----------|
| GET | `/resolutions` | Listar resoluciones empresa | Auth; filtros `query`, `active`, `page`, `limit` | Paginado con `resolution_number`, `prefix`, `type_document_id`, rangos | [oficial] `dian-resolutions.md` |
| GET | `/resolutions/{id}` | Detalle por id interno | `id` numérico | Objeto resolución | [oficial] |
| GET | `/numbering-range` | Sincronizar rango con DIAN | Auth | `data` rango; en sandbox puede 403 `NOT_AVAILABLE_IN_SANDBOX` | [oficial] OpenAPI |

**Advertencia:** `GET /numbering-range` **sincroniza** con la DIAN (`?type_id=..&sync=1`); no usarlo como lectura ligera. [oficial] `dian-resolutions.md`. En sandbox la consulta directa a la DIAN no está disponible: registrar la resolución con `POST /resolutions`. [oficial] `docs_sandbox_quickstart.md`

Creación/actualización resoluciones (`POST/PATCH/DELETE /resolutions`): [oficial] en `dian-resolutions.md`; necesario en onboarding producción, omitido en detalle aquí (configuración, no cada emisión).

## Catálogos públicos (sin token)

Patrón de respuesta: `dataRecords.data[]` con `id`, `code`, `name`. [oficial] `public-dian.md`

| Método | Ruta | Uso en FEV | En OpenAPI | Etiqueta |
|--------|------|------------|------------|----------|
| GET | `/document-type` | Confirmar `id` 7 para FEV | Sí | [oficial] |
| GET | `/operation-type` | `operation_type_id` (ej. 1 estándar) | Sí | [oficial] |
| GET | `/payment-methods` | Contado/crédito (`payment_method_id`) | Sí | [oficial] |
| GET | `/payment-means` | Medio pago (`means_payment_id`) | Sí | [oficial] |
| GET | `/taxes` | `tax_id` líneas y cabecera | Sí | [oficial] |
| GET | `/quantity-units` | `quantity_units_id` en líneas | Sí | [oficial] |
| GET | `/identity-documents` | `customer.identity_document_id` | Sí | [oficial] |
| GET | `/organization-type` | `customer.type_organization_id` | Sí | [oficial] |
| GET | `/fiscal-regime` | `customer.tax_level_id` | Sí | [oficial] |
| GET | `/accounting-regime` | `customer.tax_regime_id` | Sí | [oficial] |
| GET | `/cities` | `customer.city_id` | Sí | [oficial] |
| GET | `/countries` | `customer.country_id` | Sí | [oficial] |
| GET | `/currencies` | `currency_id` moneda extranjera | Sí | [oficial] |
| GET | `/type-item-identifications` | `lines.type_item_identifications_id` | Sí | [oficial] |
| GET | `/reference-price` | `lines.reference_price_id` | Sí | [oficial] |
| GET | `/discount-codes` | Descuentos/cargos | Sí | [oficial] |
| GET | `/delivery-conditions` | Exportación INCOTERMS | Sí | [oficial] |

Auxiliares públicos:

| Método | Ruta | Uso | Etiqueta |
|--------|------|-----|----------|
| GET | `/digit-verification?Number=` (alias `/dv/{nit}`) | DV módulo 11 | [oficial] `public-dian.md`; en OpenAPI cuelga de `/api/digit-verification`, **sin** `/ubl2.1` (base distinta; confirmar en sandbox) |
| GET | `/numbers-to-letters` | Leyenda PDF | [oficial] `public-dian.md`; en OpenAPI cuelga de `/api/numbers-to-letters`, **sin** `/ubl2.1` |

## Resumen de conteo

- **Endpoints operativos FEV (tabla principal):** 17 rutas listadas (emisión, consulta, descarga, resoluciones, estado producción).
- **Catálogos públicos citados:** 16 (+ 2 auxiliares).
- Rutas contrastadas contra `openapi.json` (auditoría): todas existen, salvo la nota de base distinta de los dos auxiliares.

---

Fuentes: `openapi.json`, `docs/invoices-pos.md`, `docs/queries-status.md`, `docs/autoincrement.md`, `docs/dian-resolutions.md`, `docs/public-dian.md`, `ai/AGENTS.md`.