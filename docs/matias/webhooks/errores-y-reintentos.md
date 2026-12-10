# Errores, reintentos e idempotencia — webhooks

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Alcance: validación al **registrar** webhooks, política de **entrega** HTTP al receptor, reintentos **automáticos y manuales**, e **idempotencia del lado coral** (receptor). No repite la tabla HTTP genérica ni reglas de emisión DIAN: [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md).

## Regla de oro (receptor coral)

| Principio | Detalle | Tag | Fuente |
|-----------|---------|-----|--------|
| Responder pronto | 2xx en ideal &lt; 5 s; timeout de Matías **30 s** por intento | O | WH:828, 852 |
| Verificar antes de procesar | HMAC sobre cuerpo **crudo**; verificar **origen**; rechazar con 401 si firma inválida (patrón en ejemplos Matías) | O / I | WH:790, 809; coral |
| Idempotencia | Mismo `id` / `X-Webhook-Id` en reintentos; correlación **empresa–conexión–documento**; deduplicar obligatoriamente por **identidad externa y origen** (no solo `id` del sobre) | O / I | WH:671-672, 855; coral |
| Async | Persistir en inbox durable **antes** del 2xx; procesar en worker sin superar el timeout de Matías (~30 s por intento) | I / O | coral; WH:852, 828 |
| Secret | No loguear `secret` ni `X-Webhook-Signature` completos | I | coral |

## Validación al crear/actualizar (HTTP 422)

Mensajes en `{"success": false, "message": "…"}` salvo errores de schema con `errors` por campo (**O** WH:257).

| Mensaje (o similar) | Causa | Tag | Fuente |
|---------------------|-------|-----|--------|
| `URL inválida` | Formato URI inválido | O | WH:248 |
| HTTPS en producción | URL sin `https://` | C | WH:249, OA ejemplo **CWH7** |
| `No se permiten URLs locales o privadas en producción` | `localhost`, `127.0.0.1`, `::1`, `0.0.0.0` o IP de rangos privados o reservados (producción) | O | WH:250 |
| `Dominio bloqueado: webhook.site` (u homólogos) | Dominios de captura: `webhook.site`, `requestbin.com`, `hookbin.com` (producción) | O | WH:251 |
| `Debe seleccionar al menos un evento` | `events` vacío | O | WH:252 |
| `Evento inválido: <evento>` | Fuera del catálogo | O | WH:253, 101-107 |
| `No se puede sobrescribir el header del sistema: <header>` | Header personalizado usa nombre reservado (`Content-Type`, `X-Webhook-*`, `User-Agent`) | O | WH:254 |
| `El valor del header debe ser una cadena` | Valor de `headers` no es `string` | O | WH:255 |

En producción aplican HTTPS, bloqueo de IP local/privada y dominios de captura; fuera de producción esas reglas no aplican según el mensaje *(Solo en producción)* (**O** WH:249-251).

## Entrega fallida (lado Matías)

| Condición | Efecto | Tag | Fuente |
|-----------|--------|-----|--------|
| Respuesta receptor ∉ 2xx | Fallo; cuenta para reintentos | O | WH:828 |
| Error de conexión / timeout 30 s | Fallo; `http_status` `null` en historial | O | WH:828, 523 |
| Webhook `is_active: false` | No reintentos automáticos; manual retry y algunas rutas no envían (**WH**) | O | WH:567-568, 842 |
| Tras 6 reintentos automáticos | `status` `failed` | O | WH:841 |
| `POST .../test` con webhook inactivo | **WH:408** permite test y reintenta si falla; **WH:842** dice que inactivos no se reintentan (tensión interna **WH**) | C | WH:408, 842 |

### Backoff automático (tras fallo)

| Reintento # | Espera desde intento anterior | Tag | Fuente |
|-------------|------------------------------|-----|--------|
| 1 | 1 minuto | O | WH:833 |
| 2 | 5 minutos | O | WH:834 |
| 3 | 30 minutos | O | WH:835 |
| 4 | 2 horas | O | WH:836 |
| 5 | 4 horas | O | WH:837 |
| 6 | ~1 minuto (siguiente pasada) | O | WH:838 |

Entre intentos: `pending` + `next_retry_at`; durante envío: `retrying` (**O** WH:840). Cada reintento envía `X-Webhook-Retry-Count` (1–6) y **recalcula** firma y timestamp (**O** WH:748, 752, 843).

