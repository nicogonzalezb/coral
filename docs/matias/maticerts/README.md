# MATICERTS — compra y emisión de certificados digitales

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Documentación para agentes que implementen integración con **MATICERTS** (plataforma de certificados de firma digital de LOPEZSOFT), distinta de la API de facturación Matías. Alcance: cotización y órdenes de compra de **cupos**, pago (PSE/tarjeta vía Wompi), cupos prepago, solicitud de certificado, KYC Viafirma, emisión y descarga `.p12`. En coral hoy solo está especificado el flujo **administrativo de pagos** (evidencia **OV**); onboarding completo **no** está implementado en el monorepo.

**Fuera de alcance:** registro del `.p12` en el emisor Matías (`GET`/`POST /certificate` y `PUT /certificate/{id}` — ver [empresa-configuracion](../empresa-configuracion/README.md) y **DC**), facturación UBL, webhooks MATICERTS en coral, widget Wompi, permisos multi-tenant SaaS.

## Qué es MATICERTS vs certificado en Matías

| Concepto | API / producto | Efecto | Tag | Fuente |
|--------|----------------|--------|-----|--------|
| Cupo MATICERTS | `api.maticerts.com` / `sandbox-api.maticerts.com` | Derecho a tramitar emisión de certificado para un titular (vigencia 1 o 2 años) | I | OV-OB, OV-PG |
| Certificado activo del emisor | `{{url}}` facturación (`GET /certificate`) | `.p12` registrado para firmar documentos DIAN | O | DC |
| Cupos incluidos en plan Matías | Membresía facturación | Se acreditan **automáticamente** en MATICERTS al activar ciertos planes; **sin** endpoint | O | DC:20-25, TE:2143 |

Comprar cupo por API MATICERTS **no** sustituye `POST /certificate` (alta inicial) ni `PUT /certificate/{id}` (renovación) en facturación, **no** habilita DIAN por sí solo y **no** otorga suscripción documental en la API de facturación Matías (**SZ8**, 2026-10-02). Un solo certificado activo por empresa en el emisor (**O** DC:8).

Cupos incluidos en plan Matías (**O** DC:20-25): se acreditan al activar ciertos planes pagados (compra, renovación o baje de plan; en Casa de Software pagado solo en la primera compra pagada; subir de plan **no** otorga cupos nuevos). Cantidad actual: 1 en PYME y Paquete por NIT, y 1 en Casa de Software desde 10.000 documentos; FREE y Arrendamiento sin cupos; sin cupos en sandbox ni sub-cuentas Casa de Software.

## Tags y siglas de fuente

| Tag | Significado |
|-----|-------------|
| **O** | Oficial (documentación Matías facturación, cuando aplica relación plan/cupo) |
| **I** | Inferido (origen en celda) |
| **S** | Verificado por pruebas previas (producción/sandbox MATICERTS); detalle en [contradicciones.md](contradicciones.md) |
| **N** | No documentado en fuentes consultadas |
| **C** | Contradicción entre fuentes; id en [contradicciones.md](contradicciones.md) |

