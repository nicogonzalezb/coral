# Endpoints — notas crédito/débito (5, 4, 94, 93)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Rutas relativas a `https://sandbox-api.matias-api.com/api/ubl2.1` (sandbox) o `{{url}}` (producción). Prefijo `/api/ubl2.1` omitido como en la documentación Matías.

Consulta, PDF, XML, estado, `DELETE` no validados: [facturas/endpoints.md](../facturas/endpoints.md) (`trackId` = **CUDE** de la nota, **O** RJ, **S** **SN3**).

## Emisión manual

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| POST | `/notes/credit` | NC (`5`) o NC POS (`94`) según `type_document_id` | Body [payload.md](payload.md). Query: `client_uuid` opcional | 200: `uuid`, `XmlDocumentKey` (CUDE), `response`; 409/503 con `code`; OA declara además 402 y 422 | O | OA, IP, BF (ids 5/94) |
| POST | `/notes/debit` | ND (`4`) o ND POS (`93`) | Igual | Igual | C | IP, AG, MV (no OA, **CN1**) |

- **OA** solo define `POST /notes/credit`; summary «Nota Crédito o Débito» pero un solo path (**CN1**).
- **`POST /notes/debit`:** documentado en **IP**, **AG**, **MV** y **PM**; **ausente en OA**.
- Misma semántica de respuesta/rechazo que `POST /invoice` (**O** IP, RJ).
- Idempotencia por `uuid`: aplica también a `/notes/*` (**O** BF).

## Autoincremento

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| POST | `/auto-increment/credit-notes` | NC; Matías asigna consecutivo | Como manual **sin** `document_number`; `client_uuid` opcional; `type_document_id` 5 (y 94, **CN7**) | Como emisión; 400/404/409/422 solo en AI | O | OA, AI, BF |
| POST | `/auto-increment/debit-notes` | ND; ids 4 (y 93, **CN7**) | Igual | Igual | O | OA, AI, BF |
| PATCH | `/auto-increment/credit-notes/{uuid}` | Reenvío NC autoincrement rechazada | `{uuid}` = `uuid` del **envío** (`data.shipping_history_uuid`); body corregido; `client_uuid` opcional | 200; 404 sin envío; 400 ya validado (**facturas:C2**); 409 `DOCUMENT_IN_TRANSMISSION`/`DOCUMENT_IN_VALIDATION`; 503 `DIAN_STATUS_UNAVAILABLE`; 500 `DOCUMENT_POSSIBLY_SENT` | C | OA, AI (**facturas:C2**) |
| PATCH | `/auto-increment/debit-notes/{uuid}` | Reenvío ND autoincrement | Igual | Igual | C | OA, AI (**facturas:C2**) |

- Notas POS (94/93): usar las rutas generales `credit-notes` / `debit-notes` (y `/notes/*`); `pos-credit-notes`, `pos-debit-notes` y `/pos` aparecen solo en QK y PM y no en OA ni MV (**C** **CN7**). `PATCH /auto-increment/pos-documents/{uuid}` es reenvío de documentos POS (tipo 20), no de notas.
- `document_number` en POST autoincrement → 422 (**O** AI, **facturas:C18**).
- Sin resolución/prefijo: ver **facturas:S2**.

## Catálogos relevantes

Patrón público `dataRecords.data[]`; OA no define schema de respuesta de estos tres catálogos y los campos varían por catálogo (ver filas, **O** PMv3).

| Método | Ruta | Uso en notas | En OA | Tag | Fuente |
|--------|------|--------------|-------|-----|--------|
| GET | `/document-type` | Confirmar 5, 4, 94, 93 (**SN1**); OA no enumera ids; respuesta con `voucher_name`, `cufe_algorithm`, `prefix` (PMv3); ids 94/93 salen de BF | Sí | C | OA, PD, PMv3 (**CN12**) |
| GET | `/correction-notes` | `discrepancy_response.response_id`; filas con `document_id` (5, 4, 94) | Sí | C | OA, PD, PMv3 (**CN10**, **CN12**) |
| GET | `/operation-type` | Validar ids 11–16 para notas (ids en BF) | Sí | C | OA, PD, BF (**CN12**) |

Demás catálogos de líneas, impuestos, pagos, ciudades: [facturas/endpoints.md — Catálogos públicos](../facturas/endpoints.md#catálogos-públicos-sin-token).

### `GET /correction-notes`

| Aspecto | Detalle | Tag | Fuente |
|---------|---------|-----|--------|
| Auth | Público (tabla maestra) | O | OA |
| Query | `client_uuid` opcional en OA; PD dice que no se necesita | C | OA, PD (**CN12**) |
| Respuesta | `{id, document_id, code, description, document{…}}`; `response_id` (string): no se documenta si es `id` o `code` (**CN10**); filtrar por `document_id` | C | PMv3, BF, JN (**CN10**) |
| Textos de motivos | **JN** (credit-note-type-03, líneas 167-173) cita `3` rebaja total, `4` descuento total; el catálogo real (PMv3) dice otra cosa (**CN10**) | C | JN, PMv3 (**CN10**) |
| POS | Ejemplo NC POS usa `response_id` `16`; ND POS usa `9` (que en el catálogo pertenece a `document_id` 4; no hay filas con `document_id` 93) | C | JN, PMv3 (**CN10**) |

No enumerar todos los ids aquí: resolver en runtime con `GET /correction-notes` del ambiente.

## Resoluciones

Mismas rutas que facturas (`GET /resolutions`, `POST /resolutions`, etc.). El rango debe estar habilitado para el tipo de nota emitida (**O** DR:18-33). En producción `GET /numbering-range` solo guarda rangos de tipos 7, 11 y 20 (**O** DR:152): los de notas (4, 5, 93, 94) hay que registrarlos aparte (**C** **CN15**).