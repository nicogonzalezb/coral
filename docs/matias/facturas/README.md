# Facturación electrónica de venta — API Matías (UBL 2.1 / DIAN Colombia)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver C9) · Tags y siglas: README.md

Documentación **piloto** para agentes que implementen el adaptador del proveedor (crate `infra`) hacia Matías (LOPEZSOFT). Alcance: **factura electrónica de venta** (`type_document_id` **7**, ver C1), emisión manual y autoincremento, consultas, PDF/XML, resoluciones y catálogos necesarios.

**Fuera de alcance:** nómina, documento soporte, POS (`20`), RADIAN, sector salud, webhooks, bulk (salvo mención de `POST /bulk/documents` para asíncrono), membresías, notas crédito/débito (`5`/`4`) salvo mención como área aparte.

## Tags y siglas de fuente

| Tag | Significado |
|-----|-------------|
| **O** | Oficial (documentación Matías) |
| **I** | Inferido (origen indicado en celda o nota) |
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

**Qué fuente manda** cuando difieren:

1. Comportamiento real en sandbox (**S**) para decidir implementación.
2. **OA** para rutas, métodos, códigos HTTP y nombres de schema.
3. **BF** para campos, defaults y reglas de cálculo (el schema OA es incompleto).
4. **AG/SK** para idempotencia y reintento.
5. **IP/RJ/CE** para respuestas y errores.
6. **PM** solo para ejemplos.

Toda divergencia se registra en [contradicciones.md](contradicciones.md).

## Ambientes

| Ambiente | Base URL API | Tag | Fuente |
|----------|--------------|-----|--------|
| Sandbox (rutas emisión) | `https://sandbox-api.matias-api.com/api/ubl2.1` | O | QK |
| Sandbox (host en OA `servers`) | `https://sandbox-api.matias-api.com` | O | OA |
| Producción | URL al contratar (`{{url}}` en docs) | C | **C11**, IP, AG, DI |

Cuentas y tokens de sandbox y producción son independientes.

Portal sandbox: `https://sandbox-auth.matias-api.com/`

## Autenticación y cabeceras

En endpoints privados (emisión, documentos, resoluciones, estado):

```http
Authorization: Bearer TOKEN
Content-Type: application/json
Accept: application/json
```

| Cabecera | Notas | Tag | Fuente |
|----------|-------|-----|--------|
| `Authorization` | OAuth2 (`POST /auth/login`) o PAT (`POST /tokens`; máx. 10/día, token visible una vez, **IA**) | O | OA, IA |
| `Accept: application/json` | Sin ella, 401/422 pueden responder redirección HTML 302 en lugar de JSON | O | AG, RJ |
| `?client_uuid=` | Casa de Software: operar en nombre de cliente | O | QS, IP |

Multi-tenant: `POST /invoice?client_uuid=UUID_CLIENTE`

## Tipo de documento (factura de venta)

| Campo | Valor FEV | Tag | Fuente |
|-------|-----------|-----|--------|
| `type_document_id` | **7** (code DIAN 01, CUFE-SHA384) | C1 | BF, DR, S1 |
| Referencias obsoletas | Algunas páginas listan `1` para FEV; IP tabla nombra 7 como sector salud | C1 | IP |

Otros tipos (referencia): POS **20**, nota crédito **5**, nota débito **4**.

Cada emisión lleva `lines` completos; `customer` según **OA**/**BF** y variantes consumidor final (**C14**, **S3**). `GET /company/customers` lista empresas cliente de Casa de Software (`client_uuid`), no adquirentes. `GET /acquirer` consulta adquirente ante la DIAN (403 en sandbox).

## Flujo de emisión (manual)

1. **Token** — PAT recomendado servidor a servidor.
2. **Resolución** — `GET /resolutions`. `resolution_number` + `prefix` identifican el rango.
3. **Catálogos** — Públicos sin token; ver [endpoints.md](endpoints.md).
4. **Armar JSON** — [payload.md](payload.md). Incluir `uuid` UUID v4 (idempotencia, **AG/SK**).
5. **`POST /invoice`** — Consecutivo en `document_number` (sin prefijo).
6. **Interpretar respuesta** — Sección siguiente.
7. **Post-aceptación** — PDF, XML, correo opcional.

### Variante autoincremento

1. Mismo JSON **sin** `document_number`.
2. `POST /auto-increment/invoices` con `resolution_number` y `prefix` (si aplica).
3. Rechazo DIAN: `PATCH /auto-increment/invoices/{uuid_envío}` (no nuevo POST).

Autoincremento: ver **S2** y [errores-y-reintentos.md](errores-y-reintentos.md) (huecos en numeración, **AI**).

## Interpretación de la respuesta de emisión

| Señal | Significado | Acción | Tag | Fuente |
|-------|-------------|--------|-----|--------|
| HTTP **200** + `success: true` | API procesó; DIAN **respondió** | No asumir aceptación | O | RJ, IP |
| `response.IsValid` = `"true"` y `StatusCode` = `"00"` | **Autorizado** | Persistir CUFE, adjuntos | O | RJ |
| `StatusCode` = `"98"` | En validación DIAN (`IsValid` puede ser `"false"` mientras procesa) | Evaluar **antes** que rechazo; poll; no cambiar consecutivo | O | RJ |
| `response.IsValid` = `"false"` y `StatusCode` ≠ `"98"` | Rechazo DIAN (sigue HTTP 200) | Corregir; **mismo** `document_number` | O | IP, RJ |
| HTTP **422** | Validación JSON pre-DIAN | Corregir `errors` | O | RJ, OA |
| HTTP **409** / **503** / **500** | Concurrencia / incertidumbre | [errores-y-reintentos.md](errores-y-reintentos.md) | O | AG, IP, RJ |

Campos útiles: `uuid` (envío Matías), `XmlDocumentKey` (CUFE), `response`, `XmlBase64Bytes`, `AttachedDocument`, `qr`, `pdf`, `warnings`.

`warnings` no implica reenviar el documento a la DIAN.

## Índice

| Archivo | Contenido |
|---------|-----------|
| [endpoints.md](endpoints.md) | Rutas, catálogos, query params |
| [payload.md](payload.md) | Campos `POST /invoice`, totales, ejemplos |
| [errores-y-reintentos.md](errores-y-reintentos.md) | HTTP, códigos, reintento, magic values |
| [contradicciones.md](contradicciones.md) | C1–C18, S1–S4 |

Fuentes locales de referencia (solo lectura, fuera del repo coral): ver siglas arriba.