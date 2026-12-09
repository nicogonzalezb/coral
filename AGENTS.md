# Guía del monorepo coral para agentes

Esta es la única guía operativa del monorepo. Los archivos `CLAUDE.md` y `GEMINI.md` solo apuntan aquí.

Documentación de misión, arquitectura y decisiones: (pendiente), todavía no existe en este repo. No inventar su contenido.

## Alcance

- La IA mantiene el software; no factura autónomamente.
- No convertir coral en ERP ni anticipar módulos.
- Implementar capacidades pequeñas con fronteras comprobables.

## Reglas de dominio y seguridad

- **Aislamiento por empresa (tenant):** el servidor valida el contexto de empresa en cada operación. Roles de plataforma separados de membresías.
- **Dinero:** en Rust usar `rust_decimal`; nunca `f32` ni `f64`.
- **Documentos autorizados inmutables:** no modificar un documento ya autorizado; corregir con un nuevo documento.
- **Proveedores externos:** solo vía adaptador en `crates/infra`. Separar ambientes (sandbox y producción).
- **Secretos:** nunca registrar tokens, JWT, contraseñas ni claves en logs ni en mensajes de error. `.env` solo en local. No leer secretos para preparar documentación.
- **Emisión ambigua:** ante un resultado incierto de emisión, consultar antes de reintentar.

## Calidad y controles

- No relajar pruebas, RLS, constraints ni CI para obtener verde. Se pueden añadir escenarios y mejorar controles; cambios que debilitan una protección requieren evidencia equivalente y revisión específica.
- No modificar permisos externos, publicar, desplegar ni emitir fuera del alcance autorizado.
- La autorización vigente del usuario prevalece; no pedir de nuevo aprobación ya concedida para el mismo alcance.
- El nombre interno anterior del producto no se usa en este repo: archivos, rutas, paquetes, commits y documentación dicen coral.

## Integraciones que fallan

Método de depuración:

1. Reproducir el fallo.
2. Leer la documentación oficial del proveedor.
3. Formular una hipótesis.
4. Cambiar una sola variable a la vez.
5. Registrar la evidencia.

No inventar observaciones ni repetir variantes a ciegas. Un sandbox no prueba la validación real de producción.

## Verificación

- Backend (desde `backend/`):
  - `cargo fmt --check`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo test`
- Frontend (desde `frontend/`):
  - `npm run build`
  - `npm test`
- SQLite y mocks no verifican RLS ni concurrencia de PostgreSQL; usar PostgreSQL real para esos casos.
- Cambios ejecutables se verifican con HTTP real cuando aplique.

## Revisión adversarial

Solicitarla para cambios de aislamiento, autorización, dinero, emisión o reintentos, migraciones fiscales y controles. Un segundo agente no sustituye las restricciones ni la verificación independiente.

Buscar específicamente:

- consulta sin filtro de tenant;
- referencia cruzada entre empresas;
- secreto en error o log;
- reintento ciego sobre una emisión;
- estado autorizado modificable;
- control desactivado.

Revisar el diff final, no solo el resumen.

## Entrega

- No hacer commit ni push sin autorización.
- Entregar qué cambió, por qué, evidencia de verificación y pendientes.

## Estructura

- `frontend/` — interfaz (pendiente de portar; se conserva el diseño actual, incluido el pajarito).
  - `public/`, `src/`, `tests/`.
- `backend/` — API en Rust (workspace de Cargo).
  - `crates/domain` (`coral-domain`): reglas de negocio puras.
  - `crates/infra` (`coral-infra`): PostgreSQL e integraciones vía adaptadores.
  - `crates/api` (`coral-api`): servidor HTTP.
  - `migrations/`: migraciones SQL.
  - `tests/`: pruebas de integración.
