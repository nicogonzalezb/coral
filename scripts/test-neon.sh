#!/usr/bin/env bash
set -euo pipefail

RAIZ="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
H="$RAIZ/scripts/lib/herramientas.mjs"
ENV_BACKEND="$RAIZ/backend/.env"

desde_env() {
  local nombre="$1" porDefecto="$2" valor="${!1:-}"
  [ -n "$valor" ] || valor="$(node "$H" env-leer "$ENV_BACKEND" "$nombre")"
  printf '%s' "${valor:-$porDefecto}"
}

PROYECTO="$(desde_env CORAL_NEON_PROYECTO "")"
ROL="$(desde_env CORAL_NEON_ROL neondb_owner)"
BASE="$(desde_env CORAL_NEON_BASE neondb)"
[ -n "$PROYECTO" ] || { echo "ERROR: define CORAL_NEON_PROYECTO o instala en modo nube" >&2; exit 1; }
command -v neonctl >/dev/null 2>&1 || { echo "ERROR: falta neonctl (brew install neonctl)" >&2; exit 1; }
neonctl me >/dev/null 2>&1 || { echo "ERROR: no hay sesión de Neon. Corre en una terminal: neonctl auth" >&2; exit 1; }

RAMA="pruebas-$(date +%Y%m%d-%H%M%S)"
VENCE="$(node "$H" fecha-en-horas 2)"

borrar_rama() {
  echo "==> Borro la rama $RAMA"
  neonctl branches delete "$RAMA" --project-id "$PROYECTO" >/dev/null 2>&1 \
    || echo "    no la pude borrar (o no llegó a crearse); si existe, vence sola a las $VENCE"
}
trap borrar_rama EXIT

echo "==> Creo la rama $RAMA en Neon (vence a las $VENCE)"
neonctl branches create --project-id "$PROYECTO" --name "$RAMA" --expires-at "$VENCE" >/dev/null

URL_PRUEBAS="$(neonctl connection-string "$RAMA" --project-id "$PROYECTO" --role-name "$ROL" --database-name "$BASE")"

echo "==> Corro las pruebas del backend contra la rama"
cd "$RAIZ/backend"
CORAL_REQUIRE_DB_TESTS=1 CORAL_TEST_DATABASE_URL="$URL_PRUEBAS" cargo test "$@"
