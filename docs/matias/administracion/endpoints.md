# Endpoints — administración (plantillas, reportes, correo, membresías)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Rutas relativas a `https://sandbox-api.matias-api.com/api/ubl2.1` (sandbox) o `{{url}}` (producción). Prefijo `/api/ubl2.1` omitido como en la documentación Matías.

En `{id}` de **plantillas**, el valor es el **id de asignación** (`GET /company/templates`), no el `uuid` de la plantilla del catálogo (**O** CT:33-35).

## Plantillas gráficas (`/company/templates`)

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| GET | `/company/templates` | Listar asignaciones paginadas (15/página) | Auth; `page`, `client_uuid` opcionales (**page** solo CT, **CI6**) | 200: `dataRecords.data[]` con `template`, paths custom | O | OA, CT |
| GET | `/company/templates/available` | Catálogo sistema no asignado | Igual | 200: plantillas con `uuid` para assign | O | OA, CT |
| POST | `/company/templates/assign` | Asignar plantilla | `template_uuid`; `is_default`, `custom_config` opc. | 201: asignación + `template` | O | OA, CT |
| PUT | `/company/templates/{id}` | Actualizar asignación | Body parcial: `is_default`, `custom_config`, `is_active` | 200: `dataRecords.data` | O | OA, CT |
| DELETE | `/company/templates/{id}` | Desasignar | `id` asignación | 200: `message`, `success` | O | OA, CT |
| GET | `/company/templates/{id}/preview` | HTML/CSS de vista previa (22 líneas ejemplo) | `id` asignación | 200: `html`, `css`, `is_custom` en raíz (**CI5**) | O | OA, CT |
| POST | `/company/templates/{id}/clone-for-edit` | Abrir Blade/CSS para editor | `id` | 200: `blade_content`, `css_content`, `template_name` | C | CT (**403 FREE**, **CI16**); OA |
| POST | `/company/templates/{id}/customize` | Guardar personalización | `blade_content` req.; `css_content` opc. | 200: asignación actualizada | O | CT (**403 FREE**), OA |
| DELETE | `/company/templates/{id}/custom` | Quitar personalización | `id` | 200: paths custom `null` | O | CT, OA |

Asignación duplicada en `POST …/assign` → **400** «Este template ya está asignado» (**O** CT:187-194).

Plan **FREE**: `clone-for-edit`, `customize`, `DELETE …/custom` → **403** `feature: custom_templates` (**O** CT:18-28). Preview y assign en todos los planes.

## Encabezados de reporte (`/settings/reports`)

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| GET | `/settings/reports` | Listar encabezados; si no hay, crea uno vacío | `id`, `page`, `client_uuid` opc. | 200: `dataRecords` paginado `line1`, `line2`, `foot`, `image` | C | RS (**CI1**); OA schema `data` |
| POST | `/crud` | Crear encabezado (`tbPrefix=T063`) | Query `tbPrefix=T063`; body `records` como **objeto** JSON (no arreglo); en coral `tbPrefix` constante `T063`, nunca desde entrada de usuario; no exponer `PUT`/`DELETE` genéricos de `/crud` | 200: `payload` fila creada | I | RS:64-206, RS:208-215 (**no OA**, **CI4**) |
| PUT | `/settings/reports/{id}` | Actualizar HTML | Body `{ "records": "<json string>" }` con `line1`/`line2`/`foot` | 200: `{ "success": true }` | C | RS (**CI2**); OA `header_text`/`footer_text` |
| PUT | `/settings/reports/{id}/image` | Logo encabezado | `records` string con `imgdata` (Data URI) + `imgname` | 200: `success` | C | RS:307-427; OA plano (**CI17**) |
| DELETE | `/settings/reports/{id}` | Eliminar encabezado | `id` | 200: solo `message` (**sin** `success`, **CI7**) | O | RS, OA |

Extensiones de imagen admitidas en logo: `png`, `jpg`, `jpeg`, `gif`, `webp`, `svg`, `jfif`, `bmp`, `ico`; extensión fuera de lista se guarda como `png` (**O** RS:325). Errores CRUD genérico (`tbPrefix` inválido, tabla solo lectura, `RECEPTION_NOT_IN_PLAN` en `T005`): **RS:217-227**.

## Marca blanca de correo (`/settings/email-branding`)

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| GET | `/settings/email-branding` | Tres tipos con marca efectiva | `client_uuid` opc. (solo consulta en sub-cuenta) | 200: `dataRecords.data[]`, `inherited_by` | O | OA, EB |
| PUT | `/settings/email-branding/{type}` | Colores y textos (reemplazo total) | Token Casa de Software **sin** `?client_uuid=` de sub-cuenta; `type` = `INVOICE` \| `EVENT` \| `CUSTOM` (**OA** también `PDF`, **CI12**) | 200: `dataRecord` saneado | O | OA, EB:14-15 (**CI12**) |
| POST | `/settings/email-branding/{type}/logo` | Subir logo | Igual autenticación que PUT (Casa de Software, sin `client_uuid` sub-cuenta); `multipart/form-data` campo `logo` | 200: `logo_url`, `logo_asset_id` | O | OA, EB:14-15 |
| DELETE | `/settings/email-branding/{type}/logo` | Quitar logo propio | `type` | 200: logo plataforma | O | OA, EB |
| POST | `/settings/email-branding/{type}/preview` | Vista previa sin guardar | Body opc. textos | 200: `rendered`, `branding` | O | OA, EB |

