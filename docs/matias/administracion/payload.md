# Payload — administración

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Patrón `records` como **string JSON** anidado: igual que [empresa-configuracion/payload.md](../empresa-configuracion/payload.md) en rutas de configuración.

## Plantillas — asignación y edición

### `POST /company/templates/assign`

| Campo | Tipo | Obl. | Descripción | Tag | Fuente |
|-------|------|------|-------------|-----|--------|
| `template_uuid` | string (UUID) | Sí | De `GET …/available` | O | OA, CT |
| `is_default` | boolean | No | Default `false`; si `true`, única predeterminada | O | CT |
| `custom_config` | object | No | Config propia de la asignación | O | CT |

```json
{
  "template_uuid": "4b7a1c2e-5d3f-4e8a-9b0c-1d2e3f4a5b6c",
  "is_default": true
}
```

### `POST /company/templates/{id}/customize`

| Campo | Tipo | Obl. | Descripción | Tag | Fuente |
|-------|------|------|-------------|-----|--------|
| `blade_content` | string | Sí | Blade completo; sin límite de tamaño ni sandbox documentados (**N**); en coral solo operadores autorizados | N | CT:357-411 |
| `css_content` | string | No | Si se omite, CSS base del template | O | CT:379 |

### `additional_data` en emisión (solo PDF)

No va a la DIAN; solo afecta la representación gráfica (**O** CT:449-455, **BF**).

**`customer.extra_data`:** lista plana `{ "title", "value" }` obligatorios (máx. 60/500); no secciones ni alineación (**O** BF:1022-1034).

**`lines[].extra_data`:** columnas dinámicas en el PDF con `{ "title", "value", "align", "position" 1-7 }` (**O** BF:1280-1314); `title` idéntico entre líneas que comparten columna.

Solo la plantilla **Preprinted** imprime `additional_data`; Classic, Minimal y Modern lo validan pero no lo muestran (**O** CT:457-459, BF:1754-1756). En **Preprinted**, secciones «centro de costo» y «afiliado/del usuario» tienen sitio fijo: el `title` de campos en «del usuario»/«afiliado» se ignora; solo **3 primeros campos**; primera sección coincidente gana (**O** CT:461-476, BF:1760-1768). Campo titulado `Anticipos` también aparece en fila informativa de totales (**O** BF:1772).

Mezclar secciones y campos sueltos **no** se rechaza: el PDF decide por el **primer** elemento (lista plana vs secciones) y descarta el resto **sin aviso**; en lista plana el primer campo debe tener `value` no nulo (vale `""`) (**O** BF:1643-1648). Envío masivo recorta/omite en lugar de **422** (**O** BF:1746).

Límites (exceso → **422** en emisión estándar): máx. 10 elementos de primer nivel; 20 campos por sección; `section`/`title` alias; `align`/`order`; tipos y alineación con alias minúsculas (**O** CT:517-528, BF:1651-1721). Lista plana: `{ "title", "value" }`. Forma inválida `{ "sections": [...] }` → **422** (**O** CT:513-515).

### `report_header` en emisión

| Campo | Regla | Tag | Fuente |
|-------|-------|-----|--------|
| `uuid` | Requerido | O | BF:660 |
| `vars` | Requerido; cada `{ "name", "value" }` | O | BF:661-668 |
| `name` | Placeholder **sin** llaves `{}` | O | BF:667 |
| `value` | Texto o HTML insertado tal cual en plantilla | O | BF:668 |

En coral sanear/limitar `vars[].value` (riesgo HTML en PDF). Distinto del registro T063 en `/settings/reports` (**I**). Nombre histórico `report_header_template` (v3.8.0, **OV**).

## Encabezados de reporte

### Crear — `POST /crud?tbPrefix=T063`

Body:

```json
{
  "records": "{\"line1\":\"<p class=\\\"ql-align-center\\\">RAZON SOCIAL</p>\",\"line2\":\"<p>Direccion ejemplo</p>\",\"foot\":\"<p>correo@example.com</p>\"}"
}
```

