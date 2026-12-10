# Errores, HTTP y reintento seguro — RADIAN / recepción

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

## Regla de oro (envío de eventos)

Ante **timeout**, **409** `El evento ya se está enviando.` o respuesta ambigua, **no** crear un segundo evento del mismo `code` en paralelo (**O** ER:732; **034** también **409** **ER:1094**). Antes de reintentar: eventos **`030`–`033`** → `GET /events/document-receptions/{documentId}` (`events[].document_status`) o `GET /events/status/{trackId}`; evento **`034` (emisor)** → solo `GET /events/status/{trackId}` (no aplica `document-receptions` del adquiriente). La consulta previa ante timeout es política operativa (**I**). `POST /events/send-bulk` documenta concurrencia como **`200`** con `results[].status = "already_exists"`, no **409** (**O** ER:1116, 1204).

Importación/encolado: usar `import_status` y `status_reason`; no reimportar en bucle si `409` «en proceso» (**O** ER:323-324).

Tabla HTTP genérica de emisión (`DOCUMENT_POSSIBLY_SENT`, `warnings ALREADY_*`, etc.): [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md). Muchos códigos **no** aplican a `/events/*` (**I**).

---

## `RECEPTION_NOT_IN_PLAN`

| HTTP | Cuerpo | Cuándo | Tag | Fuente |
|------|--------|--------|-----|--------|
| 403 | `success: false`, `message` legible, `error_code`: `RECEPTION_NOT_IN_PLAN` | Plan FREE, vencido o sin suscripción | O | ER:27-39 |
| 403 | Igual en descarga binaria | Leer JSON del cuerpo si pediste `arraybuffer` | O | ER:627-638 |

No confundir con `403` por `client_uuid` ajeno (**sin** `error_code`) (**O** ER:30). Sandbox: no aplica (**O** ER:32). Sustituye al antiguo `MAILBOX_NOT_IN_PLAN` (**O** ER:44-46).

---

## Envío individual `POST /events/send/{trackId}`

Cuerpo error habitual: `{"success": false, "message": "..."}`; `422` con `errors` por campo (**O** ER:737-753).

| HTTP | Mensaje / caso | Reintento | Tag | Fuente |
|------|----------------|-----------|-----|--------|
| 400 | `code` inválido; falta o inválido `claim_code` en `031`; tipo documento no permitido; documento contado/nota; evento ya `ACCEPTED`; sin persona/numeración | Corregir precondición; no reenviar aceptado | O | ER:741-749 |
| 403 | `RECEPTION_NOT_IN_PLAN` | Cambiar plan | O | ER:750 |
| 404 | `reception_person_uuid` inexistente | Sin efecto; corregir uuid | O | ER:751 |
| 409 | `El evento ya se está enviando.` | Esperar; si falla el otro proceso, reintentar | O | ER:752, OA:7971 |
| 422 | UUID persona inválido | Corregir body | O | ER:753 |

`claim_code` se **ignora** en `030`/`032`/`033` (**O** ER:719, 729). Catálogo fijo además de `GET /claim-concepts`: `01`–`04` (**O** ER:843-848). Descarga DIAN sin recepción previa valida NIT adquiriente (anti-IDOR) (**O** ER:729).

### Idempotencia por tipo de evento

| Situación | Comportamiento | Tag | Fuente |
|-----------|----------------|-----|--------|
| Ya existe evento mismo `code` | Reutiliza registro; reenvía si `PENDING`/`REJECTED`/`CANCELLED`/`UNKNOWN`; **no** reenvía `ACCEPTED` | O | ER:730 |
| Duplicado aceptado DIAN | `200` + `ToleratedDuplicate: true` en `data` | O | ER:728 |
| Cambio numeración vigente al reenviar | Puede cambiar `event_number` en detalle | O | ER:730 |
| `034` vía `/send` | `400`; usar tacit-acceptance | O | ER:717 |

---

## `POST /events/tacit-acceptance/{trackId}` (`034`)

| HTTP | Causa | Reintento | Tag | Fuente |
|------|-------|-----------|-----|--------|
| 200 | DIAN acepta; cobra consumo; devuelve `cude`, `zip_path`, `data` | — | O | ER:1094, OA |
| 400 | Precondición/regla DIAN; sin numeración o software FE | Corregir | O | ER:1094 |
| 403 | `RECEPTION_NOT_IN_PLAN` | Plan | O | ER:1094 |
| 404 | Factura inexistente para la empresa | — | O | ER:1094 |
| 409 | Envío paralelo del mismo evento | Esperar; consultar estado | O | ER:1094, OA:8109 |
| 422 | Payload inválido o rechazo DIAN (sin cobrar consumo) | Corregir | O | ER:1094, OA |

