# Envío masivo de documentos (Bulk) — API Matías (UBL 2.1 / DIAN Colombia)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Documentación para agentes que implementen el adaptador del proveedor (crate `infra`) hacia Matías. Alcance: **`POST /bulk/documents`** y consultas del lote (`GET /bulk/documents`, `GET /bulk/documents/{batchId}`, `GET /bulk/documents/{batchId}/items`), procesamiento asíncrono por item, idempotencia de lote y por documento, reconciliación de resultados y evento webhook **`bulk.batch.completed`**.

**Fuera de alcance:** emisión unitaria (ver [facturas](../facturas/README.md), [notas](../notas/README.md), documento soporte), RADIAN, configuración de webhooks (salvo enlace al evento de lote), membresías como API.

**No existe** endpoint documentado para cancelar un lote en curso; `stop_on_error` solo cancela items **en cola** (`CANCELLED`), no revoca documentos ya transmitidos (**N**, ninguna fuente define `DELETE`/`PATCH` sobre `/bulk/*`).

## Tags y siglas de fuente

| Tag | Significado |
|-----|-------------|
| **O** | Oficial (documentación Matías) |
| **I** | Inferido (origen indicado en celda) |
| **S** | Verificado en sandbox por pruebas previas; detalle en [contradicciones.md](contradicciones.md) |
| **N** | No documentado en fuentes consultadas |
| **C** | Contradicción entre fuentes; id en [contradicciones.md](contradicciones.md) |

