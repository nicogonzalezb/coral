# Errores, HTTP y reintento seguro — MATICERTS

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

## Regla de oro (pagos y mutaciones)

Ante **timeout**, **5xx**, **3xx** sin seguir, **408**, **409** en `POST /orders` o `POST /orders/{uuid}/pay`, o cuerpo/`success` inválido tras mutación: **no** repetir el POST automáticamente. Clasificar como resultado desconocido y **consultar** `GET /orders/{uuid}` o portal MATICERTS (**I** OV-PY:30-31, 151-163, OV-PG:83-86).

**Nunca** iniciar otro pago si la orden puede estar en proceso de cobro: riesgo de **cobro duplicado** (**I** OV-PG:80-88).

Idempotencia explícita de `POST /orders` y `/pay`: **no** confirmada en fuentes (**CZ8**). No aplican warnings `ALREADY_*` ni `DOCUMENT_POSSIBLY_SENT` de facturación ([facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md)).

---

## HTTP observados y esperados

| Código | Contexto | Acción coral | Tag | Fuente |
|--------|----------|--------------|-----|--------|
| **200** | `GET` lectura; `POST /orders` creación (**CZ2**) | OK si `success: true` | C | OV-PG:105, OV-PY:160 |
| **201** | Doc MC creación orden | Tratar igual que 200 si el cuerpo trae orden | C | MC vía OV-PG:127, **CZ2** |
| **401** | `GET /pricing` sin Bearer | Autenticar; no asumir endpoint público | C | **SZ1**, **CZ1** |
| **409** | `POST /certificate-request/{id}/issue` con trámite activo | Consultar issuance antes de reintentar | I | OV-OB:110-111 |
| **410** | Descarga cuando PIN purgado | Flujo manual / soporte; no reintentar descarga ciega | I | OV-OB:114-115 |
| **4xx** otros | Validación / orden no pagable | Corregir entrada; orden no `PENDING` o monto distinto → no pagar (**OV-PY:227-228**) | I | OV-PY:155 |
| **5xx** / **3xx** / **408** / **409** | Mutación (`POST /orders`, `POST /orders/{uuid}/pay`, etc.) | OutcomeUnknown; conciliar | I | OV-PY:153-154 |

Tabla HTTP genérica facturación (422, 503 DIAN, etc.): solo referencia si se mezcla por error dos APIs.

---

## Estados de orden y cupo

| Estado / señal | Significado | Acción | Tag | Fuente |
|----------------|-------------|--------|-----|--------|
| `PENDING` | Orden creada, sin pago confirmado | Único estado válido para `/pay` | S | OV-PG:106, OV-PY:227 |
| `PAID` | Cobro resuelto (ej. PSE) | Verificar `GET /quota/status` | S | **SZ4**, OV-PG:118 |
| `FAILED` | Intento de pago fallido (ej. tarjeta) | Nueva orden o `/retry` si existe (**N**) | S | **SZ6**, OV-PG:114 |
| `has_quota=true` | Cupo prepago disponible | Iniciar solicitud de certificado | S | **SZ4**, OV-OB:18 |
| `PAID` sin llamar a `/pay` | Producción: segunda orden pagada por PSE manual del usuario; **no** prueba `POST /orders/{uuid}/pay` en proveedor (**SZ7**, OV-PG:108-115) | Conciliar **SZ4** | S | **SZ4**, OV-PG:115-118 |
| HTTP 200 `/pay` sin poll | Desconocido | No asumir cupo hasta `PAID` | I | **SZ7**, OV-PG:81-82 |

---

## Errores del cliente OV-PY (adaptador)

| Excepción | Cuándo | Reintento | Tag | Fuente |
|-----------|--------|-----------|-----|--------|
| `OutcomeUnknown` | Mutación con resultado incierto | Solo después de consulta manual | I | OV-PY:30-31 |
| `MaticertsError` | 4xx definitivo en mutación; fallos de red, 5xx o JSON inválido en **GET**; cuenta no verificada; orden inválida o ajena; orden no `PENDING` o monto distinto al autorizado | No reintentar sin corregir config o conciliar | I | OV-PY:26-27, 155, 159, 163, 173, 211, 228 |
| URL / ambiente incompatible | Config | Corregir env | I | OV-PY:112-113 |

