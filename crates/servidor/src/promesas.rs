//! Una persona le escribió al cliente, anunció algo («le ayudo con la información de los carritos y la ubicación») y se le pasó
//! mandarlo. Órbita termina lo que quedó a medias, con el mismo trato y en mensajes cortos: al minuto si dijo «ya le paso», a los tres si
//! solo lo anunció, y a los dos si se presentó a un contacto nuevo y no siguió. Si no se anunció nada concreto, no se mete.

use std::sync::LazyLock;

use orbita_datos::catalogo::Vehiculo;
use orbita_datos::citas;
use orbita_datos::flujos::{self, Linea};
use orbita_datos::sqlx::{self, PgPool};
use orbita_intenciones::normalizar;
use orbita_intenciones as regex_de_orbita;

use crate::{Carpetas, catalogo, recomendar};
use crate::flujos::{self as motor, Adjunto, Contestacion, Situacion, frase};

/// Lo que se anunció y no se ha mandado.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Promesa {
    vehiculos: bool,
    ubicacion: bool,
    /// Las fotos y los datos de esos.
    de: Vec<i64>,
    /// Los que sean así: «unas camionetas doble cabina». Lo que dijo, para buscarlos.
    asi: Option<String>,
    /// Cuánto se le espera, en segundos, por si lo está mandando.
    espera: i64,
}

impl Promesa {
    fn nada(&self) -> bool {
        !self.vehiculos && !self.ubicacion && self.de.is_empty() && self.asi.is_none()
    }
}

/// «Ya le paso», «le voy a enviar», «ahí le estoy mandando»: lo hará ahora. «Le mandé» ya pasó, y «¿le paso las fotos?» es una pregunta.
static AHORA: LazyLock<regex_de_orbita::Regex> = LazyLock::new(|| {
    regex_de_orbita::patron(
        r"\b(le|les|te|se l[oa]s?) (voy a |estoy |estare |vamos a |puedo )?(estar )?(paso|pasar|pasando|mando|mandar|mandando|envio|enviar|enviando|comparto|compartir|compartiendo|muestro|mostrar|adjunto|hago llegar)\b|\b(voy a |estoy )?(pasar|mandar|enviar|compartir|mostrar|pasando|mandando|enviando|compartiendo)(le|les|te|sel[oa]s?)\b",
    )
});

/// `historia` va del más nuevo al más viejo.
fn pendiente(historia: &[Linea], vehiculos: &[Vehiculo]) -> Promesa {
    const ANUNCIA: [&str; 14] = [
        "me facilitaron su", "me facilitaron tu", "me pasaron su", "me pasaron tu", "me dieron su", "me dieron tu", "para ayudar", "para pasar", "para enviar", "para mostrar", "le ayudo con", "te ayudo con", "ya le ayudo", "ya te ayudo",
    ];
    let mio: Vec<&Linea> = historia.iter().take_while(|l| l.propio).collect();
    // Oración por oración: en un audio largo solo una trae la promesa.
    let mut p = Promesa { espera: i64::MAX, ..Default::default() };
    for (n, l) in mio.iter().enumerate() {
        let Some(t) = l.texto.as_deref() else { continue };
        let despues = &mio[..n];
        let mando = |tipo: &str| despues.iter().any(|x| x.tipo == tipo);
        for o in crate::natural::oraciones(t).iter().filter(|o| !o.ends_with('?')) {
            let o = normalizar(o);
            let ya = AHORA.is_match(&o) && ![" no le ", " no te ", " si gusta ", " si quiere ", " si desea "].iter().any(|x| format!(" {o} ").contains(x));
            if !ya && !ANUNCIA.iter().any(|a| o.contains(a)) {
                continue;
            }
            let habla = |v: &[&str]| v.iter().any(|x| o.contains(x));
            let espera = if ya { 12 } else { 180 };
            if habla(&["ubicacion", "direccion del", "la direccion", "como llegar", "el mapa"]) && !mando("ubicacion") {
                (p.ubicacion, p.espera) = (true, p.espera.min(espera));
            }
            if mando("imagen") || mando("documento") || mando("video") {
                continue;
            }
            // Un video lo graba una persona: no se cumple con las fotos ni con la lista de los demás (24-dic: a quien esperaba el de un carro se
            // le mandaron todos).
            if habla(&["video", "videit"]) && !habla(&["foto", "ficha", "datos", "informacion"]) {
                continue;
            }
            let todos = habla(&["catalogo", "informacion de los carr", "informacion de los veh", "informacion de los aut", "los carritos", "los vehiculos", "los carros", "los autos", "mis carr", "los modelos", "lo que tengo", "todas las fotos", "opciones"]);
            let suyo = habla(&["foto", "informacion", "la info", "ficha", "detalles", "datos", "caracteristicas", "todo lo del", "todo lo de la"]);
            let nombrados: Vec<i64> = catalogo::que_le_interesa(&[&o], None, vehiculos).into_iter().map(|x| x.0).filter(|v| v.estado == "disponible").take(3).map(|v| v.id).collect();
            if !nombrados.is_empty() {
                (p.de, p.espera) = (nombrados, p.espera.min(espera));
            } else if todos {
                (p.vehiculos, p.espera) = (true, p.espera.min(espera));
            } else if ya && recomendar::pide_uno_asi(&[&o]) {
                (p.asi, p.espera) = (Some(o.clone()), p.espera.min(espera));
            } else if ya && suyo {
                // «Le paso las fotos»: del que se venía hablando; si no se sabe cuál, de todos.
                match crate::hilo::el_de_ahora(&historia[mio.len()..], vehiculos).filter(|v| v.estado == "disponible") {
                    Some(v) => p.de = vec![v.id],
                    None => p.vehiculos = true,
                }
                p.espera = p.espera.min(espera);
            }
        }
    }
    if p.nada() { Promesa::default() } else { p }
}

