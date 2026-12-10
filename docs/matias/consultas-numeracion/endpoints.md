# Endpoints — consultas, estado, descargas y autoincremento

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Rutas relativas a la base UBL2.1 del ambiente (sandbox o producción). Auth: `Authorization: Bearer TOKEN`, `Accept: application/json` en consultas (**O** AG, RJ).

## Consulta y listado

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| GET | `/documents` | Listado y filtros | Auth; filtros: ver **CQ1** | `dataRecords.data[]` (**QS**) u `data`+`meta` (**OA**) | C | QS, OA (**facturas:C8**, **CQ1**) |
| GET | `/documents/{uuid}` | Detalle por uuid de envío o anti-duplicados | `uuid` path; `client_uuid` opcional | **QS:** `dataRecord`; **OA:** sobres `success`+`data` (objeto). Inexistente: **CQ2** | C | QS, OA (**facturas:C3**, **CQ2**) |
| GET | `/documents/last` | Último documento **válido** por resolución | **QS:** `resolution`; `prefix` opcional. **OA:** solo `client_uuid`. **PMv3:** `prefix` sin `resolution` | Objeto en `dataRecords.data` (**QS**); también `dataRecord` singular (**SQ2**) u `data` (**OA**) | C | QS:108, OA:9111 (**CQ3**, **SQ2**) |
| GET | `/documents/consume` | Reporte anual de documentos validados (no es consumo de plan) | Auth; `p_year` y `p_type` opcionales (defaults año actual y `1`); `_dni` o `p_dni` obligatorio solo si `p_type=6` | `dataRecords.data[]` según `p_type` | O | QS:158-160, OA |
| GET | `/documents/{uuid}/files` | Metadatos de archivos (PDF/XML/AR) por uuid de envío | `uuid` | `dataRecords.data[]` (**QS**) u `data[]` (**OA**) | C | QS:549, OA (**CQ13**) |

Parámetros de `GET /documents` documentados en **QS** y ausentes en **OA** (**facturas:C8**, **CQ1**): `order_number`, `query`, `number`, `prefix`, `resolution`, `document_type`, `document_key`, `document_status` (default **`-1`** todos; `0` no validados; `1` validados; `PENDING_RESEND` solo con `-1`), `limit` (máx. **50**, default **20** en QS). **OA** declara `page`, `per_page` (default **15**).

`document_number` en listados viene **con prefijo** (ej. `PREF836`); el body de emisión manual lleva consecutivo **sin** prefijo (**O** QS, BF).

## Estado

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| GET | `/status` | Estado **interno** Matías + QR | Filtros: `number` (con prefijo), `prefix`, `resolution`, `order_number`, `type_document_id` / `document_type` | `document.validation_state`, `document.document_key`, `document.is_valid`, `document.qr` | O | QS:739, OA:2922 |
| POST | `/status/document/{trackId}` | Estado en **producción** vía DIAN | `trackId` = CUFE/CUDE | `response` (IsValid, StatusCode…), `is_valid` 0/1 (**PMv3** a veces omite `is_valid` en raíz) | O | QS:589, OA, PMv3 |
| POST | `/status/zip/{trackId}` | Estado habilitación (ZIP); conserva `ResponseDian` | `trackId` pruebas | `ResponseDian`; sandbox **403** `NOT_AVAILABLE_IN_SANDBOX`; **404** si no existe | O | QS:675, OA:2814 |
| POST | `/status/document/test/{trackId}` | Estado habilitación (test) | `trackId` CUFE prueba | `ResponseDian`; sandbox **403** `NOT_AVAILABLE_IN_SANDBOX`; **404** si no existe | O | QS:708, OA:2861 |

**GET /status:** si hay varios registros para el mismo `number`, se prefiere el validado por la DIAN y luego el más reciente (**O** QS, OA). `document.is_valid` es `true` solo con validación DIAN; estados intermedios → `false` + `validation_state` (**O** QS:788).

