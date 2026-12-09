# Errores, HTTP y reintento seguro — FEV (type_document_id 7)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver C9) · Tags y siglas: README.md

## Regla de oro

Ante **timeout**, **409**, **500** (`DOCUMENT_POSSIBLY_SENT`), **503** o **504** en emisión: **no** cambiar `document_number` sin consultar:

1. `GET /documents/{uuid}` (**C3**),
2. `GET /status?prefix=&number={con_prefijo}&resolution=` (ej. `LZT836`, no solo `836`), o
3. `POST /status/document/{trackId}` si hay CUFE.

**O** AG, SK, RJ

Enviar **`uuid` UUID v4** por documento activa anti-duplicados (**O** BF, **AG/SK**).

Numeración automática puede tener **huecos** si falla la emisión (**O** AI).

---

## Formato de errores

| Origen | HTTP | Cuerpo típico | Tag | Fuente |
|--------|------|---------------|-----|--------|
| Validación JSON | 422 | `message` + `errors.{campo}[]` | O | OA |
| Regla de negocio | 400, 403, 404, 409 | `success: false`, `message`, a veces `code` | O | RJ |
| Auth / rate limit | 401, 429 | `message`; `Retry-After` en 429 (límite general 90 req/min, **RJ**) | O | RJ, OA |
| Servidor / ambiguo | 500+ | `message`, a veces `reference`; `503`/`500` no controlado pueden omitir `reference` (**RJ**) | O | RJ, IP |
| Sin `Accept: application/json` | 302 | HTML | O | RJ |

---

## Tabla HTTP — acción recomendada

| HTTP | Significado | Acción | Tag | Fuente |
|------|-------------|--------|-----|--------|
| **200** | Procesado (DIAN aceptó o rechazó) | Leer `IsValid`, `StatusCode` | O | RJ |
| **201** | Recurso creado | No aplica emisión unitaria FEV (**RJ**) | O | RJ, OA |
| **400** | Regla de negocio | Ver filas específicas abajo | O | RJ, IP |
| **401** | Token inválido | Renovar PAT/login (**RJ**) | O | RJ, OA |
| **402** | Membresía/folios | Renovar plan | O | OA, RJ |
| **403** | Permiso / plan FREE XML / tenant | Corregir cuenta | O | OA, QS, RJ |
| **404** | No encontrado | Revisar ids; autoincrement **S2** | O / S | AI, S2 |
| **409** | Conflicto | Esperar; consultar estado | O | IP |
| **422** | JSON pre-DIAN | Corregir `errors`; no es rechazo fiscal (**RJ**) | O | RJ, OA |
| **429** | Rate limit (90/min general) | `Retry-After` + backoff | O | RJ, OA |
| **500** | Puede ser `DOCUMENT_POSSIBLY_SENT` | Consultar estado; 500 sin `code` posible (**RJ**) | O | IP, RJ, MV |
| **503** | `DIAN_STATUS_UNAVAILABLE` | Reintentar **mismo** número; solo producción (**IP**) | O | IP, RJ |
| **504** | Gateway timeout | No retransmitir; consultar estado | O | RJ |

### 400 — casos frecuentes

| Mensaje / situación | Acción | Tag | Fuente |
|---------------------|--------|-----|--------|
| Ya se encuentra **validado** | **No** reemitir ni siguiente número sin consulta (**C2**). `GET /status` o `GET /documents/{uuid}`; usar documento existente | C | IP, AI vs CE |
| `send_to_queue: 1` | Omitir campo; async → bulk | O | BF, IP |
| UUID reusado en `POST /auto-increment/*` | 400 con `data.shipping_history_uuid`; PATCH con uuid de envío | O | BF, AI |

---

## Códigos y mensajes (emisión)

