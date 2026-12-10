# Errores y reintentos — configuración previa a emitir

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

HTTP general, rate limit y reintentos de **emisión** no se repiten: [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md), [autenticacion/errores-y-reintentos.md](../autenticacion/errores-y-reintentos.md). Aquí: fallos al **configurar** empresa, resoluciones, software, certificado y habilitación.

## Reintento seguro (configuración)

Patrón de integración (**I**): en un **POST** que mueve dinero o emite documento, ante **5xx**, **3xx**, **408**, **409** o fallo de red tratar el resultado como **desconocido** y **consultar** estado antes de reintentar (misma regla que emisión en [facturas](../facturas/errores-y-reintentos.md)).

| Operación | Idempotencia | Reintento | Tag | Fuente |
|-----------|--------------|-----------|-----|--------|
| `POST /resolutions` | No; duplicado mismo tipo+número+prefijo → **400** | Corregir o reactivar con `PUT` y `active:1` tras `GET ?active=0` | O | DR |
| `PUT /resolutions/{id}` | Sí sobre mismo `id` si body completo | Repetir tras **500** solo con mismo payload validado | I | DR, **CG4** |
| `POST /software` | No; mismo `type_id` → **400** | Usar `PUT /software/{id}` | O | SW |
| `POST /certificate` | No si ya existe → **500** | Usar `PUT /certificate/{id}` | O | DC |
| `POST /document/run-test` | No; proceso abierto → **500** | Esperar `FINISHED`/`ERROR` en `GET /software/test/{id}` | O | SW |
| `PUT /company/*`, `POST /company/.../customer` | Parcial; `DELETE /company/customers/{uuid}` explícitamente idempotente | **422** validación: corregir body; **429**: backoff | O | CM:850 |
| `DELETE /currency/{id}` | Puede devolver **200** + `records: []` sin borrar | Revisar criterios AND en `records` | O | CY:370, 380 |

No aplican warnings `ALREADY_AUTHORIZED_OTHER_CONTENT` ni PATCH autoincrement en esta sección.

## Empresa y clientes

| HTTP | Mensaje / condición | Acción | Tag | Fuente |
|------|---------------------|--------|-----|--------|
| 401 | `Unauthenticated.` | Token válido + `Accept: application/json` | O | CM |
| 403 | `Usuario no asociado a ninguna empresa` / `La empresa se encuentra inactiva` | Token y membresía vigente | O | CM:149-151 |
| 403 | Relación `client_uuid` inactiva o sin permiso | `POST …/enable` o revisar vínculo | O | CM |
| 403 | `Solo puede crear clientes en su propia empresa` | `uuid` ruta = empresa Casa de Software | O | CM:591 |
| 403 | Plan FREE no permite agregar clientes (prod) | Actualizar plan | O | CM:594 |
| 404 | `Empresa no encontrada` / `La empresa no existe` | UUID correcto vía `GET /company` | O | CM |
| 404 | `Cliente no encontrado.` / `El cliente no existe.` / `Usuario no encontrado.` | UUID listado | O | CM:597, 785, 818, 857 |
| 400 | Violación integridad BD en `PUT /company/{uuid}` | Corregir datos | O | CM:298 |
| 422 | `records` inválido o faltan campos registro | Arreglar serialización JSON | O | CM |
| 500 | ID numérico en `client_uuid` o en path `{uuid}` de `/company/customers/*` | Usar UUID de `GET /company/customers` | O | CM, OA |
| 500 | Usuario sin empresa en `GET /company/customers` / `…/stats` | Token con membresía | O | CM:487, 786 |
| 429 | `Too Many Attempts.` | Esperar los segundos de cabecera `Retry-After` (**O** RJ:48) con backoff; límite global **90/min** | O | CM, RJ |

Cliente: `POST /company/{uuid}/customer` valida body antes del `uuid` de ruta (**O** CM).

| HTTP | Mensaje / condición | Acción | Tag | Fuente |
|------|---------------------|--------|-----|--------|
| 422 | Nombre/apellido/empresa requeridos; formato/longitud NIT; validación contraseña | Corregir datos | O | CM:585-590 |
| 403 | `Solo los usuarios DESARROLLADORES` | Cuenta Casa de Software **DEVELOPER** | O | CM:595 |
| 400 | Integridad BD en alta/PUT cliente | Corregir unicidad/campos | O | CM:598, 665 |

## Logos (`PUT …/image`)

| HTTP | Mensaje / condición | Acción | Tag | Fuente |
|------|---------------------|--------|-----|--------|
| 404 | `IMGDATA` no definida o vacía | `imgdata` con contenido tras coma Data URI | O | CM:379-380, 711-712 |
| 500 | `RECORDS` no definida | Enviar `records` JSON válido (no **422**) | O | CM:381, 713 |

## Resoluciones

