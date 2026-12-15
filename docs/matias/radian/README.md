# Eventos RADIAN y recepción — API Matías (UBL 2.1 / DIAN Colombia)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Documentación para agentes que implementen el adaptador del proveedor (crate `infra`) hacia Matías (LOPEZSOFT). Alcance: **recepción** de facturas electrónicas de venta a **crédito** (CUFE/CUDE), **importación** (Excel, trackId, bulk-keys), **buzón**, **personas de recepción**, **eventos RADIAN** del adquiriente (`030`–`033`) y **aceptación tácita** del emisor (`034`), consulta DIAN, archivos, export ZIP, cancelación y eliminación.

**Fuera de alcance:** emisión de FEV/notas/DS/POS ([../facturas/README.md](../facturas/README.md)); configuración detallada de webhooks ([../webhooks/README.md](../webhooks/README.md)); API Bulk de emisión ([../bulk/README.md](../bulk/README.md)); endoso u otros códigos RADIAN distintos de `030`–`034` en Matías (**N** en fuentes).

## Tags y siglas de fuente

| Tag | Significado |
|-----|-------------|
| **O** | Oficial (documentación Matías) |
| **I** | Inferido (origen indicado en celda) |
| **S** | Observación de sandbox del equipo (**OV**); detalle en [contradicciones.md](contradicciones.md) |
| **N** | No documentado en fuentes consultadas |
| **C** | Contradicción entre fuentes; id en [contradicciones.md](contradicciones.md) |

