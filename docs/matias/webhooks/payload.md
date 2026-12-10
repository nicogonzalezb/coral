# Payloads — webhooks (gestión y entrega)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

## Crear webhook (`POST /webhooks`)

| Campo | Tipo | Obligatorio | Reglas | Tag | Fuente |
|-------|------|-------------|--------|-----|--------|
| `name` | string | Sí | Máx. 100 caracteres (**WH**; **OA:3208** no define `maxLength`) | O | WH:238, OA:3208 |
| `url` | string (URI) | Sí | Máx. 500; producción: HTTPS, no local/privada, dominios captura bloqueados | O | WH:239-251 |
| `events` | string[] | Sí | Mínimo 1 (**WH**; **OA:3219** no define `minItems`); cada valor del catálogo | O | WH:240, OA:3219 |
| `headers` | object | No | Clave → string; no reservar nombres del sistema | O | WH:241-255 |
| `is_active` | boolean | No | Default `true` | O | WH:242, OA:3239 |

Headers reservados (no sobrescribir en `headers`): `Content-Type`, `X-Webhook-Signature`, `X-Webhook-Id`, `X-Webhook-Event`, `X-Webhook-Timestamp`, `User-Agent` (**O** WH:254).

### Respuesta create (201)

Incluye `secret` (`whsec_` + 40 caracteres), `id`, `events`, `created_at`, etc. (**O** WH:305-323). Consultar de nuevo en `GET /webhooks/{id}` si se pierde (**O** WH:325-327).

## Actualizar (`PUT /webhooks/{id}`)

Mismos campos que create, todos opcionales en el body. Parcial en `name`, `url`, `events`, `is_active`. **`headers`:** ausencia del campo en el JSON **elimina** headers personalizados (**O** WH:346-348, **CWH4**).

## Catálogo de eventos (18)

Suscripción a cualquier string fuera de esta tabla → HTTP 422 `Evento inválido: …` (**O** WH:101-107).

| Categoría | `value` | Descripción (resumen) | ¿Se emite hoy? | Tag | Fuente |
|-----------|---------|------------------------|----------------|-----|--------|
| Documentos | `document.created` | Creado en Matías | Sí | O | WH:79 |
| | `document.emitted` | Enviado a DIAN | Sí | O | WH:80 |
| | `document.accepted` | Aceptado por DIAN | Sí | O | WH:81, 685-691 |
| | `document.rejected` | Rechazado por DIAN | Sí | O | WH:82 |
| | `document.voided` | Anulado | Sí | O | WH:83 |
| Emails | `email.sent` | Enviado | Sí | O | WH:84 |
| | `email.delivered` | Entregado | Sí | O | WH:85 |
| | `email.bounced` | Rebotado | Sí | O | WH:86 |
| | `email.complaint` | Spam | Sí | O | WH:87 |
| | `email.opened` | Abierto | Sí | O | WH:88 |
| | `email.clicked` | Click en enlace | Sí | O | WH:89 |
| Lotes | `bulk.batch.completed` | Lote con todos los ítems en estado terminal (una sola entrega) | Sí | O | WH:90, RBW:6815 |
| Pagos *(reservado)* | `payment.approved` | Aprobado | No | O | WH:91-99 |
| | `payment.declined` | Rechazado | No | O | WH:92 |
| | `payment.pending` | En proceso | No | O | WH:93 |
| Cuotas / token *(reservado)* | `quota.limit_reached` | 80% cuota mensual | No | O | WH:94-95 |
| | `quota.limit_exceeded` | Cuota excedida | No | O | WH:95 |
| | `token.expiring_soon` | Token expira en 7 días | No | O | WH:96 |

`GET /webhooks/events` agrupa bajo `documents`, `emails`, `payments`, `memberships` (**O** WH:50-67, PMv3). La clave `memberships` lleva eventos `quota.*` y `token.*`, no `membership.*` (**CWH2**). `bulk.batch.completed` **no** aparece en ese GET pero sí es suscribible (**CWH3**, **O** WH:73).

## Sobre recibido en el receptor (`POST` a tu URL)

Estructura común (**O** WH:636-675):

| Campo | Tipo | Notas | Tag | Fuente |
|-------|------|-------|-----|--------|
| `id` | string | `evt_` + 24 caracteres; igual a `X-Webhook-Id`; **estable en reintentos** | O | WH:671-672 |
| `type` | string | Ej. `document.created`, `webhook.test` | O | WH:672 |
| `created_at` | string | ISO-8601 | O | WH:673 |
| `api_version` | string | Ej. `3.0` | O | WH:674 |
| `data` | object | Forma según prefijo de `type` | O | WH:675 |

