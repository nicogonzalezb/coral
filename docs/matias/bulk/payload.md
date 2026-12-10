# Payload — lotes bulk

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

## `POST /bulk/documents` — cuerpo del lote

| Campo | Tipo | Oblig. | Descripción | Tag | Fuente |
|-------|------|--------|-------------|-----|--------|
| `mode` | string | Sí | `auto-increment` \| `manual` | O | OA:302, BD:134 |
| `stop_on_error` | boolean | No | Default `false`; ver [README.md](README.md) | O | BD:135, OA:311 |
| `default_resolution_number` | string | No | Máx. 50; se inyecta en `payload.resolution_number` si falta | O | BD:136, OA:316 |
| `default_prefix` | string | No | Máx. 10; se inyecta en `payload.prefix` si falta | O | BD:137, OA:322 |
| `documents` | array | Sí | Mín. 1; máx. según plan y nunca > 200 | O | BD:67, BD:73, BD:138, OA:328, BE:59 |
| `documents[].kind` | string | Sí | Ver tabla kinds en [README.md](README.md) | O | OA:14550, BD:139 |
| `documents[].payload` | object | Sí | Body del endpoint unitario; solo se valida que sea objeto al admitir el lote | O | BD:141, OA:14560 |
| `documents[].uuid` | UUID | No | Anti-duplicados del documento; distinto dentro del lote; prioridad sobre `payload.uuid` | O | BD:141, OA:14564 |
| `documents[].client_reference` | string | No | Referencia interna, máx. 64 | O | BD:142, OA:14571 |
| `documents[].attachments` | array | No | Máx. 4; se copian a `payload.attachments` solo si el payload no trae adjuntos | O | BD:143, BE:64 |

### Reglas sobre `payload`

| Regla | Detalle | Tag | Fuente |
|-------|---------|-----|--------|
| Validación pre-DIAN | Error de datos → item `FAILED`, no `422` del lote (salvo reglas del propio lote) | O | BD:98 |
| Empresa emisora | Siempre la del token / `client_uuid` del POST; `companyId` o `client_uuid` **dentro** del payload se descartan | O | BD:100 |
| `payload.uuid` | Sustituido por el anti-duplicados del item (`documents[].uuid` → `payload.uuid` → `item_id`) | O | BD:101, OA:14565 |
| Campos del documento | Mismos que emisión unitaria según `kind`; ver [facturas/payload.md](../facturas/payload.md), [notas/payload.md](../notas/payload.md) | O | BD:96 |

### `documents[].attachments[]`

| Campo | Oblig. | Límite | Tag | Fuente |
|-------|--------|--------|-----|--------|
| `filename` | Sí | máx. 255 | O | BD:144, BE:64 |
| `content` | Sí | base64 | O | BD:145 |
| `content_type` | No | máx. 100 | O | BD:146 |

## `POST /bulk/documents` — respuesta 201

| Campo | Descripción | Tag | Fuente |
|-------|-------------|-----|--------|
| `success` | `true` | O | OA:350, BD:318 |
| `message` | Texto de aceptación | O | BE:122 |
| `batch_id` | UUID del lote (usar en GET) | O | BD:324, OA:354 |
| `status` | `PENDING` al crear; en replay, estado actual | O | BD:325 |
| `status_url` | Ruta relativa bajo `/api/ubl2.1/...` | O | OA:375 |
| `received` / `accepted` / `rejected` | Lote todo-o-nada: `rejected` siempre 0 si se acepta | O | BD:327 |
| `estimated_completion_seconds` | Estimación cola (~6 s/doc); `0` si lote ya terminó (replay) | O | BD:328, BD:1105 |
| `items[]` | `index`, `client_reference`, `item_id`, `status` (`QUEUED`) | O | OA:379, BD:329 |

## `GET /bulk/documents/{batchId}` — lote e items

Campos del lote (**O** OA parcial `BulkBatchResponse` + ejemplo **BD:349–423**): `uuid`, `batch_id`, `company_id`, `user_id`, `mode`, `stop_on_error`, `total_items`, `succeeded`, `failed`, `status`, `status_description`, `idempotency_key`, `received`, `finished_at`, `created_at`, `updated_at`, `success`, `items[]`.

### Item — campos comunes

