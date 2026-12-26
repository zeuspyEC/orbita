//! El dinero de una venta, de la reserva a la entrega (dueño, 23-dic). Órbita lo entiende por lo que se habla: pasa la cuenta, pide el comprobante,
//! abre el trato y lo registra. **Nunca confirma un pago**: eso lo hace el dueño desde su chat. Los datos de la cuenta, con cuánto se reserva y
//! qué pasa con el abono salen de las frases del negocio; si falta uno, no se inventa: se le pregunta a él.

use std::path::Path as Ruta;

use axum::Json;
use axum::extract::State;
use orbita_datos::catalogo::Vehiculo;
use orbita_datos::flujos::{Dicho, Linea};
use orbita_datos::sqlx::{self, PgPool};
use orbita_datos::tratos::{self, Comprobante, Hecho, Imagen, Llego, Nuevo, Paso, Trato, dinero};
use orbita_datos::{cerebro, flujos as guardado};
use orbita_intenciones::comprobante::{es_cedula, leer};
use orbita_intenciones::tratos::{self as dice, Medio, Orden, Paga};
use orbita_intenciones::{Intencion, normalizar};
use serde_json::{Value, json};

use crate::flujos::{self as motor, Contestacion, Negocio, Situacion, dudar, frase, habla_del_suyo, saludando, ya_escrita};
use crate::{Carpetas, Estado, Fallo, Yo, catalogo, frases, hilo, natural, perfiles, promesas, trato};

type Frases = [(String, String)];

// ───────────── La configuración ─────────────

fn dato(clave: &str, f: &Frases) -> Option<String> {
    Some(frases::de(clave, f).trim().to_owned()).filter(|t| !t.is_empty())
}

fn numero(clave: &str, f: &Frases) -> Option<i64> {
    dato(clave, f)?.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok()
}

/// La cuenta, tal como el dueño la escribió.
pub(crate) fn cuenta(f: &Frases) -> Option<String> {
    dato("cuenta_para_pagos", f).map(|c| c.replace("\n\n", "\n"))
}

/// Con cuánto se reserva uno de ese precio, en centavos: un porcentaje, con su mínimo y su tope.
fn reserva(precio: Option<i64>, f: &Frases) -> Option<i64> {
    let parte = precio? * numero("reserva_porcentaje", f)? / 100;
    let minimo = numero("reserva_minimo", f).unwrap_or(0);
    Some(parte.clamp(minimo, numero("reserva_tope", f).unwrap_or(i64::MAX).max(minimo)) * 100).filter(|c| *c > 0)
}

// ───────────── Con el cliente ─────────────

/// «$200», para una frase.
fn plata(centavos: i64) -> String {
    format!("${}", dinero(centavos))
}

fn diga(clave: &str, s: &Situacion, mas: &[(&str, &str)]) -> Option<(String, Option<String>)> {
    let datos: Vec<(&str, &str)> = std::iter::once(("{trato}", promesas::trato(s.historia).0)).chain(mas.iter().copied()).collect();
    frase(clave, s, &datos)
}

fn di(s: &Situacion, textos: &[&str], clave: &str, mas: &[(&str, &str)]) -> Option<Contestacion> {
    let (texto, gancho) = diga(clave, s, mas)?;
    Some(Contestacion { texto: saludando(s, textos, &texto), gancho, etapa: Some("negociando"), ..Default::default() })
}

/// Qué pasa con el abono, si todavía no se le ha dicho. Se le cuenta antes de que deposite, no después (dueño, 23-dic).
fn politica(s: &Situacion) -> Option<String> {
    dato("reserva_politica", s.frases).filter(|p| !ya_escrita(p, s))
}

/// Lo último que se le dijo lleva esas palabras.
fn se_le_pregunto(s: &Situacion, con: &str) -> bool {
    s.historia.iter().skip_while(|l| !l.propio).take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).any(|t| normalizar(t).contains(con))
}

/// El que nombra en lo que acaba de escribir, si es uno solo.
fn nombra<'a>(s: &Situacion<'a>, textos: &[&str]) -> Option<&'a Vehiculo> {
    if let [(v, "nombrado")] = catalogo::que_le_interesa(textos, None, s.vehiculos)[..] { Some(v) } else { None }
}

/// El vehículo por el que quiere pagar, si no hay duda: el que nombra, el que se está hablando o el único del que se habló.
fn por_cual<'a>(s: &Situacion<'a>, textos: &[&str]) -> Option<&'a Vehiculo> {
    if !catalogo::que_le_interesa(textos, None, s.vehiculos).is_empty() {
        return nombra(s, textos);
    }
    if let Some(v) = hilo::el_de_ahora(s.historia, s.vehiculos) {
        return Some(v);
    }
    let mut hablados: Vec<&Vehiculo> = vec![];
    for t in s.historia.iter().filter_map(|l| l.texto.as_deref()) {
        for (v, _) in catalogo::que_le_interesa(&[t], None, s.vehiculos) {
            if !hablados.iter().any(|x| x.id == v.id) {
                hablados.push(v);
            }
        }
    }
    if let [uno] = hablados[..] { Some(uno) } else { None }
}

/// En cuánto quedaron, si ya se escribió en esa charla: «la moto quedó en $1.100 con papeles incluidos». Decir cuánto cuesta no es quedar.
fn lo_acordado(historia: &[Linea], v: &Vehiculo) -> (Option<i32>, bool) {
    let quedaron = |t: &str| ["quedo en", "quedamos en", "queda en", "cerramos en", "acordamos", "se lo deje", "se la deje", "le deje en"].iter().any(|x| normalizar(t).contains(x));
    let uno = std::slice::from_ref(v);
    historia
        .iter()
        .filter(|l| l.propio)
        .filter_map(|l| l.texto.as_deref())
        .filter(|t| quedaron(t) && !catalogo::que_le_interesa(&[t], None, uno).is_empty())
        .map(dice::ordenes)
        .find_map(|o| {
            let precio = o.iter().find_map(|x| if let Orden::Precio(p) = x { Some(*p) } else { None })?;
            Some((Some(precio), o.contains(&Orden::Papeles(true))))
        })
        .unwrap_or((None, false))
}

fn nuevo(s: &Situacion, v: &Vehiculo, textos: &[&str]) -> Nuevo {
    let (precio, papeles_incluidos) = lo_acordado(s.historia, v);
    Nuevo { vehiculo: Some(v.id), nombre: catalogo::corto(v), precio, papeles_incluidos, dijo: textos.join(" · ").chars().take(280).collect() }
}

/// Lo que dice la foto. Si fue a otra cuenta puede ser un error, o un engaño: se le dice al dueño.
fn comprobante(mensaje: i64, letras: Option<&str>, f: &Frases) -> Comprobante {
    let c = letras.and_then(leer).unwrap_or_default();
    let suya: String = cuenta(f).unwrap_or_default().chars().filter(char::is_ascii_digit).collect();
    let ojo = c.cuenta.as_deref().filter(|x| !suya.is_empty() && !suya.ends_with(*x)).map(|x| format!("Ojo: dice que fue a una cuenta que termina en {x}, y esa no es la tuya"));
    Comprobante { mensaje, centavos: c.centavos, numero: c.numero, ojo }
}

/// Se guarda el comprobante, se le agradece y se le dice que falta revisarlo.
fn guarda(s: &Situacion, textos: &[&str], pagos: &[&Imagen], suyo: Option<&Trato>, abre: Option<Nuevo>, nombre: &str) -> Option<Contestacion> {
    let comprobantes: Vec<Comprobante> = pagos.iter().map(|i| comprobante(i.mensaje, i.letras.as_deref(), s.frases)).collect();
    let leidos: Vec<String> = comprobantes.iter().filter_map(|c| c.centavos).map(plata).collect();
    let cuanto = if leidos.is_empty() { "un comprobante y no pude leer de cuánto es".to_owned() } else { format!("un comprobante de {}", leidos.join(" y otro de ")) };
    let ojo = comprobantes.iter().find_map(|c| c.ojo.clone()).map(|o| format!(". {o}")).unwrap_or_default();
    let mut c = di(s, textos, "pago_comprobante", &[])?;
    if suyo.is_none_or(|t| t.recibido == 0 && t.por_verificar == 0)
        && let Some(p) = politica(s)
    {
        c.texto = format!("{}\n\n{p}", c.texto);
    }
    let c = Contestacion {
        aviso: Some(format!("Mandó {cuanto} por {nombre}: falta que lo verifiques{ojo}")),
        trato: Some(Paso { trato: suyo.map(|t| t.id), abre, comprobantes, cancela: None }),
        ..c
    };
    Some(y_lo_demas(s, c))
}

