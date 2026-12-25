//! Arma `datos/ecuador.txt` con lo que publica GeoNames: `cargo run -p orbita-intenciones --example lugares -- EC.txt salida.txt [tiempos.tsv]`.
//! `EC.txt` viene en https://download.geonames.org/export/dump/EC.zip (CC BY 4.0). `tiempos.tsv` trae, por cantón, los décimos de hora en carro a
//! cada capital de provincia, en el orden en que salen aquí (tabla de rutas de OSRM sobre OpenStreetMap, ODbL).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use orbita_intenciones::normalizar;

/// Parroquias urbanas y barrios conocidos que GeoNames no trae: cantón y nombres. Varios se llaman igual que un cantón de otra provincia.
const URBANAS: [(&str, &str); 3] = [
    (
        "Quito",
        "Belisario Quevedo,Carcelén,Centro Histórico,Chilibulo,Chillogallo,Chimbacalle,Cochapamba,Comité del Pueblo,El Condado,La Concepción,Cotocollao,San Isidro del Inca,El Inca,La Ferroviaria,Guamaní,Iñaquito,Itchimbía,Jipijapa,La Kennedy,La Argelia,La Ecuatoriana,La Libertad,La Magdalena,La Mena,Mariscal Sucre,Ponceano,Puengasí,Quitumbe,Rumipamba,San Bartolo,San Juan,Solanda,Turubamba,La Floresta,La Carolina,La Mariscal,La Tola,El Batán,La Vicentina,San Carlos,La Gasca,Monjas,La Armenia,El Recreo,La Villaflora,La Luz,Carapungo,San Roque,San Blas,La Prensa,El Labrador",
    ),
    ("Guayaquil", "Ayacucho,Carbo,Febres Cordero,García Moreno,Letamendi,Nueve de Octubre,Olmedo,Roca,Rocafuerte,Sucre,Tarqui,Urdaneta,Ximena,Pascuales,Chongón,Los Ceibos,Urdesa,La Alborada,Sauces"),
    ("Cuenca", "Bellavista,Cañaribamba,El Batán,El Sagrario,El Vecino,Gil Ramírez Dávalos,Hermano Miguel,Huaynacápac,Machángara,Monay,San Blas,San Sebastián,Sucre,Totoracocha,Yanuncay"),
];
/// Cómo le dice la gente: cantón y su otro nombre.
const APODOS: [(&str, &str); 23] = [
    ("Santo Domingo", "Santo Domingo de los Colorados"), ("Santo Domingo", "Santo Domingo de los Tsáchilas"), ("Francisco de Orellana", "El Coca"), ("Francisco de Orellana", "Coca"), ("Lago Agrio", "Nueva Loja"),
    ("Pastaza", "Puyo"), ("Sucre", "Bahía de Caráquez"), ("Sucre", "Bahía"), ("Morona", "Macas"), ("Veinticuatro de Mayo", "24 de Mayo"), ("Baños de Agua Santa", "Baños"), ("San Pedro de Pelileo", "Pelileo"),
    ("Santiago de Píllaro", "Píllaro"), ("Alfredo Baquerizo Moreno", "Jujan"), ("General Antonio Elizalde", "Bucay"), ("Coronel Marcelino Maridueña", "Marcelino Maridueña"), ("San Miguel de Urcuqui", "Urcuquí"),
    ("San Miguel de los Bancos", "Los Bancos"), ("La Joya de los Sachas", "Joya de los Sachas"), ("Quito", "Mitad del Mundo"), ("Rumiñahui", "El Triángulo"), ("Quito", "Valle de los Chillos"), ("Quito", "Valle de Tumbaco"),
];

fn limpio(n: &str) -> String {
    let n = n.split('(').next().unwrap_or(n).replace(" Province", "").replace('-', " ").replace("Cantón ", "").replace("Canton ", "").replace("Parroquia ", "");
    let n = ["Provincia de ", "Provincia del ", "Provincia de la "].iter().find_map(|p| n.strip_prefix(p)).map_or(n.clone(), str::to_owned);
    let n = n.split_whitespace().filter(|p| *p != "Canton").collect::<Vec<_>>().join(" ").replace(" De ", " de ").replace(" Los ", " los ").replace(" Del ", " del ");
    if n == "Canar" { "Cañar".into() } else { n }
}

