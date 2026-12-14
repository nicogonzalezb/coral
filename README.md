# coral 🪸

- [frontend/](frontend/) — interfaz; se conserva el diseño actual, incluido el pajarito.
- [backend/](backend/) — API en Rust.

## Qué pasa cuando una emisión no sale bien

- Matías no acepta los datos: la factura queda en «Error de validación»; se corrige y se reenvía.
- La DIAN la rechaza: se corrige y se reenvía la misma factura, sin crear otra.
- Token, plan, permisos o límite de Matías: la factura no se envía y queda como estaba.
- Resultado incierto: se consulta al proveedor; nunca se reenvía a ciegas. Si no hay forma de saber, un administrador puede liberarla con un motivo, que queda auditado.

El detalle está en [docs/arquitectura-mcp.md](docs/arquitectura-mcp.md#estados-de-factura).
