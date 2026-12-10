# Endpoints — documento soporte (11) y nota de ajuste (15)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Rutas relativas a `https://sandbox-api.matias-api.com/api/ubl2.1` (sandbox) o `{{url}}` (producción). Prefijo `/api/ubl2.1` omitido como en la documentación Matías.

Consulta, PDF, XML, estado, `DELETE` no validados: [facturas/endpoints.md](../facturas/endpoints.md) (`trackId` = **CUDS** del DS o de la nota, **O** RJ, **SD3**).

## Emisión manual

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| POST | `/ds/document` | DS (`type_document_id` 11) | Body [payload.md](payload.md). Query: `client_uuid` opcional | 200: `uuid`, `XmlDocumentKey` (CUDS), `response`; 402/409/422/503 según OA | O | OA, SP, BF |
| POST | `/ds/adjustment-note` | Nota de ajuste DS (`15`) | Body con `billing_reference` (+ `discrepancy_response` si aplica, **CD6**) | Igual semántica que DS | O | OA, SP, BF |

- Misma semántica de respuesta, warnings regla 90, `409` por `uuid` y `DOCUMENT_IN_*` que `POST /invoice` (**O** SP:148, SP:203, IP, RJ).
- Idempotencia por `uuid`: aplica a `/ds/*` (**O** BF:134).
- HTTP **500** `DOCUMENT_POSSIBLY_SENT`: **O** en **SP:148, 203**, **IP:324, 435**, **MV:85-86**; **OA** no declara **500** en `/ds/*` (**C** **CD24**).

## Autoincremento

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| POST | `/auto-increment/support-documents` | DS; Matías asigna consecutivo | Como manual **sin** `document_number`; `client_uuid` opcional; `type_document_id` 11 | 200; **400** `uuid` ya usado → estado del envío original (**O** AI:65, BF:135); **409** rango agotado (**O** AI:59); OA solo declara **200** en POST (**C** **CD9**) | C | OA, AI, BF |
| POST | `/auto-increment/adjustment-notes` | Nota ajuste DS (`15`) | Igual | 200; **402** límite membresía; **422** validación; **400**/`409`/`503`/`500` según **AI**; OA declara **200**/**402**/**422** en POST (**C** **CD9**) | C | OA, AI, BF |
| PATCH | `/auto-increment/support-documents/{uuid}` | Reenvío DS autoincrement rechazado | `{uuid}` = `uuid` del **envío**; body corregido | 200; 404 sin envío; 400 ya validado (**facturas:C2**); 409 `DOCUMENT_IN_*` o `uuid` duplicado; 503 `DIAN_STATUS_UNAVAILABLE`; 500 `DOCUMENT_POSSIBLY_SENT` (**O** AI:233-248) | C | OA (**CD9**), AI |
| PATCH | `/auto-increment/adjustment-notes/{uuid}` | Reenvío nota ajuste autoincrement | Igual | Igual | C | OA (**CD9**), AI |

- `document_number` en POST autoincrement → 422 (**O** AI, **facturas:C18**).
- Sin resolución/`prefix` cuando la resolución lo exige: ver **facturas:S2**.
- **PMv3** etiqueta `PATCH /auto-increment/support-documents/{uuid}` con body de factura (`type_document_id` **7**); no usar ese ejemplo (**O** **CD9**).

## Catálogos relevantes

Patrón público `dataRecords.data[]` (**O** PD:8-21, PMv3). OA no define schema de respuesta en muchos catálogos. En catálogos públicos no enviar `client_uuid` aunque **OA** lo declare opcional (**notas:CN12**, **PD:5**).

| Método | Ruta | Uso en DS/15 | En OA | Tag | Fuente |
|--------|------|--------------|-------|-----|--------|
| GET | `/document-type` | Confirmar ids 11 y 15 (**SD1**); rutas plurales `/document-types`, `/type-documents`, `/typedocuments` → **404** | Sí | C | OA, PMv3 (**CD10**), OV (**SD5**) |
| GET | `/countries` | `country_id` no residente (`DSAJ17b`) | Sí | O | PD, OA, SP |
| GET | `/cities` | `customer.city_id` residente | Sí | O | PD, facturas |
| GET | `/currencies` | `currency_id` y `payment_exchange_rate.currency_id` (no residente; **facturas:C12**) | Sí | C | OA, BF:297, PD (**CD8**, **CD20**) |
| GET | `/operation-type` | Validar ids 9 y 10 (y otros en catálogo) | Sí | C | OA, BF, PMv3 (**CD7**, **notas:CN12**) |
| GET | `/correction-notes` | `discrepancy_response.response_id` en nota 15; filtrar `document_id` **15** (**CD11**) | Sí | C | OA, PMv3, PD (**CD6**, **CD11**) |
| GET | `/identity-documents` | Tipo doc. del vendedor en `customer` | Sí | O | BF, PD |
| GET | `/taxes` | `tax_id` IVA y retenciones en líneas/cabecera | Sí | O | OA, facturas |

Demás catálogos de líneas, impuestos, pagos: [facturas/endpoints.md — Catálogos públicos](../facturas/endpoints.md#catálogos-públicos-sin-token).

### `GET /document-type` (evidencia sandbox)

| `type_document_id` | code | Algoritmo | Prefijo catálogo | `apply_notes` | Tag | Fuente |
|--------------------|------|-----------|------------------|---------------|-----|--------|
| 11 | 05 | CUDS-SHA384 | `ds` | 1 | O / S | PMv3, BF:218-219, OV (**SD1**) |
| 15 | 95 | CUDS-SHA384 | `nas` | 0 | O / S | PMv3, BF:218-219, OV (**SD1**) |
| 99 | 999 | CUDS-SHA384 | `ad` | 0 | O | PMv3, BF:248 |

Contrastar en runtime con **BF:218-219** y **DR**; divergencias en **CD10**.

## Resoluciones

Mismas rutas que facturas (`GET /resolutions`, `POST /resolutions`, `GET /numbering-range`, …). El rango debe estar habilitado para el `type_document_id` emitido (**O** DR:27-28).

| Tema | Detalle | Tag | Fuente |
|------|---------|-----|--------|
| `type_document_id` en resolución | `11` para DS, `15` para nota de ajuste | O | DR:27-28 |
| `GET /numbering-range?type_id=` | `type_id` = software (**1** facturación, **3** DS, **4** POS), **no** `type_document_id`. Valores **1** y **3** no sirven en `POST /resolutions` (**O** DR:33). Al crear resoluciones manualmente usar **11**/**15**, nunca 1/3. `3` = software DS; rangos sin `TechnicalKey` → `11`; `sync` default **1** solo sincroniza si `environment_id` es producción (**O** DR:146, DR:151). **OA** no documenta `type_id` (**CD14**, **CD21**, **empresa-configuracion:CG5**). Sandbox: **403** `NOT_AVAILABLE_IN_SANDBOX` → `POST /resolutions` (**O** QK:477). Producción: sin `identification` en software DS (`type_id` 3) → **500** `softwareCode` (**S**, **SD4**) | C | DR:33, DR:145-152, QK, OV |
| `type_id=1` (facturación) | También puede guardar rangos DS (sin clave técnica) como `11` | O | DR:152 |
| Nota 15 en `numbering-range` | DR:152 solo menciona guardado explícito de tipos 7, 11 y 20 en producción | C | DR (**CD12**) |

Registrar rangos de tipo `15` con `POST /resolutions` si no aparecen al sincronizar (**I**, análogo **notas:CN15**).