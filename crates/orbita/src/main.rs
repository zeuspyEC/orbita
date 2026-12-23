//! Órbita entera con un doble clic.
//!   orbita             Enciende todo, se queda junto al reloj y abre la ventana
//!   orbita oculta      Lo mismo, sin abrir la ventana: así arranca con la PC
//!   orbita cerrar      Cierra la que esté abierta y espera a que termine
//!   orbita terminal    Sin icono: hasta que se cierre la entrada estándar
#![cfg_attr(windows, windows_subsystem = "windows")]

mod piezas;
#[cfg(windows)]
mod reloj;

use piezas::{Lugar, Orbita, Resultado, unica};

fn terminal(l: Lugar) -> Resultado<()> {
    let _unica = unica(&l)?.ok_or("Órbita ya está abierta")?;
    let direccion = l.direccion();
    let o = Orbita::encender(l)?;
    let lista = o.lista();
    if lista.is_ok() {
        println!("lista en {direccion}");
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
    }
    o.apagar();
    lista
}

fn main() {
    let orden = std::env::args().nth(1);
    let r = match orden.as_deref() {
        Some("terminal") => Lugar::leer().and_then(terminal),
        #[cfg(windows)]
        None | Some("oculta") => reloj::correr(orden.is_none()),
        #[cfg(windows)]
        Some("cerrar") => reloj::cerrar(),
        _ => Err("Uso: orbita [oculta | cerrar | terminal]".into()),
    };
    if let Err(e) = r {
        eprintln!("{e}");
        #[cfg(windows)]
        if !matches!(orden.as_deref(), Some("terminal" | "cerrar")) {
            reloj::avisar(&e);
        }
        std::process::exit(1);
    }
}
