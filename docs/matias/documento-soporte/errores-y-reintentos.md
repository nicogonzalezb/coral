# Errores, HTTP y reintento seguro — DS (11) y nota (15)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

## Regla de oro

Igual que FEV: ante timeout, **409**, **500** (`DOCUMENT_POSSIBLY_SENT`) o **503** en emisión DS/nota, **no** cambiar `document_number` sin consultar estado. **OA** no declara **504** en `/ds/*` (**CD18**); timeout simulado en sandbox → HTTP **500** `DOCUMENT_POSSIBLY_SENT`, no 504 (**O** MV:86). HTTP **500** en `/ds/*` documentado en **SP**/**IP**/**MV**; **OA** lo omite (**C** **CD24**). Para **504** genérico ver [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md) (**O** RJ). Ver [facturas/errores-y-reintentos.md — Regla de oro](../facturas/errores-y-reintentos.md#regla-de-oro).

Rutas de consulta: `GET /documents/{uuid}`, `GET /status` (`number` **con prefijo**; `type_document_id` si comparte numeración, **O** QS), `POST /status/document/{trackId}` con CUDS si ya existe.

Envío con **`uuid`** por documento (**O** BF:127); UUID v4 (**O** AG:55, SK:60); aplica a `/ds/*` y autoincremento.

---

## HTTP y códigos de emisión

Tabla HTTP genérica, `DOCUMENT_IN_*`, `DIAN_STATUS_UNAVAILABLE`, `warnings ALREADY_*`, idempotencia y autoincrement: [facturas/errores-y-reintentos.md](../facturas/errores-y-reintentos.md).

Casos específicos DS/nota:

| Situación | Acción | Tag | Fuente |
|-----------|--------|-----|--------|
| HTTP **422** | Error de validación JSON (campos, catálogos, aritmética). Corregir body; mismo `uuid` si no transmitió | O | SP:123, BF |
| HTTP **200**, `IsValid: "false"` | Rechazo **DIAN** (no es 422). Ver `response.ErrorMessage`, `StatusCode` | O | SP:121-145 |
| 400 documento ya validado | No reemitir (**facturas:C2**) | C | AI, IP |
| Rechazo DIAN 200 `IsValid` false | Revisar `warnings[]`: `ALREADY_AUTHORIZED_OTHER_CONTENT` → siguiente consecutivo tras consultar; `ALREADY_PROCESSED_NOT_CONFIRMED` → consultar antes de reenviar; rechazo fiscal: mismo `document_number` manual; PATCH en autoincremento | O | IP, SP:148, AI |
| `ALREADY_AUTHORIZED_RECOVERED` | HTTP **200** con documento ya autorizado; no reenviar; persistir CUDS | O | OA:1652, IP:398, CE:626 |
| Avisos `ALREADY_*` | Solo **producción**; sandbox no los simula (**O** MV:126) | O | MV, IP:340 |
| HTTP **402** | Límite de membresía / plan alcanzado; no es fallo transitorio — no reintentar a ciegas ni asumir que el documento no se emitió | O | OA:1654, SP |
| Recuperación regla 90 (`ALREADY_AUTHORIZED_RECOVERED`) | Documento ya autorizado devuelto sin descontar consumo del plan | O | IP:417-421 |
| HTTP **500** `DOCUMENT_POSSIBLY_SENT` en `/ds/*` | Consultar `GET /documents/{uuid}` antes de reemitir; **OA** no declara **500** (**CD24**) | C | SP:148, SP:203, IP:324, MV:85-86, OA |
| `uuid` en otro documento | 409 en `/ds/*` | O | BF:134 |
| CUDS referenciado inexistente (nota) | Rechazo; sandbox `ERROR_DS_NOTE_REF` (`DSD04`) | O | MV |
| ReteICA en DS | `DSAY13` / magic `ERROR_DS_TAX_INVALID` | O | MV, CE:763 |
| Autoincremento sin resolución/`prefix` | 404 (**facturas:S2**) | O | AI |
| `PATCH /auto-increment/support-documents/{uuid}` o `adjustment-notes/{uuid}` | `{uuid}` = envío (`shipping_history_uuid`). 404; 400 ya validado; 409 `DOCUMENT_IN_*` o `uuid` duplicado; 503; 500 `DOCUMENT_POSSIBLY_SENT` (**O** AI:233-248). Sin **409** rango agotado ni **400** en cola (eso es **POST /documents/{uuid}/resend**, **AI:340**) | O | AI, BF |
| POST autoincrement `uuid` ya usado | HTTP **400**; mensaje según estado del envío original; corregir con PATCH al `{uuid}` del envío | O | AI:65, BF:135 |
| País inválido no residente | Rechazo DIAN `DSAJ17b`; usar `country_id` de `GET /countries` | O | CE:764, SP |

### Rechazo fiscal: HTTP 200 vs 422 (evidencia antigua)

| Fuente | Comportamiento en rechazo DIAN | Tag | Fuente |
|--------|-------------------------------|-----|--------|
| **SP** / **IP** | HTTP **200**, `success: true`, `IsValid: "false"` | O | SP:121-145 |
| **OV** (resumen previo) | HTTP **422** con mensaje de rechazo | C | OV (**CD2**) |

Implementar parser para **200 + IsValid**; tratar **422** solo como validación API salvo evidencia contraria en sandbox.

### Anulación vs eliminación

| Objetivo | Mecanismo | Tag | Fuente |
|----------|-----------|-----|--------|
| Corregir DS **autorizado** | Nota ajuste `15` referenciando CUDS del DS | O | SP, GL, BF |
| Quitar registro **no transmitido** | `DELETE /documents/{id}` — `id` numérico del envío; solo `validation_state` `NOT_VALIDATED` o `NOT_FOUND_OR_REJECTED` y condiciones QS (no transmitido o rechazo definitivo; **no** `PENDING_REVALIDATION`/98, regla 90, estados intermedios) | O | QS:361-366 |

---

## Magic values sandbox (DS)

Cabecera `X-Sandbox-Force-Status` en `POST /ds/document`, `POST /ds/adjustment-note` y autoincremento DS (**O** MV:199-208). Ignorada en producción.

| Valor | Comportamiento | Código DIAN | Tag | Fuente |
|-------|----------------|-------------|-----|--------|
| `ERROR_DS_VENDOR_ID` | Identificación del vendedor inconsistente | `DSAJ25b` | O | MV:143 |
| `ERROR_DS_TAX_INVALID` | Tributo no permitido (ej. ReteICA) | `DSAY13` | O | MV:144, CE |
| `ERROR_DS_LOCATION` | Municipio ≠ departamento | `DSAK25` | O | MV:145 |
| `ERROR_DS_NOTE_REF` | CUDS del DS original no encontrado | `DSD04` | O | MV:152 |

Los magic values son transversales a todos los endpoints de emisión, incluidos `/ds/*` y autoincremento DS (**O** MV:192-208; **MV** titula «32» pero las secciones listadas suman **35** entradas — **MV:76-186**). Errores generales útiles: `ERROR_DATE_OUT_OF_RANGE` (`FAD11`), `ERROR_500`/`ERROR_TIMEOUT` → HTTP 500 `DOCUMENT_POSSIBLY_SENT` (**O** MV:86), `ERROR_ALREADY_PROCESSED` (regla 90). `ERROR_REFERENCE_ORPHAN` aplica a nota crédito con CUFE inexistente (**O** MV:136), no a DS.

Sin cabecera: sandbox suele aceptar `00` (**O** MV).

---

## Árbol de decisión — reintento seguro (DS / nota)

```text
Emisión POST /ds/document|adjustment-note o POST /auto-increment/support-documents|adjustment-notes
│
├─ HTTP 422 → Corregir JSON (customer, invoice_period, totales, retenciones, billing_reference). Mismo uuid si no transmitió (BF).
├─ HTTP 402 → Límite de membresía (OA); no reintentar a ciegas; no es timeout ni validación JSON.
│
├─ HTTP 200
│   ├─ IsValid true + 00 → Persistir CUDS (XmlDocumentKey).
│   ├─ StatusCode 98 → Poll; no cambiar consecutivo (RJ, facturas).
│   └─ IsValid true + ALREADY_AUTHORIZED_RECOVERED → Persistir CUDS; no reenviar (solo producción; MV:126).
│   └─ IsValid false ≠ 98 → warnings[]: ALREADY_AUTHORIZED_OTHER_CONTENT → siguiente consecutivo; ALREADY_PROCESSED_NOT_CONFIRMED → consultar; rechazo fiscal → Manual: mismo document_number; Auto: PATCH support-documents|adjustment-notes.
│
├─ HTTP 400 ya validado → No reemitir (facturas:C2).
├─ HTTP 409 ALREADY_AUTHORIZED_OTHER_CONTENT → No reusar número; consultar y siguiente consecutivo (IP).
├─ HTTP 409 DOCUMENT_IN_TRANSMISSION → Bloqueo máx. 5 min; consultar antes de reenviar (IP:429).
├─ HTTP 409 DOCUMENT_IN_VALIDATION → Solo producción; consultar en minutos (IP:430).
├─ HTTP 503 DIAN_STATUS_UNAVAILABLE → Solo producción; reintentar MISMO número (IP:434).
├─ HTTP 500 DOCUMENT_POSSIBLY_SENT → GET /documents/{uuid} (timeout sandbox: 500, no 504 — MV:86).
├─ HTTP 504 / timeout genérico → Consultar por uuid o GET /status (**I**, **CD18**; ver FEV **RJ**).
│
└─ DSD04 / ERROR_DS_NOTE_REF → Corregir billing_reference.uuid (CUDS real); no inventar hash.
```

---

## Contratos de respuesta (solo diferencias frente a facturas)

| Tema | Detalle | Tag | Fuente |
|------|---------|-----|--------|
| Clave autorizada | `XmlDocumentKey` = **CUDS** (SHA384), no CUFE | O | BF:218, RJ |
| Mensaje éxito DS | `El Documento Soporte DSE12, ha sido autorizado.` (SP:98) | O | SP |
| Mensaje éxito nota | `La Nota de Ajuste al Documento Soporte NAS3, ha sido autorizada.` (SP:182) | O | SP |
| Rechazo DIAN | HTTP 200 + `IsValid: "false"` (SP); OV citaba 422 (**CD2**) | C | SP, OV |
| Regla 90 / warnings | Misma semántica que FEV (**O** SP:148) | O | SP, IP |
| Ejemplo JS en SP | Ejemplo nombra `cude` la variable de `XmlDocumentKey` en DS | O | SP:73 |
| Habilitación DIAN (software en pruebas) | Respuesta **reducida**: `XmlDocumentKey`, `ZipKey`, `response.ErrorMessageList`, `XmlDocumentName`, `ShippingMethod: SendTestSetAsync`, `XmlBase64Bytes`, `success` — **sin** `uuid`, `warnings`, `pdf`, `response.IsValid` ni `StatusCode`. Mismo flujo que FEV (**O** SP:148, **RJ:158-160**, **IP:182-199**). Resultado vía `POST /status/zip/{ZipKey}` (**O** QS:675-706); en sandbox **403** `NOT_AVAILABLE_IN_SANDBOX` (**O** QK:479, **SD4**) | O | SP, IP, RJ, QS, QK |

Lo demás (`IsValid` string, `warnings`, PDF/XML): [facturas/errores-y-reintentos.md — Contratos](../facturas/errores-y-reintentos.md#contratos-de-respuesta-y-tipos).

---

## No documentado

| Tema | Tag |
|------|-----|
| Plazo máximo entre fecha del DS y fecha de la nota de ajuste | N |
| Si `payment_exchange_rate` es obligatorio en sandbox para todo `operation_type_id` 10 | N |
| Si `response_id` en nota 15 corresponde a `id` o a `code` del catálogo | N |