# Compra de certificados bajo demanda

coral tramita el certificado de firma digital con MATICERTS como proveedor. El usuario empieza y termina en coral. Nadie compra cupos por adelantado: cada compra crea una sola orden MATICERTS.

Contrato del proveedor: [docs/matias/maticerts](../matias/maticerts/README.md). Este documento no repite ese contrato.

## Modalidades

Quien despliega coral elige una modalidad por configuración. Cada compra guarda su modalidad y no la cambia.

| | `cuenta_propia` (por defecto) | `reventa` |
|---|---|---|
| Para quién | Una empresa que instala coral y compra su propio certificado. | Quien opera una instancia y vende certificados a sus clientes. |
| Cuenta MATICERTS | La de la empresa (`empresas.maticerts_cuenta_id`). | La del operador de la instancia. |
| Cobro al cliente | Ninguno. | Pasarela del operador (Mercado Pago). |
| Quién paga la orden MATICERTS | El admin de la empresa, por PSE en su portal MATICERTS. | El súper admin, por PSE en el portal del operador. |
| Precio de venta | No existe. | Configurado por el operador; queda fijo en cada compra. |
| Estados propios | — | `pagada`, `reembolsada`. |

En las dos, coral crea la orden, consulta su estado y sigue con la solicitud, el KYC y el `.p12`.

## Decisiones

| Decisión | Valor |
|----------|-------|
| Inventario de cupos | Ninguno. Una orden por compra. |
| Pago de la orden MATICERTS | Manual en la primera versión, por PSE en el portal MATICERTS. coral solo crea la orden y consulta su estado. |
| `POST /orders/{uuid}/pay` | No se usa en la primera versión (sin prueba real, **SZ7**). |
| `.p12` y PIN | Cifrados en `secretos_empresa`, nunca en logs ni respuestas API. |

## Flujo en `reventa`

En `cuenta_propia` no existen Mercado Pago ni el paso de cobro: la compra va de `pendiente_pago` a `orden_creada`, y quien paga la orden es el admin de la empresa.

```mermaid
sequenceDiagram
    actor C as Cliente
    participant K as coral
    participant MP as Mercado Pago
    actor A as Súper admin
    participant M as MATICERTS
    participant V as Viafirma
    participant F as Matías facturación

    C->>K: Elige vigencia, datos del titular, acepta términos
    K->>MP: Crea preferencia (external_reference = empresa y compra)
    C->>MP: Paga
    MP-->>K: Webhook
    K->>MP: Consulta el pago (no confía en el webhook)
    K->>M: GET /pricing y POST /orders
    K-->>A: Aviso: orden por pagar
    A->>M: Paga la orden por PSE en el portal
    K->>M: GET /orders/{uuid} hasta PAID
    K->>M: POST /certificate-request
    K-->>C: Enlace KYC
    C->>V: Completa el KYC
    K->>M: GET .../issuance hasta listo
    K->>M: Descarga .p12 (por UUID)
    K->>F: POST /certificate o PUT /certificate/{id}
    K-->>C: Certificado activo
```

## Estados de una compra

El diagrama muestra `reventa`. `cuenta_propia` va de `pendiente_pago` a `orden_creada` (o a `requiere_revision` si `POST /orders` termina con resultado incierto) y desde `requiere_revision` vuelve a `orden_creada` cuando se recuperan UUID y costo, o pasa a `cancelada` si se confirma que la orden nunca existió o nadie la pagó. No usa `pagada` ni `reembolsada`.

```mermaid
stateDiagram-v2
    [*] --> pendiente_pago
    pendiente_pago --> pagada
    pendiente_pago --> cancelada
    cancelada --> requiere_revision
    pagada --> orden_creada
    orden_creada --> cupo_disponible
    cupo_disponible --> solicitada
    solicitada --> kyc_pendiente
    kyc_pendiente --> emitida
    emitida --> registrada
    registrada --> [*]
    pagada --> requiere_revision
    orden_creada --> requiere_revision
    cupo_disponible --> requiere_revision
    solicitada --> requiere_revision
    kyc_pendiente --> requiere_revision
    emitida --> requiere_revision
    requiere_revision --> pagada
    requiere_revision --> orden_creada
    requiere_revision --> cupo_disponible
    requiere_revision --> solicitada
    requiere_revision --> kyc_pendiente
    requiere_revision --> emitida
    requiere_revision --> registrada
    requiere_revision --> reembolsada
    reembolsada --> [*]
```

