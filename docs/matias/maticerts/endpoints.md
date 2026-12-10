# Endpoints — API MATICERTS v1

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Rutas relativas a `https://sandbox-api.maticerts.com/api/v1` o `https://api.maticerts.com/api/v1`. **Ninguna** ruta de esta sección está en **OA** (openapi facturación Matías). Marcar **no OA** en todas las filas.

Convención respuesta: muchos GET devuelven `success: true` y payload en `dataRecords.data` (objeto o lista); mutaciones de orden usan `data` plano (**I** OV-PY:160-164, 178-193).

## Autenticación y cuenta

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| GET | `/company` | Cuenta compradora vinculada al PAT | Bearer | `dataRecords.data[]` con `id`, datos de empresa; proveedor emisión ej. `viafirma` | I | OV-PY:166-168, OV-PG:101, no OA |
| GET | `/quota/status` | Cupos prepago disponibles (1y/2y) | Bearer | `has_quota`, contadores por vigencia | I | OV-OB:18, OV-PG:102, 119, no OA |

## Cotización y órdenes (implementado en OV-PY)

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| GET | `/pricing` | Precio COP (IVA incluido) | Query: `quantity` ≥1, `vigencia` 1 o 2; Bearer (**CZ1**) | `currency` COP, `quantity`, `vigencia`, `total`, desglose subtotal/IVA | C | OV-PY:178-184, OV-PG:103-104, MC vía OV, no OA |
| POST | `/orders` | Crear orden de compra de cupos (**no** cobra) | JSON: `quantity`, `vigencia` | **200** o doc **201**: `data.order_id` (UUID), `data.total_amount` (**CZ2**) | C | OV-PY:187-193, OV-PG:105, no OA |
| GET | `/orders/{uuid}` | Estado y montos de la orden | `uuid` orden | `uuid`, `company_id`, `quantity`, `vigencia`, `currency`, `status`, `total_amount` | I | OV-PY:197-209, no OA |
| GET | `/orders` | Listar órdenes (conciliación) | Bearer | Lista de órdenes; paginación y query exactos **N** | S | **SZ4**, OV-PG:118, no OA |
| POST | `/orders/{uuid}/pay` | Iniciar pago Wompi | JSON: `payment_token`; orden `PENDING` y monto coincidente | `success: true`; **no** confirma cobro (**SZ7**) | I | OV-PY:213-230, OV-PG:16, no OA |

Estados de orden observados: `PENDING` (**SZ4**, OV-PG:106), `PAID` (**SZ4**, OV-PG:118), `FAILED` (**SZ6**, OV-PG:114). Otros valores: **N**.

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| POST | `/orders/{uuid}/retry` | Reintentar pago fallido | Método **POST** y ruta `/orders/{uuid}/retry` inferidos por analogía con `/pay`; **no** verificables en **MC** sin acceso directo | **N** | N | OV-PG:115 (no invocado), no OA |

## Solicitud de certificado (onboarding)

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| GET | `/certificate-request` | Listar solicitudes | Bearer | Lista (vacía tras solo compra de cupo en **SZ4**) | I | OV-OB:19, no OA |
| POST | `/certificate-request` | Crear solicitud / tramite | **MC:** `multipart/form-data` — `city_id`, `identity_document_id`, `type_organization_id`, `document_number`, `address`, `company_name`, `dni`, `life`, representante legal (nombres/email PJ) | ID numérico + UUID público; posible autoemisión portal (**CZ6**, **SZ5**) | C | OV-OB:68-74, MC vía OV, no OA |
| GET | `/certificate-request/{id}/issuance` | Estado emisión | `{id}` **numérico** | Estados normalizado / interno / remoto Viafirma | I | OV-OB:100-101, no OA |
| GET | `/certificate-request/{id}/kyc-link` | URL acreditación representante | `{id}` numérico; remoto `accreditation` | Enlace temporal; en producción **2026-10-01** el portal mostró vencimiento `6d 23h` (**SZ5**); no inferir plazos de otros ejemplos; no persistir URL en logs | I | OV-OB:35-36, 102-103, no OA |
| POST | `/certificate-request/{id}/issue` | Disparar emisión si no iniciada | `{id}` numérico; para Viafirma PJ `email_certificate` y `organization_type` FE-PJ (obligatoriedad exacta a confirmar en **MC**); override de proveedor administrativo | **409** si trámite activo — consultar antes de repetir | I | OV-OB:107-111, no OA |
| GET | `/certificate-request/{uuid}/issuance/download/base64` | Descargar `.p12` | `{uuid}` de solicitud (**CZ7**); remoto Viafirma `ASSEMBLED` o `COMPLETED`; no `public_id` Viafirma | `p12_base64`, `p12_filename`, `p12_pin`; **410** si PIN purgado | C | OV-OB:104-105, 113-116, **CZ7**, no OA |

Términos, contacto y consentimiento: exigidos en portal (**CZ5**, **CZ14**); campos ausentes en contrato público de creación.

## Datos maestros (catálogos)

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| GET | *(catálogos MC)* | Ciudades, tipos documento, organización, etc. | Según **MC** ([datos maestros](https://docs.maticerts.com/docs/api/datos-maestros/)); prefijo de ruta **no verificable** aquí | IDs para armar solicitud; **no** copiar IDs de ejemplos Postman | N | OV-OB:74, 77, MC vía OV, no OA |

Rutas exactas por catálogo: solo en **MC**; la guía inicial en español puede no coincidir con catálogo/Postman (**CZ15**).

## Webhooks

| Método | Ruta | Propósito | Tag | Fuente |
|--------|------|-----------|-----|--------|
| — | Webhook Wompi → MATICERTS | Confirmación de pago al proveedor | I | OV-PG:81 (sin receptor en coral) |
| — | Webhooks solicitud/emisión | Mencionados en diseño futuro **OV-OB**; conciliar por API — un evento **no** acredita solo pago aprobado ni certificado listo | I | OV-OB:138-139 |

## Relación con API facturación Matías (solo referencia)

No son endpoints MATICERTS; enlazar al implementar registro post-descarga:

| Método | Ruta Matías | Uso | Tag | Fuente |
|--------|-------------|-----|-----|--------|
| GET | `/certificate` | Metadatos certificado activo emisor | O | DC:32-46 |
| POST | `/certificate` | Cargar `.p12` inicial (Base64 + clave); `PUT` sin `{id}` → **405** | O | DC:65-73, 269 |
| PUT | `/certificate/{id}` | Actualizar / renovar `.p12` existente | O | DC:261-269; [empresa-configuracion](../empresa-configuracion/README.md) |
| GET | `/certificate/expiration/{dni}` | Consultar expiración por NIT titular | O | DC:312 |
| — | Cupos por plan | Automático en MATICERTS al activar plan | O | DC:20-25 |