Requiere software FE (`type_id=1`) y plan con recepción; **no** exige persona de recepción (**O** ER:1055, 1094; OA:8101).

---

## `POST /events/send-bulk`

| HTTP | Causa | Tag | Fuente |
|------|-------|-----|--------|
| 400 | Sin persona o sin numeración (si hay algo que enviar) | O | ER:1215-1216 |
| 403 | `RECEPTION_NOT_IN_PLAN` | O | ER:1217 |
| 404 | Ningún `document_id` de la empresa; persona uuid ajena | O | ER:1218-1219 |
| 422 | `document_ids` vacío, >50, `code` ≠ `030`, ids no enteros, `reception_person_uuid` mal formado | O | ER:1220-1224 |

Ítems `queued` pasan a `PROCESSING` de inmediato: **no** cancelables con `/cancel` (**O** ER:1117, 1304). Resultado final: poll detalle recepción (**O** ER:1114).

Si al transmitir el plan ya no es válido: evento `REJECTED` con motivo plan; reenvío manual tras recuperar plan (**O** ER:1118).

---

## `POST /events/{id}/cancel`

Cancelar evento `PENDING` con **`POST /events/{id}/cancel`** (no existe `PATCH` en ER/OA) (**O** ER:1290). Solo `PENDING` → `CANCELLED` (**O** ER:1300-1303). Otros estados → `400`. Evento cancelado puede reenviarse con `/send` o `/send-bulk` (**O** ER:1305).

| HTTP | Causa | Tag | Fuente |
|------|-------|-----|--------|
| 404 | Evento inexistente o de otra empresa | O | ER:1376-1383 |
| 403 | `RECEPTION_NOT_IN_PLAN` | O | ER:1385-1393 |

---

## `POST /events/send/mail/{trackId}`

| HTTP | Causa | Tag | Fuente |
|------|-------|-----|--------|
| 400 | Más de **4** correos por evento | O | ER:1282 |
| 403 | `RECEPTION_NOT_IN_PLAN` | O | ER:1283 |
| 404 | Evento inexistente o de otra empresa | O | ER:1284 |