| Campo dentro de `records` | Obl. | Tag | Fuente |
|---------------------------|------|-----|--------|
| `line1` | Sí | O | RS:185 |
| `line2` | No | O | RS |
| `foot` | No | O | RS |

### Actualizar — `PUT /settings/reports/{id}`

Mismo envoltorio `records` con subconjunto de campos (**O** RS:243-248); opcional `imgdata`+`imgname` en el mismo `records` (**O** RS:243). Logo dedicado: `PUT …/{id}/image` con `records` → `{ "imgdata": "data:image/png;base64,...", "imgname": "logo.png" }` (**O** RS:321-325). Sin saneamiento ni tope documentado en `line1`/`line2`/`foot` (**N**).

## Marca blanca — `type` y cuerpo

### `{type}` path

| Valor | Uso | Tag | Fuente |
|-------|-----|-----|--------|
| `INVOICE` | Emisión y `POST /documents/sendmail/{trackId}` | O | EB:26-31 |
| `EVENT` | Correos RADIAN | O | EB |
| `CUSTOM` | `POST /documents/sendmail/to` | O | EB |
| `PDF` | Firma/leyenda en PDF (**OA** solo) | C | OA (**CI12**); no documentado en **EB** |

Otro valor → **422** «Tipo de correo inválido…» (**O** EB:34; **OA** admite `PDF`, **CI12**).

### `PUT /settings/email-branding/{type}`

| Campo | Límite / regla | Tag | Fuente |
|-------|----------------|-----|--------|
| `properties.primary_color` | `#RRGGBB` o `null`; colores también en raíz con precedencia de `properties` | O | EB:186-193 |
| `properties.secondary_color` | Igual | O | EB |
| `properties.border_color` | Igual | O | EB |
| `properties.pdf_signature_text` | Leyenda software emisor en PDF, máx. 255 (**OA**) | C | OA (**CI12**); no en **EB** |
| `properties.hide_pdf_signature` | Ocultar firma emisor en PDF (**OA**) | C | OA (**CI12**); no en **EB** |
| `greeting_text` | HTML, máx. 2000 caracteres | O | EB |
| `body_text` | HTML, máx. 10000 | O | EB |
| `footer_text` | HTML, máx. 4000; con contenido sustituye por completo el pie de plataforma (acuse/aceptación/rechazo con `{{issuer_email}}`, aviso «no responda», «Correo generado por…»); replicar esos tres bloques en el pie personalizado (**O** EB:321-335) | O | EB |
| `subject_template` | Máx. 255; solo `CUSTOM`; no aplica al envío real (**CI10**) | C | EB:190, 36-44 (**CI10**) |
| `is_active` | Default `true` si se omite en PUT | O | EB:173-174 |

Reemplazo **completo** en cada PUT: omitir un campo lo borra (**O** EB:172-174). En `INVOICE`, si se personaliza `greeting_text` o `body_text`, incluir manualmente `{{document_number}}` y `{{document_total}}` (**O** EB:318). Pie personalizado recomendado cuando se usa `footer_text`:

```html
<p>Para notificar acuse de recibo, aceptación o rechazo, escriba a {{issuer_email}}</p>
<p>Este correo es automático, por favor no responda a este mensaje.</p>
<p>Enviado por {{issuer_name}}</p>
```

El recuadro final del emisor (razón social, NIT, dirección, logo) no forma parte del pie y se mantiene (**O** EB:337).

**Saneamiento HTML:** etiquetas/estilos/`href` cerrados; esquemas `http`/`https`/`mailto`; HTML mal cerrado se repara; sin contenido visible → `""`; saltos → `<br />` (**O** EB:308-350). **Alcance por tipo:** `border_color` solo `INVOICE`; `secondary_color` solo con `footer_text`; en `EVENT`, «Documento Nº» y «Total» siempre se imprimen (**O** EB:308-316). **`POST …/preview`:** sanea como al guardar pero **no** valida longitudes, colores ni variables (**O** EB:519-524). **422:** tipo inválido, claves desconocidas en `properties`, `subject_template` en `INVOICE`/`EVENT`, logo faltante/dañado (**O** EB:34, 297, 301, 474-478).

### Variables de marca por tipo

