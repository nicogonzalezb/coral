# Endpoints — nómina electrónica (13, 14)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Rutas relativas a `https://sandbox-api.matias-api.com/api/ubl2.1` (sandbox) o `{{url}}` (producción). Prefijo `/api/ubl2.1` omitido como en la documentación Matías.

Consulta, XML, estado, `DELETE` documento: [facturas/endpoints.md](../facturas/endpoints.md) (`trackId` = CUFE/CUDE/CUNE del documento emitido, **I** RJ:149, QS:602; **N** si consulta/XML/estado aceptan CUNE de nómina; 404 esperable si no existe QS:665).

## Emisión

| Método | Ruta | Propósito | Requerido (request) | Respuesta esencial | Tag | Fuente |
|--------|------|-----------|----------------------|-------------------|-----|--------|
| POST | `/ep/payroll` | Nómina individual (`13`) | Body [payload.md](payload.md). Query: `client_uuid` opcional. **OA** solo declara `companyId` y `attachments` en schema | 200: `uuid`, `message`, `success`, `send_to_queue`, `XmlDocumentKey` (CUNE), `XmlBase64Bytes`, `response`, `qr`, `warnings`, `pdf`/`AttachedDocument` null; 402/422 **OA**; 400 ya validado **PY** (**C** **CNO5**) | C | OA, PY, PK |
| POST | `/ep/payroll/replace` | Nota reemplazo (`14`) | Igual + `replacing_predecessor` | Igual patrón 200 (incl. `send_to_queue`, `XmlBase64Bytes`); mensaje DIAN de nota en **PY** | C | OA, PY, PK |
| POST | `/ep/payroll/delete` | Nota eliminación (`14`) | Mínimo: resolución, `document_number`, `generation_city_id`, `deleting_predecessor`, `general_information` | Igual patrón 200 (incl. `send_to_queue`, `XmlBase64Bytes`) | C | OA, PY, PK:1918 |

- **OA** no declara cuerpo completo ni respuestas 400/409/500 en `/ep/*` (**C** **CNO4**, **CNO5**). Contrastar con **PY** y **PMv3**.
- Idempotencia por `uuid` en body: **BF:134** no menciona `/ep/*` (**C** **CNO1**). **PY** documenta `400` por número ya validado (**O** PY:106).
- `companyId` en body (opcional) y `?client_uuid=` en query: ambos para Casa de Software (**O** OA).
- `attachments` opcional en **OA** para `/ep/payroll` y `/replace`; ausente en **PK** y en schema **OA** de `/delete` (**O** OA; ausente en PK y en `/delete`).
- Misma semántica `IsValid` / `StatusCode` que FEV (**O** PY:100, RJ).
- Límite membresía: HTTP **402** (**O** OA).

## Autoincremento

No hay rutas de autoincremento de nómina en **OA** ni en **AG** (**N**). Numeración manual con `document_number`.

## Catálogos `/ep/*`

**PD** los agrupa con tablas públicas sin token (**O** PD:4-6). **OA** declara `client_uuid` opcional en query (**C** **CNO8**, **notas:CN12**). Respuesta real en **PMv3**: `{ "success", "records", "total" }`, no `dataRecords.data[]` (**C** **CNO7**).

| Método | Ruta | Uso en nómina | En OA | Tag | Fuente |
|--------|------|---------------|-------|-----|--------|
| GET | `/ep/adjustment-note-type` | Tipos ajuste (1 Reemplazar, 2 Eliminar); coherente con rutas replace/delete | Sí | O | OA, PD, PMv3 |
| GET | `/ep/payroll-period` | `general_information.period_id` | Sí | O | OA, PD, PMv3 |
| GET | `/ep/worker-type` | **PD** solo nombra «Tipo de trabajo»; sin vínculo a campo en **PK** | Sí | I | OA, PD |
| GET | `/ep/worker-subtype` | **PD** solo nombra «Subtipo de trabajo»; sin vínculo documentado | Sí | I | OA, PD |
| GET | `/ep/contract-type` | `employee.contract_type_id` (valores PMv3 abajo) | Sí | O | OA, PD, PMv3 |
| GET | `/ep/disability-type` | **PD** solo nombra «Tipo de discapacidad»; sin vínculo documentado a `incapacity` | Sí | I | OA, PD |
| GET | `/ep/extra-hours` | Sin campo asociado en **PK** (arrays `HEDs`… sin `type_id`) | Sí | I | OA, PD, PK |

Catálogos compartidos (país, ciudad DANE, método/medio de pago, moneda, documento de identidad): [facturas/endpoints.md — Catálogos públicos](../facturas/endpoints.md#catálogos-públicos-sin-token). Confirmar **13**/**14** con `GET /document-type` en singular, sin token (**SNO1**, **SNO3**); variantes plurales **404** (**SNO3**).

### `GET /ep/payroll-period` (forma PMv3)

| Campo fila | Ejemplo | Tag | Fuente |
|------------|---------|-----|--------|
| `id` | `5` | O | PMv3 |
| `code` | `5` | O | PMv3 |
| `period_name` | `Mensual` | O | PMv3 |
| `state` | `1` | O | PMv3 |

| `id` | `period_name` | Tag | Fuente |
|----|---------------|-----|--------|
| 1 | Semanal | O | PMv3 |
| 2 | Decenal | O | PMv3 |
| 3 | Catorcenal | O | PMv3 |
| 4 | Quincenal | O | PMv3 |
| 5 | Mensual | O | PMv3 |
| 6 | Otro | O | PMv3 |

### `GET /ep/contract-type` (forma PMv3)

| `id` | `contrac_type_name` | Tag | Fuente |
|----|---------------------|-----|--------|
| 1 | Termino Fijo | O | PMv3 |
| 2 | Término Indefinido | O | PMv3 |
| 3 | Obra o Labor | O | PMv3 |
| 4 | Aprendizaje | O | PMv3 |
| 5 | Prácticas o Pasantías | O | PMv3 |

### `GET /ep/adjustment-note-type` (forma PMv3)

| `id` | `setting_name` | Ruta asociada | Tag | Fuente |
|----|----------------|---------------|-----|--------|
| 1 | Reemplazar | `/ep/payroll/replace` | O | PMv3 |
| 2 | Eliminar | `/ep/payroll/delete` | O | PMv3 |

## Resoluciones y numeración

Mismas rutas que facturas (`GET /resolutions`, `POST /resolutions`, …).

| Tema | Detalle | Tag | Fuente |
|------|---------|-----|--------|
| Resolución en body | `resolution_number` en todos los tipos (**O** PK:1148) | O | PK |
| `document_number` | Sin prefijo de resolución en body (**I** desde ejemplos **PK**) | I | PK |
| Número predecesor | `replacing_predecessor.number` / `deleting_predecessor.number` con prefijo en ejemplos (`NE27`, `SETPNE0017`) | I | PK:1401, PK:1716, PK:1924 |
| `GET /numbering-range` | La nómina electrónica **no** maneja rangos de numeración DIAN por esta vía | O | DR:145 |
| `type_document_id` en `POST /resolutions` | **DR** tabla habitual no enumera `13` ni `14` (**C** **CNO2**) | C | DR:18-33, BF:240 |

Registrar rangos de nómina/nota con `POST /resolutions` o portal si no aparecen al listar (**I**).