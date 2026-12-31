# Guía del monorepo coral para agentes

Esta es la única guía operativa del monorepo. Los archivos `CLAUDE.md` y `GEMINI.md` solo apuntan aquí.

Leer [docs/architecture.md](docs/architecture.md) antes de cambiar arquitectura, datos o dominio. Misión y registro de decisiones: pendientes; no inventar su contenido.

## Alcance

- La IA mantiene el software; no factura autónomamente.
- No convertir coral en ERP ni anticipar módulos.
- Implementar capacidades pequeñas con fronteras comprobables.

## Proyecto open source

coral es un producto de código abierto: todo lo que entra al repo es público. Nunca subir secretos, llaves, certificados, datos de clientes ni `.env`; los ejemplos usan valores ficticios.

## Forma de trabajo

- Todo agente que construya este software crea subagentes según la tarea pedida: divide el trabajo en partes con alcance claro, delega cada parte a un subagente adecuado y audita lo que devuelve antes de integrarlo.

## Estilo de código

- Código sin comentarios. La lógica debe entenderse con solo leer el código.
- Claridad antes que astucia: nombres explícitos, funciones cortas, flujo directo. La velocidad la da Rust; no sacrificar legibilidad por micro-optimizaciones.
- Si un fragmento necesita un comentario para entenderse, se reescribe hasta que no lo necesite.

## Logs

- Siempre hay logs. Cada operación relevante (peticiones, emisiones, integraciones externas, errores y reintentos) deja un log estructurado con contexto suficiente para reconstruir qué pasó.
- Los logs nunca incluyen secretos, tokens, contraseñas ni claves.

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

## Instalación

- Para instalar, configurar o arrancar coral, seguir [.claude/skills/instalar-coral/SKILL.md](.claude/skills/instalar-coral/SKILL.md). Sirve para cualquier agente, no solo Claude.
- `scripts/instalar.sh` prepara base, configuración de Neon Auth, migraciones, claves y `.env`; `scripts/arrancar.sh` levanta backend y frontend (y el contenedor `coral-postgres` en modo local si existe).
- Las pruebas de PostgreSQL cambian la clave de `coral_app`: nunca correrlas contra la base de la aplicación. Usar `scripts/test-neon.sh`, que crea y borra una rama temporal de Neon.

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

- `frontend/` — interfaz portada con el diseño original, incluido el pajarito.
  - `public/`, `src/`, `tests/`.
- `backend/` — API en Rust (workspace de Cargo).
  - `crates/domain` (`coral-domain`): reglas de negocio puras.
  - `crates/infra` (`coral-infra`): PostgreSQL e integraciones vía adaptadores.
  - `crates/app` (`coral-app`): casos de uso de facturas, notas, administración y titular del token, sin dependencias de HTTP.
  - `crates/api` (`coral-api`): servidor HTTP.
  - `migrations/`: migraciones SQL.
  - `tests/`: pruebas de integración.
