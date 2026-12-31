# coral 🪸

coral es un software de código abierto para emitir factura electrónica ante la DIAN (Colombia).

La DIAN solo recibe documentos electrónicos que llegan a través de proveedores tecnológicos autorizados. Por eso coral no habla directo con la DIAN: se monta sobre la API de un proveedor autorizado. El primero es [Matías](https://docs.matias-api.com); el proveedor va detrás de un adaptador, así que se pueden agregar otros.

## Dos formas de usarlo

- **Instalarlo tú mismo.** Cada instalación atiende a una sola empresa emisora. Pones tu base de datos, tu proveedor de autenticación y tu cuenta de Matías.
- **Usar la versión alojada.** Creas un usuario y facturas, sin instalar nada. La versión alojada vive en otro repositorio y reutiliza los crates de coral.

## Estado actual

| Capacidad | Estado |
|---|---|
| Factura electrónica de venta (borrador, cálculo, emisión, PDF y XML) | Implementado |
| Reenvío tras error de validación o rechazo de la DIAN | Implementado |
| Conciliación de emisiones inciertas y liberación auditada | Implementado |
| Empresa, usuarios con roles (`admin`, `facturador`) y súper admin de solo lectura | Implementado |
| Notas crédito y débito | Pendiente. La API de Matías está documentada en [docs/matias/notas/](docs/matias/notas/) |
| Nómina, POS, documento soporte y RADIAN | Pendiente. Solo documentación del proveedor en [docs/matias/](docs/matias/) |

## Visión

La meta es que otras personas extiendan coral con plugins, por ejemplo uno para restaurantes, y que los publiquen en un marketplace. Esto todavía no existe en el código.

## Arquitectura

```mermaid
flowchart LR
  UI["frontend<br/>React + Vite"] -->|inicio de sesión| AUTH["Neon Auth"]
  UI -->|JWT| API["backend<br/>coral-api (Rust)"]
  API -->|valida JWT con JWKS| AUTH
  API --> DB[("PostgreSQL<br/>con RLS")]
  API -->|adaptador| MATIAS["Matías API"]
  MATIAS --> DIAN["DIAN"]
```

- [frontend/](frontend/): interfaz en React, TypeScript y Vite. Se conserva el diseño actual, incluido el pajarito.
- [backend/](backend/): API en Rust, en un workspace de Cargo con cuatro crates:
  - `coral-domain`: reglas de negocio puras.
  - `coral-infra`: PostgreSQL y adaptadores de proveedores.
  - `coral-app`: casos de uso de facturas, notas, administración y titular del token, sin dependencias de HTTP.
  - `coral-api`: servidor HTTP.

Más detalle en [docs/architecture.md](docs/architecture.md).

## Instalar

### Con Claude Code (un solo prompt)

Abre el repo en Claude Code y escribe:

> Instala coral

Claude sigue [la skill de instalación](.claude/skills/instalar-coral/SKILL.md). Te pregunta el modo, la URL de Neon Auth y el administrador inicial, instala lo que falte, crea la base, aplica las migraciones, genera las claves, escribe los `.env` y arranca todo. Solo se detiene para lo que tienes que hacer tú: iniciar sesión en Neon y activar Neon Auth o crear el usuario administrador.

| Modo | Base de datos | Inicio de sesión | Cuentas necesarias |
|---|---|---|---|
| `local` | PostgreSQL local (Docker `postgres:17` o `--database-url`) | Neon Auth | Neon (para Neon Auth) |
| `nube` | Neon | Neon Auth | Neon |

### Con el script

```bash
scripts/instalar.sh --modo local \
  --neon-auth-url https://TU_ENDPOINT.neonauth.REGION.aws.neon.tech/neondb/auth \
  --admin-id UUID_DEL_ADMIN
scripts/arrancar.sh
```

Si ya tienes PostgreSQL local y no quieres usar Docker, pasa `--database-url postgres://usuario:clave@127.0.0.1:5432/coral`.

En modo nube:

```bash
neonctl auth
scripts/instalar.sh --modo nube \
  --neon-auth-url https://TU_ENDPOINT.neonauth.REGION.aws.neon.tech/neondb/auth \
  --admin-email tu@correo.com
scripts/arrancar.sh
```

Con `--admin-email`, el script busca el UUID en la tabla `neon_auth."user"` de la base de datos. Si el usuario aún no está ahí (o estás en modo local), créalo en Neon Auth y pásalo con `--admin-id UUID`. Si tu cuenta de Neon tiene varias organizaciones, agrega `--neon-org ID` (`neonctl orgs list`). Corre `scripts/instalar.sh --help` para ver todas las opciones.

El script se puede repetir: reutiliza las claves de `backend/.env`. Guarda una copia de `CORAL_SECRETS_KEY`, porque sin ella no se descifran los secretos guardados.

### Requisitos

El script te dice cuál falta y cómo instalarlo:

- Rust 1.85.1 o posterior, y [`sqlx-cli`](https://crates.io/crates/sqlx-cli).
- Node.js 20 o posterior, con npm.
- `psql`, `openssl` y `curl`.
- Una cuenta de Neon con Neon Auth habilitado.
- Modo local: Docker (Docker Desktop, o `colima` en macOS) si no pasas `--database-url`.
- Modo nube: [`neonctl`](https://neon.com/docs/reference/neon-cli).
- Para emitir: una cuenta de Matías. Sin ella puedes usar la interfaz, pero no emitir.

coral solo acepta JWT firmados con EdDSA (Ed25519), ES256 o RS256. Con Neon Auth, el JWKS expone claves EdDSA (`OKP` / `Ed25519`).

### Primer uso

Antes de iniciar sesión, agrega el origen de la aplicación (por ejemplo `http://127.0.0.1:5173` y `http://localhost:5173` en local) en los dominios de confianza (*trusted domains*) de Neon Auth; sin esto, el inicio de sesión y los enlaces de restablecimiento de contraseña no funcionan.

1. Crea el usuario en la consola de Neon (Neon Auth), verifica que su UUID esté en `CORAL_BOOTSTRAP_ADMIN_ID` y define su contraseña usando «¿Olvidaste tu contraseña?» en la pantalla de inicio de sesión.
2. Inicia sesión en `http://127.0.0.1:5173` y crea la empresa. Quedas como `admin`.
3. Guarda el token de Matías y completa la resolución de facturación.
4. Para agregar a otra persona: créala en la consola de Neon (Neon Auth); ella define su contraseña usando «¿Olvidaste tu contraseña?» en la pantalla de inicio de sesión, entra a coral y te da el identificador que ve en pantalla. Tú la agregas en «Usuarios».

### Instalación manual

Si prefieres no usar el script, estos son los pasos que hace.

1. Crea la base y el rol `coral_app`. El rol no puede ser propietario ni saltarse RLS:

   ```bash
   psql -d coral -c "CREATE ROLE coral_app LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS PASSWORD 'cambia-esta-clave';"
   ```

2. Aplica las migraciones con el rol propietario. El servidor no las aplica al arrancar:

   ```bash
   cd backend
   DATABASE_URL=postgres://propietario@127.0.0.1:5432/coral sqlx migrate run --source migrations
   ```

3. Define las variables de entorno de la tabla de abajo y arranca el backend con `cargo run -p coral-api`. Comprueba con `curl http://127.0.0.1:8000/health`.
4. En `frontend/`, copia `.env.example` a `.env.local`, edítalo y corre `npm install` y `npm run dev`.
5. Crea el administrador en Neon Auth y pon su UUID en `CORAL_BOOTSTRAP_ADMIN_ID`.

### Contenedor de producción (un solo origen)

El `Dockerfile` en la raíz construye el frontend y el binario `coral-api` en una sola imagen. El backend sirve los archivos estáticos desde `CORAL_STATIC_DIR` en el mismo origen que la API:

```bash
docker build \
  --build-arg VITE_NEON_AUTH_URL=https://example.neonauth.example.aws.neon.tech/neondb/auth \
  --build-arg VITE_API_URL= \
  -t coral:latest .

docker run --rm -p 8080:8080 \
  -e DATABASE_URL=postgres://coral_app:cambia-esta-clave@host:5432/coral \
  -e CORAL_JWKS_URL=https://example.neonauth.example.aws.neon.tech/neondb/auth/.well-known/jwks.json \
  -e CORAL_JWT_ISSUER=https://example.neonauth.example.aws.neon.tech \
  -e CORAL_JWT_AUDIENCE=https://example.neonauth.example.aws.neon.tech \
  -e CORAL_SECRETS_KEY=reemplaza-con-clave-base64-de-32-bytes \
  coral:latest
```

Con Neon Auth, tanto `CORAL_JWT_ISSUER` como `CORAL_JWT_AUDIENCE` corresponden al origen de la URL de Neon Auth (sin la ruta `/<db>/auth`).

Agrega también el dominio público donde despliegues la aplicación (por ejemplo `https://facturacion.ejemplo.com`) en los dominios de confianza (*trusted domains*) de Neon Auth para que funcionen el inicio de sesión y los enlaces de restablecimiento de contraseña.

## Variables de entorno

### Backend

| Variable | Obligatoria | Para qué sirve |
|---|---|---|
| `DATABASE_URL` | Sí | Conexión a PostgreSQL con el rol `coral_app`. |
| `CORAL_JWKS_URL` | Sí | URL del JWKS para validar los JWT (con Neon Auth: `<base>/.well-known/jwks.json`). |
| `CORAL_JWT_ISSUER` | Sí | Emisor (`iss`) esperado en los JWT. Con Neon Auth es el origen de la URL de Neon Auth (sin `/<db>/auth`). |
| `CORAL_SECRETS_KEY` | Sí | Clave de 32 bytes en base64 para cifrar los secretos (AES-256-GCM). Nunca se guarda en la base. |
| `CORAL_BOOTSTRAP_ADMIN_ID` | Para crear la empresa | UUID del único usuario que puede crear la empresa de la instalación. |
| `CORAL_MATIAS_URL_PRODUCCION` | Para producción | URL HTTPS de Matías en producción. En habilitación se usa el sandbox. |
| `CORAL_MATIAS_CASA_SOFTWARE_TOKEN_SANDBOX` | No | Token de la cuenta Casa de Software en sandbox. Crea la subcuenta de Matías al crear la empresa. Secreto de la instalación: no lo compartas. |
| `CORAL_MATIAS_CASA_SOFTWARE_TOKEN_PRODUCCION` | No | Lo mismo para producción. |
| `CORAL_MATIAS_CASA_SOFTWARE_COMPANY_UUID_SANDBOX`, `..._PRODUCCION` | No | `uuid` de la empresa principal. Si falta, se consulta a Matías. |
| `CORAL_CORS_ORIGIN` | No | Orígenes permitidos, separados por coma. |
| `CORAL_BIND_ADDR` | No | Dirección de escucha. Tiene prioridad sobre `PORT`. Por defecto `127.0.0.1:8000`. |
| `PORT` | No | Puerto de escucha en `0.0.0.0:PORT` cuando `CORAL_BIND_ADDR` no está definida. |
| `CORAL_STATIC_DIR` | No | Directorio del build de Vite servido por `coral-api` en el mismo origen. |
| `CORAL_JWT_AUDIENCE` | No | Audiencia (`aud`) esperada. Por defecto `authenticated`. Con Neon Auth debe ser el origen de la URL de Neon Auth (sin `/<db>/auth`). |
| `RUST_LOG` | No | Nivel de los logs JSON. Por defecto `info`. |

### Frontend

| Variable | Para qué sirve |
|---|---|
| `VITE_API_URL` | URL del backend. Si está vacía o no se define en producción, usa el mismo origen (`""`). En desarrollo local el valor por defecto es `http://127.0.0.1:8000`. |
| `VITE_NEON_AUTH_URL` | URL base de Neon Auth (ej. `https://example.neonauth.example.aws.neon.tech/neondb/auth`). |

Nunca subas archivos `.env`, tokens, certificados ni claves al repositorio: todo lo que entra aquí es público.

## Tests

### Backend

Desde `backend/`:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Sin base de datos, las pruebas de PostgreSQL y RLS se omiten y no verifican nada.

La forma más fácil de correrlas es una rama temporal de Neon. El script la crea, corre las pruebas y la borra:

```bash
scripts/test-neon.sh
```

Dos reglas para la URL de pruebas:

- Estas pruebas cambian la contraseña del rol `coral_app`. **Nunca** las corras contra la base que usa la aplicación.
- El rol de la URL tiene que ser superusuario o tener `BYPASSRLS`, porque las pruebas siembran datos saltando RLS. No necesita ser superusuario: el rol dueño de Neon sirve. Si falta, la prueba lo dice.

Con otro PostgreSQL, usa un servidor aparte:

```bash
CORAL_REQUIRE_DB_TESTS=1 CORAL_TEST_DATABASE_URL=postgres://postgres@127.0.0.1:5432/coral_test cargo test
```

### Frontend

Desde `frontend/`:

```bash
npx playwright install chromium
npm run build
npm test
```

Las pruebas usan Playwright con HTTP simulado: no necesitan backend ni Neon Auth.

### Integración continua

GitHub Actions corre las dos suites en cada `push` y `pull_request`. La del backend levanta PostgreSQL 17 y exige las pruebas de base de datos.

## Qué pasa cuando una emisión no sale bien

- Matías no acepta los datos: la factura queda en «Error de validación»; se corrige y se reenvía.
- La DIAN la rechaza: se corrige y se reenvía la misma factura, sin crear otra.
- Token, plan, permisos o límite de Matías: la factura no se envía y queda como estaba.
- Resultado incierto: se consulta al proveedor; nunca se reenvía a ciegas. Si no hay forma de saber, un administrador puede liberarla con un motivo, que queda auditado.

El detalle está en [docs/arquitectura-mcp.md](docs/arquitectura-mcp.md#estados-de-factura).

## Documentación

- [docs/architecture.md](docs/architecture.md): decisiones de arquitectura.
- [docs/arquitectura-mcp.md](docs/arquitectura-mcp.md): endpoints, permisos, estados de factura y errores.
- [docs/matias/](docs/matias/): notas propias sobre la API de Matías, con enlaces a la documentación oficial.
- [docs/dian/marco-legal.md](docs/dian/marco-legal.md): normas DIAN vigentes y rutas de habilitación.
- [backend/README.md](backend/README.md): detalle del backend, RLS, migraciones y súper admin.
- [frontend/README.md](frontend/README.md): detalle del frontend y su contrato HTTP.

## Contribuir

Lee [CONTRIBUTING.md](CONTRIBUTING.md) y [AGENTS.md](AGENTS.md) antes de cambiar código. Para reportar una vulnerabilidad, sigue [SECURITY.md](SECURITY.md).

## Licencia

coral se publica bajo la licencia [AGPL-3.0](LICENSE). Puedes usarlo, cambiarlo y alojarlo. Si ofreces una versión modificada como servicio en red, tienes que publicar el código de esa versión con la misma licencia.

Las contribuciones requieren firmar el [CLA](CLA.md).
