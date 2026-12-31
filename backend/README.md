# backend

API de coral en Rust, organizada como workspace de Cargo.

## Estructura

- `crates/domain` (`coral-domain`, lib) — reglas de negocio puras, sin dependencias de framework ni de base de datos.
- `crates/infra` (`coral-infra`, lib) — persistencia en PostgreSQL e integraciones externas vía adaptadores. Depende de `coral-domain`.
- `crates/app` (`coral-app`, lib) — casos de uso de facturas y notas (borradores, emisión, conciliación y liberación), administración, aprovisionamiento de Casa de Software y titular del token, sin dependencias de HTTP. Depende de `coral-domain` y `coral-infra`.
- `crates/api` (`coral-api`, bin) — servidor HTTP. Depende de `coral-app`, `coral-domain` y `coral-infra`.
- `migrations/` — migraciones SQL de PostgreSQL.
- `tests/` — pruebas de integración.

## Variables de entorno

Requeridas para iniciar el servidor:

- `DATABASE_URL` — cadena de conexión PostgreSQL de la aplicación usando un rol no propietario (ej. `postgres://coral_app:coral_app_pass_ejemplo@127.0.0.1:5432/coral`).
- `CORAL_JWKS_URL` — URL del endpoint JWKS para validar tokens JWT (ej. `https://example.neonauth.example.aws.neon.tech/neondb/auth/.well-known/jwks.json`). Se aceptan algoritmos asimétricos `EdDSA`, `ES256` y `RS256`.
- `CORAL_JWT_ISSUER` — emisor (`iss`) esperado en los JWT. Con Neon Auth debe ser el origen de la URL de Neon Auth sin la ruta `/<db>/auth` (ej. `https://example.neonauth.example.aws.neon.tech`).

Opcionales y cifrado de secretos:

- `CORAL_BOOTSTRAP_ADMIN_ID` — UUID (claim `sub`) del único usuario que puede crear la empresa de la instalación. Sin esta variable no se puede crear desde la API.
- `CORAL_JWT_AUDIENCE` — audiencia (`aud`) esperada en los JWT (por defecto `authenticated`). Con Neon Auth debe ser el mismo origen de la URL de Neon Auth (sin `/<db>/auth`).
- `CORAL_BIND_ADDR` — dirección y puerto de escucha (por defecto `127.0.0.1:8000`). Tiene prioridad sobre `PORT`.
- `PORT` — puerto de escucha en `0.0.0.0:<PORT>` cuando `CORAL_BIND_ADDR` no está definida.
- `CORAL_STATIC_DIR` — directorio del build estático de Vite para servir el frontend desde el mismo origen con fallback SPA a `index.html`.
- `CORAL_CORS_ORIGIN` — orígenes CORS permitidos, separados por coma.
- `CORAL_SECRETS_KEY` — clave en base64 de 32 bytes para cifrado AES-256-GCM en `infra`; nunca se guarda en la base de datos.
- `CORAL_MATIAS_URL_PRODUCCION` — URL base HTTPS del proveedor Matías en producción. Sin ella, una empresa en producción no puede guardar el token (se verifica contra su NIT) ni emitir; en habilitación se usa el endpoint de sandbox.
- `CORAL_MATIAS_CASA_SOFTWARE_TOKEN_SANDBOX` y `CORAL_MATIAS_CASA_SOFTWARE_TOKEN_PRODUCCION` — token de la cuenta Casa de Software de cada ambiente; con él, crear la empresa crea su subcuenta en Matías. Opcionales `CORAL_MATIAS_CASA_SOFTWARE_COMPANY_UUID_SANDBOX` y `_PRODUCCION`. Ver [modelos de conexión](../docs/modelos-conexion-matias.md).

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

Si `coral_app` se crea después de migrar, repetir los `GRANT` de los bloques finales de `0001`, `0003`, `0004`, `0006`, `0007`, `0008`, `0009`, `0010` y `0012`.

Una base que ya tenía empresas antes de `0004` registra la más antigua como la de la instalación; eso requiere que el rol que migra sea superusuario o tenga `BYPASSRLS`. Si no lo tiene, insertar la fila en `instalacion` a mano.

## Ejecutar el servidor

Desde `backend/`:

```bash
cargo run -p coral-api
```

Endpoints disponibles:

- `GET /health` — verificación de estado (`status` y `version`).
- `GET /me` — requiere `Authorization: Bearer <token>` y devuelve `user_id`, `email` y las empresas asociadas (`companies`); `can_issue` y campos relacionados se calculan por empresa con el rol, la existencia del token del proveedor y la resolución fiscal completa (sin descifrar secretos).
- `GET /setup`, `POST /companies`, `GET|PUT /companies/{company_id}`, `GET|PUT|DELETE …/logo`, `GET|POST /companies/{company_id}/users`, `PATCH …/users/{user_id}`, `GET|PUT|DELETE …/matias-token`, `POST …/matias-connection/retry`, `GET /platform/companies[/{company_id}]`. Entradas, permisos y códigos de error en [docs/arquitectura-mcp.md](../docs/arquitectura-mcp.md).
- Facturas bajo `/companies/{company_id}/invoices`: listar, crear, detalle, `PATCH`, `POST …/calculate`, `POST …/{invoice_id}/issue` (cabecera obligatoria `Idempotency-Key`, 1–128 caracteres ASCII visibles), `POST …/{invoice_id}/reconcile`, `POST …/{invoice_id}/release` (solo admin), `GET …/{invoice_id}/documents/{pdf|xml}`, `GET …/provider-history` (paginación y filtros por query).

Emisión:

