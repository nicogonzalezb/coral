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
  UI["frontend<br/>React + Vite"] -->|inicio de sesión| AUTH["Supabase Auth"]
  UI -->|JWT| API["backend<br/>coral-api (Rust)"]
  API -->|valida JWT con JWKS| AUTH
  API --> DB[("PostgreSQL<br/>con RLS")]
  API -->|adaptador| MATIAS["Matías API"]
  MATIAS --> DIAN["DIAN"]
```

- [frontend/](frontend/): interfaz en React, TypeScript y Vite. Se conserva el diseño actual, incluido el pajarito.
- [backend/](backend/): API en Rust, en un workspace de Cargo con tres crates:
  - `coral-domain`: reglas de negocio puras.
  - `coral-infra`: PostgreSQL y adaptadores de proveedores.
  - `coral-api`: servidor HTTP.

Más detalle en [docs/architecture.md](docs/architecture.md).

## Instalar

### Con Claude Code (un solo prompt)

Abre el repo en Claude Code y escribe:

> Instala coral

Claude sigue [la skill de instalación](.claude/skills/instalar-coral/SKILL.md). Te pregunta el modo y el correo del administrador, instala lo que falte, crea la base, aplica las migraciones, genera las claves, escribe los `.env` y arranca todo. Solo se detiene para lo que tienes que hacer tú: iniciar sesión en Neon o Supabase (modo nube) y abrir el correo de invitación.

| Modo | Base de datos | Inicio de sesión | Cuentas necesarias |
|---|---|---|---|
| `local` | PostgreSQL de Supabase en Docker | Supabase Auth en Docker | Ninguna |
| `nube` | Neon | Proyecto de Supabase | Neon y Supabase |

### Con el script

```bash
scripts/instalar.sh --modo local --admin-email tu@correo.com
scripts/arrancar.sh
```

En modo nube:

```bash
neonctl auth
supabase login
scripts/instalar.sh --modo nube --admin-email tu@correo.com --supabase-ref TU_REF --urls-ya-configuradas
scripts/arrancar.sh
```

Usa `--urls-ya-configuradas` después de permitir `http://127.0.0.1:5173` en Supabase (Authentication > URL Configuration). También puedes exportar `SUPABASE_ACCESS_TOKEN` y el script lo configura solo. Si tu cuenta de Neon tiene varias organizaciones, agrega `--neon-org ID` (`neonctl orgs list`). Corre `scripts/instalar.sh --help` para ver todas las opciones.

El script se puede repetir: reutiliza las claves de `backend/.env`. Guarda una copia de `CORAL_SECRETS_KEY`, porque sin ella no se descifran los secretos guardados.

### Requisitos

El script te dice cuál falta y cómo instalarlo:

- Rust 1.85.1 o posterior, y [`sqlx-cli`](https://crates.io/crates/sqlx-cli).
- Node.js 20 o posterior, con npm.
- `psql`, `openssl` y la CLI de [Supabase](https://supabase.com/docs/guides/cli).
- Modo local: Docker (Docker Desktop, o `colima` en macOS).
- Modo nube: [`neonctl`](https://neon.com/docs/reference/neon-cli).
- Para emitir: una cuenta de Matías. Sin ella puedes usar la interfaz, pero no emitir.

coral solo acepta JWT firmados con ES256 o RS256. En modo local el script crea la clave de firma. En la nube, si el proyecto de Supabase todavía usa HS256, el script te avisa y te dice cómo rotar la clave.

### Primer uso

1. Abre el correo de invitación. En modo local llega a Mailpit: `http://127.0.0.1:54324`.
2. Define tu contraseña desde el enlace y crea la empresa. Quedas como `admin`.
3. Guarda el token de Matías y completa la resolución de facturación.
4. Para agregar a otra persona: ella crea su cuenta, entra a coral y te da el identificador que ve en pantalla. Tú la agregas en «Usuarios».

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
5. Invita al administrador desde Supabase y pon su UUID en `CORAL_BOOTSTRAP_ADMIN_ID`.

## Variables de entorno

### Backend

| Variable | Obligatoria | Para qué sirve |
|---|---|---|
| `DATABASE_URL` | Sí | Conexión a PostgreSQL con el rol `coral_app`. |
| `CORAL_JWKS_URL` | Sí | URL del JWKS para validar los JWT de Supabase. |
| `CORAL_JWT_ISSUER` | Sí | Emisor (`iss`) esperado en los JWT. |
| `CORAL_SECRETS_KEY` | Sí | Clave de 32 bytes en base64 para cifrar los secretos (AES-256-GCM). Nunca se guarda en la base. |
| `CORAL_BOOTSTRAP_ADMIN_ID` | Para crear la empresa | UUID del único usuario que puede crear la empresa de la instalación. |
| `CORAL_MATIAS_URL_PRODUCCION` | Para producción | URL HTTPS de Matías en producción. En habilitación se usa el sandbox. |
| `CORAL_CORS_ORIGIN` | No | Orígenes permitidos, separados por coma. |
| `CORAL_BIND_ADDR` | No | Dirección de escucha. Por defecto `127.0.0.1:8000`. |
| `CORAL_JWT_AUDIENCE` | No | Audiencia (`aud`) esperada. Por defecto `authenticated`. |
| `RUST_LOG` | No | Nivel de los logs JSON. Por defecto `info`. |

### Frontend

| Variable | Para qué sirve |
|---|---|
| `VITE_API_URL` | URL del backend. Por defecto en el ejemplo: `http://127.0.0.1:8000`. |
| `VITE_SUPABASE_URL` | URL del proyecto de Supabase. |
| `VITE_SUPABASE_ANON_KEY` | Clave pública (anon) de Supabase. Nunca uses la clave `service_role`. |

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

Las pruebas usan Playwright con HTTP simulado: no necesitan backend ni Supabase.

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
