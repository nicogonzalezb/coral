# Errores, HTTP y reintento — autenticación y tokens

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Emisión de documentos (409, `DOCUMENT_POSSIBLY_SENT`, warnings `ALREADY_*`, idempotencia por `uuid`): [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md). Aquí solo auth, registro, PAT y perfil.

## Cabecera `Accept`

Sin `Accept: application/json`, varios endpoints devuelven **302** HTML en lugar de JSON (**O** AG, IA). El adaptador coral debe enviar siempre `Accept: application/json` en login, PAT y perfil.

## Rate limiting

| Ámbito | Límite | Respuesta | Reintento | Tag | Fuente |
|--------|--------|-----------|-----------|-----|--------|
| API general | **90** req/min por usuario autenticado o por IP si no hay token | **429** `Too Many Attempts.` + `Retry-After` (**RJ:48**, **OA:5101-5103**) | Esperar `Retry-After`; si falta, esperar **60** s (**I**); backoff exponencial | O / I | RJ:48, OA |
| Cabeceras `X-RateLimit-*` en **200** | Ventana corta observada en sandbox (**SA10**) | Complemento diagnóstico; no sustituye **429** | — | S | OV (**SA10**) |
| `POST /tokens` | **10** creaciones / usuario / día | **429** `success: false`, `retry_after` (segundos), mensaje límite diario | Esperar `retry_after`; no spamear creación de PAT | O | IA, OA |
| `GET /verify-email/...` | **6** intentos / minuto | no documentado código exacto | Espaciar reintentos de enlace | O | IA:358 |
| Emisión / bulk / RADIAN | Límites adicionales | Varios **429**; en bulk plan FREE puede faltar `Retry-After` (**OA:504-507**, ámbito bulk) | Ver facturas / eventos | O | RJ, CE, OA |

`POST /register` y login público cuentan contra el límite general (**O** RJ:48).

## `POST /auth/login`

| HTTP | `message` / cuerpo | Causa | Reintento seguro | Tag | Fuente |
|------|-------------------|-------|------------------|-----|--------|
| **200** | `access_token` | Éxito | N/A | O | IA |
| **404** | `Credenciales inválidas.` | Email o password incorrectos | No reintentar en bucle; corregir credenciales | O | IA |
| **404** | `El correo electrónico no ha sido verificado...` | Tras `POST /register` o cambio de email | `POST /email/verification-notification` | O | IA, AG |
| **404** | Usuario/empresa inactiva, sin perfil, etc. | Ver tabla **IA:162-169** | Soporte / admin | O | IA |
| **422** | `errors.email` / `password` | Validación | Corregir body | O | IA |
| **500** | Error interno; `reference` puede aparecer en errores controlados (**RJ:93-94**); **OA** login **500** sin schema con `reference` | Transitorio | Reintento limitado con backoff (**N** idempotencia login); si hay `reference`, indicarlo a soporte | O | OA, RJ |

**CA1:** rechazos de autenticación usan **404**, no **401**. **401** aplica cuando ya hay Bearer inválido en rutas protegidas.

## Rutas con Bearer (PAT, perfil, logout)

| HTTP | Cuerpo típico | Causa | Acción | Tag | Fuente |
|------|---------------|-------|--------|-----|--------|
| **401** | `Unauthenticated.` u otro texto (**CA16**, p. ej. **CE:44-51**) | Sin token, expirado, revocado u otro ambiente (**SA9** **2026-09-29**: sin distinguir causa en respuesta) | Nuevo login o PAT; discriminar solo por HTTP **401**; no loguear el token | C / S | IA, RJ, CE, OV (**CA16**, **SA9**) |
| **403** | `Token does not belong...` / `reason_code: "TOKEN_SCOPE_FORBIDDEN"` | PAT de otro usuario o scope `reception-connector` | PAT completo; otro usuario | O | IA:598, CE |
| **403** | Relación `client_uuid` / empresa inactiva | Cliente no asociado, relación inactiva o empresa inactiva (**CM:149-150**) | Ver **CM**; no enviar `client_uuid` en `/company/customers*` (**CM:404-405**) | O | CM |
| **404** | `Empresa no encontrada.` | `client_uuid` inexistente | Corregir UUID | O | CM:152 |
| **500** | Error interno; UUID vs id numérico | Se envió `id` numérico en lugar de `uuid` como `client_uuid` | Usar UUID de cliente | O | CM:153 |

Tras revocación (`DELETE /tokens/{id}`, logout, `revoke-all`), el valor deja de funcionar de inmediato (**O** IA).

## PAT — creación y revocación

