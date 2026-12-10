# Payload — sector salud (`health`, recaudos, RIPS)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Campos de raíz compartidos con FEV: [facturas/payload.md](../facturas/payload.md). Aquí: bloques y reglas **adicionales** al emitir sector salud (Res. **000948/2026**, **O** BF:838, PKH).

## Cuándo enviar `health`

| Situación | `health` | Tag | Fuente |
|-----------|----------|-----|--------|
| Prestador IPS / tecnologías en salud facturando a EPS, ADRES, SOAT, etc. | Objeto completo (salvo modo `SS-Recaudo`, **CH3**) | C | BF:836-838, **CH2** |
| FEV comercial sin prestación salud | Omitir | O | BF:838 |
| NC/ND sobre FEV salud | Recomendado; `health.operation_type` opcional en texto **BF** | C | BF:894, OA:15102, **CH4** |

## Objeto `health`

Schema **OA** (`HealthRequest`): todas las propiedades son `nullable` salvo `invoice_period` (OA:15169-15171); obligatoriedad real al enviar el bloque según **BF:903** (**C** **CH2**).

| Campo | Tipo | Obligatoriedad API | Descripción | Tag | Fuente |
|-------|------|-------------------|-------------|-----|--------|
| `operation_type` | string | Sí en FEV; opcional en NC/ND (texto) | `SS-CUFE`, `SS-CUDE`, `SS-POS`, `SS-SNum`, `SS-Recaudo`, `SS-Reporte`, `SS-SinAporte` | C | OA:15101, BF:894, **SH1** |
| `provider_code` | string | Sí si hay `health` | 10 dígitos REPS en XML o `IPSnoREPS`; sede (+2) solo RIPS JSON | O | OA:15108, BF:895 |
| `payment_modality` | string | Sí (`01`–`04`) | Catálogo `GET /health/contracting` | O | BF:896, OA |
| `coverage` | string | Sí (`01`–`17`) | Catálogo `GET /health/coverage` | O | BF:897, OA |
| `contract_number` | string | Opcional API; vacío `""` si no hay (**BF:898**) | CUCON si aplica Ley 1966/2019 | C | BF:898, **CH14** |
| `justification_without_contract` | string (máx. 2, OA:15132) | Sí si omites `contract_number` o envías `null` | `01`–`07`, catálogo dedicado; vacío `""` si hay contrato (**BF:900**) | C | BF:903, OA:15130, **CH14** |
| `policy_number` | string | Opcional para el API (**BF:903**); obligatorio por norma si `coverage` `04`/`12` (**BF:899**) → validar en adaptador | SOAT (`04`) o pólizas (`12`); en otros `""` | C | BF:899, BF:903, **CH7** |
| `copayment` | number | No (`null` → `0`) | Cuadra con RIPS; multiusuario = sumatoria de copagos | O | BF:959,963, OA |
| `moderator_fee` | number | No (`null` → `0`) | Idem; multiusuario = sumatoria de cuotas | O | BF:959,964, OA |
| `shared_payments` | number | No (`null` → `0`) | Idem pagos compartidos PVS | O | BF:959,965, OA |
| `advance` | number | No (`null` → `0`) | Anticipo contractual | O | BF:959,966, OA:15162 |
| `invoice_period` | object | Sí salvo `SS-Recaudo` | `start_date`, `start_time`, `end_date`, `end_time` | C | BF:903,970, **CH3** |
| `download_attachments` | object | No | `url` (default `""`), `arguments[]` (default `[]`); si se envía, viaja en el XML (**BF:981**) | O | OA:15172, BF:981-987 |
| `document_delivery` | object | No | `ws` URL válida si va (**BF:992**); `arguments[]` (default `[]`); si se envía, viaja en el XML (**BF:981**) | O | OA:15181, BF:981, BF:989-993 |

No enviar secretos, tokens ni URLs firmadas o temporales en `download_attachments` / `document_delivery`; lo enviado se serializa en el XML que reciben DIAN y pagador (**I**, **BF:981**).

### `invoice_period`

| Campo | Formato | Tag | Fuente |
|-------|---------|-----|--------|
| `start_date` / `end_date` | `YYYY-MM-DD` | O | OA:15196, BF:974-977 |
| `start_time` / `end_time` | `HH:mm:ss` | O | BF:975-977 |

