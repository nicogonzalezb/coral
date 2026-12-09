# Facturación electrónica de venta — API Matías (UBL 2.1 / DIAN Colombia)

Documentación **piloto** para agentes que implementen el adaptador del proveedor (crate `infra`) hacia Matías (LOPEZSOFT). Alcance: **factura electrónica de venta** (`type_document_id` **7**), emisión manual y autoincremento, consultas, PDF/XML, resoluciones y catálogos necesarios.

**Fuera de alcance:** nómina, documento soporte, POS (`20`), RADIAN, sector salud, webhooks, bulk, membresías, notas crédito/débito (`5`/`4`) salvo mención como área aparte.

## Leyenda de etiquetas

| Etiqueta | Significado |
|----------|-------------|
| [oficial] | Afirmación respaldada por fuentes Matías listadas al pie de cada sección |
| [inferido] | Deducción explícita (se indica el origen) |
| [verificado en sandbox] | Comportamiento probado en sandbox; no aparece o contradice parte de la documentación publicada |
| [no documentado] | No consta en las fuentes consultadas |

## Ambientes

| Ambiente | Base URL API | Etiqueta |
|----------|--------------|----------|
| Sandbox | `https://sandbox-api.matias-api.com/api/ubl2.1` | [oficial] |
| Producción | Entregada al contratar el servicio (`{{url}}` en docs) | [oficial] |
| URL fija de producción pública | — | [no documentado] |

Cuentas y tokens de sandbox y producción son independientes. [oficial]

Portal sandbox: `https://sandbox-auth.matias-api.com/` [oficial]

## Autenticación y cabeceras

En endpoints privados (emisión, documentos, resoluciones, estado):

```http
Authorization: Bearer TOKEN
Content-Type: application/json
Accept: application/json
```

| Cabecera | Notas | Etiqueta |
|----------|-------|----------|
| `Authorization` | OAuth2 (`POST /auth/login`) o PAT (`POST /tokens`) | [oficial] |
| `Accept: application/json` | Sin ella, 401/422 pueden responder HTML 302 en lugar de JSON | [oficial] |
| `?client_uuid=` | Casa de Software: operar en nombre de cliente | [oficial] |

Multi-tenant: `POST /invoice?client_uuid=UUID_CLIENTE` [oficial]

## Tipo de documento (factura de venta)

| Campo | Valor correcto FEV | Etiqueta |
|-------|-------------------|----------|
| `type_document_id` | **7** (code DIAN 01, CUFE-SHA384) | [oficial] en `docs_billing-fields.md`; [verificado en sandbox] en `GET /document-type` |
| Referencia obsoleta en web | Algunas páginas listan `type_document_id: 1` para FEV | [oficial] en `invoices-pos.md` pero contradice catálogo y sandbox |

Otros tipos (solo referencia): POS **20**, nota crédito **5**, nota débito **4**. [verificado en sandbox] + [oficial] en `docs_billing-fields.md`

Matías **no** expone catálogo de clientes ni de productos: cada emisión lleva `customer` y `lines` completos. [verificado en sandbox] (tarea piloto; coherente con ausencia de endpoints CRUD de terceros/ítems en OpenAPI para facturación)

## Flujo de emisión (manual)

1. **Token** — PAT recomendado para servidor a servidor. [oficial]
2. **Resolución** — `GET /resolutions` (o datos conocidos de sandbox). `resolution_number` + `prefix` identifican el rango. [oficial]
3. **Catálogos** — Públicos sin token (`GET /payment-means`, `GET /taxes`, etc.). Ver [endpoints.md](endpoints.md). [oficial]
4. **Armar JSON** — Reglas en [payload.md](payload.md). Incluir `uuid` v4 en raíz (idempotencia). [oficial]
5. **`POST /invoice`** — Consecutivo en `document_number` (sin prefijo). [oficial]
6. **Interpretar respuesta** — Ver siguiente sección. [oficial]
7. **Post-aceptación** — PDF (`graphic_representation` / `POST /documents/pdf/{trackId}`), XML, correo opcional. [oficial]

### Variante autoincremento

1. Mismo JSON que manual **sin** `document_number`. [oficial]
2. `POST /auto-increment/invoices` con `resolution_number` y `prefix`. [oficial]
3. Si rechazo DIAN: corregir y `PATCH /auto-increment/invoices/{uuid_envío}` (no nuevo POST). [oficial]

En sandbox, autoincremento **sin** `prefix` puede responder 404 de resolución activa; **con** `prefix` en body funciona y el consecutivo avanza solo. [verificado en sandbox]

## Interpretación de la respuesta de emisión

| Señal | Significado | Acción | Etiqueta |
|-------|-------------|--------|----------|
| HTTP **200** + `success: true` | La API procesó y la DIAN **respondió** | No asumir aceptación | [oficial] |
| `response.IsValid` = `"true"` y `StatusCode` = `"00"` | Documento **autorizado** | Persistir CUFE (`XmlDocumentKey`), adjuntos | [oficial] |
| `response.IsValid` = `"false"` | **Rechazo DIAN** (sigue HTTP 200) | Corregir payload; reemitir con **mismo** `document_number` | [oficial] |
| `StatusCode` = `"98"` | En validación en DIAN | Consultar estado; no cambiar consecutivo | [oficial] |
| HTTP **422** | Validación JSON **antes** de DIAN | Corregir `errors` | [oficial] |
| HTTP **409** / **503** / **500** + códigos | Concurrencia / incertidumbre | Ver [errores-y-reintentos.md](errores-y-reintentos.md) | [oficial] |

Campos útiles en aceptación: `uuid` (id del **envío** en Matías), `XmlDocumentKey` (CUFE), `response`, `XmlBase64Bytes`, `AttachedDocument`, `qr`, `pdf`, `warnings`. [oficial]

`warnings` no implica reenviar el documento a la DIAN. [oficial]

## Índice

| Archivo | Contenido |
|---------|-----------|
| [endpoints.md](endpoints.md) | Tabla de rutas, catálogos, query params |
| [payload.md](payload.md) | Campos `POST /invoice`, totales, ejemplo mínimo |
| [errores-y-reintentos.md](errores-y-reintentos.md) | HTTP, códigos, árbol de reintento, magic values sandbox |

## Fuentes (solo lectura, fuera del repo coral)

`openapi.json`, `ai/AGENTS.md`, `ai/SKILL.md`, `docs/docs_billing-fields.md`, `docs/invoices-pos.md`, `docs/queries-status.md`, `docs/docs_response-json.md`, `docs/autoincrement.md`, `docs/dian-resolutions.md`, `docs/public-dian.md`, `docs/docs_sandbox_magic-values.md`, `docs/docs_use-cases_common-errors.md`, `docs/intro-auth.md`, `sandbox-quickstart.postman_collection.json` (sección 3.1), `packs/troubleshooting-errors.md` (consultas parciales).

---

Fuentes de esta página: `ai/AGENTS.md`, `ai/SKILL.md`, `docs/intro-auth.md`, `docs/invoices-pos.md`, `docs/docs_billing-fields.md`, `docs/autoincrement.md`, `docs/docs_response-json.md`. Los hechos [verificado en sandbox] vienen de pruebas reales previas, no de documentación oficial.