# Nómina electrónica — API Matías (DIAN Colombia)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Documentación para agentes que implementen el adaptador del proveedor (crate `infra`) hacia Matías (LOPEZSOFT). Alcance: **nómina individual** (`type_document_id` **13**, code DIAN **102**, **CUNE-SHA384**), **nota de ajuste de nómina** (`14`, **103**) vía reemplazo o eliminación, catálogos `/ep/*` y tipos de ajuste (`GET /ep/adjustment-note-type`).

**Fuera de alcance:** documento soporte y nota de ajuste DS (`11`/`15`, [../documento-soporte/](../documento-soporte/README.md)); factura, notas FEV/POS, RADIAN, sector salud, webhooks, bulk, autoincremento (no hay rutas `/auto-increment/*` de nómina en **OA**).

## Tags y siglas de fuente

| Tag | Significado |
|-----|-------------|
| **O** | Oficial (documentación Matías) |
| **I** | Inferido (origen indicado en celda) |
| **S** | Evidencia previa del equipo (**OV**); detalle en [contradicciones.md](contradicciones.md) |
| **N** | No documentado en fuentes consultadas |
| **C** | Contradicción entre fuentes; id en [contradicciones.md](contradicciones.md) |

| Sigla | Archivo |
|-------|---------|
| OA | [openapi.json](https://docs.matias-api.com/openapi.json) |
| BF | [docs/billing-fields.md](https://docs.matias-api.com/docs/billing-fields.md) |
| QS | [docs/endpoints/queries-status.md](https://docs.matias-api.com/docs/endpoints/queries-status.md) |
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
| GL | [docs/glossary.md](https://docs.matias-api.com/docs/glossary.md) |
| **PY** | [docs/endpoints/payroll.md](https://docs.matias-api.com/docs/endpoints/payroll.md) |
| **PK** | [ai/packs/payroll-support-doc.md](https://docs.matias-api.com/ai/packs/payroll-support-doc.md) (campos nómina ~833-1947) |
| **SW** | [docs/endpoints/dian-software.md](https://docs.matias-api.com/docs/endpoints/dian-software.md) |
| **OV** | Evidencia previa del equipo (fecha en entradas **SNO**) |

**Qué fuente manda** cuando difieren (igual que [facturas](../facturas/README.md)):

1. Comportamiento real en sandbox (**S**) para decidir implementación.
2. **OA** para rutas, métodos, códigos HTTP y nombres de schema.
3. **PK** / **BF** (donde aplique) para campos y reglas.
4. **AG/SK** para idempotencia y reintento cuando el endpoint esté alineado con facturación.
5. **RJ/PY/MV** para respuestas y errores.
6. **PM/PMv3** solo para ejemplos y formas de respuesta reales.

Toda divergencia se registra en [contradicciones.md](contradicciones.md).

## Ambientes

Ver [facturas/README.md — Ambientes](../facturas/README.md#ambientes). Misma base sandbox `https://sandbox-api.matias-api.com/api/ubl2.1`.

## Autenticación y cabeceras

Ver [facturas/README.md — Autenticación](../facturas/README.md#autenticación-y-cabeceras). En emisión `/ep/payroll*`: `Authorization`, `Content-Type: application/json`, `Accept: application/json` (**O** AG:16-24, RJ:82-84, PM:1821-1830; sin ella, 422/401 pueden responder con redirección HTML 302), `?client_uuid=` opcional (**O** OA). Catálogos `/ep/*`: **PD** los lista como públicos sin token (**C** **CNO8** vs **OA** con `client_uuid`).

## Tipos de documento

| `type_document_id` | code DIAN | Uso | Endpoint | Clave en `XmlDocumentKey` | Tag | Fuente |
|--------------------|-----------|-----|----------|---------------------------|-----|--------|
| **13** | 102 | Nómina individual | `POST /ep/payroll` | **CUNE** | O | BF:240, PY, **SNO1** |
| **14** | 103 | Nota ajuste nómina (reemplazo o eliminación) | `POST /ep/payroll/replace` · `POST /ep/payroll/delete` | **CUNE** de la nota | O | BF:241, PY, **SNO1** |

Prefijos sugeridos en catálogo (`nie`, `niae`) no sustituyen el `prefix` de la resolución activa (**I**, análogo **notas:SN4**). En `GET /document-type`, **13**/**14** traen `electronic: 1`, `apply_notes: 1`, `invoice: 0`, `active: 1` (**SNO1**); otras notas (`4`, `5`, `15`, `93`, `94`) suelen llevar `apply_notes: 0` (**SNO2**). Confirmar ids con la ruta singular sin token (**SNO3**; ver [catalogos](../catalogos/README.md)). El JSON de nómina en **PK** no incluye `type_document_id`; el tipo lo fija la ruta (**C** **CNO3**).

## Tipos de ajuste (catálogo)

| `id` / `code` (PMv3) | Nombre | Ruta API | Tag | Fuente |
|----------------------|--------|----------|-----|--------|
| 1 | Reemplazar | `POST /ep/payroll/replace` | O | PMv3 |
| 2 | Eliminar | `POST /ep/payroll/delete` | O | PMv3 |

No hay campo `adjustment_note_type_id` en los JSON de **PK**; el tipo de ajuste viene implicito en la ruta (**N** si algún cliente lo exige en body).

## Cuándo individual vs reemplazo vs eliminación

| Situación | Acción | Endpoint | Tag | Fuente |
|-----------|--------|----------|-----|--------|
| Primer envío del período / liquidación | Nómina individual | `POST /ep/payroll` | O | PY, GL |
| Corregir nómina **ya autorizada** (nuevos valores) | Nota reemplazo | `POST /ep/payroll/replace` + `replacing_predecessor` | O | PY, PK:1386 |
| Anular nómina errónea **sin** nueva nómina en el mismo período | Nota eliminación | `POST /ep/payroll/delete` + `deleting_predecessor` | O | PY, PK:1914 |

La eliminación es irreversible ante la DIAN (**O** PY). **N**: efecto de `/delete` sobre el consecutivo; si se puede reemplazar o eliminar un predecesor ya reemplazado (no documentado en **PY**/**PK**). Reemplazo y eliminación referencian el predecesor con `number` (con prefijo en ejemplos **PK**/**PM**), `cune` y `generation_date` (**I** PK:1401, PK:1715-1718, PK:1924, PK:1940-1943).

## Flujo de emisión (manual)

1. **Token** — Ver [facturas](../facturas/README.md).
2. **Resolución** — `GET /resolutions` con rango para nómina/nota (**C** **CNO2**: **DR** no lista `13`/`14` en la tabla tipada; **PK** sí envía `resolution_number`). `GET /numbering-range` **no** aplica a nómina (**O** DR:145). Antes de emitir, registrar en Matías el software DIAN de nómina (**type_id = 2**, nómina electrónica; solo uno por empresa y tipo, **O** SW:22, 24) con su habilitación DIAN propia; ver [empresa-configuracion/README.md](../empresa-configuracion/README.md). Completar habilitación DIAN de facturación **no** deja configurado el software ni las resoluciones de nómina (**SNO4**).
3. **Catálogos** — `GET /ep/payroll-period`, `/ep/worker-type`, `/ep/contract-type`, etc. ([endpoints.md](endpoints.md)); medios de pago vía [facturas/endpoints.md](../facturas/endpoints.md).
4. **Armar JSON** — [payload.md](payload.md); `uuid` v4 recomendado (**AG/SK** genérico); aceptación en `/ep/*` no confirmada en **PK**/**OA**/**PM** (**C** **CNO1**); probar en sandbox.
5. **`POST /ep/payroll`** (o `/replace` / `/delete`) — `document_number` **sin** prefijo de resolución; predecesor con prefijo en `replacing_predecessor.number` / `deleting_predecessor.number` (**I** PK:1401, PK:1924).
6. **Interpretar respuesta** — Igual patrón FEV: [facturas/README.md](../facturas/README.md#interpretación-de-la-respuesta-de-emisión); clave en `XmlDocumentKey` = **CUNE** (**O** RJ:149, PY); persistir **`XmlBase64Bytes` de la raíz** (XML de nómina firmado; `response.XmlBase64Bytes` es el `ApplicationResponse`) y el CUNE. Respuestas reales de PMv3: sin `uuid`/`warnings`, y `qr` polimórfico (`null`, string u objeto) (**C** **CNO14**). `send_to_queue` siempre devuelve `0` (envío a cola aún no habilitado; enviar `1` → HTTP 400) (**O** PY:77, RJ:54, 148). En nómina `AttachedDocument` y `pdf` **siempre** son `null`: no se genera AttachedDocument, PDF ni correo (**O** PY:101).
7. **Consulta post-aceptación** — Mismas rutas que facturas; `trackId` = CUFE/CUDE/CUNE del emitido (**I** RJ:149, QS:602; **N** aceptación de CUNE en esas rutas). PDF/correo no aplican como en FEV (**O** PY:101).

### Sin autoincremento

**OA** no define `POST /auto-increment/*` para nómina (**N**). La numeración va en `document_number` del body.

## Integración coral

| Tema | Recomendación | Tag | Fuente |
|------|---------------|-----|--------|
| Clave fiscal | Persistir el algoritmo del identificador (**CUNE-SHA384** en **13**/**14**) junto al valor único del documento | I | Adaptador `infra` |
| Depuración | Guardar cuerpos de request y response crudos ante rechazos DIAN | I | Adaptador `infra` |
| Evidencia en sandbox | Fijar en pruebas los JSON reales de `POST /ep/payroll*`, respuestas y formas de catálogos `/ep/*` antes de producción; en coral aún no hay emisiones nómina verificadas de punta a punta | I | Estado implementación |

## Índice

| Archivo | Contenido |
|---------|-----------|
| [endpoints.md](endpoints.md) | Emisión `/ep/payroll*` y catálogos `/ep/*` |
| [payload.md](payload.md) | Campos por bloque, obligatoriedad, ejemplos |
| [errores-y-reintentos.md](errores-y-reintentos.md) | HTTP, magic values nómina, reintento |
| [contradicciones.md](contradicciones.md) | CNO1–CNO14, SNO1–SNO4 |