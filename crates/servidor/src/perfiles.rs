//! Quién es, por cómo se llama en su WhatsApp. Muchos ponen su usuario de Instagram: «riveraandresm25» es Andres Rivera y
//! «lopezdiana534», Diana Lopez (dueño, 22-dic). Se parte en nombres y apellidos conocidos; lo que no encaja no se adivina.

use std::collections::HashSet;
use std::sync::LazyLock;

use orbita_intenciones::normalizar;

use crate::nombres::COMUNES;

/// Nombres que no están entre los comunes y sí en los perfiles: variaciones de escritura y formas cortas.
const TAMBIEN: &str = " frank fran deicy deysi deisi daysi jhony jhonny jonny yonny wuilmer wilmar maykel maikel maicol hernan nixon jofre jair jairon jostin yostin jeison yeison jeferson yeferson stiven estiven brayan braian \
    kevyn jhoan yohan yohana yuliana tavo pato lucho beto pepe paco nacho gabo gaby gabeto fabi dani andresito cris crisitan mishell mishel dayanna nathaly nataly nathalie estefy vale caro majo mafer luisito carlitos \
    pedrito juanito josesito anderson wladimir bladimir klever cleber fredi eddy eddie edu eduard erickson nicanor rosendo segundo angelito manolo rigoberto arcenio eusebio wagner washo galito germania lucila marilin maryuri \
    narcisa ruperto celso abdon lauro efren aníbal santos polo said salman joshua hernando orly yandri jandry dario alvaro ";

/// Apellidos de Ecuador y la región, los que más se ven.
const APELLIDOS: &str = " abad acosta aguilar aguirre alarcon alava albarracin alcivar aleman almeida alonso altamirano alvarado alvarez alvear amaguana andrade andrango anchundia angulo aquino arana arauz arce arcos arellano arevalo arguello arias \
    armijos arroyo arteaga astudillo avila aviles ayala bailon balseca banda baque barahona barragan barreiro barrera barreto barrios barros basantes bastidas bautista bazurto becerra bedoya bejarano beltran benalcazar benavides benitez bermeo bermudez \
    betancourt bonilla borja bravo briones brito bucheli burbano burgos bustamante bustos caballero cabascango cabezas cabrera cachimuel cadena caicedo caiza cajas calderon calero calle calva camacho campos campoverde cando canchignia cardenas carpio \
    carranza carrasco carrera carrillo carrion carvajal casanova castaneda castellanos castillo castro catucuago cedeno cepeda cevallos chalacan chacon chamorro chango chasi chavez chicaiza chila chiriboga chuquimarca cisneros coello collaguazo coloma \
    condor constante contreras cordero cordova corella coronel corral correa cortes cortez cortez coyago criollo cruz cuascota cueva cuenca davila delgado diaz dominguez donoso duarte duque duran echeverria egas enriquez erazo escobar escudero \
    espin espinel espinosa espinoza estevez estrada estrella fajardo farinango fernandez ferrer figueroa flores fonseca franco freire fuentes fuertes galarza galindo gallardo gallegos galvez gamboa garces garcia garzon gavilanes gavilanez gomez gonzalez gordillo \
    granda granja grijalva gualoto guaman guaman guamba guanoluisa guayasamin guerra guerrero guevara gutierrez guzman heredia hernandez herrera hidalgo hinojosa hurtado ibarra illapa imbaquingo iniguez intriago iza jacome jara jaramillo jimbo jimenez \
    jurado lara lascano laverde leon lema lima linares llanos llerena lliguin loaiza loor lopez lozada lozano lucas luctuala lugo luna macas macias maldonado maliza mancheno manosalvas manzano maridueña marin marquez martinez mata mayorga medina mejia mena \
    mendez mendieta mendoza menendez merchan merino mesa meza mina miranda mogrovejo molina moncayo monge montalvo montenegro montero montesdeoca montoya mora morales moran moreira moreno morillo morocho mosquera moya munoz murillo naranjo narvaez navarrete navarro \
    navas nevi nieto noboa nunez obando ocampo ochoa ojeda oleas olmedo ona ontaneda ordonez orellana orozco ortega ortiz osorio otavalo oviedo oyarvide pacheco padilla paez palacios palma panchi paredes parra parraga pasquel pastrana patino paz pazmino \
    peña pena peñafiel penafiel peralta perez perugachi pico pilataxi pilco pineda pinto pita plaza ponce porras portilla portocarrero posso pozo prado proano puente puga puma quezada quijano quijije quilumba quimbita quingaluisa quinga quinones quintana quinteros quiroga \
    quiroz quishpe ramirez ramon ramos rea real recalde reina rendon revelo reyes reynoso rios rivadeneira rivas rivera robalino robles rocha rodas rodriguez rojas roldan roman romero romo rosales rosas rosero ruales rubio rueda ruiz saavedra salas salazar \
    salcedo saldana salgado salinas saltos salvador samaniego sanchez sandoval sangucho santacruz santamaria santana santander santillan saransig sarmiento segovia segura serrano sierra silva simbana singaucho solano solis solorzano soria sosa soto suarez suquillo \
    tamayo tapia tello tenemaza tenorio teran tigrero tigse tipan tipantuna tituana toapanta toledo topon torres trujillo tuquerres ulloa unda urena urgiles uribe usina vaca valarezo valdez valdivieso valencia valenzuela valladares vallejo valverde varela vargas vasco vasconez vasquez vega \
    vela velasco velasquez velastegui velez vera vergara verdezoto vicuña vicuna villa villacis villacres villafuerte villagomez villalba villalobos villamar villamarin villarreal villavicencio villegas vinueza viteri vivanco vivas yanez yaguana yanchapaxi yepez yugcha yumbla zambrano zamora zapata zarate zavala zhunio zuniga zurita ";

