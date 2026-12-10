# Payloads — recepción y eventos RADIAN

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

## `POST /events/send/{trackId}` — `EventRequest`

| Campo | Tipo | Obligatorio | Reglas | Tag | Fuente |
|-------|------|-------------|--------|-----|--------|
| `code` | string | Sí | Enum `030`\|`031`\|`032`\|`033` | O | OA:EventRequest |
| `claim_code` | string | Solo `031` | Catálogo `GET /claim-concepts` o `01`–`04` | O | OA, ER:843-848 |
| `notes` | string | No | Máx. **200** chars | C | ER:718, OA (**CR16**) |
| `reception_person_uuid` | uuid | No | Persona que firma; default si omitido | O | OA |

### Ejemplo — acuse `030`

```json
{
  "code": "030",
  "notes": "Acuso recibido de factura.",
  "reception_person_uuid": "9b1d2c3e-4f50-4a6b-8c7d-0e1f2a3b4c5d"
}
```

### Ejemplo — reclamo `031`

```json
{
  "code": "031",
  "claim_code": "01",
  "notes": "Reclamo por inconsistencias en el documento."
}
```

### Respuesta típica (envío individual)

```json
{
  "message": "Evento creado con éxito",
  "data": {
    "IsValid": "true"
  },
  "success": true
}
```

`IsValid` como string: ver [facturas/README.md](../facturas/README.md). `data` conserva la respuesta DIAN completa (`XmlDocumentKey`, `StatusCode`, `StatusMessage`, `XmlBase64Bytes`, `ErrorMessage`) en aceptación y en rechazo `200` de `030`–`033` (**O** ER:728). Evaluar `data.ToleratedDuplicate === true` **antes** que `data.IsValid == "false"` (**O** ER:728). Tratar rechazo vía `data`/`events[].document_status`; no asumir `IsValid` booleano JSON false (**I**).

## `POST /events/tacit-acceptance/{trackId}` — evento `034`

| Campo | Tipo | Obligatorio | Reglas | Tag | Fuente |
|-------|------|-------------|--------|-----|--------|
| `goods_receipt_id` | string | No | Respaldo evento `032` (autodetecta DIAN) | O | OA, ER:1061 |
| `goods_receipt_cude` | string | No | CUDE del `032` | O | ER:1062 |
| `goods_receipt_date` | date-time | No | Solo **sandbox** | O | OA, ER:1063 |
| `mandate_name` | string | No | Obligatorio si envías `mandate_dni` (mandato, no endoso) | O | ER:1064-1065 |
| `mandate_dni` | string | No | Obligatorio si envías `mandate_name` | O | ER |
| `notes` | string | No | Nota juramentada; si omites, literal FEV v1.9 §6.5.5.7 | O | ER:1066 |

Body vacío `{}` válido (**O** ER:1074).

### Ejemplo — `034` mínimo

```json
{}
```

### Respuesta `200` — campos principales

| Campo | Uso | Tag | Fuente |
|-------|-----|-----|--------|
| `event_number` | Numeración del ApplicationResponse | O | ER:1094, OA |
| `cude` | CUDE del evento (persistir algoritmo; **S** **SR5**, **O** GL:121) | O / S | ER:1094, OA |
| `zip_path` | Ruta del ZIP del evento; nullable | O | OA:8081-8084 |
| `note` | Literal juramentado en el XML | O | OA:8086-8088 |
| `data` | Respuesta DIAN completa (`SendEventUpdateStatusResult`) | O | ER:1094, OA:8090-8092 |

## `POST /events/send-bulk` — solo `030`

| Campo | Tipo | Obligatorio | Reglas | Tag | Fuente |
|-------|------|-------------|--------|-----|--------|
| `document_ids` | int[] | Sí | 1–50 ids de `GET /document-receptions`; dedup | O | ER:1108 |
| `code` | string | Sí | Solo `"030"` | O | ER:1109 |
| `reception_person_uuid` | uuid | No | Firma del lote | O | ER:1110 |
| `client_uuid` | string | No | También en query | O | ER:1111 |

