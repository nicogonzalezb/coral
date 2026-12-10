# Payloads y cabeceras — sandbox

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

## Registro `POST /register`

| Campo | Tipo | Obligatorio | Notas | Tag | Fuente |
|-------|------|-------------|-------|-----|--------|
| `first_name` | string | sí | máx. 100 | O | OA |
| `last_name` | string | sí | máx. 100 | O | OA |
| `company_name` | string | sí | máx. 100; guardado en mayúsculas | O | OA |
| `email` | string | sí | único; dominio con DNS | O | OA |
| `password` | string | sí | mín. 8 | O | OA |
| `password_confirmation` | string | sí | igual que `password` | O | OA |
| `dni` | string | sí | solo dígitos, máx. 15, sin DV; único; la API rechaza NIT jurídico de 10 dígitos con DV pegado (`8xxxxxxxxD` / `9xxxxxxxxD`) | O | OA, QK, LL:284 |
| (validación laxa sandbox) | — | — | Evidencia previa (OV, 2026-09-16): aceptó `"1"` sin longitud NIT ni DV; no implica que un NIT de 10 dígitos con DV pase | S | OV |
| `trade_name` | string | no | máx. 250 | O | DI:273 |
| `identity_document_id` | integer | no | default `3` | O | DI |
| `type_organization_id` | integer | no | default `1` | O | DI |
| `tax_regime_id` | integer | no | default `1` | O | DI |
| `tax_level_id` | integer | no | default `5` | O | DI |
| `country_id` | integer | no | default `45` | O | DI |
| `city_id` | integer | no | default `149` | O | DI |
| `address`, `location`, `postal_code`, `mobile`, `phone`, `web` | string | no | | O | DI |

`company_id` en body → **422** (usar `POST /company/{uuid}/customer` con token) (**O** OA:4916).

### Ejemplo registro (sandbox)

```json
{
  "first_name": "Nombre",
  "last_name": "Apellido",
  "company_name": "Empresa Prueba SAS",
  "email": "correo@example.com",
  "password": "Password-seguro-1",
  "password_confirmation": "Password-seguro-1",
  "dni": "900000001"
}
```

Respuesta 200 típica:

```json
{
  "message": "Empresa creada con éxito. Verifique su dirección de correo electrónico: correo@example.com",
  "success": true
}
```

## Cabeceras de ambiente

| Cabecera | Dirección | Valores / efecto | Tag | Fuente |
|----------|-----------|------------------|-----|--------|
| `X-Sandbox-Force-Status` | Request (emisión) | Ver catálogo abajo; ignorada en producción | O | MV |
| `X-MATIAS-Environment` | Response (sandbox) | `sandbox` | O | QK:414-415 |
| `Authorization` | Request | `Bearer TOKEN` | O | AG |
| `Content-Type` | Request | `application/json` | O | AG |
| `Accept` | Request | `application/json` (evitar 302) | O | AG |
| `X-RateLimit-Limit` | Response | Presente en **200** correctas (**O** packs/radian-bulk-webhooks:6785); sandbox verificado (**S**, **autenticacion:SA10**) | O | packs/radian-bulk-webhooks:6785, SA10 |
| `X-RateLimit-Remaining` | Response | Idem | O | packs/radian-bulk-webhooks:6785, SA10 |
| `Retry-After` | Response | Límite general **429** (**90**/min, **O** RJ:48; espejo LL:16441) | O | RJ:48, LL:16441 |

## Cabecera `X-Sandbox-Force-Status`

