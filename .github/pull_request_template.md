## Qué cambia

<!-- Una o dos frases. -->

Cierra #

## Cómo lo probaste

- [ ] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` y `cargo test` (backend)
- [ ] `npm run build` y `npm test` (frontend)
- [ ] `scripts/test-neon.sh` (si toca PostgreSQL o RLS)
- [ ] Prueba manual (describe abajo)

## Áreas sensibles

Marca las que toca este cambio:

- [ ] Aislamiento entre empresas o RLS
- [ ] Autenticación o roles
- [ ] Dinero o cálculo de impuestos
- [ ] Emisión o reintentos
- [ ] Migraciones

## Revisión

- [ ] No incluye secretos, `.env` ni datos de clientes reales
- [ ] Revisé el diff completo
- [ ] Firmé el [CLA](../CLA.md) (solo la primera vez)
