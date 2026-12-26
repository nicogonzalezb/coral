#!/usr/bin/env bash
set -euo pipefail

RAIZ="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ENV_BACKEND="$RAIZ/backend/.env"
CONTENEDOR_POSTGRES="coral-postgres"

[ -f "$ENV_BACKEND" ] || { echo "ERROR: falta backend/.env. Corre primero scripts/instalar.sh" >&2; exit 1; }

if [ "$(node "$RAIZ/scripts/lib/herramientas.mjs" env-leer "$ENV_BACKEND" CORAL_MODO)" = "local" ]; then
  if command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1 \
    && docker ps -a --format '{{.Names}}' | grep -qx "$CONTENEDOR_POSTGRES"; then
    echo "==> Arranco PostgreSQL local ($CONTENEDOR_POSTGRES)"
    docker start "$CONTENEDOR_POSTGRES" >/dev/null
    for _ in $(seq 1 30); do
      docker exec "$CONTENEDOR_POSTGRES" pg_isready -U postgres -d coral >/dev/null 2>&1 && break
      sleep 1
    done
  fi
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
