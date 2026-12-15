# Documento soporte y nota de ajuste — API Matías (UBL 2.1 / DIAN Colombia)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Documentación para agentes que implementen el adaptador del proveedor (crate `infra`) hacia Matías (LOPEZSOFT). Alcance: **documento soporte** (`type_document_id` **11**, code DIAN **05**, CUDS-SHA384), **nota de ajuste** al DS (`type_document_id` **15**, code **95**), emisión manual y autoincremento, corrección vía nota de ajuste, consulta/descarga con las mismas rutas que facturas.

**Fuera de alcance:** nómina electrónica y nota de ajuste nómina (`13`/`14`, `/ep/*`); POS (`20`) y notas POS (`93`/`94`); RADIAN y sector salud; factura de venta (`7`) salvo comparación; notas crédito/débito FEV (`5`/`4`, [../notas/README.md](../notas/README.md)); webhooks y bulk.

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
| PMv3 | [Postman Documenter v3](https://documenter.getpostman.com/view/8699065/2s9YyvBLby) |
| QK | [docs/sandbox/quickstart.md](https://docs.matias-api.com/docs/sandbox/quickstart.md) |
| IA | [docs/endpoints/intro-auth.md](https://docs.matias-api.com/docs/endpoints/intro-auth.md) |
| ES | [docs/endpoints/email-sending.md](https://docs.matias-api.com/docs/endpoints/email-sending.md) |
| DI | [docs/intro.md](https://docs.matias-api.com/docs/intro.md) |
| GL | [docs/glossary.md](https://docs.matias-api.com/docs/glossary.md) |
| **SP** | [docs/endpoints/support-documents.md](https://docs.matias-api.com/docs/endpoints/support-documents.md) |
| **PK** | [ai/packs/payroll-support-doc.md](https://docs.matias-api.com/ai/packs/payroll-support-doc.md) (JSON DS y nota de ajuste, ~429-834) |
| **OV** | Evidencia previa del equipo (`old/previa-*.md`) |

**Qué fuente manda** cuando difieren (igual que [facturas](../facturas/README.md)):

1. Comportamiento real en sandbox (**S**) para decidir implementación.
2. **OA** para rutas, métodos, códigos HTTP y nombres de schema.
3. **BF** para campos, defaults y reglas de cálculo (el schema OA es incompleto).
4. **AG/SK** para idempotencia y reintento.
5. **IP/RJ/CE/SP** para respuestas y errores.
6. **PK/PM** solo para ejemplos.

Toda divergencia se registra en [contradicciones.md](contradicciones.md).

## Ambientes

Ver [facturas/README.md — Ambientes](../facturas/README.md#ambientes). Misma base sandbox `https://sandbox-api.matias-api.com/api/ubl2.1`.

## Autenticación y cabeceras

Ver [facturas/README.md — Autenticación](../facturas/README.md#autenticación-y-cabeceras). En emisión: `Authorization`, `Content-Type: application/json`, `Accept: application/json`, `?client_uuid=` opcional.

## Tipos de documento (DS)

| `type_document_id` | Code DIAN | Uso coral | Clave autorizada | Tag | Fuente |
|--------------------|-----------|-----------|------------------|-----|--------|
| **11** | 05 | Adquisición a sujeto no obligado a facturar | **CUDS** (`XmlDocumentKey`, CUDS-SHA384) | O | BF:218, **SD1** |
| **15** | 95 | Ajuste / corrección de un DS autorizado | **CUDS** de la nota | O | BF:219, **SD1** |

El comprador (empresa del token) expide el DS; el bloque `customer` identifica al **vendedor no obligado** (**O** GL:157, **I** rol UBL desde PK/SP).

Prefijos sugeridos en catálogo (`ds`, `nas`) no sustituyen el `prefix` de la resolución DIAN activa (**SD2**, como **facturas:S2**).

## Documento soporte vs factura de venta

| Situación | Documento | Endpoint | Tag | Fuente |
|-----------|-----------|----------|-----|--------|
| Proveedor **obligado** a facturar | FEV `type_document_id` 7 | `POST /invoice` | O | GL, BF |
| Proveedor **no obligado** (persona natural, no residente, etc.) | DS `11` | `POST /ds/document` | O | SP, GL |
| Corregir FEV autorizada | NC/ND `5`/`4` | `POST /notes/*` | O | [notas](../notas/README.md) |
| Corregir DS autorizado | Nota ajuste `15` | `POST /ds/adjustment-note` | O | SP, BF |

## Variantes de documento soporte (`11`)

| Variante | `operation_type_id` | Campos distintivos | Tag | Fuente |
|----------|---------------------|-------------------|-----|--------|
| Residente | **9** (code DIAN 10) | `customer.city_id`, catálogo DANE | O | BF:170, PK |
| No residente | **10** (code 11) | Sin `city_id`; `address`, `city_name`, `postal_code`; `country_id`; `currency_id` / `payment_exchange_rate` (**CD8**, **CD20**, **facturas:C12**) | C | BF:171, BF:292-297, OA, SP |
| IVA en líneas | — | `lines[].tax_totals`, `tax_totals` cabecera si hay impuestos | C | BF (**CD5**) |
| ReteIVA / ReteRenta informativas | — | `tax_retentions` o `tax_id` 5/6 en `tax_totals`; **no** restan `payable_amount`; **no** ReteICA (`7`, regla `DSAY13`) | O | OA, BF:1539, SP |
| Decimales en cantidades/precios | — | Casos especiales documentados | O | SP:51, PK |

## Flujo de emisión (manual)

1. **Token y certificado** — Ver [facturas](../facturas/README.md).
2. **Resolución** — Rango habilitado para `11` o `15` (`GET /resolutions`); en producción sincronizar con `GET /numbering-range?type_id=3` para software DS (**O** DR:152). Si el software DS (`type_id` 3) no tiene `identification`, la sincronización devuelve HTTP **500** (`softwareCode`); configurar el software antes (**S**, **SD4**). En sandbox, `GET /numbering-range` responde **403** `NOT_AVAILABLE_IN_SANDBOX` → usar `POST /resolutions` (**O** QK:477).
3. **Catálogos** — País/ciudad/impuestos/medios de pago: [endpoints.md](endpoints.md) y [facturas/endpoints.md](../facturas/endpoints.md).
4. **Armar JSON** — [payload.md](payload.md); `uuid` recomendado (**O** BF:127); UUID v4 (**O** AG:55, SK:60).
5. **`POST /ds/document`** (DS) o **`POST /ds/adjustment-note`** (nota) — `document_number` sin prefijo; en nota, `billing_reference.number` **con** prefijo del DS original.
6. **Interpretar respuesta** — Igual patrón FEV: [facturas/README.md](../facturas/README.md#interpretación-de-la-respuesta-de-emisión); clave en `XmlDocumentKey` = **CUDS** (**O** BF, RJ). En **habilitación DIAN** (software en pruebas) la respuesta es reducida (`ZipKey`, `SendTestSetAsync`, sin `uuid` ni `IsValid`); ver [errores-y-reintentos.md — Contratos](errores-y-reintentos.md#contratos-de-respuesta-solo-diferencias-frente-a-facturas) y **SD4**. Rechazo DIAN suele ser HTTP **200** con `IsValid: "false"` (**O** SP); no confundir con HTTP **422** de validación JSON (**C** **CD2**).
7. **Post-aceptación** — PDF/XML/correo: mismas rutas que facturas con `trackId` = CUDS del DS o de la nota ([endpoints.md](endpoints.md)).

### Variante autoincremento

1. Mismo JSON **sin** `document_number`.
2. **`uuid` obligatorio en la práctica** (**O** AI:65, AG:55, SK:60): ante timeout o **5xx**, consultar `GET /documents/{uuid}` con el `uuid` del body. Si `dataRecord` es `null` (HTTP **200**, **O** QS:332-340; **facturas:C3** en otros ambientes) y la emisión falló **antes** de transmitir (**O** BF:136), reintentar el `POST` con el **mismo** `uuid`. Si el envío existe: `is_valid: 1` → persistir y no reenviar; pendiente/`98` → esperar y consultar; no validado → `PATCH /auto-increment/{tipo}/{shipping_history_uuid}` (**O** AI:65-72). Reintentar `POST` con `uuid` ya registrado → HTTP **400** (**O** AI:65). **Nunca** reintentar el `POST` sin `uuid` (cada llamada sin `uuid` reserva otro consecutivo).
3. `POST /auto-increment/support-documents` o `POST /auto-increment/adjustment-notes`.
4. Rechazo DIAN no validado: `PATCH /auto-increment/support-documents/{uuid}` o `adjustment-notes/{uuid}` (**O** AI, OA). El `{uuid}` del path es el del **envío** (`data.shipping_history_uuid` / `uuid` de respuesta), no necesariamente el `uuid` del body si difieren (**O** AI, **facturas:C2** contexto PATCH).

Reglas de huecos, `prefix` y **facturas:S2**: [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md).

## Corrección y anulación

| Objetivo | Mecanismo | Tag | Fuente |
|----------|-----------|-----|--------|
| Corregir / anular DS **autorizado** | Nota de ajuste `15` con `billing_reference` (CUDS, número con prefijo, fecha) | O | SP, BF:219, PK |
| Quitar registro **no transmitido** o rechazo definitivo | `DELETE /documents/{id}` — `id` numérico del envío; solo si `validation_state` es `NOT_VALIDATED` o `NOT_FOUND_OR_REJECTED` y reglas QS (no validado, no `PENDING_REVALIDATION`/`98`, no regla 90, etc.) | O | QS:361-366 |
| Reintento mismo número DS rechazado (manual) | Mismo `document_number` tras corregir JSON | O | IP, AI |
| Reintento autoincremento | `PATCH` con body corregido; mismo consecutivo | O | AI |

**No** usar NC/ND FEV (`5`/`4`) para ajustar un DS (**I** por tipos y endpoints distintos).

## Índice

| Archivo | Contenido |
|---------|-----------|
| [endpoints.md](endpoints.md) | Rutas DS, autoincremento y catálogos |
| [payload.md](payload.md) | Campos, matriz 11/15, retenciones, ejemplos |
| [errores-y-reintentos.md](errores-y-reintentos.md) | Magic values DS, reintento, respuesta |
| [contradicciones.md](contradicciones.md) | CD1–CD24, SD1–SD5 |