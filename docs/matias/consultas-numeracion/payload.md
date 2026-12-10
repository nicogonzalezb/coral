# Payloads — consultas, respuestas y autoincremento

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

## `GET /documents` — query

| Parámetro | Obligatorio | Descripción | Tag | Fuente |
|-----------|-------------|-------------|-----|--------|
| `page` | No | Página (**OA**, default 1) | O | OA |
| `per_page` | No | Tamaño página (**OA**, default 15); sin params, sandbox devolvió `per_page: 20` en `dataRecords` (**SQ6**) | C | OA, OV (**CQ1**, **SQ6**) |
| `limit` | No | Registros (**QS**, default 20, máx. 50) | C | QS:49 (**CQ1**) |
| `start_date`, `end_date` | No | `YYYY-MM-DD` | O | QS, OA |
| `order_number` | No | Orden interna | C | QS (**CQ1**) |
| `query` | No | Texto libre | C | QS (**CQ1**) |
| `number` | No | **QS:** consecutivo sin aclarar prefijo; **PMv3:** «con prefijo» (ej. `TX10007634`). **GET /status** exige prefijo (**OA:2934**) | C | QS:45, PMv3 (**CQ1**) |
| `prefix` | No | Prefijo resolución | C | QS (**CQ1**) |
| `resolution` | No | Número resolución DIAN | C | QS (**CQ1**) |
| `document_type` | No | `type_document_id` | C | QS (**CQ1**) |
| `document_key` | No | CUFE/CUDE | C | QS (**CQ1**) |
| `document_status` | No | `-1` \| `0` \| `1` (ver QS) | C | QS:54 (**CQ1**) |
| `client_uuid` | No | Multi-tenant | O | QS, OA |

## `GET /documents/{uuid}` — respuesta

| Modo | Campos clave | Tag | Fuente |
|------|--------------|-----|--------|
| Uuid **envío** | En **QS:** `dataRecord` con `id`, `uuid`, `document_number`, `type_document_id`, `XmlDocumentKey`, `is_valid` (0/1), fechas, `jsonData` | O | QS:291 |
| Uuid **body** | `shipping_history_uuid`, `document_uuid`, `shipping_history{…}` | O | QS:313 |
| Sobre **OA** | `success` + `data` (objeto), no solo `dataRecord` (**CQ2**) | C | OA:8930 (**CQ2**) |
| No existe | `dataRecord: null`, HTTP **200** (**QS**) u HTTP **404** (**OA**) | C | **CQ2**, **facturas:C3** |
| Mal formado | HTTP **400** `El UUID proporcionado no es válido.` | O | QS:343 |

`id` numérico alimenta `DELETE /documents/{id}`.

### Ejemplo — envío encontrado

```json
{
  "success": true,
  "dataRecord": {
    "id": 1024,
    "uuid": "a1b2c3d4-e5f6-4789-a012-3456789abcde",
    "document_number": "PREF836",
    "type_document_id": 7,
    "XmlDocumentKey": "CUFE_EJEMPLO",
    "is_valid": 1,
    "invoice_date": "14-02-2025"
  }
}
```

### Ejemplo — anti-duplicados

```json
{
  "success": true,
  "dataRecord": {
    "shipping_history_uuid": "a1b2c3d4-e5f6-4789-a012-3456789abcde",
    "document_uuid": "f47ac10b-58cc-4372-a567-0e02b2c3d479",
    "shipping_history": {
      "uuid": "a1b2c3d4-e5f6-4789-a012-3456789abcde",
      "document_number": "PREF836",
      "is_valid": 0
    }
  }
}
```

## `GET /status` — respuesta

| Campo | Tipo / notas | Tag | Fuente |
|-------|----------------|-----|--------|
| `document.uuid` | Uuid envío | O | QS:765 |
| `document.document_number` | Con prefijo | O | QS |
| `document.document_key` | CUFE/CUDE vigente | O | QS |
| `document.is_valid` | Boolean; solo `true` si DIAN validó | O | QS:788 |
| `document.validation_state` | Ver tabla abajo | O | QS:793 |
| `document.type_document_id` | Entero | O | QS |
| `document.qr.qrDian`, `document.qr.data` | URL DIAN y payload QR base64 | O | QS:775-777 |
| `document.qr.path`, `document.qr.url` | Suelen llegar `null` (**QS**); **PMv3** puede mostrarlos poblados | C | QS:789, OA:3053 |

### `validation_state` (extracto)

