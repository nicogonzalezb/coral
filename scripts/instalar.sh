#!/usr/bin/env bash
set -euo pipefail

RAIZ="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
H="$RAIZ/scripts/lib/herramientas.mjs"
ENV_BACKEND="$RAIZ/backend/.env"
ENV_FRONTEND="$RAIZ/frontend/.env.local"
URL_INTERFAZ="http://127.0.0.1:5173"
URL_INTERFAZ_ALTERNA="http://localhost:5173"
CONTENEDOR_POSTGRES="coral-postgres"
PUERTO_POSTGRES_LOCAL="54322"

MODO=""
NEON_AUTH_URL=""
ADMIN_ID=""
ADMIN_EMAIL=""
DATABASE_URL_LOCAL=""
NEON_PROYECTO=""
NEON_ORG=""
NEON_NOMBRE="coral"
NEON_REGION="aws-us-east-1"
NEON_ROL=""
NEON_BASE=""

uso() {
  cat <<'TEXTO'
Uso:
  scripts/instalar.sh --modo local --neon-auth-url URL (--admin-id UUID | --admin-email CORREO)
                      [--database-url URL]
  scripts/instalar.sh --modo nube  --neon-auth-url URL (--admin-id UUID | --admin-email CORREO)
                      [--neon-org ID] [--neon-nombre NOMBRE] [--neon-proyecto ID]
                      [--neon-region REGION] [--neon-rol ROL] [--neon-base BASE]

Modos:
  local  PostgreSQL local (contenedor Docker postgres:17 en el puerto 54322 o --database-url)
         y autenticación con Neon Auth.
  nube   PostgreSQL en Neon (vía neonctl) y autenticación con Neon Auth.

Administrador inicial:
  --admin-id UUID       UUID del usuario en Neon Auth.
  --admin-email CORREO  Busca el UUID en la tabla neon_auth."user" de la base de datos.

Se puede repetir sin perder datos: reutiliza las claves de backend/.env y conserva tus otras variables.
TEXTO
}

paso() { printf '\n==> %s\n' "$*"; }
avisar() { printf '    %s\n' "$*"; }
fallar() { printf '\nERROR: %s\n' "$*" >&2; exit 1; }
herramienta() { node "$H" "$@"; }

valor_de_opcion() {
  [ -n "${2:-}" ] && [ "${2#--}" = "${2:-}" ] || fallar "a la opción $1 le falta el valor"
  printf '%s' "$2"
}