### Ejemplo

```json
{
  "document_ids": [42, 43],
  "code": "030",
  "reception_person_uuid": "9b1d2c3e-4f50-4a6b-8c7d-0e1f2a3b4c5d"
}
```

### Respuesta `200` — `summary` y `results[]`

`summary`: contadores `requested`, `queued`, `already_exists`, `not_applicable`, `not_found`, `error` (**O** ER:1161-1167).

Cada ítem de `results[]`: `document_id`, `folio`, `status`, `message`, `event_id`, `document_status`. `folio`, `event_id` y `document_status` pueden ser `null` (**O** ER:1209).

| `status` | Significado | Tag | Fuente |
|----------|-------------|-----|--------|
| `queued` | Encolado (`document_status` → `PROCESSING`) | O | ER:1201-1207 |
| `already_exists` | `030` aceptado o en envío (concurrencia; no es HTTP 409) | O | ER:1116, 1204 |
| `not_applicable` | Contado, nota, import fallida, sin plan, etc. | O | ER |
| `not_found` | Recepción ajena/inexistente | O | ER |
| `error` | Fallo al encolar | O | ER |

## Importación

### `POST /events/import-track-id`

| Campo | Tipo | Obligatorio | Reglas | Tag | Fuente |
|-------|------|-------------|--------|-----|--------|
| `trackId` | string | Sí | 10–255 caracteres | O | ER:254 |
| `reception_person_uuid` | uuid | No | — | O | ER:255 |
| `reception_person` | object | No | Si va, ignora uuid; ver tabla abajo | O | ER:256 |

### Objeto `reception_person` (import / Excel)

| Campo | Tipo | Obligatorio | Reglas | Tag | Fuente |
|-------|------|-------------|--------|-----|--------|
| `identity_document_id` | int | Sí | Catálogo `GET /identity-documents` | O | ER:129 |
| `dni` | string | Sí | máx. 20 | O | ER:130 |
| `dv` | string | No | máx. 2 | O | ER:131 |
| `first_name` | string | Sí | máx. 60 | O | ER:132 |
| `last_name` | string | Sí | máx. 60 | O | ER:133 |
| `job_title` | string | No | máx. 100 | O | ER:134 |
| `department` | string | No | máx. 100 | O | ER:135 |

### `POST /events/import-excel`

Igual `reception_person*` + `document_base64` (obligatorio, máx. 5 MB decodificado, máx. 500 filas) + `expected_receiver_nit` opcional (**C** **CR2**; **O** ER:114, 118-123).

### `POST /events/import-bulk-keys` (no OA)

| Campo | Tipo | Obligatorio | Reglas | Tag | Fuente |
|-------|------|-------------|--------|-----|--------|
| `document_keys` | string[] | Sí | 1–5000 claves; normaliza minúsculas | O | ER:337 |
| `expected_receiver_nit` | string | No | Si no coincide → `422 RECEIVER_NIT_MISMATCH` | O | ER:338 |
| `reception_person_uuid` | uuid | No | Persona para eventos automáticos del lote | O | ER:339 |
| `reception_person` | object | No | Si va, ignora uuid; mismos campos que import Excel | O | ER:340 |

## Recepción — campos de estado

| Campo | Valores | Tag | Fuente |
|-------|---------|-----|--------|
| `import_status` | `PENDING`, `PROCESSING`, `COMPLETED`, `SKIPPED`, `FAILED` | O | ER:430 |
| `document_origin` | `IMPORTED`, `RECEIVED` | O | ER:431 |
| `status_reason` | `null` si admite eventos; si no, texto fijo (contado, nota, …) | O | ER:432-444 |
| `events[].document_status` | `PENDING`, `PROCESSING`, `ACCEPTED`, `REJECTED`, `CANCELLED`, `UNKNOWN` | O | ER:448, 491 |

