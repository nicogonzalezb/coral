# Errores, HTTP y reintento seguro — FEV (type_document_id 7)

Leyenda: [oficial] | [inferido] | [verificado en sandbox] | [no documentado]

## Regla de oro

Ante **timeout**, **409**, **500** (`DOCUMENT_POSSIBLY_SENT`), **503** o **504** en emisión: **no** reemitir cambiando `document_number` sin consultar antes:

1. `GET /documents/{uuid}` (uuid de envío o uuid del body), o  
2. `GET /status?prefix=&number=&resolution=`, o  
3. `POST /status/document/{trackId}` si ya hay CUFE.

[oficial] `ai/AGENTS.md`, `ai/SKILL.md`, `docs/docs_response-json.md`

Enviar **`uuid` v4 único** por documento en el body activa anti-duplicados. [oficial]

---

## Formato de errores

| Origen | HTTP | Cuerpo típico | Etiqueta |
|--------|------|---------------|----------|
| Validación JSON | 422 | `message` + `errors.{campo}[]` (sin `success` o con `success: false` en algunas rutas) | [oficial] |
| Regla de negocio | 400, 403, 404, 409 | `success: false`, `message`; a veces `code` / `data` | [oficial] |
| Autenticación / rate limit | 401, 429 | Solo `message` (`Unauthenticated.`, `Too Many Attempts.`) | [oficial] |
| Servidor / emisión ambigua | 500+ | `success: false`, `message`, `reference`; emisión puede incluir `code` | [oficial] |
| Sin `Accept: application/json` | 302 | HTML login en lugar de JSON | [oficial] |

---

## Tabla HTTP — acción recomendada (emisión/consulta FEV)

| HTTP | Significado | Acción | Etiqueta |
|------|-------------|--------|----------|
| **200** | Procesado (emisión: DIAN aceptó **o** rechazó) | Leer `response.IsValid` y `StatusCode` | [oficial] |
| **201** | Recurso creado | No aplica emisión unitaria FEV | [oficial] |
| **400** | Regla de negocio (uuid reusado en autoincrement, ya validado, cola…) | Leer `message`; PATCH autoincrement o consultar estado | [oficial] |
| **401** | Token inválido/ausente | Renovar PAT/login | [oficial] |
| **402** | Membresía/folios | Renovar plan; no reintentar emisión masiva ciega | [oficial] |
| **403** | Sin permiso (`client_uuid`, plan FREE XML, empresa inactiva) | Corregir tenant/plan | [oficial] |
| **404** | Recurso no encontrado (resolución autoincrement, documento, PDF) | Verificar ids; autoincrement: revisar `prefix` | [oficial]; sandbox sin `prefix` [verificado en sandbox] |
| **409** | Conflicto (`DOCUMENT_IN_*`, folios, etc.) | Esperar y **consultar estado**; no nuevo consecutivo | [oficial] |
| **422** | JSON inválido pre-DIAN | Corregir campos; **no** es rechazo fiscal | [oficial] |
| **429** | Rate limit (90/min general; límites en `/tokens`) | `Retry-After` + backoff | [oficial] |
| **500** | Error interno; puede ser `DOCUMENT_POSSIBLY_SENT` | **Consultar estado**; no reemitir otro número | [oficial] |
| **503** | `DIAN_STATUS_UNAVAILABLE` — no retransmitió | Reintentar **mismo** número más tarde | [oficial] |
| **504** | Cliente/gateway cortó | Tratar como posible envío: **consultar estado** | [oficial] |

---

## Códigos y mensajes frecuentes (emisión)

| Código / situación | HTTP | Transmitió a DIAN | Acción | Etiqueta |
|--------------------|------|-------------------|--------|----------|
| `DOCUMENT_IN_TRANSMISSION` | 409 | No (paralelo) | Esperar segundos; `GET /status` o `/documents/{uuid}` | [oficial] OpenAPI |
| `DOCUMENT_IN_VALIDATION` | 409 | Anterior en 98 | `POST /status/document/{trackId}` | [oficial] |
| `DIAN_STATUS_UNAVAILABLE` | 503 | No (evita duplicado) | Reintentar mismo payload/número | [oficial] |
| `DOCUMENT_POSSIBLY_SENT` | 500 | Posiblemente sí | `GET /documents/{uuid}` con `data.uuid` | [oficial] + magic sandbox |
| Rechazo DIAN | 200 | Sí, rechazado | Corregir JSON; **mismo** `document_number` (manual) o PATCH (auto) | [oficial] |
| `StatusCode` **98** | 200 | En cola DIAN | Poll estado; no nuevo consecutivo | [oficial] |
| UUID duplicado otro doc | 409 | No | Consultar doc existente o nuevo uuid | [oficial] `docs_billing-fields` |
| UUID reusado en autoincrement POST | 400 | No nuevo consecutivo | Mensaje indica PATCH o consulta | [oficial] `autoincrement.md` |

---

## Avisos `warnings[]` (post-procesamiento)

