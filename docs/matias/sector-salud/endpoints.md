# Endpoints — sector salud

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Rutas relativas a `https://sandbox-api.matias-api.com/api/ubl2.1` (sandbox) o `{{url}}` (producción). Prefijo `/api/ubl2.1` omitido como en la documentación Matías.

Consulta, PDF, XML, estado y `DELETE`: [facturas/endpoints.md](../facturas/endpoints.md) (`trackId` = CUFE o CUDE según documento).

> ⚠️ **No uses `POST /documents/{uuid}/resend` con documentos de sector salud.** El documento reconstruido por ese endpoint **no incluye el bloque `health`** ni los datos adicionales (`additional_data`, `customer.extra_data`, `lines[].extra_data`), y cambia la fecha/hora y el CUFE/CUDE si llega a la DIAN (**O** AI:324). Para reintentar, **envía de nuevo el JSON completo con el mismo número**; en numeración automática, corrígelo con `PATCH /auto-increment/*/{uuid}` (**O** AI:324).

## Emisión (cuerpo con `health`)

Mismas rutas que facturas y notas; el sector salud no añade paths propios de emisión.

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| POST | `/invoice` | FEV (`7`) con objeto `health` | Body [payload.md](payload.md); `client_uuid` opcional | 200: `uuid`, `XmlDocumentKey` (CUFE), `response`; 402/409/503/422 | O | OA:1513-1529, IP, IH |
| POST | `/auto-increment/invoices` | FEV salud sin `document_number` | Igual sin consecutivo | Como emisión | O | OA, AI |
| PATCH | `/auto-increment/invoices/{uuid}` | Reenvío FEV autoincrement rechazada | `{uuid}` path; `client_uuid` query opcional (OA:830); body corregido | 200/404/422 (**O** OA:852-861); 400/409/503/500 (**O** IP:324, 427-435: la tabla de errores de emisión aplica también a `PATCH /auto-increment/...`; OA:852-862 solo declara 200/404/422) | C | OA, PKH |
| POST | `/notes/credit` | NC (`5`) sector salud | `health` + `billing_reference` + `discrepancy_response` | 200 + CUDE; 402/409/422/503 | O | OA:1581-1597, CNH |
| POST | `/notes/debit` | ND (`4`) sector salud | Igual | Igual | C | IP, AG (no OA, **notas:CN1**) |
| POST | `/auto-increment/credit-notes` | NC autoincrement | Sin `document_number` | Como notas | O | OA, AI |
| POST | `/auto-increment/debit-notes` | ND autoincrement | Igual | Igual | O | OA, AI |
| PATCH | `/auto-increment/credit-notes/{uuid}` | Reenvío NC | Envío `uuid` | Como [notas/endpoints.md](../notas/endpoints.md) | C | OA, AI |
| PATCH | `/auto-increment/debit-notes/{uuid}` | Reenvío ND | Envío `uuid` | Igual | C | OA, AI |

Idempotencia por `uuid` en body: aplica igual que FEV (**O** BF, AG).

## Catálogos sector salud (tablas maestras)

Patrón de respuesta: `{ "dataRecords": { "data": [ … ] }, "success": true }` (**O** PD:12-20, **SH1**). Campos por fila: `code`, `description` en PMv3 (OA sin schema de respuesta); **PD:16** muestra también `id` y `name` (**CH5**, **SH1**).

| Método | Ruta | Propósito | Auth | Query | En OA | Tag | Fuente |
|--------|------|-----------|------|-------|-------|-----|--------|
| GET | `/health/user-type` | Tipo de usuario (afiliado, beneficiario, etc.) | Sin token; no enviar `client_uuid` (**notas:CN12**) | Sin query requerida (**PD:4-5**) | Sí | C | OA:11444, PD:58, **notas:CN12**, **SH1** |
| GET | `/health/contracting` | Modalidad de contratación/pago `01`–`04` | Sin token; **notas:CN12** | Sin query requerida | Sí | C | OA:11471, PD:59, **notas:CN12**, **SH1** |
| GET | `/health/coverage` | Cobertura/plan `01`–`17` (`16`/`17` UPC) | Sin token; **notas:CN12** | Sin query requerida | Sí | C | OA:11498, PD:60, **notas:CN12**, **SH1** |
| GET | `/health/collection-concepts` | `conceptoRecaudo` `01`–`05` para `prepaid_payments.scheme_id` | Sin token; **notas:CN12** | Sin query requerida | Sí | C | OA:14468, PD:61, **notas:CN12**, **SH1** |
| GET | `/health/invoice-without-contract-justifications` | Causales factura sin contrato `01`–`07` | Sin token (**O** OA, PMv3) | No enviar `client_uuid` (**notas:CN12**) | Sí | C | OA:11525, **CH5**, **notas:CN12**, **SH1** |
| GET | `/health/operation-types` | Códigos `SS-CUFE` … `SS-SinAporte` | Sin token (**O** OA, PMv3) | No enviar `client_uuid` (**notas:CN12**) | Sí | C | OA:11552, **CH5**, **notas:CN12**, **SH1** |

**PD** lista cuatro rutas `/health/*`; **OA** declara seis (**CH5**). **PMv3** agrupa cinco bajo «Sector Salud» (sin `collection-concepts`) y trae catálogos obsoletos de `contracting` (12 filas) y `coverage` (15) (**CH5**).

### Uso en el adaptador

| Catálogo | Campo JSON que alimenta |
|----------|-------------------------|
| `/health/contracting` | `health.payment_modality` |
| `/health/coverage` | `health.coverage` |
| `/health/invoice-without-contract-justifications` | `health.justification_without_contract` |
| `/health/collection-concepts` | `prepaid_payments[].scheme_id`: `01` Copago, `02` Cuota moderadora, `03` PVS, `04` Anticipo (solo XML, no en RIPS JSON); `05` solo RIPS (**O** BF:607, PD:61) |
| `/health/operation-types` | Validar `health.operation_type` |
| `/health/user-type` | RIPS / PDF (bloque «INFORMACIÓN DEL USUARIO»; vínculo con el PDF **I**, BF:1760-1767 describe `additional_data` sin mencionar esta ruta); **N** campo raíz `users` en **OA** |

No cachear textos normativos: resolver códigos en runtime del ambiente.

## Resoluciones y catálogos comunes

Resoluciones y demás tablas DIAN: [facturas/endpoints.md — Catálogos públicos](../facturas/endpoints.md#catálogos-públicos-sin-token) y [catalogos/endpoints.md](../catalogos/endpoints.md) si aplica.