| Sigla | Archivo |
|-------|---------|
| OA | [openapi.json](https://docs.matias-api.com/openapi.json) (API facturación Matías; **no** incluye rutas MATICERTS) |
| BF | [docs/billing-fields.md](https://docs.matias-api.com/docs/billing-fields.md) |
| IP | [docs/endpoints/invoices-pos.md](https://docs.matias-api.com/docs/endpoints/invoices-pos.md) |
| QS | [docs/endpoints/queries-status.md](https://docs.matias-api.com/docs/endpoints/queries-status.md) |
| AI | [docs/endpoints/autoincrement.md](https://docs.matias-api.com/docs/endpoints/autoincrement.md) |
| DR | [docs/endpoints/dian-resolutions.md](https://docs.matias-api.com/docs/endpoints/dian-resolutions.md) |
| PD | [docs/endpoints/public-dian.md](https://docs.matias-api.com/docs/endpoints/public-dian.md) |
| RJ | [docs/response-json.md](https://docs.matias-api.com/docs/response-json.md) |
| MV | [docs/sandbox/magic-values.md](https://docs.matias-api.com/docs/sandbox/magic-values.md) |
| CE | [docs/use-cases/common-errors.md](https://docs.matias-api.com/docs/use-cases/common-errors.md) |
| AG | [ai/AGENTS.md](https://docs.matias-api.com/ai/AGENTS.md) |
| SK | [ai/matias-api-skill/SKILL.md](https://docs.matias-api.com/ai/matias-api-skill/SKILL.md) |
| PM | [sandbox-quickstart.postman_collection.json](https://docs.matias-api.com/sandbox-quickstart.postman_collection.json) |
| PMv3 | [Postman Documenter v3](https://documenter.getpostman.com/view/8699065/2s9YyvBLby) |
| QK | [docs/sandbox/quickstart.md](https://docs.matias-api.com/docs/sandbox/quickstart.md) |
| IA | [docs/endpoints/intro-auth.md](https://docs.matias-api.com/docs/endpoints/intro-auth.md) |
| ES | [docs/endpoints/email-sending.md](https://docs.matias-api.com/docs/endpoints/email-sending.md) |
| DI | [docs/intro.md](https://docs.matias-api.com/docs/intro.md) |
| GL | [docs/glossary.md](https://docs.matias-api.com/docs/glossary.md) |
| DC | [docs/endpoints/digital-certificate.md](https://docs.matias-api.com/docs/endpoints/digital-certificate.md) (certificado en API facturación) |
| TE | [ai/packs/troubleshooting-errors.md](https://docs.matias-api.com/ai/packs/troubleshooting-errors.md) |
| OV-OB | `old/maticerts/maticerts-onboarding.md` (evidencia onboarding/emisión) |
| OV-PG | `old/maticerts/maticerts-pagos.md` (evidencia pagos y conciliación) |
| OV-PY | `old/maticerts/maticerts.py` (adaptador administrativo de referencia) |
| OV | Conjunto de evidencia anterior: **OV-OB**, **OV-PG** y **OV-PY** |
| MC | Documentación API MATICERTS en docs.maticerts.com (citada vía **OV-***; no copiada al repo) |

**Qué fuente manda** cuando difieren (adaptado de [facturas](../facturas/README.md)):

1. Comportamiento verificado en cuenta real (**S**, fechas en [contradicciones.md](contradicciones.md)) para pagos y estados.
2. Contrato publicado **MC** (esquemas Postman/colección v1 citados en **OV-OB**) para rutas y campos MATICERTS.
3. **OV-PY** para nombres de campos ya validados en cliente administrativo (`order_id`, `vigencia`, `dataRecords`).
4. **DC** / **TE** solo para cupos por plan Matías y registro en emisor.
5. **OA** / **PMv3** **no** aplican a host MATICERTS (rutas fuera de openapi facturación).

Toda divergencia MATICERTS: ids **CZ**/**SZ** en [contradicciones.md](contradicciones.md).

## Ambientes (API MATICERTS)

| Ambiente | Base URL | Tag | Fuente |
|----------|----------|-----|--------|
| Sandbox | `https://sandbox-api.maticerts.com/api/v1` | I | OV-PY:20-22 |
| Producción | `https://api.maticerts.com/api/v1` | I | OV-PY:20-22 |

Cuenta, PAT y `company_id` son **independientes** del token y la empresa en facturación Matías (**I** OV-PG:4-5). El cliente **OV-PY** rechaza URL incompatible con `ENVIRONMENT` (comparación con `rstrip("/")`) y **no** sigue redirecciones para no reenviar `Authorization` ni `payment_token` a otro destino (**I** OV-PY:64-67, 112-113). No inferir ambiente por forma del token (**I** OV-PG:42-43).

Portal/auth MATICERTS: distinto del portal facturación (no documentado host en **OV**; **N**).

## Autenticación y cabeceras

```http
Authorization: Bearer TOKEN
Accept: application/json
Content-Type: application/json
```

| Regla | Tag | Fuente |
|-------|-----|--------|
| PAT propio MATICERTS; **nunca** reutilizar el token de facturación Matías | I | OV-PG:4-5 |
| Verificar `GET /company` y que `id` coincida con `company_id` configurado antes de cotizar o mutar | I | OV-PY:166-173, 177, OV-PG:18-19 |
| `GET /pricing` exige Bearer; sin token → **401** (**CZ1**, **SZ1**) | C | OV-PG:125-126, MC vía OV |

Cabeceras y OAuth facturación: [facturas/README.md — Autenticación](../facturas/README.md#autenticación-y-cabeceras).

## Flujo resumido (producto)

```mermaid
flowchart LR
  A[Cotizar GET /pricing] --> B[Crear orden POST /orders]
  B --> C[Consultar GET /orders/uuid]
  C --> D[Pagar POST /orders/uuid/pay]
  D --> E[Poll orden / cupo GET /quota/status]
  E --> F[Solicitud POST /certificate-request]
  F --> G[KYC enlace GET kyc-link]
  G --> H[Emisión / estado issuance]
  H --> I[Descarga p12 base64]
  I --> J[Registrar en Matías POST /certificate]
```

1. **Compra de cupo** — [endpoints.md](endpoints.md) (`/pricing`, `/orders`, `/pay`). La orden **no** lleva NIT del futuro titular (**I** OV-PG:23-25).
2. **Tramitar certificado** — Formulario portal o `POST /certificate-request`; puede disparar emisión automática sin llamar `/issue` (**SZ5**, **CZ10**).
3. **Identidad** — KYC biométrico del representante; la API solo entrega enlace (**I** OV-OB:102-103).
4. **Entrega** — Descarga con **UUID** de solicitud; en coral el `.p12` y su clave van cifrados en BD (llave en entorno); nunca en repo, logs, texto plano ni respuestas API (**I** OV-OB:104-116; política coral en [architecture.md](../../architecture.md)).
5. **Uso fiscal** — Subir certificado a API facturación (**DC**); habilitación DIAN aparte.

### Lo verificado vs no probado

| Tema | Estado | Id |
|------|--------|-----|
| Cotización (`GET /pricing`) | Producción **2026-10-01** | **SZ1**, **SZ2** |
| Crear orden (`POST /orders` → **200**) | Producción **2026-10-01** | **SZ3** |
| `GET /company`, `GET /orders/{uuid}` (`PENDING`), cupo prepago y PSE → `PAID` | Producción **2026-10-01** | **SZ4** |
| Compra MATICERTS ≠ suscripción facturación Matías | Producción **2026-10-02** | **SZ8** |
| Portal: cupo visible en encabezado sin descontar con trámite en curso | Observado **2026-10-01** | **CZ13** |
| Intento tarjeta → `FAILED` en orden distinta | Observado **2026-10-01** | **SZ6** |
| Portal: solicitud + auto-envío emisión ~4 s | Observado **2026-10-01** | **SZ5** |
| `POST /orders/{uuid}/pay` en proveedor real | Solo mock HTTP local (**OV-PG:108-109**) | **N** |
| Emisión completa, KYC, descarga `.p12`, PIN | No probado en coral | **N** |
| Cobro duplicado / idempotencia `POST /orders` y `/pay` | Sin contrato confirmado | **CZ8** |

## Riesgos operativos (coral)

| Riesgo | Mitigación | Tag | Fuente |
|--------|------------|-----|--------|
| Doble cobro al repetir `/pay` | **Nunca** reintentar pago sin `GET /orders/{uuid}`; ante timeout/5xx en POST mutación → estado desconocido | I | OV-PG:80-88, OV-PY:30-31 |
| Orden creada con respuesta perdida | `OutcomeUnknown`; listar/consultar portal antes de nuevo `POST /orders` | I | OV-PY:191-195 |
| HTTP 200 en `/pay` ≠ pago aprobado | Confirmación vía Wompi webhook al proveedor; hacer poll de orden | I | OV-PG:80-82 |
| Mezclar ID numérico y UUID en rutas de solicitud | Issuance/KYC por **id**; descarga por **uuid** (**CZ7**) | C | OV-OB:97-105 |
| Registrar secretos | No loguear `payment_token`, `p12_pin`, PAT, respuestas crudas ni campos Wompi de `/orders` | I | OV-PY:1-3, OV-PG:89-91 |
| PAT sin contexto por emisor | El PAT MATICERTS **no** acredita permisos sobre cada emisor/tenant; validar contexto en servidor y vincular empresa, cuenta, NIT y solicitud | I | OV-OB:132-133 |
| Webhook de solicitud | Un evento de solicitud **no** acredita por sí solo pago aprobado ni certificado listo; conciliar por API | I | OV-OB:138-139 |

Reintentos genéricos facturación (409 uuid, `DOCUMENT_POSSIBLY_SENT`, etc.): [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md) — **no** trasladar códigos DIAN a MATICERTS.

## Configuración esperada (adaptador)

Variables de entorno (nombres desde **OV**; valores ficticios). En el adaptador de referencia **OV-PY**, credenciales MATICERTS pueden quedar vacías o sin URL al arrancar coral o en pruebas que no usan el adaptador (**I** OV-PG:33-36, OV-PG:74-76).

| Variable | Uso | Tag | Fuente |
|----------|-----|-----|--------|
| `ENVIRONMENT` | `sandbox` o `production`; default `sandbox` | I | OV-PG:33 |
| `MATICERTS_API_URL` | Base incl. `/api/v1`; opcional si no hay adaptador | I | OV-PG:34-40 |
| `MATICERTS_API_TOKEN` | PAT MATICERTS (secreto; en **OV-PY** tipo `SecretStr`) | I | OV-PY:16, 103, OV-PG:35 |
| `MATICERTS_COMPANY_ID` | `id` de `GET /company` | I | OV-PG:36, OV-PY:168 |

`vigencia` en API = años (1 o 2); el cliente rechaza otros valores (**I** OV-PY:82-84).

## Índice

| Archivo | Contenido |
|---------|-----------|
| [endpoints.md](endpoints.md) | Rutas MATICERTS (pagos, cupos, solicitud, catálogos) |
| [payload.md](payload.md) | Cuerpos, enums, respuestas `success`/`data`/`dataRecords` |
| [errores-y-reintentos.md](errores-y-reintentos.md) | HTTP, estados de orden, reglas de conciliación |
| [contradicciones.md](contradicciones.md) | **CZ** / **SZ** propios |