### `data` para `document.*`

Aplica a **todos** los tipos de documento electrónico (factura, notas, documento soporte, nómina, etc.) (**O** QK:674). `object`: `shipping_history`; campos típicos: `id`, `uuid`, `type_document` (`id`, `code`, `name`), `operation_type`, `document_number`, `order_number`, `resolution`, `company`, `customer` (`name` es `Unknown` si falta), `legal_monetary_totals`, `invoice_date`, `status`, `is_valid`, `cufe`, `xml_file_name`, `qr_url`, `paths`, `created_at`, `updated_at` (**O** WH:679-683). `qr_url` apunta al CUFE/CUDE vigente del intento actual y es `null` sin datos JSON (**O** WH:683). **Tipos reales:** `data.created_at`/`data.updated_at` suelen ir como `dd-mm-YYYY hh:mm:ss am/pm` (no ISO); `status` e `is_valid` como enteros `0`/`1` (no booleanos); montos como **string** decimal (p. ej. `payable_amount`) para `rust_decimal`; otras fechas en RFC 3339 con offset (`-05:00`) o UTC con microsegundos (`.000000Z`) (**O** WH:642, 655-664, 440, 505). Vincular en coral por identidad estable del proveedor (`uuid`, `cufe`); coincidencia de cliente, fecha o total es solo pista (**I** coral). Si el documento ya no existe: `error`: `Document not found` (**O** WH:693-697).

### `data` para `email.*`

`object`: `email_log`; campos: `id`, `message_id`, `document` (`id`, `type`, `number`, `uuid`), `recipient`, `status`, `delivered_at`, `bounced_at`, `opened_at`, `clicked_at`, `bounce_type`, `opens_count`, `clicks_count` (**O** WH:702-716). Si no hay registro: `id` `null`, `error`: `Email log not found` (**O** WH:719).

### `data` para `bulk.batch.completed`

`object`: `document_batch`; `batch_id` (UUID), `status` (`COMPLETED` \| `PARTIAL` \| `FAILED` en **RBW:6886**; ejemplo **WH** en minúsculas — **CWH12**), `total_items`, `succeeded`, `failed`, `finished_at` (**O** WH:721-732, RBW:6826). `succeeded` = ítems `SUCCESS`; `failed` = `FAILED` + `REJECTED_BY_DIAN` + `POSSIBLY_SENT`; `CANCELLED` no suma en ninguno (`succeeded + failed` puede ser &lt; `total_items`) (**O** RBW:6506, 6836). Sin detalle por documento: `GET /bulk/documents/{batch_id}` (**O** RBW:6837); el lote expira a los **7 días** (luego **404**) — persistir `document_uuid` antes de la purga (**O** RBW:6937, 6940).

### `data` para `webhook.test`

`message`, `webhook_id`, `timestamp` (**O** WH:412-418). Texto legacy «APIDIAN» en `message` — no hardcodear (**CWH10**).

### Headers HTTP en la entrega

| Header | Contenido | Tag | Fuente |
|--------|-----------|-----|--------|
| `Content-Type` | `application/json` | O | WH:742 |
| `X-Webhook-Signature` | HMAC-SHA256 del cuerpo crudo, hex sin prefijo; **recalculada** en cada reintento | O | WH:743, 752, 755-761 |
| `X-Webhook-Id` | Mismo que `id` del JSON | O | WH:744 |
| `X-Webhook-Event` | Mismo que `type` | O | WH:745 |
| `X-Webhook-Timestamp` | Epoch segundos; **recalculado** en cada reintento | O | WH:746, 752 |
| `User-Agent` | `APIDIAN-Webhooks/3.0` (literal en docs) | O | WH:747 |
| `X-Webhook-Retry-Count` | 1–6; solo en reintentos | O | WH:748, 843 |

Headers personalizados del webhook se fusionan con los anteriores (**O** WH:751). Los nombres de header no distinguen mayúsculas (**O** WH:753). La firma **no** incluye timestamp; anti-replay por deduplicar `id` (**O** WH:819-820).

## Firma HMAC (verificación)

1. Leer el body **crudo** (bytes exactos del POST). **No** parsear y volver a serializar (`JSON.stringify` / `json_encode` alteran bytes y rompen la firma) (**O** WH:759).
2. `expected = HMAC-SHA256(secret, raw_body)` en hexadecimal (**O** WH:757-758; ejemplos `.digest('hex')` en **WH:778**).
3. Comparar con `X-Webhook-Signature` en **tiempo constante** (**O** WH:761).

