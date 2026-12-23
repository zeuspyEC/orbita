#!/usr/bin/env bash
# Pruebas de datos contra un PostgreSQL temporal y aislado: carpeta nueva, puerto propio, solo 127.0.0.1.
# No usa ni conoce ninguna base en marcha. Al terminar apaga el servidor y borra su carpeta.
#   ORBITA_PG_BIN=<carpeta con initdb y pg_ctl> bash pruebas.sh [opciones de cargo test]
set -euo pipefail
cd "$(dirname "$0")"
bin="${ORBITA_PG_BIN:?Indica la carpeta con initdb y pg_ctl}"
puerto="${ORBITA_PG_PUERTO:-55997}"
export ORBITA_PG_PRUEBAS="postgres://pruebas@127.0.0.1:$puerto"

# Se compila antes de encender la base, para no tenerla abierta de más. También los programas: la prueba de arranque
# los lanza, y sin esto pasaría solo donde ya estuvieran compilados de antes.
bash compilar.sh build --workspace --bins
bash compilar.sh test --workspace --no-run

carpeta="$(mktemp -d -t orbita-pg-XXXXXX)"
cerrar() {
  "$bin/pg_ctl" -D "$carpeta/datos" -m immediate -w stop > /dev/null 2>&1 || true
  rm -rf "$carpeta"
}
trap cerrar EXIT
"$bin/initdb" -D "$carpeta/datos" -U pruebas -A trust -E UTF8 --locale=C --no-sync > "$carpeta/initdb.log"
# fsync apagado: la base se borra al final.
"$bin/pg_ctl" -D "$carpeta/datos" -l "$carpeta/servidor.log" -w \
  -o "-p $puerto -c listen_addresses=127.0.0.1 -c unix_socket_directories= -c fsync=off -c shared_buffers=16MB" start > /dev/null || { cat "$carpeta/servidor.log"; exit 1; }
bash compilar.sh test --workspace "$@"
