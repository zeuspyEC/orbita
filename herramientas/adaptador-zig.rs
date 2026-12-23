//! Adaptador de herramientas: según el nombre con que se copie, hace de `cc`, `ar` o `dlltool` (Zig)
//! o de `ld` (el LLD que trae Rust).
//! cargo y rustc esperan un programa de una sola palabra y con la sintaxis de GNU.
use std::ffi::OsString;
use std::process::{Command, exit};

fn main() {
    let propio = std::env::current_exe().expect("no se conoce la ruta del adaptador");
    let papel = propio.file_stem().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
    if papel == "ld" {
        // El gcc reducido de Rust ignora `-fuse-ld` y siempre llama a `ld`.
        let lld = std::env::var_os("ORBITA_LLD").expect("falta ORBITA_LLD: usa compilar.sh");
        let estado = Command::new(lld).args(std::env::args_os().skip(1)).status();
        exit(estado.ok().and_then(|s| s.code()).unwrap_or(1));
    }
    let zig = std::env::var_os("ORBITA_ZIG").expect("falta ORBITA_ZIG: usa compilar.sh");
    let mut args = std::env::args_os().skip(1);
    let mut finales: Vec<OsString> = Vec::new();
    while let Some(a) = args.next() {
        match a.to_str() {
            // Zig nombra los destinos de otra forma; el suyo por defecto ya es esta PC con GNU.
            Some(t) if papel == "cc" && t.starts_with("--target=") => {}
            // Opciones del ensamblador de GNU: la versión de LLVM no las usa.
            Some("-f" | "--temp-prefix") if papel == "dlltool" => {
                args.next();
            }
            _ => finales.push(a),
        }
    }
    if papel == "cc" {
        // Zig activa comprobaciones que piden una biblioteca que Rust no enlaza.
        finales.push("-fno-sanitize=undefined".into());
        finales.push("-fno-stack-protector".into());
        finales.insert(0, "x86_64-windows-gnu".into());
        finales.insert(0, "-target".into());
    }
    let estado = Command::new(zig).arg(&papel).args(finales).status();
    exit(estado.ok().and_then(|s| s.code()).unwrap_or(1));
}
