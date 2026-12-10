# Errores y reintentos — administración

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Tabla HTTP general, **401**, **429** y reintentos de **emisión DIAN**: [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md). Autenticación: [autenticacion/errores-y-reintentos.md](../autenticacion/errores-y-reintentos.md).

## HTTP 402 (plan, cuota, funcionalidad de pago)

| Contexto | Mensaje / condición | Acción adaptador | Tag | Fuente |
|----------|---------------------|------------------|-----|--------|
| Emisión documentos | Membresía sin folios / plan | No reintentar emisión; `GET /memberships/summary` | O | OA, RJ, facturas |
| `POST /memberships/quotas` | Plan FREE no permite cuotas | Actualizar plan Casa de Software | O | MH:447, OA |
| `POST /memberships/quotas` | Sin suscripción activa desarrollador | Renovar suscripción | O | MH:448, OA |
| `DELETE /memberships/quotas/{client}` | Sin permisos (**CI11**) | Rol Administrador/Desarrollador | C | MH:496, 446 (**CI11**) |
| `DELETE /memberships/quotas/{client}` | Sin suscripción activa desarrollador | Renovar suscripción | O | MH:497, OA |
| Plantillas custom | Plan FREE en `clone-for-edit`, `customize`, `DELETE …/custom` | **403** (no 402) con `upgrade_url` | O | CT:18-28 |
| Adjuntos en `POST /documents/sendmail/to` | Cuota almacenamiento | **413**; revisar `server-stats` | O | ES:149, OA |

Antes de emitir en coral: consultar `limit` vs `consumed` vía `GET /memberships/summary` (**I** desde AG:84). No confundir con `GET /documents/consume` (agrupa validados, no siempre cobrados, **O** MH:68). Límites en **PK**: **402** membresía inactiva o sin folios; **429** plan FREE diario (cuerpo con `limit`/`consumed_today`) — **no** reintentar con backoff corto: esperar `daily_limit.next_reset` en summary o cambiar plan (**O** PK:698-708, MH:135-140); envío masivo **402**/`requested` y **413**/`max_items` (**O** PK:710-730).

## Plantillas

| HTTP | Condición | Reintento | Tag | Fuente |
|------|-----------|-----------|-----|--------|
| 400 | Template ya asignado | No; otra plantilla o `PUT` asignación | O | CT |
| 400 | Blade con errores sintaxis | Corregir contenido | O | CT |
| 400 | `clone-for-edit`: plantilla fuente inexistente | `Template fuente no encontrado` | O | CT:348-355 |
| 403 | `custom_templates` plan FREE | No reintentar; upgrade o solo preview | O | CT |
| 404 | Asignación inexistente / otra empresa | Verificar `id` de listado | O | CT |

`POST …/customize` sobrescribe la personalización (last-write-wins; **OA** guarda en disco); repetir el mismo body equivale a idempotencia de contenido (**O** OA:13638, CT:379).

## Reportes y CRUD `T063`

| HTTP | Condición | Acción | Tag | Fuente |
|------|-----------|--------|-----|--------|
| 422 | `records` faltante o JSON inválido en `PUT /settings/reports/*` | Corregir serialización | O | RS:261, 419-420 |
| 400 | `records` inválido en `POST /crud` | Corregir serialización | O | RS:220 |
| 404 | Encabezado ajeno o inexistente | `GET /settings/reports` | O | RS |
| 404 | Logo: falta `imgdata` / `imgdata` vacío | Par `imgdata`+`imgname` en `records` | O | RS:422-423 |
| 500 | Logo: `records` vacío/nulo o falta `imgname` (puede incluir `reference`) | Enviar objeto JSON válido con ambos campos | O | RS:424-426, 435 |
| 400 | CRUD sin `tbPrefix` / sin `records` | Query `tbPrefix=T063` fijo en adaptador | O | RS:217-221 |
| 403 | Tabla sistema solo lectura / recepción sin plan (`T005`) | En coral: solo `POST /crud` con `tbPrefix=T063` constante; no parametrizar prefijo ni exponer `PUT`/`DELETE` CRUD | I | RS:208-215, 212, 223-224 |

## Marca blanca y envío correo

| HTTP | Condición | Endpoint | Acción | Tag | Fuente |
|------|-----------|----------|--------|-----|--------|
| 403 | Sub-cuenta intenta editar marca | branding `PUT`/`logo`/`preview` | Token Casa de Software sin `client_uuid` sub-cuenta | O | EB:14-15 |
| 422 | Color, variable desconocida, logo >512 KB, tipo inválido, claves extra | branding | Corregir body / archivo; no usar `preview` como validador | O | EB:34, 297, 474-478 |
| 400 | Destinatario inválido o supresión (bloqueo **total** si uno falla) | `/sendmail/to` y `/sendmail/{trackId}` | Corregir `email_to`; validación antes de resolver documento | O | ES:236, 245, 247 |
| 400 | `email_to` vacío o ≤10 caracteres | ambos | Al menos un correo válido | O | ES |
| 400 | Consumidor final | `{trackId}` | No enviar correo a CF | O | ES:225 |
| 400 | Nómina electrónica | `{trackId}` | Tipo no soportado | O | ES:226 |
| 400 | Límite de destinatarios excedido | `{trackId}` | Reducir lista | O | ES:228 |
| 400 | Ningún destinatario válido (lista de errores) | `{trackId}` | Corregir direcciones | O | ES:229 |
| 413 | Cuota almacenamiento en adjuntos | `/sendmail/to` | Revisar `server-stats` | O | ES:149 |
| 404 | `trackId` inexistente | `{trackId}` | CUFE/CUDE correcto | O | ES |
| 404 | Documento no encontrado para envío | `{trackId}` | Verificar documento y permisos | O | ES:224 |
| 409 | Documento no validado DIAN | `{trackId}` | Esperar autorización; no sendmail | O | ES |
| 409 | Trabajos de envío en curso | `{trackId}` | Backoff; consultar `email-logs` | O | ES |
| 500 | Espacios en lista correos | `{trackId}` | Quitar espacios; validar antes | O | ES |