/// Quien pone esto habla de otra persona o de otra cosa: «Mi Príncipe Juanito», «Dios es amor».
const NO_ES_SU_NOMBRE: [&str; 26] = [
    "mi", "dios", "amor", "vida", "princesa", "principe", "bebe", "hijo", "hija", "hijos", "rey", "reina", "jesus", "cristo", "bendiciones", "ventas", "autos", "motos", "taller", "store", "shop", "cell", "tienda", "servicios", "club", "oficial",
];

type Lista = HashSet<String>;
fn lista(v: &[&str]) -> Lista {
    v.iter().flat_map(|t| t.split_whitespace()).map(normalizar).collect()
}
static NOMBRES: LazyLock<Lista> = LazyLock::new(|| lista(&[COMUNES, TAMBIEN]));
static DE_FAMILIA: LazyLock<Lista> = LazyLock::new(|| lista(&[APELLIDOS]));

fn grande(p: &str) -> String {
    let mut l = p.chars();
    l.next().map(|c| c.to_uppercase().chain(l).collect()).unwrap_or_default()
}

/// Una palabra pegada en sus partes conocidas: (es nombre de pila, parte). Lo que sobre puede ser una inicial («marcosm») o, entre dos
/// partes conocidas, un apellido que no está en la lista.
fn partir(p: &str) -> Vec<(bool, &str)> {
    /// Un nombre corto dentro de otra palabra es casualidad: «ana» en «banana».
    const CORTO: usize = 4;
    let mut mejor: (usize, Vec<(bool, &str)>) = (0, vec![]);
    // Hasta tres partes, probando todos los cortes: son palabras de menos de treinta letras.
    fn buscar<'a>(p: &'a str, desde: usize, van: &mut Vec<(bool, &'a str)>, cubre: usize, mejor: &mut (usize, Vec<(bool, &'a str)>)) {
        if cubre > mejor.0 {
            *mejor = (cubre, van.clone());
        }
        if van.len() == 4 {
            return;
        }
        for i in desde..p.len() {
            for j in (i + CORTO..=p.len()).rev() {
                let Some(t) = p.get(i..j) else { continue };
                let nombre = NOMBRES.contains(t);
                if nombre || DE_FAMILIA.contains(t) {
                    van.push((nombre, t));
                    buscar(p, j, van, cubre + t.len(), mejor);
                    van.pop();
                }
            }
        }
    }
    if p.is_ascii() && (7..=32).contains(&p.len()) {
        buscar(p, 0, &mut vec![], 0, &mut mejor);
    }
    let (cubre, v) = mejor;
    // Casi todo tiene que ser suyo: con media palabra sin explicar, es otra cosa. Uno solo vale si empieza por él.
    let empieza = v.first().is_some_and(|x| p.starts_with(x.1));
    let vale = cubre * 100 >= p.len() * 80 || (v.len() >= 2 && cubre * 100 >= p.len() * 60) || (v.len() == 1 && empieza && v[0].1.len() >= 5 && p.len() - cubre <= 3);
    if vale && v.iter().any(|x| x.0) { v } else { vec![] }
}