| Código / situación | HTTP | Transmitió DIAN | Acción | Tag | Fuente |
|--------------------|------|-----------------|--------|-----|--------|
| `DOCUMENT_IN_TRANSMISSION` | 409 | No (paralelo) | Esperar (máx. **5 min** si proceso cortado); `GET /status` o `/documents/{uuid}` | O | IP |
| `DOCUMENT_IN_VALIDATION` | 409 | Anterior en 98 | Solo **producción**; poll DIAN | O | IP, RJ |
| `ALREADY_AUTHORIZED_OTHER_CONTENT` | 409 | Sí (otro contenido) | Solo **producción**; otro consecutivo; consultar autorizado | O | IP, CE |
| `DIAN_STATUS_UNAVAILABLE` | 503 | No | Reintentar mismo payload/número; solo **producción** | O | IP, RJ |
| `DOCUMENT_POSSIBLY_SENT` | 500 | Posiblemente sí | `GET /documents/{uuid}` | O | IP, MV |
| Rechazo DIAN | 200 | Sí, rechazado | Mismo `document_number` o PATCH auto | O | IP |
| `StatusCode` **98** | 200 | En cola DIAN | Esperar **3–5 min** (**O** RJ); luego `POST /status/document/{trackId}`; tiempo máximo total **N** | O / N | RJ |
| UUID en otro documento | 409 | No | Consultar doc o uuid nuevo | O | BF, IP |
| Rango resolución agotado (autoincrement) | 409 | No | Nueva resolución DIAN | O | AI |
| Fallo **antes** de transmitir | — | No | `uuid` se libera; reutilizable | O | BF |

---

## Avisos `warnings[]`

| `code` | ¿Reenviar a DIAN? | Acción | Tag | Fuente |
|--------|-------------------|--------|-----|--------|
| `PDF_NOT_GENERATED` | No | `POST /documents/pdf/{trackId}?regenerate=1` | O | IP, RJ |
| `EMAIL_NOT_SENT` | No | `POST /documents/sendmail/{trackId}` (body obligatorio, **C15**) | O | RJ, AG |
| `ATTACHED_DOCUMENT_NOT_GENERATED` | No | Reintentar descarga adjuntos si aplica | I | IP, RJ |
| `ATTACHMENTS_NOT_LINKED` | No si documento válido | No reenviar; investigar adjuntos | O | IP, RJ |
| Descarga tras aviso PDF/attached | — | Endpoints anteriores | I | Patrón IP |
| `ALREADY_AUTHORIZED_RECOVERED` | No | Válido recuperado; **no descuenta** plan | O | IP |
| `ALREADY_AUTHORIZED_OTHER_CONTENT` | No con ese número | Solo producción | O | IP |
| `ALREADY_PROCESSED_NOT_CONFIRMED` | Consultar antes | Solo producción | O | IP |

En sandbox, `ERROR_ALREADY_PROCESSED` no reproduce avisos `ALREADY_*` (**O** MV).

---

## Árbol de decisión — reintento seguro

```text
Emisión POST /invoice o /auto-increment/invoices
│
├─ HTTP 422 → Corregir JSON. Mismo uuid si falló antes de registrar (BF: uuid liberado si no transmitió).
│
├─ HTTP 200
│   ├─ IsValid true + 00 → Éxito.
│   ├─ StatusCode 98 → Esperar 3–5 min (IsValid puede ser false); POST /status/document/{trackId} o GET /status
│   └─ IsValid false y StatusCode ≠ 98 → Rechazo fiscal. Manual: mismo document_number; Auto: PATCH.
│
├─ HTTP 400 ya validado → No reemitir (C2). Consultar estado.
├─ HTTP 400 uuid autoincrement ya usado → Usar data.shipping_history_uuid en PATCH (AI).
│
├─ HTTP 409 DOCUMENT_IN_* → Esperar (hasta 5 min si IN_TRANSMISSION) → consultar
├─ HTTP 409 ALREADY_AUTHORIZED_OTHER_CONTENT → Otro consecutivo; consultar autorizado (solo producción)
├─ HTTP 409 uuid en otro documento / rango agotado (auto) → Consultar o nueva resolución
│
├─ HTTP 503 → Reintentar MISMO número (backoff)
├─ HTTP 500 DOCUMENT_POSSIBLY_SENT → GET /documents/{data.uuid}
├─ HTTP 500 sin code → Reportar reference; no reemitir a ciegas (RJ)
│
├─ HTTP 504 / timeout → Consultar por uuid o status con number con prefijo
│
└─ HTTP 402/403 → Resolver cuenta/plan antes de emitir
```

