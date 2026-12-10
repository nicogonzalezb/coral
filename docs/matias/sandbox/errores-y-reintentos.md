# Errores, HTTP y reintento — sandbox

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Emisión (409, `DOCUMENT_POSSIBLY_SENT`, idempotencia `uuid`, tabla HTTP amplia): [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md). Auth y PAT: [autenticacion/errores-y-reintentos.md](../autenticacion/errores-y-reintentos.md). Configuración empresa/certificado: [empresa-configuracion/errores-y-reintentos.md](../empresa-configuracion/errores-y-reintentos.md).

## Rate limiting (sandbox y global)

| Ámbito | Límite | Respuesta | Cabeceras | Reintento | Tag | Fuente |
|--------|--------|-----------|-----------|-----------|-----|--------|
| API general | **90** req/min por usuario o por IP | **429** `{"message":"Too Many Attempts."}` | `Retry-After` en **429** (**O** RJ:48, espejo LL:16441); `X-RateLimit-*` en **200** (**O** packs/radian-bulk-webhooks:6785, **S** **autenticacion:SA10**, **SB1**) | Esperar `Retry-After`; si falta, **60** s + backoff | O | RJ:48, LL:16441, SB1 |
| `POST /register` | Cuenta al límite general | **429** | Idem | Espaciar registro automático | O | RJ:48 |
| `POST /tokens` | 10 / usuario / día | **429** + `retry_after` | **O** OA:2294-2315 | Esperar segundos indicados | O | IA, OA |
| Envíos masivos / lotes | Límites extra | **429** propio | Según **RJ** | Ver **RJ** (límites de lotes) | O | RJ |

`POST /register` en pruebas de integración debe respetar el mismo techo que emisión (**O** RJ).

## Onboarding y auth (sandbox)

| Situación | HTTP | Acción | Tag | Fuente |
|-----------|------|--------|-----|--------|
| Login sin verificar correo | **404** mensaje verificación | `POST /email/verification-notification` | O | QK:99 |
| Catálogo inexistente en registro (`country_id`, `city_id`, `tax_level_id`, etc.) | **400** dato inválido; no se crea cuenta | Corregir IDs contra glosario | O | DI:351 |
| Registro duplicado email/NIT | **422** `errors` | No repetir; reenviar verificación si 500 post-registro | O | DI, OA |
| 500 tras registro por fallo email | **500** pero cuenta creada | `verification-notification`, no otro `register` | O | DI |
| PAT creado | **201** | Guardar token al instante | O | QK |

## `NOT_AVAILABLE_IN_SANDBOX` (403)

| Causa | Rutas | Reintento | Tag | Fuente |
|-------|-------|-----------|-----|--------|
| Consulta SOAP DIAN en sandbox | `/acquirer`, `/numbering-range`, `/exchange-emails`, `POST /status/zip/*`, `POST /status/document/test/*` | Usar alternativa `how_to_proceed` en cuerpo; **no** reintentar igual | O | QK:472-480 |

No confundir con **403** de plan (PDF/XML) o scope PAT: ver facturas y autenticacion.

## URL base incorrecta

| Situación | HTTP | Acción | Tag | Fuente |
|-----------|------|--------|-----|--------|
| Petición al host sandbox sin `/api/ubl2.1` (p. ej. `/invoice` en raíz) | **302** HTML | Usar `https://sandbox-api.matias-api.com/api/ubl2.1/...`; **no** seguir redirecciones automáticas con `Authorization: Bearer` ([autenticacion:CA22](../autenticacion/contradicciones.md), [autenticacion:SA6](../autenticacion/contradicciones.md)) | S | OV, 2026-09-17 |

## Magic values y reintento seguro

