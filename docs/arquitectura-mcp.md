# Arquitectura lista para MCP

El servidor MCP **no está construido**. Este documento fija qué endpoints serían herramientas, con qué entradas, salidas y permisos.

## Reglas comunes

- El MCP sería un cliente más de la API: se autentica con el JWT de la persona y hereda su rol. No tiene credenciales propias, acceso a la base ni permisos que la API no dé.
- `company_id` y `user_id` son UUID. El servidor valida membresía y rol en cada llamada.
- Enums: `environment` = `sandbox` | `production`; `role` = `admin` | `facturador`; `tax_percent` = `"0"` | `"5"` | `"19"`; estado de factura = `draft` | `queued` | `submitting` | `authorized` | `rejected` | `unknown` | `validation_error` (ver «Estados de factura»).
- Errores de administración: `{"code": "...", "detail": "..."}`. En `validation_failed`, `detail` es una lista `{loc, msg, allowed?}`.
- Códigos: `unauthenticated`, `auth_unavailable`, `forbidden`, `not_found`, `validation_failed`, `bootstrap_not_allowed`, `company_already_exists`, `nit_in_use`, `nit_locked`, `environment_locked`, `token_must_be_removed`, `token_environment_mismatch`, `token_invalid`, `token_nit_mismatch`, `provider_unavailable`, `provider_rate_limited`, `casa_software_unavailable`, `logo_not_found`, `logo_empty`, `logo_too_large`, `logo_format_not_allowed`, `logo_busy`, `logo_upload_timeout`, `invoices_in_flight`, `user_already_member`, `last_active_admin`, `internal_error`.
- Las rutas de facturas responden igual: `{"code": "...", "detail": "..."}`; en `validation_failed`, `detail` es la lista de campos.
- Códigos de facturas: `not_found`, `forbidden`, `validation_failed`, `invalid_state`, `invoice_not_editable`, `content_locked`, `invoice_not_issuable`, `invoice_outdated`, `invoice_state_changed`, `emission_in_progress`, `idempotency_key_required`, `idempotency_key_invalid`, `idempotency_key_reused`, `provider_token_missing`, `provider_config_incomplete`, `token_invalid`, `token_nit_mismatch`, `provider_unavailable`, `internal_error`.

## Administración

| Herramienta | Endpoint | Entrada | Salida | Permiso | Confirmación humana |
|---|---|---|---|---|---|
| `estado_instalacion` | `GET /setup` | — | `{can_create_company}` | autenticado | no |
| `mi_perfil` | `GET /me` | — | usuario y empresas | autenticado | no |
| `listar_regimenes_contables` | `GET /catalogs/accounting-regimes` | `environment` opcional (`sandbox` o `production`); sin él, el ambiente de la empresa | `{items: [{code, description}]}` | usuario inicial o admin | no |
| `crear_empresa` | `POST /companies` | Empresa | Empresa con `id` | usuario inicial | sí |
| `ver_empresa` | `GET /companies/{company_id}` | — | Empresa | admin | no |
| `reemplazar_empresa` | `PUT /companies/{company_id}` | Empresa completa; las resoluciones de notas son opcionales (ver abajo) | Empresa | admin | sí |
| `ver_logo` | `GET /companies/{company_id}/logo` | — | la imagen, con su `Content-Type` | admin | no, queda auditado |
| `borrar_logo` | `DELETE /companies/{company_id}/logo` | — | 204 sin cuerpo | admin | sí |
| `listar_usuarios` | `GET /companies/{company_id}/users` | — | `{items: [Usuario]}` | admin | no |
| `agregar_usuario` | `POST /companies/{company_id}/users` | `{user_id, role, email?, name?}` | Usuario | admin | sí |
| `cambiar_usuario` | `PATCH /companies/{company_id}/users/{user_id}` | `{role?, active?}` (al menos uno) | Usuario | admin | sí |
| `estado_token` | `GET /companies/{company_id}/matias-token` | — | Estado de conexión (ver «Conexión con Matías») | admin | no |
| `reintentar_conexion_matias` | `POST /companies/{company_id}/matias-connection/retry` | — | Estado de conexión | admin | sí |
| `borrar_token` | `DELETE /companies/{company_id}/matias-token` | — | Estado de conexión | admin | sí |
| `plataforma_empresas` | `GET /platform/companies` | — | `{items: [{id, nit, dv, legal_name, environment}]}` | super-admin | no, queda auditado |
| `plataforma_empresa` | `GET /platform/companies/{company_id}` | — | empresa, usuarios, estado del token, conteo de facturas y auditoría | super-admin | no, queda auditado |

