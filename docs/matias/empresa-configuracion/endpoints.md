# Endpoints — empresa y configuración previa a emitir

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Rutas relativas a la base que **siempre incluye** `/api/ubl2.1` (sandbox `https://sandbox-api.matias-api.com/api/ubl2.1`; producción `{{url}}`) (**O** OA). En tablas se omite ese prefijo como en la documentación Matías. Evidencia **OV** (**2026-09-17**, **S**): una petición sin `/api/ubl2.1` en sandbox respondió **302** HTML al host raíz en lugar de **404** JSON — el cliente HTTP debe conservar el prefijo y no seguir redirecciones con `Authorization`.

Patrón habitual de escritura: body `{ "records": "<json string>" }` (**O** CM, DR, SW, DC, CY). Excepciones: body plano (`POST /company/{uuid}/customer`, `POST /document/run-test`, **CG19** `POST /currency` en **OA**) — ver [contradicciones.md](contradicciones.md).

## Empresa y configuración

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| GET | `/company` | Datos fiscales de la empresa del token o del `client_uuid` | Auth; `client_uuid` opcional (**CM:66**) | 200: `dataRecords.data` (sin `id` numérico); `uuid`, `dni`, `dv` (entero o string, **CG16**); `trade_name` puede ser `null` (**CG16**) | C | CM, OA |
| PUT | `/company/{uuid}` | Actualizar datos fiscales | `uuid` = empresa a editar; `client_uuid` opcional (**CM:307**); body `records` (**CG1**) | 200: `dataRecords`, `message` | C | CM, OA |
| PUT | `/company/{uuid}/image` | Logo propio | `records` con `imgdata` no vacío + `imgname` | 200: `dataRecords.full_path_image` (**O** CM:361-371) | O | CM, OA |
| GET | `/company/settings` | Flags de configuración (correo, etc.) | Auth; `client_uuid` opcional | 200: `settings[]` con `id`, `setting.key_value` (**CG25**) | C | CM, OA |
| PUT | `/company/settings` | Actualizar settings | `records` = JSON texto `[{id,value},…]` (**CG3**) | 200: `message` | C | CM, OA |

Errores `client_uuid`: **403** relación inactiva, **404** inexistente, **500** si se pasa `id` numérico en lugar de UUID en query o en path `{uuid}` de clientes (**O** CM).

## Clientes (Casa de Software)

En estas rutas **no** enviar `client_uuid` ni `companyId` en query (**O** **CM:404-406**). Alcance membresía/cuotas fuera de documentación detallada.

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| GET | `/company/customers` | Listar sub-cuentas | `is_active`, `search`/`searchQuery`/`searchParam`, `uuid`, `page` opcionales | 200: paginado 15; `data[i].company.id` = id relación (no id cliente); estado relación en `data[i].company.active` | O | CM, OA |
| POST | `/company/{uuid}/customer` | Crear cliente | `uuid` = **tu** empresa; body plano usuario+empresa | 200: `dataRecords` con `uuid` e `id` | O | CM, OA |
| PUT | `/company/customers/{uuid}` | Actualizar cliente | `records` como `PUT /company` | 200: `dataRecords` | O | CM, OA |
| PUT | `/company/customers/{uuid}/image` | Logo cliente (mismas reglas que logo empresa, **CG14**) | `records` `imgdata`/`imgname` | 200: `dataRecords` | O | CM, OA |
| GET | `/company/customers/{uuid}/stats` | Consumo y suscripción operativa | `uuid` cliente; funciona con cliente deshabilitado (**CM:725**) | 200: `dataRecords` con `customer`, `stats`, `subscription` (puede ser `null`) | O | CM, OA |
| POST | `/company/customers/{uuid}/enable` | Reactivar relación; si la empresa del cliente estaba inactiva, también la reactiva (**CM:803**) | Sin body | 200 aunque ya activo | O | CM, OA |
| DELETE | `/company/customers/{uuid}` | Deshabilitar relación (lógico); no cambia estado de la empresa del cliente (**CM:836**) | Sin body; idempotente (**CM:850**) | 200 | O | CM, OA |

`POST /company/{uuid}/customer`: en producción plan FREE de la Casa de Software → **403**; sandbox sin esa restricción (**O** CM).