| Valor | Significado operativo | Tag | Fuente |
|-------|----------------------|-----|--------|
| `VALID` | Autorizado | O | QS:797 |
| `NOT_VALIDATED` | Sin validación | O | QS |
| `PENDING_REVALIDATION` | Tras 98 u otro pendiente | O | QS |
| `NOT_FOUND_OR_REJECTED` | DIAN no tiene o rechazó | O | QS |
| `PENDING_RESEND` | Cola reenvío | O | QS |
| `PENDING` | Pendiente envío DIAN | O | QS |
| `CERTIFICATE_EXPIRED` | No consultable (certificado) | O | QS |
| `UNKNOWN` | No reconocido | O | QS |

## `POST /status/document/{trackId}` — respuesta

| Campo | Notas | Tag | Fuente |
|-------|-------|-----|--------|
| `response` | Objeto DIAN plano (IsValid, StatusCode, XmlDocumentKey…) | O | QS:633 |
| `is_valid` | `1` solo si `IsValid` true, `StatusCode` 00 y clave coherente con `trackId` | O | QS:655 |
| `success` | Procesamiento HTTP API | O | QS |

En sandbox, no conciliar IVA ni marcas de tiempo solo con `jsonData.taxTotals`, `qrData` decodificado ni `IssueTime` del ApplicationResponse simulado (**SQ9**).

## Descargas

### `POST /documents/pdf/{trackId}`

| Campo | Descripción | Tag | Fuente |
|-------|-------------|-----|--------|
| `pdf.path` | Ruta interna | O | QS, OA |
| `pdf.url` | URL descarga | C | QS (**facturas:C16**) |
| `pdf.data` | Base64 | C | QS (**facturas:C16**) |
| `pdf.outputName` | Nombre sugerido | C | OA (**facturas:C16**) |

```json
{
  "message": "PDF generado correctamente.",
  "pdf": {
    "path": "1/ejemplo.pdf",
    "url": "https://sandbox-api.matias-api.com/pdf/1/ejemplo.pdf",
    "data": "JVBERi0xLjQKJeLjz9MK"
  }
}
```

`success` puede aparecer (**OA**, **PMv3**); el ejemplo **QS** no lo incluye.

### `POST /documents/sendmail/{trackId}` — body

| Campo | **ES** | **OA** schema | Tag | Fuente |
|-------|--------|---------------|-----|--------|
| Destinatarios | `email_to`: una o varias direcciones separadas por `,` o `;`, más de **10** caracteres en total, **sin espacios** (sanitizar antes de enviar) | `email` | C | ES:175, OA (**CQ7**, **facturas:C15**) |

```json
{
  "email_to": "correo@example.com"
}
```

## Autoincremento — body de POST

Igual al endpoint manual del tipo, con estas reglas (**O** AI:26):

| Campo | Autoincremento | Tag | Fuente |
|-------|----------------|-----|--------|
| `resolution_number` | Obligatorio | O | AI:30 |
| `prefix` | Obligatorio si la resolución tiene prefijo (**facturas:S2**, **SQ1**) | O / S | AI:31, DR |
| `document_number` | **Prohibido** (422) | O | AI:32 (**facturas:C18**) |
| `uuid` | Opcional anti-duplicados; la emisión no valida formato, pero `GET /documents/{uuid}` exige UUID válido (**BF**). En coral: siempre UUID v4 válido | O | AI:33, BF:127 |
| Resto | Igual manual (`lines`, `customer`, `type_document_id`, etc.) | O | AI:23 |

Matías **reserva** el siguiente consecutivo de forma atómica antes de procesar (**O** AI:20). Huecos y reutilización: [errores-y-reintentos.md](errores-y-reintentos.md).

### Ejemplo mínimo FEV autoincrement (ilustrativo; requiere al menos una línea en integración real)

```json
{
  "uuid": "f47ac10b-58cc-4372-a567-0e02b2c3d479",
  "type_document_id": 7,
  "resolution_number": "RESOLUCION_SANDBOX",
  "prefix": "PREF",
  "operation_type_id": 1,
  "customer": {
    "company_name": "CLIENTE EJEMPLO",
    "dni": "900000001",
    "email": "correo@example.com"
  },
  "lines": [],
  "legal_monetary_totals": {
    "line_extension_amount": "0.00",
    "tax_exclusive_amount": "0.00",
    "tax_inclusive_amount": "0.00",
    "payable_amount": "0.00"
  },
  "payments": [{ "payment_method_id": 1, "means_payment_id": 10, "value_paid": "0.00" }]
}
```

En integración real las líneas y totales deben cuadrar ([facturas/payload.md](../facturas/payload.md)); aquí solo se ilustra ausencia de `document_number`.

