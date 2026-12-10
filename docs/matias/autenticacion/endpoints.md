# Endpoints — autenticación, tokens, registro y perfil

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Rutas relativas a `https://sandbox-api.matias-api.com/api/ubl2.1` (sandbox) o `{{url}}` (producción). Prefijo `/api/ubl2.1` omitido como en la documentación Matías.

Cabeceras en privados: ver [README.md](README.md). Tabla HTTP amplia: [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md).

## Autenticación (sesión)

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|---------------------|-------------------|-----|--------|
| POST | `/auth/login` | Obtener `access_token` | Body: `email`, `password`; opc. `remember_me`. Query: `client_uuid` en **OA** | 200: `access_token`, `token_id`, `user`, `expires_at`, `success`; rechazos negocio **404** `message`; validación **422** | C | OA, IA (**CA1**, **CA2**, **CA14**) |
| GET | `/auth/logout` | Revocar el token usado | `Authorization`; **OA** declara `client_uuid` opc. (**IA** no) | 200: `message` (y `success` en **IA**/**PMv3**; **OA** sin `success`, **CA24**); **401** sin token; **500** (**OA**) | C | OA, IA (**CA14**, **CA24**) |
| GET | `/auth/user` | Usuario del token | `Authorization`; **OA** declara `client_uuid` opc. (**IA** no) | 200: `dataRecords.data[]` usuario; **401** `Unauthenticated.` | C | OA, IA (**CA14**) |

- Login es **público** (sin `Authorization`).
- **`remember_me`:** aceptado; **no** cambia vigencia del token (**O** IA:78).
- Equivalencia con perfil: `GET /auth/user` = `GET /profile` (**O** IA, PF).

## Registro

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|---------------------|-------------------|-----|--------|
| POST | `/register` | Cuenta principal DESARROLLADOR + empresa | `first_name`, `last_name`, `company_name`, `email`, `password`, `password_confirmation`, `dni`; opc. dirección, catálogos, `trade_name` (**DI:273**, no **OA**) | 200 (no 201): `message`, `success`; **sin** token; correo sin verificar; **400** catálogo inválido; **422** si `company_id`; **429** throttle; **500** fallo envío correo (cuenta creada) | O | OA, QK, DI |

- `dni`: solo dígitos, máx. 15, único; `dv` calculado (**O** OA); validación laxa en sandbox (**SA3**).
- Sandbox: **5.000** documentos por 1 año (**O** QK:94, OA:4916). Producción gratuita: ver **SA2**.
- Verificación obligatoria antes de login: ver sección correo.

## Verificación de correo (público)

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| POST | `/email/verification-notification` | Reenviar correo de verificación | `email` | 200 mensaje enviado; **404** usuario; **400** ya verificado | C | IA (**no OA**, **CA11**) |
| GET | `/verify-email/{id}/{hash}` | Confirmar correo (enlace del email) | Query firmada `expires`, `signature` (generada por API) | Redirección a login si OK; **403** firma inválida; **404** usuario | C | IA (**no OA**, **CA11**) |

Límite enlace: hasta **6** intentos por minuto (**O** IA:358).

## Recuperación de contraseña (público)

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| POST | `/forgot-password` | Enviar enlace (vence 60 min) | `email`; **OA** declara `client_uuid` opc. (**IA** no, **CA14**) | 200 `success`, `message`; **422** email desconocido o espera | C | OA, IA (**CA14**) |
| POST | `/reset-password` | Nueva contraseña | `token`, `email`, `password`, `password_confirmation` (mín. 8) | 200 éxito; **422** token inválido/vencido | C | IA (**no OA**, **CA12**) |

## Personal Access Tokens (PAT)

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| GET | `/tokens` | Listar tokens vigentes | `Authorization`; `client_uuid` opc. | 200: `dataRecords.data[]`, `total`; **401** | C | OA, IA (**CA3**) |
| POST | `/tokens` | Crear PAT | `name`; opc. `description`, `expires_in_days`, `scopes` | **201**: `dataRecords.data.token` (una vez), `token_id`; **429** límite diario; **422** | C | OA, IA, PMv3 (**CA4**, **CA8**) |
| GET | `/tokens/{id}` | Detalle token | `id` = `token_id`; `client_uuid` opc. | 200: `dataRecords.data` (objeto); **403** otro usuario; **404** no existe o ya revocado (**IA:560**) | O | OA, IA |
| DELETE | `/tokens/{id}` | Revocar | `id`; body opc. `reason`; `client_uuid` opc. | 200 aunque ya revocado; **400** error al revocar (**OA:2552-2574**); **403**/**404** (**403** texto distinto a GET, **CA10**) | O | OA, IA (**CA10**) |
| POST | `/tokens/revoke-all` | Revocar todos salvo el actual | `Authorization`; `client_uuid` opc. | 200: `dataRecords.data.revoked_count`; **500** (**OA**) | O | OA, IA |

- Path param: **OA** usa `{id}`; **IA** dice `{token_id}` — mismo valor (**O** IA:532).
- Scope admitido: `reception-connector` (**O** OA, IA); solo permite `GET /events/mailbox/address`, `POST /events/import-excel` y `POST /events/import-bulk-keys` (**O** IA:596-598); otras rutas **403** con `reason_code: "TOKEN_SCOPE_FORBIDDEN"` (**IA:598**, **CE:759**).
- **PM** quickstart asume **200** (**CA8**) y campo raíz `token` en PAT (**CA9**); priorizar **IA** + **PMv3**.

## Perfil

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| GET | `/profile` | Datos del usuario del token | `Authorization` (**sin** `client_uuid`) | 200: `dataRecords.data[]`; **401** | C | PF, PMv3 (**no OA**, **CA5**) |
| GET | `/profile/types` | Catálogo `type_id` / `user_type_name` | `Authorization` (**PF:** sin `client_uuid`; **OA** opc., **CA14**) | 200: lista tipos (**C** forma `records` vs `data`) | C | OA, PF (**CA7**, **CA14**) |
| PUT | `/profile/{id}` | Actualizar nombre/apellido (no persiste; ver **CA6**) | `id` usuario; body **`records`** JSON stringificado (**PF**); **OA** schema plano distinto | 200; **PF:** no persiste nombre/apellido/avatar; **400** si `{id}` no coincide | C | OA, PF (**CA6**, **CA15**, **CA18**) |
| PUT | `/profile/update-email` | Cambiar correo | `email`; `client_uuid` opc. | 200; correo sin verificar; PAT/sesiones ya emitidos **siguen válidos** (**PF:211**); campos en `dataRecords.data` | O | OA, PF |
| PUT | `/profile/{id}/image` | Avatar Base64 | `records` con `id`, `imgdata`, `imgname` (omitir `id` en `records` → sube archivo sin actualizar perfil, **PF:283**) | 200 devuelve usuario **previo** al cambio; consultar `GET /profile` para `avatarUrl` (**PF:387**) | C | OA, PF (**CA17**) |

Tipos de usuario (resumen, **O** PF:75-81): `1` ADMINISTRADOR, `2` DESARROLLADOR (registro), `3` EMPRESA, `4` USUARIO, `5` CLIENTE (sub-cuenta Casa de Software).