| Sigla | Archivo |
|-------|---------|
| OA | [openapi.json](https://docs.matias-api.com/openapi.json) |
| **ER** | [docs/endpoints/events-radian.md](https://docs.matias-api.com/docs/endpoints/events-radian.md) |
| **RBW** | [ai/packs/radian-bulk-webhooks.md](https://docs.matias-api.com/ai/packs/radian-bulk-webhooks.md) (parte RADIAN) |
| BF | [docs/billing-fields.md](https://docs.matias-api.com/docs/billing-fields.md) |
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
| GL | [docs/glossary.md](https://docs.matias-api.com/docs/glossary.md) |
| **OV** | Observaciones verificadas en sandbox (fecha en entradas **SR** con prueba local) |

**Qué fuente manda** cuando difieren (igual que [facturas](../facturas/README.md)):

1. Comportamiento real en sandbox (**S**) para decidir implementación.
2. **OA** para rutas, métodos, códigos HTTP y nombres de schema.
3. **ER** para reglas de negocio, límites, mensajes y ejemplos del módulo `/events/*`.
4. **ER** para idempotencia de eventos (`ER:728`, `ER:730`, `ER:732`, `ER:1116`); **AG:53-57** solo como analogía de emisión FEV.
5. **RJ/MV** para forma de `data` DIAN e interpretación sandbox.
6. **PM/PMv3** solo para contrastar respuestas reales (**no** copiar datos de terceros).

Toda divergencia se registra en [contradicciones.md](contradicciones.md).

## Ambientes y base URL

Prefijo del módulo: `/api/ubl2.1/events` (sandbox: `https://sandbox-api.matias-api.com/api/ubl2.1/events`). Ver [facturas/README.md — Ambientes](../facturas/README.md#ambientes).

## Autenticación, plan y multi-tenant

| Tema | Detalle | Tag | Fuente |
|------|---------|-----|--------|
| Cabeceras | `Authorization: Bearer …`, `Content-Type: application/json` en POST con body | O | ER:6, IA |
| `client_uuid` | Query o body en muchas rutas; empresa = token si se omite | O | ER:8-17, 30 |
| Plan de pago | Todo `/events/*` exige plan **distinto de FREE**, vigente; `403` + `error_code` `RECEPTION_NOT_IN_PLAN` **antes** del body (**prioridad sobre 422**) | O | ER:23-42, OA |
| Sandbox | Módulo siempre incluido; no emite `RECEPTION_NOT_IN_PLAN` | O | ER:32 |
| Sub-cuenta | Plan de la Casa de Software; buzón comparte cupo | O | ER:29-30, 1764 |
| `403` acceso | `client_uuid` ajeno: `403` **sin** `error_code` (permisos, no plan) | O | ER:30 |
| Cambio de plan | Hasta **60 s** en reflejarse | O | ER:31 |
| Scope `reception-connector` | Token limitado a `GET /events/mailbox/address`, `POST /events/import-excel`, `POST /events/import-bulk-keys`; resto `403` con `reason_code` `TOKEN_SCOPE_FORBIDDEN`; al crear uno nuevo se revocan los anteriores del mismo usuario con ese scope | O | IA:596-599, CE:759 |

Autenticación general: [../autenticacion/README.md](../autenticacion/README.md).

## Documentos que admiten eventos

| Situación | Eventos RADIAN | Tag | Fuente |
|-----------|----------------|-----|--------|
| FEV **a crédito** (`payment_method_id` **2** / `PaymentMeans/ID = 2`) | `030`–`034` según rol y plazos | O | ER:58-60, ER:1052, BF:636, GL:170-174 |
| FEV contado o **sin** medio de pago (se asume contado) | No; `status_reason` legible | O | ER:58-60, 729, 745 |
| Notas crédito/débito (`91`/`92`) | No; `import_status` `SKIPPED` | O | ER:58-60, 1493 |
| Otros tipos en importación Excel | Omitidos (`DOCUMENT_TYPE_NOT_ALLOWED`) | O | ER:219-227 |

## Códigos de evento DIAN (Matías)

| `code` | Nombre (resumen) | Quién emite | Endpoint | `claim_code` | Tag | Fuente |
|--------|------------------|-------------|----------|--------------|-----|--------|
| `030` | Acuse de recibo | Adquiriente | `POST /events/send/{trackId}` | — | O | ER:83, OA:EventRequest |
| `031` | Reclamo | Adquiriente | Igual | **Sí** (`01`–`04` o catálogo) | O | ER:86, OA |
| `032` | Recibo bien/servicio | Adquiriente | Igual | — | O | ER:87 |
| `033` | Aceptación expresa | Adquiriente | Igual | — | O | ER:88 |
| `034` | Aceptación tácita | **Emisor** | `POST /events/tacit-acceptance/{trackId}` | — | O | ER:89, 1045-1094 |

`034` enviado en `POST /send/{trackId}` con `code` `"034"` → `400` (**O** ER:717). No hay rutas Matías para endoso ni otros eventos RADIAN (**N**). AG/SK mencionan «Rechazo» como evento; en API el reclamo es **`031`** (**CR15**).

## Orden y plazos (reglas DIAN vía API)

Calendario: días **hábiles** colombianos (18 festivos, `America/Bogota`) (**O** ER:723-727).

| Evento | Prerrequisitos API/DIAN | Plazo desde `032` aceptado | Tag | Fuente |
|--------|-------------------------|----------------------------|-----|--------|
| `030` | Ninguno (primero del adquiriente) | — | O | ER:761, OA |
| `032` | `030` `ACCEPTED` (`LGC09`) | — | O | ER:724 |
| `031` | `030`+`032` `ACCEPTED`, sin `033`/`034`, `claim_code` (`LGC03`, `LGC02`, `AAH10`) | ≤ **3** días hábiles (`DC24z`) | O | ER:725 |
| `033` | `030`+`032` `ACCEPTED`, sin `031`/`034` (`LGC13`, `LGC12`, `LGC04`, `LGC07`) | ≤ **3** días hábiles (`LGC06`/`DC24c`) | O | ER:726 |
| `034` | Emisor; `030`+`032` sin `031`/`033`/`034`; **> 3** días hábiles desde `032` (`LGC14`, `DC24e`) | > 3 días hábiles | O | ER:727, 1051-1054 |

Importar el CUFE es **opcional**: `POST /send/{trackId}` puede descargar de la DIAN si no hay recepción (**O** ER:50, 729).

## Modo automático vs manual (`send_events`)

| `send_events` | Al registrar FEV a crédito (buzón / importación) | Tag | Fuente |
|---------------|--------------------------------------------------|-----|--------|
| `true` | Crea y envía `030`, `032`, `033` automáticos; `031` nunca automático; `033` automático impide `031` | O | ER:64-69 |
| `false` (default empresa nueva) | **No** crea ningún evento, ni `030` | O | ER:73, GL:265 |

Cambio: `PUT /events/reception-people/mode`. Envíos explícitos (`/send/{trackId}`, `/send-bulk`) **siempre** salen, también en manual (**O** ER:75, 731). Persona al importar firma solo automáticos; envíos manuales usan `reception_person_uuid` de la petición o la por defecto (**O** ER:103-109). Si tras eliminar la **última** persona se registró una nueva y la empresa **había** estado en automático, el modo automático se **reactiva** (eventos `030`/`032`/`033`, consumo de plan, bloqueo de `031`) (**O** ER:2041, 2227).

Reglas adicionales del modo automático (**O** ER:74-78):

| Regla | Detalle | Tag | Fuente |
|-------|---------|-----|--------|
| Paso a manual | Los pendientes de envío automático **no** salen a la DIAN | O | ER:74 |
| Ventana automática | Solo eventos pendientes creados en los **últimos 3 días** y con plan vigente | O | ER:77 |
| Sin duplicar | No se duplica el mismo `code` por documento aunque cambie la numeración | O | ER:78 |

## Identificadores de eventos (tipo `96`)

Los ApplicationResponse de eventos usan **CUDE** (**S** **SR5**; **O** GL:121 SHA-384); conviene persistir el algoritmo. En sandbox conviene confirmar con `GET /document-type` (público, sin auth): el tipo `12` trae `prefix` sugerido `ar`, distinto al prefijo de la resolución DIAN (**S** **SR4**, **SR5**). La respuesta de `034` incluye campo `cude` (**O** ER:1094, OA).

## Prerrequisitos operativos

| Requisito | Si falta | Tag | Fuente |
|-----------|----------|-----|--------|
| Numeración activa eventos recepción (`type_document_id` **12**, **CR9**, **S** **SR4**) | `400` «No tiene una numeración activa para los eventos de recepción» | O | ER:97, OA:8101, QK:335 |
| Persona de recepción (o objeto `reception_person` inline al importar) | `400` «No tiene una persona de recepción asignada» | O | ER:98, 744 |
| Software FE (`type_id=1`) + certificado | `GET /events/status/{trackId}` → `400` (consulta DIAN); también prerrequisito de `034` | O | OA:8489-8490, ER:1055 |

Resoluciones: [../empresa-configuracion/README.md](../empresa-configuracion/README.md), [../consultas-numeracion/README.md](../consultas-numeracion/README.md).

## Flujo recomendado (adquiriente, manual)

1. Registrar persona y numeración de eventos si hace falta.
2. `POST /events/import-track-id` (o buzón / Excel / bulk-keys).
3. Poll `GET /events/document-receptions` hasta `import_status` = `COMPLETED` y `status_reason` = `null` (**O** ER:346-348).
4. `POST /events/send/{trackId}` por cada `code` en orden `030` → `032` → `031` o `033`.
5. Estado local: `GET /events/document-receptions/{documentId}` (`events[].document_status`). Estado DIAN: `GET /events/status/{trackId}`.

Acuse masivo manual: `POST /events/send-bulk` solo `030` (asíncrono; ver [endpoints.md](endpoints.md)).

## Interpretación de respuesta de envío

Igual que emisión FEV en lo que comparte (`IsValid`, `StatusCode`) para **`030`–`033`**: ver [facturas/README.md — Interpretación](../facturas/README.md#interpretación-de-la-respuesta-de-emisión). **`034`**: rechazo DIAN → **HTTP `422`**, no `200` (**O** ER:1094, OA). Particularidades RADIAN:

| Campo / caso | Uso | Tag | Fuente |
|--------------|-----|-----|--------|
| `data` | Respuesta DIAN completa (`XmlDocumentKey`, `StatusCode`, `StatusMessage`, `XmlBase64Bytes`, `ErrorMessage`) en aceptación y rechazo `200` de `030`–`033` | O | ER:728 |
| `data.ToleratedDuplicate === true` | Duplicado idempotente DIAN; evaluar **antes** que `IsValid` (`LGC01`, `LGC20`, «Documento procesado anteriormente») | O | ER:728, OA |
| `success` en `200` rechazado (`030`–`033`) | Puede ser `false`; no confiar en `success === true` solamente (**N** ejemplo oficial) | N | ER:728 |
| `message` | `Evento creado con éxito` (nuevo) vs `Evento enviado con éxito` (reenvío) | O | ER:808 |
| Consumo plan | Cada evento **aceptado** por DIAN consume **1 documento del plan** una sola vez (reintentos/duplicados no vuelven a cobrar) | O | ER:79 |
| Rechazo extemporáneo / no crédito | `REJECTED` en plataforma; **sin** cobro consumo (`DC24c`, `LGC62`) | O | ER:728 |

## PDF, XML y archivos

| Necesidad | Ruta | Tag | Fuente |
|-----------|------|-----|--------|
| XML del **ApplicationResponse** del envío | `data.XmlBase64Bytes` en respuesta `POST /send/{trackId}` (`034`: campo `data`; **I** vía `SendEventUpdateStatusResult`, OA:8091) | O / I | ER:728 |
| ZIP del evento `034` | Campo `zip_path` en respuesta `034` | O | OA:8081-8084 |
| Archivos custodiados del buzón (sin PDF suelto) | `GET …/files`, `…/download` → `INBOUND_EMAIL_RAW`, `XML`, `ZIP`, `ATTACHED_DOC` | O | ER:503-639 |
| XML/PDF de facturas recibidas (lote) | `POST …/export-zip` (no OA, **CR7**) | C | ER:641-661 |
| Representación gráfica del evento | No hay `GET /events/.../pdf` dedicado | N | — |

Correo del evento: `POST /events/send/mail/{trackId}` (valor = id numérico del evento; **CR3**; no usar ruta `/sendmail/` de **ES**/**RBW**, **CR13**).

## Webhooks relacionados

No hay eventos webhook exclusivos RADIAN en el catálogo (**N**). Los `document.*` de [../webhooks/README.md](../webhooks/README.md) aplican a documentos electrónicos emitidos; correlación con recepción/eventos no está especificada (**N**). Suscripción y firma HMAC: sección webhooks.

## Sandbox

Módulo siempre habilitado; cupo de recepción **ilimitado**; no emite `RECEPTION_NOT_IN_PLAN` (**O** QK:332, ER:32). **`/events/*` no** usa `X-Sandbox-Force-Status`; simulación SOAP → `ACCEPTED` (**O** MV:282, **SR1**). El sandbox **no crea** prerrequisitos: registrar numeración `type_document_id` **12** y persona de recepción antes de importar o enviar, o responde `400` (**O** QK:335-337). Ver [../sandbox/README.md](../sandbox/README.md).

## Índice

| Archivo | Contenido |
|---------|-----------|
| [endpoints.md](endpoints.md) | Rutas `/events/*` y catálogo `claim-concepts` |
| [payload.md](payload.md) | Cuerpos, enums, ejemplos |
| [errores-y-reintentos.md](errores-y-reintentos.md) | HTTP, `RECEPTION_NOT_IN_PLAN`, idempotencia, rate limits |
| [contradicciones.md](contradicciones.md) | CR1–CR24, SR1–SR5 |