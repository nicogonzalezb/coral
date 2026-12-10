# Endpoints — POS (20) y equivalentes 25 / 60

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Rutas relativas a `https://sandbox-api.matias-api.com/api/ubl2.1` (sandbox) o `{{url}}` (producción). Prefijo `/api/ubl2.1` omitido como en la documentación Matías. Llamar a la API con base sin ese prefijo devolvió HTTP **302** HTML hacia la raíz, no JSON **404** (**S** **SP11**, OV **2026-09-17**).

Consulta, PDF, XML, estado, correo, `DELETE` no validados: [facturas/endpoints.md](../facturas/endpoints.md) (`trackId` = **CUDE** del POS, **O** GL:121, QS:430).

## Emisión manual

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| POST | `/invoice` | POS (`20`), cine (`25`) o SPD (`60`) vía mismo body que FEV | Body [payload.md](payload.md); query `client_uuid` opcional | 200: `uuid`, `XmlDocumentKey` (CUDE si 20), `response`; 402/409/422/503 según OA para `/invoice` | O | OA:1469, IP:271, BF |

- **OA** resume el path como «Factura Electrónica» pero el schema `InvoiceRequest` acepta `type_document_id` **20** (**C** **CP4**).
- Misma semántica de `warnings`, regla 90, `409` por `uuid` y `DOCUMENT_IN_*` que el resto de emisión (**O** IP:322-435).
- Tipos **25** y **60**: **BF:250-262** los marca 🔜 inactivos; **IP** solo describe `POST /invoice` + id (**C** **CP8**). **PMv3** (carpeta Documentos equivalentes) incluye cuerpos con esos ids como ejemplo no normativo; no emitir en coral hasta activación en catálogo.

## Autoincremento POS

| Método | Ruta | Propósito | Requerido | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|-----------|-------------------|-----|--------|
| POST | `/auto-increment/pos-documents` | POS; Matías asigna consecutivo | Como manual **sin** `document_number`; `resolution_number`, `prefix` si aplica; `type_document_id` **20** | 200; **400** `uuid` ya usado (**O** AI:65); **404** sin resolución (**O** AI:50); **409** rango agotado (**O** AI:59); OA solo declara **200** (**C** **CP5**) | C | OA:1352, AI:192, BF |
| PATCH | `/auto-increment/pos-documents/{uuid}` | Reenvío POS autoincrement no validado | `{uuid}` = `uuid` del **envío**; body corregido sin `document_number` | 200; errores de reenvío en **AI**; OA solo **200** (**C** **CP5**) | C | OA:1074, AI:291 |

- `document_number` en POST autoincrement → **422** (**O** AI:41-48, **facturas:C18**).
- **PM** carpetas 9.1–9.3, 3.12, 3.14 y 9.4/9.5 envían `document_number` a rutas `/auto-increment/pos-*` (**C** **CP11**); no copiar esos ejemplos.
- **AI:202** agrupa bajo el mismo bloque notas POS (94/93) con rutas `credit-notes`/`debit-notes`; eso es **nota**, no documento **20** (**notas:CN7**).
- **PM** carpeta 3.12 envía magic POS y `document_number` a `/auto-increment/pos-documents` (**O** PM, **CP11**); **PM** 3.14 mezcla tipo 94 en esa ruta (**notas:CN7**).

## Reenvío por historial (no PATCH)

| Método | Ruta | Propósito | Tag | Fuente |
|--------|------|-----------|-----|--------|
| POST | `/documents/{uuid}/resend` | Reconstruye envío POS desde historial; sin body; fuerza PDF/correo | O | OA:7438, AI:303-325 |

No reemplaza `PATCH` tras autoincremento rechazado. Si el reenvío se transmite a la DIAN, genera **CUDE nuevo** (no conserva fecha/hora originales) (**O** AI:319-321). No incluye `additional_data`, `customer.extra_data` ni `lines[].extra_data`; sí `shareholders` y `payable_rounding_amount` (**O** AI:323-324). Errores «en cola» / ya validado: **AI:338-340**.

## Resoluciones y numeración POS

Mismas rutas que facturas. El rango debe coincidir con el `type_document_id` emitido (**O** DR:18-31).

