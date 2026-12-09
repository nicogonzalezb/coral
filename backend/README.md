# backend

API de coral en Rust, organizada como workspace de Cargo.

## Crates

- `crates/domain` (`coral-domain`, lib) — reglas de negocio puras, sin dependencias de framework ni de base de datos.
- `crates/infra` (`coral-infra`, lib) — persistencia en PostgreSQL e integraciones externas vía adaptadores. Depende de `coral-domain`.
- `crates/api` (`coral-api`, bin) — servidor HTTP. Depende de `coral-domain` y `coral-infra`.

Otras carpetas:

- `migrations/` — migraciones SQL de PostgreSQL.
- `tests/` — pruebas de integración.

## Comandos

Ejecutar desde `backend/`:

```bash
cargo check                       # verificar que compila
cargo fmt --check                 # formato
cargo clippy --all-targets -- -D warnings
cargo test                        # pruebas
```