/// Cómo le decía, para seguir igual: «mi estimada», «amigo». Y si le hablaba de usted.
pub(crate) fn trato(historia: &[Linea]) -> (&'static str, bool) {
    let t: String = historia.iter().filter(|l| l.propio).take(12).filter_map(|l| l.texto.as_deref()).map(|t| format!(" {} ", normalizar(t))).collect();
    let como = [("estimada", " mi estimada"), ("estimado", " mi estimado"), ("caballero", " caballero"), ("amigo", " amigo"), ("amiga", " amiga")].iter().find(|(p, _)| t.contains(p)).map_or("", |x| x.1);
    let usted = [" usted", "ayudarle", "cuenteme", " le ", " su ", "digame", "enviarle", "pasarle"].iter().any(|x| t.contains(x));
    (como, usted)
}

/// A un contacto nuevo le escribió «Cómo está, le saluda…» y nada más: sigue enseñarle los vehículos.
fn solo_se_presento(historia: &[Linea], asesor: &str) -> bool {
    let t: Vec<&str> = historia.iter().filter_map(|l| l.texto.as_deref()).collect();
    historia.len() <= 4
        && historia.iter().all(|l| l.propio && l.tipo == "texto")
        && !asesor.is_empty()
        && t.iter().any(|x| x.contains(asesor))
        && !t.iter().any(|x| x.contains('?') || ["llamada", "cuenteme", "cuentame"].iter().any(|y| normalizar(x).contains(y)))
}

/// «Le atendí hoy en el patio», «me visitó en el patio»: ya se conocen en persona.
pub(crate) fn en_el_patio(t: &str) -> bool {
    const VERBOS: [&str; 12] = ["atendi", "atendimos", "salude", "saludamos", "visito", "visitaron", "vino", "vinieron", "estuvo", "conoci", "conocimos", "vimos"];
    let t = normalizar(t);
    let p: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|x| !x.is_empty()).collect();
    let Some(patio) = p.iter().position(|x| *x == "patio") else { return false };
    p[patio.saturating_sub(6)..patio].iter().any(|x| VERBOS.contains(x)) || p[patio..].iter().take(5).any(|x| matches!(*x, "atendi" | "atendimos"))
}

/// Cómo nombró la persona a ese vehículo («la GMC»), para decirlo igual.
fn como_lo_dijo(historia: &[Linea], v: &Vehiculo) -> String {
    let nombre: Vec<String> = normalizar(&v.nombre).split_whitespace().map(str::to_owned).collect();
    let dicho = historia.iter().filter(|l| l.propio).filter_map(|l| l.texto.as_deref()).find_map(|t| {
        let p: Vec<&str> = t.split_whitespace().map(|x| x.trim_matches(|c: char| !c.is_alphanumeric())).collect();
        p.windows(2).find(|w| matches!(normalizar(w[0]).as_str(), "la" | "el") && w[1].chars().count() > 2 && nombre.contains(&normalizar(w[1]))).map(|w| format!("{} {}", w[0].to_lowercase(), w[1]))
    });
    dicho.unwrap_or_else(|| catalogo::hablado(v))
}