- Antes de reservar la factura se exige correo del cliente, documento solo con dígitos (NIT, CC y TI), total mayor que cero y fecha de emisión dentro de la vigencia de la resolución. Si falta algo responde `422` y la factura sigue en borrador.
- El `POST` de emisión nunca se reintenta. Termina y se registra aunque el cliente HTTP se desconecte.
- Un `422` deja la factura en `validation_error` y un rechazo de la DIAN en `rejected`; ambas se corrigen y reenvían sobre la misma factura.
- `401`, `402`, `403`, `404` y `429` no envían: la factura vuelve a su estado anterior y se puede reintentar.
- Un resultado incierto deja la factura en `unknown` (o `submitting` si el proceso se detuvo). Se resuelve con `reconcile` o, como último recurso, con `release`.
- Estados, códigos, reenvío y consecutivos: [docs/arquitectura-mcp.md](../docs/arquitectura-mcp.md#estados-de-factura).
- El PDF se pide con `POST /documents/pdf/{trackId}` usando el CUFE, así que toda factura autorizada con CUFE lo ofrece.

Un fallo al descargar el JWKS responde `503`; un token inválido o expirado responde `401` con `WWW-Authenticate: Bearer`.

## Alta de la empresa, usuarios y super-admin

1. La persona que instala crea su cuenta en el proveedor de autenticación y pone su UUID en `CORAL_BOOTSTRAP_ADMIN_ID`.
2. Entra a la interfaz, crea la empresa y queda como `admin`.
3. Cada persona nueva crea su cuenta, entra a Coral, copia el identificador que ve en pantalla y se lo da a un `admin`, que la agrega en «Usuarios».
4. El `admin` guarda el token de Matías y completa la resolución.

No se vincula por correo y no hay invitaciones. Los usuarios no se borran: se desactivan.

El super-admin es un rol de solo lectura que solo se asigna en la base, con un rol propietario:

```sql
BEGIN;
SELECT set_config('app.usuario_id', '00000000-0000-0000-0000-000000000000', true);
INSERT INTO administradores_plataforma (usuario_id) VALUES ('00000000-0000-0000-0000-000000000000');
COMMIT;
```

## Pruebas y verificación

Ejecutar desde `backend/`:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

El feature `pruebas` de `coral-infra` (no activo por defecto) expone constructores de MATICERTS apuntados a un mock local y timeout configurable; solo lo usan las pruebas y no debe activarse en producción.

El feature `http-client` de `coral-infra` (activo por defecto) incluye los clientes HTTP de Matías, MATICERTS y JWKS. `coral-app` depende de `coral-infra` sin ese feature para no arrastrar dependencias de HTTP.

Para ejecutar también la prueba de integración de RLS contra una base de datos PostgreSQL real:

```bash
CORAL_TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55432/coral_test cargo test
```

Sin `CORAL_TEST_DATABASE_URL`, la prueba de RLS imprime `SKIP` y no verifica nada: antes de integrar cambios de datos o aislamiento, correrla contra PostgreSQL real.

El rol de `CORAL_TEST_DATABASE_URL` tiene que ser superusuario o tener `BYPASSRLS`, porque las pruebas siembran datos saltando RLS; también necesita `CREATEDB` y `CREATEROLE`. Las pruebas crean o actualizan `coral_app` con una clave aleatoria en cada ejecución y fallan si ese rol tiene `SUPERUSER`, `BYPASSRLS`, `CREATEDB` o `CREATEROLE`, o si pertenece a otro rol. Nunca apuntar esta URL a la base de la aplicación. Para usar una rama temporal de Neon: `scripts/test-neon.sh`.

Para que CI no pase en verde omitiendo las pruebas de base de datos, definir `CORAL_REQUIRE_DB_TESTS=1`: si además falta `CORAL_TEST_DATABASE_URL`, las pruebas de PostgreSQL fallan con pánico en lugar de omitirse.

```bash
CORAL_REQUIRE_DB_TESTS=1 CORAL_TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55432/coral_test cargo test
```

Si la base local `coral_test` es anterior a `0002_decisiones_dueno.sql`, puede tener filas que violan sus restricciones (rol `operador` o NIT duplicado) y la migración fallará con `23514` o `23505`. Recrear la base de pruebas antes de volver a correr las pruebas (ajustar host y puerto si el entorno local es distinto):

```bash
psql -h /tmp -p 55432 -U postgres -c "drop database coral_test" -c "create database coral_test"
```

## Integración continua

Dos workflows en `.github/workflows/` corren en cada `push` y `pull_request` sobre `ubuntu-latest`:

- `backend.yml` — levanta PostgreSQL 17 como servicio (`coral_test`, autenticación `trust`), instala Rust 1.85.1 con `rustfmt` y `clippy`, y ejecuta `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` y `cargo test` desde `backend/` con `CORAL_REQUIRE_DB_TESTS=1` y `CORAL_TEST_DATABASE_URL` apuntando al servicio.
- `frontend.yml` — usa Node 20 con caché de npm (`frontend/package-lock.json`), y ejecuta `npm ci`, `npm run build`, la instalación de Chromium de Playwright y `npm test` desde `frontend/`.

## Datos de empresa y secretos

`empresa.example.toml` documenta los datos declarativos de la empresa (resolución, régimen, contacto, logo y cuenta del proveedor). Solo lleva valores ficticios y no lo lee el servidor: la carga se hace desde la interfaz o la API.

La clave técnica de la DIAN y el token del proveedor de facturación son secretos: se guardan cifrados en `secretos_empresa` (tipos `clave_tecnica` y `matias_token`), nunca en el TOML ni en columnas de `empresas`.

La migración `0002_decisiones_dueno.sql` restringe los roles a `admin` y `facturador`, hace único el NIT por instalación y añade las columnas de resolución, contacto y cuenta del proveedor (todas nulables).
