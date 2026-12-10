# Endpoints — eventos RADIAN y recepción (`/events/*`)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Rutas relativas a `https://sandbox-api.matias-api.com/api/ubl2.1`. Query `client_uuid` opcional en casi todas (Casa de Software), salvo donde se indique.

Límites `reception-heavy`: **20 req/min** por empresa → `429` `RATE_LIMITED` + `Retry-After` (**O** ER:242, 331, 643). Afecta import Excel, import-bulk-keys, export-zip (**no OA** en bulk/export, **CR7**).

## Importación y encolamiento

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| POST | `/events/import-excel` | Importar lote desde Excel DIAN (base64) | `document_base64`; opc. `expected_receiver_nit`, `reception_person_uuid`, `reception_person` | 200: `total_rows`, `queued`, `skipped`, `cash`, `skipped_details`, `errors` | C | OA, ER:112-244 (**CR2**) |
| POST | `/events/import-track-id` | Importar un CUFE/CUDE | `trackId` (10–255 chars); opc. persona recepción | 200: `id` numérico recepción, mensaje encolado | C | OA, ER:246-327 (**CR19**) |
| POST | `/events/{trackId}/import` | Igual ruta alternativa | **ER:** `trackId` también en body (**CR6**); si path y body difieren, prevalece el de la URL (**O** ER:259); OA no declara body | Igual | C | OA, ER:258-260 |
| POST | `/events/import-bulk-keys` | Hasta 5000 CUFE/CUDE | `document_keys` (1–5000); opc. NIT esperado, persona | 200: **no verificable** (ER:329-340 no documenta cuerpo de respuesta); schema **no OA** | C | ER:329-340 (**CR7**) |

- Multipart en import Excel → `422` (solo JSON base64) (**O** ER:137-138).
- `POST /events/import-bulk-keys`: claves no hex 96 chars → omitidas `INVALID_DOCUMENT_KEY` sin fallar lote (**O** ER:337).

## Consultas de recepciones y DIAN

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| GET | `/events/document-receptions` | Listar recepciones | Requerido: ninguno; filtros opc. `trackId`, `query`, `startDate`, `endDate`, `limit` (≤50, default 20), `client_uuid` | 200: paginador + filas con `import_status`, `status_reason`, `people` | C | OA, ER:351-444 (**CR1**) |
| GET | `/events/document-receptions/{documentId}` | Detalle + `events[]` | `documentId` int | 200: recepción y `events` (`id`, `document_status`, …) | C | OA, ER:446-500 (**CR4**) |
| GET | `/events/status/{trackId}` | Eventos en DIAN (`GetStatusEvent`) | CUFE/CUDE en path | 200: `message`, `ResponseDian`, `success` | O | OA, ER:663-703 |
| GET | `/events/document-receptions/{documentId}/files` | Archivos custodiados (buzón) | `documentId` | 200: `type_document` `INBOUND_EMAIL_RAW`\|`XML`\|`ZIP`\|`ATTACHED_DOC` (**CR14**) o vacío si import sin buzón | C | OA, ER:503-577 (**CR14**) |
| GET | `/events/document-receptions/{documentId}/files/{fileManagerId}/download` | Binario archivo | IDs de `/files` | 200 binario; `403` plan en JSON | O | OA, ER:579-638 |
| POST | `/events/document-receptions/export-zip` | ZIP XML/PDF filtrados | body: **no verificable**; **no OA** | ≤100: binario; >100: `202` + `export_id` | C | ER:641-657 (**CR7**) |
| GET | `/events/document-receptions/export-zip/{exportId}` | Estado export async | `exportId` UUID; **no OA** | 200 enlace 30 min o `404` | C | ER:659-661 (**CR7**) |
| DELETE | `/events/document-receptions/{id}` | Eliminar recepción | `id` recepción | 200; no si eventos `ACCEPTED`/`PROCESSING` | C | OA, ER:1399-1453 (**CR21**) |

- `startDate`/`endDate` en `/document-receptions`: fecha de **registro en la plataforma**; `endDate` **no** incluye el mismo día (**O** ER:359-360). En `/mailbox`, `endDate` **sí** incluye todo el día (**O** ER:1538): asimetría al sincronizar ventanas de fechas.
- Orden: por fecha de **emisión**, más reciente primero (**O** ER:364).
- `trackId` en query ignora `query`, fechas (**O** ER:357).
- Detalle: `documentId` inexistente → **200** con `data` vacío (**O** ER:456, **CR4**); `/files` no encontrado → **404** (**O** ER:570-576).

## Envío de eventos (adquiriente y emisor)

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| POST | `/events/send/{trackId}` | Eventos `030`–`033` | Body `code`; `claim_code` si `031`; opc. `notes`, `reception_person_uuid` | 200: `message`, `data` (DIAN) | O | OA, ER:712-1041 |
| POST | `/events/tacit-acceptance/{trackId}` | Evento `034` (emisor) | Body opcional (mandato, respaldos `032`, `notes`) | 200: `event_number`, `cude`, `zip_path`, `note`, `data` | O | OA, ER:1045-1094 |
| POST | `/events/send-bulk` | Acuse `030` masivo (async) | `document_ids` (1–50), `code`=`"030"` | 200: `summary`, `results[]` | O | OA, ER:1100-1226 |
| POST | `/events/{id}/cancel` | Cancelar evento `PENDING` | `id` evento numérico | 200: `document_status` `CANCELLED` | O | OA, ER:1290-1393 |
| POST | `/events/send/mail/{trackId}` | Reenviar correo de notificación | Path = **id evento** (no CUFE), máx. 4 envíos | 200 | C | OA, ER:1232-1284 (**CR3**, **CR13**) |

