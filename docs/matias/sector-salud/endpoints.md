# Endpoints — sector salud

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Rutas relativas a `https://sandbox-api.matias-api.com/api/ubl2.1` (sandbox) o `{{url}}` (producción). Prefijo `/api/ubl2.1` omitido como en la documentación Matías.

Consulta, PDF, XML, estado y `DELETE`: [facturas/endpoints.md](../facturas/endpoints.md) (`trackId` = CUFE o CUDE según documento).

## Emisión (cuerpo con `health`)

Mismas rutas que facturas y notas; el sector salud no añade paths propios de emisión.

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| POST | `/invoice` | FEV (`7`) con objeto `health` | Body [payload.md](payload.md); `client_uuid` opcional | 200: `uuid`, `XmlDocumentKey` (CUFE), `response`; 409/503/422 | O | OA, IP, IH |
| POST | `/auto-increment/invoices` | FEV salud sin `document_number` | Igual sin consecutivo | Como emisión | O | OA, AI |
| PATCH | `/auto-increment/invoices/{uuid}` | Reenvío FEV autoincrement rechazada | `{uuid}` path; `client_uuid` query opcional (OA:830); body corregido | 200/404/422 (**O** OA:852-861); 400/409/503/500 (**I** de tabla emisión **POST**, PKH:447-455, **facturas:C2**) | C | OA, PKH |
| POST | `/notes/credit` | NC (`5`) sector salud | `health` + `billing_reference` + `discrepancy_response` | 200 + CUDE | O | OA, CNH |
| POST | `/notes/debit` | ND (`4`) sector salud | Igual | Igual | C | IP, AG (no OA, **notas:CN1**) |
| POST | `/auto-increment/credit-notes` | NC autoincrement | Sin `document_number` | Como notas | O | OA, AI |
| POST | `/auto-increment/debit-notes` | ND autoincrement | Igual | Igual | O | OA, AI |
| PATCH | `/auto-increment/credit-notes/{uuid}` | Reenvío NC | Envío `uuid` | Como [notas/endpoints.md](../notas/endpoints.md) | C | OA, AI |
| PATCH | `/auto-increment/debit-notes/{uuid}` | Reenvío ND | Envío `uuid` | Igual | C | OA, AI |

Idempotencia por `uuid` en body: aplica igual que FEV (**O** BF, AG).

## Catálogos sector salud (tablas maestras)

Patrón de respuesta: `{ "dataRecords": { "data": [ … ] }, "success": true }` (**O** PD:12-20, **SH1**). Campos por fila: `code`, `description` en PMv3/OA; **PD:16** muestra también `id` y `name` (**CH5**, **SH1**).

| Método | Ruta | Propósito | Auth | Query | En OA | Tag | Fuente |
|--------|------|-----------|------|-------|-------|-----|--------|
| GET | `/health/user-type` | Tipo de usuario (afiliado, beneficiario, etc.) | Sin token; no enviar `client_uuid` (**notas:CN12**) | Sin query requerida (**PD:4-5**) | Sí | C | OA:11444, PD:58, **notas:CN12** |
| GET | `/health/contracting` | Modalidad de contratación/pago `01`–`04` | Sin token; **notas:CN12** | Sin query requerida | Sí | O | OA:11471, PD:59, **notas:CN12**, **SH1** |
| GET | `/health/coverage` | Cobertura/plan `01`–`17` (`16`/`17` UPC) | Sin token; **notas:CN12** | Sin query requerida | Sí | O | OA:11498, PD:60, **notas:CN12** |
| GET | `/health/collection-concepts` | `conceptoRecaudo` `01`–`05` para `prepaid_payments.scheme_id` | Sin token; **notas:CN12** | Sin query requerida | Sí | O | OA:14468, PD:61, **notas:CN12** |
| GET | `/health/invoice-without-contract-justifications` | Causales factura sin contrato `01`–`07` | Público (**I**; no en **PD**) | No enviar `client_uuid` (**notas:CN12**) | Sí | C | OA:11525, **CH5**, **notas:CN12** |
| GET | `/health/operation-types` | Códigos `SS-CUFE` … `SS-SinAporte` | Público (**I**; no en **PD**) | No enviar `client_uuid` (**notas:CN12**) | Sí | C | OA:11552, **CH5**, **notas:CN12** |

**PD** lista cuatro rutas `/health/*`; **OA** declara seis (**CH5**). **PMv3** agrupa las seis bajo «Sector Salud».

### Uso en el adaptador

| Catálogo | Campo JSON que alimenta |
|----------|-------------------------|
| `/health/contracting` | `health.payment_modality` |
| `/health/coverage` | `health.coverage` |
| `/health/invoice-without-contract-justifications` | `health.justification_without_contract` |
| `/health/collection-concepts` | `prepaid_payments[].scheme_id`: `01` Copago, `02` Cuota moderadora, `03` PVS, `04` Anticipo (XML); `05` solo RIPS (**O** BF:607, PD:61) |
| `/health/operation-types` | Validar `health.operation_type` |
| `/health/user-type` | RIPS / PDF (bloque «INFORMACIÓN DEL USUARIO», **O** BF:1760-1767); **N** campo raíz `users` en **OA** |

No cachear textos normativos: resolver códigos en runtime del ambiente.

## Resoluciones y catálogos comunes

Resoluciones y demás tablas DIAN: [facturas/endpoints.md — Catálogos públicos](../facturas/endpoints.md#catálogos-públicos-sin-token) y [catalogos/endpoints.md](../catalogos/endpoints.md) si aplica.