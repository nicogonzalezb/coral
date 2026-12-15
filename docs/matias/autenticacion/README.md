# Autenticación, tokens, registro y perfil — API Matías (UBL 2.1 / DIAN Colombia)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Documentación para agentes que implementen el adaptador del proveedor (crate `infra`) hacia Matías (LOPEZSOFT). Alcance: **credenciales** (`POST /auth/login`, logout, usuario actual), **Personal Access Tokens (PAT)**, **registro** (`POST /register`), **verificación y recuperación de correo/contraseña**, **cabeceras** y **`client_uuid` (Casa de Software)**, **perfil** de usuario.

**Fuera de alcance:** configuración de empresa (`GET/PUT /company/*`, clientes, logos, resoluciones); emisión y consulta de documentos (ver [facturas](../facturas/README.md)); webhooks; membresías; RADIAN salvo mención del scope `reception-connector` en PAT.

## Tags y siglas de fuente

| Tag | Significado |
|-----|-------------|
| **O** | Oficial (documentación Matías) |
| **I** | Inferido (origen indicado en celda) |
| **S** | Verificado en pruebas previas (sandbox o producción; ambiente y fecha en texto o fila **SA**); detalle en [contradicciones.md](contradicciones.md) |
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
| **PM** | [sandbox-quickstart.postman_collection.json](https://docs.matias-api.com/sandbox-quickstart.postman_collection.json) |
| **PMv3** | [Postman Documenter v3](https://documenter.getpostman.com/view/8699065/2s9YyvBLby) |
| QK | [docs/sandbox/quickstart.md](https://docs.matias-api.com/docs/sandbox/quickstart.md) |
| IA | [docs/endpoints/intro-auth.md](https://docs.matias-api.com/docs/endpoints/intro-auth.md) |
| ES | [docs/endpoints/email-sending.md](https://docs.matias-api.com/docs/endpoints/email-sending.md) |
| **DI** | [docs/intro.md](https://docs.matias-api.com/docs/intro.md) |
| **MH** | [docs/endpoints/memberships-health.md](https://docs.matias-api.com/docs/endpoints/memberships-health.md) |
| **PF** | [docs/endpoints/profile.md](https://docs.matias-api.com/docs/endpoints/profile.md) |
| **CM** | [docs/endpoints/company.md](https://docs.matias-api.com/docs/endpoints/company.md) (solo `client_uuid` y Casa de Software / sub-cuentas) |
| **PK** | [ai/packs/quickstart-auth-sandbox.md](https://docs.matias-api.com/ai/packs/quickstart-auth-sandbox.md) |
| **OV** | Evidencia previa del equipo (rescate repo interno); fechas en texto cuando aplica |

**Qué fuente manda** cuando difieren (igual que [facturas](../facturas/README.md)):

1. Comportamiento real en sandbox (**S**) para decidir implementación.
2. **OA** para rutas, métodos, códigos HTTP y nombres de schema.
3. **AG/SK** para idempotencia y reintento en emisión (esta sección enlaza; no repite).
4. **IA/PF** para flujos de auth, mensajes y ejemplos de login/PAT.
5. **RJ** para tabla HTTP general y rate limit **90/min**.
6. **PM/PMv3** solo para contrastar respuestas reales (**CA8**, **CA9**).
7. **CM** solo para semántica de `client_uuid` en multi-tenant.

Toda divergencia se registra en [contradicciones.md](contradicciones.md).

## Ambientes y URLs

Ver [facturas/README.md — Ambientes](../facturas/README.md#ambientes). Rutas de esta sección viven bajo `{{url}}` = `https://sandbox-api.matias-api.com/api/ubl2.1` en sandbox.

| Recurso | Sandbox | Producción (referencia) | Tag | Fuente |
|---------|---------|-------------------------|-----|--------|
| API (`{{url}}`) | `https://sandbox-api.matias-api.com/api/ubl2.1` | URL entregada al contratar; evidencia **SA4**: `https://api-v2.matias-api.com/api/ubl2.1` respondió **200** en `GET /auth/user` (**2026-09-16**–**2026-10-02**); `api.matias-app.com` sin DNS; ver [facturas:C11](../facturas/contradicciones.md), [facturas:S4](../facturas/contradicciones.md) | C / S | QK, OV (**CA22**, **SA4**) |
| Portal web | `https://sandbox-auth.matias-api.com/` | Evidencia **SA5** (**2026-10-02**): `https://auth-v2.matias-api.com` vs **DI:90** (**CA20**) | C / S | AG, QK, OV (**CA20**, **SA5**) |

Cuentas y tokens de sandbox y producción son **independientes** (**O** QK, AG; la colección **PM** describe otro flujo, **CA21**).

En sandbox, las respuestas incluyen `X-MATIAS-Environment: sandbox` (**O** QK:412-415). En producción (**OV**, **2026-10-02**) esa cabecera no se observó. El contenido del token no identifica el ambiente: validar `base_url` contra el ambiente configurado. Ante rutas sin el prefijo `/api/ubl2.1`, la API puede responder **302** HTML **aunque** se envíe `Accept: application/json` (**SA6**, **CA22**): no seguir redirecciones con `Authorization: Bearer`.

## Cabeceras (resumen operativo)

En endpoints **privados** de esta sección y en emisión:

```http
Authorization: Bearer TOKEN
Content-Type: application/json
Accept: application/json
```

| Cabecera / query | Uso en auth | Tag | Fuente |
|------------------|-------------|-----|--------|
| `Authorization: Bearer TOKEN` | PAT u OAuth2 (`access_token` de login) | O | IA, OA |
| `Accept: application/json` | Sin ella, **401**/**422** pueden devolver **302** HTML en lugar de JSON | O | AG, IA, RJ |
| `X-MATIAS-Environment` (respuesta) | Valor `sandbox` en sandbox; ausente en producción en prueba **2026-10-02** | O / S | QK:412-415, OV (**SA7**) |
| `X-RateLimit-Limit` / `X-RateLimit-Remaining` (respuesta) | Observadas en **200** sandbox (**2026-09-17**): límite **90**, decremento por petición, recuperación en minutos; no documentadas para el límite general | S | OV (**SA10**) |
| `?client_uuid=` | Casa de Software: operar sobre usuario/tokens de una sub-cuenta; ver tabla siguiente | O | IA, CM |

Interpretación de **401**/**403** en documentos: ver [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md) (tabla HTTP genérica, **O** RJ).

### `client_uuid` (multi-tenant)

| Contexto | Comportamiento | Tag | Fuente |
|----------|----------------|-----|--------|
| Emisión y mayoría de API privada | Token de la Casa de Software + `?client_uuid=` del cliente (**CM**: valor = `uuid` de `GET /company/customers` o alta `POST /company/{uuid}/customer`) | O | QS, CM |
| Endpoints `/company/customers*` (listado, alta, etc.) | **Nunca** enviar `client_uuid` ni `companyId` en query/body: la Casa de Software actúa por el token; el cliente va en `{uuid}` de ruta (**CM:404-405**) | O | CM |
| `client_uuid` mal formado en contexto empresa | `uuid` inexistente → **404**; `id` numérico en lugar de `uuid` → **500**; relación inactiva → **403** (**CM:149-153**) | O | CM |
| `POST /register` | `client_uuid` se **ignora** | O | OA |
| PAT (`/tokens/*`) | Gestiona tokens del usuario de la sub-cuenta si se envía `client_uuid` | O | IA |
| `GET /profile`, `GET /profile/types` | **PF:** no usan `client_uuid`; **OA** declara `client_uuid` opcional en `/profile/types` (**CA14**) | C | PF, OA (**CA14**) |
| `PUT /profile/*` | Sí aceptan `client_uuid` para actualizar usuario de la sub-cuenta | O | PF |
| `GET /auth/logout`, `GET /auth/user`, `POST /forgot-password` | **OA** declara `client_uuid` opcional; **IA** no lo documenta en logout/user/forgot (**CA14**) | C | OA, IA (**CA14**) |
| `POST /auth/login` | **OA** declara `client_uuid` opcional; **IA** no lo documenta en login | C | OA, IA (**CA14**) |

Crear sub-cuentas: `POST /company/{uuid}/customer` (**fuera de alcance**; resumen en **CM**). No usar `POST /register` con `company_id` (**422**, **O** OA).

## Modos de autenticación

| Modo | Obtención | Vigencia por defecto | Revocación | Uso coral | Tag | Fuente |
|------|-----------|----------------------|------------|-----------|-----|--------|
| **PAT** | `POST /tokens` (requiere token previo) | 90 días (`expires_in_days` 1–365) | `DELETE /tokens/{id}`, `POST /tokens/revoke-all` | **Recomendado** servidor a servidor | O | IA, AG |
| **Login (OAuth2)** | `POST /auth/login` | 90 días (`expires_at`) | `GET /auth/logout` (solo ese token) | Portales / onboarding manual | O | IA |
| Scope `reception-connector` | `POST /tokens` con `scopes` | Igual PAT | Rotación automática de PAT previos con ese scope | Solo conector RADIAN; no para facturación coral | O | IA, CE |

**Seguridad (coral):** el valor `TOKEN` / `access_token` / `dataRecords.data.token` es un secreto. Persistir en almacén seguro por tenant (cifrado, variable de entorno, no repo). No registrar en logs ni exponer en errores al cliente. Tras crear PAT, guardar de inmediato: **no** hay segunda lectura (**O** IA).

**Refresh token / 2FA:** no documentados en fuentes consultadas (**N**, **CA13**).

## Flujo típico (integración B2B)

1. **Cuenta sandbox** — `POST /register` en sandbox **o** portal `https://sandbox-auth.matias-api.com/` (**O** QK).
2. **Verificar correo** — enlace del correo (`GET /verify-email/...`) o `POST /email/verification-notification` (**O** IA; varias rutas **no OA**, **CA11**).
3. **Token de sesión** — `POST /auth/login` → `access_token` (**C** **CA1**: rechazos en **404**, no 401).
4. **PAT** — `POST /tokens` → persistir `dataRecords.data.token` (**C** **CA8**/**CA9** vs **PM**).
5. **Emitir** — ver [facturas/README.md](../facturas/README.md) con `Authorization: Bearer TOKEN` y `client_uuid` si aplica.

Sub-cuentas de clientes: el cliente creado con `POST /company/{uuid}/customer` puede hacer login **sin** verificación de correo (**O** CM, IA).

## PAT — límites y operación

| Regla | Detalle | Tag | Fuente |
|-------|---------|-----|--------|
| Creaciones / día | Máx. **10** por usuario; HTTP **429** con `retry_after` (segundos) | O | IA, OA |
| Valor del PAT | Solo en respuesta **201** de `POST /tokens` | C | IA, PMv3 (**CA8**, **CA9**) |
| Listado | Solo tokens **vigentes** (sin revocados ni vencidos); incluye sesiones login (`name` `Login - {correo}`) | O | IA |
| Revocar todos | `POST /tokens/revoke-all` deja activo el token de la petición | O | IA |
| Rate limit API | **90** peticiones/minuto por usuario autenticado o por IP sin token; `429` `Too Many Attempts.` + `Retry-After` | O | RJ:48 |

## Perfil

`GET /auth/user` ≡ `GET /profile` (**O** IA, PF; **GET /profile** ausente en **OA**, **CA5**). Catálogo de tipos: `GET /profile/types`. Actualización de correo: `PUT /profile/update-email` (re-verificación; PAT vigentes siguen funcionando, **PF:211**). Avatar: `PUT /profile/{id}/image`. **`PUT /profile/{id}` no persiste nombre, apellido ni avatar** (**O** PF advertencia, **CA6**).

## Índice

| Archivo | Contenido |
|---------|-----------|
| [endpoints.md](endpoints.md) | Rutas auth, registro, correo, PAT y perfil |
| [payload.md](payload.md) | Cuerpos, respuestas y ejemplos |
| [errores-y-reintentos.md](errores-y-reintentos.md) | HTTP, login 404, PAT 429, rate limit, scope |
| [contradicciones.md](contradicciones.md) | CA1–CA25, SA1–SA10 |