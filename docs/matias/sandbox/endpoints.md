# Endpoints — sandbox y soporte de pruebas

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Rutas relativas a `https://sandbox-api.matias-api.com/api/ubl2.1` salvo que se indique otro prefijo. Tablas HTTP genéricas e idempotencia de emisión: [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md). Auth (`/auth/*`, `/tokens/*`, `/register`): [autenticacion/endpoints.md](../autenticacion/endpoints.md).

## Onboarding sandbox (público y auth)

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| POST | `/register` | Crear cuenta sandbox principal | Body obligatorios en [payload.md](payload.md); `Accept` | 200 `message`, `success`; sin token; **422** duplicados; **429** límite global | O | OA, QK |
| POST | `/email/verification-notification` | Reenviar verificación | `email` | 200; **404** usuario; **400** ya verificado | O | QK:108-115, IA (no OA) |
| GET | `/verify-email/{id}/{hash}` | Confirmar correo (enlace) | Query firmada API | Redirección login / **403** / **404** | O | IA:349-356 (no OA) |
| POST | `/auth/login` | JWT sesión | `email`, `password` | 200 `access_token`; fallos negocio **404** | O | OA, QK |
| POST | `/tokens` | Crear PAT | `Authorization`, `name` | **201** `dataRecords.data.token` (una vez); **429** 10/día | O | OA, QK |

## PKI y certificado (sandbox)

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| GET | `/pki/test-ca.crt` | Descargar CA sandbox para truststore local | Ninguno | Certificado raíz `.crt` (formato exacto **N** en **TC**) | O | TC:95 (no OA) |
| GET | `/certificate` | Metadata Test Cert (passphrase **TC** vs sandbox **CB7**) | `Authorization` | Objeto certificado activo | C | TC:39, **CB7** |
| POST | `/certificate` | Subir `.p12` de prueba propio | multipart (`certificate`, `password`) | **201** | O | TC:38, OA |
| GET | `/certificate/expiration/{dni}` | Expiración del cert activo | `dni` path, Bearer | Fechas vigencia | O | TC:40, OA |
| PUT | `/certificate/{id}` | Reemplazar firma | Bearer; `requestBody` **N** en **OA** | **200** | O | TC:41, OA |
| DELETE | `/certificate/{id}` | Desvincular | Bearer | 200 | O | TC:42 |

Gestión completa: [empresa-configuracion/endpoints.md](../empresa-configuracion/endpoints.md).

## Habilitación DIAN (set de pruebas)

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| POST | `/document/run-test` | Iniciar set de habilitación en background | `software_id`; `client_uuid` query opc. | 200 `process_id`; **404** software; sin `testsetid` o proceso abierto: **400** (**OA**) vs **500** (**SW**) — **CB10** | C | OA, SW, **CB10** |
| GET | `/software/test/{id}` | Estado del proceso de habilitación | `id` = `software_id` | Lista procesos; más reciente primero (**S**, OV 2026-10-02); esquema respuesta **N** en **OA** | S | OA, OV |
| GET | `/software` | Listar software (`testsetid`, `test_process`) | Bearer | 200 paginado | O | SW, OA |

En sandbox la emisión suelta no sustituye el set formal de producción (**I**).

## Consultas bloqueadas en sandbox (HTTP 403)

La API responde `error_code: "NOT_AVAILABLE_IN_SANDBOX"` con `operation` y `how_to_proceed` (**O** QK:472-480). Rutas existen en **OA** pero el comportamiento DIAN directo no aplica en sandbox.

| Método | Ruta | Uso en producción | Alternativa sandbox (`how_to_proceed`) | Tag | Fuente |
|--------|------|-------------------|----------------------------------------|-----|--------|
| GET | `/acquirer` | Datos adquirente en DIAN | Enviar `customer` completo al emitir | O | QK, OA |
| GET | `/numbering-range` | Rangos autorizados + sync | `POST /resolutions`; sync **solo producción** | C | QK:477, DR:135 (**CB3**) |
| GET | `/exchange-emails` | Correo intercambio DIAN | Correo del adquirente en el JSON | O | QK, OA |
| POST | `/status/zip/{trackId}` | `GetStatusZip` DIAN | `response` al emitir o `GET /documents/{uuid}` | O | QK, OA |
| POST | `/status/document/test/{trackId}` | Estado en habilitación DIAN | Idem | O | QK, OA |