`GET /email-logs/document/{document_id}` sin `type_document_id` devuelve vacío **sin** error HTTP (**O** EL:153); no confundir con éxito sin envíos.

Envío **asíncrono**: HTTP **200** solo confirma encolado (**O** ES). Seguimiento: `GET /email-logs/*` o webhooks `email.*` (queja: **`email.complaint`**, no `complained` del log; `quota.*` reservado, aún no se emite, **O** WH:87, 94-99). Warning en emisión: `EMAIL_NOT_SENT` → [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md).

Reintento seguro en sendmail: misma petición puede duplicar correos (**N** idempotencia en fuentes); coral debe evitar re-POST ciego tras **5xx** sin consultar logs.

## Logs de correo

| HTTP | Condición | Acción | Tag | Fuente |
|------|-----------|--------|-----|--------|
| 500 | `GET /email-logs/{id}` | Usar listado o `…/document/{document_id}` con `type_document_id` (**CI3**, **CI8**) | C | EL |

## Membresías y cuotas

| HTTP | Condición | Acción | Tag | Fuente |
|------|-----------|--------|-----|--------|
| 404 | Sin membresía activa | Alta/plan; o **200** con `plan_name` «SIN SUSCRIPCIÓN» (**CI13**, **SI3**) | C | MH:175-185, OV (**CI13**) |
| 403 | `client_uuid` no autorizado | Cliente activo de la Casa de Software | O | MH |
| 403 | Empresa inactiva o usuario sin empresa | POST/DELETE cuotas | O | MH:449, 498 |
| 500 | `client_uuid` numérico | UUID de `GET /company/customers` | O | MH:198 |
| 409 | Documentos insuficientes para cuota | Reducir `assigned_documents` o bolsa; tolerar `success`+`message` sin `available_documents` | O | MH:408-415, OA |
| 422 | Body no snake_case / fechas | Campos obligatorios | O | MH |
| 404 | Cliente no existe | UUID correcto | O | MH, OA |
| 404 | `GET /memberships/recharges` sin suscripción activa | `No tienes una suscripción activa` | O | MH:292-298 |
| 401 / 403 / 404 | `GET /memberships/recharges` auth o empresa | `Empresa no encontrada.` u otros de **MH** | O | MH:303-307 |

`DELETE …/quotas/{client}`: **idempotente** sin cuota previa → **200** (**O** MH:490). `POST …/quotas`: **upsert** (reemplaza, no suma, **O** MH:365); repetir con mismos datos suele ser seguro (**I** desde MH:365).

Orden de validación POST cuotas documentado en **MH:454** (body → rol → empresa → cliente → FREE → disponibilidad → suscripción activa **402**).

## Reintento seguro (resumen)

| Operación | ¿Idempotente? | Nota | Tag | Fuente |
|-----------|---------------|------|-----|--------|
| `POST /memberships/quotas` | Upsert | Mismo cliente reemplaza cuota | O | MH |
| `DELETE /memberships/quotas/{client}` | Sí | Mensaje distinto si no había cuota | O | MH |
| `PUT /settings/email-branding/{type}` | Sí por tipo | Cada PUT reemplaza config completa | O | EB |
| `POST /documents/sendmail/*` | No | Evitar duplicar tras timeout | N | ES |
| `POST /crud?tbPrefix=T063` | No | Cada POST crea fila nueva | O | RS:189-206 |
| `POST /company/templates/assign` | No | Repetir → **400** ya asignado | O | CT:187-194 |
| `POST …/email-branding/{type}/logo` | No | Borra logo de otros tipos | O | EB:400-404 |
| Emisión con cupo agotado | — | **402**; no PATCH autoincrement | O | facturas, OA |
| Bolsa compartida Casa de Software | — | Limitar concurrencia por credencial y por tenant (vecino ruidoso) en workers coral | I | Integración coral |

## PDF remoto y trabajos asíncronos

Si coral descarga `pdf.url`, **XML** u otros binarios remotos del proveedor: validar URL contra SSRF, con límites de tamaño y tipo MIME; la URL del proveedor es temporal; persistir en almacenamiento propio (**SI2**); desacoplar generación PDF y envío de correo del estado fiscal del documento (**I** decisión integración coral).