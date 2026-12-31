# Empresa y configuración previa a emitir — API Matías (UBL 2.1 / DIAN Colombia)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Documentación para agentes que implementen el adaptador del proveedor (crate `infra`) hacia Matías (LOPEZSOFT). Alcance: **datos fiscales de empresa**, **Casa de Software** (sub-cuentas), **resoluciones DIAN** y sincronización de rangos, **software DIAN** (habilitación), **certificado digital**, **monedas** y **checklist** antes de la primera emisión.

**Fuera de alcance:** autenticación y tokens ([autenticacion](../autenticacion/README.md)); emisión y consulta de documentos ([facturas](../facturas/README.md)); plantillas PDF (`/company/templates/*`); ajustes de reportes (`/settings/reports*`) y marca de correo (`/settings/email-branding*`); membresías y cuotas (solo mención en stats de cliente).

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
| QS | [docs/endpoints/queries-status.md](https://docs.matias-api.com/docs/endpoints/queries-status.md) |
| AI | [docs/endpoints/autoincrement.md](https://docs.matias-api.com/docs/endpoints/autoincrement.md) |
| DR | [docs/endpoints/dian-resolutions.md](https://docs.matias-api.com/docs/endpoints/dian-resolutions.md) |
| RJ | [docs/response-json.md](https://docs.matias-api.com/docs/response-json.md) |
| MV | [docs/sandbox/magic-values.md](https://docs.matias-api.com/docs/sandbox/magic-values.md) |
| CE | [docs/use-cases/common-errors.md](https://docs.matias-api.com/docs/use-cases/common-errors.md) |
| AG | [ai/AGENTS.md](https://docs.matias-api.com/ai/AGENTS.md) |
| SK | [ai/matias-api-skill/SKILL.md](https://docs.matias-api.com/ai/matias-api-skill/SKILL.md) |
| PM | [sandbox-quickstart.postman_collection.json](https://docs.matias-api.com/sandbox-quickstart.postman_collection.json) |
| PMv3 | [Postman Documenter v3](https://documenter.getpostman.com/view/8699065/2s9YyvBLby) |
| QK | [docs/sandbox/quickstart.md](https://docs.matias-api.com/docs/sandbox/quickstart.md) |
| IA | [docs/endpoints/intro-auth.md](https://docs.matias-api.com/docs/endpoints/intro-auth.md) |
| DI | [docs/intro.md](https://docs.matias-api.com/docs/intro.md) |
| **OV** | Evidencia previa del equipo (2026-09/10); filas **S** fechadas en [contradicciones.md](contradicciones.md) |
| **CM** | [docs/endpoints/company.md](https://docs.matias-api.com/docs/endpoints/company.md) |
| **SW** | [docs/endpoints/dian-software.md](https://docs.matias-api.com/docs/endpoints/dian-software.md) |
| **DC** | [docs/endpoints/digital-certificate.md](https://docs.matias-api.com/docs/endpoints/digital-certificate.md) |
| **CY** | [docs/endpoints/currencies.md](https://docs.matias-api.com/docs/endpoints/currencies.md) |
| **TC** | [docs/sandbox/test-cert.md](https://docs.matias-api.com/docs/sandbox/test-cert.md) |

Siglas adicionales en [facturas/README.md](../facturas/README.md) (IP, PD, ES, GL) no se usan en esta sección.

**Qué fuente manda** cuando difieren (igual que [facturas](../facturas/README.md)):

1. Comportamiento real en sandbox (**S**) para decidir implementación.
2. **OA** para rutas, métodos, códigos HTTP y nombres de schema.
3. **CM/DR/SW/DC/CY** para campos, mensajes y flujos operativos (el schema **OA** suele ser incompleto o distinto).
4. **AG/SK** para idempotencia en emisión (esta sección enlaza; no repite).
5. **RJ/CE/QS** para errores transversales y `validation_state`.
6. **PM/PMv3** solo para contrastar respuestas reales.

Toda divergencia se registra en [contradicciones.md](contradicciones.md).

## Ambientes

Ver [facturas/README.md — Ambientes](../facturas/README.md#ambientes). Sandbox: base `https://sandbox-api.matias-api.com/api/ubl2.1`. Producción: la URL se entrega al contratar (**O**); no está fijada en **OA**. Evidencia **OV** (**2026-09-16**–**2026-10-02**, tag **S**): `https://api-v2.matias-api.com/api/ubl2.1` respondió **200** en producción (incl. catálogo público); `api.matias-app.com` no resuelve DNS; `api.matias-api.com` tuvo certificado TLS vencido (ver [facturas:C11](../facturas/contradicciones.md), [facturas:S4](../facturas/contradicciones.md)). Producción (**OV** **2026-10-02**): peticiones autenticadas **200** sin cabecera `X-MATIAS-Environment` (en sandbox sí llega `sandbox`). No hardcodear host de producción: confirmar con soporte al contratar.

| Aspecto | Producción | Sandbox | Tag | Fuente |
|---------|------------|---------|-----|--------|
| Cuentas y tokens | Contrato; URL `{{url}}` | Gratis; cuenta independiente | O | QK, DI |
| Certificado de firma | ONAC / `.p12` real | Test Cert auto-asignado (**SG1**) | O | TC, QK |
| `GET /numbering-range` | Sync solo con software `environment_id` **1** y `sync` activo (**DR:151**); default `sync=1` escribe | **403** `NOT_AVAILABLE_IN_SANDBOX` o **500** sin software (**SG6**) | O | OA, QK, DR |
| Resoluciones de prueba | Portal DIAN + sync (`environment_id` **1**) o `POST /resolutions` manual | `POST /resolutions` manual; preaprovisionadas (**SG5**) | O | DR, QK |
| Tasas `GET /currency/change*` | Proveedor externo | Factor fijo **1.0** × `quantity` (**CG29**) | O | CY |
| Habilitación DIAN (`run-test`) | Set real; exige `testsetid` (**SW:514, 536**) | Misma API; DIAN simulada en emisión | O | SW, QK |
| Catálogo tipos documento | `GET /document-type` singular (**CG30**) | Igual | S | OV |

Producción bloquea el Test Cert del sandbox (`CertificateFingerprintGuard`, **O** TC).

## Autenticación y `client_uuid`

Ver [autenticacion/README.md](../autenticacion/README.md) y [facturas/README.md — Autenticación](../facturas/README.md#autenticación-y-cabeceras). En todos los endpoints de esta sección:

```http
Authorization: Bearer TOKEN
Content-Type: application/json
Accept: application/json
```

| Mecanismo | Uso | Tag | Fuente |
|-----------|-----|-----|--------|
| `?client_uuid=` | Casa de Software: operar sobre empresa cliente (resoluciones, software, certificado, monedas, `GET/PUT /company`) | O | CM, DR, SW, DC, CY |
| `client_uuid` en rutas `/company/customers/{uuid}…` | El cliente es el `{uuid}` del path; **no** enviar `client_uuid` ni `companyId` en query en `/company/customers*` — cambia la empresa actuante y puede aplicar la operación sobre otra empresa | O | CM:404-406 |

Relación cliente inactiva → **403** al usar `client_uuid` en configuración (**O** CM).

## Decisiones coral (adaptador e infra)

| Tema | Decisión | Tag | Fuente |
|------|----------|-----|--------|
| Compradores y productos | Catálogos en BD propia; `/company/customers` solo sub-cuentas emisoras | S | OV, **CM** |
| Credenciales Matías | Persistir `matias_client_uuid` y token cifrado por empresa; excluirlos de APIs de perfil (p. ej. `GET /me`) | S | OV |
| Cliente HTTP | URL base fija por ambiente; montos `Decimal` finitos ≥ 0; sin `float`; deshabilitar redirects; **POST** con **5xx**/**3xx**/**408**/**409**/red → estado desconocido sin reintento ciego | S | OV, AG |
| MATICERTS | API aparte (`api.maticerts.com` / sandbox); PAT propio; compra de certificado **no** otorga suscripción documental Matías; `GET /pricing` **401** sin PAT; pedido **200**; emisión automática ~4s; KYC humano; mezcla id numérico/UUID en descarga; PIN purgado **410** | S | OV |
| Membresía sin plan pagado | `plan_name` «SIN SUSCRIPCIÓN» puede coexistir con cuota documental (p. ej. 100 docs) — no equivale a bloqueo | S | OV |
| Stats cliente | `subscription` puede ser `CUENTA MAESTRA`; no bloquear emisión del cliente por plan FREE propio mientras la relación Casa de Software esté activa (**O** **CM:543-545**) | O | CM |

## Checklist antes de emitir (orden operativo)

Orden recomendado para coral (después de tener cuenta y token; token al final porque solo autentica el resto):

| Paso | Qué validar / configurar | Endpoints clave | Tag | Fuente |
|------|--------------------------|-----------------|-----|--------|
| 0 | Resoluciones ya existentes antes de dar de alta otra | `GET /resolutions?active=1` (luego `POST /resolutions` solo si falta) | S | **SG5**, DR |
| 1 | Resolución **activa** y **vigente** para el `type_document_id` del documento | `GET /resolutions`; alta sandbox: `POST /resolutions` | O | DR, QK, [facturas](../facturas/README.md) |
| 2 | Software DIAN `type_id` acorde al documento (`1` facturación/notas FEV) | `GET /software`; alta: `POST /software` | O | SW |
| 3 | Certificado vigente (sandbox: Test Cert **SG1**; prod: `.p12` del NIT emisor) | `GET /certificate`; `GET /certificate/expiration/{dni}` | O | DC, TC |
| 4 | Token PAT u OAuth2 con cabecera `Accept: application/json` | [autenticacion](../autenticacion/README.md) | O | IA, AG |

Producción adicional (**O** DR, SW; evidencia **OV** en **SG5**–**SG7**):

- Habilitación por tipo de documento (**2026-10-01**, **OV**): modo DIAN «Software propio» exige `.p12` propio, SoftwareID/PIN y habilitar cada tipo por separado; superar el set FEV (30 facturas, 10 ND y 10 NC) **no** habilita POS ni documento soporte.
- Certificado producción: planes de pago incluyen cupos en MATICERTS (**O** **DC:20-26**); no hay endpoint para «recibir» cupos (asignación automática); plan Arrendamiento sin cupos; Casa de Software solo en primera compra (**DC:23-24**). Endpoints MATICERTS **no** están en fuentes UBL oficiales (**N**; ver tabla decisiones coral).
- `GET /numbering-range` (default `sync=1`, **DR:146**): asociar antes el prefijo al SoftwareID en MUISCA («Facturando Electrónicamente → Asociar prefijos»); fila nueva usa `initial_number` del `FromNumber` DIAN (**DR:153**) — evidencia **OV** importó con **1** (**CG26**); reactiva resoluciones `active:0` vigentes en DIAN.
- Tras sincronizar resolución real, la de prueba `18760000001` con el mismo prefijo puede seguir activa: desactivarla o enviar siempre `resolution_number` (**2026-10-02**, **OV**).
- `GET /software` en prod expone `environment_name` (**OV**); `GET /software/test/{id}` puede mostrar `FINISHED` en el primer proceso aunque existan intentos previos fallidos, sin SOAP `IsValid` (**OV**).

Moneda extranjera: la moneda debe estar habilitada en la cuenta del proveedor antes de emitir en USD/EUR; si no, el documento se rechaza (**O** **BF:297**; ver [facturas/contradicciones.md — C12](../facturas/contradicciones.md)).

### Resolución en emisión

Matías elige la resolución por **`type_document_id`** + **`resolution_number`** + **`prefix`** en emisión manual o autoincremento (**O** **AI:30-31**, **BF:61-66**; **DR:19** solo menciona `type_document_id`). Resumen FEV en [facturas/endpoints.md](../facturas/endpoints.md#resoluciones-dian); detalle en [endpoints.md](endpoints.md) y [payload.md](payload.md).

| Campo resolución | Rol | Tag | Fuente |
|------------------|-----|-----|--------|
| `type_document_id` | Debe coincidir con el del documento (`7` FEV, `5`/`4` notas, etc.) | O | DR |
| `resolution_number` | Identificador DIAN; en body de emisión | O | DR, BF |
| `prefix` | Prefijo autorizado; matriz **BF** y consultas pueden mostrar prefijo concatenado en respuestas | O | DR, QS, BF |
| `document_number` (emisión manual) | Consecutivo entero **sin** prefijo en el body (**O** **BF:117-119**); el prefijo concatenado aparece en respuestas/consultas | O | BF |
| `initial_number` | Consecutivo desde el que cuenta la plataforma; al sincronizar DIAN se conserva si ya existía | O | DR |
| `technical_key` | Clave técnica CUFE (FEV); opcional en manual si la DIAN no la exige | O | DR |
| `range_from` / `range_up` | Límites numéricos del rango autorizado | O | DR |
| `date_from` / `date_up` | Vigencia calendario (`YYYY-MM-DD`); `date_up` cubre hasta fin del último día (**23:59:59**), permitiendo emitir en la fecha de vencimiento | O | DR |
| Consecutivo «actual» | Campo `next_consecutive`: **C** — oficial no lo define; evidencia **OV** devolvió prefijo y no avanza tras emitir (**CG12**); no usar para numerar; autoincremento reserva atómicamente (**O** AI) | C | AI, **CG12** |

Valores `1` y `3` en `type_document_id` de resolución **no** sirven para emisión (**O** DR).

## Flujo Casa de Software (resumen)

1. Cuenta principal `DEVELOPER`: `POST /register` ([autenticacion](../autenticacion/README.md)).
2. `GET /company` → `uuid` propio para `POST /company/{uuid}/customer`.
3. Crear cliente → guardar `dataRecords.uuid` como `client_uuid`.
4. Configurar cliente con `?client_uuid=` en resoluciones, software, certificado.
5. Deshabilitar: `DELETE /company/customers/{uuid}`; revierte `POST …/enable` (**O** CM).

Verificado en sandbox **2026-12-31** (**S**): correo de la sub-cuenta (**SG8**), alta y listado (**SG9**) y numeración independiente (**SG10**), en [contradicciones.md](contradicciones.md). En coral, reintentar la conexión de una empresa ya conectada no llama a Matías (**S**).

## Índice

| Archivo | Contenido |
|---------|-----------|
| [endpoints.md](endpoints.md) | Rutas empresa, clientes, resoluciones, software, certificado, monedas, habilitación |
| [payload.md](payload.md) | `records`, campos por recurso, enums, ejemplos |
| [errores-y-reintentos.md](errores-y-reintentos.md) | HTTP, certificado, resoluciones, habilitación, `CERTIFICATE_EXPIRED` |
| [contradicciones.md](contradicciones.md) | CG1–CG30, SG1–SG10 |