/// A quien atendió en persona no se le presenta el negocio ni se le manda el catálogo: solo lo del vehículo que le interesó.
fn tras_el_patio(s: &Situacion) -> (Option<i64>, Option<Contestacion>) {
    let mios: Vec<&str> = s.historia.iter().filter(|l| l.propio).take(6).filter_map(|l| l.texto.as_deref()).collect();
    let hablados = catalogo::que_le_interesa(&mios, None, s.vehiculos);
    let uno = match hablados[..] {
        [(v, ..)] => Some(v),
        _ => None,
    };
    let (como, _) = trato(s.historia);
    let ya_dicho = mios.iter().any(|t| en_el_patio(t));
    let texto = match uno {
        Some(v) => {
            let eso = format!("de {}", como_lo_dijo(s.historia, v)).replace("de el ", "del ");
            frase(if ya_dicho { "patio_info" } else { "patio_saludo_info" }, s, &[("{trato}", como), ("{de_eso}", &eso)])
        }
        None => frase(if ya_dicho { "patio_cual" } else { "patio_saludo" }, s, &[("{trato}", como)]),
    };
    let c = texto.map(|(texto, gancho)| Contestacion { texto, gancho, adjunto: uno.map(|v| Adjunto::Vehiculo(v.id)), etapa: Some("negociando"), ..Default::default() });
    (uno.map(|v| v.id), c)
}

/// Habló con el cliente por llamada, o le escribió primero, y le nombró uno de los que hay: «sobre el Lada… le ofrezco los 3.200». De ese no se le ha mandado nada, y sin
/// verlo no va a venir. Órbita sigue: la información, el precio que le dijo la persona y el día (dueño, 25-dic). Si preguntaba por el del cliente, no es uno nuestro.
fn hablo_de_uno<'a>(s: &Situacion<'a>) -> Option<&'a Vehiculo> {
    static DEL_CLIENTE: LazyLock<regex_de_orbita::Regex> = LazyLock::new(|| {
        regex_de_orbita::patron(r"\b(su|tu|el suyo|la suya|el tuyo|la tuya) (carr\w*|aut[oi]\w*|mot[oi]\w*|camionet\w*|vehiculo\w*)\b|\b(aun|todavia) (l[oa] )?(tiene|tienes|vende|vendes)\b|\b(el|la) (suy|tuy)[oa]\b|\bparte de pago\b|\b(se|me|te|le) l[oa] compr\w+")
    });
    static HABLARON: LazyLock<regex_de_orbita::Regex> = LazyLock::new(|| {
        regex_de_orbita::patron(r"\b(llamada|llamo|llamaste|me llamo|le llame|te llame|conversamos|hablamos|(como|lo que) (ya )?(le|te) (dije|decia|comente|explique|indique))\b")
    });
    let mio: Vec<&Linea> = s.historia.iter().take_while(|l| l.propio).collect();
    if !s.tratos.is_empty() || mio.iter().any(|l| matches!(l.tipo.as_str(), "imagen" | "documento" | "video")) {
        return None;
    }
    let textos: Vec<&str> = mio.iter().filter_map(|l| l.texto.as_deref()).collect();
    if textos.iter().map(|t| normalizar(t)).any(|t| DEL_CLIENTE.is_match(&t) || crate::lo_suyo::lo_nombra(&t) || lo_vendio(&t)) {
        return None;
    }
    let mut ids: Vec<i64> = vec![];
    for o in textos.iter().flat_map(|t| crate::natural::oraciones(t)) {
        let de: Vec<i64> = catalogo::que_le_interesa(&[&o], None, s.vehiculos).into_iter().map(|x| x.0.id).collect();
        // «¿Tiene un Lada?» pregunta: no le está hablando del nuestro.
        if o.ends_with('?') && !de.is_empty() {
            return None;
        }
        ids.extend(de);
    }
    ids.sort_unstable();
    ids.dedup();
    let [id] = ids[..] else { return None };
    let v = s.vehiculos.iter().find(|v| v.id == id && v.estado == "disponible" && (v.tarjeta.is_some() || !v.fotos.is_empty()))?;
    let escribio = s.historia.iter().any(|l| !l.propio && l.texto.as_deref() != Some(orbita_datos::mensajes::LLAMADA_PERDIDA));
    let sigue = !escribio || v.dejado_por_persona || textos.iter().any(|t| HABLARON.is_match(&normalizar(t)));
    // Lo que se le enseñó antes, no lo que se le acaba de escribir: ahí es donde lo nombra.
    let antes = Situacion { historia: &s.historia[mio.len()..], ..*s };
    (sigue && !motor::ya_lo_vio(&antes, v)).then_some(v)
}

