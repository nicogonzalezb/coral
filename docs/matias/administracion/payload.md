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
| `blade_content` | string | Sí | Blade completo | O | CT |
| `css_content` | string | No | Si se omite, CSS base del template | O | CT |

### `additional_data` en emisión (solo PDF)

No va a la DIAN; solo afecta la representación gráfica (**O** CT:449-455, **BF**). También existen `customer.extra_data` y `lines[].extra_data` (mismas reglas de impresión; ver [facturas/payload.md](../facturas/payload.md)).

Solo la plantilla **Preprinted** imprime `additional_data`; Classic, Minimal y Modern lo validan pero no lo muestran en el PDF (**O** CT:457-459). En **Preprinted**, secciones «centro de costo» y «afiliado/del usuario» tienen posición fija y solo los **3 primeros campos** por sección (**O** CT:461-476).

Límites: máx. 10 ítems en el arreglo raíz (10 secciones o 10 campos en lista plana); 20 campos por sección; `section` ≤ 120 caracteres; `title` obligatorio ≤ 60; `value` dato simple (no objeto ni arreglo) ≤ 500; tipos `TEXT`, `NUMBER`, `DATE`, `CURRENCY`; en `CURRENCY` valor numérico en crudo sin separadores de miles (**O** CT:502-528). Lista plana sin secciones: arreglo de `{ "title", "value" }` (**O** CT:502-511). Forma inválida `{ "sections": [...] }` → **422** «El campo sections requiere un título.» (**O** CT:513-515).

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

Mismo envoltorio `records` con subconjunto de campos (**O** RS:243-248). Logo: `PUT …/{id}/image` con `records` → `{ "imgdata": "data:image/png;base64,...", "imgname": "logo.png" }` (**O** RS:321-325).

## Marca blanca — `type` y cuerpo

### `{type}` path

| Valor | Uso | Tag | Fuente |
|-------|-----|-----|--------|
| `INVOICE` | Emisión y `POST /documents/sendmail/{trackId}` | O | EB:28-31 |
| `EVENT` | Correos RADIAN | O | EB |
| `CUSTOM` | `POST /documents/sendmail/to` | O | EB |
| `PDF` | Firma/leyenda en PDF (**OA** solo) | C | OA (**CI12**); no documentado en **EB** |

Otro valor → **422** «Tipo de correo inválido…» (**O** EB:34; **OA** admite `PDF`, **CI12**).

### `PUT /settings/email-branding/{type}`

| Campo | Límite / regla | Tag | Fuente |
|-------|----------------|-----|--------|
| `properties.primary_color` | `#RRGGBB` o `null` | O | EB:186-193 |
| `properties.secondary_color` | Igual | O | EB |
| `properties.border_color` | Igual | O | EB |
| `properties.pdf_signature_text` | Leyenda software emisor en PDF, máx. 255 (**OA**) | C | OA (**CI12**); no en **EB** |
| `properties.hide_pdf_signature` | Ocultar firma emisor en PDF (**OA**) | C | OA (**CI12**); no en **EB** |
| `greeting_text` | HTML, máx. 2000 caracteres | O | EB |
| `body_text` | HTML, máx. 10000 | O | EB |
| `footer_text` | HTML, máx. 4000; con contenido sustituye por completo el pie de plataforma (acuse/aceptación/rechazo con `{{issuer_email}}`, aviso «no responda», «Correo generado por…»); replicar esos tres bloques en el pie personalizado (**O** EB:321-335) | O | EB |
| `subject_template` | Máx. 255; solo `CUSTOM`; no aplica al envío real (**CI10**) | O | EB:190, 36-44 |
| `is_active` | Default `true` si se omite en PUT | O | EB:173-174 |

Reemplazo **completo** en cada PUT: omitir un campo lo borra (**O** EB:172-174). En `INVOICE`, si se personaliza `greeting_text` o `body_text`, incluir manualmente `{{document_number}}` y `{{document_total}}` (**O** EB:318). Pie personalizado recomendado cuando se usa `footer_text`:

```html
<p>Para notificar acuse de recibo, aceptación o rechazo, escriba a {{issuer_email}}</p>
<p>Este correo es automático, por favor no responda a este mensaje.</p>
<p>Enviado por {{issuer_name}}</p>
```

El recuadro final del emisor (razón social, NIT, dirección, logo) no forma parte del pie y se mantiene (**O** EB:337).

### Variables de marca por tipo

Variables con `{{nombre}}`; variable ajena al tipo → **422** al guardar (**O** EB:355-356). En texto se admiten espacios dentro de las llaves; en `href`, no (**O** EB:382).