/// Con el comprobante preguntó además otra cosa («¿hasta qué hora atienden?»): se le contesta lo uno y lo otro.
fn y_lo_demas(s: &Situacion, c: Contestacion) -> Contestacion {
    let ahora = hilo::de_ahora(s.historia).len();
    let aparte = |l: &Linea| l.tipo == "texto" && l.texto.as_deref().is_some_and(|t| dice::que_paga(t).is_none() && !dice::habla_de_un_pago(t));
    let queda: Vec<Linea> = s.historia.iter().enumerate().filter(|(n, l)| *n >= ahora || aparte(l)).map(|x| x.1.clone()).collect();
    if queda.first().is_none_or(|l| l.propio) {
        return c;
    }
    let r = motor::responder(&Situacion { historia: &queda, imagenes: &[], ..*s });
    if r.omitida.is_some() || r.trato.is_some() || r.texto.is_empty() || r.ayuda.is_some() {
        return c;
    }
    let resto = r.texto.strip_prefix("{saludo}{presentacion}. ").unwrap_or(&r.texto);
    Contestacion { texto: format!("{}\n\n{resto}", c.texto), adjunto: r.adjunto, cita: r.cita, otros: r.otros, ..c }
}

/// Mandó una imagen. Con un trato abierto es su comprobante; si no, no se adivina: se le pregunta de qué es.
pub(crate) fn imagen(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    // Las de esta tanda: después de lo último que se le escribió.
    let ultimo_mio = s.historia.iter().find(|l| l.propio).map_or(0, |l| l.fecha);
    let (registradas, fotos): (Vec<&Imagen>, Vec<&Imagen>) = s.imagenes.iter().filter(|i| i.fecha >= ultimo_mio).partition(|i| i.trato.is_some());
    if fotos.is_empty() {
        // Se registró mientras lo atendía una persona, y nadie le ha dicho nada.
        return if registradas.is_empty() { None } else { di(s, textos, "pago_comprobante", &[]).map(|c| y_lo_demas(s, c)) };
    }
    let letras = |i: &Imagen| i.letras.as_deref().unwrap_or_default().to_owned();
    // La cédula la mandan para el contrato: se queda en el chat y no es un pago.
    let pagos: Vec<&Imagen> = fotos.iter().copied().filter(|i| !es_cedula(&letras(i))).collect();
    if pagos.is_empty() {
        return if s.tratos.is_empty() { None } else { di(s, textos, "cedula_recibida", &[]).map(|c| Contestacion { aviso: Some("Mandó su cédula para el contrato".into()), ..c }) };
    }
    let es_un_pago = pagos.iter().any(|i| leer(&letras(i)).is_some()) || textos.iter().any(|t| dice::que_paga(t) == Some(Paga::YaPago));
    // La consulta de lo que debe una placa, de la página de tránsito: se le preguntaba «¿de qué es?» con la placa escrita al pie (un cliente real, 25-dic).
    // Qué valores tocan y cuáles no lo dice el dueño.
    let consulta = |t: &str| crate::fichas_vistas::es_consulta(t);
    if pagos.iter().any(|i| consulta(&letras(i))) || (!es_un_pago && !habla_del_suyo(s) && crate::lo_suyo::placa(textos)) {
        // Es la de uno nuestro: se le confirma, con lo que dice el catálogo. Si la página dice otro valor, lo explica el dueño.
        let nuestro = pagos.iter().find_map(|i| crate::fichas_vistas::el_consultado(&letras(i), s.vehiculos)).filter(|v| v.estado == "disponible");
        if let Some(v) = nuestro.filter(|_| !habla_del_suyo(s))
            && let Some(c) = di(s, textos, "consulta_del_nuestro", &[]).filter(|c| !ya_escrita(&c.texto, s))
        {
            let debe = v.matricula.as_deref().map(str::trim).filter(|d| !d.is_empty()).map(|d| format!(" {}.", d.trim_end_matches('.'))).unwrap_or_default();
            return Some(Contestacion {
                texto: format!("{}{debe}", c.texto),
                aviso: Some(format!("Mandó la consulta de la placa de {}: revisa si los valores le cuadran con los del catálogo", catalogo::hablado(v))),
                ..c
            });
        }
        let ayuda = format!("Mandó la consulta de una placa, para saber qué se debe{}", if textos.is_empty() { String::new() } else { format!(": «{}»", textos.join(" · ")) });
        return Some(match di(s, textos, "consulta_de_placa", &[]).filter(|c| !ya_escrita(&c.texto, s)) {
            Some(c) => Contestacion { ayuda: Some(ayuda), ..c },
            None => dudar(ayuda),
        });
    }
    // La matrícula del suyo: la manda para que se le diga cuánto debe (un cliente real, 23-dic).
    if !es_un_pago && pagos.iter().any(|i| orbita_intenciones::comprobante::es_matricula(&letras(i))) && (s.tratos.is_empty() || habla_del_suyo(s)) {
        const REVISA: &str = "Mandó la matrícula de su vehículo: dile cuánto debe";
        return Some(match di(s, textos, "matricula_del_suyo", &[]).filter(|c| !ya_escrita(&c.texto, s)) {
            Some(c) => Contestacion { aviso: Some(REVISA.into()), ..c },
            None => dudar(REVISA),
        });
    }
    // Está mostrando el suyo, para venderlo o darlo en parte de pago.
    if !es_un_pago && habla_del_suyo(s) {
        return None;
    }
    let nombrado = nombra(s, textos);
    match (s.tratos, nombrado) {
        ([], _) => {}
        ([uno], None) => return guarda(s, textos, &pagos, Some(uno), None, &uno.nombre),
        // Con dos abiertos hay que saber de cuál.
        (_, v) => {
            let suyo = v.or_else(|| hilo::el_de_ahora(s.historia, s.vehiculos)).and_then(|v| s.tratos.iter().find(|t| t.vehiculo == Some(v.id)));
            return match suyo {
                Some(t) => guarda(s, textos, &pagos, Some(t), None, &t.nombre),
                None => pregunta_de_que(s, textos, &pagos),
            };
        }
    }
    // «Le mando el comprobante de la reserva del Corsa»: lo dice todo.
    if es_un_pago
        && textos.iter().any(|t| dice::que_paga(t).is_some())
        && let Some(v) = nombrado.filter(|v| v.estado == "disponible")
    {
        return guarda(s, textos, &pagos, None, Some(nuevo(s, v, textos)), &catalogo::corto(v));
    }
    // Una foto con algo escrito que sí se entiende («¿tiene este?») la sigue quien ya sabía contestarla.
    if !es_un_pago && orbita_intenciones::detectar_juntos(textos).iter().any(|i| !i.es_social()) {
        return None;
    }
    pregunta_de_que(s, textos, &pagos)
}

fn pregunta_de_que(s: &Situacion, textos: &[&str], pagos: &[&Imagen]) -> Option<Contestacion> {
    let leido = pagos.iter().filter_map(|i| leer(i.letras.as_deref()?)?.centavos).next();
    let que = leido.map_or_else(|| "una imagen".to_owned(), |c| format!("un comprobante de {}", plata(c)));
    Some(match di(s, textos, "pago_de_que", &[]).filter(|c| !ya_escrita(&c.texto, s)) {
        Some(c) => Contestacion { aviso: Some(format!("Mandó {que} y no sé de qué es: ya se lo pregunté")), ..c },
        None => dudar(format!("Mandó {que} y no sé de qué es")),
    })
}

/// Habla de su dinero: reservar, abonar, cuánto le falta, llevárselo o echarse atrás.
pub(crate) fn contestar(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    let c = del_dinero(s, textos)?;
    let suyo = if let [uno] = s.tratos { uno.vehiculo.and_then(|id| s.vehiculos.iter().find(|v| v.id == id)) } else { por_cual(s, textos) };
    // La moto se reserva y se la lleva.
    Some(if suyo.is_some_and(|v| v.moto) { Contestacion { texto: crate::lo_suyo::en_femenino(&c.texto), ..c } } else { c })
}

