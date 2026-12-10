# Errores, HTTP y reintento — sector salud

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

## Regla de oro

Igual que FEV y notas: ante timeout, **409**, **500** (`DOCUMENT_POSSIBLY_SENT`), **503** o emisión ambigua, **no** cambiar `document_number` sin consultar estado. Ver [facturas/errores-y-reintentos.md — Regla de oro](../facturas/errores-y-reintentos.md#regla-de-oro).

Rutas de consulta y reintento por `uuid`: mismas que [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md) y [notas/errores-y-reintentos.md](../notas/errores-y-reintentos.md).

> ⚠️ **No uses `POST /documents/{uuid}/resend` con documentos de sector salud.** El documento reconstruido por ese endpoint **no incluye el bloque `health`** ni los datos adicionales (`additional_data`, `customer.extra_data`, `lines[].extra_data`), y cambia la fecha/hora y el CUFE/CUDE si llega a la DIAN (**O** AI:324). Para reintentar, **envía de nuevo el JSON completo con el mismo número**; en numeración automática, corrígelo con `PATCH /auto-increment/*/{uuid}` (**O** AI:324).

## HTTP y códigos (emisión con `health`)

No hay tabla HTTP exclusiva del sector salud; aplican los de emisión estándar (**O** IP, RJ).

| Situación | Acción | Tag | Fuente |
|-----------|--------|-----|--------|
| HTTP 422 validación JSON pre-DIAN | Corregir `errors` (campos `health`, `prepaid_payments`, totales) | O | RJ, BF |
| HTTP 200 + `IsValid` false (rechazo DIAN) | Revisar reglas RIPS/copagos; mismo `document_number` en manual | O | IP |
| HTTP 200 + `warnings` `ALREADY_AUTHORIZED_RECOVERED` / `ALREADY_AUTHORIZED_OTHER_CONTENT` / `ALREADY_PROCESSED_NOT_CONFIRMED` | Solo **producción**; no reenviar a ciegas; en sandbox no aparecen (**MV:126**) | O | RJ:250-254, MV:126 |
| HTTP 409 `DOCUMENT_IN_TRANSMISSION` | Otra petición transmite el mismo documento; si se interrumpe, el número queda bloqueado **máximo 5 min**; consultar estado antes de reenviar | O | IP:429 |
| HTTP 409 `DOCUMENT_IN_VALIDATION` | **Solo producción**: la DIAN aún valida un intento anterior de ese número; consultar estado en unos minutos | O | IP:430 |
| HTTP 409 `ALREADY_AUTHORIZED_OTHER_CONTENT` | **Solo producción**: ese número ya fue autorizado con otro contenido; la API no sobrescribe ni retransmite. Emitir el nuevo pedido con **otro consecutivo** tras auditar el autorizado | O | IP:431 |
| HTTP 400 (número ya validado) | El documento con ese número ya está validado ante la DIAN (`data` trae el registro); **no reenviar**, usar el existente | O | IP:427 |
| HTTP 503 `DIAN_STATUS_UNAVAILABLE` | **Solo producción**: no se pudo confirmar el estado de un intento anterior; reintentar en unos minutos con el mismo número | O | IP:434 |
| HTTP 200 `warnings` `ALREADY_AUTHORIZED_RECOVERED` | No descuenta documentos del plan | O | IP:419 |
| HTTP 409 `uuid` duplicado en body | Otro documento de la empresa; consultar o nuevo `uuid` | O | BF:134, AG |
| HTTP 400 `uuid` ya usado en `POST /auto-increment/*` | El `uuid` del body ya se usó: la respuesta trae el estado del envío original; en autoincremento es **400**, no 409 | O | BF:135 |
| PATCH `/auto-increment/invoices/{uuid}` | 200/404/422 (**O** OA:852-861); 400/409/503/500 (**O** IP:324, 427-435 aplica a `PATCH /auto-increment/...`; OA:852-862 solo declara 200/404/422) | C | OA, PKH |

## Reglas DIAN / recaudos (sector salud)

Validación previa API y rechazo DIAN si no cuadran (**O** BF:597-601, PKH:1137).

| Regla | Contenido | Tag | Fuente |
|-------|-----------|-----|--------|
| **FED061** | `scheme_id` únicos en arreglo `prepaid_payments` | O | BF:599 |
| **FED104** | `scheme_id` requerido en sector salud | O | BF:599,607 |
| **FAU12** | Σ `prepaid_payments.paid_amount` = `legal_monetary_totals.pre_paid_amount` | O | BF:599 |
| **FBD02** | `cac:PrepaidPayment/cbc:ID` válido; el anticipo no puede superar el total de la factura | N | normativa validación DIAN (no citada en BF/OA) |
| **DAU12** | En ND: `round(PrepaidAmount) = round(Σ PrepaidPayment/cbc:PaidAmount)` (contraparte de **FAU12**) | N | normativa validación DIAN (no citada en BF/OA) |
| **FBD08** | `prepaid_payments[].instruction_id`: 15 a 5000 caracteres | O | BF:615, OA:15794-15797 |
| **CND100** / **CND101** | Zona horaria `-05:00` en `invoice_period` de NC/ND | O | BF:970 |
| RIPS | `copayment`, `moderator_fee`, `shared_payments` en `health` alineados con JSON RIPS | O | BF:963-965, PKH:3262 |
| Montos cero `PrepaidAmount` | Etiqueta omitida en XML si total `0` | O | BF:598 |

Errores HTTP 422 con mensajes literales específicos de `health.*`: **N** en **CE**; en **MV** ningún valor exclusivo de salud (MV:108, **CH10**).

## Magic values sandbox

No hay magic values **exclusivos** de sector salud; MV:108 agrupa errores de FE aplicables también a Salud (**CH10**). Los **32** valores generales aplican a `POST /invoice` y `/notes/*` (**O** MV:192), incluidas facturas con `health`.

Cabecera:

```http
X-Sandbox-Force-Status: ERROR_REFERENCE_ORPHAN
```

La cabecera solo se evalúa en sandbox; en producción se descarta silenciosamente (**O** MV:280). Útil en NC salud (referencia CUFE inexistente). Lista completa: [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md) y [notas/errores-y-reintentos.md](../notas/errores-y-reintentos.md).

## Idempotencia

`uuid` UUID v4 en body recomendado (**O** BF, AG). Mismas reglas 409/`ALREADY_*` que FEV.

## RIPS y reintento

| Escenario | Comportamiento Matías | Tag | Fuente |
|-----------|----------------------|-----|--------|
| FEV autorizada, RIPS rechazado en plataforma SISPRO/MinSalud | Fuera del API; corregir RIPS o anular vía NC salud | N | **CH9** |
| Reemisión con mismos montos RIPS | NC salud para anulaciones, glosas o correcciones a FEV previa (**O** PKH:3270); no reemitir FEV ya autorizada | I | PKH:3270; inferencia reemisión |

## Límites

Rate limit general: **90** solicitudes por minuto por usuario autenticado o por IP sin token; respuesta **429** con header `Retry-After` (**O** PKH:2448). **504**: no retransmitir, consultar `GET /status` (**O** PKH:2451). `send_to_queue: 1` en emisión responde **400** (cola no habilitada) (**O** PKH:448). Catálogos `GET /health/*` sin límite documentado distinto: **N**.