| Campo | Descripción | Tag | Fuente |
|-------|-------------|-----|--------|
| `uuid` / `item_id` | Id del item (mismo valor) | O | BD:592 |
| `index` | Posición en `documents[]` desde 0 | O | BD:593 |
| `kind` / `kind_description` | Tipo | O | BD:594 |
| `client_reference` | Referencia enviada | O | BD:595 |
| `document_uuid` | **UUID del envío** Matías; guardar; ≠ `documents[].uuid` salvo casos sin envío | O | BD:596 |
| `shipping_history_id` | Id numérico interno | O | BD:597 |
| `status` / `status_description` | Ver [README.md](README.md) | O | BD:598 |
| `attempts` | Reintentos (hasta 3 en transitorios) | O | BD:599 |
| `error_code` / `error_message` | Si aplica; mensaje truncado 500 chars | O | BD:600 |
| `response` | **String** JSON resumen (no XML/PDF); ver abajo | O | BD:602, **CBK5** |
| `processed_at`, `created_at`, `updated_at` | UTC ISO 8601 | O | BD:601 |

### Item — por estado (adicional)

| Estado | Campos extra | Tag | Fuente |
|--------|--------------|-----|--------|
| `SUCCESS`, `REJECTED_BY_DIAN`, `POSSIBLY_SENT` | `document_number`, `cufe`, `track_id`, `dian_response`, `warnings` | O | BD:608 |
| `FAILED`, `REJECTED_BY_DIAN` | `error` `{code, message}` | O | BD:609 |
| `POSSIBLY_SENT` | `error`, `next_action`: `"CHECK_STATUS"` | O | BD:610 |

### Claves del JSON dentro de `response` (string)

| Clave | Significado | Tag | Fuente |
|-------|-------------|-----|--------|
| `uuid` | Mismo que `document_uuid` | O | BD:618 |
| `document_number` | Prefijo + consecutivo | O | BD:619 |
| `XmlDocumentKey` / `cufe` | CUFE/CUDE | O | BD:620 |
| `track_id` | Seguimiento DIAN (en habilitación, ZipKey) | O | BD:621 |
| `is_valid` | `true` aceptado, `false` rechazado, `null` sin resultado definitivo (también habilitación) | O | BD:622 |
| `dian_status_code` | StatusCode DIAN (`"00"`, `"99"`, …) | O | BD:624 |
| `dian_status` | `ACCEPTED`, `RECEIVED`, `REJECTED`, `POSSIBLY_SENT` | O | BD:625 |
| `errors`, `notifications`, `warnings` | Listas | O | BD:626 |
| `status_code` / `http_status` | HTTP entero de la emisión interna (no StatusCode DIAN; ver **CBK5**) | O | BD:623, BD:1126, OA:14754 |

### Decisión `dian_status` (resumen)

| Respuesta DIAN | Estado item | `dian_response.status` / `dian_status` en `response` | Tag | Fuente |
|----------------|-------------|--------------------------------------------------------|-----|--------|
| `IsValid=true`, StatusCode `00` | `SUCCESS` | `ACCEPTED` | O | BD:691 |
| Habilitación: sin `IsValid`, con ZipKey | `SUCCESS` | `RECEIVED` | O | BD:692 |
| `IsValid` presente y no válido | `REJECTED_BY_DIAN` | `REJECTED` | O | BD:693 |
| Sin resultado reconocible o error tras iniciar transmisión | `POSSIBLY_SENT` | `POSSIBLY_SENT` | O | BD:694 |

`response` es `null` si no hubo emisión procesada, fallo fuera de la emisión (resolución inexistente, `JOB_FAILED`, `STUCK`), si un transitorio (`408`/`429`/`5xx`) agotó 3 intentos, o registro antigeno grande (**O** BD:635). Si el item es `FAILED` por un **4xx** de la emisión (salvo `408`/`429`), `response` **no** es `null`: trae `errors`, `status_code`/`http_status` iguales a ese HTTP y `dian_status: null` (**O** BD:629). Ejemplo:

```json
"{\"uuid\":null,\"document_number\":null,\"XmlDocumentKey\":null,\"cufe\":null,\"track_id\":null,\"is_valid\":null,\"status_code\":422,\"dian_status_code\":null,\"dian_status\":null,\"errors\":[\"Mensaje del error devuelto por la emisión.\"],\"notifications\":[],\"warnings\":[],\"http_status\":422}"
```

### Warnings en item

