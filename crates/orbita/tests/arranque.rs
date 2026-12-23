//! El programa entero desde cero en una carpeta nueva: `bash pruebas.sh`, que indica dónde está PostgreSQL.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};

const SERVIDOR: &str = "127.0.0.1:18107";

struct Abierta(Child, BufReader<ChildStdout>);

impl Abierta {
    /// Lee hasta la línea que empiece así y devuelve lo que sigue.
    fn hasta(&mut self, inicio: &str) -> String {
        let mut visto = String::new();
        loop {
            let mut l = String::new();
            if self.1.read_line(&mut l).unwrap() == 0 {
                let mut e = String::new();
                self.0.stderr.take().unwrap().read_to_string(&mut e).unwrap();
                panic!("terminó sin decir «{inicio}»: {visto}{e}");
            }
            if let Some(r) = l.trim().strip_prefix(inicio) {
                return r.trim().to_owned();
            }
            visto += &l;
        }
    }

    fn cerrar(mut self) {
        drop(self.0.stdin.take());
        self.hasta("base: apagada");
        assert!(self.0.wait().unwrap().success());
    }
}

fn orden(datos: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_orbita"));
    c.arg("terminal")
        .env("ORBITA_DATOS", datos)
        .env("ORBITA_PG_PUERTO", "55996")
        .env("ORBITA_ESCUCHA", SERVIDOR)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c
}

fn abrir(datos: &Path) -> Abierta {
    let mut h = orden(datos).spawn().unwrap();
    let salida = BufReader::new(h.stdout.take().unwrap());
    Abierta(h, salida)
}

fn pedir(ruta: &str) -> String {
    let mut t = TcpStream::connect(SERVIDOR).unwrap();
    write!(t, "GET {ruta} HTTP/1.1\r\nHost: {SERVIDOR}\r\nConnection: close\r\n\r\n").unwrap();
    let mut r = String::new();
    t.read_to_string(&mut r).unwrap();
    r
}

#[test]
fn crea_todo_se_repone_y_vuelve_a_abrir() {
    let datos = std::env::temp_dir().join(format!("orbita arranque ñ {}", std::process::id()));
    let mut o = abrir(&datos);
    let numero = o.hasta("servidor: encendido");
    o.hasta("lista en");
    assert!(pedir("/api/estreno").contains(r#""estreno":true"#));

    let otra = orden(&datos).output().unwrap();
    assert!(!otra.status.success());
    assert!(String::from_utf8_lossy(&otra.stderr).contains("ya está abierta"));

    // Se cae el servidor: vuelve solo.
    let mata = if cfg!(windows) { ("taskkill", vec!["/F", "/PID", &numero]) } else { ("kill", vec!["-9", &*numero]) };
    assert!(Command::new(mata.0).args(mata.1).output().unwrap().status.success());
    o.hasta("servidor: se cerró");
    assert_ne!(o.hasta("servidor: encendido"), numero);
    o.cerrar();
    assert!(TcpStream::connect(SERVIDOR).is_err(), "no queda nada abierto");
    assert!(!datos.join("base/postmaster.pid").exists(), "la base cerró bien");

    // Con los datos ya creados, y sin repetir la clave.
    let clave = std::fs::read(datos.join("base.clave")).unwrap();
    let mut o = abrir(&datos);
    o.hasta("lista en");
    assert!(pedir("/api/salud").contains("200 OK"));
    o.cerrar();
    assert_eq!(std::fs::read(datos.join("base.clave")).unwrap(), clave);
    std::fs::remove_dir_all(&datos).unwrap();
}
