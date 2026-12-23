#!/usr/bin/env bash
# La interfaz en Chrome, contra el servidor real y un PostgreSQL temporal con datos inventados.
#   ORBITA_PG_BIN=<carpeta con initdb y pg_ctl> bash pruebas-interfaz.sh [carpeta para las capturas]
set -euo pipefail
cd "$(dirname "$0")"
bin="${ORBITA_PG_BIN:?Indica la carpeta con initdb y pg_ctl}"
capturas="${1:-target/capturas}"
(cd interfaz && npm run --silent build > /dev/null)
bash compilar.sh build --workspace --examples --bins

carpeta="$(mktemp -d -t orbita-pg-XXXXXX)"
cerrar() {
  "$bin/pg_ctl" -D "$carpeta/datos" -m immediate -w stop > /dev/null 2>&1 || true
  rm -rf "${carpeta:?}"
}
trap cerrar EXIT
"$bin/initdb" -D "$carpeta/datos" -U pruebas -A trust -E UTF8 --locale=C --no-sync > "$carpeta/initdb.log"
"$bin/pg_ctl" -D "$carpeta/datos" -l "$carpeta/servidor.log" -w \
  -o "-p 55995 -c listen_addresses=127.0.0.1 -c unix_socket_directories= -c fsync=off -c shared_buffers=16MB" start > /dev/null
export ORBITA_BASE="postgres://pruebas@127.0.0.1:55995/postgres" ORBITA_ESCUCHA="127.0.0.1:18102"
DEMO="target/debug/examples/demostracion"
[[ -f "$DEMO.exe" ]] && DEMO="$DEMO.exe"
export DEMO
export ORBITA_ARCHIVOS="$(cygpath -m "$carpeta" 2> /dev/null || echo "$carpeta")/archivos"
export ORBITA_SECRETOS="${ORBITA_ARCHIVOS%/archivos}/secretos"
export ORBITA_VOZ="${ORBITA_ARCHIVOS%/archivos}/voz"
"$DEMO"
# Otra base, vacía, para el primer arranque.
export ORBITA_BASE_VACIA="postgres://pruebas@127.0.0.1:55995/template1"
ORBITA_BASE="$ORBITA_BASE_VACIA" target/debug/orbita-servidor migrar > /dev/null
mkdir -p "$capturas"
node interfaz/pruebas/interfaz.mjs "$capturas"