Sin body (no hay campo destinatario); el envío se **encola** aunque responda `200` (**O** ER:1234, 1245-1275). Path = **id numérico del evento**, no CUFE (**CR3**). Ruta `/events/sendmail/` de **ES**/**RBW** incorrecta (**CR13**).

---

## `DELETE /events/document-receptions/{id}`

| HTTP | Causa | Tag | Fuente |
|------|-------|-----|--------|
| 400 | Eventos `ACCEPTED` o `PROCESSING` | O | ER:1451 |
| 403 | `RECEPTION_NOT_IN_PLAN` | O | ER:1452 |
| 404 | Recepción inexistente o ajena | O | ER:1453 |

---

## Importación

| HTTP | Caso | Reintento | Tag | Fuente |
|------|------|-----------|-----|--------|
| 400 | Sin numeración/persona; CUFE ya importado completo (mensaje con motivo si aplica); Excel >500 filas | Corregir precondición | O | ER:233-235, 318-320 |
| 403 | `RECEPTION_NOT_IN_PLAN` | Cambiar plan | O | ER:236, 321 |
| 404 | `reception_person_uuid` inexistente o ajeno | Corregir uuid | O | ER:237, 322 |
| 409 | CUFE en proceso de importación | Esperar poll | O | ER:323 |
| 409 | CUFE ya importado omitido (p. ej. nota) con motivo en mensaje | No reimportar en bucle | O | ER:324 |
| 422 | Multipart (solo JSON base64), base64 inválido, archivo no Excel, >5MB, `RECEIVER_NIT_MISMATCH` | Corregir archivo/NIT | O | ER:138, 238-241 |
| 422 | `trackId` ausente, longitud 10–255, `reception_person_uuid` inválido | Corregir body | O | ER:325 |
| 429 | `RATE_LIMITED` (reception-heavy) | Respetar `Retry-After` | O | ER:242 |

Procesamiento async: plan perdido → `import_status` `FAILED` con motivo en `status_reason` (**O** ER:327).

### Excel: `reason_code` en `skipped_details`

| `reason_code` | Motivo | Tag | Fuente |
|---------------|--------|-----|--------|
| `GROUP_NOT_RECEIVED` | Fila fuera del grupo Recibido | O | ER:223 |
| `DUPLICATED_IN_FILE` | CUFE repetido en el archivo | O | ER:224 |
| `DOCUMENT_TYPE_NOT_ALLOWED` | Notas u otros tipos | O | ER:225 |
| `ALREADY_IMPORTED` | Ya registrado (varios motivos en `message`) | O | ER:226 |
| `USER_DELETED` | El usuario eliminó la recepción | O | ER:227 |

Campo `cash` en respuesta Excel: contado registrado sin DIAN; no cuenta en `queued` ni `skipped` (**O** ER:215).

Reimportar por CUFE un documento eliminado o fallido: se restaura y reencola (**O** ER:304-312, 1411-1413). La importación Excel **no** restaura eliminados por usuario (**O** ER:227).

---

## Buzón

Más de **10** documentos en un mismo correo: los que excedan el tope se **omiten** y ningún reintento los recupera (reenvío en otro correo) (**O** ER:1500). Un correo con **varias direcciones de buzón** de la plataforma solo se entrega a la **primera**; el resto no lo ve (**O** ER:1470). En correos con varios documentos, `document_reception` en bandeja enlaza solo el **primer** procesado; si alguno falla por cupo o error, el correo puede quedar `FAILED` aunque otros se hayan procesado (**O** ER:1498-1499). Suscripción de pago **cancelada**: correo `IGNORED`, no retenido ni recuperable por retry (**O** ER:1523, GL:111). `PROCESSED` puede traer `error_message` resumen (máx. 250 chars); no tratarlo como fallo (**O** ER:1502). `FAILED` por falta de numeración en automático: el documento **sí** queda en recepción (**O** ER:1517). `DELETE /document-receptions/{id}` borra también eventos pendientes/rechazados/cancelados de esa recepción (**O** ER:1408).

### `status` del correo y reintento

| `status` | Motivo (resumen) | ¿Reintentable? | Tag | Fuente |
|----------|------------------|----------------|-----|--------|
| `PROCESSED` | Generó su `document_reception` | No hace falta | O | ER:1508 |
| `PENDING` | En cola o procesándose | No (ya en proceso) | O | ER:1509 |
| `IGNORED` | Virus, sin buzón en plan, sin adjuntos válidos, NIT ajeno, tamaño, etc. | No (salvo fila siguiente) | O | ER:1510-1515 |
| `IGNORED` + `reason_code` `PLAN_EXPIRED` (`is_held`) | Plan venció; se procesa al renovar (≤30 días) o con retry | Sí | O | ER:1512, 1521-1525 |
| `FAILED` | Sin cupo, sin numeración eventos, error de procesamiento, etc. | Según motivo | O | ER:1516-1518 |
| `FAILED` + `reason_code` `S3_OBJECT_MISSING` | Correo ya no almacenado | No | O | ER:1519 |

Retenidos `PLAN_EXPIRED`: aviso como máximo **un correo al día por empresa** a Casa de Software o cuenta principal (**O** ER:1524).

### `POST /events/mailbox/{id}/retry`

Cuerpo error: `success: false`, `message`, `error_code` (el `404` no trae `error_code`) (**O** ER:1903).

| HTTP | `error_code` | Reintento | Tag | Fuente |
|------|--------------|-----------|-----|--------|
| 404 | — | Correo inexistente, ajeno o sin buzón | O | ER:1907 |
| 409 | `MAILBOX_ALREADY_PROCESSED` | No hace falta | O | ER:1908 |
| 409 | `MAILBOX_RETRY_IN_PROGRESS` | Esperar procesamiento en curso | O | ER:1909 |
| 409 | `MAILBOX_RETRY_NO_LOCATION` | Pedir reenvío al proveedor | O | ER:1910 |
| 409 | `MAILBOX_RETRY_EXPIRED` | Superó 30 días o ya no en almacenamiento | O | ER:1911 |
| 409 | `MAILBOX_RETRY_UNAVAILABLE` | Servidor sin ubicación de correos | O | ER:1912 |
| 422 | `MAILBOX_RETRY_NOT_RETRYABLE` | Correo `IGNORED` no recuperable; nuevo correo al proveedor | O | ER:1913 |
| 403 | `RECEPTION_NOT_IN_PLAN` | Plan | O | ER:1914 |

---

## `GET /events/status/{trackId}`

Wrapper `200`: `message`, `ResponseDian`, `success` (**O** ER:698-703). Esquema interno de `ResponseDian` en la doc oficial viene vacío (**N**).

| HTTP | Causa | Tag | Fuente |
|------|-------|-----|--------|
| 400 | Sin software FE `type_id=1` o certificado inválido | O | OA:8489-8490 |
| 403 | `RECEPTION_NOT_IN_PLAN` | O | OA:8493 |

---

## `/events/document-receptions/.../files` y `/download`

| HTTP | Causa | Tag | Fuente |
|------|-------|-----|--------|
| 404 | Recepción inexistente, archivo inexistente o id de archivo ajeno (tres mensajes distintos) | O | ER:570-577, 619-625 |

`GET .../export-zip/{exportId}` inexistente → `404` (**O** ER:661).

---

## `/events/reception-people*`

| HTTP | Casos (resumen) | Tag | Fuente |
|------|-----------------|-----|--------|
| 403 | `RECEPTION_NOT_IN_PLAN` | O | ER:2124-2127 |
| 404 | Persona inexistente o ajena | O | ER:2205-2214 |
| 409 | Eliminar default con otras personas; modo sin personas | O | ER:2271-2275, 2398-2403 |
| 422 | Campos prohibidos, validación, `send_events` inválido | O | ER:2128-2133, 2326-2333 |

---

## Rate limiting

| Límite | Rutas | Tag | Fuente |
|--------|-------|-----|--------|
| `reception-heavy` 20/min empresa | import-excel, import-bulk-keys, export-zip | O | ER:242, 331, 643 |
| Resto `/events/*` | **90 req/min** usuario o IP → `429` `{"message": "Too Many Attempts."}` sin `success`, `Retry-After` | O | RJ:48 (**CR12**) |

---

## Magic values sandbox

| Área | Comportamiento | Tag | Fuente |
|------|----------------|-----|--------|
| `/events/*` | **No** requiere `X-Sandbox-Force-Status`; simulación SOAP → `ACCEPTED` | O | MV:282, **SR1** |

No inventar magic values RADIAN en producción (**O** MV).

---

## Árbol de decisión — reintento envío evento

```text
POST /events/send/{trackId} (030–033)
│
├─ HTTP 400 → Precondición (incl. claim_code ausente/inválido en 031); corregir body.
├─ HTTP 422 → reception_person_uuid mal formado; corregir body.
├─ HTTP 400 evento ya ACCEPTED → No reenviar; consultar detalle.
├─ HTTP 409 → Esperar; consultar document_status; una petición.
├─ HTTP 200 → Evaluar data antes que success en raíz: si data.ToleratedDuplicate === true → éxito idempotente;
│   si data.IsValid == "false" o events[].document_status REJECTED → rechazo DIAN sin cobro consumo (DC24c, LGC62) (**O** ER:728).
│   En 200 rechazado, success en raíz puede ser false (**N** ejemplo); no confiar en success === true.
│   No asumir IsValid booleano JSON false (**I**).
├─ HTTP 403 RECEPTION_NOT_IN_PLAN → Esperar plan vigente.
└─ Timeout → GET document-receptions/{id} o GET status/{trackId}; no duplicar code en paralelo.

POST /events/tacit-acceptance/{trackId} (034)
│
├─ HTTP 422 → Puede ser payload inválido o rechazo DIAN (sin cobrar consumo) (**O** ER:1094).
├─ HTTP 400 / 404 / 409 → Igual criterio que arriba (precondición, paralelo).
├─ HTTP 200 → Revisar cude, zip_path, data.
└─ Timeout → Consultar estado antes de reenviar (misma regla de oro).
```

---

## No documentado

| Tema | Tag | Fuente |
|------|-----|--------|
| Webhook al aceptar evento RADIAN | N | webhooks catálogo |
| Backoff oficial distinto de `Retry-After` en 429 reception-heavy | N | — |
| `PATCH` para cancelar eventos (usar `POST /events/{id}/cancel`) | N | ER:1290 POST |