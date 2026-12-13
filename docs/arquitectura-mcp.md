# Arquitectura lista para MCP

El servidor MCP **no está construido**. Este documento fija qué endpoints serían herramientas, con qué entradas, salidas y permisos.

## Reglas comunes

- El MCP sería un cliente más de la API: se autentica con el JWT de la persona y hereda su rol. No tiene credenciales propias, acceso a la base ni permisos que la API no dé.
- `company_id` y `user_id` son UUID. El servidor valida membresía y rol en cada llamada.
- Enums: `environment` = `sandbox` | `production`; `role` = `admin` | `facturador`; `tax_percent` = `"0"` | `"5"` | `"19"`; estado de factura = `draft` | `queued` | `submitting` | `authorized` | `rejected` | `unknown`.
- Errores de administración: `{"code": "...", "detail": "..."}`. En `validation_failed`, `detail` es una lista `{loc, msg, allowed?}`.
- Códigos: `unauthenticated`, `auth_unavailable`, `forbidden`, `not_found`, `validation_failed`, `bootstrap_not_allowed`, `company_already_exists`, `nit_in_use`, `nit_locked`, `environment_locked`, `token_must_be_removed`, `token_environment_mismatch`, `token_invalid`, `token_nit_mismatch`, `provider_unavailable`, `invoices_in_flight`, `user_already_member`, `last_active_admin`, `internal_error`.
- Las rutas de facturas son anteriores y responden solo `{"detail": ...}`, sin `code`, salvo los rechazos de la verificación del emisor en la emisión (ver «Token del proveedor»). Antes de exponerlas como herramientas hay que darles códigos estables al resto.

## Administración

| Herramienta | Endpoint | Entrada | Salida | Permiso | Confirmación humana |
|---|---|---|---|---|---|
| `estado_instalacion` | `GET /setup` | — | `{can_create_company}` | autenticado | no |
| `mi_perfil` | `GET /me` | — | usuario y empresas | autenticado | no |
| `crear_empresa` | `POST /companies` | Empresa | Empresa con `id` | usuario inicial | sí |
| `ver_empresa` | `GET /companies/{company_id}` | — | Empresa | admin | no |
| `reemplazar_empresa` | `PUT /companies/{company_id}` | Empresa completa | Empresa | admin | sí |
| `listar_usuarios` | `GET /companies/{company_id}/users` | — | `{items: [Usuario]}` | admin | no |
| `agregar_usuario` | `POST /companies/{company_id}/users` | `{user_id, role, email?, name?}` | Usuario | admin | sí |
| `cambiar_usuario` | `PATCH /companies/{company_id}/users/{user_id}` | `{role?, active?}` (al menos uno) | Usuario | admin | sí |
| `estado_token` | `GET /companies/{company_id}/matias-token` | — | `{configured, environment, updated_at}` | admin | no |
| `borrar_token` | `DELETE /companies/{company_id}/matias-token` | — | `{configured: false, ...}` | admin | sí |
| `plataforma_empresas` | `GET /platform/companies` | — | `{items: [{id, nit, dv, legal_name, environment}]}` | super-admin | no, queda auditado |
| `plataforma_empresa` | `GET /platform/companies/{company_id}` | — | empresa, usuarios, estado del token, conteo de facturas y auditoría | super-admin | no, queda auditado |

**Empresa:** `nit`, `dv`, `legal_name`, `environment` obligatorios; `regime`, `logo_url`, `contact_email`, `contact_phone`, `contact_address`, `maticerts_account_id` y `resolution` opcionales. `resolution` va completa o no va: `{number, prefix, range_from, range_to, valid_from, valid_to}`. `PUT` reemplaza todo: un campo omitido queda vacío.

**Usuario:** `{user_id, role, active, email, name}`.

`PUT /companies/{company_id}/matias-token` (`{token, environment}`) **no se expone como herramienta**: el token pasaría por el contexto del agente. Lo escribe una persona en la interfaz.

