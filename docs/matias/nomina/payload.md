# Payload — nómina (13), reemplazo y eliminación (14)

> Fuentes descargadas 2026-12-09 de docs.matias-api.com · API v3.12.0 (ver facturas:C9) · Tags y siglas: README.md

Diccionario según **PK** (campos ~1144-1378, reemplazo ~1699-1908, eliminación ~1936-1947). **OA** no reproduce este schema (**C** **CNO4**). Montos y totales en **string** salvo enteros explícitos en catálogos de empleado.

No hay matriz 🔴/🟢 estilo **BF** para nómina: obligatoriedad inferida de ejemplos **PK** y textos del diccionario (**I**).

## Raíz común

| Campo | Tipo | Obl. (I) individual | Obl. (I) replace | Obl. (I) delete | Notas | Tag | Fuente |
|-------|------|-----------------|--------------|-------------|-------|-----|--------|
| `uuid` | string UUID | no | no | no | **AG:55** genérico; ejemplos nómina sin `uuid` (**CNO1**); probar en sandbox | C | AG:55, BF:125-134 |
| `resolution_number` | string | sí | sí | sí | Resolución activa nómina/nota | O | PK:1148 |
| `document_number` | string | sí | sí | sí | Sin prefijo de resolución | I | PK:1149 |
| `generation_city_id` | string | sí | sí | sí | Ciudad generación (catálogo ciudades) | O | PK:1150 |
| `worker_code` | string | sí | sí | no | Código trabajador en individual/replace | O | PK:1151 |
| `novelty` | boolean | sí | sí | no | Novedad en liquidación | O | PK:1152 |
| `pay_day` | date | sí | sí | no | Fecha de pago | O | PK:1153 |
| `notes` | string | no | no | no | Texto libre | O | PK:1154 |
| `rounding` | string | no | no | no | `<Redondeo>`; alias de redondeo nómina (**O** BF:350) | O | PK:1155, BF:350 |
| `total_earned` | string | sí | sí | no | Total devengado | O | PK:1156 |
| `deductions_total` | string | sí | sí | no | Total deducciones | O | PK:1157 |
| `total_voucher` | string | sí | sí | no | Neto a pagar | O | PK:1158 |
| `replacing_predecessor` | object | — | sí | — | `number`, `cune`, `generation_date` | O | PK:1715 |
| `deleting_predecessor` | object | — | — | sí | Igual forma | O | PK:1940 |
| `companyId` | uuid | no | no | no | Alternativa tenant en body (**OA**) | O | OA |
| `attachments` | array | no | no | no | **OA** en payroll/replace; ausente en **PK** y en **OA** `/delete` | O | OA |

## `period`

| Campo | Tipo | Obl. (I) | Notas | Tag | Fuente |
|-------|------|------|-------|-----|--------|
| `date_entry` | date | sí | Ingreso del trabajador | O | PK:1162 |
| `departure_date` | date/null | no | Salida | O | PK:1163 |
| `settlement_start_date` | date | sí | Inicio liquidación | O | PK:1164 |
| `settlement_end_date` | date | sí | Fin liquidación | O | PK:1165 |
| `time_worked` | string/int | sí | Días; mínimo `1`, sin tope máximo | O | PK:1166 |
| `generation_date` | date | sí | Generación | O | PK:1167 |

Ausente en payload de **eliminación** en ejemplo **PK** (**O** PK:1918).

## `general_information`

| Campo | Tipo | Obl. (I) individual/replace | Obl. (I) delete | Tag | Fuente |
|-------|------|-------------------------|-------------|-----|--------|
| `generation_date` | date | sí | sí | O | PK:1171 |
| `generation_time` | time | sí | sí | O | PK:1172 |
| `period_id` | string | sí | no | O | PK:1173, `/ep/payroll-period` |
| `currency_id` | string | sí | no | O | PK:1174 |
| `trm` | string | sí | no | O | PK:1175 |

## `employee`