### Reintento manual API

`POST /webhooks/{id}/deliveries/{deliveryId}/retry`: mismo payload; firma con secret actual; **WH:537, 844** permite reintentar incluso tras agotar 6 automáticos (**OA:3856** solo menciona `pending`/`failed` — **CWH13**). Respuesta API 200 vs 424 según receptor y estado del webhook (**O** WH:547-582).

## HTTP en endpoints de gestión

| Código | Significado | Tag | Fuente |
|--------|-------------|-----|--------|
| 201 | Webhook creado | O | OA |
| 200 | Éxito (listar, detalle, actualizar, borrar, test exitoso, retry exitoso, regenerar secret) | O | OA, WH |
| 424 | Test o retry: receptor ∉2xx, error de conexión/timeout o webhook inactivo (no envía) | C | OA:3819, 3951, WH:446, 565-567 (**CWH6**, **CWH13**) |
| 404 | Webhook/entrega no encontrada u otra empresa | O | WH:215-224 |

401/403/422: ver [endpoints.md](endpoints.md).

## Orden, duplicados y límites

| Tema | Qué dicen las fuentes | Tag | Fuente |
|------|------------------------|-----|--------|
| Orden entre eventos | No documentado en Matías | N | WH, OA |
| Eventos fuera de orden | Un webhook tardío no debe revertir autorización fiscal confirmada ni saltar transiciones inválidas; escrituras de **workers** con comparación de versión para que un worker vencido no pise un webhook | I | coral |
| Duplicados distintos `id` | Matías no documenta el mismo hecho con otro `id`; precaución coral si llegan dos sobres distintos | N | WH, OA |
| Desactivación automática por fallos consecutivos | No documentado | N | WH, OA |
| Truncamiento de `response_body` en historial | No documentado | N | WH, OA |
| Retención / purga del historial de entregas | No documentado | N | WH, OA |
| Comportamiento ante HTTP `3xx` del receptor | No documentado | N | WH, OA |
| Puertos no estándar en `url` del webhook | No documentado | N | WH, OA |
| Webhooks activos por empresa | Sin límite documentado | N | WH, OA |
| Anti-replay temporal | Timestamp no entra en HMAC; no hay ventana oficial | O | WH:819-820 |
| `name` / `url` longitud | 100 / 500 caracteres | O | WH:238-239 |
| Paginación entregas | 15 por página | O | WH:472, OA:4087 |
| `recent_deliveries` en listado | Máx. 5 | O | WH:167 |
| Reintentos máx. automáticos | 6 | O | WH:841 |
| Codegen desde **OA** | Schema `Webhook`/`WebhookStats`/`WebhookDelivery` con `allOf: UserAttachments` (`type: array`) puede romper generadores | N | OA:14786-14881 |

## Reconciliación con consultas (no sustituye webhook)

| Situación | Acción | Tag | Fuente |
|-----------|--------|-----|--------|
| Timeout en emisión documento | Consultar estado antes de reemitir; warnings `ALREADY_*` (`ALREADY_AUTHORIZED_*` en **AG**/**SK**; `ALREADY_PROCESSED_NOT_CONFIRMED` en **RJ**) | O | [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md), AG, RJ |
| `document.accepted` tras validar por `POST /status/document/{trackId}` | No debe esperarse para ese camino (**O** WH:691); puede llegar en conciliación tardía (**O** WH:689) — **CWH11** | O | WH:688-691 |
| Entrega webhook `failed` | `GET /webhooks/{id}/deliveries` + retry manual o corregir receptor | O | WH:846, 856 |
| Rotación de secret | `regenerate-secret`; actualizar receptor; entregas nuevas y reintentos posteriores se firman con secret nuevo (**O** WH:606) | O | WH:603-607 |
| Transiciones fiscales sin HMAC confirmado | No confiar en webhook; usar consulta autenticada; conciliación periódica programada (**I** coral) | I | coral |

Rutas: [consultas-numeracion/endpoints.md](../consultas-numeracion/endpoints.md).

## Prueba (`POST .../test`)

- Evento `webhook.test` registrado en historial; si falla, entra en la misma política de reintentos (**O** WH:408-409).
- Mensaje de éxito/error de la API Matías difiere entre **OA** y **WH** (**CWH6**); parsear `success` y `dataRecords.data`.