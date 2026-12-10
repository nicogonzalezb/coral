# Flujo de emisión end-to-end — API Matías

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 · Tags y siglas: [README.md](README.md)

Secuencia operativa para integrar coral con Matías: ambiente y credenciales, configuración de empresa, catálogos, emisión FEV, consultas seguras y notas. Cada paso enlaza al área detallada; rutas son las documentadas en los `endpoints.md` de área (validables contra **OA**).

## Tabla resumen del flujo principal

| Paso | Acción | Endpoint | Tag | Fuente |
|------|--------|----------|-----|--------|
| 0 | Fijar `base_url` y cabeceras JSON | *(config cliente)* | O | QK, AG |
| 1 | Cuenta y token (PAT recomendado) | `POST /register`, `POST /auth/login`, `POST /tokens` | O | IA, QK |
| 2 | Multi-tenant (opcional) | `GET /company/customers`, emisión con `?client_uuid=` | O | CM, QS |
| 3 | Empresa lista para emitir | `GET /resolutions`, `GET /software`, `GET /certificate` | O | DR, SW, DC |
| 4 | Resolver ids de catálogo | `GET /document-type`, `GET /taxes`, … (públicos) | O | PD, OA |
| 5 | Emitir FEV | `POST /invoice` o `POST /auto-increment/invoices` | O | OA, AI |
| 6 | Interpretar respuesta | *(cuerpo HTTP 200)* | O | RJ, IP |
| 7 | Consultar si hay duda | `GET /documents/{uuid}`, `GET /status` | O | QS |
| 8 | PDF / XML / correo | `POST /documents/pdf/{trackId}`, `GET /documents/xml/{trackId}`, `POST /documents/sendmail/{trackId}` | C | QS, OA, ES |
| 9 | Nota crédito | `POST /notes/credit` o `POST /auto-increment/credit-notes` | O | OA, BF |
| 10 | Nota débito | `POST /notes/debit` o `POST /auto-increment/debit-notes` | C | IP (**notas:CN1**) |
| 11 | Sandbox y paso a producción | Magic header, `POST /document/run-test`, URL contractual | O / S | MV, SW, QK |

---

## Paso 0 — Ambiente y URL base

**Acción:** Elegir sandbox o producción; montar cliente HTTP con base fija, sin seguir redirecciones con `Authorization`.

| Ambiente | Base URL API | Tag | Fuente |
|----------|--------------|-----|--------|
| Sandbox | `https://sandbox-api.matias-api.com/api/ubl2.1` | O | QK |
| Producción | URL entregada al contratar (no asumir host fijo) | C | [facturas/contradicciones.md](facturas/contradicciones.md) |

**Cabeceras en rutas privadas:**

```http
Authorization: Bearer TOKEN
Content-Type: application/json
Accept: application/json
```

