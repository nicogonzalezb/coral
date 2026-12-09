# Errores, HTTP y reintento seguro — notas (5, 4, 94, 93)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

## Regla de oro

Igual que FEV: ante timeout, **409**, **500** (`DOCUMENT_POSSIBLY_SENT`), **503** o **504** en emisión de nota, **no** cambiar `document_number` sin consultar estado. Ver [facturas/errores-y-reintentos.md — Regla de oro](../facturas/errores-y-reintentos.md#regla-de-oro).

Rutas de consulta: `GET /documents/{uuid}`, `GET /status` (`number` **con prefijo**; añadir `type_document_id` si dos tipos comparten numeración, **O** QS:756), `POST /status/document/{trackId}` con CUDE de la nota si ya existe.

Envío con **`uuid` UUID v4** por documento (**O** BF:127 pide un UUID; «v4» viene de AG/SK; aplica a `/notes/*` y autoincremento).

---

## HTTP y códigos de emisión

Tabla HTTP genérica, `DOCUMENT_IN_*`, `DIAN_STATUS_UNAVAILABLE`, `warnings ALREADY_*`, idempotencia y autoincrement: [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md).

Casos específicos de notas:

| Situación | Acción | Tag | Fuente |
|-----------|--------|-----|--------|
| 400 documento ya validado | No reemitir; usar nota existente (**facturas:C2**) | C | AI, IP, CE |
| Rechazo DIAN 200 `IsValid` false | Primero revisar `warnings[]`: `ALREADY_AUTHORIZED_OTHER_CONTENT` → no reusar el número (siguiente consecutivo tras consultar); `ALREADY_PROCESSED_NOT_CONFIRMED` → consultar estado antes de reenviar. Si es rechazo fiscal normal: mismo `document_number` manual; PATCH en autoincremento | O | IP, AI |
| `uuid` en otro documento de la empresa | 409; incluye `/notes/*` | O | BF:134 |
| Referencia huérfana / CUFE inexistente | Rechazo DIAN; probar con `ERROR_REFERENCE_ORPHAN` en sandbox | O | MV |
| Autoincremento sin resolución activa | 404; revisar resolución vigente hoy y `prefix` (**facturas:S2**) | O | AI |
| Autoincremento: el número supera el rango de la resolución | 409 `Se ha alcanzado el número máximo para la resolución`; pedir nueva resolución | O | AI |
| `uuid` ya usado en `POST /auto-increment/*-notes` | 400 con el estado del envío original; usar PATCH o consultar (distinto del 409 de `/notes/*`) | O | AI, BF |
| `PATCH /auto-increment/*-notes/{uuid}` | `{uuid}` = `uuid` del envío (`shipping_history_uuid`). 404 sin envío; 400 ya validado (no reenviar); 409 `DOCUMENT_IN_TRANSMISSION`/`DOCUMENT_IN_VALIDATION` o `uuid` del body duplicado; 503 `DIAN_STATUS_UNAVAILABLE`; 500 `DOCUMENT_POSSIBLY_SENT` | O | AI, BF |
| 409 `ALREADY_AUTHORIZED_OTHER_CONTENT` | No reusar el número: consultar y emitir con el siguiente consecutivo | O | IP |

### Anulación vs eliminación

| Objetivo | Mecanismo | Tag | Fuente |
|----------|-----------|-----|--------|
| Anular FEV **autorizada** | NC total (`type_document_id` 5) referenciando la factura; `response_id` acorde a catálogo (ej. `2`) | O | GL, JN |
| Quitar registro **no transmitido** o rechazo definitivo | `DELETE /documents/{id}` con `id` numérico de `GET /documents` | O | QS |
| Anular POS autorizado | NC **94** en lugar de tipo 5 sobre POS (**SN2**; inferido del catálogo, no probado) | I | BF |
| Ajustar al alza un POS autorizado | ND **93** (las notas débito aumentan valor; nunca anulan) | O | GL, BF, IP |

---

## Magic values sandbox (notas)

Cabecera `X-Sandbox-Force-Status` en `POST /notes/credit`, `POST /notes/debit` y autoincremento de notas (**O** MV). Ignorada en producción.

| Valor | Comportamiento | Código DIAN | Tag | Fuente |
|-------|----------------|-------------|-----|--------|
| `ERROR_NC_DATE_MISMATCH` | Fecha generación ≠ fecha firma | `DAD09e` | O | MV |
| `ERROR_NC_PAYMENT_METHOD` | Medio de pago inválido catálogo | `FAN03` | O | MV |
| `ERROR_REFERENCE_ORPHAN` | CUFE referenciado inexistente | `CBG04` | O | MV |
| `ERROR_POS_NOTE_CUDE_REF` | CUDE POS original no encontrado | `DEEAD02` | O | MV |
| `ERROR_POS_NOTE_NABA06` | Literal 195 ausente en nota POS | `NABA06` | O | MV |

Errores generales útiles también en notas: `ERROR_DATE_OUT_OF_RANGE` (`FAD11`), `ERROR_500` y `ERROR_TIMEOUT` → HTTP 500 (no 504) `DOCUMENT_POSSIBLY_SENT` (**O** MV:86); `ERROR_ALREADY_PROCESSED` prueba la regla 90 (**O** MV:121). Los 32 magic values valen en todos los endpoints de emisión, incluidos `/notes/*` (**O** MV:192). `PM` solo sirve como ejemplo de cabecera.

Sin cabecera: sandbox suele aceptar `00` (**O** MV).

---

## Árbol de decisión — reintento seguro (notas)

```text
Emisión POST /notes/credit|debit o POST /auto-increment/credit-notes|debit-notes
│
├─ HTTP 422 → Corregir JSON (billing_reference, totales, catálogos). Mismo uuid si no transmitió (BF).
│
├─ HTTP 200
│   ├─ IsValid true + 00 → Persistir CUDE (XmlDocumentKey).
│   ├─ StatusCode 98 → Poll; no cambiar consecutivo (RJ, facturas).
│   └─ IsValid false ≠ 98 → Ver warnings[]: ALREADY_AUTHORIZED_OTHER_CONTENT → siguiente consecutivo tras consultar; ALREADY_PROCESSED_NOT_CONFIRMED → consultar antes de reenviar; rechazo fiscal normal → Manual: mismo document_number; Auto: PATCH credit-notes|debit-notes.
│
├─ HTTP 400 ya validado → No reemitir (facturas:C2).
├─ HTTP 409 ALREADY_AUTHORIZED_OTHER_CONTENT → No reusar el número; consultar y pasar al siguiente consecutivo (IP).
├─ HTTP 409 DOCUMENT_IN_* → Consultar estado; reintentar con el mismo número tras unos minutos; nunca enviar en paralelo (IP).
├─ HTTP 503 → Reintentar MISMO número (IP).
├─ HTTP 500 DOCUMENT_POSSIBLY_SENT → GET /documents/{uuid}.
├─ HTTP 504 / timeout → Consultar por uuid o GET /status (número con prefijo).
│
└─ Rechazo por referencia (CBG04, DEEAD02, etc.) → Corregir billing_reference.uuid/number/date; no adivinar CUFE.
```

---

## Contratos de respuesta (solo diferencias frente a facturas)

| Tema | Detalle | Tag | Fuente |
|------|---------|-----|--------|
| Clave autorizada | `XmlDocumentKey` = **CUDE** de la nota (no CUFE) | O | RJ, BF |
| Mensaje éxito | NC: `La Nota Crédito NC50, ha sido autorizada.` (IP:233); para ND no hay ejemplo oficial (se espera «Nota Débito», **I**) | O | IP |
| Reintento de un número ya transmitido (regla 90) | Compara también la factura referenciada en notas (solo producción) | O | IP:409 |
| `POST /notes/debit` | Misma forma de respuesta que crédito | C | IP (**CN1**; no está en OA) |

Lo demás (`IsValid` string, `warnings`, PDF/XML): [facturas/errores-y-reintentos.md — Contratos](../facturas/errores-y-reintentos.md#contratos-de-respuesta-y-tipos).

---

## No documentado

| Tema | Tag |
|------|-----|
| Tiempo máximo polling `98` específico para notas | N |
| Límite de notas parciales acumuladas por factura | N |
| Diferencias de validación DIAN real de `DEEAD02`/`NABA06` entre NC POS (94) y ND POS (93) (en sandbox los 32 magic values son transversales, MV:192) | N |
| Ventana de fechas entre la nota y la factura referenciada (**CN9**) | N |