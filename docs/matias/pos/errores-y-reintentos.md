# Errores, HTTP y reintento seguro — POS (20)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

## Regla de oro

Igual que FEV: ante timeout, **409**, **500** (`DOCUMENT_POSSIBLY_SENT`) o **503**, **no** cambiar `document_number` sin consultar estado. Tabla HTTP genérica, `DOCUMENT_IN_*`, `DIAN_STATUS_UNAVAILABLE`, warnings (`ALREADY_AUTHORIZED_OTHER_CONTENT`, `ALREADY_PROCESSED_NOT_CONFIRMED`, `ALREADY_AUTHORIZED_RECOVERED`, post-aceptación `PDF_NOT_GENERATED` / `EMAIL_NOT_SENT` / `ATTACHED_DOCUMENT_NOT_GENERATED`), idempotencia por `uuid` y autoincremento: [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md) (**O** CE:626-645).

Rutas de consulta: `GET /documents/{uuid}`, `GET /status` con `prefix` y `number` separados y `type_document_id` si comparte numeración con FEV (**O** QS:753-756, AG:81; contraste ejemplo **QS:742** en **CP15**), `POST /status/document/{trackId}` con **CUDE** si ya existe (**O** QS).

`uuid` en body: recomendado UUID v4 (**O** AG, SK). En `POST /auto-increment/pos-documents`, `uuid` duplicado → HTTP **400** según estado (**O** AI:67-72): validado → no reenviar; sin respuesta DIAN → consultar; **procesado y no validado** → `PATCH` con `data.shipping_history_uuid` (**O** AI:71, AI:91); sin envío asociado → no reenviar por `POST`.

---

## Diferencias respecto a facturas (respuesta)

| Tema | POS 20 | Tag | Fuente |
|------|--------|-----|--------|
| Clave fiscal | **CUDE** en `XmlDocumentKey` | O | BF:225, GL:121 |
| Texto `StatusMessage` | Puede no distinguir POS de FEV en mensajes | N | RJ:179 (solo FEV) |
| Respuesta **200** sandbox | `pdf: null`, `send_to_queue: 0`, `warnings` ausente en esa respuesta; `qr.qrDian`; cabeceras rate limit; `ErrorMessage` como objeto con `string` vacío | S | **SP7**, OV **2026-09-17** |
| Habilitación software | Misma forma con `ZipKey` / `SendTestSetAsync` que FEV | O | IP:182-198 |
| Warnings regla 90 | Solo producción; sandbox no simula `ALREADY_*` | O | MV:125, **sandbox:SB2** |