fn completar(s: &Situacion, asesor: &str, edad: i64) -> Option<Contestacion> {
    let mut p = pendiente(s.historia, s.vehiculos);
    if p.nada()
        && let Some(v) = hablo_de_uno(s)
    {
        // Puede seguir en la llamada, o estar buscando las fotos.
        p = Promesa { de: vec![v.id], espera: 180, ..Default::default() };
    }
    if p.nada() && solo_se_presento(s.historia, asesor) {
        p = Promesa { vehiculos: true, espera: 120, ..Default::default() };
    }
    if p.nada() || edad < p.espera {
        return None;
    }
    let (como, usted) = trato(s.historia);
    let (dia, _) = motor::proximos_dias(s);
    let datos = [("{trato}", como), ("{dia}", dia.as_str())];
    let dice = |clave: &str| frase(clave, s, &datos).map(|x| x.0);
    // Con quien ya se conversó no hace falta presentarse, aunque el nombre no haya salido.
    let conocido = s.historia.iter().any(|l| l.propio && l.texto.as_deref().is_some_and(|t| t.contains(asesor))) || crate::sabido::ya_conversaron(s.historia);
    let mios: Vec<&str> = s.historia.iter().take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).collect();
    // Si en lo mismo que dijo ya preguntó o invitó, no hace falta cerrar otra vez.
    let ya_cerro = mios.iter().any(|t| t.contains('?')) || crate::negociar::se_le_invito(s);
    let mut partes: Vec<String> = vec![];
    // Dijo de cuál: van sus fotos con precio y su ficha, sin presentarse ni anunciarlo otra vez (dueño, 22-dic).
    let mut adjunto = match p.de[..] {
        [] => None,
        [uno] => {
            // Lo que cuesta y sus datos van de pie de la primera foto; si no hay fotos, escritos.
            partes.extend(s.vehiculos.iter().find(|v| v.id == uno).map(catalogo::ficha));
            Some(Adjunto::Vehiculo(uno))
        }
        _ => Some(Adjunto::Fotos(p.de.clone())),
    };
    if adjunto.is_none()
        && let Some(asi) = &p.asi
    {
        let linea = Linea { texto: Some(format!("busco {asi}")), propio: false, tipo: "texto".into(), fecha: s.ahora };
        match recomendar::ofrecer(&recomendar::gusto(&[linea]), s.vehiculos, &[]) {
            Some(o) if !o.opciones.is_empty() => adjunto = Some(Adjunto::Opciones(o.opciones)),
            _ => p.vehiculos = true,
        }
    }
    // Ya lo vio todo: de «ahí van los carritos» quedan solo los que llegaron después (regla principal del dueño, 24-dic).
    if adjunto.is_none() && p.vehiculos && s.visto.is_some() && !crate::sabido::lo_pide(s) {
        p.vehiculos = false;
        adjunto = Some(crate::sabido::nuevos(s)).filter(|v| !v.is_empty()).map(Adjunto::Opciones);
        if adjunto.is_none() && p.nada() {
            return None;
        }
    }
    let de_esos = adjunto.is_some();
    if !conocido && !de_esos {
        partes.extend(dice("relevo_quien"));
    }
    if p.ubicacion
        && let Some(d) = dice("direccion")
    {
        partes.extend(dice("relevo_ubicacion").map(|t| t.trim_end_matches(':').to_owned()));
        partes.push(d);
    }
    if p.vehiculos && !de_esos {
        // «Y estos son…» solo si antes se dijo algo.
        let t = dice("relevo_vehiculos")?;
        partes.push(if partes.is_empty() { t.trim_start_matches("Y ").to_owned() } else { t });
        adjunto = Some(if motor::toca_fotos(s) || s.catalogo_dado { Adjunto::Todas } else { Adjunto::Catalogo });
    }
    // Le dijo en cuánto se lo deja: se le repite ese precio, no el publicado, y se le pregunta el día.
    let dejado = match p.de[..] {
        [uno] => s.vehiculos.iter().find(|v| v.id == uno && v.dejado_por_persona).and_then(|v| v.dejado),
        _ => None,
    };
    if let Some(d) = dejado {
        let (monto, hoy) = (catalogo::miles(d), s.ajustes.local(s.ahora).0);
        let dia = s.cita.map(|(para, _)| orbita_intenciones::cuando::decir_dia(s.ajustes.local(para).0, hoy));
        partes.extend(frase(if dia.is_some() { "te_lo_deje_con_cita" } else { "te_lo_deje" }, s, &[("{trato}", como), ("{monto}", &monto), ("{dia}", dia.as_deref().unwrap_or(""))]).map(|x| x.0));
    } else if !ya_cerro {
        partes.extend(dice(if de_esos { "relevo_de_uno" } else if usted { "relevo_cierre_usted" } else { "relevo_cierre_tu" }));
    }
    // Quién escribe va pegado a lo primero útil, no solo (guía del live, 24-dic).
    if partes.len() > 1 && !conocido && !de_esos {
        let quien = partes.remove(0);
        partes[0] = format!("{quien} {}", partes[0]);
    }
    Some(crate::sabido::revisar(Contestacion { texto: partes.join("\n\n"), adjunto, gancho: Some("relevo".into()), ..Default::default() }, s))
}

