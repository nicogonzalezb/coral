# Payload — autenticación, tokens, registro y perfil

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Placeholders: correo `correo@example.com`, contraseña ficticia, `TOKEN`, `dni` `900000001`, `client_uuid` ejemplo v4 `f0456784-69c4-4789-a89b-d843ae899220`.

## `POST /auth/login`

| Campo | Tipo | Obligatorio | Notas | Tag | Fuente |
|-------|------|-------------|-------|-----|--------|
| `email` | string (email) | Sí | | O | OA, IA |
| `password` | string | Sí | | O | OA, IA |
| `remember_me` | boolean | No | Sin efecto en expiración | O | IA:78 |

**Ejemplo petición**

```json
{
  "email": "correo@example.com",
  "password": "ContraseñaEjemplo123!"
}
```

**Ejemplo respuesta 200**

```json
{
  "access_token": "TOKEN",
  "token_id": "ID_TOKEN_EJEMPLO_HEX",
  "user": {
    "id": 1,
    "type_id": 2,
    "first_name": "NOMBRE",
    "last_name": "APELLIDO",
    "email": "correo@example.com",
    "active": 1,
    "name": "NOMBRE APELLIDO",
    "user_type": {
      "id": 2,
      "user_type_name": "DESARROLLADOR",
      "type": 2,
      "active": 1
    }
  },
  "expires_at": "2026-05-15 20:00:00",
  "message": "Bienvenido. Su sesión ha sido iniciada con éxito.",
  "success": true
}
```

| Campo respuesta | Notas | Tag | Fuente |
|-----------------|-------|-----|--------|
| `access_token` | Bearer en siguientes llamadas | O | IA |
| `token_id` | Mismo `id` que en `GET /tokens` | C | IA (**CA2**: OA tipo `integer`) |
| `expires_at` | Por defecto +90 días | O | IA:148 |
| `token_type` | No viene | O | IA:149 |

## `POST /register`

| Campo | Tipo | Obligatorio | Notas | Tag | Fuente |
|-------|------|-------------|-------|-----|--------|
| `first_name`, `last_name` | string | Sí | Máx. 100; mayúsculas al guardar (**OA:4916**) | O | OA:4945-4953 |
| `trade_name` | string | No | Máx. 250; guardado tal como se envía (**DI:273**; ausente en **OA**) | O | DI |
| `company_name` | string | Sí | Razón social; máx. 100 | O | OA:4955-4958 |
| `email` | string | Sí | Único; valida DNS dominio; máx. 255 | O | OA:4960-4965 |
| `password` | string | Sí | Mín. 8 | O | OA |
| `password_confirmation` | string | Sí | Igual a `password` (requerido en **OA**) | O | OA |
| `dni` | string | Sí | `pattern` `^[0-9]+$`, máx. 15; sin mínimo en **OA**; sandbox aceptó `"1"` (**SA3**, **2026-09-16**). **PK:288:** NIT jurídico de 10 dígitos con DV pegado se rechaza | O / S | OA:4977-4983, PK, OV |
| `type_id` | integer | — | Se ignora; usuario siempre DESARROLLADOR | O | OA:4916 |
| `country_id` | integer | No | Default **45**; id inválido → **400** | O | OA:4984-4988 |
| `city_id` | integer | No | Default **149**; id inválido → **400** | O | OA:4989-4993 |
| `identity_document_id` | integer | No | Default **3**; id inválido → **400** | O | OA:4994-4997 |
| `type_organization_id` | integer | No | Default **1**; id inválido → **400** | O | OA:4998-5001 |
| `tax_regime_id` | integer | No | Default **1**; id inválido → **400** | O | OA:5002-5005 |
| `tax_level_id` | integer | No | Default **5**; id inválido → **400** | O | OA:5006-5009 |
| Otros opcionales | string | No | `address`, `location`, etc. | O | OA |

**Ejemplo mínimo**

```json
{
  "first_name": "Nombre",
  "last_name": "Apellido",
  "company_name": "EMPRESA EJEMPLO SAS",
  "email": "correo@example.com",
  "password": "ContraseñaEjemplo123!",
  "password_confirmation": "ContraseñaEjemplo123!",
  "dni": "900000001"
}
```

