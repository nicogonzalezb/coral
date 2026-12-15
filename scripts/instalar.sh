#!/usr/bin/env bash
set -euo pipefail

RAIZ="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
H="$RAIZ/scripts/lib/herramientas.mjs"
ENV_BACKEND="$RAIZ/backend/.env"
ENV_FRONTEND="$RAIZ/frontend/.env.local"
URL_INTERFAZ="http://127.0.0.1:5173"
URL_INTERFAZ_ALTERNA="http://localhost:5173"
CONTENEDORES_SOBRANTES="realtime,storage-api,imgproxy,edge-runtime,logflare,vector,supavisor,postgres-meta"

MODO=""
ADMIN_EMAIL=""
NEON_PROYECTO=""
NEON_ORG=""
NEON_NOMBRE="coral"
NEON_REGION="aws-us-east-1"
NEON_ROL=""
NEON_BASE=""
SUPABASE_REF=""
URLS_YA_CONFIGURADAS="no"

uso() {
  cat <<'TEXTO'
Uso:
  scripts/instalar.sh --modo local --admin-email CORREO
  scripts/instalar.sh --modo nube  --admin-email CORREO --supabase-ref REF
                      [--neon-org ID] [--neon-nombre NOMBRE] [--neon-proyecto ID] [--neon-region REGION] [--neon-rol ROL] [--neon-base BASE]
                      [--urls-ya-configuradas]

Modos:
  local  PostgreSQL y Auth de Supabase en Docker. No necesita cuentas.
  nube   PostgreSQL en Neon y Auth en un proyecto de Supabase.

En modo nube, Supabase Auth tiene que permitir http://127.0.0.1:5173:
  - configúralo en el panel (Authentication > URL Configuration) y pasa --urls-ya-configuradas; o
  - exporta SUPABASE_ACCESS_TOKEN en tu terminal y el script lo configura.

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
      --admin-email) ADMIN_EMAIL="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --neon-nombre) NEON_NOMBRE="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --neon-org) NEON_ORG="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --neon-proyecto) NEON_PROYECTO="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --neon-region) NEON_REGION="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --neon-rol) NEON_ROL="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --neon-base) NEON_BASE="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --supabase-ref) SUPABASE_REF="$(valor_de_opcion "$1" "${2:-}")"; shift 2 ;;
      --urls-ya-configuradas) URLS_YA_CONFIGURADAS="si"; shift ;;
      -h|--help) uso; exit 0 ;;
      *) uso; fallar "argumento desconocido: $1" ;;
    esac
  done
  case "$MODO" in local|nube) ;; *) uso; fallar "falta --modo local o --modo nube" ;; esac
  [[ "$ADMIN_EMAIL" =~ ^[^[:space:]\'@]+@[^[:space:]\'@]+\.[^[:space:]\'@]+$ ]] \
    || fallar "falta --admin-email con un correo válido: el de la persona que administra la empresa"
  if [ "$MODO" = "nube" ]; then
    [[ "$SUPABASE_REF" =~ ^[a-z]{20}$ ]] \
      || fallar "falta --supabase-ref: las 20 letras del proyecto de Supabase (supabase projects list)"
    if [ -z "${SUPABASE_ACCESS_TOKEN:-}" ] && [ "$URLS_YA_CONFIGURADAS" != "si" ]; then
      fallar "Supabase tiene que permitir $URL_INTERFAZ para el enlace de invitación.
       En el panel: Authentication > URL Configuration. Site URL = $URL_INTERFAZ
       y agrega $URL_INTERFAZ a Redirect URLs. Después vuelve a correr con --urls-ya-configuradas.
       (O exporta SUPABASE_ACCESS_TOKEN en tu terminal y el script lo configura.)"
    fi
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
  exigir supabase "brew install supabase/tap/supabase"
  [ "$(node -p 'process.versions.node.split(".")[0]')" -ge 20 ] \
    || fallar "se necesita Node.js 20 o posterior; tienes $(node -v)"
  if [ "$MODO" = "local" ]; then
    exigir docker "brew install colima docker && colima start   (o Docker Desktop)"
    docker info >/dev/null 2>&1 || fallar "Docker no responde. Arráncalo: colima start (o abre Docker Desktop)"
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

valor_de_estado() {
  printf '%s\n' "$1" | sed -n "s/^$2=\"\{0,1\}\([^\"]*\)\"\{0,1\}$/\1/p" | tail -n 1
}

arrancar_supabase_local() {
  local salida
  salida="$(cd "$RAIZ" && supabase start -x "$CONTENEDORES_SOBRANTES" 2>&1)" \
    || { printf '%s\n' "$salida" >&2; fallar "supabase start falló"; }
  avisar "Supabase local en marcha (Studio: http://127.0.0.1:54323)"
}

preparar_supabase_local() {
  paso "Arranco Supabase local (PostgreSQL y Auth en Docker)"
  local claves_firma="$RAIZ/supabase/signing_keys.json"
  if [ ! -s "$claves_firma" ] || [ "$(tr -d '[:space:]' < "$claves_firma")" = "[]" ]; then
    printf '[]' > "$claves_firma"
    chmod 600 "$claves_firma"
    (cd "$RAIZ" && supabase gen signing-key --algorithm ES256 --append >/dev/null)
    avisar "clave de firma ES256 creada en supabase/signing_keys.json"
  fi
  arrancar_supabase_local
  local estado url_servidor
  estado="$(cd "$RAIZ" && supabase status -o env)" || fallar "supabase status falló"
  SUPABASE_URL="$(valor_de_estado "$estado" API_URL)"
  ANON_KEY="$(valor_de_estado "$estado" ANON_KEY)"
  [ -n "$ANON_KEY" ] || ANON_KEY="$(valor_de_estado "$estado" PUBLISHABLE_KEY)"
  SERVICE_KEY="$(valor_de_estado "$estado" SERVICE_ROLE_KEY)"
  [ -n "$SERVICE_KEY" ] || SERVICE_KEY="$(valor_de_estado "$estado" SECRET_KEY)"
  url_servidor="$(valor_de_estado "$estado" DB_URL)"
  [ -n "$SUPABASE_URL" ] && [ -n "$ANON_KEY" ] && [ -n "$SERVICE_KEY" ] && [ -n "$url_servidor" ] \
    || fallar "supabase status no devolvió la URL de la API, las claves y la URL de la base"
  psql_como "$url_servidor" >/dev/null <<'SQL'
SELECT 'CREATE DATABASE coral' WHERE NOT EXISTS (SELECT 1 FROM pg_database WHERE datname = 'coral')
\gexec
SQL
  URL_PROPIETARIO="$(CORAL_URL="$url_servidor" herramienta url-con-base coral)"
  avisar "base 'coral' lista en el PostgreSQL de Supabase local"
}

preparar_supabase_nube() {
  paso "Leo las claves del proyecto de Supabase $SUPABASE_REF"
  local claves
  claves="$(supabase projects api-keys --project-ref "$SUPABASE_REF" --output json 2>/dev/null)" \
    || fallar "no pude leer las claves del proyecto $SUPABASE_REF. Inicia sesión en una terminal con: supabase login"
  ANON_KEY="$(printf '%s' "$claves" | herramienta clave-api anon)" || fallar "el proyecto no tiene clave 'anon'"
  SERVICE_KEY="$(printf '%s' "$claves" | herramienta clave-api service_role)" \
    || fallar "el proyecto no tiene clave 'service_role'"
  SUPABASE_URL="https://${SUPABASE_REF}.supabase.co"
  configurar_urls_auth_nube
}

configurar_urls_auth_nube() {
  if [ -z "${SUPABASE_ACCESS_TOKEN:-}" ]; then
    avisar "uso las URLs de Auth que configuraste en el panel"
    return
  fi
  paso "Permito $URL_INTERFAZ en Supabase Auth"
  local cuerpo
  cuerpo="$(herramienta json-urls-auth "$URL_INTERFAZ" "$URL_INTERFAZ_ALTERNA")"
  printf 'header = "Authorization: Bearer %s"\n' "$SUPABASE_ACCESS_TOKEN" \
    | curl -fsS -K - -X PATCH -H "Content-Type: application/json" --data "$cuerpo" \
      "https://api.supabase.com/v1/projects/$SUPABASE_REF/config/auth" >/dev/null \
    || fallar "no pude cambiar la configuración de Auth. Revisa SUPABASE_ACCESS_TOKEN, o hazlo en el panel y usa --urls-ya-configuradas"
  avisar "Site URL y Redirect URLs actualizadas"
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

comprobar_jwks() {
  paso "Compruebo que Supabase firma los JWT con clave asimétrica"
  local cantidad
  cantidad="$(curl -fsS "$JWKS_URL" | herramienta jwks-asimetricas)" || fallar "no pude leer $JWKS_URL"
  if [ "$cantidad" = "0" ]; then
    fallar "el JWKS no tiene claves ES256 ni RS256, y coral rechaza HS256.
       En el panel de Supabase: Project Settings > JWT Keys > migra a JWT Signing Keys y rota a la clave ECC (P-256).
       Después vuelve a correr este script."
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

pedir_a_auth() {
  local metodo="$1" ruta="$2" cuerpo="${3:-}"
  local datos=()
  [ -z "$cuerpo" ] || datos=(--data "$cuerpo")
  {
    printf 'header = "apikey: %s"\n' "$SERVICE_KEY"
    printf 'header = "Authorization: Bearer %s"\n' "$SERVICE_KEY"
  } | curl -sS -K - -X "$metodo" -H "Content-Type: application/json" \
      "${datos[@]+"${datos[@]}"}" "$SUPABASE_URL/auth/v1/$ruta"
}

invitar_admin() {
  paso "Invito a $ADMIN_EMAIL como administrador inicial"
  local cuerpo destino respuesta usuarios
  cuerpo="$(herramienta json-correo "$ADMIN_EMAIL")"
  destino="$(herramienta codificar-uri "$URL_INTERFAZ")"
  respuesta="$(pedir_a_auth POST "invite?redirect_to=$destino" "$cuerpo")" \
    || fallar "no pude contactar Supabase Auth en $SUPABASE_URL"
  ADMIN_ID="$(printf '%s' "$respuesta" | herramienta json id || true)"
  if [ -n "$ADMIN_ID" ]; then
    avisar "invitación enviada"
    return
  fi
  usuarios="$(pedir_a_auth GET "admin/users?page=1&per_page=1000")" \
    || fallar "no pude contactar Supabase Auth en $SUPABASE_URL"
  ADMIN_ID="$(printf '%s' "$usuarios" | herramienta usuario-por-correo "$ADMIN_EMAIL")" \
    || fallar "no pude invitar ni encontrar a $ADMIN_EMAIL en Supabase Auth"
  avisar "el usuario ya existía; uso su identificador"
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
    printf 'VITE_SUPABASE_URL=%s\n' "$SUPABASE_URL"
    printf 'VITE_SUPABASE_ANON_KEY=%s\n' "$ANON_KEY"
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
  if [ "$MODO" = "local" ]; then
    avisar "El correo de invitación llega a Mailpit: http://127.0.0.1:54324"
  else
    avisar "El correo de invitación llega a $ADMIN_EMAIL"
  fi
  avisar "Abre el enlace del correo, define tu contraseña y crea la empresa."
  avisar "Guarda una copia segura de CORAL_SECRETS_KEY (backend/.env): sin ella no se descifran los secretos guardados."
}

principal() {
  leer_argumentos "$@"
  comprobar_requisitos
  preparar_claves
  if [ "$MODO" = "local" ]; then
    preparar_supabase_local
  else
    preparar_supabase_nube
    preparar_neon
  fi
  JWKS_URL="$SUPABASE_URL/auth/v1/.well-known/jwks.json"
  ISSUER="$SUPABASE_URL/auth/v1"
  comprobar_jwks
  crear_rol_app
  migrar
  invitar_admin
  escribir_entorno
  instalar_frontend
  compilar_backend
  resumen
}

principal "$@"
