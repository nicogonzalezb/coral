# Sector salud (FEV + RIPS, Res. 000948/2026) — API Matías

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Documentación para agentes que implementen el adaptador del proveedor (crate `infra`) hacia Matías (LOPEZSOFT). Alcance: **factura electrónica de venta con extensión sector salud** (`type_document_id` **7**, ver **CH1**), bloque `health`, `prepaid_payments` con `scheme_id`, catálogos `GET /health/*`, modo `SS-Recaudo`, notas crédito/débito con `health` (**5**/**4**), interoperabilidad con **RIPS JSON** (sin carga RIPS en la API), `download_attachments` / `document_delivery` y acuses vía WS.

**Fuera de alcance:** cuerpo completo de FEV sin salud ([../facturas/README.md](../facturas/README.md)); notas sin `health` ([../notas/README.md](../notas/README.md)); nómina; RADIAN; POS (`20`) salvo `health.operation_type` `SS-POS`; membresías (`memberships-*`); habilitación DIAN.

## Tags y siglas de fuente

| Tag | Significado |
|-----|-------------|
| **O** | Oficial (documentación Matías) |
| **I** | Inferido (origen en celda) |
| **S** | Verificado en sandbox por pruebas previas (**OV**); detalle en [contradicciones.md](contradicciones.md) |
| **N** | No documentado en fuentes consultadas |
| **C** | Contradicción entre fuentes; id en [contradicciones.md](contradicciones.md) |

| Sigla | Archivo |
|-------|---------|
| OA | [openapi.json](https://docs.matias-api.com/openapi.json) |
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
| **PKH** | [ai/packs/health-sector-rips.md](https://docs.matias-api.com/ai/packs/health-sector-rips.md) |
| **IH** | Ejemplo FEV sector salud en **PKH** (sección invoice-health-sector) |
| **CNH** | Ejemplo NC sector salud en **PKH** (sección credit-note-health-sector) |
| **OV** | Evidencia previa del equipo en sandbox/producción (fecha en entradas **SH**) |

**Qué fuente manda** cuando difieren (igual que [facturas](../facturas/README.md)):

1. Comportamiento real en sandbox (**S** / **SH1**) para catálogos verificados; no elevar **PMv3** al nivel sandbox (**CH15**).
2. **OA** para rutas, métodos, códigos HTTP y nombres de schema.
3. **BF** para campos, defaults y reglas de cálculo (schema **OA** incompleto en obligatoriedad de `health`).
4. **AG/SK** para idempotencia, reintento y totales con `pre_paid_amount`.
5. **IP/RJ/CE** para respuestas y errores HTTP.
6. **PKH/IH/CNH/PMv3** solo para ejemplos y forma de catálogos reales.

Toda divergencia en [contradicciones.md](contradicciones.md).

## Ambientes y auth

Ver [facturas/README.md — Ambientes](../facturas/README.md#ambientes) y [Autenticación](../facturas/README.md#autenticación-y-cabeceras). Emisión con token; catálogos `GET /health/*` son tablas maestras (**O** OA, **C** **CH5** vs **PD**).

## Tipo de documento y operación salud

| Documento | `type_document_id` | Code DIAN | Clave emitida | Extensión salud | Tag | Fuente |
|-----------|-------------------|-----------|---------------|-----------------|-----|--------|
| FEV sector salud | **7** | 01 | CUFE (`XmlDocumentKey`) | Objeto `health` + catálogo `health.operation_type` | C | BF:209, IP:27, **CH1** |
| NC sector salud | **5** | 91 | CUDE | `health` (`SS-CUDE` usual) + `billing_reference` | O | CNH, BF:233 |
| ND sector salud | **4** | 92 | CUDE | Igual que NC | I | BF:234, **N** ejemplo ND salud en fuentes |

| `health.operation_type` | Uso resumido | Tag | Fuente |
|-------------------------|--------------|-----|--------|
| `SS-CUFE` | Acreditación FEV tipo 01 que comprueba recaudo; activa método de cálculo sector salud | O | PMv3, OA:15102 |
| `SS-CUDE` | Acreditación contingencia 03/04 o NC a FEV; activa método de cálculo | O | CNH, PMv3, OA:15099 |
| `SS-POS` | Acreditación documento equivalente POS; activa método de cálculo | O | PMv3, OA:15102 |
| `SS-SNum` | Acreditación factura talonario; activa método de cálculo | O | PMv3, OA:15102 |
| `SS-Recaudo` | Comprobante recaudo copagos/cuotas; **no** activa método de cálculo; **sin** `invoice_period` en XML | C | PMv3, BF:904, **CH3** |
| `SS-Reporte` | Reporte de referencias que comprueban recaudo de copagos, cuotas moderadoras o de recuperación ya contabilizados; **no** activa método de cálculo; **OA** exige extensión salud | C | PMv3, OA:15099, **CH11** |
| `SS-SinAporte` | Reporte sin aporte ni recaudo en dinero por parte de los afiliados; **no** activa método de cálculo; **OA** exige extensión salud | C | PMv3, OA:15099, **CH11** |

`operation_type_id` de facturación (tabla `GET /operation-type`, ids 1, 12, etc.) es un campo distinto de `health.operation_type` en FEV; en NC/ND salud `health.operation_type` es opcional porque rige `operation_type_id` (**O** BF:146-188, BF:894; catálogo PD:44).

## Flujo FEV sector salud

1. Token y resolución — [facturas/README.md](../facturas/README.md#flujo-de-emisión-manual).
2. Catálogos — `GET /health/*` ([endpoints.md](endpoints.md)); `GET /health/user-type` para tipo de usuario en RIPS (**N** si existe campo JSON en API, **CH8**).
3. Armar JSON — [payload.md](payload.md): raíz igual que FEV + `health` (+ `prepaid_payments` si hay recaudos).
4. `POST /invoice` — Misma ruta que FEV (**O** OA, IP).
5. Interpretar respuesta — [facturas/README.md — Interpretación](../facturas/README.md#interpretación-de-la-respuesta-de-emisión).
6. RIPS — Generar/validar JSON RIPS fuera de Matías; cuadrar montos con `health` (**N** endpoint de carga, **CH9**).
7. Post-aceptación — PDF/XML/correo: rutas de [facturas/endpoints.md](../facturas/endpoints.md) con `trackId` = CUFE.

### Nota crédito / débito salud

Mismo flujo que [notas/README.md](../notas/README.md#flujo-de-emisión-manual) con bloque `health` (típico `SS-CUDE`, `operation_type_id` **12** en NC con factura, **O** CNH). ND sector salud: **N** ejemplo oficial; usar **4** + `health` por analogía (**I**).

### Autoincremento

`POST /auto-increment/invoices` o rutas de notas sin `document_number`; PATCH tras rechazo — [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md), [notas/endpoints.md](../notas/endpoints.md).

## RIPS (interoperabilidad)

| Aspecto | Qué hace Matías | Tag | Fuente |
|---------|-----------------|-----|--------|
| Validación RIPS en API | No hay ruta documentada | N | OA (sin `/rips`), **CH9** |
| Vínculo factura↔RIPS | CUFE/CUDE de la FEV; montos `copayment`, `moderator_fee`, `shared_payments` deben coincidir con RIPS JSON | O | BF:957-965, PKH:3262 |
| Código prestador | 10 dígitos en XML (`provider_code`); 12 con sede solo en RIPS JSON | O | OA:15108, BF:895 |
| Concepto recaudo `05` | Solo RIPS JSON, no en XML FEV | O | PD:61 |
| Soportes | `download_attachments.arguments` puede nombrar archivos RIPS | O | BF:987 |

## Índice

| Archivo | Contenido |
|---------|-----------|
| [endpoints.md](endpoints.md) | Catálogos `/health/*` y rutas de emisión relacionadas |
| [payload.md](payload.md) | `health`, `prepaid_payments`, modos SS-*, ejemplos |
| [errores-y-reintentos.md](errores-y-reintentos.md) | Reglas FED/FAU, reintento, magic values |
| [contradicciones.md](contradicciones.md) | CH1–CH18, SH1–SH2 |