| `code` | ¿Reenviar a DIAN? | Acción | Etiqueta |
|--------|-------------------|--------|----------|
| `PDF_NOT_GENERATED` | No | `POST /documents/pdf/{trackId}?regenerate=1` | [oficial] |
| `EMAIL_NOT_SENT` | No | `POST /documents/sendmail/{trackId}` | [oficial] |
| `ATTACHED_DOCUMENT_NOT_GENERATED` | No | `POST /documents/attached/{trackId}` | [inferido] de patrón PDF/email [oficial] nombres en AGENTS |
| `ALREADY_AUTHORIZED_RECOVERED` | No | Documento válido recuperado | [oficial] producción |
| `ALREADY_AUTHORIZED_OTHER_CONTENT` | No con ese número | Investigar consecutivo | [oficial] |
| `ALREADY_PROCESSED_NOT_CONFIRMED` | No hasta consultar | Poll estado | [oficial] |

En sandbox, `ERROR_ALREADY_PROCESSED` no reproduce avisos `ALREADY_*` de producción. [oficial] `docs_sandbox_magic-values.md`

---

## Árbol de decisión — reintento seguro

```text
Emisión POST /invoice o /auto-increment/invoices
│
├─ HTTP 422 → Corregir JSON (campos). Mismo uuid opcional si falló antes de registrar.
│
├─ HTTP 200
│   ├─ IsValid true + StatusCode 00 → Éxito. Guardar CUFE y uuid envío.
│   ├─ IsValid false (99, …) → Rechazo fiscal. Corregir datos.
│   │       • Manual: mismo document_number
│   │       • Autoincrement: PATCH /auto-increment/invoices/{uuid_envío}
│   └─ StatusCode 98 → Consultar POST /status/document/{trackId} o GET /status
│
├─ HTTP 409 DOCUMENT_IN_* → Esperar → GET /documents/{uuid} o GET /status
│
├─ HTTP 503 DIAN_STATUS_UNAVAILABLE → Reintentar MISMO número/payload (backoff)
│
├─ HTTP 500 con code DOCUMENT_POSSIBLY_SENT → GET /documents/{data.uuid}
│   ├─ Validado → Fin
│   └─ No existe / no validado → Soporte o reintento mismo número según política [inferido] no inventar reemisión alternativa
│
├─ HTTP 504 / timeout cliente → Como posible envío: consultar por uuid o prefix+number
│
└─ HTTP 402/403 → No reintentar emisión hasta cuenta/plan resuelto
```

---

## Idempotencia práctica (adaptador coral)

| Estrategia | Detalle | Etiqueta |
|------------|---------|----------|
| `uuid` en body | Un uuid por factura de negocio coral; persistir antes del POST | [oficial] |
| Reintento red | Mismo uuid + mismo `document_number` (manual) | [oficial] |
| Autoincrement rechazado | PATCH con uuid **envío** devuelto por Matías | [oficial] |
| Nunca | Incrementar consecutivo tras 500/timeout sin consulta | [oficial] |

Comportamiento exacto al repetir mismo uuid + mismo número: procesamiento normal [oficial]; clave distinta con mismo uuid → 409 [oficial].

---

## Magic values sandbox (solo FEV / autoincrement FEV)

Cabecera: `X-Sandbox-Force-Status: {valor}` en `POST /invoice` o `POST /auto-increment/invoices`. [oficial] Ignorada en producción.

### Infraestructura (todos los documentos)

| Valor | Efecto | Prueba |
|-------|--------|--------|
| `ERROR_REJECTED` | Rechazo validación (`IsValid false`) | Manejo rechazo 200 |
| `ERROR_DUPLICATE` | Duplicado DIAN 89 | Idempotencia |
| `ERROR_500` / `ERROR_TIMEOUT` | HTTP 500 `DOCUMENT_POSSIBLY_SENT` | Árbol consulta estado |
| `ERROR_AUTH`, `ERROR_SCHEMA` | Fallos firma/XSD | Errores técnicos |

### Factura electrónica (Anexo 1.9) — selección

| Valor | Código DIAN (doc) | Uso |
|-------|-------------------|-----|
| `ERROR_MATH_ROUNDING` | FAS01A | Totales |
| `ERROR_GROSS_TOTAL` | FAD04 | Sumas líneas |
| `ERROR_CUFE_MISMATCH` | FAD12 | CUFE |
| `ERROR_NIT_INVALID` | DAJ48 | Cliente/NIT |
| `ERROR_RESOLUTION_EXPIRED` | FAD09B | Resolución |
| `ERROR_ALREADY_PROCESSED` | 90 | Regla 90 (sandbox sin ALREADY_*) |
| `ERROR_DATE_OUT_OF_RANGE` | FAD11 | Fechas |
| `CERT_EXPIRED` / `CERT_NEAR_EXPIRY` | — | Certificado |

Lista completa (32 valores): `docs/docs_sandbox_magic-values.md`. [oficial]

Default sin cabecera: sandbox responde aceptación `StatusCode 00`. [oficial]

---

## Dudas / no documentado

| Tema | Estado |
|------|--------|
| Tiempo máximo recomendado de polling para `98` | [no documentado] |
| Backoff exacto entre reintentos `503` | [no documentado] — usar minutos [oficial] solo cualitativo |
| Límite de reintentos PATCH autoincrement | [no documentado] |
| Mapeo coral interno `reference` → ticket soporte | [no documentado] |

---

Fuentes: `docs/docs_response-json.md`, `docs/docs_use-cases_common-errors.md`, `docs/docs_sandbox_magic-values.md`, `docs/invoices-pos.md`, `docs/autoincrement.md`, `ai/AGENTS.md`, `ai/SKILL.md`, `openapi.json` (respuestas 409/503), `packs/troubleshooting-errors.md` (tablas HTTP).