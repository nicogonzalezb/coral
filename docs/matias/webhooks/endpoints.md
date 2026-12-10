# Endpoints — webhooks salientes

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Rutas relativas a `https://sandbox-api.matias-api.com/api/ubl2.1` (sandbox) o `{{url}}` en producción (**O** WH:24-25). Prefijo `/api/ubl2.1` omitido como en la documentación Matías.

Autenticación y `client_uuid`: [README.md](README.md). Respuestas de gestión suelen usar `success`, `message` (opcional) y `dataRecords` (**O** WH; forma exacta vs **OA** → **CWH1**–**CWH13**).

## Catálogo y CRUD

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| GET | `/webhooks/events` | Eventos suscribibles por categoría | Query: `client_uuid` opcional | 200: `dataRecords.data` con claves `documents`, `emails`, `payments`, `memberships` (arrays `{value,label}`). **OA:3334-3428** solo declara 200/401 (sin 403 explícito) | C | OA:3313, WH:41-73, PMv3 (**CWH2**, **CWH3**) |
| GET | `/webhooks` | Listar webhooks de la empresa | Query: `client_uuid` opcional | 200: array en `dataRecords.data`, `total`; por ítem: `id`, `name`, `url`, `events`, `is_active`, `last_triggered_at`, `created_at`, `stats`, `recent_deliveries` (máx. 5) | C | OA:3094, WH:116-169, PMv3 (**CWH1**, **CWH9**) |
| POST | `/webhooks` | Crear webhook y secret HMAC | Body: `name`, `url`, `events` (≥1); opcional `headers`, `is_active` (default `true`). Query: `client_uuid` opcional | 201: `dataRecords.data` con `id`, `secret`, `events`, `is_active`, `created_at` (sin `headers`/`last_triggered_at` en ejemplo **WH**) | C | OA:3177, WH:226-323, PMv3 (**CWH9**) |
| GET | `/webhooks/{id}` | Detalle incl. `secret` y `headers` | Path: `id` entero; `client_uuid` opcional | 200: objeto webhook + `stats`; 404 `Webhook no encontrado.` | C | OA:3436, WH:171-224 (**CWH1**) |
| PUT | `/webhooks/{id}` | Actualizar configuración | Path: `id`; query `client_uuid` opcional. Body: mismos campos que POST, todos opcionales (parcial en `name`, `url`, `events`, `is_active`) | 200: `id`, `name`, `url`, `events`, `is_active` en **WH** (sin `secret`/`headers` en respuesta); 404; 422 | C | OA:3547, WH:329-376, PMv3 (**CWH4**, **CWH9**) |
| DELETE | `/webhooks/{id}` | Borrar webhook e historial de entregas | Path: `id`; `client_uuid` opcional | 200: `success`, `message`; 404 | O | OA:3664, WH:378-398 |

- **Path `{id}`:** **OA** usa `id`; la guía **WH** escribe `{webhook_id}` (mismo significado).
- **Listado vs detalle:** **WH** afirma que el listado **no** devuelve `secret` ni `headers`; incluye `stats` y `recent_deliveries` (máx. 5, última primero, forma `{id, event_type, status, delivered_at}`). `GET /webhooks/{id}` **no** trae `recent_deliveries` (**O** WH:150-157, 187-210). `last_triggered_at` es `null` sin entrega exitosa previa (**O** WH:168). (**CWH9**)
- **PUT `headers`:** si el body **omite** `headers`, los headers personalizados previos **se borran** (**O** WH:346-348); **OA** no lo documenta (**CWH4**).