/// «Recién la vendí», «ya se vendió», «ya me la reservaron»: lo dice el dueño de uno suyo. Texto normalizado.
pub(crate) fn lo_vendio(t: &str) -> bool {
    static VENDIDO: LazyLock<regex_de_orbita::Regex> = LazyLock::new(|| {
        regex_de_orbita::patron(
            r"\b((recien|ya|ayer|hoy|justo|justamente|acabo de|acabamos de) (se )?(me )?(l[oa]s? )?(vendi|vendio|vendimos|vender|compraron|llevaron|reservaron|separaron)|(recien|ya|hoy|ayer) (me )?l[oa] (vendi|vendimos|compraron|llevaron|reservaron|separaron)|(ya )?(esta|quedo) (vendid|reservad|separad)[oa]|se (me )?(vendio|fue) (ayer|hoy|recien|esta manana|esta tarde))\b",
        )
    });
    VENDIDO.is_match(t)
}

/// Lee lo que el dueño escribe o dice en los chats y aprende: qué se vendió, y qué quedó en avisar.
pub async fn escuchar(base: &PgPool) -> sqlx::Result<()> {
    for d in flujos::dichos_del_negocio(base).await? {
        let n = motor::negocio(base, d.empresa).await?;
        let historia = flujos::historia(base, d.conversacion).await?;
        // Lo que se habló hasta ese momento, contando lo que él mismo dijo.
        let hasta = historia.iter().position(|l| l.propio && l.texto.as_deref() == Some(d.texto.as_str())).map_or(0, |i| i + 1);
        let antes = &historia[hasta.min(historia.len())..];
        let vendidas: Vec<String> = crate::natural::oraciones(&d.texto).into_iter().filter(|o| !o.ends_with('?') && lo_vendio(&normalizar(o))).collect();
        if !vendidas.is_empty() {
            // El que nombra en lo que dijo o, si no, el único del que se hablaba.
            let dicho: Vec<&str> = vendidas.iter().map(String::as_str).chain([d.texto.as_str()]).collect();
            let suyo = match catalogo::que_le_interesa(&dicho, None, &n.vehiculos)[..] {
                [(v, "nombrado")] => Some(v),
                _ => crate::hilo::el_de_ahora(antes, &n.vehiculos),
            };
            if let Some(v) = suyo.filter(|v| v.estado == "disponible")
                && orbita_datos::catalogo::dicho_vendido(base, d.empresa, v.id, true).await?
            {
                let donde = if v.externo.is_some() { ". Márcalo también en AutoPublicador" } else { "" };
                let texto = format!("Dijiste que {} ya se vendió: no lo ofrezco más{donde}", catalogo::hablado(v));
                orbita_datos::avisos::avisar(base, d.empresa, d.conversacion, d.mensaje, 2, &texto).await?;
            }
        }
        crate::dias::dicho_a_un_cliente(base, &n, &d).await?;
        // «Apenas me llegue uno le aviso»: se guarda qué buscaba.
        let t = normalizar(&d.texto);
        if ["me llegue", "me traen", "tenga uno", "tenga otr", "me llega un", "consiga"].iter().any(|x| t.contains(x)) && ["aviso", "avisare", "escribo", "comunico", "no me queda", "no tengo"].iter().any(|x| t.contains(x)) {
            let e = motor::escena(base, &n, d.conversacion, true).await?;
            let s = n.situacion(&e, false, 0);
            let suyos: Vec<&str> = e.historia.iter().filter(|l| !l.propio).take(4).filter_map(|l| l.texto.as_deref()).collect();
            if let Some(que) = crate::pedidos::que_busca(&s, &suyos.iter().rev().copied().collect::<Vec<_>>()) {
                orbita_datos::pedidos::recordar(base, d.empresa, d.conversacion, d.mensaje, &que).await?;
            }
        }
        flujos::dicho_leido(base, d.mensaje).await?;
    }
    Ok(())
}

