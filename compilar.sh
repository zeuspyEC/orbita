#!/usr/bin/env bash
# Compila el núcleo en Windows sin instalar un compilador de C en el sistema.
#   bash compilar.sh build|test|clippy [opciones de cargo]
# ring y SQLite llevan código C: se compila con Zig (paquete «ziglang» de PyPI).
#   python -m pip install --no-deps --target "$ORBITA_ZIG_DIR" ziglang
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
destino="$(rustc -vV | sed -n 's/^host: //p')"

if [[ "$destino" == x86_64-pc-windows-gnu ]]; then
  zig="${ORBITA_ZIG_DIR:-$(cygpath -m "$LOCALAPPDATA")/Orbita/herramientas/zig}/ziglang/zig.exe"
  [[ -x "$zig" ]] || { echo "Falta Zig en $zig (ver la cabecera de este script)" >&2; exit 1; }
  # cargo y rustc piden programas de una sola palabra: un adaptador hace de cc, ar y dlltool.
  export ORBITA_ZIG="$zig"
  h="$(cygpath -m "$PWD")/target/herramientas"
  mkdir -p "$h"
  if [[ herramientas/adaptador-zig.rs -nt "$h/cc.exe" ]]; then
    rustc --edition 2024 -O herramientas/adaptador-zig.rs -o "$h/dlltool.exe"
    cp "$h/dlltool.exe" "$h/ar.exe"
    cp "$h/dlltool.exe" "$h/ld.exe"
    cp "$h/dlltool.exe" "$h/cc.exe"
  fi
  var="${destino//-/_}"
  export "CC_$var=$h/cc.exe" "AR_$var=$h/ar.exe"
  export PATH="$(cygpath -u "$h"):$PATH"
  # LLD en vez de GNU ld: con las bibliotecas de este dlltool, GNU ld deja funciones de kernel32 sin
  # resolver y el programa se cae al arrancar.
  export ORBITA_LLD="$(cygpath -m "$(rustc --print sysroot)")/lib/rustlib/$destino/bin/gcc-ld/ld.lld.exe"
  [[ -x "$ORBITA_LLD" ]] || { echo "Falta LLD en $ORBITA_LLD" >&2; exit 1; }
  export "CARGO_TARGET_${var^^}_RUSTFLAGS=-Clink-arg=-B$h"
fi

orden="${1:?Uso: compilar.sh build|test|clippy [opciones]}"
shift
# Un hilo y prioridad baja: con poca RAM, dos rustc a la vez agrandan la paginación hasta llenar el disco.
# En una PC holgada: ORBITA_HILOS=8.
nice -n 15 cargo "$orden" --jobs "${ORBITA_HILOS:-1}" "$@" &
tarea=$!
minimo_mb="${ORBITA_DISCO_MINIMO_MB:-2500}"
while kill -0 "$tarea" 2> /dev/null; do
  libre_mb="$(df -Pm . | awk 'NR == 2 { print $4 }')"
  if (( libre_mb < minimo_mb )); then
    echo "Detenido: quedan $libre_mb MB de disco (mínimo $minimo_mb)" >&2
    if [[ -r "/proc/$tarea/winpid" ]]; then
      taskkill //F //T //PID "$(cat "/proc/$tarea/winpid")" > /dev/null 2>&1 || true
    else
      kill "$tarea" 2> /dev/null || true
    fi
    wait "$tarea" 2> /dev/null || true
    exit 75
  fi
  sleep 2
done
wait "$tarea"