## `GET /events/document-receptions/{documentId}` — forma de respuesta

Envoltorio paginado `dataRecords`: recepción en `dataRecords.data[0]` (aunque haya un solo registro) (**O** ER:463-498). `total` de la factura llega como **string** decimal (parsear con `rust_decimal::Decimal`, no `f64`) (**O** ER:471-472). `issue_date` en este endpoint: `DD-MM-YYYY` (**O** ER:471); divergencia con buzón y OA en **CR17**.

Cada `events[]`: `id`, `type_event_id` (int; catálogo de valores **N** en fuentes), `event_number`, `date_event`, `description`, `document_status`, `send_mail` (**O** ER:484-493).

## `GET /events/mailbox/quota` — respuesta `200`

| Campo | Tipo / notas | Tag | Fuente |
|-------|----------------|-----|--------|
| `used`, `limit`, `remaining`, `percent`, `message` | Nullable (`Option` en Rust); `null` en plan ilimitado o sub-cuenta con `shared_pool` (solo % y nivel) | O | ER:1747-1764 |
| `percent` | `used×100/limit`, 2 decimales, **sin tope** (puede >100); `100` si `limit=0`; `null` si ilimitado; usar `Decimal` | O | ER:1748 |
| `level` | `OK`, `WARNING`, `CRITICAL`, `EXHAUSTED`, `UNLIMITED` | O | ER:1750 |
| `unlimited`, `shared_pool`, `exhausted`, `upgrade_route` | Según plan y tenant | O | ER:1747-1753 |

## `PUT /events/reception-people/mode`

```json
{
  "send_events": false,
  "client_uuid": "550e8400-e29b-41d4-a716-446655440000"
}
```

`client_uuid` en body es opcional (**O** ER:2344).

## `POST /events/reception-people` (crear)

```json
{
  "identity_document_id": 1,
  "dni": "900000001",
  "first_name": "Nombre",
  "last_name": "Apellido",
  "email": "correo@example.com",
  "job_title": "Cargo",
  "department": "Area"
}
```

En **POST** y **PUT**: mismos campos prohibidos y límites (**O** ER:2137). No enviar `is_default`, `send_events` → `422` con endpoint correcto; `email_reception` y `company_id` → `422` (los asigna servidor/token) (**O** ER:2034-2036). `uuid` e `id` se **ignoran** (no devuelven `422`).

## Export ZIP async (no OA) — respuesta 202

```json
{
  "success": true,
  "async": true,
  "export_id": "550e8400-e29b-41d4-a716-446655440000",
  "status": "PENDING",
  "documents": 240,
  "message": "La selección tiene 240 documentos: el archivo ZIP se generará en segundo plano. Consulte su estado para obtener el enlace de descarga."
}
```

## Identificadores en rutas

| Nombre en docs | Valor real | Tag | Fuente |
|----------------|------------|-----|--------|
| `{trackId}` en `/send` | CUFE o CUDE de la **factura recibida** | O | ER:716 |
| `{trackId}` en `/send/mail` | **Id numérico del evento** (**CR3**) | O | ER:1232, 1240, OA:7803 |
| `{documentId}` / `{id}` recepción | Campo `id` de listado recepciones | O | ER:454, 1405 |
| `{id}` en `/cancel` | Campo `events[].id` | O | ER:1313 |

## Persona de recepción — límites al crear o editar

| Campo | Límite | Tag | Fuente |
|-------|--------|-----|--------|
| `identity_document_id` | int obligatorio al crear; catálogo `GET /identity-documents` (**CR23**) | O | ER:2025 |
| `dni` | máx. 20 | O | ER:2026-2027 |
| `dv` | string máx. 2 | O | ER:2027 |
| `first_name` / `last_name` | máx. 60 | O | ER:2028-2029 |
| `email` | formato email, máx. 100 | O | ER:2030 |
| `job_title` / `department` | máx. 100 | O | ER:2031-2032 |