pub async fn ronda(base: &PgPool, c: &Carpetas) -> sqlx::Result<()> {
    for caso in flujos::a_medias(base).await? {
        let n = motor::negocio(base, caso.empresa_id).await?;
        // Lo que se acaba de prometer se cumple a la hora que sea; lo de hace rato espera a que sea hora de escribir.
        if caso.edad > 30 * 60 && !n.ajustes.con_iniciativa(motor::ahora()) {
            continue;
        }
        let e = motor::escena(base, &n, caso.conversacion_id, true).await?;
        let (_, asesor) = flujos::quienes(base, caso.empresa_id).await?;
        let s = n.situacion(&e, false, caso.mensaje_id.unsigned_abs() as usize);
        let recien = citas::recien_atendido(base, caso.conversacion_id).await?;
        let lo_escribio = s.historia.iter().take_while(|l| l.propio).filter_map(|l| l.texto.as_deref()).any(en_el_patio);
        let d = if recien || lo_escribio {
            let (vehiculo, d) = tras_el_patio(&s);
            // Con el botón ya quedó la visita; falta decir por cuál vino.
            if !recien || vehiculo.is_some() {
                citas::en_el_patio(base, None, caso.empresa_id, caso.conversacion_id, vehiculo).await?;
            }
            d
        } else {
            completar(&s, &asesor, caso.edad)
        };
        let Some(d) = d else { continue };
        let (decision, piezas) = motor::armar(base, c, &n, caso.empresa_id, caso.conversacion_id, &e, d, true).await?;
        let ids: Vec<String> = (0..piezas.len()).map(|i| motor::externo(&format!("relevo:{}:{}:{i}", caso.empresa_id, caso.mensaje_id))).collect();
        flujos::decidir(base, &caso, &decision, &ids, &piezas).await?;
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn l(propio: bool, tipo: &str, t: &str) -> Linea {
        Linea { propio, tipo: tipo.into(), texto: (!t.is_empty()).then(|| t.to_owned()), fecha: 0 }
    }

    #[test]
    fn a_quien_se_atendio_en_el_patio_se_le_habla_distinto() {
        for t in ["Le atendí hoy en el patio", "me visitó hoy en el patio", "Le saludé hoy en el patio", "Un gusto, estuvo en el patio"] {
            assert!(en_el_patio(t), "{t}");
        }
        for t in ["Le saluda Ana del patio", "Venga al patio y le atiendo", "Tengo los papeles en el patio"] {
            assert!(!en_el_patio(t), "{t}");
        }
        let v = Vehiculo { nombre: "GMC Safari M15".into(), anio: Some(1990), ..Default::default() };
        assert_eq!(como_lo_dijo(&[l(true, "texto", "Ahí me avisa cuando venga para la GMC")], &v), "la GMC");
        assert_eq!(como_lo_dijo(&[], &v), catalogo::hablado(&v));
    }

    fn patio() -> Vec<Vehiculo> {
        let v = |id, nombre: &str, anio, estado: &str| Vehiculo { id, nombre: nombre.into(), anio: Some(anio), precio: Some(9000), estado: estado.into(), ..Default::default() };
        vec![v(1, "Chevrolet LUV D-max V6 CD", 2009, "disponible"), v(2, "Lada 21214", 2001, "disponible"), v(3, "Suzuki Forsa", 1991, "vendido")]
    }

    /// «Mi nombre es…» va pegado a lo primero útil y una sola vez: a uno le salió después de un día conversando (24-dic).
    #[test]
    fn se_presenta_al_principio_y_no_a_media_conversacion() {
        let v = patio();
        let h = [l(true, "texto", "Ya le envío los carritos que tengo"), l(false, "texto", "hola, info")];
        let a = orbita_datos::flujos::Ajustes::default();
        let de = |h: &[Linea]| {
            let s = Situacion { historia: h, primero: false, abierto: true, ajustes: &a, reglas: &[], respuestas: &[], vehiculos: &v, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: 0, frases: &[], ganchos: &motor::SIN_GANCHOS, interes: 0, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] };
            completar(&s, "Ana Pérez", 600).map(|c| c.texto).unwrap_or_default()
        };
        let t = de(&h);
        assert!(t.starts_with("Mi nombre es {asesor}, soy de {negocio}. ") && !t.starts_with("Mi nombre es {asesor}, soy de {negocio}.\n"), "{t}");
        let hablado: Vec<Linea> = [l(true, "texto", "Ya le envío los carritos que tengo"), l(false, "texto", "me pasa los que tiene?"), l(true, "texto", "Cómo le va"), l(false, "texto", "bien gracias"), l(true, "texto", "Qué carrito busca"), l(false, "texto", "hola")].into();
        let t = de(&hablado);
        assert!(!t.contains("Mi nombre es") && !t.is_empty(), "{t}");
    }

    /// Lo llamaron, le habló de uno y le puso precio, y no salió ninguna foto: Órbita sigue desde ahí (dueño, 25-dic).
    #[test]
    fn despues_de_una_llamada_manda_lo_de_ese_y_agenda() {
        let mut v = patio();
        for x in &mut v {
            x.fotos = vec!["/f".into()];
        }
        v.push(Vehiculo { id: 4, nombre: "Lada 21043".into(), anio: Some(1994), precio: Some(2800), estado: "disponible".into(), fotos: vec!["/f".into()], ..Default::default() });
        let a = orbita_datos::flujos::Ajustes::default();
        let de = |dejado: Option<i64>, h: &[Linea]| {
            let mut v = v.clone();
            (v[1].dejado, v[1].dejado_por_persona) = (dejado, dejado.is_some());
            let s = Situacion { historia: h, primero: false, abierto: true, ajustes: &a, reglas: &[], respuestas: &[], vehiculos: &v, dichos: &[], turno: 0, casos: &[], citas: true, solo_informa: false, ahora: 0, frases: &[], ganchos: &motor::SIN_GANCHOS, interes: 50, cita: None, catalogo_dado: false, visto: None, saberes: &[], leido: None, tratos: &[], imagenes: &[] };
            (completar(&s, "Ana Pérez", 100).is_some(), completar(&s, "Ana Pérez", 200))
        };
        let yo = |t: &str| l(true, "texto", t);
        for primero in ["Cómo está amigo Juan Prueba, sobre el Lada Niva", "Buenas noches amigo, le escribo por la Niva", "Amigo, el Lada Niva que conversamos", "Como le decía amigo, el Lada 21214 está bueno"] {
            let (antes, c) = de(Some(8500), &[yo("Ahí le ofrezco los 8500 si puedo amigo"), yo(primero)]);
            let c = c.unwrap_or_else(|| panic!("{primero}"));
            assert!(!antes, "se le da tiempo a la persona");
            assert!(c.adjunto == Some(Adjunto::Vehiculo(2)) && c.texto.contains("8.500") && c.texto.contains("día") && !c.texto.contains("Mi nombre"), "{primero}: {c:?}");
        }
        // Sin precio dicho: la información y la invitación. La llamada perdida no es que haya escrito.
        let c = de(None, &[yo("Hola amigo, le escribo por el Lada Niva"), l(false, "texto", orbita_datos::mensajes::LLAMADA_PERDIDA)]).1.expect("sigue");
        assert!(c.adjunto == Some(Adjunto::Vehiculo(2)) && c.texto.contains("a verlo"), "{c:?}");
        // No: ya lo mandó, pregunta por el del cliente, habla de dos, es uno que no está, o solo comenta algo en una charla que ya lleva una persona.
        let si = |h: &[Linea]| de(None, h).1.is_some();
        assert!(!si(&[l(true, "imagen", ""), yo("Sobre el Lada Niva amigo")]));
        for t in ["Todavía tiene su Lada Niva?", "Buenas, por su Lada Niva le escribo", "Le recibo el Lada Niva en parte de pago", "Tengo el Lada Niva y la D-max", "Sobre el Suzuki Forsa amigo", "Cómo está amigo Juan"] {
            assert!(!si(&[yo(t)]), "{t}");
        }
        assert!(!si(&[yo("El Lada Niva está bueno mi pana"), l(false, "texto", "y qué tal ha salido?")]));
    }

    /// Un video lo graba una persona: a quien esperaba el de un carro se le mandaron todos los demás (24-dic).
    #[test]
    fn el_video_que_se_prometio_no_se_cumple_con_otra_cosa() {
        let v = patio();
        let p = |h: &[Linea]| pendiente(h, &v);
        let pide = || l(false, "texto", "quisiera ver un video del lada");
        for t in ["El video lo grabo y se lo mando por aquí", "Ya le envío el video del Lada", "Ahorita le mando un videito de ese"] {
            assert_eq!(p(&[l(true, "texto", t), pide()]), Promesa::default(), "{t}");
        }
        // Las fotos sí las tiene Órbita.
        assert_eq!(p(&[l(true, "texto", "Ya le mando las fotos y el video del Lada"), pide()]).de, [2]);
    }

    #[test]
    fn sabe_que_quedo_pendiente() {
        let v = patio();
        let p = |h: &[Linea]| pendiente(h, &v);
        let todo = Promesa { vehiculos: true, ubicacion: true, espera: 180, ..Default::default() };
        assert_eq!(p(&[l(true, "texto", "Muy buenas tardes estimada, me facilitaron su contacto para ayudarle con información de los carritos, también para ver la ubicación del patio")]), todo);
        assert_eq!(p(&[l(true, "texto", "Ya le paso el catálogo caballero"), l(false, "texto", "catálogo")]), Promesa { vehiculos: true, espera: 12, ..Default::default() });
        // Dice de cuál, por texto o en un audio largo.
        let de = |id: i64| Promesa { de: vec![id], espera: 12, ..Default::default() };
        assert_eq!(p(&[l(true, "texto", "Le voy a enviar las fotos de la dmax")]), de(1));
        assert_eq!(p(&[l(true, "texto", "Qué tal mi panita, cómo está? Sí la tengo todavía. Ahí le estoy mandando la información del Lada para que la vea.")]), de(2));
        // «De esa»: la que nombró el cliente.
        assert_eq!(p(&[l(true, "texto", "Ya le mando las fotos de esa"), l(false, "texto", "y la dmax amigo?")]), de(1));
        assert!(p(&[l(true, "texto", "Ya le paso unas camionetas doble cabina")]).asi.is_some());
        // Ya lo mandó, ya lo había mandado, lo pregunta o no anunció nada.
        assert_eq!(p(&[l(true, "documento", ""), l(true, "texto", "Ya le paso el catálogo")]), Promesa::default());
        for t in ["Ahí le mandé las fotos del Lada", "Le paso las fotos del Lada?", "estimada cuénteme tengo una llamada perdida de su contacto", "No tengo. Solo los del catálogo", "El Lada está bueno mi pana"] {
            assert_eq!(p(&[l(true, "texto", t)]), Promesa::default(), "{t}");
        }
        assert_eq!(p(&[l(false, "texto", "gracias"), l(true, "texto", "Ya le paso el catálogo")]), Promesa::default(), "escribió el cliente: eso se contesta aparte");
        for (t, si) in [("Recién la vendí", true), ("esa ya se vendió mi pana", true), ("Ya me lo reservaron", true), ("ya está vendida", true), ("quiero venderla", false), ("si la vende me avisa", false), ("le ayudo a vender el suyo", false)] {
            assert_eq!(lo_vendio(&normalizar(t)), si, "{t}");
        }
        let solo = |v: &[&str]| solo_se_presento(&v.iter().map(|t| l(true, "texto", t)).collect::<Vec<_>>(), "Ana Prueba");
        assert!(solo(&["Le saluda Ana Prueba de Autos Prueba", "Como está mi estimado Juan"]));
        assert!(!solo(&["Le saluda Ana Prueba", "cuénteme, tengo una llamada perdida"]) && !solo(&["Como está mi estimado Juan"]));
        assert_eq!(trato(&[l(true, "texto", "Buenas tardes estimada, para ayudarle")]), (" mi estimada", true));
        assert_eq!(trato(&[l(true, "texto", "Ya te paso las fotos amigo")]), (" amigo", false));
    }
}