| Situación | HTTP | Reintento | Tag | Fuente |
|-----------|------|-----------|-----|--------|
| Límite 10/día | **429** | Esperar `retry_after` | O | IA |
| Validación `name` | **422** | Corregir nombre | O | IA |
| Error servidor al crear | **500** | **OA:2322-2344:** `success`, `message`, `error` **sin** `reference`; reintento acotado; verificar listado antes de duplicar PAT | O | OA |
| `GET /tokens/{id}` token revocado o inexistente | **404** | No confundir con `DELETE` idempotente en **200** | O | IA:560 |
| `POST /tokens/revoke-all` error servidor | **500** | Reintento acotado | O | OA:2642-2660 |
| `GET /auth/logout` error servidor | **500** | Reintento acotado | O | OA:4405-4407 |
| `DELETE /tokens/{id}` — `Error al revocar token` | **400** | No reintentar ciego | O | OA:2552-2574 |
| Revocar token inexistente | **404** | No reintentar | O | IA |
| Revocar ya revocado | **200** | Idempotente | O | IA |
| `revoke-all` | **200** | Token de la petición sigue válido | O | IA |

No hay documentación de idempotency-key en `POST /tokens` (**N**).

## Registro y correo

| Situación | HTTP | Notas | Tag | Fuente |
|-----------|------|-------|-----|--------|
| Id catálogo inválido en body | **400** | Rollback; no crea cuenta; corregir ids (**OA:5058-5075**, **DI:351-358**) | O | OA, DI |
| Email o NIT duplicado | **422** | Mensajes **OA:5078** (NIT/correo; no unicidad de `company_name`); corregir body | O | OA |
| `company_id` en body | **422** | No crear sub-cuentas aquí | O | OA |
| Fallo envío correo verificación | **500** | Usuario **sí** creado sin verificar (**DI:372-374**); puede incluir `reference` (**RJ:93**); reenviar `verification-notification` | O | DI, OA, RJ |
| Cuerpo vacío o inválido | **422** | Laravel `{message, errors}` con patrón `(and N more errors)`; español (**SA8** **2026-09-16**); dominio inválido «El correo electrónico no es válido o su dominio no existe» | S | OV (**SA8**) |
| Throttle registro | **429** | Esperar `Retry-After` (límite general) | O | OA |
| `POST /email/verification-notification` — usuario inexistente o sin `email` | **404** | También si falta `email` en body (**IA:324-333**); corregir email | O | IA |
| `POST /email/verification-notification` — ya verificado | **400** | No reenviar; éxito previo fue **200** sin `success` (**IA:319-321**) | O | IA |
| `GET /verify-email/...` firma inválida | **403** | `Invalid signature.`; pedir nuevo enlace | O | IA:355 |
| `GET /verify-email/...` usuario inexistente | **404** | | O | IA:356 |

## Recuperación de contraseña

| Situación | HTTP | Reintento | Tag | Fuente |
|-----------|------|-----------|-----|--------|
| Email no registrado | **422** | No enumerar usuarios en UI | O | IA |
| Pedido muy reciente | **422** | `Por favor espere...` | O | IA |
| Token reset inválido (>60 min) | **422** | Nuevo `forgot-password` | O | IA |

## Perfil

| Situación | HTTP | Notas | Tag | Fuente |
|-----------|------|-------|-----|--------|
| `PUT /profile/{id}` nombre/apellido/avatar | **200** | No persiste (**CA6**); no usar para nombre ni avatar | C | PF |
| `PUT /profile/{id}` — `{id}` distinto | **400** | Usuario autenticado no coincide; corregir `id` | O | PF:173-180 |
| Email en uso | **422** | `update-email` | O | PF |
| Falta `records` en PUT perfil | **422** / **400** | Body mal formado o schema distinto (**CA18**) | C | PF, OA (**CA18**) |
| Sin imagen base64 / vacía | **400** | `profile/{id}/image` | O | PF |
| `{id}` path ≠ usuario del token (imagen) | **400** | `El usuario autenticado no coincide con el ID proporcionado`; corregir `id` | O | PF:434 |
| Sin `imgname` en `records` (imagen) | **500** | Corregir body (`imgname` obligatorio) | O | PF:434 |

## Integración coral

1. Almacenar PAT cifrado por tenant Matías; rotar con `POST /tokens` + revocar el anterior.
2. Cliente HTTP sin redirecciones automáticas (`follow_redirects: false`) para no reenviar `Authorization: Bearer` tras **302**/**3xx** (**SA6**, **I**).
3. Validar correspondencia explícita entre `environment` y `base_url` antes de enviar tokens: el contenido del token no identifica el ambiente (**I**).
4. Ante **401** en emisión: un reintento tras renovar token si el reloj está cerca de `expires_at`; no bucle infinito.
5. Login interactivo: surfacear **404** de correo no verificado como flujo de verificación, no como “usuario desconocido” genérico si el producto distingue casos (**I**).
6. En respuestas HTTP propias de coral hacia el cliente, **nunca** exponer el token de Matías (incluido cifrado) ni el `client_uuid` del proveedor; cubrir con prueba automatizada (**I**).