# Endpoints — administración (plantillas, reportes, correo, membresías)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Rutas relativas a `https://sandbox-api.matias-api.com/api/ubl2.1` (sandbox) o `{{url}}` (producción). Prefijo `/api/ubl2.1` omitido como en la documentación Matías.

En `{id}` de **plantillas**, el valor es el **id de asignación** (`GET /company/templates`), no el `uuid` de la plantilla del catálogo (**O** CT:33-35).

## Plantillas gráficas (`/company/templates`)

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| GET | `/company/templates` | Listar asignaciones paginadas (15/página) | Auth; `page`, `client_uuid` opcionales (**page** solo CT, **CI6**) | 200: `dataRecords.data[]` con `template`, paths custom | C | OA, CT (**CI6**) |
| GET | `/company/templates/available` | Catálogo sistema no asignado | `page`, `client_uuid` opc. (**CI6**) | 200: plantillas con `uuid` para assign | C | OA, CT (**CI6**) |
| POST | `/company/templates/assign` | Asignar plantilla | `template_uuid`; `is_default`, `custom_config` opc.; `client_uuid` opc. | 201: `dataRecords.data` + `template` (**CT**); **OA** solo `success`+`message` | C | OA, CT |
| PUT | `/company/templates/{id}` | Actualizar asignación | Body parcial: `is_default`, `custom_config`, `is_active`; `client_uuid` opc. | 200: `dataRecords.data` | O | OA, CT |
| DELETE | `/company/templates/{id}` | Desasignar | `id` asignación; `client_uuid` opc. | 200: `message`, `success` | O | OA, CT |
| GET | `/company/templates/{id}/preview` | HTML/CSS de vista previa (22 líneas ejemplo) | `id` asignación; `client_uuid` opc. | 200: `html`, `css`, `is_custom` en raíz (**CI5**) | C | OA, CT (**CI5**) |
| POST | `/company/templates/{id}/clone-for-edit` | Abrir Blade/CSS para editor | `id` | 200: `blade_content`, `css_content`, `template_name` | C | CT (**403 FREE**, **CI16**); OA |
| POST | `/company/templates/{id}/customize` | Guardar personalización | `blade_content` req.; `css_content` opc. | 200: asignación actualizada | O | CT (**403 FREE**), OA |
| DELETE | `/company/templates/{id}/custom` | Quitar personalización | `id` | 200: paths custom `null` | O | CT, OA |

Asignación duplicada en `POST …/assign` → **400** `Este template ya está asignado a la empresa` (**O** CT:192).

Plan **FREE**: `clone-for-edit`, `customize`, `DELETE …/custom` → **403** `feature: custom_templates` (**O** CT:18-30). Preview y assign en todos los planes.

## Encabezados de reporte (`/settings/reports`)

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| GET | `/settings/reports` | Listar encabezados; si no hay, crea uno vacío | `id`, `page`, `client_uuid` opc. | 200: `dataRecords` paginado `line1`, `line2`, `foot`, `image` | C | RS (**CI1**); OA schema `data` |
| POST | `/crud` | Crear encabezado (`tbPrefix=T063`) | Query `tbPrefix=T063`, `client_uuid` opc.; body `{ "records": "<json string>" }` (**RS** admite arreglo; en coral objeto único y `tbPrefix=T063` constante; sin `PUT`/`DELETE` genéricos) | 200: `payload` fila creada | C | RS:64-206, RS:208-215 (**CI4**) |
| PUT | `/settings/reports/{id}` | Actualizar HTML y opc. logo | Body `{ "records": "<json string>" }` con `line1`/`line2`/`foot`; opc. `imgdata`+`imgname` (**RS:243**) | 200: `{ "success": true }` | C | RS (**CI2**); OA `header_text`/`footer_text` |
| PUT | `/settings/reports/{id}/image` | Logo encabezado | `records` string con `imgdata` (Data URI) + `imgname` | 200: `success` | C | RS:307-427; OA plano (**CI17**) |
| DELETE | `/settings/reports/{id}` | Eliminar encabezado | `id`; `client_uuid` opc. | 200: solo `message` (**sin** `success`, **CI7**) | C | RS, OA (**CI7**) |