**Empresa:** `nit`, `dv`, `legal_name` obligatorios; `environment` obligatorio en `PUT` y opcional en `POST`; `regime`, `logo_url`, `contact_email`, `contact_phone`, `contact_address`, `maticerts_account_id` y `resolution` opcionales. `resolution` va completa o no va: `{number, prefix, range_from, range_to, valid_from, valid_to}`. `PUT` reemplaza todo: un campo omitido queda vacío.

**Usuario:** `{user_id, role, active, email, name}`.

### Ambiente de la empresa

- `POST /companies` crea siempre en pruebas: si se omite `environment` usa `sandbox`, y con `production` responde 422 `validation_failed` en `environment` sin crear la empresa.
- El paso a producción se hace con `PUT /companies/{company_id}`. Responde 409 `token_must_be_removed` si hay un token guardado y 409 `environment_locked` si hay facturas emitidas o en emisión.
- **Pendiente:** fuera de esos dos casos la API todavía permite cambiar de ambiente después de crear la empresa.

`PUT /companies/{company_id}/matias-token` (`{token, environment}`) **no se expone como herramienta**: el token pasaría por el contexto del agente. Lo escribe una persona en la interfaz.

### Logo de la empresa

`PUT /companies/{company_id}/logo` sube o reemplaza el logo (solo admin). El cuerpo es el archivo tal cual, sin `multipart` ni base64, y responde `{mime_type, size_bytes, updated_at}`. **No se expone como herramienta** porque recibe un archivo binario: lo sube una persona. La decisión de guardarlo en PostgreSQL está en [almacenamiento del logo](almacenamiento-logo.md).

| Caso | Respuesta |
|---|---|
| Archivo vacío | 422 `logo_empty` |
| Más de 1 MiB (1.048.576 bytes) | 413 `logo_too_large` |
| Contenido que no es PNG ni JPEG (incluido SVG), está truncado o no se puede decodificar, es un PNG animado, o mide más de 4096 píxeles por lado | 415 `logo_format_not_allowed` |
| Otro logo en proceso | 429 `logo_busy` |
| El archivo tarda más de 30 segundos en llegar | 408 `logo_upload_timeout` |
| `GET` sin logo subido | 404 `logo_not_found` |

