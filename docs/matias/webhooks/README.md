# Webhooks salientes — API Matías (UBL 2.1 / DIAN Colombia)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Documentación para agentes que implementen el adaptador del proveedor (crate `infra`) hacia Matías (LOPEZSOFT). Alcance: **registro y administración** de webhooks HTTP salientes, **catálogo de eventos**, **formato del sobre** entregado al receptor, **firma HMAC-SHA256**, **reintentos**, historial de entregas y **conciliación** con consultas de estado cuando el webhook no basta.

**Fuera de alcance:** emisión de documentos (facturas, notas, DS, POS), RADIAN, bulk como API de envío (salvo el evento `bulk.batch.completed`), membresías como API, configuración de correo salvo eventos `email.*`.

## Tags y siglas de fuente

| Tag | Significado |
|-----|-------------|
| **O** | Oficial (documentación Matías) |
| **I** | Inferido (origen indicado en celda) |
| **S** | Verificado en sandbox por pruebas previas; detalle en fila **OV** de [contradicciones.md](contradicciones.md) |
| **N** | No documentado en fuentes consultadas |
| **C** | Contradicción entre fuentes; id en [contradicciones.md](contradicciones.md) |

| Sigla | Archivo |
|-------|---------|
| OA | [openapi.json](https://docs.matias-api.com/openapi.json) |
| WH | [docs/endpoints/webhooks.md](https://docs.matias-api.com/docs/endpoints/webhooks.md) |
| RBW | [ai/packs/radian-bulk-webhooks.md](https://docs.matias-api.com/ai/packs/radian-bulk-webhooks.md) (bulk, webhook `bulk.batch.completed`) |
| PMv3 | [Postman Documenter v3](https://documenter.getpostman.com/view/8699065/2s9YyvBLby) (ejemplos documentados v3) |
| QK | [docs/sandbox/quickstart.md](https://docs.matias-api.com/docs/sandbox/quickstart.md) |
| QS | [docs/endpoints/queries-status.md](https://docs.matias-api.com/docs/endpoints/queries-status.md) |
| AG | [ai/AGENTS.md](https://docs.matias-api.com/ai/AGENTS.md) (Matías; reconciliación emisión) |
| SK | [ai/matias-api-skill/SKILL.md](https://docs.matias-api.com/ai/matias-api-skill/SKILL.md) (Matías) |
| RJ | [docs/response-json.md](https://docs.matias-api.com/docs/response-json.md) |
| OV | Evidencia previa del equipo (ambiente y fecha en fila **S**; sin rutas internas) |

**Qué fuente manda** cuando difieren (igual que [facturas](../facturas/README.md)):

1. **PMv3** y **WH** para forma JSON y política de entrega; tag **S** solo con registro en **OV**. Hasta **2026-10-02** (OV) no se verificaron en sandbox ni producción: firma HMAC, orden real, reintentos ni entregas de webhooks de Matías.
2. **OA** para rutas, métodos y códigos HTTP declarados.
3. **WH** para política de entrega, firma, eventos y validaciones de URL (más detalle que **OA**).
4. **AG/SK** solo si aplica a reconciliación con emisión (warnings `ALREADY_*`, consulta antes de reintentar emisión).
5. **PMv3** para forma de respuestas cuando **OA** omite campos o nombres.

Toda divergencia se registra en [contradicciones.md](contradicciones.md).

## Ambientes y URL base

| Concepto | Valor | Tag | Fuente |
|----------|-------|-----|--------|
| Sandbox API | `https://sandbox-api.matias-api.com/api/ubl2.1` | O | QK, WH:24-25 |
| Rutas webhooks | `{{url}}/webhooks` (sin repetir `/ubl2.1`; `{{url}}/ubl2.1/webhooks` → **404**) | O | WH:25 |
| Producción API | Base URL entregada al contratar el servicio (`{{url}}` / `{{URL}}`) | O | AG:11 |
| URL del receptor | HTTPS obligatorio en producción; dominios/IP bloqueados según **WH** | O | WH:239,249-251 |

## Autenticación y multi-tenant

Ver [facturas/README.md — Autenticación y cabeceras](../facturas/README.md#autenticación-y-cabeceras). Todos los endpoints de gestión requieren `Authorization: Bearer TOKEN` y `Accept: application/json` **obligatorio** (si falta, HTTP 401/422 pueden responder **302** HTML en lugar de JSON) (**O** AG:21,24).

| Parámetro | Uso | Tag | Fuente |
|-----------|-----|-----|--------|
| `?client_uuid=` | Casa de Software: CRUD de webhooks de un cliente | O | WH:8-12, OA (query en cada operación) |
| Origen del UUID | `GET /company/customers` (no confundir con adquirentes DIAN) | O | WH:16-20 |

## Flujo recomendado (coral como integrador)

1. **Listar eventos** — `GET /webhooks/events` para ids exactos; no asumir que el listado incluye todos los suscribibles (**CWH3**).
2. **Registrar receptor** — `POST /webhooks` con URL pública HTTPS (producción), `events[]` y opcionalmente `headers` personalizados. Persistir `secret` (`whsec_` + 40 caracteres) fuera del repo (**O** WH:325-327).
3. **Probar** — `POST /webhooks/{id}/test`; validar firma en el receptor (evento `webhook.test`, **O** WH:408-418).
4. **Producción** — Persistir en inbox durable **antes** de responder **2xx**; luego procesar async (**I** coral). Ideal &lt; 5 s; límite Matías **30 s** por intento (**O** WH:852, 828). Deduplicar por `id` del sobre = `X-Webhook-Id` (**O** WH:855, 819-820).
5. **Fallos** — Matías reintenta hasta 6 veces (tabla en [errores-y-reintentos.md](errores-y-reintentos.md)); revisar `GET /webhooks/{id}/deliveries` y `POST .../retry` manual.
6. **Conciliación** — Si el estado fiscal se obtuvo con `POST /status/document/{trackId}` o revalidación automática, **no** dependas de `document.accepted` para ese paso (**O** WH:691). Igual puede llegar **después** para documentos antiguos conciliados con la DIAN (**O** WH:689) o tras emisión con advertencia `ALREADY_AUTHORIZED_RECOVERED` (**O** WH:688; ver **CWH11**). Programar consultas periódicas ante pérdida silenciosa de callbacks (**I** coral). Mientras la autenticación verificable de callbacks (firma HMAC en el ambiente) no esté confirmada, **no** usar webhooks para transiciones fiscales; usar consulta autenticada (**I** coral). Rutas: [consultas-numeracion/endpoints.md](../consultas-numeracion/endpoints.md) (`GET /status`, `POST /status/document/{trackId}`).

### Eventos que hoy se emiten

Según **WH**: documentos (`document.*`), correos (`email.*`) y `bulk.batch.completed`. Los prefijos `payment.*`, `quota.*` y `token.*` se aceptan al suscribir pero **aún no se disparan** (**O** WH:98-99). Catálogo completo en [payload.md](payload.md).

## Índice

| Archivo | Contenido |
|---------|-----------|
| [endpoints.md](endpoints.md) | Rutas de gestión, prueba, entregas y secret |
| [payload.md](payload.md) | Cuerpos CRUD, sobre del webhook, eventos, ejemplos |
| [errores-y-reintentos.md](errores-y-reintentos.md) | HTTP, validación 422, política de reintentos, idempotencia receptor |
| [contradicciones.md](contradicciones.md) | CWH1–CWH13, evidencia OV |