fn del_dinero(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    let hay = |es: fn(&str) -> bool| textos.iter().any(|t| es(t));
    // «¿Y si me arrepiento me devuelve?»
    if hay(dice::pregunta_por_devolucion) {
        return match dato("reserva_politica", s.frases) {
            Some(p) => Some(Contestacion { texto: saludando(s, textos, &p), etapa: Some("negociando"), ..Default::default() }),
            None => lo_dice_el_dueno(s, textos, "Pregunta si le devuelves el abono"),
        };
    }
    let nombrado = nombra(s, textos);
    let suyo: Option<&Trato> = match (nombrado, s.tratos) {
        (Some(v), t) => t.iter().find(|t| t.vehiculo == Some(v.id)),
        (None, [uno]) => Some(uno),
        (None, t) => hilo::el_de_ahora(s.historia, s.vehiculos).and_then(|v| t.iter().find(|t| t.vehiculo == Some(v.id))),
    };
    if let Some(t) = suyo {
        if hay(dice::se_echa_atras) {
            return echarse_atras(s, textos, t);
        }
        if hay(dice::pregunta_si_llego) && (t.por_verificar > 0 || t.recibido > 0) {
            return ya_llego(s, textos, t);
        }
        if hay(dice::se_lo_quiere_llevar) {
            return llevarselo(s, textos, t);
        }
        // Lo de siempre es que van aparte; en su trato pueden ir dentro del precio, y entonces no se le cobran.
        if t.papeles_incluidos && hay(dice::pregunta_por_los_papeles) {
            let c = di(s, textos, "pago_papeles_incluidos", &[])?;
            let falta = t.saldo().filter(|x| *x > 0).and_then(|x| diga("pago_falta", s, &[("{saldo}", &plata(x))])).map(|x| format!("\n\n{}", x.0)).unwrap_or_default();
            return Some(Contestacion { texto: format!("{}{falta}", c.texto), ..c });
        }
        if hay(dice::pregunta_el_saldo) {
            return saldo(s, textos, t);
        }
    } else if s.tratos.len() > 1 && (hay(dice::se_echa_atras) || hay(dice::se_lo_quiere_llevar) || hay(dice::pregunta_el_saldo)) {
        return de_cual_es(s, textos);
    }
    let paga = textos.iter().find_map(|t| dice::que_paga(t));
    // Se le preguntó de qué era la imagen y lo dice. Si ni la imagen ni él hablan de un pago, es otra cosa.
    let sueltas: Vec<&Imagen> = s.imagenes.iter().filter(|i| i.trato.is_none() && !es_cedula(i.letras.as_deref().unwrap_or_default())).collect();
    let explica = se_le_pregunto(s, "de que es") && !sueltas.is_empty() && (paga.is_some() || hay(dice::habla_de_un_pago) || sueltas.iter().any(|i| i.letras.as_deref().is_some_and(|t| leer(t).is_some())));
    // Se le preguntó para cuál, o si se le pasa la cuenta.
    // Con lo que escribió, no con lo que otros entienden: un «sí» a «¿te paso las fotos?» ya lo tomaron por pedir los datos.
    let dice_si = orbita_intenciones::detectar_juntos(textos).contains(&Intencion::Si) || textos.iter().any(|t| ["paseme", "pasame", "mandeme", "mandame", "envieme"].iter().any(|x| normalizar(t).contains(x)));
    let acepta = dice_si && ["te paso la cuenta", "le paso la cuenta"].iter().any(|x| se_le_pregunto(s, x));
    let sigue = acepta || (nombrado.is_some() && se_le_pregunto(s, "para cual de los carritos"));
    let paga = match paga {
        Some(p) => p,
        None if explica || sigue => Paga::Reservar,
        None => return None,
    };
    let v = por_cual(s, textos);
    if !explica && !sigue && paga == Paga::Reservar && suyo.is_none() && hay(dice::pregunta_como_se_reserva) {
        return con_cuanto(s, textos, v?);
    }
    // Apartado o vendido a otra persona: ni cuenta ni reserva.
    if let (None, Some(v)) = (suyo, v)
        && v.estado != "disponible"
    {
        return crate::salio::contestar(s, textos, &[Intencion::Interes]).or_else(|| crate::salio::no_esta(s, textos, v));
    }
    // Sin la cuenta puesta, como siempre: lo ve el dueño.
    cuenta(s.frases)?;
    let abre = match (suyo, v) {
        (Some(_), _) => None,
        (None, Some(v)) => Some(nuevo(s, v, textos)),
        (None, None) => return de_cual_es(s, textos),
    };
    let nombre = suyo.map(|t| t.nombre.clone()).or(abre.as_ref().map(|n| n.nombre.clone()))?;
    if explica {
        return guarda(s, textos, &sueltas, suyo, abre, &nombre);
    }
    let paso = Some(Paso { trato: suyo.map(|t| t.id), abre, ..Default::default() });
    if paga == Paga::YaPago {
        // Ya mandó la foto: lo que quiere es que le confirmen.
        if let Some(t) = suyo.filter(|t| t.por_verificar > 0) {
            return ya_llego(s, textos, t);
        }
        let c = di(s, textos, "pago_manda_comprobante", &[])?;
        return Some(Contestacion { aviso: Some(format!("Dice que ya pagó por {nombre}: le pedí la foto del comprobante")), trato: paso, ..c });
    }
    pasa_la_cuenta(s, textos, paga, suyo, v, &nombre).map(|c| Contestacion { trato: paso, ..c })
}

/// La cuenta, tal cual, con cuánto va a dar si se sabe; y le pide el comprobante. Nunca dice que el pago ya está.
fn pasa_la_cuenta(s: &Situacion, textos: &[&str], paga: Paga, suyo: Option<&Trato>, v: Option<&Vehiculo>, nombre: &str) -> Option<Contestacion> {
    let primera = suyo.is_none_or(|t| t.recibido == 0 && t.por_verificar == 0);
    let precio = suyo.and_then(|t| t.precio).map(i64::from).or(v.and_then(|v| v.precio));
    let papeles = suyo.filter(|t| !t.papeles_listos() && t.saldo() == Some(0)).and_then(|_| numero("papeles_valor", s.frases)).map(|x| x * 100);
    let monto = textos
        .iter()
        .find_map(|t| dice::monto(t))
        // «Quiero reservar el Corsa de 3900»: eso es lo que cuesta, no lo que va a dar.
        .filter(|m| precio.is_none_or(|p| *m != p * 100) || textos.iter().any(|t| dice::paga_todo(t)))
        .or(papeles);
    let minimo = reserva(precio, s.frases).filter(|_| primera);
    let (clave, cuanto) = match (monto, minimo) {
        // Con menos de eso no se aparta.
        (Some(m), Some(r)) if m < r => ("reserva_cuenta", Some(r)),
        (Some(m), _) => ("pago_cuenta_monto", Some(m)),
        (None, Some(r)) if paga == Paga::Reservar => ("reserva_cuenta", Some(r)),
        _ => ("pago_cuenta", None),
    };
    let m = cuanto.map(plata).unwrap_or_default();
    let mut c = di(s, textos, clave, &[("{monto}", &m)])?;
    let sigue = if primera {
        politica(s)
    } else {
        // Cuánto le quedaría después, si se sabe en cuánto quedaron.
        let queda = suyo.and_then(|t| Some(t.saldo()? - t.en_revision - cuanto?)).filter(|x| *x > 0);
        queda.and_then(|q| diga("pago_quedaria", s, &[("{saldo}", &plata(q))])).map(|x| x.0)
    };
    if let Some(t) = sigue {
        c.texto = format!("{}\n\n{t}", c.texto);
    }
    c.aviso = Some(match (clave, cuanto) {
        ("reserva_cuenta", _) => format!("Quiere reservar {nombre} con {m}: ya le pasé la cuenta"),
        (_, Some(_)) => format!("Va a depositar {m} por {nombre}: ya le pasé la cuenta"),
        _ => format!("Quiere pagar por {nombre}: ya le pasé la cuenta"),
    });
    Some(c)
}

fn de_cual_es(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    if let Some(c) = de_cual_de_esos(s, textos) {
        return Some(c);
    }
    Some(di(s, textos, "pago_de_cual", &[]).filter(|c| !ya_escrita(&c.texto, s)).unwrap_or_else(|| dudar("Quiere pagar y no se sabe por cuál")))
}

/// De lo que nombró hay dos o tres: se le pregunta por esos, con su nombre.
pub(crate) fn de_cual_de_esos(s: &Situacion, textos: &[&str]) -> Option<Contestacion> {
    // «Quedé en ir a ver el Corsa» … «¿me lo guarda?»: hay dos Corsa. Se le pregunta cuál de los dos (tanda S, 26-dic).
    let nombro = s.historia.iter().filter(|l| !l.propio).take(8).filter_map(|l| l.texto.as_deref()).map(|t| catalogo::que_le_interesa(&[t], None, s.vehiculos)).find(|v| !v.is_empty()).unwrap_or_default();
    let van: Vec<String> = nombro.iter().map(|x| x.0).filter(|v| v.estado == "disponible").map(|v| catalogo::sin_confundir(v, s.vehiculos)).collect();
    if !(2..=3).contains(&van.len()) {
        return None;
    }
    di(s, textos, "pago_de_cual_de_esos", &[("{opciones}", &crate::flujos::o_juntos(&van))]).filter(|c| !ya_escrita(&c.texto, s))
}

/// «¿Con cuánto lo reservo?»: se le dice, si está puesto. Todavía no se abre nada.
fn con_cuanto(s: &Situacion, textos: &[&str], v: &Vehiculo) -> Option<Contestacion> {
    if v.estado != "disponible" {
        return crate::salio::contestar(s, textos, &[Intencion::Interes]).or_else(|| crate::salio::no_esta(s, textos, v));
    }
    cuenta(s.frases)?;
    match reserva(v.precio, s.frases) {
        Some(m) => di(s, textos, "reserva_con", &[("{monto}", &plata(m))]).map(|c| Contestacion { aviso: Some(format!("Pregunta con cuánto se reserva {}: ya se lo dije", catalogo::corto(v))), ..c }),
        None => lo_dice_el_dueno(s, textos, "Pregunta con cuánto se reserva"),
    }
}