| HTTP | Mensaje / condición | Acción | Tag | Fuente |
|------|---------------------|--------|-----|--------|
| 400 | Resolución duplicada (mismo tipo+número+prefijo) | `GET /resolutions?active=0` + `PUT` reactivar | O | DR:431 |
| 404 | Resolución no encontrada (GET/DELETE) | Id de listado actual | O | DR |
| 422 | `Validación fallida` campos POST; longitud/vacío en PUT (`invoice_name`, `resolution_number`, `prefix`) | Completar obligatorios (**CG28**) | O | DR:414, 480-481 |
| 500 | PUT: `{id}` inexistente o falta obligatorio en `records`; parcial omitiendo opcionales puede **200** con corrupción | Enviar objeto **completo** (**CG4**, **O** DR:456-459) | O | DR, OA |
| 403 | `GET /numbering-range` sandbox (**OA**/**QK**) | `GET /resolutions?active=1` luego `POST /resolutions` si falta (**SG2**, **SG5**) | O | QK, OA |
| 500 | `GET /numbering-range` sin `softwareCode` / prefijos | Configurar software; en sandbox puede no bloquear emisión manual (**SG6**) | S | **SG6** |
| 302 | Prod: «No registra prefijos asociados al código de software» | Asociar prefijo en MUISCA antes de `sync=1` (default sync escribe) | S | **SG6**, OV |

Emisión sin resolución vigente: **404** «no encuentra resolución activa» (**O** **AI:55**); en sandbox autoincremento a menudo exige `prefix` (**facturas:S2**, **SG3**).

Magic value `ERROR_RESOLUTION_EXPIRED` simula resolución vencida/agotada en emisión (**O** MV).

## Software y habilitación

| HTTP | Mensaje / condición | Acción | Tag | Fuente |
|------|---------------------|--------|-----|--------|
| 400 | Software duplicado por `type_id` | `PUT` existente | O | SW |
| 404 | Software no encontrado (`GET` detalle) | `software_id` de `GET /software` | O | SW |
| 422 | `records` faltante o inválido | Serializar JSON (**SW:371, 425, 473**) | O | SW |
| 500 | Falta `pin` en `records` | Completar registro | O | SW |
| 500 | `run-test`: sin `testsetid` o proceso en curso (**CG13**) | Configurar `testsetid`; esperar fin proceso | O | SW:535-536 |
| 404 | `run-test`: software inválido | Verificar id y tenant | O | SW:534 |
| 400 | `DELETE /software/{id}` sin `id` en body | Enviar `records` con `id` (**CG11**) | O | SW:474 |
| 500 | `DELETE /software/{id}` error interno | `message` puede ser objeto `{ "error": "…" }` + `payload` | O | SW:475-483 |
| 200 | `GET /software/test/{id}` sin procesos / software ajeno | `data: []` (no **404**) | O | SW:126 |

Estados proceso habilitación: `CREATED`, `RUNNING`, `SENDING`, `VALIDATING`, `FINISHED`, `ERROR` (**O** SW). Éxito: `FINISHED`; `error_message` a veces objeto, no string (**SW:148-151**).

Magic value `ERROR_SOFTWARE_SECURITY` → PIN no autorizado en emisión (**O** MV).

## Certificado

### `POST /certificate`

| HTTP | Mensaje / condición | Acción | Tag | Fuente |
|------|---------------------|--------|-----|--------|
| 400 | `data` sin prefijo Data URI o Base64 inválido | Prefijo `data:application/x-pkcs12;base64,` | O | DC:247 |
| 500 | Falta `data` | `El certificado es requerido.` | O | DC:249 |
| 500 | Falta `password`/`description` o clave distinta a `data` | Completar campos (**DC:220**) | O | DC |
| 500 | Ya existe certificado | `PUT /certificate/{id}` | O | DC |
| 422 | `records` requerido | Serializar (**DC:246**) | O | DC |

### `PUT /certificate/{id}`

| HTTP | Mensaje / condición | Acción | Tag | Fuente |
|------|---------------------|--------|-----|--------|
| 405 | PUT sin `{id}` en ruta | Incluir id del `GET /certificate` | O | DC:269 |
| 400 | Certificado ilegible / contraseña | Verificar Data URI y `password` (**DC:307**) | O | DC |
| 500 | Sin certificado previo | `No existe un certificado para esta empresa` | O | DC:308 |
| 500 | Falta `data` | `El contenido del certificado es requerido.` | O | DC:309 |
| 500 | `data` sin prefijo Data URI | `El certificado es requerido.` | O | DC:310 |
| 422 | `records` inválido | Serializar (**DC:306**) | O | DC |

### Titular y validación

| HTTP | Mensaje / condición | Acción | Tag | Fuente |
|------|---------------------|--------|-----|--------|
| — | Titular distinto al NIT (**DC:82** rechaza archivo; sin código ni mensaje HTTP documentado) | Certificado del emisor | N | DC:82 |

### `CERTIFICATE_EXPIRED` (post-emisión / consulta)

No es código HTTP de configuración: en `GET /status` el texto **`CERTIFICATE_EXPIRED | Sin validación por la DIAN: certificado vencido`** llega en el campo **`status`** (no en `validation_state`); `message` puede ser «Consulta exitosa» (**O** QS:782-783, 801). Significa que no se pudo consultar estado en DIAN por certificado vencido. Impide borrar documento con `DELETE` en ese estado (**O** QS:366). Sandbox: magic values `CERT_EXPIRED`, `CERT_NEAR_EXPIRY` (**MV:185-186**). Coral debe renovar con `PUT /certificate/{id}` y vigilar `GET /certificate/expiration/{dni}`.

Producción: envío con Test Cert sandbox → bloqueo `CertificateFingerprintGuard` (**O** TC).

## Monedas

| HTTP | Mensaje | Acción | Tag | Fuente |
|------|---------|--------|-----|--------|
| 400 | `La moneda ya existe para la empresa` | `PUT /currency/{id}` | O | CY |
| 404 | `Debe crear la moneda nacional.` / `No existe la moneda.` | Configurar COP con `national_currency:1` | O | CY:465 |
| 422 | `records` requerido | Serializar JSON | O | CY |
| — | PUT parcial resetea tasas/nombres a **0**/vacío | Enviar configuración completa siempre | O | CY:340 |

Sandbox: cotizaciones devuelven **1.0** × `quantity` (**O** CY:468); no usar para pruebas de redondeo real (**CG29**).