### Respuesta POST autoincrement (éxito DIAN)

Misma forma que emisión manual: `uuid` (envío), `XmlDocumentKey`, `response`, adjuntos opcionales (**O** AI:169). En sandbox autorizado puede faltar `warnings` y el `pdf` de manual llegar `null` mientras autoincremento trae `path`/`url`/`data` sin `outputName` (**SQ7**, **CQ14**).

## Autoincremento — PATCH body

| Campo | Regla | Tag | Fuente |
|-------|-------|-----|--------|
| Path `{uuid}` | Uuid del **envío** | O | AI:230 |
| Body | JSON corregido completo del tipo | O | AI:226 |
| `document_number` | No enviar en autoincremento original; PATCH no documenta añadirlo | N | AI |

## HTTP 400 — uuid ya usado en POST autoincrement

| Campo en `data` | Uso | Tag | Fuente |
|-----------------|-----|-----|--------|
| `shipping_history_uuid` | Path del PATCH | O | AI:79 |
| `document_uuid` | Uuid que reenviaste en body | O | AI:91 |
| `document_number`, `XmlDocumentKey`, `is_valid` | Estado del intento previo (`is_valid` booleano en **400**; entero 0/1 en `GET /documents/{uuid}`) | O | AI:87, QS:291 |

```json
{
  "success": false,
  "message": "El UUID proporcionado ya fue procesado como el documento PREF1001 y no se encuentra validado. Para corregirlo sin consumir un nuevo consecutivo use PATCH /api/ubl2.1/auto-increment/invoices/a1b2c3d4-e5f6-4789-a012-3456789abcde.",
  "data": {
    "shipping_history_uuid": "a1b2c3d4-e5f6-4789-a012-3456789abcde",
    "document_uuid": "f47ac10b-58cc-4372-a567-0e02b2c3d479",
    "document_number": "PREF1001",
    "is_valid": false,
    "XmlDocumentKey": "CUFE_EJEMPLO"
  }
}
```

## Conciliación manual vs autoincremento

| Fuente | Qué aporta | Tag | Fuente |
|--------|------------|-----|--------|
| Reserva atómica | Solo en `POST /auto-increment/*` | O | AI:20 |
| `GET /documents/last` | Último documento **válido** por `resolution`+`prefix` | O | QS:112 |
| `GET /numbering-range` | Producción (**DR**/**PMv3**): `ResponseDian`+`sync` **sin** `dataRecords` ni `current_number`. **QS** documenta `dataRecords.data[]` con `current_number` — no asumir ese esquema en prod (**CQ5**) | C | DR:158, QS:927 (**CQ5**) |
| Emisión manual | El integrador elige `document_number`; no pasa por reserva **AI**; en sandbox **2026-09-29** manual validado no avanzó contador y autoincremento chocó con **400** ya validado (**SQ4**) | S | AI:20, OV (**SQ4**, **CQ6**) |
| `GET /resolutions/{id}` | No usar como fuente del contador vivo: en sandbox `number` `null`, `next_consecutive` fijo y `initial_number` sin mover tras emitir (**SQ5**) | S | OV (**SQ5**, **CQ6**) |

**CQ6:** ninguna fuente oficial define sincronización manual↔autoincremento; evidencia **SQ4**/**SQ5**. Coral: antes de autoincrementar tras numeración manual, contrastar `GET /documents/last` (o listado) con el siguiente número esperado; no asumir sincronización automática.

## `GET /documents/consume`

| Parámetro | Obligatorio | Descripción | Tag | Fuente |
|-----------|-------------|-------------|-----|--------|
| `p_type` | No (default `1`) | Agrupación; ver tabla | O | QS:158 |
| `p_year` | No (default año actual) | Entero entre `2000` y año siguiente al actual | O | QS:159 |
| `_dni` / `p_dni` | Solo si `p_type=6` | NIT cliente sin DV: solo dígitos, máx. 15. Si se envía con `p_type` 1–4 debe ser válido | O | QS:160 |
| `client_uuid` | No | Multi-tenant | O | QS:161 |

### `p_type`

| `p_type` | Agrupación | Tag | Fuente |
|----------|------------|-----|--------|
| `1` | Mes y tipo (empresa + clientes) | O | QS:217 |
| `2` | Año | O | QS |
| `3` | Cliente por mes | O | QS |
| `4` | Cliente por año | O | QS |
| `6` | Un cliente (`_dni`) por mes y tipo | O | QS |
| `5` | **No aceptado** (422) | O | QS:158 |