/// Falta un dato de la configuración: se le dice al cliente que se lo confirman y se le pregunta al dueño.
fn lo_dice_el_dueno(s: &Situacion, textos: &[&str], aviso: &str) -> Option<Contestacion> {
    let c = di(s, textos, "dato_confirmo", &[]).filter(|c| !ya_escrita(&c.texto, s)).unwrap_or_else(|| dudar(aviso));
    Some(Contestacion { aviso: Some(aviso.into()), pregunta: Some((None, textos.join(" · "))), ..c })
}

/// Falta saber en cuánto quedaron. No se le pregunta como las demás dudas: esa respuesta serviría solo para él.
fn falta_el_precio(s: &Situacion, textos: &[&str], t: &Trato) -> Option<Contestacion> {
    let aviso = format!("Pregunta cuánto le falta por {}: dime en cuánto quedaron, por ejemplo «{} quedó en 2500»", t.nombre, de_quien(t));
    let c = di(s, textos, "dato_confirmo", &[]).filter(|c| !ya_escrita(&c.texto, s)).unwrap_or_else(|| dudar(aviso.clone()));
    Some(Contestacion { aviso: Some(aviso), ..c })
}

/// «¿Ya le llegó?»: lo que el dueño ya confirmó se le dice; lo demás, que se está revisando.
fn ya_llego(s: &Situacion, textos: &[&str], t: &Trato) -> Option<Contestacion> {
    if t.por_verificar == 0 {
        return di(s, textos, "pago_confirmado", &[("{monto}", &plata(t.recibido))]);
    }
    let aviso = format!("Pregunta si ya te llegó su pago por {}: falta que lo verifiques", t.nombre);
    let c = di(s, textos, "pago_revisando", &[]).filter(|c| !ya_escrita(&c.texto, s)).unwrap_or_else(|| dudar(aviso.clone()));
    Some(Contestacion { aviso: Some(aviso), ..c })
}

fn saldo(s: &Situacion, textos: &[&str], t: &Trato) -> Option<Contestacion> {
    let lleva = match (t.recibido, t.en_revision) {
        (0, 0) => String::new(),
        (r, 0) => format!(", ya llevas abonados {}", plata(r)),
        (0, e) => format!(", sin contar los {} que estoy revisando", plata(e)),
        (r, e) => format!(", ya llevas {} y estoy revisando los otros {}", plata(r), plata(e)),
    };
    match t.saldo() {
        None => falta_el_precio(s, textos, t),
        Some(0) => ya_pago_todo(s, textos, t),
        Some(x) => di(s, textos, "pago_saldo", &[("{lleva}", &lleva), ("{saldo}", &plata(x))]),
    }
}

/// Se arrepintió. Si no había dado nada, el vehículo queda libre; con dinero de por medio lo ve el dueño.
fn echarse_atras(s: &Situacion, textos: &[&str], t: &Trato) -> Option<Contestacion> {
    if t.recibido == 0 && t.por_verificar == 0 && !t.papeles_pagados {
        let c = di(s, textos, "trato_suelto", &[])?;
        let paso = Paso { trato: Some(t.id), cancela: Some(textos.join(" · ")), ..Default::default() };
        return Some(Contestacion { calma: true, aviso: Some(format!("Ya no quiere {}: quedó libre, no había dado nada", t.nombre)), trato: Some(paso), ..c });
    }
    let aviso = format!("Ya no quiere {} y tiene abonados {}: decide tú", t.nombre, plata(t.recibido + t.en_revision));
    Some(match politica(s) {
        Some(p) => Contestacion { texto: saludando(s, textos, &p), ayuda: Some(aviso), etapa: Some("negociando"), ..Default::default() },
        None => dudar(aviso),
    })
}

/// Se lo quiere llevar: solo con todo pagado. Se le dice cuánto falta, sin rodeos.
fn llevarselo(s: &Situacion, textos: &[&str], t: &Trato) -> Option<Contestacion> {
    if t.en_arreglo {
        let c = di(s, textos, "trato_en_arreglo", &[])?;
        // Ya se le dijo de las dos formas: insistir es cosa del dueño.
        if ya_escrita(&c.texto, s) {
            return Some(dudar(format!("Insiste en llevarse {}, que todavía lo están arreglando", t.nombre)));
        }
        let falta = t.saldo().filter(|x| *x > 0).and_then(|x| diga("pago_falta", s, &[("{saldo}", &plata(x))])).map(|x| format!("\n\n{}", x.0)).unwrap_or_default();
        return Some(Contestacion { texto: format!("{}{falta}", c.texto), aviso: Some(format!("Pregunta por llevarse {}, que todavía lo están arreglando: ya se lo dije", t.nombre)), ..c });
    }
    match t.saldo() {
        None => falta_el_precio(s, textos, t),
        Some(0) => ya_pago_todo(s, textos, t),
        Some(x) => {
            let con = if t.papeles_listos() { " con los papeles" } else { "" };
            let c = di(s, textos, "pago_se_lo_lleva", &[("{saldo}", &plata(x)), ("{con}", con)])?;
            Some(Contestacion { aviso: Some(format!("Se quiere llevar {} y todavía debe {}: ya se lo dije", t.nombre, plata(x))), ..c })
        }
    }
}

fn ya_pago_todo(s: &Situacion, textos: &[&str], t: &Trato) -> Option<Contestacion> {
    if t.en_arreglo {
        return llevarselo(s, textos, t);
    }
    if t.papeles_listos() {
        return di(s, textos, "pago_todo_listo", &[]).map(|c| Contestacion { aviso: Some(format!("Ya pagó todo {}: pregunta por llevárselo", t.nombre)), ..c });
    }
    let valor = numero("papeles_valor", s.frases).map(|v| format!(", son {}", plata(v * 100))).unwrap_or_default();
    di(s, textos, "pago_faltan_papeles", &[("{valor}", &valor)]).map(|c| Contestacion { aviso: Some(format!("Ya pagó {} y le faltan los papeles", t.nombre)), ..c })
}

// ───────────── Las imágenes ─────────────

/// Lee las fotos que mandó un cliente, en esta PC. `true`: alguna todavía se está bajando.
pub(crate) async fn mirar(base: &PgPool, c: &Carpetas, conversacion: i64) -> sqlx::Result<bool> {
    let mut falta = false;
    for (archivo, ruta) in tratos::por_mirar(base, conversacion).await? {
        let (Some(carpeta), Some(ruta)) = (&c.archivos, ruta) else {
            falta = true;
            continue;
        };
        tratos::mirada(base, archivo, &letras(carpeta.join(ruta)).await).await?;
    }
    Ok(falta)
}

/// Leer ocupa el procesador un momento: aparte, para no frenar lo demás. Lo que no se puede leer queda en blanco, y así se dice.
async fn letras(ruta: impl AsRef<Ruta> + Send + 'static) -> String {
    let hecho = tokio::task::spawn_blocking(move || std::fs::read(ruta).map_err(|e| e.to_string()).and_then(|b| orbita_vista::leer(&b))).await;
    hecho.ok().and_then(Result::ok).map(|r| r.into_iter().map(|x| x.texto).collect::<Vec<_>>().join("\n")).unwrap_or_default()
}

/// Los comprobantes que llegan mientras contesta una persona también se registran. Aquí no se le dice nada al cliente: solo lo que se ve que
/// es un comprobante.
async fn recoger(base: &PgPool, c: &Carpetas, f: &Frases, empresa: i64) -> sqlx::Result<()> {
    for i in tratos::por_recoger(base, empresa).await? {
        match i.letras {
            None => {
                mirar(base, c, i.conversacion).await?;
            }
            Some(t) if leer(&t).is_some() => tratos::recoger(base, i.trato, &comprobante(i.mensaje, Some(&t), f)).await?,
            Some(_) => {}
        }
    }
    Ok(())
}

// ───────────── Con el dueño ─────────────

