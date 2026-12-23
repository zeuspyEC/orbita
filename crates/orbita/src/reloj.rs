//! El icono junto al reloj de Windows, con su menú.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::piezas::{Lugar, Orbita, Resultado, unica};

const ICONO: u32 = WM_APP + 1;
const LISTA: u32 = WM_APP + 2;
const FALLO: u32 = WM_APP + 3;
const ABRIR: usize = 1;
const CON_LA_PC: usize = 2;
const REGISTROS: usize = 3;
const CERRAR: usize = 4;
const CLASE: &str = "OrbitaReloj";
const CLAVE: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Lo que comparten la ventana oculta y el hilo que enciende las piezas.
struct Comun {
    lugar: Lugar,
    visible: bool,
    /// El mensaje con que el Explorador avisa de que se reinició y perdió los iconos.
    explorador: u32,
    orbita: Mutex<Option<Resultado<Orbita>>>,
}
static COMUN: OnceLock<Comun> = OnceLock::new();

fn ancho(t: &str) -> Vec<u16> {
    t.encode_utf16().chain([0]).collect()
}

pub fn avisar(texto: &str) {
    // SAFETY: las dos cadenas terminan en cero y viven durante la llamada.
    unsafe { MessageBoxW(null_mut(), ancho(texto).as_ptr(), ancho("Órbita").as_ptr(), MB_OK | MB_ICONWARNING | MB_SETFOREGROUND) };
}