Extensiones de imagen admitidas en logo: `png`, `jpg`, `jpeg`, `gif`, `webp`, `svg`, `jfif`, `bmp`, `ico`; extensión fuera de lista se guarda como `png` (**O** RS:325). `imgdata` toma Base64 tras la **primera coma** del Data URI (**O** RS:324). Sin límite de tamaño ni saneamiento documentados en HTML `records` ni SVG (**N**); en coral restringir tamaño, excluir `svg` y acotar Blade (`customize`). Errores CRUD genérico: **RS:215-227**.

## Marca blanca de correo (`/settings/email-branding`)

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| GET | `/settings/email-branding` | Tres tipos con marca efectiva | `client_uuid` opc. (solo consulta en sub-cuenta) | 200: `dataRecords.data[]`, `inherited_by`; **OA** puede traer `pdf_branding` (**CI12**) | C | OA, EB |
| PUT | `/settings/email-branding/{type}` | Colores y textos (reemplazo total) | Token Casa de Software **sin** `?client_uuid=` de sub-cuenta; `type` = `INVOICE` \| `EVENT` \| `CUSTOM` (**OA** también `PDF`, **CI12**) | 200: `dataRecord` saneado | C | OA, EB:14-15 (**CI12**, **CI19**) |
| POST | `/settings/email-branding/{type}/logo` | Subir logo | Igual autenticación que PUT; `multipart/form-data` campo `logo` | 200: `dataRecord.logo_url`, `logo_asset_id` (**DELETE** devuelve `logo_url` en raíz) | C | OA, EB:14-15 (**CI19**) |
| DELETE | `/settings/email-branding/{type}/logo` | Quitar logo propio | `type`; `client_uuid` opc. solo **GET** (**CI19**) | 200: `logo_url` en raíz | C | OA, EB (**CI19**) |
| POST | `/settings/email-branding/{type}/preview` | Vista previa sin guardar (sanea, **no valida**) | Body opc. textos | 200: `dataRecord.rendered`, `branding` | C | OA, EB (**CI19**) |