/// Registra lo que haya quedado suelto y le cuenta en su chat cada comprobante, una vez: cuánto dice, de quién y de qué vehículo.
pub(crate) async fn contar(base: &PgPool, c: &Carpetas, n: &Negocio, empresa: i64) -> sqlx::Result<()> {
    recoger(base, c, &n.frases, empresa).await?;
    let nuevos = tratos::por_contar(base, empresa).await?;
    let abiertos = if nuevos.is_empty() { vec![] } else { tratos::abiertos(base, empresa).await? };
    for p in nuevos {
        let Some(t) = abiertos.iter().find(|t| t.id == p.trato) else { continue };
        let pila = de_pila(t);
        let (dice, ejemplo) = match p.centavos {
            Some(c) => (format!("un comprobante de {}", plata(c)), format!("{pila} depositó los {}", dinero(c))),
            None => ("un comprobante y no pude leer de cuánto es".to_owned(), format!("{pila} depositó 200")),
        };
        let lleva = match (t.recibido, t.saldo()) {
            (0, _) => String::new(),
            (r, None) => format!(" Lleva {} confirmados.", plata(r)),
            (r, Some(x)) => format!(" Lleva {} confirmados y debe {}.", plata(r), plata(x)),
        };
        let ojo = p.ojo.map(|o| format!("\n\n{o}.")).unwrap_or_default();
        let texto = format!(
            "{} mandó {dice} por {}.{lleva}{ojo}\n\nMira si ya te llegó. Si es así, escríbeme «{ejemplo}»; si no, «el comprobante de {pila} no sirve». Mientras tanto no le confirmo nada.",
            de_quien(t),
            t.nombre
        );
        let aviso = motor::externo(&format!("comprobante:{empresa}:{}", p.pago));
        if cerebro::decir_al_dueno(base, empresa, &texto, &aviso).await? {
            tratos::contado(base, p.pago, &aviso).await?;
        }
    }
    // De noche no: puede esperar a la mañana.
    let (_, minuto) = n.ajustes.local(motor::ahora());
    if (8 * 60..21 * 60).contains(&minuto) {
        for t in tratos::quietos(base, empresa).await? {
            let (quien, pila) = (de_quien(&t), de_pila(&t));
            let texto = if t.estado == "por_verificar" {
                format!("Falta que me digas si te llegó lo de {quien} por {}. Está esperando que le confirme.\n\nEscríbeme «{pila} ya depositó» o «el comprobante de {pila} no sirve».", t.nombre)
            } else {
                format!("{quien} pidió {} y ya pasó un día sin que mande el comprobante. A los demás les sigo diciendo que está reservado.\n\nSi lo quieres soltar, escríbeme «cancela lo de {pila}».", t.nombre)
            };
            cerebro::decir_al_dueno(base, empresa, &texto, &motor::externo(&format!("trato-quieto:{empresa}:{}:{}", t.id, t.movido))).await?;
        }
    }
    Ok(())
}

fn de_quien(t: &Trato) -> String {
    t.cliente.as_deref().map(como_se_llama).unwrap_or_else(|| "Ese cliente".into())
}

/// Con nombre y apellido se queda como está: el apellido es lo que distingue a dos que se llaman igual.
fn como_se_llama(perfil: &str) -> String {
    if perfil.trim().contains(' ') { perfil.trim().to_owned() } else { perfiles::completo(perfil).unwrap_or_else(|| perfil.to_owned()) }
}

fn de_pila(t: &Trato) -> String {
    de_quien(t).split_whitespace().next().unwrap_or_default().to_owned()
}

/// Lo que se dice al hablar de un pago. Lo que quede fuera es un nombre: de un cliente o de un vehículo.
#[rustfmt::skip]
const COMUNES: &[&str] = &[
    "abona", "abonado", "abonados", "abono", "abonaron", "acordado", "acordamos", "acuerdo", "ahi", "ahora", "al", "amigo", "anula", "anote", "aparte", "aparto", "aqui", "arrepintio", "ayer", "banco", "billetes", "bien", "blanco", "solicitud", "di", "dimos",
    "caballero", "cancela", "cancelado", "cancelaron", "cancele", "cancelo", "carrito", "carro", "cayeron", "cayo", "cerramos", "cliente", "completaron", "completo", "comprobante", "con", "confirma", "confirmado",
    "confirmo", "cuenta", "da", "de", "deje", "dejaron", "dejo", "del", "deposita", "depositado", "depositaron", "deposito", "dieron", "dije", "dijo", "dinero", "dio", "dolar", "dolares", "don", "efectivo", "el", "ella",
    "en", "entraron", "entregado", "entregada", "entregue", "entregamos", "entrego", "entro", "era", "es", "esa", "ese", "eso", "esta", "este", "esto", "falta", "faltan", "falso", "final", "fue", "fueron", "gracias", "ha",
    "hoy", "incluido", "incluidos", "incluye", "joven", "la", "las", "le", "les", "listo", "llego", "llegado", "llegaron", "lleva", "llevo", "lo", "los", "manana", "mando", "mano", "mas", "matricula", "me", "mi", "mil", "mismo", "moto",
    "negocio", "no", "ok", "otro", "otros", "pagado", "pagados", "pagaron", "pago", "papeles", "para", "parte", "plata", "por", "porque", "precio", "que", "queda", "quedo", "quedamos", "recibi", "recibido", "recibimos",
    "rechaza", "reserva", "reservo", "resto", "sale", "saldo", "se", "senor", "senora", "separo", "si", "sin", "sirve", "son", "su", "tarjeta", "te", "todavia", "todo", "todos", "total", "transferencia", "transfirieron",
    "transfirio", "traspaso", "trato", "tu", "un", "una", "uno", "vale", "valor", "va", "van", "vehiculo", "venta", "verificado", "ya", "yo", "camioneta", "auto", "notaria", "usd", "unos", "dos", "tres", "cuando", "como", "nada", "cobre", "compra", "firmo", "firmado", "firmada", "firmamos", "contrato", "constancia", "compraventa", "tiene", "hice", "hicimos", "cancelada", "completa", "lista", "arreglando", "arreglada", "arreglado", "arreglaron", "reparando", "reparada", "reparado", "terminando", "terminaron", "taller", "mecanica", "mecanico", "aun", "dile", "digale",
    "avisale", "avisele", "estan", "sigue", "revisando", "pintando", "fin",
];

/// Las palabras de un nombre.
fn partes(nombre: &str) -> Vec<String> {
    normalizar(nombre).split(|c: char| !c.is_alphanumeric()).filter(|p| p.len() > 1 && !COMUNES.contains(p) && !p.chars().all(|c| c.is_ascii_digit())).map(str::to_owned).collect()
}

/// Dice por sí solo de qué se trata, aunque no diga de quién. «Ya llegó» a secas no: puede ser cualquier cosa.
fn se_basta(o: &[Orden]) -> bool {
    o.iter().any(|x| matches!(x, Orden::Precio(_) | Orden::Papeles(_) | Orden::PagoPapeles | Orden::EntregoPapeles(_) | Orden::Contrato(_) | Orden::Arreglo(_) | Orden::Entregado)) || recibio(o)
}

fn recibio(o: &[Orden]) -> bool {
    o.iter().any(|x| matches!(x, Orden::Recibio(v) if !v.is_empty()))
}

/// De quién habla el dueño.
#[derive(Debug, PartialEq, Eq)]
enum De {
    Trato(i64),
    /// Todavía no hay trato con ese cliente: su conversación y su nombre.
    Cliente(i64, String),
    /// No está claro, y qué se le pregunta.
    Pregunta(String),
    /// No habla de ningún trato.
    Nadie,
}

/// `chats`: con quién se conversa y cómo se llama. Con dinero de por medio no se adivina: si hay dos que encajan, se le pregunta.
fn de_quien_habla(texto: &str, ordenes: &[Orden], citado: Option<i64>, abiertos: &[Trato], chats: &[(i64, String)], v: &[Vehiculo]) -> De {
    if let Some(id) = citado.filter(|id| abiertos.iter().any(|t| t.id == *id)) {
        return De::Trato(id);
    }
    let dice = partes(texto);
    let nombrados: Vec<i64> = catalogo::que_le_interesa(&[texto], None, v).iter().map(|x| x.0.id).collect();
    // Un trato por uno de los vehículos que nombra, o por cualquiera si no nombra ninguno.
    let del_vehiculo = |t: &&Trato| nombrados.is_empty() || t.vehiculo.is_some_and(|id| nombrados.contains(&id));
    let cuales = |v: &[&Trato]| {
        let lista: Vec<String> = v.iter().take(6).map(|t| format!("• {}, {}", de_quien(t), t.nombre)).collect();
        De::Pregunta(format!("De cuál me hablas?\n{}\n\nEscríbemelo otra vez con el nombre y el vehículo.", lista.join("\n")))
    };
    let mut todos: Vec<(i64, String)> = chats.iter().map(|c| (c.0, como_se_llama(&c.1))).collect();
    todos.extend(abiertos.iter().filter(|t| !chats.iter().any(|c| c.0 == t.conversacion)).map(|t| (t.conversacion, de_quien(t))));
    let puntos = |nombre: &str| {
        let suyo = partes(nombre);
        dice.iter().filter(|p| suyo.contains(p)).count()
    };
    let mejor = todos.iter().map(|c| puntos(&c.1)).max().unwrap_or(0);
    if mejor > 0 {
        let quienes: Vec<&(i64, String)> = todos.iter().filter(|c| puntos(&c.1) == mejor).collect();
        let suyos: Vec<&Trato> = abiertos.iter().filter(|t| quienes.iter().any(|q| q.0 == t.conversacion)).filter(del_vehiculo).collect();
        return match (&suyos[..], &quienes[..]) {
            ([uno], _) => De::Trato(uno.id),
            ([], [uno]) => De::Cliente(uno.0, uno.1.clone()),
            ([], varios) => {
                let lista: Vec<String> = varios.iter().take(6).map(|c| format!("• {}", c.1)).collect();
                De::Pregunta(format!("Con ese nombre tengo a:\n{}\n\nEscríbemelo otra vez con el apellido y el vehículo.", lista.join("\n")))
            }
            (varios, _) => cuales(varios),
        };
    }
    // Sin decir de quién: por el vehículo, o el único que haya.
    let de_uno_nuestro = |p: &String| v.iter().any(|x| partes(&x.nombre).contains(p)) || abiertos.iter().any(|t| partes(&t.nombre).contains(p));
    let otro = dice.iter().any(|p| !de_uno_nuestro(p));
    let suyos: Vec<&Trato> = abiertos.iter().filter(del_vehiculo).collect();
    match suyos[..] {
        _ if otro && recibio(ordenes) => De::Pregunta("No encuentro de quién me hablas. Escríbeme el nombre como sale en su chat, y el vehículo.".into()),
        _ if otro || (nombrados.is_empty() && !se_basta(ordenes)) => De::Nadie,
        [uno] => De::Trato(uno.id),
        [] => De::Nadie,
        ref varios => cuales(varios),
    }
}