/// Una ventana sin barras, si hay Chrome o Edge; si no, el navegador de siempre.
fn abrir_ventana(l: &Lugar) {
    let sitios = [
        ("ProgramFiles", r"Google\Chrome\Application\chrome.exe"),
        ("ProgramFiles(x86)", r"Google\Chrome\Application\chrome.exe"),
        ("LOCALAPPDATA", r"Google\Chrome\Application\chrome.exe"),
        ("ProgramFiles(x86)", r"Microsoft\Edge\Application\msedge.exe"),
        ("ProgramFiles", r"Microsoft\Edge\Application\msedge.exe"),
    ];
    let hay: Option<PathBuf> =
        sitios.iter().filter_map(|(v, r)| Some(Path::new(&std::env::var_os(v)?).join(r))).find(|p| p.exists());
    if hay.is_some_and(|p| Command::new(p).arg(format!("--app={}", l.direccion())).spawn().is_ok()) {
        return;
    }
    // SAFETY: las cadenas terminan en cero y viven durante la llamada.
    unsafe { ShellExecuteW(null_mut(), ancho("open").as_ptr(), ancho(&l.direccion()).as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

fn arranca_con_la_pc() -> bool {
    // SAFETY: solo pregunta si el valor existe; los punteros de salida pueden ser nulos.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, ancho(CLAVE).as_ptr(), ancho("Orbita").as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) == 0 }
}

fn cambiar_arranque() {
    let (clave, nombre) = (ancho(CLAVE), ancho("Orbita"));
    let r = if arranca_con_la_pc() {
        // SAFETY: cadenas terminadas en cero.
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, clave.as_ptr(), nombre.as_ptr()) }
    } else {
        let Ok(yo) = std::env::current_exe() else { return };
        let orden = ancho(&format!("\"{}\" oculta", yo.display()));
        // SAFETY: el tamaño es el de `orden` en bytes, con su cero final.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, clave.as_ptr(), nombre.as_ptr(), REG_SZ, orden.as_ptr().cast(), size_of_val(&*orden) as u32) }
    };
    if r != 0 {
        avisar("Windows no dejó cambiar el arranque con la PC");
    }
}

fn icono(v: HWND, accion: u32, texto: &str) {
    // SAFETY: la estructura se llena entera y el recurso 1 es el icono que pone build.rs.
    unsafe {
        let mut d: NOTIFYICONDATAW = std::mem::zeroed();
        d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = v;
        d.uID = 1;
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        d.uCallbackMessage = ICONO;
        let lado = GetSystemMetrics(SM_CXSMICON);
        d.hIcon = LoadImageW(GetModuleHandleW(null()), std::ptr::without_provenance(1), IMAGE_ICON, lado, lado, LR_SHARED);
        for (a, b) in d.szTip.iter_mut().take(127).zip(texto.encode_utf16()) {
            *a = b;
        }
        Shell_NotifyIconW(accion, &d);
    }
}

fn menu(v: HWND) {
    // SAFETY: el menú se crea y se destruye aquí, en el hilo de la ventana.
    unsafe {
        let m = CreatePopupMenu();
        let marca = if arranca_con_la_pc() { MF_CHECKED } else { 0 };
        AppendMenuW(m, MF_STRING, ABRIR, ancho("Abrir Órbita").as_ptr());
        AppendMenuW(m, MF_STRING | marca, CON_LA_PC, ancho("Encender con la PC").as_ptr());
        AppendMenuW(m, MF_STRING, REGISTROS, ancho("Ver la carpeta de datos").as_ptr());
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        AppendMenuW(m, MF_STRING, CERRAR, ancho("Cerrar Órbita").as_ptr());
        SetMenuDefaultItem(m, ABRIR as u32, 0);
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        // Sin esto, el menú se quedaría abierto al pulsar fuera.
        SetForegroundWindow(v);
        TrackPopupMenu(m, TPM_RIGHTBUTTON, p.x, p.y, 0, v, null());
        DestroyMenu(m);
    }
}

fn apagar(v: HWND) {
    icono(v, NIM_MODIFY, "Órbita · cerrando…");
    if let Some(Ok(o)) = COMUN.get().and_then(|c| c.orbita.lock().unwrap().take()) {
        o.apagar();
    }
    icono(v, NIM_DELETE, "");
}

unsafe extern "system" fn ventana(v: HWND, mensaje: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(c) = COMUN.get() else {
        // SAFETY: se pasan los mismos argumentos que dio Windows.
        return unsafe { DefWindowProcW(v, mensaje, w, l) };
    };
    let encendida = || matches!(*c.orbita.lock().unwrap(), Some(Ok(_)));
    match mensaje {
        ICONO if l as u32 == WM_LBUTTONUP && encendida() => abrir_ventana(&c.lugar),
        ICONO if l as u32 == WM_RBUTTONUP => menu(v),
        LISTA => {
            icono(v, NIM_MODIFY, "Órbita");
            if c.visible {
                abrir_ventana(&c.lugar);
            }
        }
        FALLO => {
            let e = c.orbita.lock().unwrap().take();
            icono(v, NIM_MODIFY, "Órbita · no pudo arrancar");
            if let Some(Err(e)) = e {
                avisar(&e);
            }
            icono(v, NIM_DELETE, "");
            // SAFETY: es la ventana de este hilo.
            unsafe { PostQuitMessage(1) };
        }
        WM_COMMAND => match w & 0xffff {
            ABRIR if encendida() => abrir_ventana(&c.lugar),
            CON_LA_PC => cambiar_arranque(),
            REGISTROS => {
                let _ = Command::new("explorer.exe").raw_arg(format!("\"{}\"", c.lugar.raiz.display())).spawn();
            }
            CERRAR if encendida() => {
                apagar(v);
                // SAFETY: es la ventana de este hilo.
                unsafe { PostQuitMessage(0) };
            }
            _ => {}
        },
        // Se apaga la PC: Windows espera unos segundos a que esto vuelva.
        WM_ENDSESSION if w != 0 => apagar(v),
        _ if mensaje == c.explorador => icono(v, NIM_ADD, "Órbita"),
        // SAFETY: se pasan los mismos argumentos que dio Windows.
        _ => return unsafe { DefWindowProcW(v, mensaje, w, l) },
    }
    0
}

pub fn cerrar() -> Resultado<()> {
    let lugar = Lugar::leer()?;
    let fin = Instant::now() + Duration::from_secs(90);
    while unica(&lugar)?.is_none() {
        if Instant::now() > fin {
            return Err("Órbita no se cierra".into());
        }
        // Mientras está encendiendo no hace caso: se repite.
        // SAFETY: las cadenas terminan en cero; si no hay ventana, no se manda nada.
        unsafe {
            let v = FindWindowW(ancho(CLASE).as_ptr(), ancho(&lugar.raiz.to_string_lossy()).as_ptr());
            if !v.is_null() {
                PostMessageW(v, WM_COMMAND, CERRAR, 0);
            }
        }
        thread::sleep(Duration::from_millis(500));
    }
    Ok(())
}

pub fn correr(visible: bool) -> Resultado<()> {
    let lugar = Lugar::leer()?;
    let Some(_unica) = unica(&lugar)? else {
        // Ya está encendida: otro doble clic solo quiere verla.
        if visible {
            abrir_ventana(&lugar);
        }
        return Ok(());
    };
    let clase = ancho(CLASE);
    // El título distingue una instalación de otra.
    let titulo = ancho(&lugar.raiz.to_string_lossy());
    // SAFETY: la clase y su nombre viven hasta el final; el bucle es el habitual de Windows.
    unsafe {
        let explorador = RegisterWindowMessageW(ancho("TaskbarCreated").as_ptr());
        let comun = Comun { lugar: lugar.clone(), visible, explorador, orbita: Mutex::new(None) };
        COMUN.set(comun).map_err(|_| "Ya estaba en marcha")?;
        let mut d: WNDCLASSW = std::mem::zeroed();
        d.lpfnWndProc = Some(ventana);
        d.hInstance = GetModuleHandleW(null());
        d.lpszClassName = clase.as_ptr();
        RegisterClassW(&d);
        let v = CreateWindowExW(0, clase.as_ptr(), titulo.as_ptr(), 0, 0, 0, 0, 0, null_mut(), null_mut(), d.hInstance, null());
        if v.is_null() {
            return Err("Windows no dejó crear el icono".into());
        }
        icono(v, NIM_ADD, "Órbita · encendiendo…");
        let destino = v as usize;
        thread::spawn(move || {
            let r = Orbita::encender(lugar).and_then(|o| match o.lista() {
                Ok(()) => Ok(o),
                Err(e) => {
                    o.apagar();
                    Err(e)
                }
            });
            let aviso = if r.is_ok() { LISTA } else { FALLO };
            *COMUN.get().unwrap().orbita.lock().unwrap() = Some(r);
            PostMessageW(destino as HWND, aviso, 0, 0);
        });
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&m);
        }
    }
    Ok(())
}