## Prueba, entregas y secret

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| POST | `/webhooks/{id}/test` | Envío inmediato de evento `webhook.test` (**CWH10** en payload) | Path: `id`; sin body; `client_uuid` opcional; funciona con webhook inactivo (**O** WH:408) | 200 si 2xx: `dataRecords.data` con `delivery_id`, `status_code`, `response`, `delivered_at`; 424 si ∉2xx, conexión, timeout o webhook inactivo — `dataRecords.data` en **WH** (`status_code` `null` y `response` con error de conexión si aplica); 404 webhook | C | OA:3732, WH:401-463, PMv3 (**CWH6**) |
| GET | `/webhooks/{id}/deliveries` | Historial paginado de entregas | Path: `id`; query `page` (default 1); `client_uuid` opcional; sin filtros `status`/`event_type` documentados | 200: más reciente primero; `data[]` con `id`, `webhook_id`, `event_type`, `payload`, `signature` (último intento), `status`, `http_status`, `response_body` (respuesta del receptor o mensaje de error de conexión), `retry_count`, `delivered_at`, `next_retry_at`; paginación 15 | C | OA:3979, WH:465-528, PMv3 (**CWH8**) |
| POST | `/webhooks/{id}/deliveries/{deliveryId}/retry` | Reintento manual inmediato del payload original | Path: `id`, `deliveryId`; sin body; `client_uuid` opcional (**WH** no restringe a `pending`/`failed`; **OA** sí — **CWH13**) | 200 si 2xx; 424 si falla, conexión/timeout o webhook inactivo (no envía); 404 webhook o entrega; cuerpo 424 con o sin `dataRecords.data` (**CWH13**) | C | OA:3850, WH:530-594, PMv3 |
| POST | `/webhooks/{id}/regenerate-secret` | Nuevo `whsec_…`; invalida el anterior al instante | Path: `id`; `client_uuid` opcional | 200: nuevo secret; 404 | C | OA:4131, WH:596-628, PMv3 (**CWH5**) |

- **Entrega en historial:** campos documentados en **WH** y **PMv3** incluyen `webhook_id`, `event_type`, `payload`, `signature`, `status`, `http_status`, `response_body`, `retry_count`, `delivered_at`, `next_retry_at` (**CWH8**: **OA** `WebhookDelivery` omite `webhook_id` y `signature`).
- **Reintento manual:** recalcula firma y headers con el secret **vigente**; añade `X-Webhook-Retry-Count`; si ya agotó 6 reintentos automáticos, reinicia contador (**O** WH:537, 844; **CWH13**).
- **POST test / retry:** HTTP **424** = fallo de entrega (receptor ∉2xx, conexión, timeout o webhook inactivo), no error de autenticación del API Matías (**O** WH:446, 565-567; OA:3819, 3951).
- **Headers personalizados:** no usar `X-Webhook-Retry-Count` como header propio; Matías lo envía en reintentos aunque no figure entre los 6 reservados de validación 422 (**O** WH:254, 748).

## HTTP comunes (gestión)

| Código | Cuándo | Tag | Fuente |
|--------|--------|-----|--------|
| 401 | Sin token o token inválido | O | OA |
| 403 | `Usuario no tiene empresa asociada` | O | OA:3150 |
| 404 | Webhook o entrega inexistente / otra empresa | O | WH:215-224, 585-594 |
| 422 | Validación (`URL inválida`, evento inválido, headers reservados, …) | C | WH:244-257, OA:3285 (**CWH7**) |

Validación detallada y reintentos del **lado emisor** (Matías): [errores-y-reintentos.md](errores-y-reintentos.md).

## Conciliación con polling

No son rutas de webhooks; se usan cuando el evento no llegó o no es fiable:

| Método | Ruta | Uso con webhooks | Tag | Fuente |
|--------|------|------------------|-----|--------|
| GET | `/status` | Estado interno por número con prefijo | O | QS, [consultas-numeracion/endpoints.md](../consultas-numeracion/endpoints.md) |
| POST | `/status/document/{trackId}` | Estado DIAN por CUFE/CUDE; al validar por aquí **no** se emite `document.accepted` (**O** WH:691); puede llegar en otros escenarios (**CWH11**) | O | WH:688-692, QS |

Emisión con incertidumbre (`ALREADY_PROCESSED_NOT_CONFIRMED`, 409/503/500): [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md) antes de confiar solo en webhooks.

## Receptor HTTP (integración coral)

| Tema | Detalle | Tag | Fuente |
|------|---------|-----|--------|
| Ruta entrante | `POST /webhooks/matias` (sin `Authorization: Bearer <JWT>` del **backend coral**; autenticación solo por firma HMAC) | I | coral |
| Inbox durable | Tras verificar firma: persistir `company_id`, `event`, `payload` (`jsonb`), `signature_valid`, `received_at`, `processed_at` **antes** de HTTP 2xx | I | coral |
| Autenticación gestión vs receptor | `Authorization: Bearer` aplica a `{{url}}/webhooks` de gestión (**O** WH:25); no al `POST` entrante del proveedor | O / I | WH:755-761; coral |