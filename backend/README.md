# backend

API de coral en Rust, organizada como workspace de Cargo.

## Estructura

- `crates/domain` (`coral-domain`, lib) — reglas de negocio puras, sin dependencias de framework ni de base de datos.
- `crates/infra` (`coral-infra`, lib) — persistencia en PostgreSQL e integraciones externas vía adaptadores. Depende de `coral-domain`.
- `crates/api` (`coral-api`, bin) — servidor HTTP. Depende de `coral-domain` y `coral-infra`.
- `migrations/` — migraciones SQL de PostgreSQL.
- `tests/` — pruebas de integración.

## Variables de entorno

Requeridas para iniciar el servidor:

- `DATABASE_URL` — cadena de conexión PostgreSQL de la aplicación usando un rol no propietario (ej. `postgres://coral_app:coral_app_pass_ejemplo@127.0.0.1:5432/coral`).
- `CORAL_JWKS_URL` — URL del endpoint JWKS para validar tokens JWT (ej. `https://auth.ejemplo.test/.well-known/jwks.json`).
- `CORAL_JWT_ISSUER` — emisor (`iss`) esperado en los JWT (ej. `https://auth.ejemplo.test/auth/v1`).

Opcionales y cifrado de secretos:

- `CORAL_JWT_AUDIENCE` — audiencia (`aud`) esperada en los JWT (por defecto `authenticated`).
- `CORAL_BIND_ADDR` — dirección y puerto de escucha (por defecto `127.0.0.1:8000`).
- `CORAL_CORS_ORIGIN` — orígenes CORS permitidos, separados por coma.
- `CORAL_SECRETS_KEY` — clave en base64 de 32 bytes para cifrado AES-256-GCM en `infra`; nunca se guarda en la base de datos.

## Rol de PostgreSQL (`coral_app`) y RLS

La aplicación **debe** conectarse como un rol no propietario sin `SUPERUSER` ni `BYPASSRLS` para que las políticas de Row-Level Security (`ENABLE` + `FORCE ROW LEVEL SECURITY`) de PostgreSQL se apliquen en cada consulta.

Antes de ejecutar las migraciones, crear el rol `coral_app` con una contraseña de ejemplo (la migración `0001_init.sql` otorga los permisos correspondientes si el rol existe):

```sql
CREATE ROLE coral_app LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS PASSWORD 'coral_app_pass_ejemplo';
```

## Migraciones

El servidor no ejecuta migraciones al arrancar. Se aplican con el rol propietario, por ejemplo con `sqlx-cli`:

```bash
DATABASE_URL=postgres://propietario@127.0.0.1:5432/coral sqlx migrate run --source migrations
```

Si `coral_app` se crea después de migrar, repetir los `GRANT` del bloque final de `0001_init.sql`.

## Ejecutar el servidor

Desde `backend/`:

```bash
cargo run -p coral-api
```

Endpoints disponibles:

- `GET /health` — verificación de estado (`status` y `version`).
- `GET /me` — requiere `Authorization: Bearer <token>` y devuelve `user_id`, `email` y las empresas asociadas (`companies`). La emisión todavía no existe: cada empresa sale con `can_issue: false`, `issue_block_reason: "emision_no_disponible"` y `can_view_provider_history: false`, y el frontend bloquea la emisión.

Un fallo al descargar el JWKS responde `503`; un token inválido o expirado responde `401` con `WWW-Authenticate: Bearer`.

## Pruebas y verificación

Ejecutar desde `backend/`:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Para ejecutar también la prueba de integración de RLS contra una base de datos PostgreSQL real:

```bash
CORAL_TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55432/coral_test cargo test
```

Sin `CORAL_TEST_DATABASE_URL`, la prueba de RLS imprime `SKIP` y no verifica nada: antes de integrar cambios de datos o aislamiento, correrla contra PostgreSQL real.
