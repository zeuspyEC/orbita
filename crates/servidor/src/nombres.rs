//! Por qué nombre saludar a un cliente. El que escribió el dueño vale; el que pone cada quien en su WhatsApp («Mundo Cell»,
//! «Dios es amor», «.») solo si suena a nombre de persona. Ante la duda no se le llama de ninguna forma.

use orbita_intenciones::normalizar;

/// Nombres de pila comunes en Ecuador y la región, sin tildes.
pub(crate) const COMUNES: &str = " abel abigail abraham ada adan adela adolfo adrian adriana agustin aida alan alba alberto alcides alejandra alejandro alex alexander alexandra alexis alfonso alfredo alicia alison alonso alvaro amada amanda amelia amparo ana anabel anabela andrea andres andy angel angela angelica angelo angie anibal anita antonela antonella antonia antonio antony araceli ariana ariel armando arnaldo arturo ashley astrid augusto aurelio aurora axel azucena baltazar barbara beatriz belen benito benjamin bernarda bernardo berta bertha bety betty blanca bolivar boris brandon brenda brian briana bryan byron camila camilo carina carla carlos carmen carmita carol carolina catalina catherine cecilia celeste celia cesar charles christian christopher cinthia clara claudia claudio clemencia clemente cleopatra constanza consuelo corina cristian cristina cristobal cynthia dalia damaris damian daniel daniela danilo danny dario darwin david dayana debora deisy delia denis denisse diana diego digna dolores domenica domingo doris dylan edgar edinson edison edith edmundo eduardo edwin efrain elena eli eliana elias elisa elizabeth elsa elvia elvira elvis emanuel emerson emilia emiliano emilio emily emma enma enrique eric erica erick erika erik ernesto esmeralda esperanza esteban estefania estela esther estuardo eugenia eugenio eva evelin evelyn fabian fabiana fabiola fabricio fanny fatima fausto federico felipe felix fernanda fernando fidel flavio flor franco francisca francisco franklin freddy fredy gabriel gabriela galo gary genesis geovanna geovanny gerardo german gilberto gilda gina giovanni gisela gissela gladys gloria gonzalo grace graciela greta guadalupe guillermina guillermo gustavo hector helen henry heriberto hermelinda hernan hilda holger homero hugo humberto ibeth ignacio ines ingrid irene iris irma isaac isabel isaias isidro ismael israel ivan ivonne jackeline jacinto jacob jacqueline jaime jairo james janeth javier jazmin jean jefferson jenifer jenifer jennifer jenny jeremias jeremy jesica jessica jessy jesus jhon jhonatan jhonny jimena jimmy joan joana joaquin joel joffre johan johana johanna john johnny jonathan jordan jordy jorge jose josefina joselyn joseph josue joyce juan juana juanita julia julian juliana julieta julio julissa junior justin karen karina karla katherin katherine katiuska katty kelly kenneth kerly kevin klever kleber lady laura leandro leidy lenin leon leonardo leonel leonor leopoldo lesly leticia lidia ligia lilia lilian liliana lisbeth lisseth livia lizbeth lorena lorenzo lourdes luca lucas lucia luciana luciano lucila lucy luis luisa luz mabel magaly manuel manuela marcela marcelo marcia marco marcos margarita maria mariana mariano maribel maricela mariela marilu marina mario marisol maritza marjorie marlene marlon marta martha martin martina mary mateo matias matilde mauricio mauro maximiliano maya mayra melanie melissa mercedes mery micaela michael michelle miguel milena milton mireya miriam miryam moises monica monserrath nadia nancy naomi narcisa natalia nataly natividad nayeli nelly nelson nestor nicol nicolas nicole nicolle nidia noe noemi nora norma norman octavio odalys ofelia olga oliver olivia omar orlando oscar osvaldo oswaldo pablo pamela paola pastor patricia patricio paul paula paulina paulo pedro piedad pilar priscila rafael ramiro ramon raquel raul rebeca reinaldo rene ricardo rita robert roberto robinson rocio rodolfo rodrigo roger rogelio rolando romina romulo ronald ronny rosa rosalia rosario rosaura roxana ruben ruth salome salomon samanta samantha samuel sandra sandy santiago santos sara sarah saul sebastian segundo selena sergio sheyla silvana silvia silvio simon sofia soledad sonia stalin stefania stefany stephanie steven stiven susana tamara tania tatiana telmo teodoro teresa thalia thiago tito tomas ulises valentina valeria valerie vanessa veronica vicente victor victoria vilma vinicio violeta virginia vivian viviana vladimir walter washington wellington wendy wilfrido william willian wilmer wilson xavier ximena yadira yajaira yamileth yandry yesenia yolanda yuli yuliana yury zaida zoila ";

