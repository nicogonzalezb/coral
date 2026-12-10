# Payload — API MATICERTS v1

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Esquemas completos en **MC** (Postman certificate-manager-api v1). Aquí: campos usados por el adaptador **OV-PY** y bloques críticos de solicitud/emisión según **OV-OB**. Dinero en coral: `rust_decimal`; ejemplos con dos decimales.

## Envelope común

| Campo | Tipo | Obligatorio | Notas | Tag | Fuente |
|-------|------|-------------|-------|-----|--------|
| `success` | boolean | respuesta | Debe ser `true` para continuar en cliente **OV** | I | OV-PY:160-163 |
| `data` | object | mutación `POST /orders` (orden creada) | Obligatorio en creación de orden | I | OV-PY:190-193 |
| `data` | object | `POST /orders/{uuid}/pay` | **N** — **OV-PY** solo exige `success: true`; no lee `data` | N | OV-PY:160, 229-231 |
| `dataRecords.data` | object/array | lecturas | Pricing, company, orden consultada | I | OV-PY:168, 178-202 |

Errores: el cliente **OV** no expone cuerpo del proveedor (**I** OV-PY:26-27, 155).

Montos JSON: el cliente **OV** parsea con `Decimal` (`parse_float=Decimal`), rechaza `bool`, `float`, `NaN`/`Infinity`, negativos y más de dos decimales, y exige total autorizado `> 0` en `Decimal` antes de pagar (**I** OV-PY:70-79, 149, 221-222).

## `GET /pricing`

Query:

| Parámetro | Tipo | Obligatorio | Valores | Tag | Fuente |
|-----------|------|-------------|---------|-----|--------|
| `quantity` | int | sí | ≥ 1 | I | OV-PY:178 |
| `vigencia` | int | sí | `1` o `2` (años) | I | OV-PY:82-84, 178 |

Campos útiles en `dataRecords.data`:

| Campo | Tipo | Notas | Tag | Fuente |
|-------|------|-------|-----|--------|
| `currency` | string | `COP` | I | OV-PY:181 |
| `quantity` | int | Eco query | I | OV-PY:181 |
| `vigencia` | int | Eco query | I | OV-PY:181 |
| `total` | decimal string/number | Total con IVA | I | OV-PY:183 |
| subtotal / IVA | — | Desglose en respuesta real (**SZ2**); nombres exactos de clave **N** sin export MC | S | OV-PG:103-104 |

## `POST /orders`

### Request

```json
{
  "quantity": 1,
  "vigencia": 1
}
```

| Campo | Tipo | Obligatorio | Tag | Fuente |
|-------|------|-------------|-----|--------|
| `quantity` | int | sí | I | OV-PY:190 |
| `vigencia` | int | sí (1 o 2) | I | OV-PY:190 |

### Response (éxito)

```json
{
  "success": true,
  "data": {
    "order_id": "f47ac10b-58cc-4372-a567-0e02b2c3d479",
    "total_amount": "100000.00"
  }
}
```

| Campo | Tipo | Notas | Tag | Fuente |
|-------|------|-------|-----|--------|
| `order_id` | UUID string | Persistir antes de pagar | I | OV-PY:192-193 |
| `total_amount` | decimal | Debe coincidir con cotización y autorización de pago | I | OV-PY:227-228 |

HTTP documentado **201** vs observado **200** (**CZ2**).

La respuesta cruda puede incluir `acceptance_token` y firmas de checkout Wompi (**OV-PG:90-91**). El nombre `integrity_hash` aparece en pruebas previas documentadas, no en **OV-PG**. **No** persistir ni loguear ninguno.

## `GET /orders/{uuid}`

Campos validados por **OV-PY**:

| Campo | Tipo | Notas | Tag | Fuente |
|-------|------|-------|-----|--------|
| `uuid` | UUID | Debe coincidir con path | I | OV-PY:203 |
| `company_id` | int | Debe coincidir con configuración | I | OV-PY:203-204 |
| `quantity` | int | | I | OV-PY:205 |
| `vigencia` | int | 1 o 2 | I | OV-PY:205 |
| `currency` | string | `COP` | I | OV-PY:206 |
| `status` | string | ej. `PENDING`, `PAID`, `FAILED` | S | OV-PG:106, 114, 118 |
| `total_amount` | decimal | | I | OV-PY:208 |

## `POST /orders/{uuid}/pay`

### Request

```json
{
  "payment_token": "TOKEN"
}
```

| Campo | Tipo | Obligatorio | Notas | Tag | Fuente |
|-------|------|-------------|-------|-----|--------|
| `payment_token` | string | sí | Token de un solo uso desde widget Wompi; **no** almacenar | I | OV-PY:229, OV-PG:21 |

### Response

Sin campos documentados en **OV** salvo `success: true` (**N** cuerpo detallado). Tratar como envío aceptado (**SZ7**).

Precondiciones cliente (**I** OV-PY:226-228): orden `PENDING`; `authorized_total_cop` en memoria = `total_amount`.