Validaciones **locales** antes de red: `quantity`/`vigencia` como `int` (`1` o `2` años), config de URL/ambiente/token/cuenta, `uuid` de orden en `get_order`, montos con reglas **Decimal**, total autorizado `> 0`, token Wompi no vacío (**I** OV-PY:70-84, 109-119, 198-199, 221-224).

Verificaciones **tras petición HTTP**: `_verify_account` vía `GET /company` (un registro, `id` coincidente, también en `quote()`), campos de `get_order` (`uuid`, `company_id`, `currency == "COP"`, `status` no vacío), y antes de `/pay` orden `PENDING` y monto exacto (**I** OV-PY:166-177, 200-211, 225-228).

---

## Emisión y descarga (no probado end-to-end)

| Situación | Acción | Tag | Fuente |
|-----------|--------|-----|--------|
| Portal creó solicitud y disparó emisión ~4 s | No llamar `/issue` sin `GET .../issuance` | S | **SZ5** |
| KYC pendiente | Representante completa enlace; API no sustituye biometría; en producción **2026-10-01** el portal mostró vencimiento del enlace `6d 23h` (**SZ5**) — no inferir plazos de ejemplos genéricos | I | OV-OB:35-36, 102-103 |
| Descarga con ID numérico en Postman vs UUID en doc | Usar UUID de solicitud en ruta download | C | **CZ7** |
| Descarga antes de estado remoto listo | Viafirma debe estar `ASSEMBLED` o `COMPLETED`; no usar `public_id` Viafirma | I | OV-OB:104-105 |
| PIN purgado | 410; definir proceso de recuperación con proveedor | I | OV-OB:114-115 |

---

## Seguridad en errores y logs

| Dato | Regla | Tag | Fuente |
|------|-------|-----|--------|
| `payment_token` | Solo en tránsito a `/pay`; nunca log | I | OV-PG:21, OV-PY:1-3 |
| `acceptance_token`, firmas Wompi / `integrity_hash` | En `/orders`: **OV-PG:90-91** cita `acceptance_token` y firmas de checkout; `integrity_hash` en pruebas previas, no en **OV-PG**; no persistir ni loguear | I | OV-PG:90-91 |
| Respuesta cruda `POST /orders` | No usar como evidencia ordinaria ni almacenar completa | I | OV-PG:90-91 |
| PAT MATICERTS | No en logs ni errores expuestos | I | OV-PG:52, 89-90, OV-PY:3, 66; reglas secretos coral (`AGENTS.md`) |
| Cuerpo error proveedor | No propagar al usuario; mensaje genérico en **OV-PY** | I | OV-PY:26-27 |
| `p12_base64`, `p12_pin`, archivo `.p12` | No en repo, logs, texto plano ni respuestas API; en coral solo cifrado en BD ([architecture.md](../../architecture.md)); **OV-OB:140-142** prohibía BD en backend anterior | I | OV-OB:115, 140-142 |

---

## Webhooks (proveedor)

| Tema | Regla | Tag | Fuente |
|------|-------|-----|--------|
| Confirmación Wompi | HTTP 200 al iniciar `/pay` no acredita cobro; el proveedor confirma vía webhook Wompi | I | OV-PG:80-82 |
| Solicitud / emisión | Verificar webhooks y conciliar por API; un evento **no** acredita por sí solo pago aprobado ni certificado listo | I | OV-OB:138-139 |

---

## Límites y concurrencia

| Tema | Notas | Tag | Fuente |
|------|-------|-----|--------|
| Timeout cliente | 20 s default **OV-PY** | I | OV-PY:107, 119 |
| Carrera dos procesos pagando misma orden | Sin bloqueo en adaptador; registro durable pendiente | I | OV-PG:87-88 |
| Listado órdenes perdidas | Conciliación manual portal/API | I | OV-PG:86 |
| PAT expiración | Guías «sin vencimiento» vs portal 30 días (**CZ9**) | C | OV-PG:133-134 |