**Precondición:** HTTPS; en sandbox opcionalmente comprobar `X-MATIAS-Environment: sandbox` en respuesta ([autenticacion/README.md — Ambientes](autenticacion/README.md#ambientes-y-urls)).

**Verificar:** Las peticiones sin prefijo `/api/ubl2.1` pueden devolver **302** HTML aunque se envíe `Accept: application/json` ([autenticacion:SA6](autenticacion/contradicciones.md)).

**Error / reintento:** No reutilizar token de otro ambiente; ante **401** renovar credenciales ([autenticacion:SA9](autenticacion/contradicciones.md)).

**Detalle:** [facturas/README.md — Ambientes](facturas/README.md#ambientes), [sandbox/README.md — URLs](sandbox/README.md#urls-y-cuentas).

---

## Paso 1 — Cuenta y autenticación

**Acción:** Crear cuenta (sandbox: portal o API), verificar correo, obtener PAT de larga duración para servidor.

| Orden | Endpoint | Propósito |
|-------|----------|-----------|
| 1 | `POST /register` | Alta desarrollador + empresa (sin token en respuesta) |
| 2 | `POST /email/verification-notification` o enlace `GET /verify-email/{id}/{hash}` | Habilitar login |
| 3 | `POST /auth/login` | `access_token` de sesión |
| 4 | `POST /tokens` | PAT (`dataRecords.data.token`, solo en **201**) |

**Precondición:** Correo verificado; login rechazado suele ser **404** con `message`, no **401** ([autenticacion:CA1](autenticacion/contradicciones.md)).

**Verificar en respuesta:** Guardar PAT de inmediato; máximo **10** `POST /tokens` por día ([autenticacion/README.md — PAT](autenticacion/README.md#pat--límites-y-operación)).

**Error / reintento:** **429** en creación PAT → respetar `retry_after`; rate limit general **90**/min ([autenticacion/endpoints.md](autenticacion/endpoints.md)).

**Detalle:** [autenticacion/endpoints.md](autenticacion/endpoints.md), [sandbox/README.md — Quickstart](sandbox/README.md#quickstart-orden-operativo).

---

## Paso 2 — `client_uuid` (Casa de Software)

**Acción:** Si coral opera como Casa de Software, crear sub-cuenta y emitir en su nombre.

| Endpoint | Uso |
|----------|-----|
| `GET /company` | `uuid` de la empresa principal |
| `POST /company/{uuid}/customer` | Alta cliente; persistir `dataRecords.uuid` |
| `POST /invoice?client_uuid=UUID_CLIENTE` | Emisión en nombre del cliente |

**Precondición:** Token de la cuenta principal; **no** enviar `client_uuid` en rutas `/company/customers*` (el cliente va en el path) ([autenticacion/README.md — client_uuid](autenticacion/README.md#client_uuid-multi-tenant)).

**Verificar:** Relación inactiva → **403**; uuid inexistente → **404**.

**Error / reintento:** No usar `POST /register` para sub-cuentas con `company_id` (**422**).

**Detalle:** [empresa-configuracion/README.md — Flujo Casa de Software](empresa-configuracion/README.md#flujo-casa-de-software-resumen).

---

## Paso 3 — Configuración previa a emitir

**Acción:** Comprobar resolución activa, software de facturación, certificado y (producción) habilitación DIAN.

| Paso interno | Endpoint | Notas |
|--------------|----------|-------|
| Revisar rangos | `GET /resolutions?active=1` | Sandbox: dos resoluciones `18760000001` precargadas ([empresa-configuracion:SG5](empresa-configuracion/contradicciones.md)) |
| Alta manual (si falta) | `POST /resolutions` | Body `records`; duplicado → **400** |
| Software | `GET /software`, `POST /software` | `type_id` acorde a facturación ([empresa-configuracion/endpoints.md](empresa-configuracion/endpoints.md)) |
| Certificado | `GET /certificate` | Sandbox: Test Cert automático ([empresa-configuracion:SG1](empresa-configuracion/contradicciones.md)) |
| Cupo (opcional) | `GET /memberships/summary` | **402** en emisión si agotado ([administracion/README.md](administracion/README.md)) |
| Sync rangos (prod.) | `GET /numbering-range` | Sandbox: **403** o **500**; preferir alta manual ([empresa-configuracion:SG2](empresa-configuracion/contradicciones.md)) |

**Precondición:** PAT válido y `Accept: application/json`.

**Verificar:** `resolution_number`, `prefix`, `type_document_id` **7** para FEV; enviar `prefix` en autoincremento ([facturas/contradicciones.md](facturas/contradicciones.md), prefijo en autoincremento).

**Error / reintento:** Certificado vencido → corregir antes de emitir; no reintentar `POST /document/run-test` a ciegas si hay proceso activo ([empresa-configuracion:CG13](empresa-configuracion/contradicciones.md)).

**Detalle:** [empresa-configuracion/README.md — Checklist](empresa-configuracion/README.md#checklist-antes-de-emitir-orden-operativo).

---

## Paso 4 — Catálogos e ids en runtime

**Acción:** Prefetch sin token de tablas DIAN y utilidades; cachear por ambiente.

| Catálogo | Endpoint | Campo en emisión |
|----------|----------|------------------|
| Tipo documento | `GET /document-type` | Confirmar FEV **7** ([facturas/contradicciones.md](facturas/contradicciones.md)) |
| Impuestos / medios | `GET /taxes`, `GET /payment-means` | `tax_id`, `means_payment_id` |
| Identidad / ubicación | `GET /identity-documents`, `GET /cities` | `identity_document_id`, `city_id` |
| Moneda | `GET /currencies` | `currency_id` ([facturas/contradicciones.md](facturas/contradicciones.md)) |
| Motivos nota (después) | `GET /correction-notes` | Filtrar por `document_id` ([notas:CN10](notas/contradicciones.md)) |

**Precondición:** No enviar `Authorization` ni `client_uuid` a catálogos públicos salvo prueba ([catalogos:CT2](catalogos/contradicciones.md)).

**Verificar:** Incluir `type_item_identifications_id` en líneas (sandbox **422** si falta, [catalogos:CT16](catalogos/contradicciones.md)).

**Utilidades:** `GET /digit-verification?Number=` bajo `/api/` (sin `/ubl2.1`) ([facturas/contradicciones.md](facturas/contradicciones.md)).

**Detalle:** [catalogos/endpoints.md](catalogos/endpoints.md).

---

## Paso 5 — Emitir factura (manual vs autoincremento)

### Manual

**Endpoint:** `POST /invoice`  
**Precondición:** JSON completo con `type_document_id: 7`, `resolution_number`, `prefix` si aplica, `document_number` **sin** prefijo, `uuid` v4 en body (idempotencia), `customer`, `lines`, totales ([facturas/payload.md](facturas/payload.md)).

**Verificar:** HTTP **200** no implica autorización DIAN.

### Autoincremento

**Endpoint:** `POST /auto-increment/invoices`  
**Precondición:** Mismo JSON **sin** `document_number`; incluir `resolution_number` y `prefix` ([facturas/contradicciones.md](facturas/contradicciones.md), [consultas-numeracion/endpoints.md](consultas-numeracion/endpoints.md)).

**Error / reintento:** Rechazo DIAN → `PATCH /auto-increment/invoices/{uuid_envío}` (uuid de la **respuesta**), no nuevo POST ([consultas-numeracion/endpoints.md](consultas-numeracion/endpoints.md)).

**Detalle:** [facturas/README.md — Flujo de emisión](facturas/README.md#flujo-de-emisión-manual), [consultas-numeracion/README.md — Autoincremento](consultas-numeracion/README.md#autoincremento-resumen).

---

## Paso 6 — Interpretar la respuesta de emisión

| Señal | Acción | Tag | Fuente |
|-------|--------|-----|--------|
| `response.IsValid` = `"true"` y `StatusCode` = `"00"` | Autorizado; persistir `XmlDocumentKey` (CUFE) | O | RJ |
| `StatusCode` = `"98"` | En validación; poll; **no** cambiar consecutivo | O | RJ |
| `IsValid` = `"false"` y ≠ `98` | Rechazo; corregir; manual: **mismo** `document_number` | O | IP |
| HTTP **422** | Validación pre-DIAN | O | OA |
| HTTP **409** / **503** / **500** | Incertidumbre; ir al paso 7 | O | AG |

**Verificar:** `warnings` no obliga reenvío; `pdf` puede ser `null` hasta pedir explícitamente ([consultas-numeracion:CQ14](consultas-numeracion/contradicciones.md)).

**Detalle:** [facturas/README.md — Interpretación](facturas/README.md#interpretación-de-la-respuesta-de-emisión).

---

## Paso 7 — Consulta tras incertidumbre y anti-duplicado

**Acción:** Ante timeout, **409**, **503**, **500** `DOCUMENT_POSSIBLY_SENT` o regla 90, consultar antes de reemitir.

| Orden | Endpoint | Uso |
|-------|----------|-----|
| 1 | `GET /documents/{uuid}` | `uuid` del envío o del body; 200 + `dataRecord: null` o **404** = no encontrado ([facturas/contradicciones.md](facturas/contradicciones.md)) |
| 2 | `GET /status` | `number` **con prefijo**, `resolution`, `type_document_id` |
| 3 | `POST /status/document/{trackId}` | Consulta DIAN en producción |

**Precondición:** No avanzar folio ni re-POST si el documento ya está validado ([facturas/contradicciones.md](facturas/contradicciones.md)).

**Reintento seguro:** Mismo `uuid` en body evita duplicado lógico; autoincremento rechazado → solo **PATCH** con el mismo uuid de envío.

**Detalle:** [consultas-numeracion/errores-y-reintentos.md](consultas-numeracion/errores-y-reintentos.md), [facturas/errores-y-reintentos.md](facturas/errores-y-reintentos.md).

---

## Paso 8 — Descargas y correo

| Recurso | Endpoint | Notas |
|---------|----------|-------|
| PDF | `POST /documents/pdf/{trackId}` | `trackId` = CUFE; `?regenerate=1` si aplica |
| XML | `GET /documents/xml/{trackId}` o `POST` (parser tolerante, [consultas-numeracion:CQ9](consultas-numeracion/contradicciones.md)) | Plan FREE puede **403** |
| Adjunto DIAN | `POST /documents/attached/{trackId}` | Respuesta puede ser JSON, no ZIP directo |
| Correo | `POST /documents/sendmail/{trackId}` | Body `email` (**OA**) o `email_to` (**ES**) ([facturas/contradicciones.md](facturas/contradicciones.md)) |

**Precondición:** Documento con `StatusCode` **00** (validado).

**Detalle:** [consultas-numeracion/endpoints.md — Descargas](consultas-numeracion/endpoints.md), [administracion/endpoints.md](administracion/endpoints.md).

---

## Paso 9 — Nota crédito (parcial o anulación)

**Acción:** Sobre FEV autorizada, usar `type_document_id` **5** (o **94** si el origen es POS **20**).

**Endpoints:** `POST /notes/credit` o `POST /auto-increment/credit-notes` (sin `document_number` en auto).

**Precondición:** `billing_reference` con CUFE y número **con prefijo** del documento origen; `discrepancy_response.response_id` desde `GET /correction-notes` ([notas/README.md — Referencia](notas/README.md#referencia-parcial-y-anulación)).

| Escenario | Orientación |
|-----------|-------------|
| Devolución parcial | Líneas/totales = solo lo ajustado; motivo vía catálogo |
| Anulación total | Totales que cubren la factura; motivo anulación en ejemplos (`response_id` **2** en guías **JN**) |

**Error / reintento:** Igual que FEV; **PATCH** `/auto-increment/credit-notes/{uuid}` tras rechazo.

**Detalle:** [notas/payload.md](notas/payload.md), [notas/endpoints.md](notas/endpoints.md).

---

## Paso 10 — Nota débito

**Acción:** Cargos o corrección al alza sobre documento referenciado; `type_document_id` **4** (o **93** sobre POS).

**Endpoints:** `POST /notes/debit` (documentada en guías, ausente en **OA**, [notas:CN1](notas/contradicciones.md)) o `POST /auto-increment/debit-notes`.

**Precondición:** Misma estructura de referencia que NC; no usar `5`/`4` para ajustar un POS si el origen es **20** ([notas:SN2](notas/contradicciones.md)).

**Detalle:** [notas/README.md — Cuándo NC vs ND](notas/README.md#cuándo-nc-vs-nd).

---

## Paso 11 — Sandbox, magic values y producción

### Sandbox

1. Registrar cuenta independiente de producción ([sandbox:CB6](sandbox/contradicciones.md), [autenticacion:CA21](autenticacion/contradicciones.md)).
2. Probar escenarios con cabecera `X-Sandbox-Force-Status` en emisiones ([sandbox/README.md — Magic values](sandbox/README.md#magic-values-x-sandbox-force-status)).
3. `ERROR_500` / `ERROR_TIMEOUT` simulan incertidumbre → entrenar paso 7 ([sandbox/payload.md](sandbox/payload.md)).
4. No confiar en `GET /numbering-range` para sync DIAN en sandbox ([sandbox:CB3](sandbox/contradicciones.md)).

### Producción

1. URL y portal confirmados con soporte ([facturas/contradicciones.md](facturas/contradicciones.md), [autenticacion:CA20](autenticacion/contradicciones.md)).
2. Certificado ONAC (no Test Cert sandbox).
3. Asociar prefijos en MUISCA; `GET /numbering-range` con `sync=1` ([empresa-configuracion:CG5](empresa-configuracion/contradicciones.md)).
4. Set de habilitación: `POST /document/run-test` con `software_id`; seguimiento `GET /software/test/{id}` ([empresa-configuracion/endpoints.md](empresa-configuracion/endpoints.md)).
5. Completar set FEV (30 facturas, 10 NC, 10 ND documentado en guías **SW**) no habilita otros tipos automáticamente ([empresa-configuracion/README.md](empresa-configuracion/README.md)).

**Detalle:** [sandbox/README.md](sandbox/README.md), [empresa-configuracion/errores-y-reintentos.md](empresa-configuracion/errores-y-reintentos.md).

---

## Reglas que no se deben romper (top 10)

| # | Regla | Tag | Enlace |
|---|-------|-----|--------|
| 1 | No reemitir ni avanzar consecutivo si el documento puede estar validado; consultar estado primero | C | [facturas/contradicciones.md](facturas/contradicciones.md) |
| 2 | FEV estándar usa `type_document_id` **7**, no `1` de ejemplos viejos | C | [facturas/contradicciones.md](facturas/contradicciones.md) |
| 3 | Ante **409**/**503**/**500** ambiguo, `GET /documents/{uuid}` antes de cualquier reintento | O | [facturas/errores-y-reintentos.md](facturas/errores-y-reintentos.md) |
| 4 | `StatusCode` **98** → polling; no liberar ni cambiar folio | O | [facturas/README.md#interpretación-de-la-respuesta-de-emisión](facturas/README.md#interpretación-de-la-respuesta-de-emisión) |
| 5 | Autoincremento: no enviar `document_number` en POST; rechazo → **PATCH** con uuid de envío | C | [facturas/contradicciones.md](facturas/contradicciones.md) |
| 6 | Incluir `prefix` en autoincremento cuando la resolución lo tiene | S | [facturas/contradicciones.md](facturas/contradicciones.md) |
| 7 | Siempre `Accept: application/json` en API privada | O | [autenticacion/README.md#cabeceras-resumen-operativo](autenticacion/README.md#cabeceras-resumen-operativo) |
| 8 | Base URL con `/api/ubl2.1`; no seguir **302** con Bearer | S | [autenticacion:SA6](autenticacion/contradicciones.md) |
| 9 | Resolver `currency_id` e `identity_document_id` con catálogo del ambiente | C | [facturas/contradicciones.md](facturas/contradicciones.md) |
| 10 | Anulación de FEV autorizada → nota crédito referenciada; no `DELETE` del documento validado | O | [notas/README.md#referencia-parcial-y-anulación](notas/README.md#referencia-parcial-y-anulación) |

---

## Preguntas abiertas / filas N y C pendientes de cierre

Extraídas de `contradicciones.md` de las áreas (no codificar en coral sin validar en sandbox o con soporte).

| Id | Tema | Tag | Área |
|----|------|-----|------|
| autenticacion:CA13 | Refresh token y 2FA no documentados | N | [autenticacion/contradicciones.md](autenticacion/contradicciones.md) |
| Facturas — URL producción | Host exacto de producción | C | [facturas/contradicciones.md](facturas/contradicciones.md) |
| Facturas — `customer` | Mínimo obligatorio de `customer` / consumidor final | C | [facturas/contradicciones.md](facturas/contradicciones.md) |
| Facturas — `sendmail` | Clave del body en `sendmail`: `email` vs `email_to` | C | [facturas/contradicciones.md](facturas/contradicciones.md) |
| catalogos:CT12 | Forma exacta de filas `GET /departments` / ciudades sin **PMv3** | N | [catalogos/contradicciones.md](catalogos/contradicciones.md) |
| consultas-numeracion:CQ8 | Tope máximo de polling para `98` | N / I | [consultas-numeracion/contradicciones.md](consultas-numeracion/contradicciones.md) |
| notas:CN9 | Plazo legal entre fecha de nota y factura referenciada | N | [notas/contradicciones.md](notas/contradicciones.md) |
| notas:CN10 | Si `response_id` mapea a `id` o `code` en `correction-notes`; motivos para tipo **93** | N | [notas/contradicciones.md](notas/contradicciones.md) |
| notas:CN15 | Rango de notas en producción vía sync vs alta manual | I / C | [notas/contradicciones.md](notas/contradicciones.md) |
| sandbox:CB8 | Simulación completa de `run-test` en sandbox actual | N | [sandbox/contradicciones.md](sandbox/contradicciones.md) |
| empresa-configuracion:CG12 | Campo `next_consecutive` no fiable para numerar | C | [empresa-configuracion/contradicciones.md](empresa-configuracion/contradicciones.md) |
| documento-soporte:CD11 | Motivos `correction-notes` para tipo **15** | N | [documento-soporte/contradicciones.md](documento-soporte/contradicciones.md) |
| administracion:CI14 | Rutas `/memberships/analytics/*` obsoletas en colecciones | N | [administracion/contradicciones.md](administracion/contradicciones.md) |

---

## Otros flujos (fuera de la emisión FEV/NC/ND)

- POS dedicado: [pos/README.md](pos/README.md)
- RADIAN (eventos de aceptación y reclamo): [radian/README.md](radian/README.md)
- Webhooks salientes: [webhooks/README.md](webhooks/README.md)
- Emisión masiva asíncrona: [bulk/README.md](bulk/README.md)
- Certificados (Maticerts): [maticerts/README.md](maticerts/README.md)
- Nómina electrónica: [nomina/README.md](nomina/README.md)
- Sector salud: [sector-salud/README.md](sector-salud/README.md)
- Documento soporte: [documento-soporte/README.md](documento-soporte/README.md)
