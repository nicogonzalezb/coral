# Notas crédito y débito — API Matías (UBL 2.1 / DIAN Colombia)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Documentación para agentes que implementen el adaptador del proveedor (crate `infra`) hacia Matías (LOPEZSOFT). Alcance: **nota crédito** (`type_document_id` **5**, code DIAN 91), **nota débito** (**4**, 92), **nota crédito POS** (**94**), **nota débito POS** (**93**), emisión manual y autoincremento, referencia al documento ajustado, consulta/descarga vía los mismos endpoints que facturas.

**Fuera de alcance:** documento soporte y notas de ajuste DS (`11`/`15`, `POST /ds/*`, `auto-increment/adjustment-notes`), nómina, RADIAN, sector salud, factura de venta (`7`) salvo como documento referenciado, webhooks, bulk.

## Tags y siglas de fuente

| Tag | Significado |
|-----|-------------|
| **O** | Oficial (documentación Matías) |
| **I** | Inferido (origen indicado en celda) |
| **S** | Verificado en sandbox por pruebas previas; detalle en [contradicciones.md](contradicciones.md) |
| **N** | No documentado en fuentes consultadas |
| **C** | Contradicción entre fuentes; id en [contradicciones.md](contradicciones.md) |

| Sigla | Archivo |
|-------|---------|
| OA | [openapi.json](https://docs.matias-api.com/openapi.json) |
| BF | [docs/billing-fields.md](https://docs.matias-api.com/docs/billing-fields.md) |
| IP | [docs/endpoints/invoices-pos.md](https://docs.matias-api.com/docs/endpoints/invoices-pos.md) |
| QS | [docs/endpoints/queries-status.md](https://docs.matias-api.com/docs/endpoints/queries-status.md) |
| AI | [docs/endpoints/autoincrement.md](https://docs.matias-api.com/docs/endpoints/autoincrement.md) |
| DR | [docs/endpoints/dian-resolutions.md](https://docs.matias-api.com/docs/endpoints/dian-resolutions.md) |
| PD | [docs/endpoints/public-dian.md](https://docs.matias-api.com/docs/endpoints/public-dian.md) |
| RJ | [docs/response-json.md](https://docs.matias-api.com/docs/response-json.md) |
| MV | [docs/sandbox/magic-values.md](https://docs.matias-api.com/docs/sandbox/magic-values.md) |
| CE | [docs/use-cases/common-errors.md](https://docs.matias-api.com/docs/use-cases/common-errors.md) |
| AG | [ai/AGENTS.md](https://docs.matias-api.com/ai/AGENTS.md) |
| SK | [ai/matias-api-skill/SKILL.md](https://docs.matias-api.com/ai/matias-api-skill/SKILL.md) |
| PM | [sandbox-quickstart.postman_collection.json](https://docs.matias-api.com/sandbox-quickstart.postman_collection.json) |
| QK | [docs/sandbox/quickstart.md](https://docs.matias-api.com/docs/sandbox/quickstart.md) |
| IA | [docs/endpoints/intro-auth.md](https://docs.matias-api.com/docs/endpoints/intro-auth.md) |
| ES | [docs/endpoints/email-sending.md](https://docs.matias-api.com/docs/endpoints/email-sending.md) |
| DI | [docs/intro.md](https://docs.matias-api.com/docs/intro.md) |
| JN | [Ejemplos JSON (jsons-billing, jsons-pos, jsons-support-document)](https://docs.matias-api.com/docs/jsons-billing/invoice.md) (ejemplos JSON de notas) |
| PMv3 | [Postman Documenter v3](https://documenter.getpostman.com/view/8699065/2s9YyvBLby) (colección v3 con respuestas reales) |
| GL | [docs/glossary.md](https://docs.matias-api.com/docs/glossary.md) |

**Qué fuente manda** cuando difieren (igual que [facturas](../facturas/README.md)):

1. Comportamiento real en sandbox (**S**) para decidir implementación.
2. **OA** para rutas, métodos, códigos HTTP y nombres de schema.
3. **BF** para campos, defaults y reglas de cálculo (el schema OA es incompleto: no declara `billing_reference` ni `discrepancy_response`).
4. **AG/SK** para idempotencia y reintento.
5. **IP/RJ/CE** para respuestas y errores.
6. **PM/JN** solo para ejemplos.

Toda divergencia se registra en [contradicciones.md](contradicciones.md).

## Ambientes

Ver [facturas/README.md — Ambientes](../facturas/README.md#ambientes). Misma base sandbox `https://sandbox-api.matias-api.com/api/ubl2.1`.

## Autenticación y cabeceras

Ver [facturas/README.md — Autenticación](../facturas/README.md#autenticación-y-cabeceras). En emisión: `Authorization`, `Content-Type: application/json`, `Accept: application/json`, `?client_uuid=` opcional.

## Tipos de documento (notas)

| `type_document_id` | Code DIAN | Uso coral | Algoritmo clave emitida | Tag | Fuente |
|--------------------|-----------|-----------|-------------------------|-----|--------|
| **5** | 91 | NC sobre FEV u otro doc con `billing_reference` | CUDE-SHA384 | O | BF, **SN1** |
| **4** | 92 | ND sobre documento referenciado | CUDE-SHA384 | O | BF, **SN1** |
| **94** | 94 | NC sobre POS (`20`) | CUDE-SHA384 | O | BF, **SN1** |
| **93** | 93 | ND sobre POS (`20`) | CUDE-SHA384 | O | BF, **SN1** |

Los ids salen de **BF** y de **PM**; `GET /document-type` existe en **OA** sin enumerar ids (ids comprobados en sandbox, **SN1**). El prefijo sugerido en catálogo (`nc`, `nd`, etc.) **no** sustituye el `prefix` de la resolución DIAN activa (**SN4**).

La nota emitida tiene **CUDE** en `XmlDocumentKey`; el documento referenciado aporta **CUFE** o **CUDE** en `billing_reference.uuid` según el tipo original (**O** BF, **SN3**).

## Cuándo NC vs ND

| Objetivo | Tipo | `type_document_id` | Tag | Fuente |
|----------|------|-------------------|-----|--------|
| Devolución, descuento, anulación (valor ↓) | Nota crédito | 5 (FEV) o 94 (POS) | O | IP, GL, BF |
| Intereses, cargos, corrección al alza (valor ↑) | Nota débito | 4 o 93 | O | IP, GL, BF |

Elegir **94/93** si el documento ajustado es POS (`20`); **no** usar `5`/`4` para anular o ajustar un POS (**SN2**, inferido del catálogo).

## Flujo de emisión (manual)

1. **Token** — Ver facturas.
2. **Resolución** — Rango habilitado para el `type_document_id` de la nota (`GET /resolutions`).
3. **Factura u origen válido** — Para notas con referencia: CUFE/CUDE y número **con prefijo** del documento autorizado.
4. **Catálogos** — `GET /correction-notes` (filtrar por `document_id`, **CN10**) → `discrepancy_response.response_id`; demás vía [endpoints.md](endpoints.md) y [facturas/endpoints.md](../facturas/endpoints.md).
5. **Armar JSON** — [payload.md](payload.md); `uuid` UUID v4 recomendado (**O** BF, AG).
6. **`POST /notes/credit` o `POST /notes/debit`** (esta última **no está en OA**) — `document_number` sin prefijo en body; referencia en `billing_reference.number` **con** prefijo (**CN1**).
7. **Interpretar respuesta** — Igual que FEV: [facturas/README.md](../facturas/README.md#interpretación-de-la-respuesta-de-emisión); clave en `XmlDocumentKey` = CUDE de la nota.
8. **Post-aceptación** — PDF/XML/correo: mismas rutas que facturas con `trackId` = CUDE de la nota ([endpoints.md](endpoints.md)).

### Variante autoincremento

1. Mismo JSON **sin** `document_number`.
2. `POST /auto-increment/credit-notes` o `POST /auto-increment/debit-notes`; para notas POS (94/93) la misma ruta general (**C** **CN7**).
3. Rechazo DIAN: `PATCH /auto-increment/credit-notes/{uuid}` o `debit-notes/{uuid}` (**O** AI, OA para FEV; **I** para POS, **CN7**). El `{uuid}` del path es el `uuid` del **envío** (`data.shipping_history_uuid`), no el `uuid` del body (**O** AI).

Reglas de huecos, `prefix` y **facturas:S2**: ver [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md).

## Referencia, parcial y anulación

| Escenario | Campos clave | Tag | Fuente |
|-----------|--------------|-----|--------|
| NC/ND con factura | `billing_reference` + `discrepancy_response` | C | BF, JN (**CN2**) |
| NC **parcial** | Líneas/totales = solo lo devuelto/rebajado; `response_id` ej. `1` (devolución parcial) | I | JN (tipo 03), **N** reglas DIAN exactas de tope |
| NC **total** / anulación FEV | Totales que cubren el ajuste; `response_id` `2` (anulación) en ejemplos | I | JN, GL |
| NC/ND sin factura referenciada | `operation_type_id` **15** (NC) o **16** (ND); `invoice_period` obligatorio; el ejemplo **JN** omite `billing_reference` **y** `discrepancy_response` | C | BF, JN (**CN3**) |
| NC (5) o ND (4) sobre factura contingencia **03** | Tras validar FEV tipo **9**; `billing_reference.uuid` = clave que la DIAN asignó a la 03 (**CN8**: CUFE en JN, CUDE en BF); las notas no tienen esquema de contingencia (JN) | C | JN, BF (**CN8**) |
| “Borrar” emisión fallida | `DELETE /documents/{id}` solo si no se transmitió o hay rechazo definitivo (no validados, ni pendientes, ni regla 90, ni sin respuesta DIAN) — **no** sustituye anulación | O | QS |

Anulación de factura **autorizada**: nota crédito (total) referenciando la FEV; **no** `DELETE` (**O** GL, QS).

## Índice

| Archivo | Contenido |
|---------|-----------|
| [endpoints.md](endpoints.md) | Rutas de emisión y catálogos de notas |
| [payload.md](payload.md) | Campos, matriz 5/4/94/93, ejemplos |
| [errores-y-reintentos.md](errores-y-reintentos.md) | Magic values NC/POS, reintento, anulación |
| [contradicciones.md](contradicciones.md) | CN1–CN15, SN1–SN4 |