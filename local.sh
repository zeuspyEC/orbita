#!/usr/bin/env bash
# Órbita en esta PC, solo en 127.0.0.1. Para usarla basta con abrir orbita.exe; esto es para desarrollarla.
#   ORBITA_PG_BIN=<carpeta con initdb y pg_ctl> bash local.sh base       Crea la base si falta y la enciende
#                                                bash local.sh entorno    Muestra las variables para los programas
#                                                bash local.sh apagar     Apaga la base de forma limpia
#                                                bash local.sh clave      Cambia la contraseña del dueño (si se olvidó)
#                                                bash local.sh instalar [target/release]  Pone lo compilado y lo abre
# Los datos y las contraseñas viven en %LOCALAPPDATA%\Orbita, fuera del repositorio.
set -euo pipefail
cd "$(dirname "$0")"
raiz="${ORBITA_DATOS:-$(cygpath -u "${LOCALAPPDATA:-$HOME/.local/share}" 2> /dev/null || echo "$HOME/.local/share")/Orbita}"
datos="$raiz/base"
puerto="${ORBITA_PG_PUERTO:-55440}"
secreto="$raiz/base.clave"

case "${1:-}" in
  base)
    bin="${ORBITA_PG_BIN:?Indica la carpeta con initdb y pg_ctl}"
    mkdir -p "$raiz"
    if [[ ! -f "$datos/PG_VERSION" ]]; then
      (umask 077; head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$secreto")
      "$bin/initdb" -D "$datos" -U orbita -A scram-sha-256 --pwfile="$secreto" -E UTF8 --locale=C > /dev/null
    fi
    "$bin/pg_ctl" -D "$datos" status > /dev/null 2>&1 ||
      "$bin/pg_ctl" -D "$datos" -l "$raiz/base.log" -w -o "-p $puerto -c listen_addresses=127.0.0.1 -c unix_socket_directories=" start > /dev/null
    echo "Base encendida en 127.0.0.1:$puerto"
    ;;
  entorno)
    echo "export ORBITA_BASE=postgres://orbita:$(cat "$secreto")@127.0.0.1:$puerto/postgres"
    echo "export ORBITA_COPIAS='$(cygpath -m "$raiz" 2> /dev/null || echo "$raiz")/copias'"
    echo "export ORBITA_ARCHIVOS='$(cygpath -m "$raiz" 2> /dev/null || echo "$raiz")/archivos'"
    ;;
  clave)
    # La pide sin mostrarla y cierra las sesiones abiertas. Mínimo 10 caracteres.
    read -rsp "Contraseña nueva (10 o más caracteres): " nueva; echo
    ORBITA_BASE="postgres://orbita:$(cat "$secreto")@127.0.0.1:$puerto/postgres" \
      "$raiz/bin/orbita-servidor.exe" nueva-clave "${2:-1}" <<< "$nueva"
    ;;
  apagar)
    "${ORBITA_PG_BIN:?}/pg_ctl" -D "$datos" -m fast -w stop
    ;;
  instalar)
    # Copia lo recién compilado y vuelve a abrir. Guarda los programas anteriores, por si hay que volver atrás.
    de="${2:-target/debug}"
    pg="$(dirname "${ORBITA_PG_BIN:?Indica la carpeta con initdb y pg_ctl}")"
    mkdir -p "$raiz/bin/anterior"
    export ORBITA_DATOS="$(cygpath -w "$raiz")" ORBITA_PG_PUERTO="$puerto"
    "$de/orbita.exe" cerrar
    [[ -d "$raiz/pg" ]] || { cp -r "$pg" "$raiz/pg-a-medias" && mv "$raiz/pg-a-medias" "$raiz/pg"; }
    for p in orbita orbita-servidor orbita-conector orbita-voz; do
      [[ ! -f "$raiz/bin/$p.exe" ]] || cp "$raiz/bin/$p.exe" "$raiz/bin/anterior/"
      cp "$de/$p.exe" "$raiz/bin/"
    done
    # Sin lo que haya en esta terminal: debe funcionar igual que con un doble clic, con el PostgreSQL que acaba de copiarse.
    env -u ORBITA_PG_BIN ORBITA_EXE="$(cygpath -w "$raiz/bin/orbita.exe")" powershell -NoProfile -Command \
      '(New-Object -ComObject Shell.Application).ShellExecute($env:ORBITA_EXE, "oculta")'
    echo "Órbita instalada y encendida"
    ;;
  *)
    sed -n '2,7p' "$0"
    exit 2
    ;;
esac
