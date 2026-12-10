# Errores, HTTP y reintento — sector salud

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

## Regla de oro

Igual que FEV y notas: ante timeout, **409**, **500** (`DOCUMENT_POSSIBLY_SENT`), **503** o emisión ambigua, **no** cambiar `document_number` sin consultar estado. Ver [facturas/errores-y-reintentos.md — Regla de oro](../facturas/errores-y-reintentos.md#regla-de-oro).

Rutas de consulta y reintento por `uuid`: mismas que [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md) y [notas/errores-y-reintentos.md](../notas/errores-y-reintentos.md).

## HTTP y códigos (emisión con `health`)

No hay tabla HTTP exclusiva del sector salud; aplican los de emisión estándar (**O** IP, RJ).

| Situación | Acción | Tag | Fuente |
|-----------|--------|-----|--------|
| HTTP 422 validación JSON pre-DIAN | Corregir `errors` (campos `health`, `prepaid_payments`, totales) | O | RJ, BF |
| HTTP 200 + `IsValid` false (rechazo DIAN) | Revisar reglas RIPS/copagos; mismo `document_number` en manual | O | IP |
| HTTP 200 + `warnings` `ALREADY_AUTHORIZED_RECOVERED` / `ALREADY_AUTHORIZED_OTHER_CONTENT` / `ALREADY_PROCESSED_NOT_CONFIRMED` | Solo **producción**; no reenviar a ciegas; en sandbox no aparecen (**MV:126**) | O | RJ:250-254, MV:126 |
| HTTP 409 `DOCUMENT_IN_TRANSMISSION` / `DOCUMENT_IN_VALIDATION` / `ALREADY_AUTHORIZED_OTHER_CONTENT` | Documento en trámite o ya autorizado con otro contenido; consultar `GET /status`, no reenviar; `ALREADY_*` solo producción (**PKH:449-451**) | O | PKH:449-451, AG |
| HTTP 409 `uuid` duplicado en body | Otro documento de la empresa; consultar o nuevo `uuid` | O | BF:134, AG |
| PATCH `/auto-increment/invoices/{uuid}` | 200/404/422 (**O** OA:852-861); 400/409/503 (**I** inferidos de emisión **POST**, PKH:447-455, **facturas:C2**) | C | OA, PKH |

## Reglas DIAN / recaudos (sector salud)

Validación previa API y rechazo DIAN si no cuadran (**O** BF:597-601, PKH:1137).

| Regla | Contenido | Tag | Fuente |
|-------|-----------|-----|--------|
| **FED061** | `scheme_id` únicos en arreglo `prepaid_payments` | O | BF:599 |
| **FED104** | `scheme_id` requerido en sector salud | O | BF:599,607 |
| **FAU12** | Σ `prepaid_payments.paid_amount` = `legal_monetary_totals.pre_paid_amount` | O | BF:599 |
| **FBD02** | `cac:PrepaidPayment/cbc:ID` válido; el anticipo no puede superar el total de la factura | N | normativa validación DIAN (no citada en BF/OA) |
| **DAU12** | En ND: `round(PrepaidAmount) = round(Σ PrepaidPayment/cbc:PaidAmount)` (contraparte de **FAU12**) | N | normativa validación DIAN (no citada en BF/OA) |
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