Aplicación: enviar en `POST` de documentos según **MV** (lista en [endpoints.md](endpoints.md#emisión-con-magic-values-referencia)); `PATCH` de reenvío existe en **OA** pero **MV** no enumera el header ahí (**I**). El JSON del documento **no** cambia (**O** MV:281).

### Catálogo `X-Sandbox-Force-Status`

**MV** titula «32» valores; las tablas oficiales enumeran **35** filas (**CB1**).

#### Generales (todos los tipos)

| Valor | Comportamiento | Código DIAN | Endpoints | Tag | Fuente |
|-------|----------------|-------------|-----------|-----|--------|
| `ERROR_REJECTED` | Rechazo validación negocio | B7B01 | Todos emisión **MV** | O | MV:81 |
| `ERROR_DUPLICATE` | Ya reportado | 89 | Idem | O | MV:82 |
| `ERROR_AUTH` | Auth certificado firma | IFE043 | Idem | O | MV:83 |
| `ERROR_SCHEMA` | XSD inválido | FAD06 | Idem | O | MV:84 |
| `ERROR_500` | Error DIAN transmisión; HTTP **500** `DOCUMENT_POSSIBLY_SENT` | — | Idem | O | MV:85 |
| `ERROR_TIMEOUT` | Timeout; HTTP **500** (no 504) `DOCUMENT_POSSIBLY_SENT` | — | Idem | O | MV:86 |

#### Factura electrónica (estándar / salud / POS vía `/invoice`)

| Valor | Comportamiento | Código DIAN | Tag | Fuente |
|-------|----------------|-------------|-----|--------|
| `ERROR_MATH_ROUNDING` | Descuadre impuestos | FAS01A | O | MV:112 |
| `ERROR_GROSS_TOTAL` | Bruto líneas vs cabecera | FAD04 | O | MV:113 |
| `ERROR_CUFE_MISMATCH` | CUFE no coincide | FAD12 | O | MV:114 |
| `ERROR_QR_INVALID` | QR inválido | FAD13 | O | MV:115 |
| `ERROR_SIGNATURE` | Firma XAdES inválida | IFE044 | O | MV:116 |
| `ERROR_EMAIL_MISMATCH` | Email vs RUT | FAJ71 | O | MV:117 |
| `ERROR_NIT_INVALID` | NIT/DV adquirente | DAJ48 | O | MV:118 |
| `ERROR_RESOLUTION_EXPIRED` | Resolución vencida/agotada | FAD09B | O | MV:119 |
| `ERROR_DATE_OUT_OF_RANGE` | Fecha fuera de rango | FAD11 | O | MV:120 |
| `ERROR_ALREADY_PROCESSED` | Regla **90**; sandbox sin `ALREADY_*` | 90 | O | MV:121, **SB2** |
| `ERROR_SOFTWARE_SECURITY` | PIN no autorizado | FAB27 | O | MV:122 |
| `ERROR_ENVIRONMENT` | schemeID ≠ entorno | FAD07 | O | MV:123 |

#### Notas crédito / débito

| Valor | Comportamiento | Código DIAN | Enlace área | Tag | Fuente |
|-------|----------------|-------------|-------------|-----|--------|
| `ERROR_NC_DATE_MISMATCH` | Fecha generación ≠ firma | DAD09e | [notas/errores-y-reintentos.md](../notas/errores-y-reintentos.md) | O | MV:134 |
| `ERROR_NC_PAYMENT_METHOD` | Medio de pago inválido | FAN03 | notas | O | MV:135 |
| `ERROR_REFERENCE_ORPHAN` | CUFE referencia inexistente | CBG04 | notas | O | MV:136 |

#### Documento soporte

| Valor | Comportamiento | Código DIAN | Enlace | Tag | Fuente |
|-------|----------------|-------------|--------|-----|--------|
| `ERROR_DS_VENDOR_ID` | Id. vendedor inconsistente | DSAJ25b | [documento-soporte/errores-y-reintentos.md](../documento-soporte/errores-y-reintentos.md) | O | MV:143 |
| `ERROR_DS_TAX_INVALID` | Tributo no permitido | DSAY13 | documento-soporte | O | MV:144 |
| `ERROR_DS_LOCATION` | Municipio vs departamento | DSAK25 | documento-soporte | O | MV:145 |
| `ERROR_DS_NOTE_REF` | DS referenciado no encontrado | DSD04 | documento-soporte | O | MV:152 |

#### POS / equivalente

| Valor | Comportamiento | Código DIAN | Tag | Fuente |
|-------|----------------|-------------|-----|--------|
| `ERROR_POS_VENDOR_RUT` | Razón social ≠ RUT | FAJ43A | O | MV:159 |
| `ERROR_POS_CUDE_INVALID` | CUDE inválido | DEEAD01 | O | MV:160 |
| `ERROR_POS_RESOLUTION` | Resolución POS inválida | NSBG01 | O | MV:161 |
| `ERROR_POS_NOTE_CUDE_REF` | CUDE POS origen no hallado | DEEAD02 | O | MV:168 |
| `ERROR_POS_NOTE_NABA06` | Literal 195 faltante | NABA06 | O | MV:169 |

#### Nómina

| Valor | Comportamiento | Código DIAN | Tag | Fuente |
|-------|----------------|-------------|-----|--------|
| `ERROR_PAYROLL_DEPT` | Departamento inexistente | NIE014 | O | MV:176 |
| `ERROR_PAYROLL_CUNE_INVALID` | CUNE incorrecto | NIE024 | O | MV:177 |
| `ERROR_PAYROLL_PERIOD` | Período inconsistente | NIE016 | O | MV:178 |

#### Certificado (firma)

| Valor | Comportamiento | Código DIAN | Tag | Fuente |
|-------|----------------|-------------|-----|--------|
| `CERT_EXPIRED` | Certificado expirado al firmar | — | O | MV:185 |
| `CERT_NEAR_EXPIRY` | Validez menor a 5 días | — | O | MV:186 |

### Respuestas típicas con magic values

**Happy path** (sin cabecera o aceptación forzada implícita): HTTP **200**, `success: true`, `response.IsValid: "true"`, `StatusCode: "00"` (**I** para status/`success`; estructura `response` **O** MV:219-237). En sandbox autorizado se observó `"pdf": null`, sin `warnings`, y `qr.qrDian` poblado (**S**, OV 2026-09-17); **MV:231-235** muestra `"pdf": {}`, `"qr": {}`, `"warnings": []` (**CB11**). El adaptador debe tolerar `null`, `{}` y ausencia. Estructura alineada con producción ([facturas/README.md](../facturas/README.md#interpretación-de-la-respuesta-de-emisión)).

**Rechazo DIAN simulado** (ej. `ERROR_DS_TAX_INVALID`): HTTP **200**, `success: true`, `response.IsValid: "false"`, `StatusCode: "99"`, reglas en `ErrorMessage.string[]` (**I** para HTTP/`success`; fragmento `response` **O** MV:260-273).

**Posible envío** (`ERROR_500` / `ERROR_TIMEOUT`):

```json
{
  "success": false,
  "message": "No se obtuvo una respuesta definitiva para el documento PREF00000001 y es posible que la DIAN lo haya recibido. No lo emita de nuevo: consulte su estado con el uuid del envío antes de cualquier reintento. Detalle: Error interno del servidor. DIAN Web Service error: HTTP 500 Internal Server Error (simulated by sandbox)",
  "reference": "a1b2c3d4-e5f6-4789-a012-3456789abcde",
  "code": "DOCUMENT_POSSIBLY_SENT",
  "data": {
    "uuid": "b2c3d4e5-f6a7-4890-b123-456789abcdef",
    "document_number": "PREF00000001"
  }
}
```

## `POST /document/run-test` (habilitación)

| Campo | Tipo | Obligatorio | Notas | Tag | Fuente |
|-------|------|-------------|-------|-----|--------|
| `software_id` | integer | sí | Software con `testsetid` | O | SW:514, OA |
| `companyId` | uuid | no | Sub-cuenta Casa de Software | O | SW:515, OA |
| `client_uuid` | uuid | no | Query (**SW:502**, **OA:731**) o body alias de `companyId` (**SW:516**, **OA**) | O | SW:502, SW:516, OA |

```json
{
  "software_id": 1
}
```

Respuesta 200 (campo `success` en ejemplo **SW:524**; schema **OA:782-792** solo declara `message` y `process_id`):

```json
{
  "message": "Se ha iniciado el proceso de habilitación de documentos electrónicos.",
  "process_id": 1,
  "success": true
}
```

Cantidad y tipos del set de habilitación DIAN (resolución `18760000001`, prefijo `SETP`, rango `990000000–995000000`, **no apto para facturar en producción**): **30** FEV, **10** ND, **10** NC, mínimo **1** aceptada (**S**, OV 2026-10-01); vía producción con `testsetid`, no el sandbox simulado (**CB8**). Poll: `GET /software/test/{software_id}`.

## Cuerpo error `NOT_AVAILABLE_IN_SANDBOX` (403)

Estructura exacta de campos: **no** en schema **OA** (**N**). Texto guía **QK**: incluye `error_code`, `operation`, `how_to_proceed` (**O** QK:472). El adaptador debe mostrar `how_to_proceed` al usuario de integración.

### Ejemplo emisión con magic value

Petición (fragmento):

```http
POST /api/ubl2.1/invoice HTTP/1.1
Authorization: Bearer TOKEN
Content-Type: application/json
Accept: application/json
X-Sandbox-Force-Status: ERROR_REJECTED
```

Body de factura: ver [facturas/payload.md](../facturas/payload.md); incluir `uuid` v4 único (`a9f8e7d6-c5b4-4123-9abc-def012345678`).