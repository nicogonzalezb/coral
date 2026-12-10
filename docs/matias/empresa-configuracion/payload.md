# Payload — empresa, resoluciones, software, certificado, monedas

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Convención transversal: enviar **`records` como string JSON** en el body (excepto donde se indica body plano). Endpoints `/…/image`: `records` ausente → **500** (no **422**). **`records`** también obligatorio en `DELETE /software/{id}` y `DELETE /currency/{id}`. **OA** a veces documenta otra forma — ver [contradicciones.md](contradicciones.md).

## Envelope `records`

| Campo (nivel raíz) | Tipo | Obligatorio | Descripción | Tag | Fuente |
|--------------------|------|-------------|-------------|-----|--------|
| `records` | string (JSON) | Sí en PUT/POST tabulares y DELETE software/moneda | Contenido serializado; ausente en tabulares → **422** `El campo records es requerido` | O | CM, DR, SW, DC, CY |

## GET `/company` — `dataRecords.data`

| Campo | Tipo | Notas | Tag | Fuente |
|-------|------|-------|-----|--------|
| `uuid` | UUID | Requerido para `PUT /company/{uuid}` | O | CM |
| `dni` | string | NIT sin DV; no se cambia con PUT (solo recalcula `dv`) | O | CM |
| `dv` | integer (respuesta) | Recalculado si `country_id` es entero **45** (no string `"45"`) y llega `dni` como string de dígitos; sandbox a veces string (**CG16**) | C | CM, **CG16** |
| `country_id` | integer | `45` Colombia | O | CM |
| `city_id`, `identity_document_id`, `type_organization_id`, `tax_regime_id`, `tax_level_id` | integer | Catálogos DIAN | O | CM |
| `company_name`, `trade_name`, `address`, `email`, … | string | Datos fiscales / contacto; `trade_name` puede ser `null` (**CG16**) | O | CM |

## PUT `/company/{uuid}` — objeto dentro de `records`

| Campo | Obligatorio | Descripción | Tag | Fuente |
|-------|-------------|-------------|-----|--------|
| `country_id` | Sí | Entero; si valor **45** (no `"45"`), debe ir `dni` string de dígitos (solo recalcula DV) | O | CM |
| `dni` | Con `country_id` 45 | No actualiza NIT | O | CM |
| `city_id`, `company_name`, `trade_name`, `address`, `email`, `mobile`, `phone`, `web`, … | No | Solo persisten cambios | O | CM |
| `imgdata` + `imgname` | Condicional | Logo; Data URI base64; `imgdata: ""` se ignora | O | CM:195 |

Ignorados en PUT empresa: `active`, `uuid`, `id`. El `dv` enviado se **sobrescribe** (**O** CM:198).

## PUT `/company/{uuid}/image` — objeto dentro de `records`

| Campo | Obligatorio | Descripción | Tag | Fuente |
|-------|-------------|-------------|-----|--------|
| `imgdata` | Sí, no vacío tras la coma del Data URI | Data URI base64; vacío o ausente → **404** | O | CM:379-380 |
| `imgname` | Sí | Extensión válida `png`/`jpg`/`jpeg`/`gif`/`webp`/`svg`/`jfif`/`bmp`/`ico`; otra o ninguna → tratada como `png` | O | CM:316 |

Respuesta **200**: `full_path_image` dentro de `dataRecords` (**O** CM:361-371), no en la raíz.

## PUT `/company/settings` — arreglo serializado en `records`

| Campo | Obligatorio | Descripción | Tag | Fuente |
|-------|-------------|-------------|-----|--------|
| `records[].id` | Sí | `integer`: id de cada fila en `settings[]` de `GET /company/settings`, **no** el id del catálogo `setting` | O | CM:61 |
| `records[].value` | Sí | `string` valor a persistir | O | CM:75-77 |

`GET /company/settings` crea en respuesta los settings faltantes con su valor por defecto (**O** CM:33).

## POST `/company/{uuid}/customer` — body plano (no `records`)