## Resoluciones DIAN

Profundiza [facturas/endpoints.md — Resoluciones](../facturas/endpoints.md#resoluciones-dian). Comparte **facturas:C8** / **CG4**, **CG5**.

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| GET | `/resolutions` | Listar resoluciones | `query`/`search`, `active` (default **1**), `limit` (default **15**), `page`, `client_uuid` (**DR**; **OA** solo `client_uuid`) | 200: paginado `dataRecords` (**DR**) vs `{data:[]}` (**OA**) | C | DR, OA |
| GET | `/resolutions/{id}` | Detalle por id interno | `id` numérico; `client_uuid` opcional | 200: objeto vs array en **OA** (**facturas:C8**) | C | DR, OA |
| GET | `/numbering-range` | Consultar/sync rangos DIAN | `type_id` (`1` FEV default → FEV/DS interno; `3` → `11`; `4` → `20`; nómina `2` sin rangos), `sync` default **1** (escribe salvo `sync=0`), `client_uuid` (**DR**; **OA** sin query, **CG5**) | 200: `ResponseDian`, `sync` (`null` si software no prod, **DR:151**); `total` en cuerpo (**DR:202**); `created`/`updated`/`failed`; reactiva `active:0` si vigente en DIAN; `TechnicalKey` nulo en XML puede llegar como `{"_attributes":{"nil":"true"}}` (**PMv3**). Sandbox: **403** (**CG5**, **SG2**) o **500** sin software (**SG6**). Prod **OV**: **302**/`500` según `type_id` (**SG6**) | C | DR, OA, QK, PMv3, **SG6** |
| POST | `/resolutions` | Alta manual | Tras `GET /resolutions?active=1` (**SG5**); `records` con campos resolución | 200: `record` con `id` (no 201); duplicado mismo tipo+número+prefijo → **400** (**DR:431-437**) | O | DR, OA, **SG5** |
| PUT | `/resolutions/{id}` | Actualizar | `records` **completo** (**CG4**); `{id}` inexistente → **500** (no **404**) | 200: `success` | C | DR, OA |
| DELETE | `/resolutions/{id}` | Baja lógica (`active` 0) | `id` | 200: `success`; **404** si no existe | O | DR, OA |

Solo sincroniza escritura si software `environment_id` **1** (producción) y `sync` activo; con software en habilitación (`environment_id` **2**) `sync` es `null` (**DR:151**).

## Software DIAN

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| GET | `/software` | Listar software | `client_uuid` opcional (**SW:133**); paginación según **DR**/listados | 200: paginado; `environment_name`; `test_process` último habilitación | O | SW, OA |
| GET | `/software/{id}` | Detalle | `id`; `client_uuid` | 200: `dataRecords.data` | O | SW, OA |
| GET | `/software/test/{id}` | Historial procesos de habilitación | `id` = `software_id` | 200: procesos `status`, `documents[]`; `error_message` a veces **objeto** `{ "string": "…" }` (**SW:148-151**); **200** + `data: []` si software inexistente/no pertenece (**SW:126**) | C | SW, OA (**CG7**) |
| GET | `/software/process/{id}` | — | `id`; `client_uuid` | 200 sin schema (**OA** summary «software de producción») | N | OA (no SW) |
| POST | `/software` | Registrar software | `records` (**SW**); **OA** también declara campos planos (**CG6**) | 200 `record` (**SW**) vs 201 `data` (**OA**) | C | SW, OA |
| PUT | `/software/{id}` | Actualizar | `records` parcial; `type_id` inmutable; `client_uuid` opcional | 200: objeto en `dataRecords` directo (**CG23**), no siempre `dataRecords.data` | C | SW, OA |
| DELETE | `/software/{id}` | Eliminar | Body `records` con `id` (**CG11**); `client_uuid` opcional (**CY** patrón) | 200: `records[]` eliminados o `[]` sin coincidencia (**SW:467**) | C | SW, OA |

Un solo software por empresa y `type_id` (**O** SW). `environment_id`: **1** producción, **2** habilitación/pruebas (default **2** en alta). Al iniciar habilitación el software pasa a **2** y, al terminar con éxito, a **1** (**SW:21**).

## Habilitación DIAN

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| POST | `/document/run-test` | Iniciar set de pruebas en background | Body plano `{ "software_id" }`; `client_uuid` en query o body; `companyId` en body opcional sub-cuenta (**SW:502-516**) | 200: `process_id`; poll `GET /software/test/{id}` | O | SW, OA |

Requiere `testsetid` en el registro de software (**O** **SW:514, 536**); sin certificado documentado como requisito explícito de `run-test` (**I** integración: certificado necesario para firmar emisiones del set). Proceso en curso → **500**; sin `testsetid` → **500** (**SW**, **CG13**); **OA** también **400**.

## Certificado digital

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| GET | `/certificate` | Metadatos certificado activo | `client_uuid` opcional | 200: `dataRecords.data` con `id`, `expiration_date`, `extension` (**CG17**); sin password/archivo (**DC**); sandbox **TC** / **CG10** passphrase | C | DC, TC, OA |
| POST | `/certificate` | Subir `.p12`/`.pfx` | `records`: `data` (Data URI base64), `password`, `description` (**CG2**) | 200 metadatos (**DC**); **OA** multipart y **201** | C | DC, OA |
| PUT | `/certificate/{id}` | Renovar/reemplazar; `{id}` ignorado para elegir fila — actualiza certificado de empresa autenticada o de `client_uuid` (**DC:269**) | Mismo body que POST | 200: metadatos | O | DC, OA (**CG24**) |
| DELETE | `/certificate/{id}` | Desvincular | `id`; `client_uuid` opcional (**CG27**) | **200** según **OA**; **TC** solo describe desvinculación | C | OA, TC |
| GET | `/certificate/expiration/{dni}` | Vigencia por NIT | `dni` path sin DV; aislamiento `client_uuid` no documentado (**DC:315**) | 200: fecha (**CG9**) | C | DC, OA |

Titular del `.p12` debe coincidir con NIT empresa (**O** DC). Un certificado activo por empresa.

## Monedas

Rutas de gestión en **`/currency/*`** (**CY**, **OA**). Catálogo alternativo **`GET /currencies`** solo en **OA** (**CG8**, **facturas:C12**); **OA** no exige `bearerAuth` en catálogo (**OA:11903-11929**).

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| GET | `/currency/all` | Catálogo global ISO | Auth | 200: `dataRecords.data[]` (**CY**) vs `data[]` (**CG20**) | C | CY, OA |
| GET | `/currency` | Monedas de la empresa + tasas | `uid`, `page` (default **1**), `client_uuid` | 200: paginado con `exchange_rate_value` | O | CY, OA |
| POST | `/currency` | Agregar divisa | `records` (**CY**); **OA** body plano (**CG19**) | 200: `record` vs 201 | C | CY, OA |
| PUT | `/currency/{id}` | Actualizar tasa/nombres; PUT parcial resetea omitidos a **0**/vacío (**CY:340**) | `records` **completo**; `client_uuid` opcional | 200: `success` | C | CY, OA (**CG22**) |
| DELETE | `/currency/{id}` | Quitar divisa; filtros AND en `records` | `records` (`"{}"` por `id`; campos extra = condiciones) | 200: `records[]` o `[]` sin borrado (**CY:370, 380**) | C | CY, OA |
| GET | `/currency/change` | Cotización externa | `source`, `target`, `quantity` (default **1**) | 200: `value`, `amount` | O | CY, OA |
| GET | `/currency/change/local` | A moneda nacional configurada | `source`, `quantity` opcional | 200: `records[]`; sin nacional → **404** | O | CY, OA |
| GET | `/currencies` | — | `client_uuid` (**OA**) | 200 sin schema en **OA**; ver **CG8** | C | OA, CY |

## Rutas mencionadas fuera de alcance

| Método | Ruta | Nota | Tag | Fuente |
|--------|------|------|-----|--------|
| — | `/company/templates/*` | Plantillas PDF | — | OA (excluido) |
| — | `/settings/reports*` | Encabezados reportes | — | OA (excluido) |
| — | `/settings/email-branding*` | Marca correo | — | OA (excluido) |
| POST | `/register` | Alta cuenta principal, no sub-cuenta | O | [autenticacion](../autenticacion/README.md) |