/// Así se guarda a un cliente en la agenda, pero nadie se llama así.
const NO_SON: &str = " cliente clienta comprador compradora vendedor vendedora senor senora don dona ing lic abg arq taller mecanico auto autos carro carros moto motos camioneta interesado interesada messenger marketplace facebook whatsapp instagram tiktok nuevo nueva numero contacto amigo amiga vecino vecina primo prima tio tia papa mama casa trabajo patio tienda local ventas ";

/// El nombre de pila como se escribe, si se puede saludar con él. `escrito`: lo puso el dueño, no el propio cliente.
pub fn de_pila(nombre: &str, escrito: bool) -> Option<String> {
    // Lo que puso el cliente en su WhatsApp puede ser un usuario: «riveraandresm25» es Andrés.
    if !escrito {
        return crate::perfiles::leer(nombre).map(|x| x.0);
    }
    let primero = nombre.split_whitespace().next()?;
    let letras = primero.chars().filter(|c| c.is_alphabetic()).count();
    // «M4rio», «+593 99…», «J.» no sirven para saludar.
    if letras < 3 || letras != primero.chars().count() || letras > 15 {
        return None;
    }
    if NO_SON.contains(&format!(" {} ", normalizar(primero))) {
        return None;
    }
    let mut l = primero.chars();
    Some(l.next().into_iter().flat_map(char::to_uppercase).chain(l.flat_map(char::to_lowercase)).collect())
}

/// Las palabras de `v` que son un nombre: empiezan en mayúscula y solo tienen letras. Hasta tres.
fn nombre_en(v: &[&str]) -> Option<String> {
    let propias: Vec<&str> = v
        .iter()
        .map(|p| p.trim_matches(|c: char| !c.is_alphanumeric()))
        .take_while(|p| p.chars().count() >= 3 && p.chars().all(char::is_alphabetic) && p.chars().next().is_some_and(char::is_uppercase) && p.chars().skip(1).all(char::is_lowercase))
        .take(3)
        .collect();
    (!propias.is_empty()).then(|| propias.join(" "))
}

fn es_comun(nombre: &str) -> bool {
    nombre.split(' ').next().is_some_and(|p| de_pila(p, false).is_some())
}

/// Cómo se llama, por lo que se escribió en el chat: «mi estimado Carlos Andrés», «Que tal Cristian», o el propio cliente («soy
/// Diego»). `asesor`: su nombre firma los mensajes y no es el del cliente.
pub fn aprendido(texto: &str, propio: bool, asesor: &str) -> Option<String> {
    let v: Vec<&str> = texto.split_whitespace().collect();
    let n: Vec<String> = v.iter().map(|p| normalizar(p).trim_matches(|c: char| !c.is_alphanumeric()).to_owned()).collect();
    let suyo = |t: &String| normalizar(t).split(' ').next() != normalizar(asesor).split(' ').next();
    if !propio {
        return (0..n.len()).find_map(|i| {
            let desde = match n[i].as_str() {
                "llamo" if i > 0 && n[i - 1] == "me" => i + 1,
                "es" if i > 0 && n[i - 1] == "nombre" => i + 1,
                "soy" => i + 1,
                _ => return None,
            };
            // Escriben su nombre en minúscula: vale si es de los corrientes.
            let p = de_pila(v.get(desde)?.trim_matches(|c: char| !c.is_alphanumeric()), false)?;
            Some(p)
        });
    }
    for i in 0..n.len() {
        let estimado = matches!(n[i].as_str(), "estimado" | "estimada");
        if estimado || matches!(n[i].as_str(), "hola" | "tal" | "esta" | "estas" | "don" | "senor" | "senora" | "senorita") {
            let mut j = i + 1;
            while n.get(j).is_some_and(|p| matches!(p.as_str(), "mi" | "estimado" | "estimada" | "amigo" | "amiga" | "caballero" | "don" | "senor" | "senora")) {
                j += 1;
            }
            if let Some(x) = v.get(j..).and_then(nombre_en).filter(|x| suyo(x) && de_pila(x, true).is_some() && (estimado || es_comun(x))) {
                return Some(x);
            }
        }
    }
    // «Nicolás Paredes», y nada más: así se anota a quien se le va a escribir.
    (1..=3).contains(&v.len()).then(|| nombre_en(&v)).flatten().filter(|x| x.split(' ').count() == v.len() && suyo(x) && es_comun(x))
}