| Campo | Obligatorio | Descripción | Tag | Fuente |
|-------|-------------|-------------|-----|--------|
| `first_name`, `last_name`, `company_name` | Sí | Máx. **100** c/u; se guardan en mayúsculas | O | CM:509-511 |
| `trade_name` | No | Máx. **250** | O | CM |
| `email` | Sí | Máx. **255**; dominio válido; no registrado | O | CM |
| `password`, `password_confirmation` | Sí | Mín. **8**; deben coincidir | O | CM |
| `dni` | Sí | Solo dígitos, máx. **15**, sin DV (NIT jurídico 10 dígitos + DV pegado → **422**) | O | CM |
| `tax_regime_id`, `tax_level_id` | No | Defaults **1** y **5** | O | CM |
| `country_id`, `city_id`, `identity_document_id`, `type_organization_id` | No | Defaults **45**, **149**, **3**, **1** | O | CM:517-520 |

## Resolución — objeto dentro de `records` (POST y PUT)

En **PUT**, todo campo **omitido** se **sobrescribe** con su default: `prefix`, `resolution_number`, `technical_key`, encabezados y pies quedan vacíos; `initial_number` vuelve a **1**; `active` a **1** (**O** DR:456-459). Reactivar una resolución inactiva = **PUT** con el objeto **completo**, no solo `active` (**O** DR). Evidencia **OV** (**2026-09-29**, **S**): tras editar `initial_number` en portal, `technical_key` pasó de `null` a `""`.

| Campo | POST | PUT | Descripción | Tag | Fuente |
|-------|------|-----|-------------|-----|--------|
| `type_document_id` | Sí | Sí (obligatorio; cambio de tipo ignorado, **DR:459**) | `7` FEV, `11` DS, `4`/`5` notas, `20` POS, etc. | O | DR |
| `invoice_name` | Sí | Sí (obligatorio) | Título PDF, máx. 120 | O | DR |
| `range_from`, `range_up` | Sí | Sí (obligatorios) | Enteros rango DIAN | O | DR |
| `date_from`, `date_up` | Sí | Sí (obligatorios) | `YYYY-MM-DD`; `date_up` inclusive fin de día | O | DR |
| `resolution_number` | Sí | Reenviar siempre | Máx. 20 caracteres | O | DR |
| `prefix` | No | Reenviar siempre | Máx. 20; vacío permitido; omitir → vacío | O | DR |
| `technical_key` | No | Reenviar siempre | Clave técnica DIAN; omitir → vacío | O | DR |
| `initial_number` | Sí | Sí (default 1 si omitido) | Base consecutivo plataforma | O | DR |
| `active` | Sí | Sí (default 1 si omitido) | `1` activa, `0` inactiva | O | DR |
| `headerline1`, `headerline2`, `footline1` … `footline4` | No | No (omitir → vacío) | Texto PDF | O | DR:382-383 |

### `type_document_id` habituales (resolución)

| `type_document_id` | Documento | Tag | Fuente |
|--------------------|-----------|-----|--------|
| 7 | Factura electrónica de venta | O | DR |
| 8 | Factura exportación | O | DR |
| 9, 10 | Contingencia | O | DR |
| 4, 5 | Nota débito / crédito | O | DR |
| 11 | Documento soporte | O | DR |
| 15 | Nota ajuste DS | O | DR |
| 20 | POS | O | DR |
| 93, 94 | Notas POS | O | DR |

## Software DIAN — objeto dentro de `records`

| Campo | Obligatorio | Descripción | Tag | Fuente |
|-------|-------------|-------------|-----|--------|
| `pin` | Sí | `string`, 5 dígitos portal DIAN (ceros a la izquierda válidos) | O | SW:337 |
| `identification` | Sí | UUID software DIAN | O | SW |
| `environment_id` | No | `1` prod, `2` habilitación (default `2` en alta) | O | SW |
| `type_id` | No | `1` facturación (default), `2` nómina, `3` DS, `4` POS/equivalente | O | SW:333 |
| `integration_type` | No | `1` propio (default), `2` proveedor tecnológico | O | SW |
| `testsetid` | No | Obligatorio para `run-test` | O | SW |
| `technical_key` | No | Default clave de pruebas si omitida | O | SW |
| `initial_number` | No | Consecutivo pruebas (default `1`) | O | SW |