Parámetro `sync` en `GET /numbering-range`: **no** aparece en **OA** (**N**). Guía **DR:151** describe sync solo producción; no verificada aquí contra **OA**. En sandbox la guía indica **403**, no sync (**O** QK).

## Emisión con magic values (referencia)

Cabecera `X-Sandbox-Force-Status` en **cualquier** endpoint de generación/transmisión listado en **MV** (factura, notas, DS, nómina, autoincremento). Matriz **MV** afirma compatibilidad con los 32 valores en todas las filas; listado en [payload.md](payload.md#catálogo-x-sandbox-force-status).

| Método | Ruta | Notas sandbox | Tag | Fuente |
|--------|------|---------------|-----|--------|
| POST | `/invoice` | FEV, salud; **MV** incluye POS vía esta ruta (**CB4**) | C | MV:19, QK:225 |
| POST | `/pos` | **QK**/**TC** listan ruta; **MV**/**OA**/**PM**/**PMv3** no; **CB4** | C | QK:257, MV:34, **CB4** |
| POST | `/notes/credit` | NC | O | MV, QK |
| POST | `/notes/debit` | ND | C | MV, QK (no OA; ver **notas:CN1**) |
| POST | `/ds/document` | DS | O | MV, QK |
| POST | `/ds/adjustment-note` | Nota ajuste DS | O | MV, QK |
| POST | `/ep/payroll` | Nómina | O | MV, QK |
| POST | `/ep/payroll/replace` | Reemplazo | O | MV |
| POST | `/ep/payroll/delete` | Eliminación | O | MV |
| POST | `/auto-increment/invoices` | FEV autoincremento; `prefix` (**CB9**); `initial_number` no es cursor (p. ej. FEV2/FEV3 con `initial_number` fijo en **2**, OV 2026-09-30) → [facturas](../facturas/README.md) | C | MV, **CB9**, OV |
| POST | `/auto-increment/credit-notes` | NC autoincremento | O | MV |
| POST | `/auto-increment/debit-notes` | ND autoincremento | O | MV |
| POST | `/auto-increment/support-documents` | DS autoincremento | O | MV |
| POST | `/auto-increment/adjustment-notes` | Ajuste DS autoincremento | O | MV |
| POST | `/auto-increment/pos-documents` | POS autoincremento | O | MV |
| POST | `/auto-increment/pos-credit-notes` | **QK** y **PM**; **MV**/**OA** no; **CB5** | C | QK:443, MV:35, **CB5** |
| POST | `/auto-increment/pos-debit-notes` | **QK** y **PM**; **MV**/**OA** no; **CB5** | C | QK:444, MV:35, **CB5** |

Detalle payloads por tipo: secciones de emisión enlazadas en [README.md](README.md).

## Estado, PDF y consultas permitidas

| Método | Ruta | Propósito en sandbox | Tag | Fuente |
|--------|------|----------------------|-----|--------|
| POST | `/status/document/{trackId}` | Estado documento (simulado / interno) | O | QK:467 |
| GET | `/documents/{uuid}/files` | PDF/XML asociados | O | QK:468 |
| POST | `/documents/pdf/{trackId}` | PDF (colección Postman §4) | O | OA, PM |

Consultas generales `GET /documents`, `GET /status`: [consultas-numeracion/endpoints.md](../consultas-numeracion/endpoints.md).

## RADIAN y bulk (sandbox)

Módulo recepción **habilitado** en sandbox; cupo **ilimitado** (**O** QK:332-333). Prerrequisitos: numeración eventos (`type_document_id` **12**), persona recepción, modo manual/automático (**O** QK:334-338). Endpoints `/events/*` y `POST /bulk/documents` con paridad declarada (**O** QK:420-465). `/events/*` **no** requieren magic values (**O** MV:282). `POST /bulk/documents` **no** figura en la matriz **MV:194-210**; items con `ERROR_500`/`ERROR_TIMEOUT` en envío masivo quedan en `POSSIBLY_SENT` (**O** MV:89). Cabecera magic en bulk: **I**/**N** hasta probar.

La colección **PM** actual **no** incluye carpeta RADIAN (11.ª carpeta solo en **PK** embebido — **CB2**).

## Configuración y utilidades (paridad declarada)

Familias con el mismo comportamiento que producción según **QK:484-495**: `/company/*`, `/resolutions/*`, `/software/*`, `/currency/*`, `/settings/*`, `/webhooks/*`, `/memberships/*`, `/numbers-to-letters`, `/digit-verification` (ubicación base auxiliar: [facturas:C10](../facturas/contradicciones.md)).