Pseudocódigo (receptor, sin secretos en código fuente):

```
raw = leer_cuerpo_crudo(request)
sig = cabecera(request, "X-Webhook-Signature")
if not timing_safe_equal(hmac_sha256_hex(WEBHOOK_SECRET, raw), sig):
    responder 401
evento = json_parse(raw)
persistir_inbox_durable(evento.id, raw)
responder 200 rápido
procesar_async(evento.id)
```

Detalle Node/PHP en **WH:763-817**.

## Objetos auxiliares en respuestas API

### `stats` (listado y detalle)

**WH:** `total`, `delivered`, `failed`, `pending`, `retrying` (`total` = suma de los cuatro estados) (**O** WH:166). **PMv3** (listado/detalle): a menudo solo `total`, `delivered`, `failed`, `pending` (sin `retrying`) — tratar `retrying` como opcional (default `0`) (**CWH1**). **OA** schema `WebhookStats`: `total_deliveries`, `successful`, … (**CWH1**).

### Entrega en historial (`WebhookDelivery`)

Ver [endpoints.md](endpoints.md). `status`: `pending` \| `retrying` \| `delivered` \| `failed` (**O** WH:522, OA enum).

### Regenerar secret

**WH:** `dataRecords.data.secret`. **OA:4179-4182:** `dataRecords.data` tipo **string**. **PMv3:** `data` string directo con el secret (**CWH5**). Tratar ambas formas en el cliente.

### Integración coral (sobre entrante)

Ruta entrante prevista: `POST /webhooks/matias` (sin JWT; solo HMAC). Inbox: `company_id`, `event`, `payload` (`jsonb`), `signature_valid`, `received_at`, `processed_at` (**I** coral). Validar esquema por proveedor antes de efectos de negocio; versionar eventos internos derivados del webhook y permitir reentrega interna desde el inbox (**I** coral).

---

## Ejemplos

### Crear webhook

```json
{
  "name": "Receptor coral sandbox",
  "url": "https://receptor.example.com/webhooks/matias",
  "events": ["document.created", "document.accepted", "bulk.batch.completed"],
  "headers": { "X-Custom-Header": "valor" },
  "is_active": true
}
```

### Respuesta create (fragmento)

```json
{
  "success": true,
  "message": "Webhook creado exitosamente",
  "dataRecords": {
    "data": {
      "id": 1,
      "name": "Receptor coral sandbox",
      "url": "https://receptor.example.com/webhooks/matias",
      "secret": "whsec_PLACEHOLDER_40_CHARS_ABCDEF0123456789ABC",
      "events": ["document.created", "document.accepted", "bulk.batch.completed"],
      "is_active": true,
      "created_at": "2026-02-01T10:00:00-05:00"
    }
  }
}
```

### Sobre `document.created` (recibido en tu URL)

```json
{
  "id": "evt_PLACEHOLDER24CHARSabcdef",
  "type": "document.created",
  "created_at": "2026-02-06T16:45:00-05:00",
  "api_version": "3.0",
  "data": {
    "object": "shipping_history",
    "id": 12345,
    "uuid": "a1b2c3d4-e5f6-4789-a012-3456789abcde",
    "type_document": { "id": 7, "code": "01", "name": "Factura electrónica de venta" },
    "operation_type": { "id": 1, "code": "10", "name": "Estándar" },
    "document_number": "PREF990000001",
    "order_number": "PED-1001",
    "resolution": { "prefix": "PREF", "resolution_number": "RESOLUCION_SANDBOX" },
    "company": { "name": "Emisor ejemplo", "dni": "900000001", "email": "emisor@example.com" },
    "customer": { "name": "Cliente ejemplo", "dni": "900000002", "email": "cliente@example.com" },
    "legal_monetary_totals": { "payable_amount": "1190000.00" },
    "invoice_date": "2026-02-06T00:00:00.000000Z",
    "status": 1,
    "is_valid": 1,
    "cufe": "CUFE_EJEMPLO",
    "xml_file_name": "fv.xml",
    "qr_url": "https://catalogo-vpfe.dian.gov.co/document/searchqr?documentkey=CUFE_EJEMPLO",
    "paths": { "pdf": "...", "xml": "...", "zip": "...", "qr": "..." },
    "created_at": "06-02-2026 04:45:00 pm",
    "updated_at": "06-02-2026 04:45:05 pm"
  }
}
```