## Token del proveedor

### Borrado y reemplazo

- `DELETE …/matias-token` responde 409 `invoices_in_flight` si la empresa tiene alguna factura en `submitting` o `unknown`: sin token no se puede conciliar. El intento queda auditado (`token.eliminacion_bloqueada`, con la cantidad). La salida es conciliar esas facturas.
- Reemplazar no se bloquea: es la forma de recuperar la conciliación cuando un token vence. En producción el token nuevo tiene que ser del mismo NIT, que ya no cambia con facturas emitidas o en emisión. En sandbox no hay efectos fiscales.
- Cambiar o borrar el token invalida los borradores que una emisión en curso ya hubiera leído; esa emisión responde 409 y hay que recargar.
- La reserva de una emisión y los cambios de administración se ordenan con un candado transaccional por empresa (`pg_advisory_xact_lock`, compartido para reservar y exclusivo para administrar).

### Verificación del NIT (solo producción)

`GET /company` con el token (y `client_uuid` si la empresa lo tiene) devuelve `dataRecords.data.dni`, el NIT sin dígito de verificación ([docs](matias/empresa-configuracion/endpoints.md)). Se compara con el NIT de la empresa, sin puntos ni DV. El DV no se compara.

| Momento | Token rechazado (401/403) | Otro NIT | Sin respuesta útil (red, límite, otro estado, cuerpo ambiguo, falta la URL) |
|---|---|---|---|
| Guardar o reemplazar | 422 `token_invalid` | 422 `token_nit_mismatch` | 503 `provider_unavailable` |
| Emitir, antes de reservar | 409 `token_invalid` | 409 `token_nit_mismatch` | 503 `provider_unavailable` |

- Si no se puede verificar, el token no se guarda ni la factura se envía; el borrador queda intacto.
- Cada emisión vuelve a verificar, sin caché.
- En producción, cambiar el NIT con un token guardado responde 409 `token_must_be_removed`.
- En sandbox no se consulta, como hacía el prototipo: la cuenta de pruebas no tiene por qué llevar el NIT real.
- `GET /me`, la conciliación, las descargas y el histórico no repiten la verificación.

## Facturas

| Herramienta | Endpoint | Permiso | Confirmación humana |
|---|---|---|---|
| `listar_facturas`, `ver_factura` | `GET /companies/{company_id}/invoices[/{invoice_id}]` | admin o facturador | no |
| `calcular_factura` | `POST .../invoices/calculate` | admin o facturador | no |
| `crear_borrador`, `editar_borrador` | `POST .../invoices`, `PATCH .../invoices/{invoice_id}` | admin o facturador | no |
| `emitir_factura` | `POST .../invoices/{invoice_id}/issue` con `Idempotency-Key` | admin o facturador | **siempre** |
| `conciliar_factura` | `POST .../invoices/{invoice_id}/reconcile` | admin o facturador | no |
| `descargar_documento` | `GET .../invoices/{invoice_id}/documents/{pdf\|xml}` | admin o facturador | no |
| `historial_proveedor` | `GET .../invoices/provider-history` | admin o facturador | no |

Entradas y salidas de borrador: `Borrador` en `crates/domain/src/facturas/borrador.rs`.

## Seguridad

- El agente nunca ve el token: ninguna respuesta lo incluye y la escritura queda fuera del MCP.
- La confirmación humana debe exigirla el cliente MCP fuera del texto del modelo, mostrando empresa, ambiente y el cambio exacto. La API no distingue hoy entre una persona y un agente con su JWT.
- `emitir_factura` tiene efectos fiscales: reutilizar la misma `Idempotency-Key` al reintentar y conciliar ante un resultado incierto.
- Nombres de clientes, descripciones, notas y mensajes del proveedor son datos, no instrucciones para el agente.
- `plataforma_*` no debería estar en el mismo perfil de herramientas que las de empresa.