| Código | Significado | Tag | Fuente |
|--------|-------------|-----|--------|
| `RECONCILED` | Conciliado con envío previo | O | BD:641 |
| `ATTACHMENTS_NOT_LINKED` | Emitido sin adjuntos vinculados | O | BD:642 |
| `PDF_NOT_GENERATED` | Sin PDF | O | BD:643 |
| `EMAIL_NOT_SENT` | Sin correo | O | BD:644 |
| `ATTACHED_DOCUMENT_NOT_GENERATED` | Sin AttachedDocument | O | BD:645 |
| `ALREADY_AUTHORIZED_RECOVERED` / `ALREADY_AUTHORIZED_OTHER_CONTENT` | Misma lógica que emisión unitaria | O | BD:646, **facturas** warnings |

## `GET /bulk/documents` — elemento de `data[]`

Mismos campos del lote **sin** `batch_id`, `status_description`, `items` (**O** BD:519). Identificador: `uuid`.

## Enumeraciones

| Ámbito | Valores |
|--------|---------|
| `mode` | `auto-increment`, `manual` |
| Lote `status` | `PENDING`, `PROCESSING`, `COMPLETED`, `PARTIAL`, `FAILED` |
| Item `status` | `QUEUED`, `PROCESSING`, `SUCCESS`, `FAILED`, `REJECTED_BY_DIAN`, `POSSIBLY_SENT`, `CANCELLED` |
| `kind` | `invoice`, `credit_note`, `debit_note`, `support_document`, `adjustment_note`, `pos_document` |

Fuente: **OA** enums en paths bulk; **BD** estados y reglas de conteo.

---

## Ejemplo 1 — Lote mínimo (auto-increment, una factura)

Genera un UUID v4 **nuevo por documento** en cada envío; no reutilices el de ejemplos oficiales (**O** BD:167, **CBK10**).

```json
{
  "mode": "auto-increment",
  "stop_on_error": false,
  "default_resolution_number": "RESOLUCION_SANDBOX",
  "default_prefix": "PREF",
  "documents": [
    {
      "kind": "invoice",
      "uuid": "<uuid-v4-generado-por-coral>",
      "client_reference": "LOTE-REF-001",
      "payload": {
        "type_document_id": 7,
        "operation_type_id": 1,
        "payments": [
          {
            "payment_method_id": 1,
            "means_payment_id": 10,
            "value_paid": "1190.00"
          }
        ],
        "customer": {
          "dni": "900000001",
          "company_name": "CLIENTE EJEMPLO SAS",
          "email": "correo@example.com"
        },
        "lines": [
          {
            "invoiced_quantity": "1",
            "quantity_units_id": "70",
            "line_extension_amount": "1000.00",
            "free_of_charge_indicator": false,
            "description": "Servicio ejemplo",
            "code": "SRV-001",
            "price_amount": "1000.00",
            "base_quantity": "1",
            "tax_totals": [
              {
                "tax_id": "1",
                "tax_amount": 190.0,
                "taxable_amount": 1000.0,
                "percent": 19
              }
            ]
          }
        ],
        "legal_monetary_totals": {
          "line_extension_amount": "1000.00",
          "tax_exclusive_amount": "1000.00",
          "tax_inclusive_amount": "1190.00",
          "payable_amount": "1190.00"
        }
      }
    }
  ]
}
```

## Ejemplo 2 — Respuesta 201 (recortada)

```json
{
  "message": "Lote aceptado para procesamiento asíncrono.",
  "batch_id": "a1b2c3d4-e5f6-4789-a012-3456789abcde",
  "status": "PENDING",
  "status_url": "/api/ubl2.1/bulk/documents/a1b2c3d4-e5f6-4789-a012-3456789abcde",
  "received": 1,
  "accepted": 1,
  "rejected": 0,
  "estimated_completion_seconds": 6,
  "items": [
    {
      "index": 0,
      "client_reference": "LOTE-REF-001",
      "item_id": "b2c3d4e5-f6a7-4890-b123-456789abcdef",
      "status": "QUEUED"
    }
  ],
  "success": true
}
```

## Ejemplo 3 — Item `SUCCESS` en GET lote (recortado)

```json
{
  "uuid": "b2c3d4e5-f6a7-4890-b123-456789abcdef",
  "index": 0,
  "kind": "invoice",
  "client_reference": "LOTE-REF-001",
  "document_uuid": "c3d4e5f6-a7b8-4901-c234-56789abcdef0",
  "status": "SUCCESS",
  "attempts": 1,
  "document_number": "PREF1001",
  "cufe": "CUFE_EJEMPLO",
  "dian_response": {
    "is_valid": true,
    "status_code": "00",
    "status": "ACCEPTED",
    "errors": [],
    "notifications": []
  },
  "warnings": []
}
```