#!/usr/bin/env bash
set -euo pipefail

RAIZ="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ENV_BACKEND="$RAIZ/backend/.env"
CONTENEDORES_SOBRANTES="realtime,storage-api,imgproxy,edge-runtime,logflare,vector,supavisor,postgres-meta"

[ -f "$ENV_BACKEND" ] || { echo "ERROR: falta backend/.env. Corre primero scripts/instalar.sh" >&2; exit 1; }

if [ "$(node "$RAIZ/scripts/lib/herramientas.mjs" env-leer "$ENV_BACKEND" CORAL_MODO)" = "local" ]; then
  echo "==> Arranco Supabase local"
  salida="$(cd "$RAIZ" && supabase start -x "$CONTENEDORES_SOBRANTES" 2>&1)" \
    || { printf '%s\n' "$salida" >&2; exit 1; }
fi

set -m

echo "==> Arranco el backend en http://127.0.0.1:8000"
(
  cd "$RAIZ/backend"
  set -a
  . "$ENV_BACKEND"
  set +a
  exec cargo run -q -p coral-api
) &
PID_BACKEND=$!

echo "==> Arranco el frontend en http://127.0.0.1:5173"
(cd "$RAIZ/frontend" && exec npm run dev) &
PID_FRONTEND=$!

detener() {
  trap - INT TERM EXIT
  kill -- "-$PID_BACKEND" "-$PID_FRONTEND" 2>/dev/null || true
}
trap detener INT TERM EXIT

while kill -0 "$PID_BACKEND" 2>/dev/null && kill -0 "$PID_FRONTEND" 2>/dev/null; do
  sleep 1
done
echo "==> Un proceso terminó; detengo el otro" >&2
exit 1