leer_argumentos() {
  while [ $# -gt 0 ]; do
    case "$1" in
      --modo) MODO="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --neon-auth-url) NEON_AUTH_URL="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --admin-id) ADMIN_ID="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --admin-email) ADMIN_EMAIL="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --database-url) DATABASE_URL_LOCAL="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --neon-nombre) NEON_NOMBRE="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --neon-org) NEON_ORG="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --neon-proyecto) NEON_PROYECTO="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --neon-region) NEON_REGION="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --neon-rol) NEON_ROL="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --neon-base) NEON_BASE="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      -h|--help) uso; exit 0 ;;
      *) uso; fallar "argumento desconocido: $1" ;;
    esac
  done
  case "$MODO" in local|nube) ;; *) uso; fallar "falta --modo local o --modo nube" ;; esac
  [ -n "$NEON_AUTH_URL" ] || fallar "falta --neon-auth-url con la URL base de Neon Auth"
  [[ "$NEON_AUTH_URL" =~ ^https?:// ]] || fallar "--neon-auth-url debe empezar por http:// o https://"
  if [ -z "$ADMIN_ID" ] && [ -z "$ADMIN_EMAIL" ]; then
    fallar "indica --admin-id UUID o --admin-email CORREO para definir al administrador inicial"
  fi
  if [ -n "$ADMIN_ID" ]; then
    [[ "$ADMIN_ID" =~ ^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$ ]] \
      || fallar "--admin-id debe ser un UUID válido"
  fi
  if [ -n "$ADMIN_EMAIL" ]; then
    [[ "$ADMIN_EMAIL" =~ ^[^[:space:]\'@]+@[^[:space:]\'@]+\.[^[:space:]\'@]+$ ]] \
      || fallar "--admin-email debe ser un correo válido"
  fi
  if [ "$MODO" = "nube" ] && [ -n "$DATABASE_URL_LOCAL" ]; then
    fallar "--database-url solo aplica en --modo local"
  fi
}

exigir() {
  command -v "$1" >/dev/null 2>&1 || fallar "falta '$1'. Instálalo con: $2"
}

comprobar_requisitos() {
  paso "Compruebo las herramientas"
  exigir cargo "curl https://sh.rustup.rs -sSf | sh"
  exigir node "brew install node   (o https://nodejs.org)"
  exigir npm "brew install node"
  exigir curl "brew install curl"
  exigir openssl "brew install openssl"
  exigir psql "brew install libpq && brew link --force libpq   (Linux: apt install postgresql-client)"
  exigir sqlx "cargo install sqlx-cli --no-default-features --features rustls,postgres"
  [ "$(node -p 'process.versions.node.split(".")[0]')" -ge 20 ] \
    || fallar "se necesita Node.js 20 o posterior; tienes $(node -v)"
  if [ "$MODO" = "local" ]; then
    if [ -z "$DATABASE_URL_LOCAL" ]; then
      exigir docker "brew install colima docker && colima start   (o Docker Desktop)"
      docker info >/dev/null 2>&1 || fallar "Docker no responde. Arráncalo: colima start (o abre Docker Desktop)"
    fi
  else
    exigir neonctl "brew install neonctl"
  fi
  avisar "todo listo"
}

leer_env() { herramienta env-leer "$ENV_BACKEND" "$1"; }

preparar_claves() {
  paso "Preparo las claves locales"
  if [ -f "$ENV_BACKEND" ]; then
    CLAVE_SECRETOS="$(leer_env CORAL_SECRETS_KEY)"
    [ -n "$CLAVE_SECRETOS" ] || fallar "backend/.env existe pero no tiene CORAL_SECRETS_KEY.
       No genero una nueva para no dejar secretos sin poder descifrarse.
       Agrega la clave que usabas, o borra backend/.env si es una instalación nueva."
    CORAL_CLAVE="$CLAVE_SECRETOS" herramienta clave-secretos-valida \
      || fallar "CORAL_SECRETS_KEY de backend/.env no es base64 de 32 bytes. Corrígela a mano; no la reemplazo."
    avisar "CORAL_SECRETS_KEY reutilizada de backend/.env"
  else
    CLAVE_SECRETOS="$(openssl rand -base64 32)"
    avisar "CORAL_SECRETS_KEY nueva"
  fi
  CLAVE_APP="$(leer_env CORAL_APP_DB_PASSWORD)"
  [[ "$CLAVE_APP" =~ ^[0-9a-f]{48}$ ]] || CLAVE_APP="$(openssl rand -hex 24)"
  [ -n "$NEON_PROYECTO" ] || NEON_PROYECTO="$(leer_env CORAL_NEON_PROYECTO)"
  [ -n "$NEON_ORG" ] || NEON_ORG="$(leer_env CORAL_NEON_ORG)"
  [ -n "$NEON_ROL" ] || NEON_ROL="$(leer_env CORAL_NEON_ROL)"
  [ -n "$NEON_BASE" ] || NEON_BASE="$(leer_env CORAL_NEON_BASE)"
}

psql_como() {
  local url="$1" sin_clave clave
  shift
  sin_clave="$(CORAL_URL="$url" herramienta url-sin-clave)"
  clave="$(CORAL_URL="$url" herramienta url-clave)"
  PGPASSWORD="$clave" psql "$sin_clave" -v ON_ERROR_STOP=1 -qtA "$@"
}

esperar_postgres_docker() {
  local intento
  for intento in $(seq 1 30); do
    if docker exec "$CONTENEDOR_POSTGRES" pg_isready -h 127.0.0.1 -U postgres -d coral >/dev/null 2>&1; then
      return 0
    fi
    sleep 1
  done
  fallar "el contenedor $CONTENEDOR_POSTGRES no respondió a tiempo"
}

preparar_postgres_local() {
  if [ -n "$DATABASE_URL_LOCAL" ]; then
    paso "Uso el PostgreSQL local indicado con --database-url"
    URL_PROPIETARIO="$DATABASE_URL_LOCAL"
    psql_como "$URL_PROPIETARIO" -c "SELECT 1" >/dev/null \
      || fallar "no pude conectarme a PostgreSQL con --database-url"
    avisar "conexión verificada"
    return
  fi
  paso "Preparo PostgreSQL 17 local en Docker ($CONTENEDOR_POSTGRES)"
  if docker ps -a --format '{{.Names}}' | grep -qx "$CONTENEDOR_POSTGRES"; then
    docker start "$CONTENEDOR_POSTGRES" >/dev/null
    avisar "contenedor $CONTENEDOR_POSTGRES en marcha"
  else
    docker run -d \
      --name "$CONTENEDOR_POSTGRES" \
      -e POSTGRES_USER=postgres \
      -e POSTGRES_PASSWORD=postgres \
      -e POSTGRES_DB=coral \
      -p "127.0.0.1:${PUERTO_POSTGRES_LOCAL}:5432" \
      postgres:17 >/dev/null
    avisar "contenedor $CONTENEDOR_POSTGRES creado en 127.0.0.1:$PUERTO_POSTGRES_LOCAL"
  fi
  esperar_postgres_docker
  URL_PROPIETARIO="postgres://postgres:postgres@127.0.0.1:${PUERTO_POSTGRES_LOCAL}/coral"
  avisar "base 'coral' lista"
}

resolver_org_neon() {
  [ -z "$NEON_ORG" ] || return 0
  local organizaciones
  organizaciones="$(neonctl orgs list --output json < /dev/null)" || fallar "no pude listar las organizaciones de Neon"
  NEON_ORG="$(printf '%s' "$organizaciones" | herramienta org-neon-unica)" \
    || fallar "tu cuenta de Neon tiene varias organizaciones. Elige una con --neon-org ID (lista arriba)."
}

preparar_neon() {
  paso "Preparo PostgreSQL en Neon"
  if ! neonctl me >/dev/null 2>&1; then
    [ -t 0 ] || fallar "no hay sesión de Neon. Inicia sesión en una terminal con: neonctl auth   (o exporta NEON_API_KEY)"
    avisar "abro el navegador para que inicies sesión en Neon"
    neonctl auth
  fi
  local opcion_org=()
  if [ -z "$NEON_PROYECTO" ]; then
    resolver_org_neon
    [ -z "$NEON_ORG" ] || opcion_org=(--org-id "$NEON_ORG")
    NEON_PROYECTO="$(neonctl projects list "${opcion_org[@]+"${opcion_org[@]}"}" --output json < /dev/null \
      | herramienta proyecto-neon-por-nombre "$NEON_NOMBRE")" \
      || fallar "no pude listar los proyectos de Neon"
  fi
  if [ -z "$NEON_PROYECTO" ]; then
    local creado
    creado="$(neonctl projects create --name "$NEON_NOMBRE" --region-id "$NEON_REGION" \
      "${opcion_org[@]+"${opcion_org[@]}"}" --output json < /dev/null)" \
      || fallar "no pude crear el proyecto '$NEON_NOMBRE' en Neon"
    NEON_PROYECTO="$(printf '%s' "$creado" | herramienta json project.id)"
    [ -n "$NEON_ROL" ] || NEON_ROL="$(printf '%s' "$creado" | herramienta json roles.0.name || true)"
    [ -n "$NEON_BASE" ] || NEON_BASE="$(printf '%s' "$creado" | herramienta json databases.0.name || true)"
    avisar "proyecto de Neon creado: $NEON_PROYECTO"
  else
    avisar "uso el proyecto de Neon $NEON_PROYECTO"
  fi
  [ -n "$NEON_ROL" ] || NEON_ROL="neondb_owner"
  [ -n "$NEON_BASE" ] || NEON_BASE="neondb"
  URL_PROPIETARIO="$(neonctl connection-string --project-id "$NEON_PROYECTO" \
    --role-name "$NEON_ROL" --database-name "$NEON_BASE" < /dev/null)" \
    || fallar "no pude obtener la cadena de conexión de Neon (rol $NEON_ROL, base $NEON_BASE). Usa --neon-rol y --neon-base"
}

preparar_neon_auth() {
  NEON_AUTH_URL="$(CORAL_URL="$NEON_AUTH_URL" herramienta url-sin-barra-final)" \
    || fallar "--neon-auth-url no es una URL válida"
  JWKS_URL="$NEON_AUTH_URL/.well-known/jwks.json"
  ISSUER="$(CORAL_URL="$NEON_AUTH_URL" herramienta url-origen)"
  AUDIENCE="$ISSUER"
}

comprobar_jwks() {
  paso "Compruebo que Neon Auth publica claves asimétricas"
  local cantidad
  cantidad="$(curl -fsS "$JWKS_URL" | herramienta jwks-asimetricas)" || fallar "no pude leer $JWKS_URL"
  if [ "$cantidad" = "0" ]; then
    fallar "el JWKS en $JWKS_URL no tiene claves EdDSA (OKP), ES256 (EC) ni RS256 (RSA), y coral rechaza HS256.
       Verifica que --neon-auth-url apunte a tu endpoint de Neon Auth."
  fi
  avisar "$cantidad clave(s) asimétrica(s) publicadas"
}

crear_rol_app() {
  paso "Creo el rol coral_app (sin privilegios, sujeto a RLS)"
  psql_como "$URL_PROPIETARIO" >/dev/null <<SQL
\\set clave '$CLAVE_APP'
SELECT format('CREATE ROLE coral_app LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS PASSWORD %L', :'clave')
WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'coral_app')
\\gexec
SELECT format('ALTER ROLE coral_app WITH LOGIN NOCREATEDB NOCREATEROLE PASSWORD %L', :'clave')
\\gexec
SQL
  local privilegios
  privilegios="$(psql_como "$URL_PROPIETARIO" -c \
    "SELECT r.rolsuper OR r.rolbypassrls OR r.rolcreatedb OR r.rolcreaterole OR EXISTS (SELECT 1 FROM pg_auth_members m WHERE m.member = r.oid) FROM pg_roles r WHERE r.rolname = 'coral_app'")"
  [ "$privilegios" = "f" ] || fallar "coral_app tiene privilegios de más (superusuario, BYPASSRLS, CREATEDB, CREATEROLE o pertenece a otro rol).
       Quítaselos con un superusuario; RLS no protege los datos si la aplicación se los salta."
  avisar "rol coral_app listo y sin privilegios de más"
}

migrar() {
  paso "Aplico las migraciones"
  (cd "$RAIZ/backend" && DATABASE_URL="$URL_PROPIETARIO" sqlx migrate run --source migrations)
}

resolver_admin() {
  paso "Configuro el administrador inicial"
  if [ -n "$ADMIN_ID" ]; then
    avisar "uso el UUID indicado con --admin-id"
    return
  fi
  local tabla_existe
  tabla_existe="$(psql_como "$URL_PROPIETARIO" -c "SELECT CASE WHEN to_regclass('neon_auth.\"user\"') IS NOT NULL THEN 'si' ELSE 'no' END")"
  if [ "$tabla_existe" = "si" ]; then
    ADMIN_ID="$(psql_como "$URL_PROPIETARIO" -v correo="$ADMIN_EMAIL" <<'SQL'
SELECT id FROM neon_auth."user" WHERE lower(email) = lower(:'correo') LIMIT 1;
SQL
)"
  fi
  if [ -z "$ADMIN_ID" ]; then
    fallar "no encontré al usuario '$ADMIN_EMAIL' en neon_auth.\"user\".
       1. Crea el usuario en la consola de Neon (Neon Auth) y define su contraseña con "¿Olvidaste tu contraseña?" en la pantalla de inicio de sesión.
       2. Obtén su UUID desde el panel de Neon Auth o ejecutando en tu base Neon:
          SELECT id, email FROM neon_auth.\"user\";
       3. Vuelve a correr este script pasando --admin-id UUID (o con --admin-email cuando el usuario ya exista en esa base)."
  fi
  avisar "UUID resuelto desde neon_auth.\"user\" para $ADMIN_EMAIL"
}

escribir_entorno() {
  paso "Escribo backend/.env y frontend/.env.local"
  local url_app
  url_app="$(CORAL_URL="$URL_PROPIETARIO" CORAL_CLAVE_APP="$CLAVE_APP" herramienta url-como-app)"
  {
    printf 'CORAL_MODO=%s\n' "$MODO"
    printf 'DATABASE_URL=%s\n' "$url_app"
    printf 'CORAL_APP_DB_PASSWORD=%s\n' "$CLAVE_APP"
    printf 'CORAL_JWKS_URL=%s\n' "$JWKS_URL"
    printf 'CORAL_JWT_ISSUER=%s\n' "$ISSUER"
    printf 'CORAL_JWT_AUDIENCE=%s\n' "$AUDIENCE"
    printf 'CORAL_SECRETS_KEY=%s\n' "$CLAVE_SECRETOS"
    printf 'CORAL_BOOTSTRAP_ADMIN_ID=%s\n' "$ADMIN_ID"
    printf 'CORAL_CORS_ORIGIN=%s,%s\n' "$URL_INTERFAZ" "$URL_INTERFAZ_ALTERNA"
    if [ "$MODO" = "nube" ]; then
      printf 'CORAL_NEON_ORG=%s\n' "$NEON_ORG"
      printf 'CORAL_NEON_PROYECTO=%s\n' "$NEON_PROYECTO"
      printf 'CORAL_NEON_ROL=%s\n' "$NEON_ROL"
      printf 'CORAL_NEON_BASE=%s\n' "$NEON_BASE"
    fi
  } | herramienta env-escribir "$ENV_BACKEND"
  {
    printf 'VITE_API_URL=%s\n' "http://127.0.0.1:8000"
    printf 'VITE_NEON_AUTH_URL=%s\n' "$NEON_AUTH_URL"
  } | herramienta env-escribir "$ENV_FRONTEND"
  avisar "archivos con permisos 600; si ya existían, conservan tus otras variables y la copia anterior queda en .env.bak"
}

instalar_frontend() {
  paso "Instalo las dependencias del frontend"
  (cd "$RAIZ/frontend" && npm ci --no-audit --no-fund)
}

compilar_backend() {
  paso "Compilo el backend"
  (cd "$RAIZ/backend" && cargo build -p coral-api)
}

resumen() {
  paso "coral está instalado (modo $MODO)"
  avisar "Arráncalo con:  scripts/arrancar.sh"
  avisar "Interfaz:       $URL_INTERFAZ"
  avisar "Inicia sesión con tu cuenta de Neon Auth y crea la empresa."
  avisar "Guarda una copia segura de CORAL_SECRETS_KEY (backend/.env): sin ella no se descifran los secretos guardados."
}

principal() {
  leer_argumentos "$@"
  comprobar_requisitos
  preparar_claves
  preparar_neon_auth
  comprobar_jwks
  if [ "$MODO" = "local" ]; then
    preparar_postgres_local
  else
    preparar_neon
  fi
  crear_rol_app
  migrar
  resolver_admin
  escribir_entorno
  instalar_frontend
  compilar_backend
  resumen
}

principal "$@"