| Sigla | Archivo |
|-------|---------|
| OA | [openapi.json](https://docs.matias-api.com/openapi.json) |
| BF | [docs/billing-fields.md](https://docs.matias-api.com/docs/billing-fields.md) |
| IP | [docs/endpoints/invoices-pos.md](https://docs.matias-api.com/docs/endpoints/invoices-pos.md) |
| QS | [docs/endpoints/queries-status.md](https://docs.matias-api.com/docs/endpoints/queries-status.md) |
| AI | [docs/endpoints/autoincrement.md](https://docs.matias-api.com/docs/endpoints/autoincrement.md) |
| DR | [docs/endpoints/dian-resolutions.md](https://docs.matias-api.com/docs/endpoints/dian-resolutions.md) |
| PD | [docs/endpoints/public-dian.md](https://docs.matias-api.com/docs/endpoints/public-dian.md) |
| RJ | [docs/response-json.md](https://docs.matias-api.com/docs/response-json.md) |
| MV | [docs/sandbox/magic-values.md](https://docs.matias-api.com/docs/sandbox/magic-values.md) |
| CE | [docs/use-cases/common-errors.md](https://docs.matias-api.com/docs/use-cases/common-errors.md) |
| AG | [ai/AGENTS.md](https://docs.matias-api.com/ai/AGENTS.md) |
| SK | [ai/matias-api-skill/SKILL.md](https://docs.matias-api.com/ai/matias-api-skill/SKILL.md) |
| PM | [sandbox-quickstart.postman_collection.json](https://docs.matias-api.com/sandbox-quickstart.postman_collection.json) |
| PMv3 | [Postman Documenter v3](https://documenter.getpostman.com/view/8699065/2s9YyvBLby) |
| QK | [docs/sandbox/quickstart.md](https://docs.matias-api.com/docs/sandbox/quickstart.md) |
| IA | [docs/endpoints/intro-auth.md](https://docs.matias-api.com/docs/endpoints/intro-auth.md) |
| ES | [docs/endpoints/email-sending.md](https://docs.matias-api.com/docs/endpoints/email-sending.md) |
| DI | [docs/intro.md](https://docs.matias-api.com/docs/intro.md) |
| GL | [docs/glossary.md](https://docs.matias-api.com/docs/glossary.md) |
| BD | [docs/bulk-documents.md](https://docs.matias-api.com/docs/bulk-documents.md) |
| BE | [docs/endpoints/bulk-documents.md](https://docs.matias-api.com/docs/endpoints/bulk-documents.md) |
| RBW | [ai/packs/radian-bulk-webhooks.md](https://docs.matias-api.com/ai/packs/radian-bulk-webhooks.md) |
| WH | [docs/endpoints/webhooks.md](https://docs.matias-api.com/docs/endpoints/webhooks.md) |

**Qué fuente manda** cuando difieren (igual que [facturas](../facturas/README.md)):

1. Comportamiento real en sandbox (**S**) para decidir implementación.
2. **OA** para rutas, métodos, códigos HTTP y nombres de schema.
3. **BF** para campos del `payload` de cada documento (el schema OA del item solo exige `kind` + `payload` objeto).
4. **BD/BE** para reglas bulk que OA omite o resume mal (orden de controles, estados, retención).
5. **AG/SK** para idempotencia fuera de bulk; en bulk primar **BD** (`Idempotency-Key`, `documents[].uuid`).
6. **RBW** duplica BD/BE en el pack IA; citar **BD** o **OA** si **RBW** y **OA** divergen.
7. **PM/PMv3** solo para ejemplos; carpeta bulk en PMv3: **«Documentos (Bulk)»** (**O** PMv3): tres requests (`bulk`, `get`, `ger all`), **sin** respuestas de ejemplo guardadas y **sin** ruta `/items` (**O** PMv3 verificado en esta pasada).

Toda divergencia se registra en [contradicciones.md](contradicciones.md).

## Ambientes

Ver [facturas/README.md — Ambientes](../facturas/README.md#ambientes). Base path bulk: `/api/ubl2.1/bulk/documents` (**O** BD:5, OA).

## Autenticación y cabeceras

Ver [facturas/README.md — Autenticación](../facturas/README.md#autenticación-y-cabeceras). En todos los endpoints `/bulk/*`:

| Cabecera / query | Uso en bulk | Tag | Fuente |
|------------------|-------------|-----|--------|
| `Authorization` | Bearer obligatorio | O | BD:38, OA |
| `Accept: application/json` | Evita 302/HTML en errores | O | BD:46, AG |
| `Content-Type: application/json` | Solo en `POST` | O | BD:120, OA |
| `Idempotency-Key` | Solo en `POST`: UUID v4, máx. 36 caracteres, 24 h; idempotencia de **lote** | O | BD:756, OA:271 |
| `?client_uuid=` | Casa de Software: lote y consultas ligados a esa empresa | O | BD:45, BE:20 |

Todo el grupo `/bulk` exige membresía con cupo; los **GET** también responden **402** si la membresía está inactiva o sin cuota (**O** BD:48–49, BE:17).

## Fase beta y retención

| Tema | Detalle | Tag | Fuente |
|------|---------|-----|--------|
| Estado del producto | Bulk en **fase BETA**; límites y respuestas pueden cambiar | O | BD:10 |
| Purga del lote | Lote terminado (`COMPLETED`, `PARTIAL`, `FAILED`) se elimina a los **7 días** de `created_at`; después `GET` del lote → **404**. Tras purga, consultar documentos por `document_uuid` o búsqueda por número y prefijo ([consultas-numeracion](../consultas-numeracion/README.md), **QS**; ancla oficial `busqueda-listado`) | O | BD:16, BE:13, BD:19, BD:1097 |
| Vacío de `payload` en items | `SUCCESS`: **1 día** tras procesado; `FAILED`, `REJECTED_BY_DIAN`, `CANCELLED`: **2 días**; `POSSIBLY_SENT`: no se limpia antes de la purga del lote. El `payload` nunca se expone por la API | O | BD:1089–1096 |
| `document_uuid` | Persistir por item mientras procesa o al terminar; es la clave para `GET /documents/{uuid}` y descargas | O | BD:19, BE:245 |
| Límite body HTTP | Mantener el POST bajo **5 MB** (límite del servidor web, no validación API) | O | BD:1111 |

## Flujo de integración

1. **Armar lote** — [payload.md](payload.md): `mode`, `documents[]` con `kind` + `payload` (JSON completo del endpoint unitario), cada uno con `documents[].uuid` (anti-duplicados, UUID v4 **obligatorio en coral**, **I** desde BD:160–168, BD:715); opcional `default_resolution_number` / `default_prefix`, `stop_on_error`.
2. **`POST /bulk/documents`** — Con `Idempotency-Key` (UUID v4, **obligatorio en coral**, **I** desde BD:764/767) y el body persistido en los **bytes exactos** enviados (**O** BD:766). Sin ambas protecciones, un timeout seguido de reintento puede crear un segundo lote (duplicados en `auto-increment`). Respuesta **201**: `batch_id`, `status` (`PENDING`), `items[]` con `index`, `item_id`, `status` (`QUEUED`) (**O** BD:292, OA).
3. **Esperar fin** — Polling `GET /bulk/documents/{batchId}` hasta `status` ∈ {`COMPLETED`, `PARTIAL`, `FAILED`}, o webhook [bulk.batch.completed](../webhooks/payload.md) (**O** BD:31, RBW:6815).
4. **Reconciliar por item** — Por cada `items[]`: leer `status`, `document_uuid`, `cufe`, `dian_response`, `error` / `next_action`. Ver [errores-y-reintentos.md](errores-y-reintentos.md).
5. **Post-aceptación** — PDF/XML/correo del documento: mismas rutas que emisión unitaria con `document_uuid` o CUFE ([facturas/endpoints.md](../facturas/endpoints.md)); no esperar XML base64 en `items[].response` (**O** BD:612).

### Modos `mode`

| Valor | Comportamiento | Tag | Fuente |
|-------|----------------|-----|--------|
| `auto-increment` | Asigna `document_number`; `resolution_number` + `prefix` en `payload` o defaults del lote; sobrescribe `document_number` enviado. Si falla **antes** de transmitir, el consecutivo reservado se libera (solo se reutiliza si era el último reservado; si no, queda hueco). Tras iniciar transmisión, el número queda asociado al documento | O | BD:777, BD:784–786 |
| `manual` | Cada `payload` debe traer `document_number`; no hay consecutivo automático | O | BD:788 |

### `stop_on_error`

| Valor | Comportamiento | Tag | Fuente |
|-------|----------------|-----|--------|
| `false` (default) | Todos los items se procesan; fallos aislados | O | BD:796 |
| `true` | Primer item que termina ≠ `SUCCESS` (`FAILED`, `REJECTED_BY_DIAN`, `POSSIBLY_SENT`) cancela los que siguen en cola (`CANCELLED`); items ya en proceso terminan normal | O | BD:799 |

El lote **nunca** queda `CANCELLED`; termina `PARTIAL` o `FAILED` (**O** BD:662).

## Estados (resumen)

### Lote (`status`)

| Estado | Significado | Tag | Fuente |
|--------|-------------|-----|--------|
| `PENDING` | Aceptado; ningún item terminal aún | O | BD:656 |
| `PROCESSING` | Algún item terminó; quedan pendientes | O | BD:657 |
| `COMPLETED` | Todos `SUCCESS` | O | BD:658 |
| `PARTIAL` | Todos terminales; mezcla de `SUCCESS` y no éxito | O | BD:659 |
| `FAILED` | Todos terminales; ningún `SUCCESS` | O | BD:660 |

Contadores: `succeeded` = items `SUCCESS`; `failed` = `FAILED` + `REJECTED_BY_DIAN` + `POSSIBLY_SENT`; `CANCELLED` no suma en ninguno (**O** BD:663, OA:14639).

### Item (`items[].status`)

| Estado | Acción coral (resumen) | Tag | Fuente |
|--------|------------------------|-----|--------|
| `QUEUED` / `PROCESSING` | Seguir polling | O | BD:670 |
| `SUCCESS` | Persistir `document_uuid`, CUFE/CUDE. En **habilitación**, `SUCCESS` = recibido (ZipKey), `dian_response.status` `RECEIVED`; `document_number` puede ser `null`; consultar `POST /status/zip/{track_id}` (no tratar como autorizado definitivo) | O | BD:672, BD:692, BD:697, BD:1127 |
| `FAILED` | Corregir; reenviar en **nuevo** lote; mismo anti-duplicados si no transmitió | O | BD:721 |
| `REJECTED_BY_DIAN` | Corregir según `dian_response.errors`; número puede estar consumido | O | BD:727 |
| `POSSIBLY_SENT` | **No reenviar**; `GET /documents/{document_uuid}` o anti-duplicados. Si hay `cufe`, `POST /status/document/{CUFE}`; **409** `DOCUMENT_IN_TRANSMISSION` → reconsultar en breve | O | BD:675, BD:681 |
| `CANCELLED` | No se procesó (`stop_on_error`) | O | BD:676 |

La decisión éxito/rechazo la toma la **respuesta DIAN**, no el HTTP de la emisión interna (**O** BD:687–695): `IsValid=true` y StatusCode `00` → `SUCCESS`/`ACCEPTED`; habilitación sin `IsValid` con ZipKey → `SUCCESS`/`RECEIVED`; `IsValid` presente y no válido → `REJECTED_BY_DIAN`/`REJECTED`; sin resultado reconocible o error tras iniciar transmisión → `POSSIBLY_SENT`. Detalle en [payload.md](payload.md).

## Tipos soportados (`documents[].kind`)

| `kind` | Endpoint unitario (`manual`) | Autoincremento (`mode`) | Tag | Fuente |
|--------|------------------------------|-------------------------|-----|--------|
| `invoice` | `POST /invoice` | `POST /auto-increment/invoices` | O | BD:87 |
| `credit_note` | `POST /notes/credit` | `POST /auto-increment/credit-notes` | O | BD:88 |
| `debit_note` | `POST /notes/debit` | `POST /auto-increment/debit-notes` | C | BD:89, **notas:CN1**, **CBK8** |
| `support_document` | `POST /ds/document` | `POST /auto-increment/support-documents` | O | BD:90 |
| `adjustment_note` | `POST /ds/adjustment-note` | `POST /auto-increment/adjustment-notes` | O | BD:91 |
| `pos_document` | `POST /invoice` con `type_document_id` **20** (documento equivalente POS, **O** IP:28) | `POST /auto-increment/pos-documents` | O | BD:92, IP:28 |

El `payload` debe ser el body completo del endpoint equivalente; validación JSON del lote **no** sustituye la del unitario (**O** BD:98).

## Límites (resumen)

| Límite | Valor | Tag | Fuente |
|--------|-------|-----|--------|
| Docs por lote (plan) | FREE 5, Pago 50, Ilimitado 200 | O | BD:67 |
| Tope técnico por lote | 200 documentos | O | BD:73 |
| Lotes por minuto | FREE 1, Pago 10, Ilimitado 60 (por usuario **y** por empresa) | O | BD:67 |
| Documentos en proceso (empresa) | máx. 1000 → **429** + `Retry-After` | O | BD:77 |
| Cuota al admitir / replay | Cupo disponible **descuenta** documentos pendientes de lotes en curso, incluido el lote original; un replay idempotente puede recibir **402** aunque el lote ya exista | O | BD:76, BD:830 |
| Intentos por item (transitorios) | 1 normal; hasta **3 intentos totales** (máx. 2 reintentos en `408`/`429`/`5xx`), 30 s entre intentos | O | BD:599, BD:738 |

Detalle HTTP y orden de controles: [errores-y-reintentos.md](errores-y-reintentos.md).

## Webhook de lote

Al cerrar el lote (todos los items terminales), una vez: **`bulk.batch.completed`**. Sobre estándar: `id`, **`type`** (no `event`), `created_at`, `api_version`, `data` con `object: "document_batch"`, `batch_id`, `status`, `total_items`, `succeeded`, `failed`, `finished_at`. `failed` suma items `FAILED`, `REJECTED_BY_DIAN` y `POSSIBLY_SENT` (igual que el lote). Sin detalle por documento; firma HMAC y reintentos como el resto de webhooks. Ver [webhooks/payload.md — bulk.batch.completed](../webhooks/payload.md), **webhooks:CWH12** y **BD:972–996**, **RBW:6815–6839**.

## Índice

| Archivo | Contenido |
|---------|-----------|
| [endpoints.md](endpoints.md) | Rutas `/bulk/*` |
| [payload.md](payload.md) | Cuerpo del lote, items, respuestas |
| [errores-y-reintentos.md](errores-y-reintentos.md) | HTTP, `error_code`, reintento, duplicados |
| [contradicciones.md](contradicciones.md) | CBK1–CBK2, CBK4 (reservado), CBK5–CBK16 |

Fuentes locales de referencia (solo lectura, fuera del repo coral): ver siglas arriba.