# Endpoints — envío masivo (Bulk)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Rutas relativas a `https://sandbox-api.matias-api.com/api/ubl2.1` (sandbox) o `{{url}}` (producción). Prefijo `/api/ubl2.1` omitido como en la documentación Matías.

Auth, cabeceras, `client_uuid` y **402** en GET: [README.md](README.md). Consulta de documentos emitidos (`GET /documents/{uuid}`, `GET /status`, descargas): [facturas/endpoints.md](../facturas/endpoints.md).

## Rutas bulk (todas en OA)

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| POST | `/bulk/documents` | Crear lote asíncrono | Body [payload.md](payload.md); headers `Authorization`, `Content-Type`, `Accept`; `Idempotency-Key` (**I** obligatorio en coral); `client_uuid` query opcional | **201**: `batch_id`, `status`, `items[]` (`index`, `item_id`, `QUEUED`); replay idempotente mismo **201** | O | OA:260, OA:269, BD:109, BD:761 |
| GET | `/bulk/documents` | Listar lotes de la empresa | `Authorization`; query `page`, `per_page` (1–100, default 15), `status` (`PENDING`…`FAILED`), `client_uuid` | **200**: paginación Laravel; `data[]` sin `items` ni `batch_id` (id = `uuid`) | O | OA:161, BD:513 |
| GET | `/bulk/documents/{batchId}` | Estado del lote + todos los items | `batchId` UUID; `client_uuid` opcional | **200**: lote + `items[]` ordenados por `index`; **404** lote inexistente/purgado/otra empresa (`message` solo). Tras purga del lote, consultar documentos por `document_uuid` o búsqueda número+prefijo ([consultas-numeracion](../consultas-numeracion/README.md)) | O | OA:535, BD:333, BD:1097 |
| GET | `/bulk/documents/{batchId}/items` | Items paginados y filtrados | `batchId`; query `status`, `kind`, `page`, `per_page` (1–200, default 50), `client_uuid` | **200**: `data[]` con mismos campos que `items[]` del GET lote | O | OA:588, BD:434 |

- **Cancelación de lote:** no documentada (**N**). Solo `stop_on_error` → items `CANCELLED` ([README.md](README.md)).
- **OA** no declara schema de respuesta completo en GET listado (solo `current_page`, `data`, `per_page`, `total`, `last_page`, `next_page_url`); campos extra (`links`, `path`, …) vienen de **BD/BE** (**I** desde ejemplos oficiales).
- Path param **OA** `batchId`; docs usan `batch_id` como valor UUID intercambiable con `batch_id`/`uuid` en respuesta (**O** BD:324).

## Parámetros de consulta (detalle)

| Ruta | Parámetro | Valores / default | Tag | Fuente |
|------|-----------|-------------------|-----|--------|
| `GET /bulk/documents` | `status` | `PENDING`, `PROCESSING`, `COMPLETED`, `PARTIAL`, `FAILED` | O | OA:176, BD:525 |
| `GET /bulk/documents` | `per_page` | 1–100, default 15 | O | OA:193, BD:526 |
| `GET /bulk/documents/{batchId}/items` | `status` | `QUEUED`, `PROCESSING`, `SUCCESS`, `FAILED`, `REJECTED_BY_DIAN`, `POSSIBLY_SENT`, `CANCELLED` | O | OA:614, BD:446 |
| `GET /bulk/documents/{batchId}/items` | `kind` | `invoice`, `credit_note`, `debit_note`, `support_document`, `adjustment_note`, `pos_document` | O | OA:632, BD:447 |

## Códigos HTTP por ruta (resumen)

| Ruta | Éxito | Errores documentados | Tag | Fuente |
|------|-------|----------------------|-----|--------|
| POST `/bulk/documents` | 201 | 402, 409, 413, 422, 429, **500** (`client_uuid` inválido, **CBK6**) | O | OA:343, BD:803, BD:58 |
| GET `/bulk/documents` | 200 | 402 | O | BD:48–49, **CBK11** |
| GET `/bulk/documents/{batchId}` | 200 | 402, 404 | O | BD:428, OA:577, **CBK11** |
| GET `/bulk/documents/{batchId}/items` | 200 | 402, 404 | I | BD (mismo patrón que show), **CBK11** |

Tabla HTTP genérica y redirección sin `Accept`: [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md).

## Relación con webhooks

| Evento | Cuándo | Siguiente paso | Tag | Fuente |
|--------|--------|----------------|-----|--------|
| `bulk.batch.completed` | Todos los items en estado terminal | `GET /bulk/documents/{batchId}`; no hay payload por documento en el webhook | O | BD:970, [webhooks/payload.md](../webhooks/payload.md) |

Suscripción: evento válido aunque no figure en `GET /webhooks/events` (**webhooks:CWH3**).