Sub-cuenta: **403** en `PUT`, `POST`/`DELETE …/logo` y `POST …/preview` (**O** EB:15). Un solo logo de correo por empresa: subir en un tipo borra el de otros (**O** EB:400-404). Si la marca no se resuelve al enviar, el correo sale con diseño/logo de plataforma (**O** EB:50). `footer_text` con contenido elimina el pie de plataforma (acuse/rechazo, «no responda»); replicar los tres bloques recomendados en [payload.md](payload.md) (**O** EB:321-335). Tipos y variables: [payload.md](payload.md#variables-de-marca-por-tipo).

## Envío de correo (complemento)

Lo común con emisión (`send_email`, reenvío por `trackId`): [facturas/endpoints.md](../facturas/endpoints.md) y **facturas:C15** (`email` vs `email_to`).

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| POST | `/documents/sendmail/to` | Correo libre asíncrono + adjuntos | `email_to` requerido (**ES**); `,` o `;`; `client_uuid` opc. | 200: proceso iniciado | C | ES (**CI13**); OA incompleto |
| POST | `/documents/sendmail/{trackId}` | Reenvío documento validado | `trackId` CUFE/CUDE; body `email_to` (**ES**) u `email` (**OA**, **facturas:C15**); `client_uuid` opc. | 200: proceso iniciado | C | OA, ES, **facturas:C15** |

No usar rutas legadas de envío por id numérico de factura (**SI5**). Regenerar PDF: `POST /documents/pdf/{trackId}` (**O** OA, [facturas/endpoints.md](../facturas/endpoints.md)).

Marca aplicada: `CUSTOM` en `/sendmail/to`, `INVOICE` en `/sendmail/{trackId}` (**O** ES). Validación de destinatarios y supresión: en **ambos** endpoints, **antes** de buscar el documento — **un solo** correo inválido o suprimido bloquea **todo** el envío con **400** (**O** ES:236, 245, 247); distinto de emisión con `send_email: 1`, donde fallos parciales no generan warning (**O** RJ:272). Cuota almacenamiento por **`attachments`** en `/sendmail/to`: **413** (**O** ES:149, OA).

Fuera de esta tabla: `POST /events/sendmail/{trackId}` (RADIAN), ver packs RADIAN.

## Registros de correo (`/email-logs`)

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| GET | `/email-logs` | Listar envíos empresa | `page` opc.; `limit` ignorado; `client_uuid` opc.; **sin orden garantizado** | 200: `dataRecords`, 20/página fija | C | EL:60-69 (**CI3**); OA `data[]` |
| GET | `/email-logs/{id}` | Detalle por id | `id` numérico; `client_uuid` opc. | Doc: **500** siempre (**CI8**) | C | EL:135-137; OA declara 200 |
| GET | `/email-logs/document/{document_id}` | Correos de un documento | `document_id` = id interno (vía `GET /documents/{uuid}` → `dataRecord.id` o `GET /documents` → `dataRecords.data[].id`; emisión solo devuelve `uuid`/`XmlDocumentKey`); `type_document_id` **obligatorio** (sin él, vacío sin error); `page`; `limit` default 15; `client_uuid` opc. | 200: `dataRecords`; más reciente primero; fechas `*_original` | C | EL:50, 152-155 (**CI3**); OA incompleto |

Estados `status`: `sent`, `delivered`, `bounced`, `complained` (**O** EL). Avisos de no entrega a cuenta maestra (`NOTIFICATIONEMAIL`): **O** EL:192-206; resumen diario rebotes/quejas y envíos bloqueados **07:00** COT, no en sandbox (**O** EL:203); no sustituyen polling de logs.

## Membresías, consumo y límites (`/memberships/*`)

Rutas `/health/*` (sector salud) fuera de alcance.

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| GET | `/memberships/summary` | Plan, límite, consumido, cuotas | `client_uuid`, `search`, `page` opc. | 200: solo `data` (sin `success`); sin plan pagado puede ser 200 «SIN SUSCRIPCIÓN» (**CI13**) o 404 (**MH**) | C | MH, OA (**CI9**, **CI13**) |
| GET | `/memberships/recharges` | Plan vs recargas ciclo vigente | `client_uuid` opc. (sub-cuenta: suscripción **propia**; sin ella → **404**; bolsa compartida sin `client_uuid`) | 200: campos en raíz + `success` | O | MH:217-287, OA |
| POST | `/memberships/quotas` | Asignar/reemplazar cuota cliente | Token Casa de Software; `client_uuid` body o query; body snake_case | 201: `quota` (fechas ISO UTC en **MH**; **OA** puede traer `consumed_documents`) | C | OA, MH |
| DELETE | `/memberships/quotas/{client}` | Quitar cuota (idempotente) | `client` = `client_uuid` (**MH:456, 469**) o id obsoleto | 200: `data.consumption_mode` | C | OA, MH (**CI11**) |
| GET | `/memberships/server-stats` | Storage + adjuntos + correos | `client_uuid` opc. | 200: `data.storage`, `attachments`, `emails`; Casa de Software suma uso propio + sub-cuentas en `storage`/`emails`; `attachments` solo empresa consultada (**MH:505**) | C | MH:505-589 (**CI4**) |
| GET | `/memberships/server-stats/storage` | Almacenamiento + adjuntos | `client_uuid` opc. | 200: campos `storage` + `attachments` anidado | C | MH (**CI4**) |
| GET | `/memberships/server-stats/emails` | Cuota correos del periodo | `client_uuid` opc. | 200: `used`, `limit`, `remaining` | C | MH (**CI15**) |
| GET | `/memberships/server-stats/emails/resend-count/{documentId}` | Reenvíos usados/restantes | `documentId` interno; `client_uuid` opc. | 200: `current_count`, `max_allowed`, `remaining` (`0`/`-1` = ilimitado) | C | MH:671-675 (**CI4**) |

Rutas `/memberships/analytics/*` aparecen solo en **PMv3**; ausentes de **OA** y **MH** (**CI14**): no usar.

`type` en summary: `developer` \| `client_quota` \| `client_shared` (**O** OA, MH). Plan FREE en cuenta principal incluye `daily_limit` (**O** MH). Crear clientes y stats: [empresa-configuracion/endpoints.md](../empresa-configuracion/endpoints.md).