Sub-cuenta: **403** en `PUT`, `POST`/`DELETE …/logo` y `POST …/preview` (**O** EB:15). Un solo logo de correo por empresa: subir en un tipo borra el de otros (**O** EB:400-404). Si la marca no se resuelve al enviar, el correo sale con diseño/logo de plataforma (**O** EB:50). `footer_text` con contenido elimina el pie de plataforma (acuse/rechazo, «no responda»); replicar los tres bloques recomendados en [payload.md](payload.md) (**O** EB:321-335). Tipos y variables: [payload.md](payload.md#variables-de-marca-por-tipo).

## Envío de correo (complemento)

Lo común con emisión (`send_email`, reenvío por `trackId`): [facturas/endpoints.md](../facturas/endpoints.md) y **facturas:C15** (`email` vs `email_to`).

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| POST | `/documents/sendmail/to` | Correo libre asíncrono + adjuntos | `email_to` (**O** OA, ES); `subject`, `title`, `message` opc. | 200: proceso iniciado | O | OA, ES |
| POST | `/documents/sendmail/{trackId}` | Reenvío documento validado | `trackId` CUFE/CUDE; body `email_to` (**ES**) u `email` (**OA**, **facturas:C15**) | 200: proceso iniciado | C | OA, ES, **facturas:C15** |

No usar rutas legadas de envío por id numérico de factura (**SI5**). Regenerar PDF: `POST /documents/pdf/{trackId}` (**O** OA, [facturas/endpoints.md](../facturas/endpoints.md)).

Marca aplicada: `CUSTOM` en `/sendmail/to`, `INVOICE` en `/sendmail/{trackId}` (**O** ES). Validación de destinatarios y supresión: ambos endpoints; corre **antes** de buscar el documento — un correo inválido da **400** aunque el `trackId` no exista (**O** ES:234-248). Cuota almacenamiento por **`attachments`** en `/sendmail/to`: **413** (**O** ES:148-149, OA).

Fuera de esta tabla: `POST /events/sendmail/{trackId}` (RADIAN), ver packs RADIAN.

## Registros de correo (`/email-logs`)

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| GET | `/email-logs` | Listar envíos empresa | `page` opc.; `limit` ignorado; **sin orden garantizado** — no usar la primera fila como «último envío» | 200: `dataRecords`, 20/página fija | C | EL:60-69 (**CI3**); OA `data[]` |
| GET | `/email-logs/{id}` | Detalle por id | `id` numérico | Doc: **500** siempre (**CI8**) | C | EL:135-137; OA declara 200 |
| GET | `/email-logs/document/{document_id}` | Correos de un documento | `document_id` = **id interno** del documento (respuesta de emisión o `GET /documents`), no número de factura ni CUFE; `type_document_id` **obligatorio**; `page`; `limit` default 15 | 200: más reciente primero; fechas `*_original` para ordenar | O | EL:50, 152-155; OA |

Estados `status`: `sent`, `delivered`, `bounced`, `complained` (**O** EL). Avisos de no entrega a cuenta maestra (`NOTIFICATIONEMAIL`): **O** EL:192-206; resumen diario rebotes/quejas **07:00** COT, no en sandbox (**O** EL:201-203); no sustituyen polling de logs.

## Membresías, consumo y límites (`/memberships/*`)

Rutas `/health/*` (sector salud) fuera de alcance.

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| GET | `/memberships/summary` | Plan, límite, consumido, cuotas | `client_uuid`, `search`, `page` opc. | 200: solo `data` (sin `success`); sin plan pagado puede ser 200 «SIN SUSCRIPCIÓN» (**CI13**) o 404 (**MH**) | C | MH, OA (**CI9**, **CI13**) |
| GET | `/memberships/recharges` | Plan vs recargas ciclo vigente | `client_uuid` opc. | 200: `plan_documents`, `base_documents`, `recharged_documents`, `recharges[]`, etc.; sin suscripción → **404** `No tienes una suscripción activa` | O | MH:223-307, OA |
| POST | `/memberships/quotas` | Asignar/reemplazar cuota cliente | Token Casa de Software; body snake_case | 201: `quota` | O | OA, MH |
| DELETE | `/memberships/quotas/{client}` | Quitar cuota (idempotente) | `client` = `client_uuid` (OA) o id obsoleto | 200: `consumption_mode` | O | OA, MH |
| GET | `/memberships/server-stats` | Storage + adjuntos + correos | `client_uuid` opc. | 200: `data.storage`, `attachments`, `emails` | O | MH:507-589 (**no OA**, **CI4**) |
| GET | `/memberships/server-stats/storage` | Almacenamiento + adjuntos | Igual | 200: campos `storage` + `attachments` anidado | O | MH (**no OA**, **CI4**) |
| GET | `/memberships/server-stats/emails` | Cuota correos del periodo | Igual | 200: `used`, `limit`, `remaining` | O | MH (**no OA**, **CI15**) |
| GET | `/memberships/server-stats/emails/resend-count/{documentId}` | Reenvíos usados/restantes | `documentId` interno | 200: `current_count`, `max_allowed`, `remaining` (`0`/`-1` = ilimitado) | O | MH:671-675 (**no OA**, **CI4**) |

Rutas `/memberships/analytics/*` aparecen solo en **PMv3**; ausentes de **OA** y **MH** (**CI14**): no usar.

`type` en summary: `developer` \| `client_quota` \| `client_shared` (**O** OA, MH). Plan FREE en cuenta principal incluye `daily_limit` (**O** MH). Crear clientes y stats: [empresa-configuracion/endpoints.md](../empresa-configuracion/endpoints.md).