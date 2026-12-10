# Errores y reintentos — catálogos y utilidades

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Catálogos públicos **no** participan en idempotencia de emisión (`uuid`, warnings `ALREADY_AUTHORIZED_*`, PATCH autoincrement). Esas reglas viven en [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md) y [notas/errores-y-reintentos.md](../notas/errores-y-reintentos.md).

## HTTP aplicable

| HTTP | En catálogos | Acción adaptador | Tag | Fuente |
|------|--------------|------------------|-----|--------|
| **200** | Lista o utilidad OK | Parsear `dataRecords` o cuerpo utilidad | O | PD, PMv3 |
| **400** | Parámetro inválido en catálogo/utilidad | Corregir query; no reintentar igual | N | — |
| **401** | No debería aparecer sin token en catálogo público | Revisar si se envió `Authorization` por error; cuerpo sin `success` (`message` solo) | I | PD, RJ:90 |
| **404** | Alias `/dv/{nit}`; variantes plurales de tipo documento | **404** no verificado en `/dv/{nit}` (**PD:132**, **OA** sin ruta). En sandbox, `/document-types`, `/type-documents` y `/typedocuments` devolvieron **404** (**S**, OV **2026-09-16**) | S | PD:132, OA (**CT4**), OV (**2026-09-16**) |
| **422** | Validación (p. ej. JSON de emisión; **por analogía** en query de utilidades) | Corregir tipos (`number` en letras); cuerpo `message` + `errors`, sin `success` | I | RJ:47,90 |
| **429** | Rate limit global (**90**/min; sin token, **por IP**, **RJ:48**) | Respetar `Retry-After`; si falta, backoff exponencial (**I**/**N**: 60 s solo como criterio propio, no **RJ**). Cuerpo solo `message`, sin `success`. **OA:504-507** documenta `Retry-After` en `POST /bulk/documents` (analogía; ninguna ruta pública declara **429** en **OA**) | I | RJ:48,90,94, OA:504-507 |
| **5xx** | Fallo transitorio | Reintento **seguro** GET (sin efecto lateral) | I | RJ |

Tabla HTTP general: [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md).

## Reintento seguro en catálogos

| Operación | Idempotencia | Estrategia | Tag | Fuente |
|-----------|--------------|------------|-----|--------|
| Cualquier `GET` de catálogo | Sí (solo lectura) | Reintentar 429/503 con backoff exponencial acotado | I | RJ |
| `GET /digit-verification` | Sí | Mismo `Number` → mismo DV | O | OA |
| `GET /numbers-to-letters` | Sí | Mismos query → mismo texto | O | PD |
| Prefetch al arranque | — | Si falla, degradar emisión hasta resolver ids críticos | I | README |

No aplican: **409** por `uuid` duplicado, **503** `DIAN_STATUS_UNAVAILABLE` de emisión, ni **PATCH** autoincrement.

## Errores al usar ids de catálogo en emisión

### HTTP 400 — integridad en `/register` y `/company/*` (no emisión DIAN)

| Síntoma | Causa probable | Acción | Tag | Fuente |
|---------|----------------|--------|-----|--------|
| **400** mensaje de BD | `city_id` o `country_id` inexistente al crear cliente o actualizar empresa | Refrescar catálogos; validar ids antes de `PUT /company` o `POST /company/.../customer` | O | TE:322,622, RJ:92 |

En `PUT /company/{uuid}`, `country_id` debe ser entero **45** (no `"45"`) para recalcular DV (**TE:200**).

### HTTP 200 — rechazo DIAN por catálogo o reglas (emisión)

La API responde **HTTP 200**, `success: true` y `response.IsValid: "false"` (no **422**) cuando el JSON pasó validación Matías pero la DIAN rechaza por catálogo, aritmética o reglas (**RJ:309**).

| Síntoma | Causa probable | Acción | Tag | Fuente |
|---------|----------------|--------|-----|--------|
| Rechazo DIAN por país | `country_id` no alineado con ISO DIAN | `GET /countries` (**PD:51**; DSAJ17b en DS) | O | PD, CE |
| Moneda rechazada | `currency_id` no habilitado en cuenta | `GET /currencies` + configuración **CUR** | C | facturas:C12, **CT7** |
| NIT / DV inconsistente | DV calculado mal | `GET /digit-verification` o algoritmo **AG** (**facturas:C17**) | C | CE, AG |

## Límites

| Límite | Valor | Tag | Fuente |
|--------|-------|-----|--------|
| Rate limit API | 90 peticiones/minuto (global) por defecto; sin token, conteo **por IP** | O | RJ:48 |
| Cabeceras rate limit | Sandbox devuelve `X-RateLimit-Limit: 90` y `X-RateLimit-Remaining` en **200**; `remaining` subió de 84 a 88 en minutos (ventana corta, no cuota diaria) | S | OV (**2026-09-17**) |
| Tamaño de catálogos | Lista completa en una respuesta (sin paginación en **OA**) | N | OA |

Caché recomendado: [README.md](README.md#caché-recomendado-adaptador-coral).