**Ejemplo respuesta 200**

```json
{
  "message": "Empresa creada con éxito. Verifique su dirección de correo electrónico: correo@example.com",
  "success": true
}
```

## `POST /tokens` (crear PAT)

| Campo | Tipo | Obligatorio | Notas | Tag | Fuente |
|-------|------|-------------|-------|-----|--------|
| `name` | string | Sí | Máx. 100; regex letras sin tilde, números, espacio, `-`, `_`, `.` (**OA:2174-2178** no define `maxLength` ni `pattern`) | O | IA |
| `description` | string | No | Máx. **500** (**IA**); OA `maxLength` **100** (**CA4**) | C | IA, OA |
| `expires_in_days` | integer | No | 1–365, default 90 | O | OA |
| `scopes` | string[] | No | Solo `reception-connector` documentado | O | OA |

**Ejemplo petición**

```json
{
  "name": "coral-sandbox-pat",
  "description": "Integracion servidor a servidor",
  "expires_in_days": 90
}
```

**Ejemplo respuesta 201** (forma **IA** / **PMv3**; **OA** puede incluir `scopes`, `revoked_previous_count` y omitir `description`/`created_at`, **CA23**)

```json
{
  "dataRecords": {
    "data": {
      "token": "TOKEN",
      "token_id": "ID_TOKEN_EJEMPLO_HEX",
      "name": "coral-sandbox-pat",
      "description": "Integracion servidor a servidor",
      "expires_at": "2026-05-02 12:00:00",
      "created_at": "2026-02-01 12:00:00"
    }
  },
  "message": "Token creado exitosamente. Asegúrese de guardar el token, ya que no podrá verlo nuevamente.",
  "success": true
}
```

## `GET /tokens` — elemento de lista

| Campo | Notas | Tag | Fuente |
|-------|-------|-----|--------|
| `id` | Identificador para GET/DELETE | O | IA |
| `name` | PAT o `Login - correo@example.com` | O | IA |
| `revoked`, `is_expired` | Metadatos | O | IA |
| `expires_at`, `created_at`, `updated_at` | **OA** listado: `updated_at`; **IA**/**PMv3**: también `last_used_at`, `is_expired`, etc. (**CA23**) | C | IA, OA (**CA19**, **CA23**) |
| `last_used_at` | Presente en **IA**/**PMv3**; **no** en schema **OA** de listado/detalle | C | IA (**CA23**) |

## Perfil — lectura

**`GET /profile` / `GET /auth/user`** — usuario en `dataRecords.data[]` (array de un elemento en ejemplos **IA**).

| Campo | Notas | Tag | Fuente |
|-------|-------|-----|--------|
| `type_id` | Ver `GET /profile/types` | O | PF |
| `avatar` / `avatarUrl` | Ruta interna vs URL pública | O | PF |

## `PUT /profile/update-email`

```json
{
  "email": "nuevo@example.com"
}
```

Respuesta en `dataRecords.data`: `email`, `email_verified_at: null`, `previous_email`, `verification_sent: true` (**O** PF:233-240). Los PAT y tokens de sesión ya emitidos **no** se revocan al cambiar correo (**PF:211**).

## `PUT /profile/{id}/image`

Body envoltorio (**C** **CA17**; obligatorio **PF**):

```json
{
  "records": "{\"id\":1,\"imgname\":\"avatar.png\",\"imgdata\":\"data:image/png;base64,iVBORw0KGgo=\"}"
}
```

`id` dentro de `records` es obligatorio y debe coincidir con `{id}` del path; sin él la imagen puede subirse sin actualizar el avatar (**O** PF:283). El **200** devuelve el estado **anterior** del usuario (**PF:387**); no actualizar caché desde ese cuerpo.

## `POST /email/verification-notification`

```json
{
  "email": "correo@example.com"
}
```

## `POST /forgot-password` / `POST /reset-password`

```json
{
  "email": "correo@example.com"
}
```

```json
{
  "token": "TOKEN_ENLACE_CORREO",
  "email": "correo@example.com",
  "password": "NuevaContraseña123!",
  "password_confirmation": "NuevaContraseña123!"
}
```

Token del enlace de forgot vence a los **60** minutos (**O** IA).