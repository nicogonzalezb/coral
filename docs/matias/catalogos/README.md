# Catálogos DIAN públicos y utilidades — API Matías (UBL 2.1 / DIAN Colombia)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Documentación para agentes que implementen el adaptador del proveedor (crate `infra`) hacia Matías (LOPEZSOFT). Alcance: **tablas paramétricas DIAN** y catálogos del sistema **sin token**, **utilidades públicas** (dígito de verificación, números a letras), forma real de respuestas, **id** vs **code**, caché y ids frecuentes para coral.

**Fuera de alcance:** emisión y consulta de documentos ([facturas](../facturas/README.md), [notas](../notas/README.md), [documento-soporte](../documento-soporte/README.md)); autenticación ([autenticacion](../autenticacion/README.md)); configuración de empresa ([empresa-configuracion](../empresa-configuracion/README.md)); gestión de tasas de cambio por empresa (`GET /currency`, `GET /currency/all` con token, **CUR**); sector salud en profundidad (solo listado de rutas); nómina (`/ep/*`, solo listado).

## Tags y siglas de fuente

| Tag | Significado |
|-----|-------------|
| **O** | Oficial (documentación Matías) |
| **I** | Inferido (origen indicado en celda) |
| **S** | Verificado en sandbox por pruebas previas; detalle en [contradicciones.md](contradicciones.md) |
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
| QK | [docs/sandbox/quickstart.md](https://docs.matias-api.com/docs/sandbox/quickstart.md) |
| IA | [docs/endpoints/intro-auth.md](https://docs.matias-api.com/docs/endpoints/intro-auth.md) |
| ES | [docs/endpoints/email-sending.md](https://docs.matias-api.com/docs/endpoints/email-sending.md) |
| DI | [docs/intro.md](https://docs.matias-api.com/docs/intro.md) |
| GL | [docs/glossary.md](https://docs.matias-api.com/docs/glossary.md) |
| PMv3 | [Postman Documenter v3](https://documenter.getpostman.com/view/8699065/2s9YyvBLby) (respuestas reales de catálogos) |
| **CUR** | [docs/endpoints/currencies.md](https://docs.matias-api.com/docs/endpoints/currencies.md) (monedas con autenticación; distinto de `GET /currencies` público) |
| **TE** | [ai/packs/troubleshooting-errors.md](https://docs.matias-api.com/ai/packs/troubleshooting-errors.md) (errores HTTP por endpoint; integridad en `/company/*`, no rechazo DIAN en emisión) |
| **OV** | Evidencia previa del equipo en sandbox/producción, 2026-09/10 |

**Qué fuente manda** cuando difieren (igual que [facturas](../facturas/README.md)):

1. Comportamiento real en sandbox (**S**) para decidir implementación.
2. **OA** para rutas, métodos y códigos HTTP.
3. **BF** para qué campo del JSON de emisión referencia cada catálogo (`tax_id`, `city_id`, etc.).
4. **PD** para uso funcional de catálogos públicos.
5. **PMv3** para forma de respuesta cuando **OA** no define schema (ningún catálogo UBL en **OA**; solo las 2 utilidades tienen schema).
6. **PM** solo para ejemplos de petición.

Toda divergencia se registra en [contradicciones.md](contradicciones.md).

## Ambientes y base URL

| Uso | Base URL (sandbox) | Tag | Fuente |
|-----|-------------------|-----|--------|
| Catálogos UBL | `https://sandbox-api.matias-api.com/api/ubl2.1` | O | QK, OA |
| Utilidades auxiliares | `https://sandbox-api.matias-api.com/api` (sin `/ubl2.1`) | C | OA:1919, PD (**facturas:C10**) |

Producción: la URL la entrega Matías al contratar (**O**); no hardcodear host (**facturas:C11**). Evidencia **OV** (**S**, **2026-09-16**–**2026-10-02**): `https://api-v2.matias-api.com/api/ubl2.1` devolvió el mismo catálogo (**HTTP 200**); `api.matias-app.com` falló por DNS inexistente y `api.matias-api.com` por certificado TLS caducado (**S**, OV **2026-09-16**). Confirmar host vigente con soporte al contratar.

| Cabecera respuesta | Sandbox | Producción | Tag | Fuente |
|--------------------|---------|------------|-----|--------|
| `X-MATIAS-Environment` | `sandbox` | No observada en GET (**2026-10-02**) | O / S | QK:415, OV |

## Acceso

| Aspecto | Detalle | Tag | Fuente |
|---------|---------|-----|--------|
| Autenticación | No requiere `Authorization` en catálogos públicos | O | PD:3-5 |
| `client_uuid` | **OA** lo declara opcional en todos los GET públicos; **PD** dice que no hace falta | C | OA, PD (**CT2**, **notas:CN12**) |
| Cabeceras | `Accept: application/json` obligatorio en el adaptador (sin ella, **401**/**422** pueden responder **302** HTML y romper la detección de **401** al probar sin token) | O | AG:24, RJ:82-84 |

En el adaptador coral: **no** enviar token ni `client_uuid` a catálogos UBL públicos salvo prueba explícita en sandbox. Utilidades DV y números a letras: **PMv3** hereda Bearer; **OA**/**PD**/**QK** las tratan como públicas (**CT4**, **CT5**) — probar sin token y, si **401**, reintentar con Bearer.

## Patrón de respuesta (catálogos UBL)

**PD:8-20** muestra un esquema simplificado `id`, `code`, `name`. En **PMv3**, la mayoría de catálogos UBL de facturación, ubicación, salud y RADIAN usan `dataRecords.data[]` con campos distintos por fila (**CT1**); los siete `GET /ep/*` listados abajo responden `{ success, records[], total }`; `/claim-concepts` y los cinco `GET /health/*` devuelven filas solo con `code` y `description` (sin `id`). En las 31 respuestas guardadas de «Referenciadas DIAN» en **PMv3** aparece `success: true` a nivel raíz.

| Elemento | Detalle | Tag | Fuente |
|----------|---------|-----|--------|
| Envoltorio UBL | `{ "dataRecords": { "data": [ … ] }, "success": true }` (no aplica a `/ep/*`, ni a la forma mínima de `/health/*` y `/claim-concepts`) | C | PD, PMv3 (**CT1**) |
| Paginación | No hay `page` / `per_page` en **OA** para estos GET | N | OA |
| Errores | Misma familia HTTP que el resto de la API; 429 posible (90 req/min global, **RJ** vía facturas) | I | RJ |

Detalle por endpoint: [endpoints.md](endpoints.md) y [payload.md](payload.md).

## id vs code en emisión

| Regla | Detalle | Tag | Fuente |
|-------|---------|-----|--------|
| Campos `*_id` del body | Casi siempre el **id** de la fila del catálogo Matías, no el `code` DIAN; tipo string o int según campo (**CT15**, **facturas:C5**) | C | BF, PMv3 |
| Excepciones | `discrepancy_response.response_id` en notas: puede ser `id` o `code` del catálogo (**N**); ver [notas/contradicciones.md](../notas/contradicciones.md) (**notas:CN10**) | N | notas:CN10 |
| `code` DIAN | Útil para depuración y validación contra Anexo Técnico; persistir el **id** que exige Matías | I | PMv3, BF |

## Caché recomendado (adaptador coral)

| Catálogo | TTL sugerido | Invalidación | Tag | Fuente |
|----------|--------------|--------------|-----|--------|
| Países, departamentos, ciudades, unidades, tipos documento, impuestos, medios de pago | 24 h – 7 días | Reinicio de versión API o fallo «id inexistente» en emisión | I | Tamaño estable en PMv3 |
| `GET /currencies` | 24 h | Tras ver **facturas:C12** / **CT7**; clave de caché debe incluir **host (ambiente) y empresa** | C | CUR:68-72, PMv3 (**CT7**) |
| `GET /correction-notes` | 12 h | Cambios normativos; enlazar [notas](../notas/README.md) | I | notas:CN10 |
| Utilidades DV / letras | Sin caché o por petición | — | I | Función pura |

Prefetch al arranque del worker: document-type, taxes, identity-documents, payment-methods, payment-means, countries, quantity-units. Sin token el cupo de 90 req/min es **por IP** (**RJ:48**): serializar esas peticiones (no lanzar las siete en paralelo) y cachear en una sola réplica tras el primer arranque OK.

`GET /currencies` sin token es catálogo de referencia; **BF:297** exige moneda habilitada en cuenta pero remite al público `/currencies`; monedas asignadas y tasas por empresa: `GET /currency` (token, **CUR:68-76**).

## Ids frecuentes (PMv3 / sandbox; no fijar en código)

Valores de la respuesta real referenciada en **PMv3**; el ambiente puede variar en monedas. Confirmar siempre con `GET` del sandbox activo (**ST1**–**ST3**).

| Uso coral | Campo emisión | id (PMv3) | code / nota | Tag | Fuente |
|-----------|---------------|-----------|-------------|-----|--------|
| FEV | `type_document_id` | **7** | `01` CUFE-SHA384; no usar id `1` de ejemplos **BF** (**CT14**, **facturas:C1**) | S | PMv3, OV (**2026-09-16**) |
| Exportación FEV | `type_document_id` | **8** | `02` CUFE-SHA384 | S | PMv3, OV (**2026-09-16**) |
| Contingencia facturador | `type_document_id` | **9** | `03` CUDE-SHA384 | S | PMv3, OV |
| Contingencia DIAN | `type_document_id` | **10** | `04` CUFE-SHA384 | S | PMv3, OV |
| DS | `type_document_id` | **11** | `05` CUDS-SHA384 | S | PMv3, OV |
| Eventos | `type_document_id` | **12** | `96` CUDE-SHA384 | S | PMv3, OV |
| Nómina | `type_document_id` | **13** | `102` CUNE-SHA384 | S | PMv3, OV |
| Nota ajuste nómina | `type_document_id` | **14** | `103` CUNE-SHA384 | S | PMv3, OV |
| Nota ajuste DS | `type_document_id` | **15** | `95` CUDS-SHA384 | S | PMv3, OV |
| NC / ND | `type_document_id` | **5** / **4** | `91` / `92` | O | PMv3, notas:SN1 |
| POS | `type_document_id` | **20** | `20` | O | PMv3 |
| NC POS | `type_document_id` | **94** | `94` CUDE-SHA384 | S | PMv3, OV |
| ND POS | `type_document_id` | **93** | `93` CUDE-SHA384 | S | PMv3, OV |
| Attached document | `type_document_id` | **99** | `999` CUDS-SHA384 | S | PMv3, OV |
| IVA línea | `tax_id` | **1** | `01` | O | PMv3, BF |
| ReteIVA / ReteRenta / ReteICA | `tax_id` | **5** / **6** / **7** | `05`/`06`/`07`; informativas, no restan `payable_amount` (**BF:1537**); ReteICA no en DS (**BF:1539**) | O | PMv3, BF:1535-1539 |
| Contado / crédito | `payment_method_id` | **1** / **2** | `1` / `2` | O | PMv3, BF:636 |
| Efectivo | `means_payment_id` | **10** | `10` | O | PMv3, BF:638 |
| NIT adquiriente | `identity_document_id` | **3** | `31` (NIT) | O | PMv3 (**CT6**, facturas:C13) |
| CC | `identity_document_id` | **1** | `13` | O | PMv3 |
| Persona jurídica / natural (emisión) | `type_organization_id` | **1** / **2** | `1` Jurídica; `2` Persona natural (**BF:1009**) | O | PMv3, BF |
| Régimen contable cliente | `tax_regime_id` | **2** | No responsable IVA (**BF:1010**) | O | PMv3, BF |
| Responsabilidad fiscal cliente | `tax_level_id` | **5** | `R-99-PN` (**BF:1011**) | O | PMv3, BF |
| Precio referencia línea | `reference_price_id` | **1** | default línea (**BF:1234**) | O | PMv3, BF |
| Colombia | `country_id` | **45** | `CO` (`abbreviation_A2`) | O | PMv3, CE:426 |
| COP / USD (catálogo) | `currency_id` | **272** / **188** | ISO en `CurrencyISO` | C | PMv3, BF, **CT7**, facturas:C12 |
| Unidad «mutuamente definido» | `quantity_units_id` | **1093** | `ZZ` | O | PMv3, BF:1232 |
| Estándar contribuyente (ítem) | `type_item_identifications_id` | **4** | `999`; obligatorio en `lines[]` (**CT16**) | S | PMv3, BF, OV (**2026-09-17**) |
| Descuento línea / pie | `discount_id` (allowance) | **1** / **2** | `0` / `1` | O | PMv3 |
| Operación estándar FEV | `operation_type_id` | **1** | `10` | O | PMv3, BF |
| Residente (DS) | `operation_type_id` | **9** | `10` | O | PMv3, BF:170 |
| Proveedor no residente | `operation_type_id` | **10** | `11`; exige `payment_exchange_rate` (**BF:171**) | O | PMv3, BF:170-171 |
| Nota crédito → FEV | `operation_type_id` | **12** | `20` | O | PMv3, BF:178, [notas](../notas/README.md) (**notas:CN5**) |
| Nota débito → FEV | `operation_type_id` | **14** | `30` | O | PMv3, BF:180, **notas:CN5** |
| NC sin referencia FE | `operation_type_id` | **15** | `22` | O | PMv3, BF:181, **notas:CN5** |
| ND sin referencia FE | `operation_type_id` | **16** | `32` | O | PMv3, BF:182, **notas:CN5** |

Solo existe la ruta singular `GET /document-type` (**O** OA:11822); `/document-types`, `/type-documents` y `/typedocuments` devolvieron **404** (**S**, **2026-09-16**, OV).

El catálogo `GET /document-type` expone 15 filas activas en sandbox (**ST4**, OV **2026-09-16**); el id `1` de ejemplos **BF** no está en esa lista (**CT14**).

Notas sobre documento referenciado: para POS (**id** **20**) el catálogo expone tipos propios **94**/**93**; elegir el tipo de nota según el documento referenciado (**I**; **notas:SN2** no prohíbe **5**/**4** ni lo probó en emisión). Ver [notas](../notas/README.md).

Campos extra en `GET /document-type` (**PMv3**): `prefix` sugerido (`fv`, `fvex`, `FCF`, `FCDIAN`, `de`, `nc`, `nd`, `ndac`, `ndad`, `nas`, `ds`, `nie`, `niae`, `ar`, `ad`), `invoice` y `apply_notes` por fila (p. ej. POS **20** `apply_notes=1`; NC/ND POS **94**/**93** `invoice=0`, `apply_notes=0`; nota ajuste DS **15** `apply_notes=0`).

No usar el `prefix` sugerido en `GET /document-type` como prefijo autorizado de resolución DIAN (**S**, OV; **notas:SN4**, **facturas:S2**).

`GET /company` (con token) devuelve ids de perfil como enteros (`type_organization_id`, `tax_regime_id`, `tax_level_id`, `city_id`, …) aunque en emisión a veces se envíen strings (**CT15**, OV **2026-09-17**).

## Flujo en el adaptador

1. Tras configurar empresa (opcional), **precargar** catálogos estables (tabla anterior).
2. Resolver **ids** en runtime al armar `customer`, `lines`, `payments`, `tax_totals`.
3. Para **NIT**: opcionalmente `GET /digit-verification?Number=` (base `/api/`) antes de validar localmente (**O** OA, **CT4** solo para el alias `/dv/{nit}`).
4. Para leyenda PDF: `GET /numbers-to-letters` (**CT5**, **facturas:C16**).
5. Motivos de nota crédito/débito: [notas/endpoints.md](../notas/endpoints.md) (`GET /correction-notes`), no duplicar aquí.

## Catálogos fuera de este documento (solo lista)

| Grupo | Rutas | Notas | Tag | Fuente |
|-------|-------|-------|-----|--------|
| Nómina `/ep/*` | `adjustment-note-type`, `contract-type`, `disability-type`, `extra-hours`, `payroll-period`, `worker-type`, `worker-subtype` | **PMv3** además alias sin guión (`/ep/adjustmentnotetype`, `contracttype`, …) (**N**, fuera de alcance) | O | OA, PD:63-73, PMv3 |
| Salud `/health/*` | `user-type`, `contracting`, `coverage`, `collection-concepts`, `invoice-without-contract-justifications`, `operation-types` | Fuera de alcance funcional | O | OA, PD:54-61 |
| RADIAN | `GET /claim-concepts` | Reclamos evento 031 | O | OA, PMv3 |
| Impuestos extra | `GET /tax-rates` | Tarifas; ausente en **PMv3** | N | OA |

## Índice

| Archivo | Contenido |
|---------|-----------|
| [endpoints.md](endpoints.md) | Todas las rutas del área |
| [payload.md](payload.md) | Campos de respuesta, queries, ejemplos |
| [errores-y-reintentos.md](errores-y-reintentos.md) | HTTP, rate limit, reintento en catálogos |
| [contradicciones.md](contradicciones.md) | CT1–CT16, ST1–ST5 |