/// En su chat también escribe como si fuera un cliente, para probar: «le deposito 200» no es una orden.
fn como_cliente(t: &str) -> bool {
    let t = format!(" {} ", normalizar(t));
    [" le deposito ", " te deposito ", " le transfiero ", " te transfiero ", " le abono ", " te abono ", " le doy ", " te doy ", " le pago ", " te pago ", " quiero ", " quisiera ", " me interesa ", " mi pago ", " mi comprobante ", " el mio "].iter().any(|x| t.contains(x))
}

/// Lo que dice en su chat es de un trato, y no de un cliente que pregunta.
pub(crate) async fn es_para_orbita(base: &PgPool, empresa: i64, textos: &[&str], v: &[Vehiculo]) -> sqlx::Result<bool> {
    let suyos: Vec<(&str, Vec<Orden>)> = textos.iter().filter(|t| !como_cliente(t)).map(|t| (*t, dice::ordenes(t))).filter(|x| !x.1.is_empty()).collect();
    if suyos.is_empty() {
        return Ok(false);
    }
    let (abiertos, chats) = (tratos::abiertos(base, empresa).await?, guardado::nombres_de_chats(base, empresa).await?);
    Ok(suyos.iter().any(|(t, o)| match de_quien_habla(t, o, None, &abiertos, &chats, v) {
        De::Nadie => false,
        De::Cliente(..) => puede_abrir(o),
        _ => true,
    }))
}

/// Con esto se abre un trato que no existía. «Cancela lo de Ana» sin trato no abre nada.
fn puede_abrir(o: &[Orden]) -> bool {
    o.iter().any(|x| matches!(x, Orden::Recibio(_) | Orden::Precio(_)))
}

/// Lo que dijo del dinero de un trato: lo aplica y devuelve lo que se le confirma. `None`: no habla de eso.
pub(crate) async fn orden(base: &PgPool, c: &Carpetas, n: &Negocio, d: &Dicho) -> sqlx::Result<Option<String>> {
    let (empresa, mut ordenes) = (d.empresa, dice::ordenes(&d.texto));
    // Citando el aviso basta con «sí, ya llegó» o «no sirve».
    let citado = match &d.cita {
        Some(a) => tratos::del_aviso(base, empresa, a).await?,
        None => None,
    };
    if ordenes.is_empty() && citado.is_some() {
        let t = format!(" {} ", orbita_intenciones::limpiar(&d.texto));
        if t.starts_with(" si ") || [" listo ", " ok ", " correcto ", " todo bien "].contains(&t.as_str()) {
            ordenes = vec![Orden::Recibio(vec![])];
        } else if t.starts_with(" no ") {
            ordenes = vec![Orden::NoSirve(None)];
        }
    }
    if ordenes.is_empty() || (citado.is_none() && como_cliente(&d.texto)) {
        return Ok(None);
    }
    let abiertos = tratos::abiertos(base, empresa).await?;
    let chats = guardado::nombres_de_chats(base, empresa).await?;
    let trato = match de_quien_habla(&d.texto, &ordenes, citado.map(|x| x.0), &abiertos, &chats, &n.vehiculos) {
        De::Trato(id) => abiertos.into_iter().find(|t| t.id == id),
        De::Cliente(conversacion, quien) if puede_abrir(&ordenes) => match abrir(base, n, d, conversacion, &quien).await? {
            Ok(t) => t,
            Err(m) => return Ok(Some(m)),
        },
        De::Pregunta(m) => return Ok(Some(m)),
        _ => None,
    };
    let Some(t) = trato else { return Ok(None) };
    // Si citó el aviso y no dijo cuánto, es el de ese comprobante, aunque haya más esperando.
    for o in &mut ordenes {
        if let (Some((_, Some(c))), Orden::Recibio(v)) = (citado, &mut *o)
            && v.is_empty()
        {
            v.push((c, None));
        }
        if let (Some((_, dice)), Orden::NoSirve(cuanto @ None)) = (citado, &mut *o) {
            *cuanto = dice;
        }
    }
    aplicar(base, c, n, d, &t, &ordenes).await.map(Some)
}

/// No había trato con ese cliente: lo abre el dueño, si se sabe por cuál vehículo.
async fn abrir(base: &PgPool, n: &Negocio, d: &Dicho, conversacion: i64, quien: &str) -> sqlx::Result<Result<Option<Trato>, String>> {
    let historia = guardado::historia(base, conversacion).await?;
    let vehiculo = match catalogo::que_le_interesa(&[d.texto.as_str()], None, &n.vehiculos)[..] {
        [(v, "nombrado")] => Some(v),
        // Del que se hablaba en ese chat, si no hay duda.
        [] => hilo::el_de_ahora(&historia, &n.vehiculos),
        _ => None,
    };
    let Some(v) = vehiculo else { return Ok(Err(format!("Por cuál vehículo es lo de {quien}? Escríbemelo otra vez con el modelo. Si no está en el catálogo, agrégalo primero."))) };
    let (precio, papeles_incluidos) = lo_acordado(&historia, v);
    let nuevo = Nuevo { vehiculo: Some(v.id), nombre: catalogo::corto(v), precio, papeles_incluidos, dijo: d.texto.chars().take(280).collect() };
    let Some(id) = tratos::abrir_del_dueno(base, d.empresa, conversacion, &nuevo).await? else {
        return Ok(Err(format!("{} ya está apartado para otro cliente. Si ese trato se cayó, dímelo primero.", natural::a_mano(&catalogo::hablado(v)))));
    };
    Ok(Ok(tratos::abiertos(base, d.empresa).await?.into_iter().find(|t| t.id == id)))
}