| Variable | `INVOICE` | `EVENT` | `CUSTOM` |
|----------|:---------:|:-------:|:--------:|
| `recipient_name` | ✅ | ✅ | ✅ |
| `recipient_tax_id`, `recipient_email` | ✅ | | |
| `issuer_name`, `issuer_trade_name`, `issuer_tax_id`, `issuer_address`, `issuer_phone`, `issuer_mobile`, `issuer_email`, `issuer_website` | ✅ | ✅ | ✅ |
| `issuer_tax_id_dv` | ✅ | ✅ | |
| `document_type`, `document_dian_url` | ✅ | | |
| `document_number`, `document_total` | ✅ | ✅ | |
| `event_name` | | ✅ | |
| `email_title` | | | ✅ |

`GET /settings/email-branding` devuelve la misma lista en `variables[]` por tipo (**O** EB:378).

### Logo — `POST …/{type}/logo`

| Campo | Regla | Tag | Fuente |
|-------|-------|-----|--------|
| `logo` (file) | PNG, JPEG o GIF; máx. **512 KB**; magic bytes | O | EB:413-477 |

## Envío de correo

### `POST /documents/sendmail/to`

| Campo | Default | Descripción | Tag | Fuente |
|-------|---------|-------------|-----|--------|
| `email_to` | — | Varias direcciones con `,` o `;`; total > 10 caracteres | O | ES, OA |
| `subject` | `Titulo del correo` | Asunto | O | ES |
| `title` | `Titulo del correo` | Título cuerpo | O | ES |
| `message` | `Mensaje del correo` | Cuerpo (marca `CUSTOM` parcial) | O | ES |
| `documents[]` | `[]` | `name`, `content` base64, `mime` | O | ES, OA |
| `attachments[]` | `[]` | Máx. 4; como emisión (`filename`, `content`, `content_type`) | O | ES |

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
| `assigned_documents` | Entero ≥ 0; upsert reemplaza cuota | O | MH |
| `start_date` / `end_date` | `YYYY-MM-DD`; fin ≥ inicio | O | MH, OA |

### `GET /memberships/summary` — campos `data`

| Campo | Significado | Tag | Fuente |
|-------|-------------|-----|--------|
| `type` | `developer` \| `client_quota` \| `client_shared` | O | MH, OA |
| `plan_name` | Nombre del plan (puede ser «SIN SUSCRIPCIÓN», **CI13**) | O | MH:47 |
| `is_unlimited` | Plan sin límite de documentos | O | MH:48 |
| `valid_until` | Vencimiento `YYYY-MM-DD` | O | MH:49 |
| `limit` / `consumed` | Documentos del plan o cuota | O | MH |
| `daily_limit` | Solo FREE cuenta principal | O | MH |
| `assigned_quotas` | Solo `developer`; paginado 15 | O | MH |

Consumo cobrado: validación DIAN en emisión (`IsValid` true); no rechazados ni recuperados `ALREADY_AUTHORIZED_RECOVERED` (**O** MH:59-68).

### Estadísticas `server-stats`

Objeto no calculable → `{"error": "..."}` sin afectar el resto (**O** MH:552). En `storage` y `attachments`, `limit_*`/`limit_gb` **`0`** = sin límite; en `emails`, `limit` **`0`** = sin límite y `remaining` **`-1`** = ilimitado (**O** MH:521, 546-547). No interpretar esos valores como cupo agotado.

**`storage`** (y **`attachments`** cuando aplica):

| Campo | Significado | Tag | Fuente |
|-------|-------------|-----|--------|
| `used_gb` / `limit_gb` / `usage_percent` | Uso y tope del plan | O | MH:518-526 |
| `status` | `unlimited`, `normal`, `warning` (≥70 %), `critical` (≥90 %), `exceeded` (≥100 %), `no_subscription`; en adjuntos también `shared_with_custody` | O | MH:526, 539 (**no OA**, **CI4**) |

**`emails`** (periodo según **MH**, suscripción activa; **PK** cita año calendario, **CI15**):

| Campo | Significado | Tag | Fuente |
|-------|-------------|-----|--------|
| `used` / `limit` / `remaining` | Enviados, tope e restantes del periodo | C | MH:541-550, PK:685 (**no OA**) |
| `status` | `unlimited`, `normal`, `critical` (≥90 %), `exceeded`, `no_subscription` (sin `warning`) | O | MH:550 (**no OA**, **CI4**) |

**`GET …/emails/resend-count/{documentId}`**

| Campo | Significado | Tag | Fuente |
|-------|-------------|-----|--------|
| `current_count` / `max_allowed` / `remaining` | Envíos del documento; tope de reenvíos; restantes. `max_allowed` **`0`** y `remaining` **`-1`** = ilimitado | O | MH:671-675 (**no OA**, **CI4**) |