Variables con `{{nombre}}`; variable ajena al tipo → **422** al guardar (**O** EB:355-356). En texto se admiten espacios dentro de las llaves; en `href`, no (**O** EB:382).

| Variable | `INVOICE` | `EVENT` | `CUSTOM` |
|----------|:---------:|:-------:|:--------:|
| `recipient_name` | ✅ | ✅ | ✅ |
| `recipient_tax_id`, `recipient_email` | ✅ | | |
| `issuer_name`, `issuer_trade_name`, `issuer_tax_id`, `issuer_address`, `issuer_phone`, `issuer_mobile`, `issuer_email`, `issuer_website` | ✅ | ✅ | ✅ |
| `issuer_tax_id_dv` | ✅ | ✅ | |
| `document_type`, `document_dian_url` | ✅ | | |
| `document_number`, `document_total` (`document_total` ya formateado; `document_dian_url` puede ir vacía) | ✅ | ✅ | |
| `event_name` | | ✅ | |
| `email_title` | | | ✅ |

`GET /settings/email-branding` devuelve la misma lista en `variables[]` por tipo (**O** EB:378).

### Logo — `POST …/{type}/logo`

| Campo | Regla | Tag | Fuente |
|-------|-------|-----|--------|
| `logo` (file) | PNG, JPEG o GIF; máx. **512 KB**; magic bytes; respuesta en `dataRecord` | O | EB:413, 472-478 |

## Envío de correo

### `POST /documents/sendmail/to`

| Campo | Default | Descripción | Tag | Fuente |
|-------|---------|-------------|-----|--------|
| `email_to` | — | Requerido; varias direcciones con `,` o `;`; total > 10 caracteres; espacios eliminados automáticamente | O | ES:47, 148, 175, 221 |
| `subject` | `Titulo del correo` | Asunto | O | ES |
| `title` | `Titulo del correo` | Título cuerpo | O | ES |
| `message` | `Mensaje del correo` | Cuerpo (marca `CUSTOM` parcial) | O | ES |
| `documents[]` | `[]` | `name`, `content` base64, `mime` | O | ES, OA |
| `attachments[]` | `[]` | Máx. 4 archivos, 2 MB c/u, 8 MB total; `filename` (req. ≤255), `content` (req.), `content_type` opc. ≤100; 9 MIME permitidos (**OA**) | O | ES:52, OA, BF:384-386 |

```json
{
  "email_to": "correo@example.com",
  "subject": "Documentos adjuntos",
  "title": "Envio de soporte",
  "message": "Adjunto archivo de referencia.",
  "documents": [
    {
      "name": "referencia.pdf",
      "content": "JVBERi0xLjQK",
      "mime": "application/pdf"
    }
  ]
}
```

### `POST /documents/sendmail/{trackId}`

| Campo | Regla | Tag | Fuente |
|-------|-------|-----|--------|
| `email_to` | Varios correos; en reenvío doc. **ES** exige sin espacios en la cadena | C | ES:175, **facturas:C15** |
| `email` | Alternativa en **OA** (un correo); contemplar ambas, probar en sandbox | C | OA, **facturas:C15** |

## Membresías

### `POST /memberships/quotas`

Body **snake_case** (camelCase ignorado → **422**) (**O** MH:342-344, OA):

```json
{
  "client_uuid": "1f3a0b11-b698-11f1-a6c7-d843ae899220",
  "assigned_documents": 500,
  "start_date": "2026-10-14",
  "end_date": "2027-10-13"
}
```

| Campo | Regla | Tag | Fuente |
|-------|-------|-----|--------|
| `client_uuid` | Requerido (body o query); receptor; Casa de Software = token; `client_company_id` obsoleto; acepta cliente `is_active=0` | O | MH:319-366 |
| `assigned_documents` | Entero ≥ 0; upsert reemplaza cuota; bolsa finita ≤ `min(bolsa−asignado solapado, bolsa−consumido)` | O | MH:365-368 |
| `start_date` / `end_date` | `YYYY-MM-DD`; fin ≥ inicio | O | MH, OA |

### `GET /memberships/summary` — campos `data`