/// Hace lo que dijo, en orden, y le cuenta cómo quedó.
async fn aplicar(base: &PgPool, c: &Carpetas, n: &Negocio, d: &Dicho, t: &Trato, ordenes: &[Orden]) -> sqlx::Result<String> {
    let quien = de_quien(t);
    let mut ultimo = t.clone();
    let mut hechas: Vec<Orden> = vec![];
    for o in ordenes {
        let hecho = match o {
            Orden::Precio(p) => Hecho::Listo(tratos::acordar(base, t.id, Some(*p), None).await?, vec![]),
            Orden::Papeles(si) => Hecho::Listo(tratos::acordar(base, t.id, None, Some(*si)).await?, vec![]),
            Orden::PagoPapeles => {
                let valor = numero("papeles_valor", &n.frases).map(|v| v * 100);
                tratos::confirmar(base, t.id, &[Llego { centavos: dice::monto(&d.texto).or(valor), medio: None, papeles: true, foto: None }]).await?
            }
            Orden::Recibio(pagos) => {
                let mut v = vec![];
                for (centavos, medio) in pagos {
                    // La transferencia trae su comprobante aunque lo haya mandado hace días; el efectivo, ninguno.
                    let foto = if *medio == Some(Medio::Efectivo) { None } else { foto_de(base, c, t.conversacion, *centavos).await? };
                    v.push(Llego { centavos: Some(*centavos), medio: medio.map(Medio::texto), papeles: false, foto });
                }
                if v.is_empty() {
                    v.push(Llego::default());
                }
                tratos::confirmar(base, t.id, &v).await?
            }
            Orden::Arreglo(si) => {
                let x = tratos::en_arreglo(base, t.id, *si).await?;
                // Pidió que se lo diga, o ya está listo: al cliente se le prometió avisarle.
                if !*si || dice::pide_que_le_diga(&d.texto) {
                    decirle(base, n, d, &x, if *si { "trato_en_arreglo" } else { "trato_ya_listo" }).await?;
                }
                Hecho::Listo(x, vec![])
            }
            // Con todo pagado, el que se firma es el de la compra total.
            Orden::Contrato(cual) => Hecho::Listo(tratos::firmar(base, t.id, cual.unwrap_or(ultimo.saldo() == Some(0))).await?, vec![]),
            Orden::EntregoPapeles(como) => Hecho::Listo(tratos::anotar(base, t.id, &como.map_or_else(|| "Papeles entregados".to_owned(), |c| format!("Papeles entregados {c}"))).await?, vec![]),
            Orden::NoSirve(cuanto) => tratos::rechazar(base, t.id, *cuanto, &d.texto).await?,
            Orden::Entregado => tratos::entregar(base, t.id).await?,
            Orden::Cancela(m) => tratos::cancelar(base, t.id, m).await?,
        };
        let (x, fotos) = match hecho {
            Hecho::Listo(x, fotos) => (x, fotos),
            Hecho::No(m) if hechas.is_empty() => return Ok(format!("No lo cambié: {m}.")),
            Hecho::No(m) => return Ok(format!("{}\n\nEl resto no lo registré: {m}.", resumen(&ultimo, &quien, &hechas))),
        };
        // Al cliente se le dijo «lo reviso y te confirmo»: se le cumple, citando su comprobante.
        let clave = if matches!(o, Orden::NoSirve(_)) { "pago_rechazado" } else { "pago_confirmado" };
        for foto in fotos {
            avisarle(base, n, d.empresa, &x, clave, foto).await?;
        }
        ultimo = x;
        hechas.push(o.clone());
    }
    let como = resumen(&ultimo, &quien, &hechas);
    let Some(v) = t.vehiculo.and_then(|id| n.vehiculos.iter().find(|v| v.id == id)).filter(|_| !t.prueba) else { return Ok(como) };
    // Se cayó la venta: el vehículo vuelve a ofrecerse, aunque en el catálogo ya constara apartado o vendido.
    if matches!(ordenes, [Orden::Cancela(_)]) {
        return Ok(format!("{como}\n\n{}", crate::dueno::devuelto(base, c, d.empresa, v).await?));
    }
    // El dueño ya dio por recibido un pago, o lo entregó: tampoco se ofrece en AutoPublicador (dueño, 24-dic).
    let estado = match ultimo.estado.as_str() {
        "entregado" => "vendido",
        "cancelado" => return Ok(como),
        _ if ultimo.recibido > 0 => "reservado",
        _ => return Ok(como),
    };
    let alla = catalogo::sale_de_la_venta(base, c, d.empresa, v, estado, None).await?;
    Ok(format!("{como}{}", crate::dueno::como_quedo_alla(alla, estado)))
}

/// La foto del comprobante de esa transferencia, si la mandó antes de que se abriera el trato.
async fn foto_de(base: &PgPool, c: &Carpetas, conversacion: i64, centavos: i64) -> sqlx::Result<Option<i64>> {
    let Some(carpeta) = &c.archivos else { return Ok(None) };
    for (archivo, ruta) in tratos::sin_mirar(base, conversacion).await? {
        tratos::mirada(base, archivo, &letras(carpeta.join(ruta)).await).await?;
    }
    Ok(tratos::guardadas(base, conversacion).await?.into_iter().find(|i| i.letras.as_deref().and_then(leer).and_then(|x| x.centavos) == Some(centavos)).map(|i| i.mensaje))
}

/// Le escribe al cliente algo de su trato, una vez por cada orden del dueño.
async fn decirle(base: &PgPool, n: &Negocio, d: &Dicho, t: &Trato, clave: &str) -> sqlx::Result<()> {
    let historia = guardado::historia(base, t.conversacion).await?;
    let (como, _) = promesas::trato(&historia);
    let mut texto = frases::de(clave, &n.frases).split("\n---").next().unwrap_or_default().trim().replace("{trato}", como);
    if let Some(saldo) = t.saldo().filter(|x| *x > 0 && !t.en_arreglo) {
        texto = format!("{texto}\n\n{}", frases::de("pago_falta", &n.frases).trim().replace("{saldo}", &plata(saldo)));
    }
    if n.vehiculos.iter().any(|v| Some(v.id) == t.vehiculo && v.moto) {
        texto = crate::lo_suyo::en_femenino(&texto);
    }
    let texto = if trato::de_usted(&historia, trato::de_entrada(&n.frases)) { trato::usted(&texto) } else { texto };
    for (i, m) in texto.split("\n\n").flat_map(natural::en_mensajes).enumerate() {
        cerebro::mandar_una_vez(base, d.empresa, t.conversacion, &natural::a_mano(&m), &motor::externo(&format!("{clave}:{}:{}:{i}", d.empresa, d.mensaje))).await?;
    }
    Ok(())
}

async fn avisarle(base: &PgPool, n: &Negocio, empresa: i64, t: &Trato, clave: &str, foto: i64) -> sqlx::Result<()> {
    let historia = guardado::historia(base, t.conversacion).await?;
    let (como, _) = promesas::trato(&historia);
    let monto = tratos::de_esa_foto(base, foto).await?.map(plata).unwrap_or_default();
    let mut texto = frases::de(clave, &n.frases).split("\n---").next().unwrap_or_default().trim().replace("{trato}", como).replace("{monto}", &monto);
    if clave == "pago_confirmado"
        && let Some(saldo) = t.saldo().filter(|x| *x > 0)
    {
        texto = format!("{texto} {}", frases::de("pago_falta", &n.frases).trim().replace("{saldo}", &plata(saldo)));
    }
    if texto.trim().is_empty() {
        return Ok(());
    }
    let texto = if trato::de_usted(&historia, trato::de_entrada(&n.frases)) { trato::usted(&texto) } else { texto };
    cerebro::mandar_dato(base, empresa, t.conversacion, foto, &natural::a_mano(&natural::sin_punto(&texto)), &motor::externo(&format!("{clave}:{empresa}:{foto}"))).await.map(|_| ())
}

/// Cómo quedó, para el dueño.
fn resumen(t: &Trato, quien: &str, ordenes: &[Orden]) -> String {
    let empieza = match ordenes.last() {
        Some(Orden::Cancela(_)) => {
            let favor = if t.recibido > 0 { format!(" Tiene {} a favor: cuando elija otro, escríbeme cuánto y por cuál.", plata(t.recibido)) } else { String::new() };
            return format!("Listo, cancelé lo de {quien} por {}. Los comprobantes y el historial quedan guardados.{favor}", t.nombre);
        }
        Some(Orden::Entregado) => return format!("Listo, {} quedó entregado a {quien}, con todo pagado.", t.nombre),
        Some(Orden::Arreglo(true)) => {
            let (lo, listo) = if t.moto { ("la", "lista") } else { ("lo", "listo") };
            return format!("Listo, a {quien} le digo que todavía {lo} están arreglando. Cuando esté, escríbeme «ya está {listo} {} de {quien}» y yo se lo aviso.", if lo == "la" { "la moto" } else { "el carro" });
        }
        Some(Orden::Arreglo(false)) => return format!("Listo, ya le avisé a {quien} que está para entregar.{}", t.saldo().filter(|x| *x > 0).map(|x| format!(" Ojo: todavía debe {}.", plata(x))).unwrap_or_default()),
        Some(Orden::EntregoPapeles(como)) => format!("Listo, anoté que le diste los papeles{} a {quien}. Eso no cambia el precio.", como.map(|c| format!(" {c}")).unwrap_or_default()),
        Some(Orden::NoSirve(_)) => format!("Listo, ese comprobante de {quien} quedó como no válido y le pedí que lo mande otra vez."),
        _ => format!("Listo, {quien}, {}.", t.nombre),
    };
    let precio = match t.precio {
        Some(p) => format!("Precio {}{}. Lleva {}", plata(i64::from(p) * 100), if t.papeles_incluidos { " con papeles incluidos" } else { "" }, plata(t.recibido)),
        None => format!("Lleva {}", plata(t.recibido)),
    };
    let falta = match t.saldo() {
        None => ". No me has dicho en cuánto quedaron: escríbeme, por ejemplo, «quedó en 2500».".to_owned(),
        // La reserva se cambia por el contrato de la compra total, y se lo lleva ese rato con los papeles (dueño, 23-dic).
        Some(0) if t.papeles_listos() && t.contrato.as_deref() != Some("compra") => " y no debe nada. Fírmale el contrato de la compra total y se lo lleva con los papeles.".to_owned(),
        Some(0) if t.papeles_listos() => " y no debe nada: ya se lo puede llevar.".to_owned(),
        Some(0) => ": el vehículo está pagado y faltan los papeles.".to_owned(),
        Some(x) => format!(" y le faltan {}.", plata(x)),
    };
    let falta = match t.contrato.as_deref() {
        Some("reserva") if t.saldo() != Some(0) => format!("{falta} Tiene firmado el contrato de la reserva."),
        Some("compra") => format!("{falta} Tiene firmado el contrato de la compra total."),
        _ => falta,
    };
    let espera = if t.por_verificar > 0 { " Todavía hay un comprobante por verificar." } else { "" };
    format!("{empieza} {precio}{falta}{espera}")
}

