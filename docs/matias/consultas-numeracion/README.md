# Consultas, estado, descargas y numeración automática — API Matías

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Documentación para agentes que implementen el adaptador del proveedor (crate `infra`) hacia Matías (LOPEZSOFT). Alcance: **consulta y listado** de documentos enviados, **estado** (interno y DIAN), **descargas** (PDF, XML, adjunto ZIP), **reenvío de correo**, **eliminación** de registros no validados, **estrategia de polling** ante `StatusCode` **98**, **regla 90** y reintentos operativos, y **numeración automática** (`POST`/`PATCH /auto-increment/*`) para todos los tipos soportados en **OA**.

**Fuera de alcance:** emisión manual detallada por tipo (ver [../facturas/README.md](../facturas/README.md), [../notas/README.md](../notas/README.md), [../documento-soporte/README.md](../documento-soporte/README.md)); autenticación y membresías ([../autenticacion/README.md](../autenticacion/README.md)); CRUD de resoluciones salvo lo imprescindible para autoincremento; webhooks, bulk, RADIAN, nómina; `POST /documents/sendmail/to` (correo libre); `GET /acquirer`, `GET /exchange-emails`.

## Tags y siglas de fuente

| Tag | Significado |
|-----|-------------|
| **O** | Oficial (documentación Matías) |
| **I** | Inferido (origen indicado en celda) |
| **S** | Verificado en pruebas previas (sandbox o producción; ambiente y fecha en fila **SQ** o texto); detalle en [contradicciones.md](contradicciones.md) |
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
| **OV** | Evidencia previa del equipo (cada hallazgo en fila **SQ** propia con ambiente y fecha; sin rutas internas) |

**Qué fuente manda** cuando difieren (igual que [facturas](../facturas/README.md)):

1. Comportamiento real en sandbox (**S**) para decidir implementación.
2. **OA** para rutas, métodos, códigos HTTP y nombres de schema.
3. **BF** para campos, defaults y reglas de cálculo.
4. **AG/SK** para idempotencia y reintento.
5. **IP/RJ/CE/QS/AI** para respuestas, consultas y autoincremento.
6. **PM/PMv3** solo para ejemplos y formas de respuesta reales.

Toda divergencia propia de esta sección: [contradicciones.md](contradicciones.md). Divergencias ya registradas en facturas/notas: prefijo `facturas:` / `notas:`.

## Ambientes y cabeceras