| Campo | Significado | Tag | Fuente |
|-------|-------------|-----|--------|
| `type` | `developer` \| `client_quota` \| `client_shared` | O | MH, OA |
| `plan_name` | Nombre del plan (puede ser «SIN SUSCRIPCIÓN», **CI13**) | O | MH:47 |
| `is_unlimited` | Plan sin límite de documentos | O | MH:48 |
| `valid_until` | Vencimiento `YYYY-MM-DD` | O | MH:49 |
| `limit` / `consumed` | Documentos del plan o cuota | O | MH |
| `daily_limit` | Solo FREE cuenta principal: `limit`, `consumed`, `remaining`, `next_reset` (ISO 8601 inicio día siguiente) | O | MH:135-140 |
| `assigned_quotas` | Solo `developer`; paginado 15 | O | MH |

Consumo cobrado: validación DIAN en emisión (`response.IsValid == "true"`) y aceptación DIAN de eventos RADIAN (**O** MH:60-61). **No** consumen: rechazados o pendientes; `ALREADY_AUTHORIZED_RECOVERED`; validación tardía vía `POST /status/document/{trackId}` o revalidación automática (**O** MH:62-66).

### `GET /memberships/recharges`

Respuesta en raíz con `success: true` (sin envoltorio `data`). `base_documents + recharged_documents = total_documents`. Se consumen primero documentos del plan (**O** MH:227). `expiry_warning` solo si `remaining_days < 30` y `unused_recharged_documents > 0` (**O** MH:230). `TRANSFERRED`: `documents` es cantidad **original** recargada; sobrantes ya en `base_documents` — no sumar todos `recharges[].documents` (**O** MH:241, 248-250).

### Registros `/email-logs*`

Campos clave: `status`, `status_translated`, `bounce_type`, `bounce_subtype`, `opens`, `clicks`, `message_id`; fechas `dd/mm/YYYY hh:mm:ss AM/PM` y variantes `*_original` `YYYY-MM-DD HH:MM:SS` (**O** EL:33-50). Webhook de queja: `email.complaint` (no `complained` del log) (**O** WH:87).

### Estadísticas `server-stats`

Objeto no calculable → `{"error": "..."}` sin afectar el resto (**O** MH:552). `storage.limit_gb == 0` → sin límite (**O** MH:521). `attachments.limit_gb` es `number | null` (`null` si `is_shared` / `status: shared_with_custody`) (**O** MH:535-539). En `emails`, `limit` **`0`** = sin límite y `remaining` **`-1`** = ilimitado (**O** MH:546-547). Casa de Software: uso agregado propio + sub-cuentas en `storage`/`emails`; `attachments` solo empresa consultada (**O** MH:505).

**`storage`** (y **`attachments`** cuando aplica):

| Campo | Significado | Tag | Fuente |
|-------|-------------|-----|--------|
| `used_gb` / `limit_gb` / `usage_percent` | Uso y tope del plan | O | MH:518-526 |
| `status` | `unlimited`, `normal`, `warning` (≥70 %), `critical` (≥90 %), `exceeded` (≥100 %), `no_subscription`; en adjuntos también `shared_with_custody` | O | MH:526, 539 (**no OA**, **CI4**) |

**`emails`** (periodo según **MH**, suscripción activa; **PK** cita año calendario, **CI15**):

| Campo | Significado | Tag | Fuente |
|-------|-------------|-----|--------|
| `used` / `limit` / `remaining` | Enviados, tope y restantes del periodo | C | MH:541-550, PK:685 (**CI15**) |
| `status` | `unlimited`, `normal`, `critical` (≥90 %), `exceeded`, `no_subscription` (sin `warning`) | O | MH:550 (**no OA**, **CI4**) |

**`GET …/emails/resend-count/{documentId}`**

| Campo | Significado | Tag | Fuente |
|-------|-------------|-----|--------|
| `current_count` / `max_allowed` / `remaining` | Envíos del documento; tope de reenvíos; restantes. `max_allowed` **`0`** y `remaining` **`-1`** = ilimitado | O | MH:671-675 (**no OA**, **CI4**) |