## `GET /company`

Estructura mínima usada:

```json
{
  "success": true,
  "dataRecords": {
    "data": [
      {
        "id": 1
      }
    ]
  }
}
```

Un solo registro y `id` = `MATICERTS_COMPANY_ID` (**I** OV-PY:168-173). Demás campos (razón social, proveedor): **OV-PG:101**; no repetir valores reales.

## `POST /certificate-request` (referencia MC)

**Content-Type:** `multipart/form-data` (**C** **CZ4** — catálogo vs Postman JSON sin archivos; OV-OB:68, 84).

| Campo | Obligatorio MC | Notas | Tag | Fuente |
|-------|----------------|-------|-----|--------|
| `city_id` | sí | Resolver por catálogo | I | OV-OB:68-69 |
| `identity_document_id` | sí | | I | OV-OB:69 |
| `type_organization_id` | sí | | I | OV-OB:69 |
| `document_number` | sí | | I | OV-OB:69 |
| `address` | sí | | I | OV-OB:69 |
| `company_name` | sí | | I | OV-OB:69 |
| `dni` | sí | NIT titular; placeholder de ejemplo coral (`900000001`, convención local) | I | OV-OB:69 |
| `life` | sí | Vigencia del certificado (años); alinear con cupo; valores numéricos exactos **N** en **MC** | I | OV-OB:69 |
| `legal_representative` | sí\* | \*Sustituible por `legal_rep_first_name` y `legal_rep_last_name` separados (**CZ6**) | C | OV-OB:70-73, **CZ6** |
| `legal_rep_first_name`, `legal_rep_last_name` | Viafirma | Requeridos por Viafirma (sustituyen `legal_representative`) | I | OV-OB:71-72 |
| `legal_rep_email` | Viafirma PJ | Requerido para persona jurídica | I | OV-OB:72-73 |
| `entity_document_type_id`, `info` | opcional | | I | OV-OB:73 |
| Archivos adjuntos | contradictorio | Catálogo 2–3 archivos vs creación sin archivos (**CZ4**) | C | OV-OB:56-57, 84-85 |

Aceptación de términos: portal; **no** campos en esquemas API (**CZ5**).

### Ejemplo mínimo (solo ilustrativo; multipart real requiere boundaries)

No se incluye JSON monolítico válido para multipart; implementar con cliente multipart y catálogos **MC**.

## `POST /certificate-request/{id}/issue`

Cuerpo documentado para Viafirma persona jurídica (**I** OV-OB:107-110):

| Campo | Notas | Tag | Fuente |
|-------|-------|-----|--------|
| `email_certificate` | Correo del certificado PJ; obligatoriedad exacta a confirmar en **MC** | I | OV-OB:108 |
| `organization_type` | FE-PJ: `RM`, `PROP`, `RUNEOL`, `RNT`, `ESAL`, `ESOL`, `JUEGOS`, `EXTRANJERAS` | I | OV-OB:108-109 |

Precondiciones remotas Viafirma citadas en **OV-OB**:

| Contexto | Estado remoto | Tag | Fuente |
|----------|---------------|-----|--------|
| KYC (`kyc-link`) | `accreditation` | I | OV-OB:102-103 |
| Descarga `.p12` | `ASSEMBLED` o `COMPLETED` | I | OV-OB:104-105 |

Override de proveedor en `issue` es administrativo (**I** OV-OB:110). **409** si trámite activo.

## Descarga `.p12`

Respuesta documentada (**MC** vía OV-OB:113-115):

| Campo | Tipo | Notas | Tag | Fuente |
|-------|------|-------|-----|--------|
| `p12_base64` | string | Base64 del contenedor | I | OV-OB:113 |
| `p12_filename` | string | | I | OV-OB:113 |
| `p12_pin` | string | Purga posterior; **410** si expiró | I | OV-OB:114-115 |

**Nunca** en repo, logs, texto plano ni respuestas API coral (**OV-OB:115, 140-142** era regla del backend anterior). En coral, si se custodian `.p12` y PIN, **solo** cifrados en BD con llave en entorno según [architecture.md](../../architecture.md) (**I** política coral).

## Enums y constantes

| Concepto | Valores | Tag | Fuente |
|----------|---------|-----|--------|
| `vigencia` (órdenes/pricing) | `1`, `2` (años) | I | OV-PY:82-84 |
| `life` (solicitud) | Años del certificado; valores numéricos exactos **N** en **MC** | N | OV-OB:50, 69 |
| `status` orden | `PENDING`, `PAID`, `FAILED` (+ otros **N**) | S | OV-PG:106, 114, 118 |
| `organization_type` (issue PJ) | `RM`, `PROP`, `RUNEOL`, `RNT`, `ESAL`, `ESOL`, `JUEGOS`, `EXTRANJERAS` | I | OV-OB:108-109 |
| Moneda | `COP` | I | OV-PY:181, 206 |