## Certificado — objeto dentro de `records`

| Campo | Obligatorio | Descripción | Tag | Fuente |
|-------|-------------|-------------|-----|--------|
| `data` | Sí | `data:application/x-pkcs12;base64,` + contenido Base64 | O | DC:215 |
| `password` | Sí | Clave del `.p12` | O | DC |
| `description` | Sí | Etiqueta interna | O | DC |

`GET /certificate`: metadatos en `dataRecords.data` — `expiration_date` formato `DD-MM-YYYY hh:mm:ss am/pm` (**DC:57**); `GET /certificate/expiration/{dni}` devuelve `YYYY-MM-DD HH:mm:ss` (**DC:333**, **CG9**); `extension` `.p12` (**O** DC:56) vs `p12` sin punto en sandbox (**CG17**); no incluye `password` ni passphrase en `data` (**O** DC, **CG17**).

## Moneda empresa — objeto dentro de `records`

| Campo | Obligatorio | Descripción | Tag | Fuente |
|-------|-------------|-------------|-----|--------|
| `currency_id` | Sí | Id de `GET /currency/all` | O | CY |
| `exchange_rate_value` | No (default **0** si omitido en PUT) | Tasa vs COP (string en respuesta) | O | CY:275-276, 340 |
| `national_currency` | No (default **0**) | `1` moneda funcional | O | CY |
| `plural_name`, `singular_name`, `denomination` | No | Texto factura; omitir en PUT → vacío | O | CY:340 |

**PUT** parcial resetea omitidos y puede romper `GET /currency/change/local` (**404** sin moneda nacional).

## POST `/document/run-test` — body plano (no `records`)

| Campo | Obligatorio | Descripción | Tag | Fuente |
|-------|-------------|-------------|-----|--------|
| `software_id` | Sí | Id interno software | O | SW, OA |
| `companyId` / `client_uuid` | No | Sub-cuenta: `client_uuid` en query o body; `companyId` en body (**SW:502-516**) | O | SW, OA |

---

## Ejemplos

### 1. Resolución sandbox FEV (`POST /resolutions`)

```json
{
  "records": "{\"type_document_id\":7,\"resolution_number\":\"RESOLUCION_SANDBOX\",\"prefix\":\"PREF\",\"invoice_name\":\"FACTURA ELECTRÓNICA DE VENTA\",\"range_from\":990000000,\"range_up\":995000000,\"date_from\":\"2026-01-01\",\"date_up\":\"2027-12-31\",\"initial_number\":990000000,\"active\":1,\"technical_key\":\"TOKEN\"}"
}
```

### 2. Software habilitación (`POST /software`)

```json
{
  "records": "{\"environment_id\":2,\"type_id\":1,\"testsetid\":\"a3f28c10-9b2e-4c8d-a716-82639401cd4f\",\"technical_key\":\"TOKEN\",\"pin\":\"12345\",\"identification\":\"b7e15162-3c24-4a86-b826-446655440000\",\"initial_number\":100}"
}
```

### 3. Consulta empresa (`GET /company` — fragmento respuesta)

```json
{
  "dataRecords": {
    "data": {
      "uuid": "c9bf9b52-3c24-4a86-a716-446655440000",
      "country_id": 45,
      "city_id": 149,
      "identity_document_id": 3,
      "type_organization_id": 1,
      "tax_regime_id": 1,
      "tax_level_id": 5,
      "company_name": "EMPRESA EJEMPLO S.A.S",
      "dni": "900000001",
      "dv": 2,
      "address": "Calle 123 # 45-67",
      "email": "correo@example.com"
    }
  },
  "success": true
}
```

Identificaciones y UUIDs son ficticios; `pin`/`technical_key` son placeholders de documentación.