## Buzón de recepción

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| GET | `/events/mailbox` | Bandeja de correos | Requerido: ninguno; filtros opc. `status`, `query`, `startDate`, `endDate`, `archived` (def. `false`), `limit` (≤50, def. 20), `client_uuid` | 200: `dataRecords` paginado | O | OA, ER:1527-1630 |
| GET | `/events/mailbox/{id}` | Detalle correo + `files` | id correo | 200 o `404` | C | OA, ER:1767-1853 (**CR22**) |
| GET | `/events/mailbox/address` | Dirección del buzón | — | 200: `address` o mensaje sin buzón | O | OA, ER:1632-1694 |
| GET | `/events/mailbox/quota` | Cupo recepción | — | 200: `used`, `limit`, `level`, … | O | OA, ER:1696-1765 |
| POST | `/events/mailbox/{id}/retry` | Reintentar correo `FAILED` o retenido | id correo | 202 → `PENDING` | O | OA, ER:1855-1914 |

### Buzón: reglas de procesamiento

| Tema | Regla | Tag | Fuente |
|------|-------|-----|--------|
| Adjuntos | ZIP y XML sueltos (sin PDF suelto en ZIP); máx. **10** documentos por correo; cada ZIP = un documento | O | ER:1469, 1479 |
| Cupo | Solo CUFE **nuevo** consume cupo; reutilización no cobra ni duplica eventos | O | ER:1471-1472 |
| NIT adquiriente | Verificado al procesar; formato tolerante (DV, ceros) | O | ER:1514 |
| Numeración eventos | Solo factura a crédito en modo automático a la que aún le faltan eventos `030`/`032`/`033` | O | ER:1473 |
| Retención | Correos **30 días** desde llegada | O | ER:1474 |
| `status` correo | `PROCESSED`, `PENDING`, `IGNORED`, `FAILED` (+ `reason_code` p. ej. `PLAN_EXPIRED`) | O | ER:1506-1519 |
| Retenidos plan | `IGNORED` + `PLAN_EXPIRED`; reproceso al renovar plan (≤30 días) | O | ER:1521-1525 |

## Personas de recepción y modo

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| GET | `/events/reception-people` | Listar + `send_events` | — | 200: `dataRecord` con `people[]` | O | OA, ER:1959-2016 |
| POST | `/events/reception-people` | Crear persona | `identity_document_id`, `dni`, `first_name`, `last_name` | 201: `dataRecord` persona | O | OA, ER:2019-2133 |
| PUT | `/events/reception-people/{uuid}` | Editar (parcial) | Campos opcionales válidos | 200 | O | OA, ER:2135-2214 |
| DELETE | `/events/reception-people/{uuid}` | Eliminar | `uuid` | 200: estado empresa; `409` si era default con otras | O | OA, ER:2216-2275 |
| POST | `/events/reception-people/{uuid}/default` | Marcar default | — | 200 | O | OA, ER:2277-2333 |
| PUT | `/events/reception-people/mode` | `send_events` true/false | `send_events` boolean | 200; `409` sin personas; `422` si falta o no es booleano | O | OA, ER:2335-2403 |

- Primera persona: default y asigna buzón (**O** ER:1923-1924, 2040-2041). Si la empresa **ya tuvo** personas y las eliminó, la nueva primera persona **recupera el modo anterior** (`send_events`): si era automático, vuelven `030`/`032`/`033`, consumen plan y bloquean `031` (**O** ER:2041, 2227).
- Eliminar última persona: conserva buzón; importación/envío exigen persona nueva (**O** ER:2226-2227). Al registrar la siguiente, recupera buzón y modo (**O** ER:2227).

CRUD genérico `tbPrefix=T005`: escrituras → `403`; lectura permitida con plan vigente (**O** ER:1928-1930). Usar solo rutas `/events/reception-people/*`.

## Catálogo auxiliar (reclamo `031`)

| Método | Ruta | Propósito | Auth | Respuesta | Tag | Fuente |
|--------|------|------|------|-----------|-----|--------|
| GET | `/claim-concepts` | Motivos de reclamo actualizados | OA sin `security`; ER/PMv3 sin auth explícito (**CR11**) | 200 patrón catálogo `dataRecords` | C | OA, ER:850-857, PMv3 |

Valores fijos documentados además del catálogo: `01`–`04` (**O** ER:843-848, OA:EventRequest).

## Rutas fuera de OpenAPI

| Método | Ruta | Tag | Fuente |
|--------|------|-----|--------|
| POST | `/events/import-bulk-keys` | C | ER:329 (**CR7**) |
| POST | `/events/document-receptions/export-zip` | C | ER:641 (**CR7**) |
| GET | `/events/document-receptions/export-zip/{exportId}` | C | ER:659 (**CR7**) |