| Campo | Tipo | Obl. (I) | Tag | Fuente |
|-------|------|------|-----|--------|
| `worker_type_id` | int | sí | O | PK:1179, `/ep/worker-type` |
| `worker_subtype_id` | int | sí | O | PK:1180 |
| `high_risk_pension` | boolean | sí | C | PK:1181 (**CNO9**: ejemplo **PK** usa string `"false"`) |
| `identity_document_id` | string | sí | O | PK:1182 |
| `document_number` | string | sí | O | PK:1183 |
| `first_surname` | string | sí | O | PK:1184 |
| `second_surname` | string | no | O | PK:1185 |
| `first_name` | string | sí | O | PK:1186 |
| `other_names` | string | no | O | PK:1187 |
| `working_country_id` | int | sí | O | PK:1188 |
| `work_city_id` | int | sí | O | PK:1189 |
| `work_address` | string | sí | O | PK:1190 |
| `integral_salary` | boolean | sí | C | PK:1191 (**CNO9**) |
| `contract_type_id` | int | sí | O | PK:1192 |
| `salary` | string | sí | O | PK:1193 |
| `worker_code` | string | sí | O | PK:1151, PK:884 |

Ausente en **eliminación** (**O** PK:1918).

## `payment`

| Campo | Tipo | Obl. (I) | Tag | Fuente |
|-------|------|------|-----|--------|
| `payment_method_id` | string | sí | O | PK:1197, facturas catálogos |
| `means_payment_id` | string | sí | O | PK:1198 |
| `bank` | string | no | O | PK:1199 |
| `account_type` | string | no | O | PK:1200 |
| `account_number` | string | no | O | PK:1201 |

Ausente en **eliminación**.

## `earn` (devengados)

Bloques documentados en **PK** (~1203-1286). Mínimo habitual en ejemplos: `basic` (+ a menudo `transport` y listas de horas en cero). Tipos JSON según **PK** y **PM:1835**:

| Bloque | Tipo JSON | Tag | Fuente |
|--------|-----------|-----|--------|
| `basic` | objeto | O | PK:1207-1208 |
| `transport` | objeto | O | PK:1210-1214 |
| `HEDs`, `HENs`, `HRNs`, `HEDDFs`, `HRDDFs`, `HENDFs`, `HRNDFs` | array de objetos | O | PK:903, PK:1216-1227, PM:1835 |
| `vacations` | objeto (`common`, `paid`) | O | PK:1229-1257 |
| `bonus`, `cesantias` | objeto | O | PK:1259-1269 |
| `incapacity` | array de objetos | O | PK:988, PK:1271-1273 |
| `licenses` | objeto (`licenseMP`, `licenseR`, `licenseNR`) | O | PK:1275-1277 |
| `bonuses`, `assistances`, `legal_strikes`, `other_concepts`, `compensations`, `bondEPCTVs`, `commissions`, `payments_third_party`, `advances` | array de objetos | O | PK:1017+, PK:1279-1286, PM:1835 |
| `endowment`, `sustaining_support`, `teleworking`, `withdrawal_bonus`, `indemnification`, `refund` | escalar string | O | PK:1284-1286, PM:1835 |

### Subcampos — `basic`

| Campo | Tipo | Tag | Fuente |
|-------|------|-----|--------|
| `worked_days` | string | O | PK:1207 |
| `salary_worked` | string | O | PK:1208 |

### Subcampos — `transport`

| Campo | Tipo | Tag | Fuente |
|-------|------|-----|--------|
| `transportation_assistance` | string | O | PK:1212 |
| `viatic_maintenance` | string | O | PK:1213 |
| `viatic_non_salary_maintenance` | string | O | PK:1214 |

### Subcampos — `vacations`

| Bloque | Campo | Tipo | Tag | Fuente |
|--------|-------|------|-----|--------|
| `common` | `start_date`, `final_date`, `amount`, `payment` | date/string | O | PK:1231-1236 |
| `paid` | `amount`, `payment` | string | O | PK:1237-1240 |

### Subcampos — `bonus` y `cesantias`

| Bloque | Campo | Tipo | Tag | Fuente |
|--------|-------|------|-----|--------|
| `bonus` | `amount`, `payment`, `non_salary_payment` | string | O | PK:1261-1263 |
| `cesantias` | `payment`, `percentage`, `interest_payment` | string | O | PK:1267-1269 |

### Subcampos — `licenses`

| Bloque | Campos | Notas | Tag | Fuente |
|--------|--------|-------|-----|--------|
| `licenseMP`, `licenseR` | `start_date`, `final_date`, `amount`, `payment` | | O | PK:1277 |
| `licenseNR` | `start_date`, `final_date`, `amount` | Sin `payment` en ejemplo **PK** | O | PK:1011-1015, PK:1277 |

### Subcampos — horas y recargos (cada elemento de `HEDs`…`HRNDFs`)