/// Nombre y, si se sabe, apellido. `None`: lo que puso no dice cómo se llama.
pub fn leer(perfil: &str) -> Option<(String, Option<String>)> {
    // Los signos, los emojis y las cifras solo separan.
    let limpio: String = normalizar(perfil).chars().map(|c| if c.is_ascii_alphabetic() { c } else { ' ' }).collect();
    let palabras: Vec<&str> = limpio.split_whitespace().filter(|p| p.len() >= 2).collect();
    let primera = *palabras.first()?;
    if palabras.iter().any(|p| NO_ES_SU_NOMBRE.contains(p)) && !NOMBRES.contains(primera) {
        return None;
    }
    let mut partes: Vec<(bool, String)> = vec![];
    for (i, p) in palabras.iter().enumerate().take(5) {
        // «Nestor y el amor d mi vd»: después de su nombre ya habla de otra cosa.
        if ["y", "el", "la", "de", "del", "con", "rap", "com"].contains(p) {
            break;
        }
        if NOMBRES.contains(*p) || DE_FAMILIA.contains(*p) {
            // «León» y «Santos» son las dos cosas: primero va el nombre.
            let nombre = NOMBRES.contains(*p) && !(DE_FAMILIA.contains(*p) && partes.iter().any(|x| x.0));
            partes.push((nombre, (*p).to_owned()));
            continue;
        }
        let pegada = partir(p);
        if !pegada.is_empty() {
            partes.extend(pegada.into_iter().map(|(n, t)| (n, t.to_owned())));
            continue;
        }
        // «Diana» en «Dianita»: con cariño, el mismo nombre.
        if let Some(r) = orbita_intenciones::habla::raices(p).into_iter().find(|r| NOMBRES.contains(r)) {
            partes.push((true, r));
            continue;
        }
        // Lo que sigue a su nombre, escrito como una palabra entera, es su apellido aunque no esté en la lista.
        if i > 0 && p.len() >= 4 && partes.iter().any(|x| x.0) && !partes.iter().any(|x| !x.0) {
            partes.push((false, (*p).to_owned()));
        }
    }
    let nombre = partes.iter().find(|x| x.0).map(|x| x.1.clone())?;
    // Si lo escribió entero, como lo escribió: con sus tildes.
    let suyo = |p: &str| {
        let escrito = perfil.split(|c: char| !c.is_alphabetic()).find(|x| !x.is_empty() && normalizar(x) == p).map(str::to_lowercase);
        grande(&escrito.unwrap_or_else(|| p.to_owned()))
    };
    let apellido = partes.iter().find(|x| !x.0 && x.1 != nombre).map(|x| suyo(&x.1));
    Some((suyo(&nombre), apellido))
}

/// Como se enseña: «Andres Rivera».
pub fn completo(perfil: &str) -> Option<String> {
    leer(perfil).map(|(n, a)| a.map_or(n.clone(), |a| format!("{n} {a}")))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn saca_el_nombre_de_un_usuario() {
        // Perfiles inventados con la forma de los que se ven de verdad.
        for (perfil, es) in [
            ("riveraandresm25", Some("Andres Rivera")),
            ("lopezdiana534", Some("Diana Lopez")),
            ("pablosuarez10", Some("Pablo Suarez")),
            ("castrofelipe553", Some("Felipe Castro")),
            ("darwin88quispe", Some("Darwin Quispe")),
            ("carlos.perez_1990", Some("Carlos Perez")),
            ("victormora1990", Some("Victor Mora")),
            ("J.A.Paredes.Oscar", Some("Oscar Paredes")),
            ("Lema,R. Pedro", Some("Pedro Lema")),
            ("👑💎Oscar💎👑", Some("Oscar")),
            ("Kevin~GT🔥😎", Some("Kevin")),
            ("Hugo León / Rap Boyy", Some("Hugo León")),
            ("Nestor y el amor d mi vd", Some("Nestor")),
            ("Dianita", Some("Diana")),
            ("Frank Sangucho", Some("Frank Sangucho")),
            ("Ana Beatriz", Some("Ana")),
            // Aquí no dice cómo se llama: no se adivina.
            ("Mi Príncipe Juanito", None),
            ("Dios es amor", None),
            ("solyluna2012", None),
            ("La Esquina", None),
            ("Mundo Cell", None),
            ("Autos Quito", None),
            ("xkrtzu", None),
            ("bananaman", None),
            ("Siempre con mucha fe✊💪", None),
            (".", None),
            ("♥️♥️♥️", None),
            ("", None),
        ] {
            assert_eq!(completo(perfil).as_deref(), es, "{perfil}");
        }
    }
}
