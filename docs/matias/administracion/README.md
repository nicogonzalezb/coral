# Administración — plantillas, reportes, correo y membresías (API Matías)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Documentación para agentes que implementen el adaptador del proveedor (crate `infra`) hacia Matías (LOPEZSOFT). Alcance: **plantillas gráficas** de PDF (`/company/templates`), **encabezados de reporte** (`/settings/reports`, CRUD `T063`), **marca blanca de correo** (`/settings/email-branding`), **envío/reenvío de correo** (complemento a facturas), **logs de entrega** (`/email-logs`), **membresía, consumo, cuotas y estadísticas** (`/memberships/*`), incluido **HTTP 402** por plan/cuota.

**Fuera de alcance:** sector salud y rutas `/health/*`, configuración de empresa/software/certificado ([empresa-configuracion](../empresa-configuracion/README.md)), emisión y consulta de documentos ([facturas](../facturas/README.md)), eventos RADIAN (`POST /events/sendmail/*`).

## Tags y siglas de fuente

| Tag | Significado |
|-----|-------------|
| **O** | Oficial (documentación Matías) |
| **I** | Inferido (origen indicado en celda) |
| **S** | Verificado en pruebas previas del equipo (sandbox o producción); detalle en [contradicciones.md](contradicciones.md) |
| **N** | No documentado en fuentes consultadas |
| **C** | Contradicción entre fuentes; id en [contradicciones.md](contradicciones.md) |

| Sigla | Archivo |
|-------|---------|
| OA | [openapi.json](https://docs.matias-api.com/openapi.json) |
| BF | [docs/billing-fields.md](https://docs.matias-api.com/docs/billing-fields.md) |
| RJ | [docs/response-json.md](https://docs.matias-api.com/docs/response-json.md) |
| PMv3 | [Postman Documenter v3](https://documenter.getpostman.com/view/8699065/2s9YyvBLby) |
| AG | [ai/AGENTS.md](https://docs.matias-api.com/ai/AGENTS.md) |
| ES | [docs/endpoints/email-sending.md](https://docs.matias-api.com/docs/endpoints/email-sending.md) |
| CT | [docs/endpoints/company-templates.md](https://docs.matias-api.com/docs/endpoints/company-templates.md) |
| RS | [docs/endpoints/report-settings.md](https://docs.matias-api.com/docs/endpoints/report-settings.md) |
| EB | [docs/endpoints/email-branding.md](https://docs.matias-api.com/docs/endpoints/email-branding.md) |
| EL | [docs/endpoints/email-logs.md](https://docs.matias-api.com/docs/endpoints/email-logs.md) |
| WH | [docs/endpoints/webhooks.md](https://docs.matias-api.com/docs/endpoints/webhooks.md) |
| MH | [docs/endpoints/memberships-health.md](https://docs.matias-api.com/docs/endpoints/memberships-health.md) |
| OV | Evidencia previa del equipo (ambiente y fecha en cada fila **SI**; sin rutas internas) |
| PK | [ai/packs/quickstart-auth-sandbox.md](https://docs.matias-api.com/ai/packs/quickstart-auth-sandbox.md) |
| LL | [llms-full.txt](https://docs.matias-api.com/llms-full.txt) (compilación docs; corroboración puntual) |

**Qué fuente manda** cuando difieren:

1. Comportamiento real en sandbox (**S**) para decidir implementación.
2. **OA** para rutas, métodos, códigos HTTP y nombres de schema.
3. Guías de endpoint (**CT**, **RS**, **EB**, **ES**, **EL**, **MH**) para cuerpos, límites y mensajes (el schema **OA** suele ser incompleto o distinto).
4. **AG/SK** para operaciones críticas ya cubiertas en [facturas](../facturas/README.md) (correo tras emisión, consumo).
5. **PM/PMv3** solo para ejemplos y respuestas reales; no copiar datos de terceros.

Toda divergencia se registra en [contradicciones.md](contradicciones.md).

## Ambientes y autenticación

Ver [facturas/README.md — Ambientes](../facturas/README.md#ambientes) y [Autenticación](../facturas/README.md#autenticación-y-cabeceras): `Authorization: Bearer TOKEN`, `Accept: application/json`, `Content-Type: application/json` en escrituras JSON; `?client_uuid=` opcional (Casa de Software).

## Flujo operativo (coral)

| Objetivo | Pasos | Notas |
|----------|-------|-------|
| PDF con diseño propio | Asignar plantilla → opcional `customize` → emitir con `graphic_representation: 1` o `POST /documents/pdf/{trackId}` (`?regenerate=1` si aplica, **O** OA, [facturas/endpoints.md](../facturas/endpoints.md)) | Sin `graphic_representation` ni `send_email` (ni PDF post-emisión), `pdf` puede ser `null` (**SI1**, **O** LL, invoices-pos:149); solo **Preprinted** imprime `additional_data` (**O** CT); plan FREE: sin edición (**CT**) |
| Encabezado en emisión | Campo `report_header` en JSON de emisión (**O** BF; ver [payload.md](payload.md#report_header-en-emisión)) | Antes `report_header_template` (v3.8.0, **OV**). Distinto del registro T063 (`/settings/reports`, **I**). Flags en `jsonData` vía consulta (**SI6**) |
| Encabezado en PDF/reportes | `GET /settings/reports` (auto-crea vacío) → crear/actualizar HTML → logo Base64 | Creación vía `POST /crud?tbPrefix=T063` fijo en adaptador (**O** RS, **no OA**, **CI4**) |
| Correo con marca | Casa de Software: `PUT /settings/email-branding/{type}` + logo (token propio o cuenta directa, sin `?client_uuid=` sub-cuenta) → emisión o `sendmail` | Sub-cuenta solo **GET** heredado (**EB:14, 24**; **CI19**) |
| Auditar entrega | Tras envío: `GET /email-logs/document/{document_id}?type_document_id=` | `GET /email-logs/{id}` roto (**EL**, **CI8**) |
| Cupo antes de emitir | `GET /memberships/summary` → si agotado, **402** en emisión; tratar `plan_name` «SIN SUSCRIPCIÓN» como sin plan (**CI13**, **SI3**) | Consume: validación DIAN en emisión (`response.IsValid == "true"`) y aceptación DIAN de RADIAN (**MH:60-61**); no consume rechazados, pendientes, `ALREADY_AUTHORIZED_RECOVERED` ni validación tardía (**MH:62-66**). Sub-cuenta `client_shared`: summary con token Casa de Software o `?client_uuid=` (**O** MH) |

Reenvío por CUFE/CUDE y warning `EMAIL_NOT_SENT` en emisión: [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md). Interpretación `IsValid`/`StatusCode`: [facturas/README.md](../facturas/README.md#interpretación-de-la-respuesta-de-emisión).

## Índice

| Archivo | Contenido |
|---------|-----------|
| [endpoints.md](endpoints.md) | Rutas del área |
| [payload.md](payload.md) | Cuerpos, enums y ejemplos |
| [errores-y-reintentos.md](errores-y-reintentos.md) | HTTP, 402, idempotencia de correo y cuotas |
| [contradicciones.md](contradicciones.md) | CI1–CI19, SI1–SI6 |