Interpretación `IsValid` / `StatusCode` **98**: [facturas/README.md](../facturas/README.md#interpretación-de-la-respuesta-de-emisión).

---

## HTTP y códigos (emisión POS)

Aplican a `POST /invoice` con `type_document_id` **20** y a `POST`/`PATCH /auto-increment/pos-documents` (**O** IP:322-325, AI:246).

| Situación | Acción coral | Tag | Fuente |
|-----------|--------------|-----|--------|
| HTTP **422** | Validación JSON pre-DIAN; corregir; mismo `uuid` si la emisión falló antes de transmitir a la DIAN | O | BF:136, IP:433 |
| HTTP **400** | `send_to_queue: 1` (envío a cola no habilitado). Omitir el campo en JSON | O | IP:428 |
| HTTP **200**, `IsValid: "false"` | Rechazo DIAN; mismo `document_number` manual; `PATCH` en autoincremento | O | IP:154, AI |
| **409** `uuid` en otro documento | Consultar documento o nuevo `uuid` (manual); en autoincremento previo **400** | O | BF:134, AI |
| **409** `ALREADY_AUTHORIZED_OTHER_CONTENT` | Solo producción. Rechazo como HTTP **200** `IsValid: "false"` o HTTP **409** con ese `code`; no reenviar mismo número con otro contenido | O | IP:399, IP:431 |
| **409** `DOCUMENT_IN_TRANSMISSION` | Otra petición transmite el mismo documento; bloqueo hasta ~5 min. Consultar estado antes de reenviar | O | IP:429 |
| **409** `DOCUMENT_IN_VALIDATION` | Solo producción. Poll; mismo número | O | IP:430 |
| **503** `DIAN_STATUS_UNAVAILABLE` | Solo producción. Reintento tardío; mismo número | O | IP:434 |
| **500** `DOCUMENT_POSSIBLY_SENT` | Consultar estado antes de cualquier reenvío | O | IP:435, AG |
| **400** documento ya validado | No `PATCH` (`AI:244`) ni re-POST manual con otro contenido | O | AI:244, IP:427, **facturas:C2** |
| **404** autoincremento sin resolución/`prefix` | Ver resolución activa tipo **20** (**facturas:S2**, **SP1**) | O | AI:50 |
| **409** rango agotado en autoincremento | Nueva resolución DIAN | O | AI:59 |

**OA** en `pos-documents` solo declara **200** y omite **400**/**404**/**409**/**422**/**503**/**500** de **AI**/**IP**; **402** solo en `/invoice` (**OA:1517**) / **RJ:43** (**C** **CP5**).

### `PATCH /auto-increment/pos-documents/{uuid}`

| HTTP | Cuándo | Tag | Fuente |
|------|--------|-----|--------|
| **404** | `uuid` de envío inexistente | O | AI:235 |
| **400** | Ya validado ante DIAN | O | AI:244 |
| **409** / **503** / **500** | Igual que emisión | O | AI:246 |

`POST /documents/{uuid}/resend`: **400** en cola de procesamiento (**O** AI:340); emisión en cola (**O** RJ:295).

`{uuid}` path = `uuid` del envío devuelto en la emisión original, no el del body (**O** AI:230).

---

## Magic values sandbox (POS)

Cabecera `X-Sandbox-Force-Status` en `POST /invoice` y `POST /auto-increment/pos-documents`; valores POS en **MV:196**, **MV:209** (no todo el rango 196-209). **35** magic values globales (**sandbox:CB1** vs conteo 32). En producción la cabecera se descarta (**O** MV:280).

| Valor | Comportamiento | Código DIAN | Tag | Fuente |
|-------|----------------|-------------|-----|--------|
| `ERROR_POS_VENDOR_RUT` | Razón social emisor ≠ RUT | `FAJ43A` | O | MV:159 |
| `ERROR_POS_CUDE_INVALID` | CUDE no coincide (SHA-384) | `DEEAD01` | O | MV:160 |
| `ERROR_POS_RESOLUTION` | Resolución POS no autorizada/vencida | `NSBG01` | O | MV:161 |

Rechazo simulado POS CUDE: estructura `ERROR_POS_CUDE_INVALID` (**O** MV:240-256); HTTP **200** con `IsValid: "false"` en emisión (**O** IP:154), no afirmado en **MV:240**.

Magic de **notas** POS (`ERROR_POS_NOTE_*`): área [notas](../notas/errores-y-reintentos.md); no usar en emisión del documento **20**.

Errores transversales útiles en pruebas: `ERROR_500`, `ERROR_TIMEOUT` → **500** `DOCUMENT_POSSIBLY_SENT` (**O** MV:85-89). Sandbox **403** `NOT_AVAILABLE_IN_SANDBOX` en operaciones no habilitadas (**O** CE:758).

---

## Árbol de decisión — reintento seguro (POS 20)

```text
Emisión POST /invoice (type 20) o POST /auto-increment/pos-documents
│
├─ HTTP 422 → Corregir JSON (point_of_sale, software_manufacturer, totales). Mismo uuid si no transmitió.
├─ HTTP 402 → Límite plan; no reintentar a ciegas (OA).
├─ HTTP 409 uuid / DOCUMENT_IN_* / ALREADY_AUTHORIZED_OTHER_CONTENT → Consultar; no nuevo consecutivo salvo OTHER_CONTENT.
├─ HTTP 503 / 500 DOCUMENT_POSSIBLY_SENT → Poll documents/status; mismo número.
├─ HTTP 200 IsValid false → Corregir; mismo document_number manual; PATCH autoincrement con uuid envío.
└─ HTTP 200 IsValid true → Persistir CUDE; warnings no implican reenvío DIAN.
```

Autoincremento: solo si **400** = «procesado y no validado» → **PATCH** con `data.shipping_history_uuid` (**O** AI:71, AI:91).

---

## Anulación

POS autorizado: nota crédito POS **94** (total) vía [../notas/](../notas/README.md) (**notas:CN7**). `DELETE /documents` no sustituye anulación fiscal (**O** QS:352-417).