// ───────────── La pantalla ─────────────

fn estado_dicho(e: &str) -> &'static str {
    match e {
        "consulta" => "Preguntaba",
        "reserva_pedida" => "Espera el comprobante",
        "por_verificar" => "Por verificar",
        "pagado" => "Pago recibido",
        "saldo_pendiente" => "Debe un saldo",
        "papeles_pendientes" => "Faltan los papeles",
        "papeles_pagados" => "Todo pagado",
        "entregado" => "Entregado",
        _ => "Cancelado",
    }
}

/// Una línea para el vehículo: con quién, en qué va y cuánto falta.
pub(crate) fn en_una_linea(t: &Trato) -> String {
    let saldo = match t.saldo() {
        Some(0) => "sin saldo".to_owned(),
        Some(x) => format!("faltan {}", plata(x)),
        None => "falta decir en cuánto quedaron".to_owned(),
    };
    let lleva = if t.recibido > 0 { format!("lleva {}, ", plata(t.recibido)) } else { String::new() };
    format!("{} · {} · {lleva}{saldo}", de_quien(t), estado_dicho(&t.estado))
}

/// Los tratos en pie, primero los que esperan que el dueño verifique, cada uno con todo lo que le pasó.
pub(crate) async fn ver(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    motor::dueno(&yo)?;
    let v = tratos::abiertos(&e.0.base, yo.persona.empresa).await?;
    let pasos = tratos::historial(&e.0.base, &v.iter().map(|t| t.id).collect::<Vec<_>>()).await?;
    let quien = |q: &str| match q {
        "dueno" => "Tú",
        "cliente" => "El cliente",
        _ => "Órbita",
    };
    let paso = |m: &tratos::Movimiento| {
        json!({ "dicho": estado_dicho(&m.estado), "centavos": m.centavos, "quien": quien(&m.quien), "medio": m.medio, "nota": m.nota, "fecha": m.fecha, "comprobante": m.comprobante })
    };
    let uno = |t: &Trato| {
        json!({
            "id": t.id, "conversacion": t.conversacion, "cliente": de_quien(t), "vehiculo": t.nombre, "estado": t.estado, "dicho": estado_dicho(&t.estado),
            "precio": t.precio, "recibido": t.recibido, "enRevision": t.en_revision, "porVerificar": t.por_verificar, "saldo": t.saldo(), "prueba": t.prueba,
            "contrato": t.contrato, "enArreglo": t.en_arreglo, "papelesIncluidos": t.papeles_incluidos, "papelesPagados": t.papeles_pagados, "movido": t.movido,
            "historial": pasos.iter().filter(|m| m.trato == t.id).map(paso).collect::<Vec<_>>(),
        })
    };
    Ok(Json(json!(v.iter().map(uno).collect::<Vec<_>>())))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn t(id: i64, cliente: &str, nombre: &str, vehiculo: i64) -> Trato {
        Trato { id, conversacion: id * 10, cliente: Some(cliente.into()), nombre: nombre.into(), vehiculo: Some(vehiculo), ..Default::default() }
    }

    #[test]
    fn sabe_de_quien_habla_el_dueno_y_si_no_pregunta() {
        let v = |id, nombre: &str| Vehiculo { id, nombre: nombre.into(), estado: "disponible".into(), ..Default::default() };
        let patio = [v(1, "Marca Cometa"), v(2, "Marca Faro"), v(3, "Marca Lucero")];
        let abiertos = [t(1, "Ana Prueba", "Marca Cometa", 1), t(2, "Ana Ejemplo", "Marca Faro", 2), t(3, "Beto Modelo", "Marca Lucero", 3)];
        let chats: Vec<(i64, String)> = [(10, "Ana Prueba"), (20, "Ana Ejemplo"), (30, "Beto Modelo"), (40, "Beto Segundo"), (50, "Carla Nueva")].iter().map(|c| (c.0, c.1.to_owned())).collect();
        let de = |x: &str, a: &[Trato]| de_quien_habla(x, &dice::ordenes(x), None, a, &chats, &patio);
        let pregunta = |x: &str, a: &[Trato], con: &str| assert!(matches!(de(x, a), De::Pregunta(m) if m.contains(con)), "{x}: {:?}", de(x, a));
        assert_eq!(de("Beto Modelo depositó los 200", &abiertos), De::Trato(3));
        assert_eq!(de("Beto depositó los 200", &abiertos), De::Trato(3), "de los dos Beto, el que está pagando");
        assert_eq!(de("Beto Segundo depositó 200 por el faro", &abiertos), De::Cliente(40, "Beto Segundo".into()), "no se le anota al otro Beto");
        pregunta("Ana depositó 200", &abiertos, "• Ana Prueba, Marca Cometa\n• Ana Ejemplo, Marca Faro");
        assert_eq!((de("Ana Ejemplo depositó 200", &abiertos), de("Ana depositó los 200 del faro", &abiertos)), (De::Trato(2), De::Trato(2)));
        assert_eq!(de("ya me llegó lo del lucero", &abiertos), De::Trato(3));
        assert_eq!(de("Carla dio 500 por el cometa", &abiertos), De::Cliente(50, "Carla Nueva".into()));
        pregunta("Zoila depositó 200", &abiertos[..1], "No encuentro de quién");
        pregunta("zoila depositó 200", &abiertos[..1], "No encuentro de quién");
        assert_eq!(de_quien_habla("sí llegó", &[], Some(2), &abiertos, &chats, &patio), De::Trato(2), "citó el aviso");
        // Sin decir de quién: el único que haya. Con varios se pregunta, y «ya llegó» a secas no es de nadie.
        assert_eq!((de("quedó en 2500", &abiertos[..1]), de("ya me llegó", &abiertos[..1])), (De::Trato(1), De::Nadie));
        assert_eq!(de("dio 300 en transferencia y 400 en efectivo", &abiertos[..1]), De::Trato(1));
        pregunta("quedó en 2500", &abiertos, "De cuál me hablas");
        assert!(como_cliente("le deposito 200") && !como_cliente("Ana depositó 200"));
    }

    #[test]
    fn la_reserva_es_un_porcentaje_con_minimo_y_tope() {
        let f: Vec<(String, String)> = [("reserva_porcentaje", "10"), ("reserva_minimo", "100"), ("reserva_tope", "300")].iter().map(|(a, b)| ((*a).into(), (*b).into())).collect();
        assert_eq!([reserva(Some(2_790), &f), reserva(Some(800), &f), reserva(Some(9_900), &f)], [Some(27_900), Some(10_000), Some(30_000)]);
        assert_eq!((reserva(Some(2_790), &[]), reserva(None, &f)), (None, None), "si falta el dato, no se inventa");
    }

    #[test]
    fn dice_en_que_quedo_un_trato() {
        let x = Trato { estado: "saldo_pendiente".into(), precio: Some(1100), papeles_incluidos: true, recibido: 70_000, ..t(1, "Ana Prueba", "Marca Cometa", 1) };
        assert_eq!(en_una_linea(&x), "Ana Prueba · Debe un saldo · lleva $700, faltan $400");
        assert_eq!(resumen(&x, "Ana Prueba", &[Orden::Recibio(vec![])]), "Listo, Ana Prueba, Marca Cometa. Precio $1.100 con papeles incluidos. Lleva $700 y le faltan $400.");
        assert!(resumen(&Trato { precio: None, ..x.clone() }, "Ana", &[]).contains("No me has dicho en cuánto quedaron"));
        let pagado = Trato { recibido: 110_000, contrato: Some("reserva".into()), ..x.clone() };
        assert!(resumen(&pagado, "Ana", &[]).ends_with("Lleva $1.100 y no debe nada. Fírmale el contrato de la compra total y se lo lleva con los papeles."));
        assert!(resumen(&Trato { contrato: Some("compra".into()), ..pagado }, "Ana", &[]).ends_with("y no debe nada: ya se lo puede llevar. Tiene firmado el contrato de la compra total."));
        assert!(resumen(&Trato { contrato: Some("reserva".into()), ..x.clone() }, "Ana", &[]).ends_with("le faltan $400. Tiene firmado el contrato de la reserva."));
        assert!(resumen(&x, "Ana", &[Orden::Cancela("se cayó".into())]).contains("Tiene $700 a favor"));
    }
}