fn main() {
    let v: Vec<String> = std::env::args().collect();
    let datos = std::fs::read_to_string(&v[1]).expect("EC.txt");
    let tiempos = v.get(3).map(|f| std::fs::read_to_string(f).expect("tiempos.tsv")).unwrap_or_default();
    let tiempos: HashMap<(&str, &str), &str> = tiempos.lines().filter_map(|l| { let mut p = l.split('\t'); Some(((p.next()?, p.next()?), p.next()?)) }).collect();
    let filas: Vec<Vec<&str>> = datos.lines().map(|l| l.split('\t').collect()).collect();
    let de = |que: &'static str| filas.iter().filter(move |f| f[7] == que);
    let punto = |f: &[&str]| (f[4].parse::<f32>().unwrap(), f[5].parse::<f32>().unwrap());
    // La provincia se mide desde su capital: su centro puede quedar en una montaña.
    let capital: HashMap<&str, (f32, f32)> = de("PPLA").chain(de("PPLC")).map(|f| (f[10], punto(f))).collect();
    let cabecera: HashMap<&str, (f32, f32)> = de("PPLA2").chain(de("PPLA")).chain(de("PPLC")).filter(|f| !f[11].is_empty()).map(|f| (f[11], punto(f))).collect();
    type Canton = ((f32, f32), BTreeMap<String, (f32, f32)>);
    type Provincia = ((f32, f32), BTreeMap<String, Canton>);
    let mut todo: BTreeMap<String, Provincia> = BTreeMap::new();
    let provincia: HashMap<&str, String> = de("ADM1").map(|f| (f[10], limpio(f[1]))).collect();
    for f in de("ADM1") {
        todo.entry(limpio(f[1])).or_insert((capital.get(f[10]).copied().unwrap_or(punto(f)), BTreeMap::new()));
    }
    let mut cantones: HashMap<&str, (String, String)> = HashMap::new();
    for f in de("ADM2") {
        let (p, c) = (provincia[f[10]].clone(), limpio(f[1]));
        cantones.insert(f[11], (p.clone(), c.clone()));
        todo.get_mut(&p).unwrap().1.insert(c, (cabecera.get(f[11]).copied().unwrap_or(punto(f)), BTreeMap::new()));
    }
    // Cada nombre, una vez por cantón. El del cantón mismo no se repite.
    let mut pon = |id: &str, nombre: String, p: (f32, f32)| {
        let Some((prov, cant)) = cantones.get(id) else { return };
        let c = todo.get_mut(prov).unwrap().1.get_mut(cant).unwrap();
        // «Boyacá» y «Boyaca» son la misma.
        if normalizar(&nombre) != normalizar(cant) && nombre.chars().count() > 2 && !c.1.keys().any(|n| normalizar(n) == normalizar(&nombre)) {
            c.1.entry(nombre).or_insert(p);
        }
    };
    for f in de("ADM3").chain(de("PPLA2")).chain(de("PPLA3")).chain(de("PPLA")) {
        pon(f[11], limpio(f[1]), punto(f));
    }
    // Los poblados cuyo nombre no se repite en otra provincia: «San José» hay en todas y no dice nada.
    let mut donde: HashMap<String, HashSet<&str>> = HashMap::new();
    for f in de("PPL").chain(de("PPLX")) {
        donde.entry(normalizar(&limpio(f[1]))).or_default().insert(f[10]);
    }
    let mut poblados: Vec<(&str, String, (f32, f32))> = vec![];
    for f in de("PPL").chain(de("PPLX")) {
        let n = limpio(f[1]);
        if donde[&normalizar(&n)].len() == 1 && n.chars().count() > 3 && !n.chars().any(|c| c.is_ascii_digit()) {
            poblados.push((f[11], n, punto(f)));
        }
    }
    let conocidos: BTreeSet<String> = todo.values().flat_map(|p| p.1.iter()).flat_map(|(c, x)| std::iter::once(c).chain(x.1.keys())).map(|n| normalizar(n)).collect();
    let mut t = String::from("# Lugares de Ecuador. Fuente: GeoNames (https://www.geonames.org), CC BY 4.0, diciembre de 2026. Lo arma `examples/lugares.rs`.\n# *provincia  +cantón|punto|décimos de hora en carro a cada capital  parroquia  .poblado  =otro nombre del cantón. Tiempos: OSRM, OpenStreetMap (ODbL).\n");
    let (mut np, mut nc, mut nq, mut nb) = (0, 0, 0, 0);
    let mut por_canton: HashMap<(String, String), BTreeMap<String, (f32, f32)>> = HashMap::new();
    for (id, n, p) in poblados {
        if let Some(c) = cantones.get(id).filter(|_| !conocidos.contains(&normalizar(&n))) {
            por_canton.entry(c.clone()).or_default().entry(n).or_insert(p);
        }
    }
    for (p, (en, c)) in &todo {
        np += 1;
        writeln!(t, "*{p}|{:.2}|{:.2}", en.0, en.1).unwrap();
        for (c, (en, q)) in c {
            nc += 1;
            let horas = tiempos.get(&(p.as_str(), c.as_str())).map(|h| format!("|{h}")).unwrap_or_default();
            writeln!(t, "+{c}|{:.2}|{:.2}{horas}", en.0, en.1).unwrap();
            for (_, otro) in APODOS.iter().filter(|x| x.0 == c && (c != "Sucre" || p == "Manabí")) {
                writeln!(t, "={otro}").unwrap();
            }
            for (n, en) in q {
                nq += 1;
                writeln!(t, "{n}|{:.2}|{:.2}", en.0, en.1).unwrap();
            }
            for (_, v) in URBANAS.iter().filter(|x| x.0 == c) {
                for n in v.split(',').filter(|n| !q.contains_key(*n)) {
                    nq += 1;
                    writeln!(t, "{n}|{:.2}|{:.2}", en.0, en.1).unwrap();
                }
            }
            for (n, en) in por_canton.get(&(p.clone(), c.clone())).into_iter().flatten() {
                nb += 1;
                writeln!(t, ".{n}|{:.2}|{:.2}", en.0, en.1).unwrap();
            }
        }
    }
    std::fs::write(&v[2], &t).expect("salida");
    println!("{np} provincias, {nc} cantones, {nq} parroquias y barrios, {nb} poblados: {} KB", t.len() / 1024);
}