| Estado | Significado | Quién lo mueve |
|--------|-------------|----------------|
| `pendiente_pago` | Compra creada; el cliente no pagó. | Cliente |
| `pagada` | Mercado Pago confirmó el cobro, consultado por API. | Webhook + consulta |
| `orden_creada` | Existe orden MATICERTS `PENDING`. Espera el pago del súper admin (`reventa`) o del admin de la empresa (`cuenta_propia`). | coral |
| `cupo_disponible` | La orden MATICERTS está `PAID`. | Consulta de orden |
| `solicitada` | Existe solicitud MATICERTS (id numérico y UUID). | coral |
| `kyc_pendiente` | El cliente tiene el enlace KYC. | coral |
| `emitida` | `.p12` y PIN descargados y cifrados. | coral |
| `registrada` | Certificado activo en Matías facturación. Estado final. | coral |
| `requiere_revision` | Resultado incierto o fallo. Una persona concilia antes de seguir. | Cualquier paso |
| `reembolsada` | Se devolvió el dinero al cliente. Estado final. | Súper admin |
| `cancelada` | Compra cancelada sin orden pagada. En `reventa` solo sale a `requiere_revision` si llega un pago tardío; en `cuenta_propia` es estado final. | Cliente o vencimiento |

`requiere_revision` vuelve al estado que corresponde después de la conciliación. La base no deja volver a un estado anterior a las referencias que ya existen: una compra con orden MATICERTS no vuelve a `pagada`, porque eso permitiría crear una segunda orden. Las transiciones permitidas, por modalidad, están en la función `compra_certificado_transicion_permitida` y la coherencia en la restricción `compras_certificado_estado_coherente_con_referencias`, ambas en la migración `0008`.

## Reglas de seguridad y dinero

1. Mercado Pago: el webhook solo dispara una consulta. Solo el pago confirmado consultado por API se guarda en `pasarela_pago_id` y mueve la compra a `pagada` (o de `cancelada` a `requiere_revision` si es tardío); los intentos fallidos o pendientes no se guardan ahí ni bloquean la compra.
2. El webhook llega sin contexto de empresa. `external_reference` lleva `empresa_id` y `compra_id`; coral abre la transacción con ese contexto y verifica que la compra exista en esa empresa.
3. `POST /orders` con resultado incierto: la compra pasa a `requiere_revision`. No se crea otra orden sin conciliar (**CZ8**).
4. Una compra tiene como máximo una orden MATICERTS. La base impide reutilizar o reemplazar el UUID de orden ya guardado; evitar un segundo `POST /orders` concurrente requiere además reserva exclusiva y persistente antes de llamar al proveedor y conciliación ante resultados inciertos.
5. El precio y los datos del titular quedan fijos desde que existe la preferencia de pago. El costo MATICERTS queda fijo con la orden.
6. Una compra nunca se borra si el cobro ya empezó; se cancela. `coral_app` no tiene permiso `DELETE` sobre la tabla.
7. Antes de `POST .../issue`, siempre `GET .../issuance` (**CZ10**). La descarga usa el UUID de la solicitud (**CZ7**).
8. Logs estructurados en cada paso, sin tokens, PIN, `payment_token`, `p12_base64` ni respuestas crudas.

## Bloqueos externos

| Bloqueo | Afecta | Acción |
|---------|--------|--------|
| Términos y consentimiento fuera de la API (**CZ5**, **CZ14**) | Paso de solicitud | Preguntar a MATICERTS si vale la aceptación registrada en coral. |
| Descarga exportable o custodia (**CZ11**) | Pasos `emitida` y `registrada` | Confirmar con MATICERTS el producto de la cuenta. |
| Catálogos y multipart de solicitud (**CZ4**, **CZ15**) | Paso de solicitud | Probar en sandbox MATICERTS. |

## Desfase de caja (solo `reventa`)

Mercado Pago puede retener el dinero del cliente antes de liberarlo. La plataforma paga la orden MATICERTS con su dinero mientras tanto. Para limitar el riesgo: liberación inmediata en Mercado Pago, o una venta abierta a la vez.

## Entregas

Cada entrega es una PR pequeña con pruebas.

| # | Entrega | Verificación |
|---|---------|--------------|
| 1 | Migración `0008`: tablas, transiciones, RLS. | Pruebas PostgreSQL de RLS y transiciones. |
| 2 | Dominio: estados y transiciones de compra en `coral-domain`. | Pruebas unitarias. |
| 3 | Adaptador Mercado Pago en `crates/infra` (preferencia, consulta de pago). | Mock HTTP. |
| 4 | API: crear compra, webhook, consulta de estado. Panel súper admin: crear orden, ver órdenes por pagar. | Pruebas HTTP. |
| 5 | Adaptador MATICERTS: solicitud, issuance, KYC, descarga. | Mock HTTP; luego sandbox. |
| 6 | Registro del `.p12` en Matías facturación. | Mock HTTP; luego habilitación. |
| 7 | Frontend: asistente de compra y estado. | `npm test`, `npm run build`. |