**POST /status/document/{trackId}`:** regla 90 deja `is_valid` en `0` (**O** QS:658). Documento ya validado no se «degrada» en Matías aunque esta consulta falle (**O** QS:659). Errores **404** / **409** `DOCUMENT_IN_TRANSMISSION` (**O** QS, OA).

Valores de `validation_state`: tabla en [payload.md](payload.md). Alineado con criterios de `DELETE` (**O** QS:361).

## Descargas

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| POST | `/documents/pdf/{trackId}` | PDF | `trackId`; query `regenerate` 0\|1 (default 0) | `pdf.path`, `pdf.url`, `pdf.data` (**QS**); **OA** también `outputName` (**facturas:C16**) | C | QS:432, OA |
| GET | `/documents/xml/{trackId}` | XML firmado | `trackId` | **OA:** `application/xml`; **QS**/**PMv3:** JSON con `XmlBytesBase64` (**CQ9**). Plan FREE → **403** | C | QS:500, OA (**facturas:C4**, **CQ9**) |
| POST | `/documents/attached/{trackId}` | Adjunto ApplicationResponse (AR) DIAN | `trackId`; body `regenerate` opcional (**PMv3**) | JSON `attachedDocument` + `success` (**PMv3**); no asumir binario ZIP directo (**CQ9**) | C | QS:533, OA, PMv3 (**CQ9**) |
| POST | `/documents/sendmail/{trackId}` | Reenviar correo documento **validado** | `trackId`; body obligatorio (**CQ7**) | Mensaje de proceso iniciado | C | ES:154, OA (**facturas:C15**, **CQ7**) |

**QS** indica que `GET /documents/xml/{trackId}` también acepta **POST** en la misma ruta (**facturas:C4**). **OA** solo documenta **GET**.

`regenerate=1` en PDF recalcula QR acorde al `trackId` consultado (**O** QS:447).

## Eliminación y reenvío histórico

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| DELETE | `/documents/{id}` | Borrar registro **no** tenido por la DIAN | `id` entero del envío | 200 mensaje éxito; ver estados permitidos | O | QS:352, OA:9247 |
| POST | `/documents/{uuid}/resend` | Reconstruir desde historial y retransmitir | `uuid` envío; sin body | Como emisión; **CUFE nuevo** si transmite | O | AI:303, OA |

**DELETE:** permitido solo con `validation_state` `NOT_VALIDATED` o `NOT_FOUND_OR_REJECTED` y sin autorización DIAN definitiva; **no** con 98, regla 90, pendientes ni sin respuesta DIAN (**O** QS:361, OA description). Errores **400**/**404**/**409** (**O** QS, OA).

**resend** ≠ **PATCH autoincrement:** no edita JSON; conserva `shareholders` y `payable_rounding_amount`; excluye `health`, `additional_data`, `customer.extra_data` y `lines[].extra_data`; fuerza email+PDF (**O** AI:323-324).

## Numeración automática — POST

Body = emisión del tipo correspondiente **sin** `document_number` (**O** AI). Query `client_uuid` opcional.

| Método | Ruta | Tipo(s) en payload | Respuesta | Errores propios auto | Tag | Fuente |
|--------|------|-------------------|-----------|----------------------|-----|--------|
| POST | `/auto-increment/invoices` | FEV `7` | Igual `POST /invoice` | **OA:** **200**/**402**/**422**; además códigos de emisión (**AI**, **CQ4**) | C | OA:1170, AI |
| POST | `/auto-increment/credit-notes` | NC `5`, POS `94` | Igual `POST /notes/credit` | **OA** solo **200**; errores según **AI** (**CQ4**) | C | OA, AI, **notas:CN7** (**CQ11**) |
| POST | `/auto-increment/debit-notes` | ND `4`, POS `93` | Igual notas débito | **OA** solo **200**; errores según **AI** (**CQ4**) | C | OA, AI (**CQ11**) |
| POST | `/auto-increment/pos-documents` | POS `20` | Igual POS | **OA** solo **200**; errores según **AI** (**CQ4**) | C | OA, AI |
| POST | `/auto-increment/support-documents` | DS `11` | Igual DS | **OA** solo **200**; errores según **AI** (**CQ4**) | C | OA, AI |
| POST | `/auto-increment/adjustment-notes` | Nota de ajuste DS `15` | Igual nota ajuste | **OA:** **200**/**402**/**422**; además **AI** (**CQ4**) | C | OA:1452, AI |

No existen rutas `/auto-increment/pos-credit-notes` ni `pos-debit-notes` (**MV:34-36**, **OA**). **PM**/**PMv3** usan `credit-notes`/`debit-notes` con `type_document_id` 94/93 (**CQ11**). Decisión coral: esas rutas con 94/93; validar en sandbox.

Errores de emisión comunes (`409 DOCUMENT_IN_*`, `503`, `500 DOCUMENT_POSSIBLY_SENT`, warnings): [errores-y-reintentos.md](errores-y-reintentos.md) y [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md).

## Numeración automática — PATCH (reenvío corregido)

`{uuid}` = uuid del **envío** (raíz `uuid` en éxito; `data.shipping_history_uuid` en **400** uuid duplicado), **no** el uuid del body (**O** AI:230).

| Método | Ruta | Propósito | HTTP documentados | Tag | Fuente |
|--------|------|-----------|-------------------|-----|--------|
| PATCH | `/auto-increment/invoices/{uuid}` | Reenvío FEV rechazada | **OA** (invoices): **200**/**404**/**422**; **AI:** además 400/409/503/500 (**CQ4**) | C | AI:218, OA:853 |
| PATCH | `/auto-increment/credit-notes/{uuid}` | Reenvío NC | **OA** solo **200**; errores según **AI** (**CQ4**) | C | AI, OA |
| PATCH | `/auto-increment/debit-notes/{uuid}` | Reenvío ND | **OA** solo **200**; errores según **AI** (**CQ4**) | C | AI, OA |
| PATCH | `/auto-increment/pos-documents/{uuid}` | Reenvío POS `20` | **OA** solo **200**; errores según **AI** (**CQ4**) | C | AI:291, OA |
| PATCH | `/auto-increment/support-documents/{uuid}` | Reenvío DS | **OA** solo **200**; errores según **AI** (**CQ4**) | C | AI, OA |
| PATCH | `/auto-increment/adjustment-notes/{uuid}` | Reenvío nota ajuste | **OA** solo **200**; errores según **AI** (**CQ4**) | C | AI, OA |

Reutiliza número, resolución y prefijo; body = JSON corregido completo (**O** AI:226).

## Resolución y contador (soporte a autoincremento)

| Método | Ruta | Propósito | Notas | Tag | Fuente |
|--------|------|-----------|-------|-----|--------|
| GET | `/resolutions` | Listar rangos activos | Filtros **DR** vs **OA** (**facturas:C8**) | C | DR, OA |
| GET | `/resolutions/{id}` | Detalle por `id` path | No usar como contador vivo (**SQ5**, **CQ6**) | S | OV (**SQ5**) |
| GET | `/numbering-range` | Rangos activos y **sincronización DIAN** (no solo lectura) | `type_id` software (`1` facturación, `3` DS, `4` POS; no `type_document_id`). `sync` default **1** (**DR:146**). Mapeo al sincronizar (**DR:152-153**). Respuesta producción: `ResponseDian`+`sync` (**DR**, **CQ5**); **QS**/`dataRecords` distinto. Sandbox sin `softwareCode`: **500** (**SQ3**). Prod.: ver **SQ10** / **CQ5** | C | QS:911, DR, OA (**CQ5**, **SQ3**, **SQ10**) |

Conciliación manual vs autoincremento: [payload.md — Conciliación](payload.md#conciliación-manual-vs-autoincremento) (**CQ6**).