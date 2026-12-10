# Errores, reintentos y decisión operativa — consultas y autoincremento

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

## Regla de oro

Igual que emisión: ante timeout, **409**, **500** (`DOCUMENT_POSSIBLY_SENT`), **503** o **504**, **no** asignar nuevo consecutivo ni nuevo `POST /auto-increment/*` sin consultar. Ver [facturas/errores-y-reintentos.md — Regla de oro](../facturas/errores-y-reintentos.md#regla-de-oro).

Orden sugerido de consulta:

1. `GET /documents/{uuid}` (envío o uuid body).
2. `GET /status?resolution=&prefix=&number={con_prefijo}&type_document_id=` (`number` con prefijo, **OA:2934**, **QS:742**).
3. `POST /status/document/{trackId}` en producción si hay CUFE/CUDE.

Límite general **90** req/min (**RJ:48**); ante **429**, esperar `Retry-After`. En bucles, las respuestas **200** pueden incluir además `X-RateLimit-Limit` / `X-RateLimit-Remaining` (sandbox **2026-09-17**, decremento observado **88→86→84**; **SQ8**).

## StatusCode 98 — polling

| Paso | Acción | Tag | Fuente |
|------|--------|-----|--------|
| 1 | Tratar **98** como transitorio; `IsValid` puede ser `"false"` en emisión | O | RJ:421 |
| 2 | Esperar **3–5 minutos** antes de la primera consulta DIAN | O | RJ:425 |
| 3 | `POST /status/document/{trackId}` (prod) o `GET /status` / `GET /documents/{uuid}` | O | RJ:426, QS |
| 4 | **No** retransmitir otro número | O | RJ:427 |
| 5 | Reemisión mismo número en prod con 98 aún activo → **409** `DOCUMENT_IN_VALIDATION` | O | RJ:429, IP |

### Estrategia de backoff (**I**)

Sin tabla oficial (**N**, **CQ8**). Implementación razonable para coral tras primer espera de 3–5 min (**O** RJ):

| Intento | Espera adicional antes de consultar | Tag |
|---------|-------------------------------------|-----|
| 1 | 3 min | I |
| 2 | 5 min | I |
| 3 | 10 min | I |
| 4+ | 15 min (cap) hasta límite de negocio | I |

Tiempo máximo total de polling: **no documentado** (**CQ8**, **N**).

## Regla 90 y reintento de número ya transmitido

Solo **producción** en la mayoría de casos (**O** IP). Resumen:

| Señal | HTTP | Acción | Tag | Fuente |
|-------|------|--------|-----|--------|
| `ALREADY_AUTHORIZED_RECOVERED` | 200 + warning | Usar documento recuperado; no reenviar a DIAN; no cobra plan | O | IP:340 |
| `ALREADY_AUTHORIZED_OTHER_CONTENT` | 200 o **409** | No reusar número; consultar autorizado; siguiente consecutivo | O | IP:341, 431 |
| `ALREADY_PROCESSED_NOT_CONFIRMED` | 200 rechazo | Consultar estado antes de reenviar | O | IP:342 |
| `is_valid` en `POST /status/document` | 200 | `0` si DIAN aplica regla 90 | O | QS:658 |

`DELETE /documents/{id}` **no** aplica a documentos regla 90 (**O** QS:366).

Magic sandbox `ERROR_ALREADY_PROCESSED` simula 90 (**O** MV); no reproduce warnings `ALREADY_*` (**O** MV, facturas).

## Errores específicos de autoincremento

| Situación | HTTP | Acción | Tag | Fuente |
|-----------|------|--------|-----|--------|
| `document_number` en POST | 422 | Quitar campo | O | AI:41 |
| Límite membresía en POST | 402 | Actualizar plan / membresía | O | OA:1173 |
| Sin resolución activa / `prefix` | 404 | Revisar `GET /resolutions`; enviar `prefix` (**SQ1**, **facturas:S2**) | O / S | AI:50 |
| Rango agotado | 409 | Nueva resolución DIAN | O | AI:59 |
| `uuid` POST auto, envío **validado** DIAN | 400 | No reenviar por POST; consultar estado; no otro consecutivo | O | AI:69 |
| `uuid` POST auto, **sin respuesta** DIAN definitiva | 400 | `GET /documents/{uuid}`; esperar; no nuevo POST | O | AI:70 |
| `uuid` POST auto, **procesado no validado** | 400 + `data` | `PATCH` con `shipping_history_uuid` | O | AI:71, AI:91 |
| `uuid` POST auto, **sin envío** asociado | 400 | No reenviar por este endpoint (nuevo POST consumiría consecutivo) | O | AI:72 |
| PATCH, envío inexistente | 404 | Verificar uuid envío | O | AI:235 |
| PATCH, ya validado | 400 | No reenviar (**facturas:C2**, **CQ4**) | C | AI:244, CE (**CQ4**) |
| PATCH, `uuid` body ya en otro documento | 409 | Consultar documento existente o uuid nuevo | C | BF:134 (**CQ4**) |
| PATCH, en transmisión / 98 previo | 409 `DOCUMENT_IN_TRANSMISSION` / `DOCUMENT_IN_VALIDATION` | Consultar estado; no reenvío paralelo | C | AI:246, IP (**CQ4**) |
| PATCH, DIAN no consultable | 503 `DIAN_STATUS_UNAVAILABLE` | Reintentar mismo envío (backoff) | C | AI:246 (**CQ4**) |
| PATCH, posible envío | 500 `DOCUMENT_POSSIBLY_SENT` | `GET /documents/{uuid}` | C | AI:246, IP (**CQ4**) |
| `resend`, envío inexistente | 404 | Verificar uuid envío | O | AI:329 |
| `resend`, ya validado | 400 | No reenviar | O | AI:338 |
| `resend`, en cola | 400 | Esperar; no `resend`/PATCH paralelo | O | AI:340 |
| `resend`, transmisión paralela | 409 `DOCUMENT_IN_TRANSMISSION` | Consultar antes de reintentar | O | AI:342 |

**OA** documenta errores HTTP completos solo en `PATCH`/`POST` de **invoices** (y **402**/**422** en **adjustment-notes** **POST**); el resto de rutas autoincrement solo declaran **200** (**CQ4**). Implementar según **AI** + **IP** + **BF**, no solo **OA**.

## Consultas y DELETE

| Situación | HTTP | Acción | Tag | Fuente |
|-----------|------|--------|-----|--------|
| `GET /documents/{uuid}` no existe | 200 `null` o 404 | Normalizar «no encontrado» (**CQ2**) | C | QS, OA |
| `GET /status` sin coincidencia | 404 | Revisar filtros; `number` con prefijo (**OA:2934**, **QS:742**) | O | QS:806, OA:2934 |
| `POST /status/zip/{trackId}` sandbox | 403 `NOT_AVAILABLE_IN_SANDBOX` | No usar en sandbox; consultar estado del envío | O | OA:2814, QK:466 |
| `POST /status/document/test/{trackId}` sandbox | 403 `NOT_AVAILABLE_IN_SANDBOX` | Idem | O | OA:2861, QK:479 |
| `POST /status/zip` o `…/test` sin documento | 404 | Verificar `trackId` | O | OA:2818, OA:2865 |
| `DELETE` id inexistente | 404 | Verificar `id` numérico | O | QS:412, OA |
| `DELETE` validado | 400 | No eliminar; anular con nota si aplica | O | QS:413 |
| `DELETE` pendiente DIAN | 400 | Consultar; no eliminar | O | QS:414 |
| `DELETE` en transmisión | 409 `DOCUMENT_IN_TRANSMISSION` | Consultar estado | O | QS:415 |
| `DELETE` cambio concurrente | 409 (sin `code`) | Consultar estado antes de reintentar | O | QS:416 |
| PDF/XML trackId ajeno | 404 | Verificar tenant y clave | O | QS:491 |
| XML plan FREE | 403 | Actualizar plan | O | QS:509 |
| `sendmail` sin destinatario o ≤10 chars | 400 | Indicar al menos un correo válido | O | ES:221 |
| `sendmail` consumidor final / nómina / límite destinatarios / ningún envío | 400 | Corregir destinatarios o tipo de documento | O | ES:225-229 |
| `sendmail` destinatario inválido o en supresión | 400 | Bloquea **todo** el envío antes de buscar `trackId` | O | ES:236-247 |
| `sendmail` `trackId` inexistente | 404 | Verificar CUFE/CUDE | O | ES:222-224 |
| `sendmail` espacios en `email_to` | 500 | Sanitizar lista (sin espacios) | O | ES:230 |
| `sendmail` no validado | 409 | Solo documentos validados | O | ES:223 |
| `sendmail` cola en proceso | 409 | Esperar; reintentar más tarde | O | ES:227 |

Tabla HTTP general (401, 429, 422…): [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md).

## Warnings post-emisión (sin reenvío DIAN)

| `code` | Acción | Tag | Fuente |
|--------|--------|-----|--------|
| `PDF_NOT_GENERATED` | `POST /documents/pdf/{trackId}?regenerate=1` | O | IP, RJ |
| `EMAIL_NOT_SENT` | `POST /documents/sendmail/{trackId}` (body **CQ7**) | O | RJ |
| `ATTACHED_DOCUMENT_NOT_GENERATED` | `POST /documents/attached/{trackId}` | I | QS, IP |
| `ATTACHMENTS_NOT_LINKED` | Revisar adjuntos; no reenviar si el documento es válido | O | IP:339, RJ:249 |

Autorización **00** puede llegar **sin** clave `warnings` en sandbox (**SQ7**).

## Tabla de decisión — emisión segura (manual y autoincremento)

| Respuesta / estado | ¿Transmitió a DIAN? | ¿Cambiar consecutivo? | Siguiente paso | Tag |
|--------------------|---------------------|----------------------|----------------|-----|
| 200 + IsValid true + 00 | Sí, aceptado | No | Persistir CUFE/CUDE; descargas | O |
| 200 + StatusCode 98 | En cola | **No** | Poll; ver sección 98 | O |
| 200 + IsValid false (rechazo fiscal) | Sí, rechazado | No | Manual: mismo `document_number`; Auto: **PATCH** | O |
| 422 | No (pre-DIAN) | No (mismo uuid si no registró) | Corregir JSON | O |
| 400 uuid auto validado | Sí / ya autorizado | **No** nuevo POST | Consultar; no reemitir por POST | O |
| 400 uuid auto sin respuesta DIAN | Incierto | No | `GET /documents/{uuid}`; poll | O |
| 400 uuid auto no validado | Rechazado previo | No | **PATCH** con `shipping_history_uuid` | O |
| 400 uuid auto sin envío | Registrado sin envío | No nuevo POST | Acción siguiente **no documentada** | N |
| 400 ya validado | Ya autorizado | **No** reemitir | Consultar; usar doc existente (**facturas:C2**; **CE:751** «siguiente número») | C |
| 409 `DOCUMENT_IN_TRANSMISSION` | Paralelo | No | Consultar estado (bloqueo ≤5 min si proceso interrumpido) | O |
| 409 `DOCUMENT_IN_VALIDATION` | Anterior en 98 | No | Poll DIAN | O |
| 409 o **200**+warning `ALREADY_AUTHORIZED_OTHER_CONTENT` | Conflicto contenido | **Sí** (siguiente número) | Consultar autorizado | O |
| 409 rango agotado (auto) | No | N/A | Nueva resolución | O |
| 503 `DIAN_STATUS_UNAVAILABLE` | No confirmado | No | Reintentar mismo número/payload | O |
| 500 `DOCUMENT_POSSIBLY_SENT` | Posiblemente sí | **No** sin consulta | `GET /documents/{uuid}` | O |
| 504 / timeout cliente | Desconocido | **No** sin consulta | `GET /status` o `GET /documents/{uuid}` | O |
| `validation_state` PENDING_REVALIDATION | Incierto | No | Poll como 98 | O |
| `validation_state` VALID | Sí | No | Descargas / archivo | O |
| Warning `ALREADY_AUTHORIZED_RECOVERED` | Recuperado | No | Persistir; no cobra plan | O |
| Warning `ALREADY_PROCESSED_NOT_CONFIRMED` | Incierto | No hasta consulta | `POST /status/document` | O |
| Tras éxito, solo PDF/correo falló | Doc válido | No | Endpoints descarga/correo | O |

## Idempotencia (resumen)

| Mecanismo | Comportamiento | Tag | Fuente |
|-----------|----------------|-----|--------|
| `uuid` body en manual | Reintento mismo documento; 409 si uuid en otro doc | O | BF |
| `uuid` en POST autoincrement | 400 si ya usado; mensaje según estado (**AI**); no consume otro consecutivo salvo nuevo POST | O | AI |
| `uuid` body si falla **antes** de transmitir | Se libera; puede reutilizarse en nuevo intento | O | BF:136 |
| PATCH autoincrement | Mismo número reservado | O | AI |
| Nuevo POST autoincrement tras fallo transmitido | **Evitar**; consume consecutivo nuevo | O | AI:36 |
| Integración coral — HTTP mutaciones | `follow_redirects: false`; `retry: false` en mutaciones; verificación por doble señal (respuesta de emisión **y** consulta UUID/listado **antes y después**) ante ambigüedad; regla de oro ante cambio de consecutivo (**AG:53**) | I | OV, AG:53 |
| Integración coral — estados locales | PostgreSQL: `draft`, `queued`, `submitting`, `authorized`, `rejected`, `unknown`; cola `claim`/`lease`/`heartbeat` con token de `claim`; `submitting` → `unknown` ante timeout/cola caída/fallo del job hasta evidencia externa (nunca a `rejected` ni reintento automático de emisión) | I | OV |

Huecos en numeración automática: **O** AI:35.