| Escenario | HTTP / señal | Reintento | Tag | Fuente |
|-----------|--------------|-----------|-----|--------|
| Rechazo DIAN simulado (`ERROR_*` excepto 500/timeout) | **200** `IsValid: "false"`, `99` | Corregir payload o header | I | MV |
| `ERROR_500` / `ERROR_TIMEOUT` | **500** `DOCUMENT_POSSIBLY_SENT` | **No** reemitir otro número; `GET /documents/{uuid}` o `GET /status` | O | MV:88-89, AG |
| `ERROR_DUPLICATE` / regla 89 | HTTP documentado solo vía matriz **MV** (no fija código HTTP aquí) | Probar idempotencia; en prod ver regla 90 | I | MV:82 |
| `ERROR_ALREADY_PROCESSED` (magic) | **200** regla **90** sin warnings | En sandbox **no** hay `ALREADY_*` (**SB2**) | O | MV:125 |
| `CERT_EXPIRED` / `CERT_NEAR_EXPIRY` | Error firma / avisos | Renovar certificado; en sandbox `GET /certificate` | O | MV:185-186, TC |
| Sin magic (happy path) | **200** código `00` | Persistir CUFE/CUDE | O | MV:219 |

Warnings `ALREADY_AUTHORIZED_OTHER_CONTENT` / `ALREADY_PROCESSED_NOT_CONFIRMED`: **producción** (**RJ:254**; ver [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md)); usar `ERROR_ALREADY_PROCESSED` en sandbox solo para aproximar regla 90 sin conciliación.

## Regla 90 y documento ya validado

| Ambiente | Comportamiento | Tag | Fuente |
|----------|----------------|-----|--------|
| Producción | HTTP **400** si número ya validado; regla **90** con avisos `ALREADY_*` al conciliar | O | RJ:276-302 |
| Sandbox (magic `ERROR_ALREADY_PROCESSED`) | HTTP **200**, `IsValid: "false"`, **sin** `ALREADY_*` | O | MV:125-127 |

Emisión duplicada en pruebas: usar **uuid** nuevo por intento; para probar colisión, reusar mismo `document_number` con magic o tras autorización previa (**I**, AG).

## Habilitación `run-test`

| Error | HTTP | Reintento | Tag | Fuente |
|-------|------|-----------|-----|--------|
| Software inexistente | **404** | Corregir `software_id` | O | SW:534 |
| Sin `testsetid` o proceso ya en curso | **400** (**OA:797-798**) vs **500** (**SW:535-536**) — **CB10** | No reintentar ciego; configurar `testsetid`; poll `GET /software/test/{id}` | C | OA, SW, **CB10** |
| Éxito iniciado | **200** `process_id` | `GET /software/test/{id}` sin re-POST hasta fin | O | SW:522-528 |

## Cómo probar sin consumir cupo de documentos

| Acción | ¿Cuenta documento? | Notas | Tag | Fuente |
|--------|-------------------|-------|-----|--------|
| Catálogos públicos `GET /document-type`, etc. | No | Ver [catalogos](../catalogos/README.md) | O | QK |
| Auth, perfil, `GET /certificate`, `GET /resolutions` | No | | O | QK |
| `GET /pki/test-ca.crt` | No | **N** OA | O | TC |
| Emisión happy path | Sí | Bolsa 5000 sandbox | O | QK |
| Magic value rechazo | **N** no documentado si consume cupo | Asumir que sí si la API persiste envío (**I**) | I | — |

## Evitar duplicados en integración

1. Generar **`uuid` UUID v4** por envío (**O** AG).
2. Tras **500** `DOCUMENT_POSSIBLY_SENT` o timeout, consultar antes de cambiar consecutivo (**O** AG).
3. En autoincremento, no re-POST con mismo `uuid`; usar `PATCH` según **AI** ([facturas](../facturas/errores-y-reintentos.md)).
4. En sandbox, separar datos de prueba por prefijo/resolución de sandbox para no colisionar manualmente.

## Límites de membresía sandbox

Bolsa **5.000** documentos/año en la cuenta principal sandbox tras registro (**O** QK:94, OA:4916; producción FREE **100** docs: **DI:289**, [autenticacion:SA2](../autenticacion/contradicciones.md)). Sub-cuentas creadas por desarrollador en sandbox reciben plan FREE (**100** docs/año, **OA:6790**); revisar tope diario plan FREE (**429**, **DI:677**). Agotamiento: **402** al emitir (ver **RJ:43**, **DI:668**). Consulta saldo: `GET /memberships/summary` (fuera de detalle aquí; paridad **QK**).