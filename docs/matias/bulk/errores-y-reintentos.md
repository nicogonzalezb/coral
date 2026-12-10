# Errores, HTTP y reintento seguro — bulk

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

## Regla de oro (bulk)

| Ámbito | Regla | Tag | Fuente |
|--------|-------|-----|--------|
| Lote (`POST`) | Ante timeout o **429** tras admitir, reintentar con el **mismo** `Idempotency-Key` y los **mismos bytes** del body; si el lote ya existía → **201** con el original | O | BD:767, BD:829 |
| Item `POSSIBLY_SENT` | **No** reenviar el documento en un lote nuevo hasta consultar estado (`document_uuid` o UUID anti-duplicados) | O | BD:675 |
| Item `REJECTED_BY_DIAN` | Corregir payload; nuevo lote; consecutivo puede estar consumido en `auto-increment` | O | BD:786 |
| Item `FAILED` (pre-transmisión) | Corregir; nuevo lote; puede reusar el mismo anti-duplicados | O | BD:168, BD:721 |
| `DUPLICATE_DOCUMENT_UUID` | Consultar el `document_uuid` devuelto: si es **tu** mismo documento, enlazar; si es **otro**, regenerar UUID v4 y reenviar en nuevo lote | O | BD:167, BD:723 |

Interpretación DIAN en emisión unitaria (`IsValid`, `98`, warnings `ALREADY_*`): [facturas/README.md — Interpretación](../facturas/README.md#interpretación-de-la-respuesta-de-emisión) y [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md). En bulk el resumen va en `items[].dian_response` y en el string `response`.

---

## `POST /bulk/documents` — orden de controles

La API responde con el **primer** control que falle (**O** BD:817):

1. **429** — lotes por minuto (cuenta el intento aunque falle después).
2. **402** — membresía inactiva o sin cupo.
3. **422** — `documents` vacío/ausente (`Compañía o lote inválido.` u, según entorno, esquema `Debe incluir al menos un documento en el lote.` — tratar cualquier **422** con esos textos como lote vacío, **CBK12**); luego **413** tope del plan; **402** cuota insuficiente (`requested`).
4. **422** — esquema del lote.
5. **422** — `Idempotency-Key` > 36 caracteres (solo `message`).
6. **429** — otro lote de la empresa en admisión (espera hasta 5 s; `Retry-After: 5`).
7. Replay idempotente: **201** original o **409** body distinto.
8. **429** — > 1000 documentos en proceso en la empresa.
9. **402** — cuota revalidada (solo `message`).

Un replay idempotente **también** pasa por controles **1–6** (incluido **429** por otro lote en admisión) y puede recibir **402** si la cuota ya no alcanza: la cuota disponible **descuenta** documentos pendientes de lotes en curso, **incluido el propio lote original** (**O** BD:824–825, BD:830). Guardar `batch_id` del primer **201**.

---

## HTTP del POST (tabla)

| HTTP | Causa | Cuerpo típico | Reintento | Tag | Fuente |
|------|-------|---------------|-----------|-----|--------|
| **201** | Lote aceptado o replay | `batch_id`, `items[]` | — | O | BD:807 |
| **402** | Membresía/cuota | `success: false` + `message` [+ `requested`] | Tras tener cupo; no sustituye guardar `document_uuid` | O | BD:847 |
| **409** | Mismo `Idempotency-Key`, body distinto | Solo `message` | Nueva key o body idéntico al original | O | BD:922 |
| **413** | Más docs que el plan | `max_items`, `received`, `upgrade_url` | Dividir lote por conteo | C | BD:833, OA:329/452 (**CBK1**, **CBK16**) |
| **413** | Body > **5 MB** (servidor web) | Sin JSON de esta API o sin `max_items` | Dividir lote por **bytes** | O | BD:1112 |
| **422** | Esquema / UUID lote / docs vacíos | `message` + `errors` o solo `message` | Corregir JSON | O | BD:874 |
| **429** | Rate limit lotes, límite de **1000** docs en proceso **por empresa** o admisión paralela | `message`; `Retry-After` (ausente en FREE rate de lotes) | Esperar; mismo `Idempotency-Key` | O | BD:77, BD:930 |
| **500** | `client_uuid` inválido (Casa de Software) | `success: false`, mensaje genérico de membresía | Validar uuid; no reintentar a ciegas (**CBK6**) | O | BD:58 |

Sin `Accept: application/json`, validación y límites pueden llegar como **302** o HTML en lugar de JSON (**O** BD:46). No parsear como respuestas bulk.

Mensajes FREE (`upgrade_url`, sin `Retry-After` en lote/min): **BD:932**.

### Polling y límite general de la API

Todas las rutas (incluidos los `GET` de bulk) comparten el límite general de **90 solicitudes por minuto** por usuario o IP (**O** RJ:48). Las respuestas pueden traer `X-RateLimit-Limit`, `X-RateLimit-Remaining` y, en planes de pago o ilimitado con throttling, `X-RateLimit-Reset` y `Retry-After` (**O** BD:932, BD:942, RJ:48). El `429` de lotes por minuto en FREE no trae `Retry-After`; los headers `X-RateLimit-*` de ese **429** reflejan el límite general, no el de lotes (**O** BD:932).

---

## Idempotencia de lote (`Idempotency-Key`)

| Escenario | Resultado | Tag | Fuente |
|-----------|-----------|-----|--------|
| Primera petición con key | Crea lote **201** | O | BD:760 |
| Misma key + mismo body (SHA-256 bytes) | **201** estado actual; no reprocesa | O | BD:761 |
| Misma key + body distinto | **409** | O | BD:762 |
| Key > 36 chars | **422** | O | BD:763 |
| Sin header | Cada POST = lote nuevo | O | BD:764 |
| Vigencia | 24 h desde creación del lote; **después** la key se libera y el mismo valor crea un lote nuevo | O | BD:769–770 |
| Tras caducar la key | No reintentar el POST con la misma key; reconciliar por `batch_id` guardado o por `documents[].uuid` | I | BD:770 |

---

## UUID anti-duplicados por documento (`documents[].uuid`)

Prioridad al emitir (**O** BD:160): `documents[].uuid` → `payload.uuid` (si válido) → `item_id`.

| Situación | Resultado | Tag | Fuente |
|-----------|-----------|-----|--------|
| UUID inválido o repetido **en el lote** | **422** rechaza **todo** el lote | O | BD:166 |
| UUID ya usado en **otra** emisión de la empresa | Item `FAILED`, `error_code` `DUPLICATE_DOCUMENT_UUID`; `document_uuid` = documento existente | O | BD:167 |
| Fallo antes de transmitir | UUID queda libre para reenvío | O | BD:168 |

Enviar siempre `documents[].uuid` (v4) alinea con búsqueda por `GET /documents/{uuid}` (**O** BD:715).

---

## Reintentos automáticos por item

| Tipo | Comportamiento | Tag | Fuente |
|------|----------------|-----|--------|
| Transitorios `408`, `429`, `5xx` | Hasta **3** intentos totales (1 normal + máx. 2 reintentos), **30 s** entre intentos; item vuelve a `QUEUED` con `attempts` > 0 | O | BD:738 |
| Otros **4xx** | Sin reintento; `FAILED` inmediato | O | BD:739 |
| Transmisión ya iniciada | No se reemite; conciliación → `POSSIBLY_SENT` / `SUCCESS` / `REJECTED_BY_DIAN` | O | BD:740 |
| Item atascado `PROCESSING` > 30 min | Conciliación cada 10 min → terminal o `STUCK` | O | BD:746 |
| Cola `QUEUED` > 6 h | Redispatch atómico | O | BD:747 |

Polling: un lote puede permanecer `PROCESSING` ~**40 min** tras fallo de worker antes de cerrar (**O** BD:750).

---

## Catálogo `error_code` (item)

| Estado item | `error_code` | Acción coral | Tag | Fuente |
|-------------|--------------|--------------|-----|--------|
| `FAILED` | `"400"`, `"404"`, `"409"`, `"422"`, … (HTTP como string) | Corregir datos; nuevo lote | O | BD:721 |
| `FAILED` | `"408"`, `"429"`, `"5xx"` (agotados reintentos) | Nuevo lote | O | BD:722 |
| `FAILED` | `DUPLICATE_DOCUMENT_UUID` | Si `document_uuid` es el tuyo, enlazar; si es otro documento, UUID v4 nuevo y reenviar | O | BD:723 |
| `FAILED` | `JOB_FAILED`, `STUCK` | Reenviar sin riesgo de duplicado DIAN | O | BD:724–725 |
| `FAILED` | Otro identificador técnico (código/tipo de excepción) | Reenviar; si se repite, reportar a soporte con `item_id` | O | BD:726 |
| `REJECTED_BY_DIAN` | StatusCode DIAN o `DIAN` | Corregir según `dian_response.errors` | O | BD:727 |
| `POSSIBLY_SENT` | `DOCUMENT_POSSIBLY_SENT`, `DOCUMENT_IN_TRANSMISSION`, `DOCUMENT_IN_VALIDATION` | Consultar; no reenviar | O | BD:728–730 |

`DOCUMENT_IN_TRANSMISSION` / `DOCUMENT_IN_VALIDATION` pasaron de `FAILED` a `POSSIBLY_SENT` (**O** BD:733).

---

## Riesgo de duplicados

| Riesgo | Mitigación | Tag | Fuente |
|--------|------------|-----|--------|
| Dos lotes distintos, mismo anti-duplicados | Segundo item `DUPLICATE_DOCUMENT_UUID` | O | BD:167 |
| Reenvío tras `POSSIBLY_SENT` | Puede autorizar dos veces en DIAN | O | BD:678 |
| `stop_on_error` + `POSSIBLY_SENT` | Cuenta como fallo; cancela cola | O | BD:679 |
| Conciliación `RECONCILED` | Warning; no reemite | O | BD:641, BD:740 |
| Mismo número en paralelo (unitario) | En bulk → `POSSIBLY_SENT` si otro pipeline transmite el número | O | BD:733 |

Consulta cuando `document_uuid` es `null`: anti-duplicados en orden **BD:701** (`documents[].uuid`, `payload.uuid`, `item_id`).

`GET /documents/{uuid}` (**O** BD:709–713):

| UUID consultado | `dataRecord` |
|-----------------|--------------|
| UUID del envío (`document_uuid`) | El envío (con `is_valid`, `XmlDocumentKey`) |
| UUID anti-duplicados | Vínculo; envío en `dataRecord.shipping_history` |
| Ninguno existe | **200** con `dataRecord: null` (**facturas:C3**: **OA** documenta **404** en el mismo caso) |

Regla coral: **`200` + `dataRecord: null`** (o **404** según **facturas:C3**) solo prueba que no hubo transmisión cuando el item bulk ya está en estado **terminal**; si aún está `QUEUED` o `PROCESSING`, puede devolver `null` antes de que el worker registre el vínculo (**I** desde BD:701–713). No es error de red. Con datos en `dataRecord` o en `shipping_history`, enlazar; si el item es terminal y sigue `null`/`404`, se puede reenviar según política de negocio.

---

## Árbol de decisión — admisión del lote

```text
POST /bulk/documents (+ Idempotency-Key obligatorio en coral)
│
├─ HTTP 401 → Renovar token (RJ:42).
├─ HTTP 422 → Corregir esquema del lote (kind, payload objeto, UUIDs en lote).
├─ HTTP 413 → Si hay max_items: dividir por plan; si no hay JSON/max_items: body >5 MB, dividir por tamaño.
├─ HTTP 402 → Membresía/cuota; no asumir que el lote no se creó tras timeout sin batch_id: reconciliar con GET /documents/{documents[].uuid} o GET /bulk/documents (si la membresía lo permite). El replay idempotente también puede ver 402 por pendientes del lote original (BD:830).
├─ HTTP 429 → Esperar Retry-After (o 60 s en FREE lotes/min); mismo Idempotency-Key.
├─ HTTP 409 → Key reutilizada con body distinto; nueva key o bytes idénticos al primer envío.
├─ HTTP 500 → Si client_uuid inválido (CBK6), no reintentar; si no, evaluar según mensaje.
├─ HTTP 201 → Persistir batch_id + item_id por index; polling o webhook.
│
└─ Timeout/red sin respuesta → Reintentar mismo Idempotency-Key + mismo body.
```

---

## Árbol de decisión — item terminado

```text
Item en GET lote (estado terminal)
│
├─ SUCCESS → Persistir document_uuid (si no es null), cufe, document_number; revisar warnings (p. ej. ALREADY_AUTHORIZED_OTHER_CONTENT → no reemitir con ese número).
│   ├─ dian_response.status ACCEPTED → documento autorizado.
│   └─ dian_response.status RECEIVED → habilitación: POST /status/zip/{track_id}; no tratar como autorizado definitivo.
├─ REJECTED_BY_DIAN → Persistir document_uuid si viene; leer dian_response.errors; corregir; nuevo lote (nuevo consecutivo si auto-increment).
├─ FAILED + DUPLICATE_DOCUMENT_UUID → Si es tu documento, enlazar; si es otro, UUID v4 nuevo.
├─ FAILED (otro) + sin transmisión → Corregir; nuevo lote; mismo documents[].uuid permitido.
├─ FAILED JOB_FAILED/STUCK → Nuevo lote sin miedo a duplicado DIAN.
├─ POSSIBLY_SENT / next_action CHECK_STATUS → Persistir document_uuid si viene; si es null, consultar por documents[].uuid → payload.uuid → item_id; GET /documents/{uuid}; si hay cufe, POST /status/document/{CUFE}; 409 DOCUMENT_IN_TRANSMISSION → reconsultar; nunca reenviar a ciegas.
└─ CANCELLED → Reprocesar solo si negocio lo requiere (nuevo lote); no hubo emisión.
```

---

## No documentado

| Tema | Tag | Fuente |
|------|-----|--------|
| Cancelación explícita de lote en curso | N | — |
| `X-Sandbox-Force-Status` en bulk | C | **MV:89** (`ERROR_500`/`ERROR_TIMEOUT` → item `POSSIBLY_SENT` en masivo); **MV:17–33** no lista `POST /bulk/documents` ni aclara alcance por lote o por item (**N**) |
| Ejemplos PMv3 con respuestas de bulk | N | PMv3 «Documentos (Bulk)» verificado: sin `response` guardadas ni ruta `/items` (**O** PMv3) |
| Schema OpenAPI de campos de item | C | Campos en **BD:586–647**; GET items usa `BulkBatchItemResponse` en **OA:688** (**CBK14**) |