En NC (`91`) y ND (`92`) el periodo se serializa con zona horaria `-05:00` (`CND100`/`CND101`, **O** BF:970). Si la nota va sin referencia a factura (`operation_type_id` **15**/**16**), el `invoice_period` **de raíz** (`cac:InvoicePeriod`, distinto al de `lines`) es obligatorio (**I** BF:395). Relación `invoice_period` raíz vs `health.invoice_period` en NC/ND: no documentada (**CH13**).

### Modo `SS-Recaudo`

Solo `health.operation_type`: `"SS-Recaudo"` omite extensión XML de salud e `InvoicePeriod`; permite `lines[].mandate` para asociar el tercero mandante; `SS-Recaudo` sirve para facturar al usuario copagos o cuotas moderadoras. Campos de `lines[].mandate`: `dni`, `dv`, `code` (`"0"` ingreso propio / `"1"` ingresos recibidos para terceros) (**O** BF:904, BF:1256-1276; ver **CH18**). Resto de campos `health` en ese modo: **N** obligatoriedad explícita en **OA**.

## `prepaid_payments` (sector salud)

Objeto único o arreglo **1..4**; en salud cada ítem lleva `scheme_id` del catálogo (**O** OA:15082, BF:607).

| Campo | Obligatoriedad salud | Tag | Fuente |
|-------|---------------------|-----|--------|
| `scheme_id` | Sí (`01`–`04` en XML; `05` solo RIPS JSON) | O | BF:607, PD:61, OA:15769 |
| `paid_amount` | Sí | O | BF:609 |
| `received_date` | Sí | O | BF:611 |
| `paid_date` | No | O | BF:613 |
| `instruction_id` | No (15–5000 chars si va) | O | BF:615 |
| `id` | No (autonumera en arreglo) | O | BF:605 |

**Tipos (N14):** `paid_amount` es `number` (float) en **OA:15774-15779** y string `"8400.00"` en **BF:589** (único tipo conflictivo; análogo **facturas:C5**). Huecos de **OA:** `prepaid_payments` declara `oneOf` solo con objeto (`PrepaidPaymentItem`) aunque describe un arreglo de hasta 4 (OA:15082), y `LegalMonetaryTotals` no declara `pre_paid_amount` (OA:15496-15535).

Códigos `scheme_id` (`conceptoRecaudo`): `01` Copago, `02` Cuota moderadora, `03` Pagos compartidos PVS, `04` Anticipo (solo XML, no en RIPS JSON); `05` no aplica en XML (solo RIPS JSON, **O** BF:607, PD:61).

Reglas: `scheme_id` únicos por documento (**FED061**); suma `paid_amount` = `legal_monetary_totals.pre_paid_amount` (**FAU12**); alinear `health.copayment` / cuotas con RIPS y totales (**I**; ejemplo 2 es inferencia, no **BF:597-601**).

`payable_amount` puede restar `PrepaidAmount` (**O** AG:45).

## Líneas y usuarios

| Tema | Estado en API Matías | Tag | Fuente |
|------|---------------------|-----|--------|
| Factura multiusuario | Texto BF exige misma `payment_modality` y sumas en `health` | O | BF:896,963-964 |
| Arreglo `users` / `health_users` en JSON | No en **OA** ni **BF** | N | **CH8** |
| Bloque raíz `additional_data` (PDF) | Solo la plantilla **Preprinted** lo imprime; se usa la **primera** sección que coincide, las demás con el mismo título no se imprimen | O | BF:1754, 1768 |
| Montos de `health` (`copayment`, `moderator_fee`, `shared_payments`, `advance`) | ≥ 0, sin separadores de miles y con punto decimal | O | BF:957 |
| Tipo de usuario RIPS | Catálogo `GET /health/user-type` | O | OA, PD:58 |
| Bloque PDF «INFORMACIÓN DEL USUARIO» | Solo plantilla **Preprinted** (**BF:1754-1755**). Sección cuyo título contiene «del usuario» o «afiliado»; imprime solo los **3 primeros** campos con etiquetas fijas (`Afiliado Dependiente/Particular`, `Identificación`, `Descripción`); el `title` enviado se ignora | O | BF:1760-1767 |

## Notas crédito/débito salud

Además de `health`, aplican [notas/payload.md](../notas/payload.md): `billing_reference` (número **con** prefijo), `discrepancy_response`, `operation_type_id` (ej. **12** NC→FE, **O** CNH).

| Campo | Valor típico NC salud | Tag | Fuente |
|-------|----------------------|-----|--------|
| `type_document_id` | `5` | O | CNH |
| `operation_type_id` | `12` | O | CNH:3288 |
| `health.operation_type` | `SS-CUDE` | O | CNH:3317 |
| `billing_reference.uuid` | CUFE de la FEV salud | O | CNH, PKH:3791 |
| `health.invoice_period` | Igual que FEV salvo `SS-Recaudo`; en NC/ND con `-05:00` en XML; vs `invoice_period` raíz en notas sin referencia: **CH13** | O | BF:970, **CH13** |

## Ejemplo 1 — FEV sector salud mínima (placeholders)

Los ejemplos no copian los totales ni `value_paid` de los ejemplos oficiales cuando no cuadran (**CH6**).

```json
{
  "uuid": "a1b2c3d4-e5f6-4789-a012-3456789abcde",
  "resolution_number": "RESOLUCION_SANDBOX",
  "prefix": "PREF",
  "document_number": "1001",
  "operation_type_id": 1,
  "type_document_id": 7,
  "payments": [
    {
      "payment_method_id": 1,
      "means_payment_id": 10,
      "value_paid": "200.00"
    }
  ],
  "health": {
    "operation_type": "SS-CUFE",
    "provider_code": "1100100000",
    "payment_modality": "02",
    "coverage": "16",
    "contract_number": "CONTRATO_EJEMPLO",
    "policy_number": "",
    "justification_without_contract": "",
    "copayment": 0,
    "moderator_fee": 0,
    "shared_payments": 0,
    "advance": 0,
    "invoice_period": {
      "start_date": "2026-08-01",
      "start_time": "00:00:00",
      "end_date": "2026-08-31",
      "end_time": "23:59:59"
    }
  },
  "customer": {
    "company_name": "EPS EJEMPLO",
    "dni": "900000001",
    "email": "correo@example.com",
    "identity_document_id": 3,
    "type_organization_id": 1,
    "tax_regime_id": 2,
    "tax_level_id": 5,
    "country_id": 45
  },
  "lines": [
    {
      "invoiced_quantity": "2",
      "quantity_units_id": 1093,
      "line_extension_amount": "200.00",
      "description": "Servicio salud ejemplo",
      "code": "SERV01",
      "type_item_identifications_id": 4,
      "reference_price_id": 1,
      "price_amount": "100.00",
      "base_quantity": "2"
    }
  ],
  "legal_monetary_totals": {
    "line_extension_amount": "200.00",
    "tax_exclusive_amount": "200.00",
    "tax_inclusive_amount": "200.00",
    "payable_amount": "200.00",
    "pre_paid_amount": "0.00"
  }
}
```

## Ejemplo 2 — Recaudo (`prepaid_payments` + copago en `health`)

```json
{
  "uuid": "b2c3d4e5-f6a7-4890-b123-456789abcdef",
  "resolution_number": "RESOLUCION_SANDBOX",
  "prefix": "PREF",
  "document_number": "1002",
  "operation_type_id": 1,
  "type_document_id": 7,
  "prepaid_payments": [
    {
      "scheme_id": "01",
      "paid_amount": "8400.00",
      "received_date": "2026-11-22",
      "paid_date": "2026-11-22",
      "instruction_id": "Copago recaudado"
    }
  ],
  "health": {
    "operation_type": "SS-CUFE",
    "provider_code": "1100100000",
    "payment_modality": "04",
    "coverage": "16",
    "contract_number": "CONTRATO_EJEMPLO",
    "policy_number": "",
    "justification_without_contract": "",
    "copayment": 8400,
    "moderator_fee": 0,
    "shared_payments": 0,
    "advance": 0,
    "invoice_period": {
      "start_date": "2026-11-01",
      "start_time": "00:00:00",
      "end_date": "2026-11-30",
      "end_time": "23:59:59"
    }
  },
  "customer": {
    "company_name": "EPS EJEMPLO",
    "dni": "900000001",
    "email": "correo@example.com"
  },
  "payments": [
    {
      "payment_method_id": 1,
      "means_payment_id": 10,
      "value_paid": "91600.00"
    }
  ],
  "lines": [
    {
      "invoiced_quantity": "1",
      "line_extension_amount": "100000.00",
      "description": "Procedimiento ejemplo",
      "price_amount": "100000.00"
    }
  ],
  "legal_monetary_totals": {
    "line_extension_amount": "100000.00",
    "tax_exclusive_amount": "100000.00",
    "tax_inclusive_amount": "100000.00",
    "pre_paid_amount": "8400.00",
    "payable_amount": "91600.00"
  }
}
```

Fragmento ilustrativo; en emisión real completar `customer` y `lines` según ejemplo 1.

## Ejemplo 3 — `download_attachments` y `document_delivery`

`coverage` `"01"` aquí es ilustrativo; si el régimen es conocido usar `16`/`17` (**CH12**).

```json
{
  "health": {
    "operation_type": "SS-CUFE",
    "provider_code": "1100100000",
    "payment_modality": "02",
    "coverage": "01",
    "contract_number": "",
    "justification_without_contract": "01",
    "invoice_period": {
      "start_date": "2026-07-01",
      "start_time": "00:00:00",
      "end_date": "2026-07-31",
      "end_time": "23:59:59"
    },
    "download_attachments": {
      "url": "https://example.com/soportes",
      "arguments": [
        {
          "name": "ripsFile",
          "value": "rips_ejemplo.json"
        }
      ]
    },
    "document_delivery": {
      "ws": "https://example.com/ws/entrega",
      "arguments": [
        {
          "name": "metodo-acuse",
          "value": "EntregaAcuseDeRecibo"
        }
      ]
    }
  }
}
```

Fragmento ilustrativo; en emisión real completar `customer` y `lines` según ejemplo 1.