---

## Idempotencia práctica (adaptador coral)

| Estrategia | Detalle | Tag | Fuente |
|------------|---------|-----|--------|
| `uuid` en body | Un uuid por factura coral; persistir antes del POST | O | BF |
| Reintento red | Mismo uuid + mismo `document_number` → procesamiento normal | O | BF |
| Mismo uuid en **otro** documento | HTTP **409**; consecutivo no consumido | O | BF |
| `POST /auto-increment/*` uuid ya usado | **400** con estado del envío original | O | BF, AI |
| Emisión falla antes de transmitir | `uuid` liberado; reutilizable | O | BF |
| Autoincrement rechazado | PATCH con uuid **envío** Matías | O | AI |
| Nunca | Nuevo consecutivo tras 500/timeout sin consulta | O | AG |

---

## Magic values sandbox

Cabecera `X-Sandbox-Force-Status` en `POST /invoice` o `POST /auto-increment/invoices` (**O** MV). Ignorada en producción.

| Valor | Efecto | Código / uso |
|-------|--------|----------------|
| `ERROR_REJECTED` | Rechazo 200 | Código DIAN `B7B01` (**MV**) |
| `ERROR_DUPLICATE` | Duplicado 89 | Idempotencia |
| `ERROR_500` / `ERROR_TIMEOUT` | HTTP **500** `DOCUMENT_POSSIBLY_SENT` (no 504) | Consulta estado |
| `ERROR_MATH_ROUNDING` | FAS01A — cálculo impuestos | No equivale solo a «redondeo» |
| `ERROR_GROSS_TOTAL` | FAD04 | Sumas líneas |
| `ERROR_ALREADY_PROCESSED` | 90 | Regla 90 |

Lista completa: **MV**. Sin cabecera: sandbox acepta `00` (**O** MV).

---

## Contratos de respuesta y tipos

| Tema | Detalle | Tag | Fuente |
|------|---------|-----|--------|
| `IsValid` emisión | String `"true"` / `"false"` en `POST /invoice` | O | RJ |
| `is_valid` consultas | Boolean en `GET /status` → `document.is_valid`; entero `1`/`0` en `GET /documents`, `GET /documents/{uuid}`, `POST /status/document/{trackId}` | O | QS, RJ |
| `GET /documents/{uuid}` | Con uuid de **envío**: `dataRecord` plano. Con uuid del **body** (anti-duplicados): `shipping_history_uuid`, `document_uuid`, `shipping_history` | O | QS |
| `validation_state` | `VALID`, `NOT_VALIDATED`, `PENDING_REVALIDATION`, `NOT_FOUND_OR_REJECTED`, `CERTIFICATE_EXPIRED`, `PENDING_RESEND`, `PENDING`, `UNKNOWN` | O | QS |
| Auth login | Credenciales inválidas o correo sin verificar → **HTTP 404**, no 401 | O | AG |
| Rate limit | 90 solicitudes/minuto por usuario (general) | O | RJ |
| Timeout cliente HTTP | No documentado | N | — |

---

## Dudas / no documentado

| Tema | Tag | Fuente |
|------|-----|--------|
| Tiempo máximo total de polling para `98` | N | — |
| Backoff exacto `503` | N | IP cualitativo |
| Límite reintentos PATCH autoincrement | N | — |