| Campo | Tipo | Notas | Tag | Fuente |
|-------|------|-------|-----|--------|
| `start_time` | time/null | Inicio; nullable | O | PK:1218-1222 |
| `final_hour` | time/null | Fin; nullable | O | PK:1218-1222 |
| `amount` | string | Cantidad horas | O | PK:1218-1222 |
| `percentage` | string | 2 decimales en XML | O | PK:1227 |
| `payment` | string | Valor pagado | O | PK:1218-1222 |

### Subcampos — `incapacity[]`

| Campo | Tipo | Notas | Tag | Fuente |
|-------|------|-------|-----|--------|
| `start_date`, `final_date` | date | Rango | O | PK:1273 |
| `amount`, `payment` | string | Días/monto | O | PK:1273 |
| `type_id` | int/string | Catálogo `/ep/disability-type` | O | PK:1273 |

### Subcampos — listas varias (`earn`)

| Bloque | Campos por elemento | Tag | Fuente |
|--------|---------------------|-----|--------|
| `bonuses` | `bonusS`, `bonusNS` | O | PM:1835, PK:1281 |
| `assistances` | `assistanceS`, `assistanceNS` | O | PM:1835 |
| `legal_strikes` | `start_date`, `final_date`, `amount` | O | PM:1835 |
| `other_concepts` | `description`, `conceptS`, `conceptNS` | O | PM:1835 |
| `compensations` | `compensationO`, `compensationE` (array de objetos en PM/PK) | O | PK:1043-1048, PM:1835 |
| `bondEPCTVs` | `paymentS`, `paymentNS`, `payment_foodS`, `payment_foodNS` | O | PM:1835 |
| `commissions` | `commission` | O | PM:1835 |
| `payments_third_party` | `payment_third_party` | O | PM:1835 |
| `advances` | `advance` | O | PM:1835 |

## `deductions`

| Bloque | Tipo JSON | Notas | Tag | Fuente |
|--------|-----------|-------|-----|--------|
| `health` | objeto | `percentage`, `deduction`; nodos obligatorios en `0.00` si aplica (**ZB01**, **NIE164**) | O | PK:1290-1301 |
| `pension_fund` | objeto | Igual (**ZB01**, **NIE166**) | O | PK:1295-1301 |
| `fundSP` | objeto | Solidaridad + subsistencia. Subcampos (string): `percentage`, `deduction`, `percentageSub`, `deductionSub` | O | PK:1304-1309 |
| `trade_union`, `sanctions`, `libranzas`, `third_party_payment`, `advances`, `other_deductions` | array de objetos | Ver subcampos | O | PK:1311-1336, PM:1835 |
| `voluntary_pension`, `retefuente`, `afc`, `cooperative`, `tax_embargo`, `complementary_plan`, `education`, `refund`, `debt` | escalar string | | O | PK:1338-1372 |

### Subcampos — listas (`deductions`)

| Bloque | Campos por elemento | Tag | Fuente |
|--------|---------------------|-----|--------|
| `trade_union` | `percentage`, `deduction` | O | PK:1312-1314 |
| `sanctions` | `sanctionPublic`, `sanctionPriv` | O | PK:1316-1319, PM:1835 |
| `libranzas` | `description`, `deduction` | O | PK:1321-1324 |
| `third_party_payment` | `third_party_pay` | O | PK:1326-1328 |
| `advances` | `advance` | O | PK:1330-1332 |
| `other_deductions` | `other_deduction` | O | PK:1334-1336 |

## Coherencia de totales

**PK** exige `total_earned`, `deductions_total`, `total_voucher` coherentes con devengados y deducciones; el ejemplo largo **PK:1137-1140** / **PM:1835** no cuadra en devengados ni deducciones (**C** **CNO6**). Validar aritmética antes de emitir.

## Ejemplo — nómina individual (mínima)

