# Ambiente sandbox — API Matías (UBL 2.1 / DIAN Colombia)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Documentación para agentes que implementen el adaptador del proveedor (crate `infra`) hacia Matías (LOPEZSOFT). Alcance: **cuenta sandbox**, URLs, quickstart, cabecera `X-Sandbox-Force-Status` (magic values), **Test Cert**, colección Postman, límites de petición, diferencias con producción, pruebas sin emitir documento fiscal y **set de habilitación** (mecánica API).

**Fuera de alcance:** payloads y reglas de emisión por tipo (FEV, notas, DS, nómina, POS); ver [facturas](../facturas/README.md), [notas](../notas/README.md), [documento-soporte](../documento-soporte/README.md). Auth detallada: [autenticacion](../autenticacion/README.md). Empresa, resoluciones y software: [empresa-configuracion](../empresa-configuracion/README.md).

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
| **TC** | [docs/sandbox/test-cert.md](https://docs.matias-api.com/docs/sandbox/test-cert.md) |
| **PK** | [ai/packs/quickstart-auth-sandbox.md](https://docs.matias-api.com/ai/packs/quickstart-auth-sandbox.md) (incluye página Postman embebida) |
| **SW** | [docs/endpoints/dian-software.md](https://docs.matias-api.com/docs/endpoints/dian-software.md) |
| **OV** | Evidencia previa del equipo (rescate); fechas en texto cuando aplica |
| **LL** | [llms-full.txt](https://docs.matias-api.com/llms-full.txt) (compilación docs; corroboración puntual) |
| **CY** | [docs/endpoints/currencies.md](https://docs.matias-api.com/docs/endpoints/currencies.md) |
| **EL** | [docs/endpoints/email-logs.md](https://docs.matias-api.com/docs/endpoints/email-logs.md) |
| **DC** | [docs/endpoints/digital-certificate.md](https://docs.matias-api.com/docs/endpoints/digital-certificate.md) |

**Qué fuente manda** cuando difieren (igual que [facturas](../facturas/README.md)):

1. Comportamiento real en sandbox (**S**) para decidir implementación.
2. **OA** para rutas, métodos, códigos HTTP y nombres de schema.
3. **QK/MV/TC** para reglas exclusivas del sandbox.
4. **AG/SK** para idempotencia y reintento en emisión (enlazado, no repetido).
5. **RJ/CE** para HTTP, regla 90 y límites documentados.
6. **PM/PMv3** solo para ejemplos y contrastar respuestas.
7. **PK** como compilación de páginas oficiales sandbox + auth.

Toda divergencia se registra en [contradicciones.md](contradicciones.md).

## URLs y cuentas

| Recurso | Sandbox | Producción (referencia) | Tag | Fuente |
|---------|---------|-------------------------|-----|--------|
| API emisión (`{{url}}` / `{{SANDBOX_URL}}`) | `https://sandbox-api.matias-api.com/api/ubl2.1` (validar base; **DI** lista host sin sufijo) | URL entregada al contratar; ver [facturas:C11](../facturas/contradicciones.md), [autenticacion:SA4](../autenticacion/contradicciones.md) | O | QK, DI |
| Host en `servers` OA | `https://sandbox-api.matias-api.com` | no fijo en OA | O | OA |
| Petición sin prefijo `/api/ubl2.1` al host | **302** HTML hacia raíz (aun con `Accept: application/json`); deshabilitar auto-redirect con `Authorization: Bearer` ([autenticacion:CA22](../autenticacion/contradicciones.md), [autenticacion:SA6](../autenticacion/contradicciones.md)) | Misma regla: usar base completa | S | OV, 2026-09-17 |
| `client_uuid` en emisión/consulta | Query opcional para Casa de Software (sub-cuenta) | Idem en producción | O | AG:32 |
| Sub-cuenta creada por desarrollador | Plan FREE **100** documentos / 1 año; correo verificado sin envío | Plan FREE **100** documentos / 1 año (empresa padre no puede estar en FREE; **OA:6790**) | O | OA:6790 |
| Portal web | `https://sandbox-auth.matias-api.com/` | [autenticacion:SA5](../autenticacion/contradicciones.md) | O | QK |
| HTTPS obligatorio | sí | sí | O | DI |
| Cuentas | Gratis, sin contrato; registro sandbox independiente | Contrato + certificado y resoluciones reales | O | QK |
| Credenciales | No interoperan entre ambientes | Idem | O | QK, AG |

Suscripción sandbox tras `POST /register`: **5.000** documentos por **1** año (**O** QK:94, OA:4916). Producción plan FREE: ver [autenticacion:SA2](../autenticacion/contradicciones.md).

Cabecera de diagnóstico en respuestas sandbox: `X-MATIAS-Environment: sandbox` (**O** QK:412-415). En producción no se observó (**OV** en autenticacion).

## Quickstart (orden operativo)

1. **Registro** — Portal o `POST /register` (público). Body: [payload.md](payload.md). No devuelve token; correo **sin verificar** (**O** QK, OA).
2. **Verificar correo** — Enlace del correo o `POST /email/verification-notification`. Sin verificación, `POST /auth/login` → **404** (`El correo electrónico no ha sido verificado...`) (**O** QK:99-106).
3. **Login** — `POST /auth/login` → `access_token` (**O** QK). Detalle errores: [autenticacion/errores-y-reintentos.md](../autenticacion/errores-y-reintentos.md).
4. **PAT (recomendado integración)** — `POST /tokens` con Bearer del login; guardar `dataRecords.data.token` (una sola vez) (**O** QK:177-209).
5. **Test Cert** — Asignado al registrar; metadata en `GET /certificate` (**O** TC). Passphrase: **TC** la anuncia; en sandbox previo no apareció en JSON (**CB7**). CA raíz: `GET /pki/test-ca.crt` (**N** OA, **O** TC:95).
6. **Configuración mínima emisión** — La cuenta sandbox trae **dos** resoluciones activas bajo `resolution_number` `18760000001` (**S**, OV 2026-09-17): FEV (`type_document_id` **7**, prefijo `FEV`, rango **1–1000**) y DPOS (`type_document_id` **20**, prefijo `DPOS`, `invoice_name` «D.E. P.O.S ELECTRÓNCIO», rango **1–10000**); ambas con `technical_key: null` no impidieron emitir con `StatusCode` `00`. Opcional `GET /resolutions` / `POST /resolutions`; edición en portal puede normalizar `technical_key` de `null` a `""` sin cambiar la clave (**S**, OV 2026-09-29): [empresa-configuracion/README.md](../empresa-configuracion/README.md). En sandbox **no** usar `GET /numbering-range` contra DIAN (**O** QK:477).
7. **Probar emisión** — Sin cabecera magic → aceptación simulada `StatusCode` `00` (**O** MV:68-69). Forzar escenarios: `X-Sandbox-Force-Status` → [payload.md](payload.md#cabecera-x-sandbox-force-status).
8. **Probar sin facturar** — Catálogos públicos, auth, perfil, `GET /certificate`, `GET /resolutions`, utilidades `digit-verification` / `numbers-to-letters` (**O** QK:484-495). Interpretación FEV/NC: secciones de emisión.

Siempre enviar `Accept: application/json` (**O** AG); si no, **422**/**401** pueden ser **302** HTML ([autenticacion](../autenticacion/README.md)).

## Magic values (`X-Sandbox-Force-Status`)

Cabecera opcional en peticiones de **emisión/transmisión** de documentos (rutas `POST` de facturas, notas, DS, nómina, autoincremento según **MV**; reenvíos `PATCH` en **OA** sin listado en **MV** — comportamiento del header en `PATCH` no verificado). Catálogo completo (35 identificadores en tablas **MV**; título oficial dice 32 — **CB1**): [payload.md](payload.md#catálogo-x-sandbox-force-status). Reglas:

| Regla | Tag | Fuente |
|-------|-----|--------|
| Solo se evalúa en sandbox; en producción se **ignora** | O | MV:280, QK:402-404 |
| Sin cabecera → happy path `ACCEPTED` / código DIAN `00` | O | MV:68-69 |
| `ERROR_500` / `ERROR_TIMEOUT` → HTTP **500** `DOCUMENT_POSSIBLY_SENT` (consultar, no reemitir) | O | MV:85-89, AG |
| `ERROR_ALREADY_PROCESSED` (regla **90**) en sandbox: rechazo directo, **sin** avisos `ALREADY_*` | O | MV:125-127 |
| En **producción**, regla 90 concilia y puede devolver `ALREADY_AUTHORIZED_*` / `ALREADY_PROCESSED_NOT_CONFIRMED` | O | LL:7041, MV:125 |

Errores NC/DS/POS enlazados: [notas/errores-y-reintentos.md](../notas/errores-y-reintentos.md), [documento-soporte/errores-y-reintentos.md](../documento-soporte/errores-y-reintentos.md).

## Certificado de pruebas (Test Cert)

Resumen: PKCS#12 autoasignado por `MATIAS SANDBOX TEST CA`, RSA 2048, vigencia 1 año. **TC** indica passphrase vía `GET /certificate` (**CB7**). Firma todos los tipos en sandbox (**O** TC). Producción bloquea huellas sandbox (`CertificateFingerprintGuard`, **O** TC:80-86). Detalle endpoints certificado: [empresa-configuracion/endpoints.md](../empresa-configuracion/endpoints.md).

## Colección Postman sandbox

Archivo: `sandbox-quickstart.postman_collection.json` (descarga enlazada en **PK**). Documentador público: URL en **PK** (no copiar datos de terceros de **PMv3**). Estructura real del JSON local (**PM**): **10** carpetas, **47** requests (la página embebida en **PK** cita 11 carpetas / 43 requests — **CB2**). Resumen:

| Carpeta | Requests | Cubre |
|---------|----------|--------|
| 1. Producción | 1 | Registro productivo — **no** usar para onboarding sandbox (**CB12**, [autenticacion:CA21](../autenticacion/contradicciones.md)) |
| 2. Sandbox — Auth | 2 | Login + PAT |
| 3. Sandbox — Facturación | 25 | Happy path + magic values FEV/NC/DS/POS/nómina |
| 4. Sandbox — PDF & Status | 3 | PDF, estado documento, `GET /certificate` |
| 5–10 | 2–5 c/u | NC/ND, DS, nómina, autoincremento, POS, DS no residente |

Variables sugeridas: `sandbox_url`, `pat_token` (**O** PM); `access_token` define **PK** pero **PM** no declara esa key en el JSON local. **PK** documenta scripts que guardan tokens en `environment`; **PM** `2.2 Generate PAT` tiene bugs de status/cuerpo/variables (**CB12**, [autenticacion:CA8](../autenticacion/contradicciones.md), [autenticacion:CA9](../autenticacion/contradicciones.md)). Documentador **PMv3**: petición `PUT /resolutions/{id}` sin cuerpo ni ejemplo de respuesta (**O** PMv3).

## Sandbox vs producción (resumen)

| Tema | Sandbox | Producción | Tag | Fuente |
|------|---------|------------|-----|--------|
| DIAN | Respuestas simuladas | SOAP real | O | QK:505 |
| `X-Sandbox-Force-Status` | Activa | Ignorada | O | MV:280 |
| Regla 90 / `ALREADY_*` | Sin conciliación (**SB2**) | Conciliación (**RJ**) | O | MV:125, RJ:297 |
| `GET /numbering-range` (sync DIAN) | **403** `NOT_AVAILABLE_IN_SANDBOX` | Sync resoluciones con DIAN solo producción; parámetro `sync` **no** en **OA** (**N**); guía **DR:151** no contrastada aquí | C | QK:477, **CB3** |
| Consultas SOAP (`/acquirer`, `/exchange-emails`, `POST /status/zip/*`, `POST /status/document/test/*`) | **403** | Disponibles | O | QK:472-480 |
| Test Cert | Auto | Certificado ONAC del emisor | O | TC, QK |
| RADIAN | Habilitado; cupo ilimitado; prerrequisitos manuales | Plan / cupo reales | O | QK:332-338 |
| Set habilitación `POST /document/run-test` | **Matías Sandbox:** DIAN simulada; consulta habilitación **403** (**OA:2862**); si `run-test` simula o **403** en sandbox **N** en **OA** (**CB8**). Errores sin `testsetid`/proceso abierto **OA** **400** vs **SW** **500** (**CB10**) | **Habilitación DIAN real** con `testsetid` (resolución `18760000001`, prefijo `SETP`, rango `990000000–995000000`, **no apto para facturar en producción**) | C | OA, SW, **CB8**, **CB10** |
| PDF en respuesta síncrona autorizada | `"pdf": null` observado; **MV** muestra `"pdf": {}` (**CB11**). QR habilitación DIAN en URL catálogo VPFE | PDF según plan / ruta | S | OV, 2026-09-17, **CB11** |
| Validación impuestos globales | `StatusCode: "00"` **no** garantiza coherencia aritmética: puede persistir `jsonData.taxTotals: []` con IVA en líneas y QR `ValIva: 0.00`; validar impuestos localmente en coral | Validación DIAN real | S | OV, 2026-09-30 |
| TRM / tasas de cambio | Factor fijo **1.0** (`value` y `amount` = `1.0 × quantity`) | Tasas reales / controlables (**QK:510**) | O | CY:468 |
| Resumen diario de correos | No se envía desde sandbox | Consolidación diaria **07:00** COL en producción | O | EL:203 |
| Cupos certificado MATICERTS | Sandbox no recibe cupos de plan | Planes pagados según contrato | O | DC:25 |

Composición numérica del set de habilitación DIAN (resolución `18760000001`, prefijo `SETP`, rango `990000000–995000000`, **no apto para facturar en producción**): **30** FEV, **10** ND, **10** NC, mínimo **1** aceptada (**S**, OV 2026-10-01); vía producción con `testsetid`, no el sandbox simulado (**CB8**). Mecánica API en [empresa-configuracion](../empresa-configuracion/README.md).

## Pruebas sin emitir y anti-duplicados

| Objetivo | Cómo | Tag | Fuente |
|----------|------|-----|--------|
| Validar auth y JSON | Login, PAT, `GET /auth/user`, catálogos públicos | O | QK, autenticacion |
| Validar certificado | `GET /certificate`, `CERT_*` magic values al emitir | O | TC, MV |
| Simular rechazo sin corregir payload | Magic values | O | MV |
| Idempotencia real | `uuid` UUID v4 único por envío; reenvío mismo número + mismo contenido según reglas FEV | O | AG, BF |
| Probar duplicado DIAN | `X-Sandbox-Force-Status: ERROR_DUPLICATE` | I | MV:82 |
| Evitar gastar cupo | Priorizar pasos 1–6 del quickstart; catálogos; no repetir emisiones happy path | I | QK, AG |

## Set de habilitación (API)

Flujo habilitación DIAN (producción): software con `testsetid` + certificado vigente → `POST /document/run-test` → poll `GET /software/test/{software_id}` hasta `FINISHED`/`ERROR` (**O** SW:514-528, SW:535). Emisión suelta en **Matías Sandbox**: resultado síncrono en `response` al emitir; `run-test` vs simulación **N** en **OA** (**CB8**). `POST /status/zip/*` en sandbox → **403** resultado en `response` del envío (**OA:2815**). No confundir sandbox simulado con el set `SETP` de habilitación real (**CB8**). Detalle: [empresa-configuracion/endpoints.md](../empresa-configuracion/endpoints.md).

## Índice

| Archivo | Contenido |
|---------|-----------|
| [endpoints.md](endpoints.md) | Rutas propias del sandbox, bloqueadas y de soporte |
| [payload.md](payload.md) | Registro, magic values (tabla completa), run-test, ejemplos |
| [errores-y-reintentos.md](errores-y-reintentos.md) | Rate limit, 403 sandbox, magic errors, regla 90 |
| [contradicciones.md](contradicciones.md) | CB1–CB12, SB1–SB3 |