| Método | Ruta | Uso POS | Detalle | Tag | Fuente |
|--------|------|---------|---------|-----|--------|
| GET | `/resolutions` | Listar rangos `20` | Filtros `query` (prefijo, número resolución, nombre), `active`, `limit`, `page` | O | DR:53-56 |
| POST | `/resolutions` | Alta manual rango POS | Body `{"records": "<json stringificado>"}` con `type_document_id`: **20**; responde HTTP **200** (no **201**); duplicado contra resoluciones inactivas/eliminadas → **400** — reactivar con `GET /resolutions?active=0` + `PUT` | O | DR:209-220, DR:410-431, OA:12974 |
| PUT | `/resolutions/{id}` | Actualizar rango | Envío del registro completo: campos omitidos se sobrescriben (`technical_key` vacío, `initial_number` **1**, etc.) (**O** DR:457-459) | O | DR:457-459, OA |
| DELETE | `/resolutions/{id}` | Baja lógica | — | O | DR |
| GET | `/numbering-range` | Sincronizar rangos desde DIAN | Query `type_id=4` → software **POS / documento equivalente**; `sync` default **1** (**O** DR:145-146); formas de respuesta **DR**/**QS** vs **OA** (**C** **CP16**). **QK**/**OA**: sandbox **403** `NOT_AVAILABLE_IN_SANDBOX` → `POST /resolutions` (**O** QK:477). En pruebas respondió **500** `softwareCode` (**C** **CP12**, **SP2**). Valores `type_document_id` **1**/**3** en resolución no emiten (**O** DR:33) | C | DR:145-152, QK:477, **CP12**, **CP16** |

`technical_key` en resolución POS: opcional (**O** DR:384); sandbox precreado con `null` autorizó emisión (**S** **SP1**, OV **2026-09-17**).

## Catálogos relevantes

Patrón público sin token: [facturas/endpoints.md — Catálogos públicos](../facturas/endpoints.md#catálogos-públicos-sin-token).

| Método | Ruta | Uso en POS 20 | Tag | Fuente |
|--------|------|---------------|-----|--------|
| GET | `/document-type` | Confirmar id **20** (y 25/60 si aparecen) | O / S | OA:11822, **SP3**, **SP4** |
| GET | `/operation-type` | Validar `operation_type_id` (habitual **1**) | O | OA, BF:146 |
| GET | `/taxes` | `tax_id` en líneas/cabecera | O | OA |
| GET | `/payment-methods` | `payments[].payment_method_id` | O | OA |
| GET | `/payment-means` | `means_payment_id` | O | OA |
| GET | `/quantity-units` | `quantity_units_id` | O | OA |

## Consulta de POS emitido

Mismas rutas que [facturas/endpoints.md](../facturas/endpoints.md) (`trackId` = **CUDE**). Particularidades observadas en POS **20** (**S** **SP8**, OV **2026-09-29**):

- `GET /documents` (listado; extrapolar a `GET /documents/{uuid}` con cautela **I**): bloques POS en `jsonData` en **camelCase** (`pointsOfSale`, `softwareManufacturer`, `signatureDocument: null`); CUDE en `jsonData.cufe` / `zipKey`; `document.cufe_algorithm: "CUDE-SHA384"`; `customer.points: 0`; `qrData` puede etiquetar «CUFE:»; `customer.dv` calculado en lectura (**S** **SP8**).
- No inferir prefijo fiscal desde `XmlFileName` (catálogo `"de"` vs prefijo resolución): **SP6**.

## Rutas explícitamente fuera de alcance POS

| Ruta (mencionada en QK/PM, no OA) | Decisión | Tag | Fuente |
|-----------------------------------|----------|-----|--------|
| `POST /pos` | No implementar | C | **CP9**, **sandbox:CB4** |
| `POST /auto-increment/pos-credit-notes` / `pos-debit-notes` | **QK**/**PM** las listan; **MV**/**OA** no. Usar `credit-notes` / `debit-notes` con 94/93 | C | **CP9**, **sandbox:CB5**, MV:34-35, QK:443-444, PM:2238, PM:2289, **notas:CN7** |
| `POST /notes/credit` / `debit` con 94/93 | Área [notas](../notas/endpoints.md) | O | IP:287 |