```json
{
  "uuid": "a1b2c3d4-e5f6-4789-a012-3456789abcde",
  "resolution_number": "RESOLUCION_SANDBOX",
  "document_number": "1",
  "generation_city_id": "149",
  "worker_code": "EMP001",
  "novelty": false,
  "pay_day": "2024-01-31",
  "period": {
    "date_entry": "2020-01-01",
    "departure_date": null,
    "settlement_start_date": "2024-01-01",
    "settlement_end_date": "2024-01-31",
    "time_worked": "30",
    "generation_date": "2024-01-25"
  },
  "general_information": {
    "generation_date": "2024-01-25",
    "generation_time": "10:00:00",
    "period_id": "5",
    "currency_id": "272",
    "trm": "0"
  },
  "notes": "",
  "employee": {
    "worker_type_id": 1,
    "worker_subtype_id": 1,
    "high_risk_pension": false,
    "identity_document_id": "1",
    "document_number": "1234567890",
    "first_surname": "APELLIDO1",
    "second_surname": "APELLIDO2",
    "first_name": "NOMBRE",
    "other_names": "",
    "working_country_id": 45,
    "work_city_id": 149,
    "work_address": "Direccion laboral ejemplo",
    "integral_salary": false,
    "contract_type_id": 1,
    "salary": "1000000",
    "worker_code": "EMP001"
  },
  "payment": {
    "payment_method_id": "1",
    "means_payment_id": "10",
    "bank": "BANCO_EJEMPLO",
    "account_type": "AHORROS",
    "account_number": "00000000000"
  },
  "earn": {
    "basic": {
      "worked_days": "30",
      "salary_worked": "1000000"
    },
    "transport": {
      "transportation_assistance": "0",
      "viatic_maintenance": "0",
      "viatic_non_salary_maintenance": "0"
    }
  },
  "deductions": {
    "health": {
      "percentage": "4",
      "deduction": "40000"
    },
    "pension_fund": {
      "percentage": "4",
      "deduction": "40000"
    },
    "fundSP": {
      "percentage": "0",
      "deduction": "0",
      "percentageSub": "0",
      "deductionSub": "0"
    }
  },
  "total_earned": "1000000",
  "deductions_total": "80000",
  "total_voucher": "920000"
}
```

## Ejemplo — reemplazo (extracto)

Misma estructura que la individual más `replacing_predecessor`. Totales coherentes con un salario corregido.

```json
{
  "uuid": "b2c3d4e5-f6a7-4890-b123-456789abcdef",
  "resolution_number": "RESOLUCION_SANDBOX",
  "document_number": "2",
  "generation_city_id": "149",
  "worker_code": "EMP001",
  "novelty": false,
  "pay_day": "2024-01-31",
  "replacing_predecessor": {
    "number": "PREF1",
    "cune": "CUNE_EJEMPLO",
    "generation_date": "2024-01-25"
  },
  "period": {
    "date_entry": "2020-01-01",
    "departure_date": null,
    "settlement_start_date": "2024-01-01",
    "settlement_end_date": "2024-01-31",
    "time_worked": "30",
    "generation_date": "2024-01-26"
  },
  "general_information": {
    "generation_date": "2024-01-26",
    "generation_time": "11:00:00",
    "period_id": "5",
    "currency_id": "272",
    "trm": "0"
  },
  "employee": {
    "worker_type_id": 1,
    "worker_subtype_id": 1,
    "high_risk_pension": false,
    "identity_document_id": "1",
    "document_number": "1234567890",
    "first_surname": "APELLIDO1",
    "second_surname": "APELLIDO2",
    "first_name": "NOMBRE",
    "other_names": "",
    "working_country_id": 45,
    "work_city_id": 149,
    "work_address": "Direccion laboral ejemplo",
    "integral_salary": false,
    "contract_type_id": 1,
    "salary": "1100000",
    "worker_code": "EMP001"
  },
  "payment": {
    "payment_method_id": "1",
    "means_payment_id": "10"
  },
  "earn": {
    "basic": {
      "worked_days": "30",
      "salary_worked": "1100000"
    },
    "transport": {
      "transportation_assistance": "0",
      "viatic_maintenance": "0",
      "viatic_non_salary_maintenance": "0"
    }
  },
  "deductions": {
    "health": {
      "percentage": "4",
      "deduction": "44000"
    },
    "pension_fund": {
      "percentage": "4",
      "deduction": "44000"
    },
    "fundSP": {
      "percentage": "0",
      "deduction": "0",
      "percentageSub": "0",
      "deductionSub": "0"
    }
  },
  "total_earned": "1100000",
  "deductions_total": "88000",
  "total_voucher": "1012000"
}
```

## Ejemplo — eliminación

```json
{
  "uuid": "c3d4e5f6-a7b8-4901-a234-567890abcdef",
  "resolution_number": "RESOLUCION_SANDBOX",
  "document_number": "3",
  "generation_city_id": "149",
  "deleting_predecessor": {
    "number": "PREF1",
    "cune": "CUNE_INDIVIDUAL_EJEMPLO",
    "generation_date": "2024-01-25"
  },
  "general_information": {
    "generation_date": "2024-01-27",
    "generation_time": "09:00:00"
  },
  "notes": "Eliminacion por error de liquidacion"
}
```