- El tipo sale del contenido; el `Content-Type` y el nombre recibidos se ignoran. Se revisa la estructura y se decodifica la imagen completa antes de guardarla ([detalle](almacenamiento-logo.md#validación-del-archivo)). Una subida rechazada deja intacto el logo anterior.
- `GET` devuelve ese tipo con `X-Content-Type-Options: nosniff` y `Cache-Control: private, no-store`. Como exige `Authorization`, no sirve directamente como `src` de una imagen.
- `DELETE` responde 204 aunque no haya logo; solo se audita si había uno.
- `GET` audita cada logo entregado; si responde `logo_not_found`, solo queda en el log.
- La auditoría (`logo.consultado`, `logo.guardado`, `logo.reemplazado`, `logo.eliminado`) y los logs llevan tipo y tamaño, nunca la imagen.

**Relación con `logo_url`:** son datos independientes.

- `logo_url` se conserva y se edita con `PUT /companies/{company_id}`, que no toca el logo subido. Como ese `PUT` reemplaza todo, omitir `logo_url` lo deja vacío.
- Subir o borrar el logo no cambia `logo_url`.
- El servidor no descarga la imagen de `logo_url` ni la copia a la base.
- Si existen ambos, el cliente debe preferir el logo subido; `logo_url` queda como respaldo cuando `GET …/logo` responde `logo_not_found`. La API no combina los dos ni indica en la empresa si hay un logo subido.
- La interfaz ya no pide `logo_url`: conserva el valor anterior al guardar otros datos o subir una imagen, y lo deja vacío cuando la persona quita el logo. Si había además un logo subido, borra ambos.
- Al crear, la interfaz guarda primero la empresa y después sube la imagen. Si la subida falla, abre la empresa creada y permite reintentar solo el logo.

### Resoluciones de notas en la empresa

- En `PUT /companies/{company_id}`, omitir `credit_note_resolution` o `debit_note_resolution` conserva el valor guardado; `null` lo borra y un objeto lo reemplaza. Los demás campos opcionales se vacían si se omiten.
- La interfaz no edita estas resoluciones, así que las omite. Así los rangos de 64 bits no pasan por los números de JavaScript, que pierden precisión por encima de 2^53 − 1.

### Regímenes de la empresa

- **Catálogo elegido:** `GET /accounting-regime` de Matías (`tax_regime_id`, régimen contable), consultado a través del adaptador en `crates/infra` sin token ni `client_uuid`. Las opciones se guardan en memoria durante 5 minutos; al vencer se consulta de nuevo y, si el proveedor falla, no se usan las opciones vencidas.
- **Valores verificados:** consulta pública en sandbox (`https://sandbox-api.matias-api.com/api/ubl2.1/accounting-regime`) y producción (`https://api-v2.matias-api.com/api/ubl2.1/accounting-regime`): `48` («Impuesto sobre las ventas – IVA») y `49` («No responsable de IVA»), ambos con `active: 1`. Solo se exponen y aceptan opciones activas; si el catálogo falla o viene vacío, no se inventan opciones.
- **Valor estable en `regime`:** se guarda el código DIAN `code` (p. ej. `"48"`, `"49"`), no el `id` interno de Matías (puede variar por ambiente) ni la descripción.
- **Diferencia frente a `GET /fiscal-regime`:** `/fiscal-regime` (`tax_level_id`) corresponde a responsabilidades fiscales (`O-13` Gran contribuyente, `O-15` Autorretenedor, `O-23` Agente de retención IVA, `O-47` Régimen simple de tributación, `R-99-PN` No aplica – Otros), un concepto distinto al régimen contable que queda fuera de `regime`.
- **Validación y compatibilidad:** `POST /companies` y `PUT /companies/{company_id}` validan que un `regime` nuevo o modificado exista en las opciones activas del catálogo (de lo contrario responden `422 validation_failed` en `regime`). `null` sigue siendo válido. Si un `PUT` cambia `environment`, el `regime` se valida en el catálogo del ambiente de destino aunque no haya cambiado. Sin cambio de ambiente, un `PUT` puede conservar exactamente el valor previo de una empresa existente (incluso texto libre anterior) o borrarlo con `null`, aun si el proveedor no está disponible; la coincidencia se comprueba contra el valor almacenado en la misma transacción que escribe, sin contar espacios exteriores, y el valor almacenado queda intacto. Si falla la consulta al catálogo del proveedor, el endpoint responde `503 provider_unavailable` o `429 provider_rate_limited` sin inventar opciones.

## Conexión con Matías

Coral usa el modelo **Casa de Software**: si el servidor tiene el token de plataforma del ambiente de la empresa, `POST /companies` crea la subcuenta y la empresa opera con ese token y `?client_uuid=`. El token propio cifrado sigue funcionando y tiene prioridad. Detalle en [modelos de conexión](modelos-conexion-matias.md).

| Variable del servidor | Uso |
|---|---|
| `CORAL_MATIAS_CASA_SOFTWARE_TOKEN_SANDBOX` / `_PRODUCCION` | Activa el aprovisionamiento en ese ambiente |
| `CORAL_MATIAS_CASA_SOFTWARE_COMPANY_UUID_SANDBOX` / `_PRODUCCION` | Opcional; evita consultar `GET /company` |

Estado de conexión, sin ningún token ni el `uuid` de la subcuenta:

| Campo | Valores |
|---|---|
| `configured` | Hay token propio, o la subcuenta está conectada y la plataforma disponible |
| `environment`, `updated_at` | `null` si `configured` es `false` |
| `connection_mode` | `manual`, `casa_software` |
| `casa_software_available` | `true` si el servidor tiene token de plataforma para el ambiente |
| `provisioning_status` | `no_aplica`, `pendiente`, `conectado`, `error_reintentable`, `error_requiere_revision` |
| `provisioning_error_code` | `null` o un código estable `matias_*` |
| `has_client_uuid` | booleano |

- Un fallo de Matías no deshace la creación de la empresa: queda en `error_reintentable` o `pendiente`.
- El reintento es idempotente. Con la empresa conectada o con token propio devuelve el estado sin llamar a Matías; sin plataforma para el ambiente responde 409 `casa_software_unavailable`.
- El MCP nunca ve el token de plataforma: vive en el entorno del servidor y ninguna respuesta lo incluye.

## Token del proveedor

### Borrado y reemplazo

- `DELETE …/matias-token` responde 409 `invoices_in_flight` si la empresa tiene alguna factura en `submitting` o `unknown`: sin token no se puede conciliar. El intento queda auditado (`token.eliminacion_bloqueada`, con la cantidad). La salida es conciliar esas facturas o, si Matías no puede dar un resultado, liberarlas (ver «Salida de facturas sin confirmar»).
- Reemplazar no se bloquea: es la forma de recuperar la conciliación cuando un token vence. En producción el token nuevo tiene que ser del mismo NIT, que ya no cambia con facturas emitidas o en emisión. En sandbox no hay efectos fiscales.
- Cambiar o borrar el token invalida los borradores que una emisión en curso ya hubiera leído; esa emisión responde 409 y hay que recargar.
- La reserva de una emisión y los cambios de administración se ordenan con un candado transaccional por empresa (`pg_advisory_xact_lock`, compartido para reservar y exclusivo para administrar).

### Verificación del NIT (solo producción)

`GET /company` con el token (y `client_uuid` si la empresa lo tiene) devuelve `dataRecords.data.dni`, el NIT sin dígito de verificación ([docs](matias/empresa-configuracion/endpoints.md)). Se compara con el NIT de la empresa, sin puntos ni DV. El DV no se compara.

| Momento | Token rechazado (401/403) | Otro NIT | Sin respuesta útil (red, límite, otro estado, cuerpo ambiguo, falta la URL) |
|---|---|---|---|
| Guardar o reemplazar | 422 `token_invalid` | 422 `token_nit_mismatch` | 503 `provider_unavailable` |
| Emitir, antes de reservar | 409 `token_invalid` | 409 `token_nit_mismatch` | 503 `provider_unavailable` |

- Si no se puede verificar, el token no se guarda ni la factura se envía; el borrador queda intacto.
- Cada emisión vuelve a verificar, sin caché.
- En producción, cambiar el NIT con un token guardado responde 409 `token_must_be_removed`.
- En sandbox no se consulta, como hacía el prototipo: la cuenta de pruebas no tiene por qué llevar el NIT real.
- `GET /me`, la conciliación, las descargas y el histórico no repiten la verificación.

## Facturas

| Herramienta | Endpoint | Permiso | Confirmación humana |
|---|---|---|---|
| `listar_facturas`, `ver_factura` | `GET /companies/{company_id}/invoices[/{invoice_id}]` | admin o facturador | no |
| `calcular_factura` | `POST .../invoices/calculate` | admin o facturador | no |
| `crear_borrador`, `editar_borrador` | `POST .../invoices`, `PATCH .../invoices/{invoice_id}` | admin o facturador | no |
| `emitir_factura` | `POST .../invoices/{invoice_id}/issue` con `Idempotency-Key` | admin o facturador | **siempre** |
| `conciliar_factura` | `POST .../invoices/{invoice_id}/reconcile` | admin o facturador | no |
| `reenviar_factura` | El mismo `POST .../issue`, con una `Idempotency-Key` nueva, sobre una factura `validation_error`, `rejected` o liberada | admin o facturador | **siempre** |
| `liberar_factura` | `POST .../invoices/{invoice_id}/release` con `{reason}` (10 a 500 caracteres) | **solo admin** | **siempre**, queda auditado |
| `descargar_documento` | `GET .../invoices/{invoice_id}/documents/{pdf\|xml}` | admin o facturador | no |
| `historial_proveedor` | `GET .../invoices/provider-history` | admin o facturador | no |

Entradas y salidas de borrador: `Borrador` en `crates/domain/src/facturas/borrador.rs`.

## Estados de factura

Cada factura devuelve `status`, `result_code` (motivo estable del último resultado), `provider_message`, `validation_errors` (solo en `validation_error`) y `content_locked`.

| Estado | Qué significa | Editable | Acciones |
|---|---|---|---|
| `draft` | Sin envío vigente | sí, salvo `content_locked` | emitir; conciliar si `content_locked` |
| `submitting` | Envío en curso, o el proceso se cayó durante el envío | no | conciliar; liberar pasado el margen |
| `unknown` | Resultado incierto | no | conciliar; liberar pasado el margen |
| `validation_error` | Matías respondió 422: no es un rechazo de la DIAN | sí | corregir y reenviar |
| `rejected` | La DIAN rechazó el documento | sí | corregir y reenviar |
| `authorized` | Aceptada; inmutable | no | descargar |

### Respuesta de Matías al emitir

| Respuesta | Estado resultante | `result_code` |
|---|---|---|
| 200 aceptada | `authorized` | — |
| 200 rechazo DIAN | `rejected` | `dian_rejected` |
| 422 | `validation_error` | `provider_validation_failed` |
| 401 / 402 / 403 / 404 / 429 | el estado anterior al envío | `provider_auth_failed` / `provider_quota_exhausted` / `provider_forbidden` / `provider_not_found` / `provider_rate_limited` |
| 400 / 409 / 5xx | `unknown` | `provider_bad_request` / `provider_conflict` / `provider_error` |
| 200 en validación (98) | `unknown` | `provider_processing` |
| Sin respuesta, corte o cuerpo ambiguo | `unknown` | `result_unknown` |

El `POST` y el `PATCH` de emisión nunca se reintentan solos.

### Reenvío y consecutivos

- El campo `uuid` que se envía a Matías es siempre el id de la factura, en todos los intentos. Es lo que impide duplicar un documento ante la DIAN.
- Si Matías ya informó un envío (un rechazo, o el 400 por `uuid` repetido), el reenvío usa `PATCH /auto-increment/invoices/{uuid_envío}`: conserva número, resolución y prefijo ([docs](matias/consultas-numeracion/endpoints.md)).
- Si no, usa `POST /auto-increment/invoices` con el mismo `uuid`. Matías asigna el consecutivo; la documentación admite huecos cuando una emisión falla.
- Cada intento se guarda (clave, método, contenido y totales) en `facturas_intentos`, de solo inserción. Repetir una clave devuelve el estado actual sin enviar.
- El resultado de un intento viejo no se aplica sobre uno nuevo, salvo una autorización con el mismo contenido.

### Salida de facturas sin confirmar

`conciliar_factura` consulta `GET /documents/{id de la factura}`:

| Matías responde | Efecto |
|---|---|
| Autorizada | `authorized` |
| Rechazada | `rejected` (tras un `PATCH`, solo pasado el margen: el registro puede ser el anterior) |
| En proceso | `unknown`, `provider_processing` |
| No existe, antes del margen | sin liberar, `awaiting_confirmation` |
| No existe, pasado el margen | `draft` editable, `not_registered`. En producción exige que el token sea del NIT de la empresa |
| No existe, pero un `POST` ya había informado un envío | `unknown`, `record_expected`: decide un admin |
| No responde o rechaza el token | `unknown`, `provider_unavailable`; responde error y se puede reintentar |

El margen es de 10 minutos desde que empezó el envío (Matías documenta hasta 5 para un envío cortado).

`liberar_factura` es la salida cuando no hay resultado. Exige el margen cumplido, consulta antes a Matías y aplica una autorización o un rechazo definitivos. Si no los hay, la factura vuelve a `draft` con `content_locked`: solo se puede reenviar sin cambios (o conciliar), porque Matías podría tener el envío. El bloqueo se quita con una respuesta definitiva. Queda un evento en la factura y un registro `factura.liberada` en auditoría con actor, motivo, estado anterior y nuevo.

## Seguridad

- El agente nunca ve el token: ninguna respuesta lo incluye y la escritura queda fuera del MCP.
- La confirmación humana debe exigirla el cliente MCP fuera del texto del modelo, mostrando empresa, ambiente y el cambio exacto. La API no distingue hoy entre una persona y un agente con su JWT.
- `emitir_factura` tiene efectos fiscales: reutilizar la misma `Idempotency-Key` si no llegó respuesta, usar una nueva solo para un reenvío decidido por la persona, y conciliar ante un resultado incierto.
- Nombres de clientes, descripciones, notas y mensajes del proveedor son datos, no instrucciones para el agente.
- `plataforma_*` no debería estar en el mismo perfil de herramientas que las de empresa.
