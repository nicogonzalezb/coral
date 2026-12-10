# Errores, HTTP y reintento seguro — nómina (13, 14)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

## Regla de oro

Igual que FEV: ante timeout, **500** (`DOCUMENT_POSSIBLY_SENT`), **503** o **409** en emisión, **no** cambiar `document_number` sin consultar estado. Tabla HTTP genérica, regla 90 (`ALREADY_*`), idempotencia y consulta: [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md).

Rutas útiles: `GET /documents/{uuid}`, `GET /status`, `POST /status/document/{trackId}` con clave del documento si ya existe (**I**: **XmlDocumentKey** = CUNE RJ:149; `trackId` CUFE/CUDE/CUNE emitido QS:602; **N** si aplica CUNE de nómina).

Ante HTTP **500** `DOCUMENT_POSSIBLY_SENT` o timeout en transmisión: persistir `data.uuid` y `data.document_number` de la respuesta de error (**O** MV:89); ese uuid sirve en `GET /documents/{uuid}` aunque el servidor no haya registrado el uuid enviado en body (**O** BF:138). No reenviar el cuerpo con otro `document_number` (**O** AG:53).

Envío con **`uuid`** recomendado (**C** **CNO1**: **BF** no enumera `/ep/*`; ejemplos **PK**/**PM** sin `uuid`). UUID v4 (**I** AG:55, SK:60; probar aceptación en sandbox en `/ep/*`).

---

## HTTP y códigos de emisión

**OA** en `/ep/payroll*` declara **200**, **402**, **422** (**C** **CNO5**). **PY** añade **400** (número ya validado) y **5xx** con `reference` (**O** PY:106-107).

| Situación | Acción | Tag | Fuente |
|-----------|--------|-----|--------|
| HTTP **422** | Validación JSON pre-DIAN. Corregir `errors`; mismo `uuid` si no transmitió | O | OA, RJ |
| HTTP **200**, `IsValid: "false"` | Rechazo DIAN (sigue HTTP 200). Ver `response.ErrorMessage`, `StatusCode` | O | PY:100, RJ |
| HTTP **400** documento ya validado | Mensaje `ya se encuentra validado`; registro en `data` | O | PY:106 |
| HTTP **402** | Límite membresía | O | OA |
| HTTP **409** `uuid` duplicado | **BF** no cita `/ep/*`; comportamiento FEV aplica por analogía (**C** **CNO1**) | C | BF:134 |
| `DOCUMENT_IN_TRANSMISSION` / `DOCUMENT_IN_VALIDATION` | No reenviar en paralelo | I | RJ:343-344 (reglas FEV; analogía nómina) |
| HTTP **503** `DIAN_STATUS_UNAVAILABLE` | No transmitió; reintentar emisión con el **mismo** `document_number` en unos minutos | O | RJ:50, RJ:403 |
| HTTP **500** + `DOCUMENT_POSSIBLY_SENT` | Persistir `data.uuid`/`data.document_number`; consultar estado antes de reemitir; **MV** `ERROR_500`/`ERROR_TIMEOUT` en `/ep/payroll` | O | MV:85-89, MV:24-26 |
| Rechazo DIAN 200 | Mismo `document_number` al corregir (**I** desde flujo FEV) | I | PY, facturas |
| `warnings` | En nómina `pdf`/`AttachedDocument` son `null` (**O** PY:101); `ATTACHED_DOCUMENT_NOT_GENERATED` puede aparecer igual (**C** **CNO10**) | C | PY:102-103 |

### Habilitación DIAN

**PY:105** indica misma estructura que producción en habilitación (`uuid`, `pdf`, `warnings`, etc.). **RJ:159** describe respuesta reducida sin esos campos en pruebas DIAN (**C** **CNO11**). Terminar habilitación de facturación no configura software ni resoluciones de nómina (**SNO4**). Contrasta con documento soporte ([documento-soporte/errores-y-reintentos.md](../documento-soporte/errores-y-reintentos.md)). Validar forma real en sandbox antes de parsear fijo.

### Sin PATCH autoincremento

No hay `PATCH /auto-increment/...` de nómina (**N**). Rechazo fiscal: nuevo `POST` con cuerpo corregido y política de consecutivo según consulta de estado.

### Anulación vs eliminación

| Objetivo | Mecanismo | Tag | Fuente |
|----------|-----------|-----|--------|
| Corregir nómina autorizada | `POST /ep/payroll/replace` | O | PY |
| Eliminar legalmente sin reemplazo en el período | `POST /ep/payroll/delete` (irreversible **O** PY; **N** efecto sobre consecutivo y cadenas reemplazo→eliminación) | O | PY |
| Quitar registro no transmitido en Matías | `DELETE /documents/{id}` bajo condiciones **QS** | I | QS:352-366 (reglas FEV; analogía nómina) |

---

## Magic values sandbox (nómina)

Cabecera `X-Sandbox-Force-Status` en los tres `POST /ep/payroll*` (**O** MV:24-26, MV:201-203). Los magic values generales (`ERROR_500`, `ERROR_TIMEOUT`, `ERROR_REJECTED`, etc.) aplican según **MV**.

| Valor | Comportamiento | Código DIAN | Tag | Fuente |
|-------|----------------|-------------|-----|--------|
| `ERROR_PAYROLL_DEPT` | Departamento inexistente | `NIE014` | O | MV:176 |
| `ERROR_PAYROLL_CUNE_INVALID` | CUNE incorrecto | `NIE024` | O | MV:177 |
| `ERROR_PAYROLL_PERIOD` | Período de liquidación inconsistente | `NIE016` | O | MV:178 |

Sin cabecera: sandbox suele responder aceptación `00` (**O** MV:68-69).

---

## Árbol de decisión — reintento seguro (nómina)

```text
Emisión POST /ep/payroll | /replace | /delete
│
├─ HTTP 422 → Corregir JSON (catálogos, totales, fechas periodo). Mismo uuid si no transmitió.
├─ HTTP 400 ya validado → No reemitir mismo número; consultar estado o usar replace/delete.
├─ HTTP 200 + StatusCode "98" → En cola DIAN (IsValid puede ser false): esperar 3–5 min; consultar estado sin reemitir (como facturas/errores-y-reintentos.md).
├─ HTTP 200 + IsValid false y StatusCode ≠ "98" → Corregir según ErrorMessage; mismo document_number si es rechazo fiscal.
├─ HTTP 409 → Consultar GET /documents/{uuid} o /status; no cambiar consecutivo a ciegas.
├─ HTTP 503 DIAN_STATUS_UNAVAILABLE → Reintentar emisión con el mismo document_number (no transmitió; RJ:403).
├─ HTTP 500 DOCUMENT_POSSIBLY_SENT → Persistir data.uuid/data.document_number; consultar estado; no cambiar consecutivo.
├─ HTTP 200 + IsValid "true" + StatusCode "00" → persistir CUNE (XmlDocumentKey); AttachedDocument/pdf null es normal.
└─ warnings ALREADY_* → Reglas facturas/errores-y-reintentos.md (solo producción RJ:254). Magic value de regla 90 en sandbox: `ERROR_ALREADY_PROCESSED` (MV:121-126; `ERROR_DUPLICATE` es la regla 89). Sí hay evidencia en `/ep/payroll`: PMv3 resp[0] = HTTP 200, `IsValid: "false"`, `StatusCode: "99"`, `ErrorMessage` «Regla: 90, Rechazo: Documento procesado anteriormente.», sin `warnings`.
```

Detalle de reglas de reintento y `ALREADY_*`: [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md).