Ver [facturas/README.md — Ambientes](../facturas/README.md#ambientes) y [Autenticación](../facturas/README.md#autenticación-y-cabeceras). Base sandbox: `https://sandbox-api.matias-api.com/api/ubl2.1`. Query opcional `?client_uuid=` en todas las rutas privadas de esta sección (**O** QS, AI).

Convención de rutas en los demás archivos: prefijo `/api/ubl2.1` omitido.

## Identificadores (no confundir)

| Identificador | Uso | Tag | Fuente |
|---------------|-----|-----|--------|
| `uuid` del **envío** | Raíz `uuid` en HTTP **200** de emisión; `data.uuid` en errores **400**/**409**/**500**/**503**; `data.shipping_history_uuid` en **400** por uuid duplicado en `POST /auto-increment/*`. Paths: `PATCH /auto-increment/*/{uuid}`, `GET /documents/{uuid}` (modo envío), `POST /documents/{uuid}/resend` | O | AI:122, IP, QS |
| `uuid` del **body** (anti-duplicados) | Campo `uuid` del JSON de emisión; `GET /documents/{uuid}` también lo acepta | O | BF, QS |
| `id` numérico | `DELETE /documents/{id}`; campo `id` en listados y `dataRecord` | O | QS, OA |
| `trackId` | CUFE/CUDE (`XmlDocumentKey`) en PDF, XML, adjunto, `POST /status/document/{trackId}`, `sendmail` | O | QS, RJ |
| Número **con prefijo** | `GET /status` query `number` (ej. `PREF836`); listados muestran `document_number` concatenado | O | QS, OA |
| Número **sin prefijo** | `document_number` en body de emisión manual | O | BF, IP |

Interpretación de `success`, `IsValid`, `StatusCode` en **emisión**: [facturas/README.md — Interpretación](../facturas/README.md#interpretación-de-la-respuesta-de-emisión). Esta sección profundiza **post-emisión**, consultas y autoincremento.

## Flujo operativo típico

```text
Emisión (manual o auto-increment) → leer HTTP + response.StatusCode
│
├─ 00 autorizado → trackId = XmlDocumentKey → PDF/XML/adjunto/correo opcional
├─ 98 en cola → poll (ver errores-y-reintentos.md); no nuevo consecutivo
├─ rechazo 200 IsValid false → manual: mismo document_number; auto: PATCH
└─ 409/503/500/timeout → consultar antes de reintentar (regla de oro en facturas)
```

### Consulta tras incertidumbre

1. `GET /documents/{uuid}` con uuid del envío o del body (**O** QS; forma de respuesta **CQ2**).
2. `GET /status?resolution=&prefix=&number={con_prefijo}&type_document_id=` si hay número (**O** QS, OA).
3. `POST /status/document/{trackId}` en producción ante la DIAN (**O** QS); en sandbox suele bastar el estado interno.

### Autoincremento (resumen)

1. Mismo JSON que emisión manual **sin** `document_number`; `resolution_number` + `prefix` (**O** AI).
2. Guardar `uuid` de la **respuesta** (envío) para `PATCH`.
3. Rechazo o corrección: `PATCH /auto-increment/{tipo}/{uuid_envío}`; **no** nuevo `POST` (**O** AI).
4. Reenvío histórico sin editar JSON: `POST /documents/{uuid}/resend` (**O** AI) — distinto de PATCH (CUFE nuevo si transmite, **O** AI).

Detalle de rutas: [endpoints.md](endpoints.md). Cuerpos y respuestas: [payload.md](payload.md). Reintentos y tabla de decisión: [errores-y-reintentos.md](errores-y-reintentos.md).

## Reglas operativas (prioridad alta)

| Regla | Implicación | Tag | Fuente |
|-------|-------------|-----|--------|
| Emisión **manual** con folio explícito | No consume reserva **AI**; **no asumir** que avanza el contador interno del autoincremento (**CQ6**, **SQ4**) | S | OV (**SQ4**), AI:20 |
| `initial_number` en resolución | Piso del rango; en rangos nuevos sincronizados **DR** lo iguala al `FromNumber` DIAN; actualizar manualmente si el rango ya se usó fuera de Matías (**CQ12**) | O / C | DR:153, OV (**CQ12**) |
| `GET /numbering-range` sin `softwareCode` | En sandbox observado **500** (no solo **403** documentado) cuando falta software (**CQ5**, **SQ3**) | S | QS:911, OV (**SQ3**) |
| `GET /numbering-range` y `sync` | **`sync` default 1** (**DR**); en producción con certificado **sincroniza** rangos DIAN (SOAP `GetNumberingRange`), no es consulta pasiva (**CQ5**) | O | DR:146, DR:151, QS:911 |
| Respuestas autorizadas (`00`) | Puede **no** haber clave `warnings`; `pdf` manual puede ser `null` sin `PDF_NOT_GENERATED` (**SQ7**) | S | OV (**SQ7**), AI:169 |
| Bucles de consulta / polling | Límite general **90** req/min por usuario o IP; ante **429** usar cabecera `Retry-After` (**RJ:48**). En **200** pueden aparecer además `X-RateLimit-Limit` / `X-RateLimit-Remaining` (**SQ8**) | O / S | RJ:48, OV (**SQ8**) |

## Índice

| Archivo | Contenido |
|---------|-----------|
| [endpoints.md](endpoints.md) | Consultas, estado, descargas, correo, DELETE, autoincremento, resend |
| [payload.md](payload.md) | Query params, sobres de respuesta, body autoincremento, ejemplos |
| [errores-y-reintentos.md](errores-y-reintentos.md) | HTTP, 98, regla 90, PATCH, tabla de decisión |
| [contradicciones.md](contradicciones.md) | CQ1–CQ14, SQ1–SQ10 |