/// «estimado» o «estimada», para saludar con respeto a quien se conoce por su nombre. Sin nombre, nada: no se adivina.
pub fn estimado(nombre: Option<&str>) -> &'static str {
    const ELLAS: &str = " carmen isabel raquel beatriz ines mercedes lourdes nathaly nataly jenny deisy daisy nelly evelyn karen lizbeth lisbeth elizabeth ruth esther soledad consuelo pilar rocio abigail maribel marisol monserrath monserrat jennifer nicole michelle sol belen judith edith miriam marlene ivonne ivon katherine kathy stefany estefany gladys doris betsy marjorie maryorie marjory maryori maryuri ingrid astrid myriam noemi lisseth lissette lizeth janeth yaneth jannet janet jeaneth jeanneth gladis iris flor luz paz mabel maricruz monserrate montserrat michell mishell mishel solange charlotte scarlet scarlett denisse denise ivone yvonne vivian lilian lillian marian mirian catherine catherin katherin kathleen jacqueline jaqueline jackeline madeline madelaine magaly magali nancy betty mery mary rosmery stephany stephanie tiffany melany melanie emily emely shirley leidy leydi leidi heidy heidi wendy cindy dayanne joselyn jocelyn yoselin joseline marilyn irene dolores remedios concepcion trinidad caridad piedad rosario amparo socorro milagros angeles nieves nathalie natalie estefy mayerli mayerly yamilet yamileth nayely nayeli anahi aylin arlett arleth ninoska elsy elsie lucy fanny jessy kelly sully sandy tracy ";
    const ELLOS: &str = " joshua luca borja garcia zacarias ";
    let Some(n) = nombre.map(normalizar) else { return "" };
    let p = n.split(' ').next().unwrap_or_default();
    if ELLAS.contains(&format!(" {p} ")) || (p.ends_with('a') && !ELLOS.contains(&format!(" {p} "))) { "estimada" } else { "estimado" }
}

/// Llena `{nombre}` o lo quita sin dejar huecos.
pub fn poner(texto: &str, nombre: Option<&str>) -> String {
    let trato = estimado(nombre);
    let texto = &texto.replace("{estimado} ", &if trato.is_empty() { String::new() } else { format!("{trato} ") });
    match nombre {
        Some(n) => texto.replace("{nombre}", n),
        None => texto.replace(", {nombre}", "").replace(" {nombre}", "").replace("{nombre}, ", "").replace("{nombre}", ""),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn recuerda_el_nombre_que_se_uso_en_el_chat() {
        let a = |t: &str| aprendido(t, true, "Mario Andrés");
        assert_eq!(a("Cómo está mi estimado Carlos Andrés").as_deref(), Some("Carlos Andrés"));
        assert_eq!(a("Como está estimado Manuel").as_deref(), Some("Manuel"));
        assert_eq!(a("Que tal Cristian te saluda Mario Andrés de Tu Auto Ideal").as_deref(), Some("Cristian"));
        assert_eq!(a("Mi estimado Pedro Inventado, un gustazo saludarle").as_deref(), Some("Pedro Inventado"));
        assert_eq!(a("Nicolás Paredes").as_deref(), Some("Nicolás Paredes"));
        for t in ["Estimado soy Mario Andrés", "Mario Andrés", "Que tal amigo", "Hola amigo, cómo estás?", "Venga el día de hoy", "Buenas tardes estimada", "Sobre el anuncio de vehículos", "Como está Tu Auto Ideal"] {
            assert_eq!(a(t), None, "{t}");
        }
        let c = |t: &str| aprendido(t, false, "Mario Andrés");
        assert_eq!(c("Hola Ana, mi nombre es Pablo, puedes enviarme el catálogo").as_deref(), Some("Pablo"));
        assert_eq!(c("Hola soy alejandro enviame el catálogo").as_deref(), Some("Alejandro"));
        assert_eq!((c("soy de Guayaquil"), c("Hola Mario")), (None, None));
    }

    #[test]
    fn saluda_por_el_nombre_solo_si_es_un_nombre() {
        assert_eq!(de_pila("MARÍA pérez", false).as_deref(), Some("María"));
        assert_eq!(de_pila("steven", false).as_deref(), Some("Steven"));
        for x in ["Mundo Cell", "Dios es amor", ".", "+593 99", "M4rio", "Jr", "Autos Quito", ""] {
            assert_eq!(de_pila(x, false), None, "{x}");
        }
        // Uno poco común vale si lo escribió el dueño.
        assert_eq!((de_pila("Yandel", false), de_pila("yandel", true).as_deref()), (None, Some("Yandel")));
        assert_eq!((de_pila("Cliente moto roja", true), de_pila("Ing. Pérez", true)), (None, None));
        assert_eq!(poner("Hola {nombre}, ¿cómo estás?", None), "Hola, ¿cómo estás?");
        assert_eq!(poner("Listo, {nombre}. Te espero", Some("Ana")), "Listo, Ana. Te espero");
        assert_eq!(poner("{saludo}, {nombre}{presentacion}.", None), "{saludo}{presentacion}.");
        let t = "{saludo} {estimado} {nombre}{presentacion}.";
        assert_eq!(poner(t, None), "{saludo}{presentacion}.");
        assert_eq!([Some("Marjorie"), Some("Nicole"), Some("Borja"), Some("Jorge")].map(estimado), ["estimada", "estimada", "estimado", "estimado"]);
        assert_eq!((poner(t, Some("Manuel")), poner(t, Some("Ana"))), ("{saludo} estimado Manuel{presentacion}.".into(), "{saludo} estimada Ana{presentacion}.".into()));
    }
}
