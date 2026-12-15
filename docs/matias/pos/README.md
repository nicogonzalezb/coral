# Documento equivalente POS y otros equivalentes — API Matías (UBL 2.1 / DIAN Colombia)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Documentación para agentes que implementen el adaptador del proveedor (crate `infra`) hacia Matías (LOPEZSOFT). Alcance: **documento equivalente POS electrónico** (`type_document_id` **20**, code DIAN **20**, CUDE-SHA384), emisión manual (`POST /invoice`) y autoincremento (`POST` / `PATCH /auto-increment/pos-documents`), bloques propios del POS, resoluciones y numeración POS, magic values y reintento seguro (solo lo distinto de facturas). Tipos **25** (cine) y **60** (SPD): solo lo que las fuentes listan.

**Fuera de alcance:** notas crédito/débito POS (`94`/`93`, [../notas/README.md](../notas/README.md)); factura de venta (`7`); documento soporte y nómina.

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
| RJ | [docs/response-json.md](https://docs.matias-api.com/docs/response-json.md) |
| MV | [docs/sandbox/magic-values.md](https://docs.matias-api.com/docs/sandbox/magic-values.md) |
| CE | [docs/use-cases/common-errors.md](https://docs.matias-api.com/docs/use-cases/common-errors.md) |
| AG | [ai/AGENTS.md](https://docs.matias-api.com/ai/AGENTS.md) |
| SK | [ai/matias-api-skill/SKILL.md](https://docs.matias-api.com/ai/matias-api-skill/SKILL.md) |
| PM | [sandbox-quickstart.postman_collection.json](https://docs.matias-api.com/sandbox-quickstart.postman_collection.json) |
| PMv3 | [Postman Documenter v3](https://documenter.getpostman.com/view/8699065/2s9YyvBLby) |
| QK | [docs/sandbox/quickstart.md](https://docs.matias-api.com/docs/sandbox/quickstart.md) |
| JN | [Ejemplos JSON POS (jsons-pos)](https://docs.matias-api.com/docs/jsons-pos/pos-credit-note.md) |
| PN | [ai/packs/invoicing-pos-notes.md](https://docs.matias-api.com/ai/packs/invoicing-pos-notes.md) (ejemplos POS embebidos) |
| GL | [docs/glossary.md](https://docs.matias-api.com/docs/glossary.md) |
| OV | Evidencia previa del equipo (ambiente y fecha en filas **SP**; sin rutas internas) |

**Qué fuente manda** cuando difieren (igual que [facturas](../facturas/README.md)):

1. Comportamiento real en sandbox (**S**) para decidir implementación.
2. **OA** para rutas, métodos, códigos HTTP y nombres de schema.
3. **BF** para campos, defaults y reglas de cálculo (el schema OA es incompleto).
4. **AG/SK** para idempotencia y reintento.
5. **IP/RJ/CE** para respuestas y errores.
6. **JN/PN/PM** solo para ejemplos.

Toda divergencia se registra en [contradicciones.md](contradicciones.md).

## Ambientes

Ver [facturas/README.md — Ambientes](../facturas/README.md#ambientes). Misma base sandbox `https://sandbox-api.matias-api.com/api/ubl2.1`.

## Autenticación y cabeceras

Ver [facturas/README.md — Autenticación](../facturas/README.md#autenticación-y-cabeceras). En emisión: `Authorization`, `Content-Type: application/json`, `Accept: application/json`, `?client_uuid=` opcional.

Sandbox: cabecera opcional `X-Sandbox-Force-Status` en emisión (magic values); ver [errores-y-reintentos.md](errores-y-reintentos.md).

## Tipos de documento (esta área)

| `type_document_id` | Code DIAN | Uso coral | Clave emitida | Endpoint emisión | Tag | Fuente |
|--------------------|-----------|-----------|---------------|------------------|-----|--------|
| **20** | 20 | POS electrónico | **CUDE** (`XmlDocumentKey`, CUDE-SHA384) | `POST /invoice` o autoincremento POS | O | BF:225, IP:283 |
| **25** | 25 | No emitir en coral (inactivo / próximamente) | **N** algoritmo / campos propios | `POST /invoice` (no habilitado en catálogo activo) | C | BF:250-254, IP:298-307, **CP8** |
| **60** | 60 | No emitir en coral (inactivo / próximamente) | **N** algoritmo / campos propios | `POST /invoice` (no habilitado en catálogo activo) | C | BF:250-262, IP:309-318, **CP8** |

No usar rutas `/pos` ni `/auto-increment/pos-credit-notes` / `pos-debit-notes`: no están en **OA** ni **MV** (**C** **CP9**, [sandbox/contradicciones.md](../sandbox/contradicciones.md) **sandbox:CB4**, **sandbox:CB5**).

## Cuándo POS vs FEV

| Situación | `type_document_id` | Endpoint | Tag | Fuente |
|-----------|-------------------|----------|-----|--------|
| Venta en punto de venta / documento equivalente Res. 165 | **20** | `POST /invoice` | O | BF:49, GL |
| Venta estándar obligada a FEV | **7** | `POST /invoice` | O | [facturas](../facturas/README.md) |

## Flujo de emisión (manual, POS 20)

1. **Token** — Ver facturas.
2. **Resolución** — Rango habilitado para `type_document_id` **20** (`GET /resolutions`); sincronización DIAN con software POS: `GET /numbering-range?type_id=4` (**O** DR:145-152). Sandbox: resolución POS suele venir precreada (**S** **SP1**).
3. **Catálogos** — Impuestos, medios de pago, unidades: [endpoints.md](endpoints.md) y [facturas/endpoints.md](../facturas/endpoints.md).
4. **Armar JSON** — [payload.md](payload.md); incluir `point_of_sale`, `software_manufacturer`; `uuid` UUID v4 recomendado (**O** BF:127, AG).
5. **`POST /invoice`** — `document_number` sin prefijo; `operation_type_id` habitual **1** (**O** JN, BF:158).
6. **Interpretar respuesta** — Mismo criterio FEV: [facturas/README.md](../facturas/README.md#interpretación-de-la-respuesta-de-emisión). Clave en `XmlDocumentKey` = **CUDE** del POS (**O** BF:225). El texto `StatusMessage` puede no distinguir POS de FEV (**N**; **RJ:179** solo ejemplifica FEV). Nombre XML `XmlFileName` puede usar prefijo de catálogo `"de"`, no el prefijo de resolución (**S** **SP6**, OV **2026-09-17**).
7. **Post-aceptación** — PDF, XML, correo: mismas rutas que facturas con `trackId` = CUDE ([endpoints.md](endpoints.md)).

### Variante autoincremento

1. Mismo JSON **sin** `document_number`; `resolution_number` obligatorio; `prefix` condicional si la resolución tiene prefijo (**O** AI:28-33, BF:97).
2. `POST /auto-increment/pos-documents`.
3. Rechazo DIAN o fallo **después** de iniciar transmisión: `PATCH /auto-increment/pos-documents/{uuid}` con body corregido (**O** AI:36, AI:291-301). El `{uuid}` del path es el `uuid` del **envío** en la respuesta (**O** AI:226, AI:228-230).
4. Error **pre-transmisión** (ej. HTTP **422**): la reserva se libera (**O** AI:36); no hay `uuid` de envío para `PATCH` — corregir JSON y reintentar `POST` con el mismo `uuid` del body si aplica.

Tras emisión manual `DPOS1`, la resolución **20** quedó con `initial_number` **1**, `number: null` y `next_consecutive` `DPOS` (**S** **SP1**, OV **2026-09-29**). La colisión autoincremento **400**/**404** hasta subir `initial_number` se comprobó en FEV (`POST /auto-increment/invoices`, **facturas:S2**), no en `pos-documents`. Revisar consecutivo antes de confiar en autoincremento POS.

Huecos, `prefix` y errores 404/409/422 de autoincremento: [errores-y-reintentos.md](errores-y-reintentos.md) y [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md).

## Anulación y ajuste de POS autorizado

Anular o corregir un POS **autorizado** con **nota crédito/débito POS** (`94`/`93`), no con `DELETE /documents`. Rutas y payloads: [../notas/README.md](../notas/README.md) (**notas:CN7**). `PATCH /auto-increment/pos-documents/{uuid}` reenvía el **documento POS (20)**, no una nota.

## Índice

| Archivo | Contenido |
|---------|-----------|
| [endpoints.md](endpoints.md) | Rutas de emisión POS, resoluciones, consultas enlazadas |
| [payload.md](payload.md) | Campos tipo 20, matriz BF, ejemplos |
| [errores-y-reintentos.md](errores-y-reintentos.md) | Magic values POS, HTTP, reintento |
| [contradicciones.md](contradicciones.md) | CP1–CP16, SP1–SP11 |