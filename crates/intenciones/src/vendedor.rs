//! Lo que un cliente pregunta y no es un dato del catálogo: quién vende, si es de fiar, cuál le conviene, si lo esperan, si se lo mandan.
//! Aquí solo se reconoce; qué se contesta lo dice `orbita-servidor` (`vendedor.rs`).

use std::sync::LazyLock;

use crate::{Intencion, Regex, asunto, como_suena, detectar, normalizar, patron, patron_como};

/// Lo mismo bien escrito y como suena: «está caro», «sta karo».
struct Oido {
    escrito: Regex,
    suena: Regex,
}

impl Oido {
    fn is_match(&self, t: &str) -> bool {
        // Las que se comen al escribir en el chat.
        let entero = |p: &str| match p {
            "sta" | "ta" => "esta ".to_owned(),
            "toy" | "stoy" => "estoy ".to_owned(),
            "m" => "me ".to_owned(),
            "i" => "y ".to_owned(),
            p => format!("{p} "),
        };
        self.escrito.is_match(t) || self.suena.is_match(como_suena(&t.split(' ').map(entero).collect::<String>()).trim_end())
    }
}

fn oir(p: &str) -> Oido {
    Oido { escrito: patron(p), suena: patron(&patron_como(p, como_suena)) }
}

static CARO: LazyLock<Oido> = LazyLock::new(|| {
    oir(r"\bno (tendria|tuviera|tendriamos) (todo |completo )?(el |la )?(dinero|plata|platita|efectivo|valor)\b|\b(muy|bien|demasiado|medio|un poco|un poquito|algo|tan|super|bastante|mas|esta|estan|es|parece|hace|veo|sale) car[oa]s?\b|\bcarisim[oa]s?\b|\b(precio|valor) (esta |es |me parece )?(muy |bien |demasiado )?(elevado|alto)\b|\b(muy|demasiado) (elevado|alto) (el|de) precio\b|\bpor eso (me |nos )?compr(o|amos) (dos|2|otro|uno (nuevo|mejor))\b|\bque car[oa]s? (venden?|esta|estan|es|son|sale|salen|me parece|sus|los|las|todo)\b|^ ?(uy |huy |no |uf |ay )*que car[oa]s?[ !.]*$|\bno (vale|valen|cuesta) (ni|eso|tanto|esa plata)\b|\b(se pasan?|exagerad\w*|una exageracion|estan? loc\w+)\b.{0,24}\bprecio|\bprecio\w* (exagerad\w*|inflad\w*)\b|\b(mucha|demasiada) (plata|platita)\b|\bmucho dinero\b|\bno me alcanza\w*\b|\bno (tengo|cuento con) (el |la )?(dinero|plata|platita|efectivo) complet[oa]\b|\bno (me )?completo\b|\bme falta(n|ria|rian)? (plata|platita|dinero|un poco|un poquito|\d+)\b|\bno (tengo|cuento con|llego a|dispongo de) (tanto|tanta|esa (cantidad|plata)|ese (dinero|presupuesto|valor|monto|precio))\b|\b(pero|aunque) (\w+ )?car[oa]s?\b|\bcort[oa] de (plata|platita|dinero|presupuesto|efectivo)\b|\bfuera de(l| mi| nuestro)? (presupuesto|alcance)\b|\bse (me |nos )?(sale|va|pasa) de(l| mi| las| mis) (presupuesto|manos)\b")
});
static NO_CARO: LazyLock<Oido> = LazyLock::new(|| oir(r"\bno (\w+ ){0,2}(muy |tan |mas )?car[oa]s?\b|\bcuanto (es|esta|sale)|\b(mas|menos) caro que\b|\bpor ?que (esta |es )?(tan |muy )?car[oa]\b"));

/// «Está muy caro», «no me alcanza»: le interesa y el precio lo frena. No es un «no».
pub fn le_parece_caro(texto: &str) -> bool {
    let t = normalizar(texto);
    // «Carro» se escribe muchas veces «caro»; el tiempo tampoco «alcanza».
    CARO.is_match(&t) && !NO_CARO.is_match(&t) && !t.contains("tiempo")
}

static QUIEN_VENDE: LazyLock<Oido> = LazyLock::new(|| {
    oir(r"\b(usted|ustedes|ud|uds|vos|tu)? ?(es|son|eres|seria|sera) (de )?(un |el |la |los |usted )?(patio|concesionari[oa]|particular|duen[oa]s?( direct[oa]s?)?|propietari[oa]s?|revendedor\w*|comerciantes?)\b|\b(patio o particular|particular o patio|duen[oa] o (es )?(un |de )?patio|trato directo)\b|\b(por ?que|xq|pq|porq) (l[oa]s? |se )?(vende|venden|esta vendiendo|estan vendiendo|quiere vender|remata|rematan)\b|\bmotivos? de (la )?venta\b")
});

/// «¿Usted es el dueño o es patio?», «¿por qué lo vende?».
pub fn quien_vende(texto: &str) -> bool {
    let t = normalizar(texto);
    QUIEN_VENDE.is_match(&t) && asunto(texto) != Some("taxi") && !t.contains("uso particular") && !t.contains("placa")
}

/// «¿Qué documentos necesito para comprar?»: los que lleva él, no los del vehículo.
pub fn pide_requisitos(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| oir(r"\b(que|cuales) (documentos?|papeles|requisitos?|documentacion) (se )?(necesito|debo|necesita|tengo que|hay que|piden|pide|me piden|llevo|son necesarios)\b|\b(que|cuales son los) requisitos\b|\bque (necesito|tengo que llevar|debo llevar|hay que llevar) (para|si) (comprar\w*|la compra|compro|hacer el traspaso)\b"));
    R.is_match(&normalizar(texto))
}

/// «¿Me lo envían a otra ciudad?», «¿hacen entregas?». Lo que se envía es el vehículo: «¿me envía fotos?» es otra cosa.
static ENVIO: LazyLock<Oido> = LazyLock::new(|| {
    let ciudad = "provincias?|otra (ciudad|provincia)|otras (ciudades|provincias)|todo el pais|nivel nacional|guayaquil|quito|cuenca|ambato|latacunga|ibarra|riobamba|santo domingo|loja|manta|portoviejo|machala|esmeraldas|quevedo|otavalo|cayambe|tulcan|babahoyo|milagro|duran|puyo|tena|macas|lago agrio|el coca|guaranda|azogues|salinas|santa elena|sangolqui|machachi|galapagos|la costa|el oriente";
    oir(&format!(
        r"\b(hacen|hace|haces|realizan|tienen|hay|tiene) (los |el |un )?(envios?|entregas?)\b|\b(envi\w*|entreg\w*|mand\w*|llev\w*|tra(en|er\w*|igan)|hac\w+ llegar\w*|lleg(an|aria|arian))( (el|la|un|mi|ese|este) (carr\w+|auto|vehiculo|camioneta|moto))? (a|hasta|en|para) ({ciudad})\b"
    ))
});
/// «Soy de Ambato, ¿me lo puede enviar?»: solo si ya se sabe que es de otra ciudad, o si lo que se envía es «lo».
static ENVIEN: LazyLock<Oido> = LazyLock::new(|| {
    oir(r"\bme l[oa]s? (puede|pueden|puedes|podria|podrian|podrias) (enviar|mandar|entregar|traer|llevar|hacer llegar)\b|\b(enviar|mandar|entregar|traer|llevar)(melo|mela)\b|\bme (puede|pueden|puedes|podria|podrian|podrias) (enviar|mandar|entregar)( el carr\w+| el auto| el vehiculo)? ?[?]*$|\bme l[oa] (envian|mandan|traen|llevan|entregan|traes|llevas|entregas|trae|lleva|entrega)\b|\bque me l[oa] (envien|manden|traigan|lleven|entreguen|envie|mande|traiga|lleve|entregue)\b")
});
/// «Lo puedo llevar hasta Loja»: lo lleva él.
static LO_LLEVA_EL: LazyLock<Oido> = LazyLock::new(|| oir(r"\b(puedo|podre|voy a|quiero|quisiera|yo) (\w+ )?(llevar|traer|mandar|enviar)\w*\b|\b(lo|la) (llevo|llevaria|traigo)\b"));
static CUANTO_ENVIO: LazyLock<Oido> = LazyLock::new(|| {
    oir(r"\b(cuanto|que) (cuesta|sale|vale|cobran?|costo|precio|valor|seria|es)( \w+){0,4} (envio|entrega|flete|traslado|grua|enviar\w*|entregar\w*|traer\w*|mandar\w*|llevar\w*|envien?|entreguen?|traigan?|manden?|lleven?)\b|\b(costo|precio|valor) del? (el |la )?(envio|entrega|flete|traslado)\b|\b(envio|flete|entrega|traslado) (cuanto|que (precio|costo|valor))\b|\bcuanto\b.{0,24}\bpuest[oa] (aca|aqui|alla|en \w+)\b|\bpuest[oa] (aca|aqui|en \w+)\b.{0,16}\bcuanto\b|\bcuanto (me )?(cobra\w*|cuesta|sale|saldria|vale) (por )?(la |el )?(llev|tra[ei]|mand|envi|movilizaci)\w*")
});

/// «¿Me lo puede enviar?», de quien ya dijo que es de otra ciudad.
pub fn que_se_lo_lleven(texto: &str) -> bool {
    ENVIEN.is_match(&normalizar(texto))
}

/// Pregunta si le llevan el vehículo a otra ciudad.
pub fn pide_envio(texto: &str) -> bool {
    let t = normalizar(texto);
    !LO_LLEVA_EL.is_match(&t) && (ENVIO.is_match(&t) || ENVIEN.is_match(&t) && detectar(texto).contains(&Intencion::Viaje)) || cuanto_envio(texto)
}

/// Pregunta cuánto cuesta que se lo lleven.
pub fn cuanto_envio(texto: &str) -> bool {
    CUANTO_ENVIO.is_match(&normalizar(texto))
}

/// «¿Con tarjeta puedo diferir?», «¿a cuotas con la tarjeta?». El crédito con la casa es otra cosa.
pub fn difiere(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| oir(r"\b(diferi\w*|diferid\w*)\b|\b(cuotas|meses|plazos) (con|en) (la |una )?tarjeta\b|\btarjeta .{0,24}(cuotas|meses|plazos)\b|\btarjetas? de credito\b|\b\d+ (meses|cuotas) (sin|con) interes\w*\b|\bsin intereses\b"));
    R.is_match(&normalizar(texto))
}

/// «No recuerdo haber escrito», «yo no le escribí»: se le dice de dónde salió, una vez.
pub fn no_se_acuerda(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| oir(r"\b(no (recuerdo|me acuerdo)( de)? (haber|que|quien|escrib\w+|de usted|nada)|yo no (le |te |les )?(he )?escri\w+|no (le |te |les )?(he escrito|escribi)|no (fui|soy) yo|(quien|donde) le (dio|dieron) mi numero|de donde (saco|sacaron|tiene|tienen) mi numero|como (consiguio|obtuvo|tiene) mi numero)\b"));
    R.is_match(&normalizar(texto))
}

pub fn equivocado(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| oir(r"\b(numero (equivocado|errado|incorrecto)|(se|te|me) equivoc(o|aste|aron|ado|e) de (numero|persona)|esta equivocad[oa]|equivocado de (numero|persona))\b"));
    R.is_match(&normalizar(texto))
}

/// «Ayer pasé y estaba cerrado», «fui y no había nadie».
pub fn encontro_cerrado(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b(estaba|estuvo|encontre|encontramos|pasaba|vi) (todo |el patio )?cerrado\b|\b(pase|fui|fuimos|pasamos|estuve|estuvimos|llegue|llegamos) .{0,30}\b(cerrado|no habia nadie|nadie (me |nos )?atendio|no (me |nos )?atendieron|no (lo|le|los|les) encontr\w+)\b|\bno habia nadie\b")
    });
    R.is_match(&normalizar(texto))
}

/// «Ya lo vi, está muy oxidado», «no me convenció».
pub fn no_le_gusto(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\bya (lo|la|los|las) vi\b.{0,40}\b(oxidad|fe[oa]|maltratad|golpead|danad|viej|chocad|descuidad|mal estado|acabad)|\bno me (gusto|gustaron|convencio|convence|convencieron|convencen)\b|\besta (muy |bien |demasiado |todo )?(oxidad[oa]|fe[oa]|maltratad[oa]|descuidad[oa]|acabad[oa])\b")
    });
    R.is_match(&normalizar(texto)) && !texto.contains('?')
}

/// «¿Todos son usados?», «¿es nuevo?».
pub fn pregunta_si_es_usado(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| oir(r"\b(son|es|sera|seran) (todos |todas )?((carros?|autos?|vehiculos?) )?(usad[oa]s?|nuev[oa]s?|seminuev[oa]s?|de segunda( mano)?|de paquete|de agencia)[ ?!.]*$"));
    texto.contains('?') && R.is_match(&normalizar(texto))
}

/// «Se me eliminaron todos los mensajes», «se me reinició el WhatsApp», «no me salen las fotos»: ya no tiene lo que se le mandó (un cliente real, 24-dic).
pub fn perdio_los_mensajes(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\bse (me |nos )?(elimin|borr|perd|fue|fueron)\w* .{0,20}(mensajes?|chats?|conversacion(es)?|fotos?|todo|informacion|catalogo|whats?a?pp?|watsa?pp?)\b|\b(whats?a?pp?|watsa?pp?|wasap|telefono|celular|cel) .{0,12}(reinici|resete|formate|dan|borr|elimin)\w*\b|\b(reinici|resete|formate|desinstal|cambi)\w* (el |mi |de )?(whats?a?pp?|watsa?pp?|wasap|telefono|celular|cel|equipo)\b|\b(borre|elimine|perdi) (sin querer |por error )?(los|las|el|la|todos?|todas?|mis)\b.{0,14}(mensajes?|chats?|conversacion|fotos?|catalogo|informacion)\b|\bya no (tengo|me salen?|me aparecen?|puedo ver) (los|las|el|sus|esos|esas) (mensajes?|fotos?|catalogo|carr\w+)\b")
    });
    R.is_match(&normalizar(texto))
}

/// «Por escrito, por favor», «no puedo oír audios»: quiere leerlo.
pub fn lo_quiere_escrito(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| oir(r"\b(por|es|en) escrito\b|\bescrito (por favor|mejor)\b|\bno (puedo|alcanzo a|logro) (oir|escuchar)\w*\b.{0,20}\b(audio|nota)s?\b|\b(escribame|escribeme|escribamelo|escribemelo) (mejor|por favor)\b|\bmejor (escribame|escribeme|por texto|escrito)\b"));
    R.is_match(&normalizar(texto))
}

/// «Mi esposo le escribe», «mi papá le va a llamar».
pub fn le_escribe_otro(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| oir(r"\bmi (espos\w+|marido|mujer|senora|papa|mama|herman\w+|hij\w+|novi\w+|amig\w+|jefe|socio|cunad\w+|prim[oa]) (ya |ahorita |luego )?(le|te|les) (escribe|escribira|va a (escribir|llamar|contactar|hablar)|llama|llamara|contacta|habla)\b"));
    R.is_match(&normalizar(texto))
}

/// «El segundo», «ese», «el de arriba», y nada más: habla de una foto que solo él ve.
pub fn senala_uno(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| oir(r"^ ?(y )?(el|la|ese|esa|este|esta|ese de ahi|esa de ahi)( (primer[oa]?|segund[oa]|tercer[oa]?|cuart[oa]|quint[oa]|ultim[oa]|de (la )?(arriba|abajo|foto)|del medio|\d))?( (por favor|amigo|me gusta|me interesa|quiero))?[ .!?]*$"));
    R.is_match(&normalizar(texto))
}

/// «Me lo llevo», «trato hecho»: se decidió. Con una cifra es una oferta, y eso se contesta aparte.
pub fn se_lo_lleva(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| oir(r"\b(me (lo|la) (llevo|quedo)|(lo|la) compro|quiero comprar(lo|la)|(trato|negocio) hecho|cerremos (el )?(trato|negocio)|(lo|la) quiero ya)\b"));
    let t = normalizar(texto);
    R.is_match(&t) && !texto.contains('?') && !t.chars().any(|c| c.is_ascii_digit()) && !["si me ", " a mi mecanico", " a que ", "para ver", "para revisar", "si esta"].iter().any(|x| t.contains(x))
}

/// Pide una cuenta o dice que ya pagó. Eso lo ve siempre el dueño: por chat no se dan cuentas ni se confirma un pago.
pub fn habla_de_pago(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b(numero de cuenta|(a )?(que|cual) (es (la|su) )?cuenta|su cuenta|cuenta (bancaria|del banco|de ahorros|corriente))\b|\bdonde (le |te |se |lo )?(deposito|transfiero|pago|abono)\b|\b(le |te )?(hice|realice|mande|envie|envio|mando|adjunto) (la |el |un |una |mi )?(transferencia|deposito|pago|abono|comprobante)\b|\bya (le |te )?(deposite|transferi|pague|abone)\b|\bcomprobante\b|\b(le|te) (deposito|transfiero|abono)\b")
    });
    let t = normalizar(texto);
    // «La cuenta de Facebook» no es de un banco.
    R.is_match(&t) && !["facebook", "instagram", "tiktok"].iter().any(|x| t.contains(x))
}

/// «¿Se puede probar?», «¿puedo dar una vuelta?».
pub fn quiere_probarlo(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| oir(r"\b(se (puede|podria)|puedo|podria|podemos|podriamos|me (deja|dejan|permite|permiten)) (probar\w*|manejar\w*|dar(le)? una (vuelta|vueltita)|hacer (la |una )?prueba)\b|\bprueba de manejo\b"));
    let t = normalizar(texto);
    R.is_match(&t) && !t.contains("suerte")
}

/// «Ayer fui a ver el Forsa», «el sábado estuve en su patio».
pub fn ya_lo_vio(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b(ayer|anteayer|antier|esta manana|hace (un rato|rato|unos dias)|el (lunes|martes|miercoles|jueves|viernes|sabado|domingo)|la semana pasada)( le| lo| la| los)? (fui|fuimos|pase|pasamos|estuve|estuvimos|vi|vimos|visite)\b|\b(fui|fuimos|estuve|estuvimos) (a ver(lo|la|los)?|en (el|su) patio|al patio|a su patio|donde usted)\b")
    });
    let t = normalizar(texto);
    // «Vi su anuncio», «vi el video»: de dónde llegó.
    R.is_match(&t) && !["anuncio", "publicac", "video", "live", "marketplace", "facebook", "tiktok", "foto"].iter().any(|x| t.contains(x)) && !encontro_cerrado(texto)
}

/// «Mi mecánico dice que tiene una fuga», «bota aceite»: lo revisó y le halló algo. «Tiene un golpe» se ve en la foto: eso es `ve_un_dano`.
pub fn le_hallo_algo(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\bmecanico (me )?(dijo|dice|vio|encontro|hallo|comento)\b|\btiene (una |un |bastante |mucha )?(fuga|goteo|gotera|ruido|falla|humo)\w*\b|\b(le vi|le vimos|le encontre|le note) (una |un |bastante |mucha )?(fuga|goteo|gotera|ruido|golpe|falla|oxido|humo)\w*\b|\b(bota|quema|consume|gotea) (aceite|agua|humo)\b|\b(se calienta|recalienta)\b")
    });
    R.is_match(&normalizar(texto)) && !texto.contains('?')
}

/// Habla de una falla o de cómo está por dentro: «bota aceite», «la caja está dañada», «toca arreglarle el motor».
pub fn de_fallas(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b(soplad[oa]|empaques?|cabezotes?|fundid[oa]|humea\w*|(quema|quemaba|bota|botaba|consume|consumia|gotea) (aceite|agua|humo)|fugas?|fallas?|fallaba|fallando|danad[oa]s?|averia\w*|(toca|tocaba|hay que|habia que|falta|necesita|necesitaba) (arreglar|reparar|cambiar|hacer)\w*|(motor|caja|embrague|corona) (mal[oa]|mal|abiert[oa]|reparad[oa]|cansad[oa])|recalienta\w*|se calienta)\b")
    });
    R.is_match(&normalizar(texto))
}

/// «Usted me dijo que tenía una fuga»: le recuerda lo que se le contó de ese carro.
pub fn nos_recuerda(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b(me|nos) (dijo|dijeron|dijiste|habia dicho|habian dicho|comento|comentaron|conto|contaron|menciono|explico|supo decir|supieron decir)( usted| ud| ustedes)?( que| q| lo de| de| sobre)?\b|\b(usted|ustedes|ud) (dijo|dijeron|menciono)\b|\bno (era )?que (tenia|estaba)\b|\bsegun (usted|ustedes|me dijo)\b")
    });
    R.is_match(&normalizar(texto)) && de_fallas(texto) && !normalizar(texto).contains("mecanico")
}

/// «Nadie me contesta», «sigo esperando».
pub fn nadie_le_contesta(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| oir(r"\b(nadie (me )?(contesta|responde|atiende)|no me (contestan?|responden?|contestas|respondes)|(sigo|estoy) esperando( su| la)? respuesta|por ?que no (me )?(contesta|contestan|responde|responden))\b"));
    // «Le escribí ayer y nunca me contestó» (tanda T, 26-dic). Si habla de una llamada, eso se contesta aparte.
    static NUNCA: LazyLock<Oido> = LazyLock::new(|| oir(r"\b((nunca|jamas|no) (me |nos )?(contesto|contestaron|respondio|respondieron|contestaste|respondiste)|nunca (me |nos )?(contestan?|responden?)|(no|nunca) (tuve|recibi|hubo|me dieron) (una )?(respuesta|contestacion)|me (dejo|dejaron|dejaste|deja|dejan) en visto)\b"));
    let t = normalizar(texto);
    // Con un reclamo de verdad lo atiende una persona.
    // «Si se me daña la caja, ¿no me responden?»: pregunta por la garantía.
    (R.is_match(&t) || (NUNCA.is_match(&t) && !t.contains("llam"))) && !["si se ", "si sale ", "garantia", "pesim", "mala atencion", "reclam", "queja", "denunc", "estafa", "abogad"].iter().any(|x| t.contains(x))
}

/// «¿Le mando fotos?», «ya le paso unas fotos de mi carro»: las manda él. No las pide.
pub fn las_manda_el(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| oir(r"\b(le|te|les) (mando|envio|paso|comparto|puedo mandar|puedo enviar|puedo pasar|voy a mandar|voy a enviar) (l[oa]s |unas |mis |algunas )?(fotos?|fotitos|videos?)\b|\bquiere que (le|les|te) (mande|envie|pase) (l[oa]s |unas )?(fotos?|fotitos|videos?)\b"));
    R.is_match(&normalizar(texto))
}

/// «Qué pésima atención», «me dejan en visto», «cuánto más tengo que esperar»: se queja de cómo se le atiende. Se le piden disculpas y se le atiende ya. Un reclamo
/// de verdad (una estafa, un abogado, que le devuelvan la plata) es de una persona.
pub fn molesto_por_la_atencion(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b(pesim[oa]|mal[oa]|fatal|que mal[oa]?) (la )?(atencion|servicio|trato)\b|\b(atencion|servicio) (es |esta |tan |muy )?(pesim[oa]|mal[oa]|fatal)\b|\bnadie (me |nos )?(contesta|responde|atiende|hace caso)\b|\bno (me |nos )?(contestan|responden|atienden|hacen caso)\b|\b(me |nos )?(dejan?|dejaron|dejo) en visto\b|\b(cuanto|hasta cuando) (mas |tiempo )*(tengo que |hay que |voy a )?esper\w+\b")
    });
    let t = normalizar(texto);
    R.is_match(&t) && !["si se me dan", "si se dan", "si me falla", "si falla", "reclam", "denunc", "estafa", "abogad", "devuelv", "enganar", "mintier", "mentir"].iter().any(|x| t.contains(x))
}

/// «Ya me mandaron eso tres veces», «otra vez lo mismo»: se cansó de recibir lo mismo.
pub fn ya_se_lo_mandamos(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b(ya )?(me |nos )(l[oa]s? )?(mand|envi|pas)\w+ (eso |esos |esas |esto |lo mismo |las mismas |los mismos |lo |ya )*\d+ veces\b|\b(lo mismo|las mismas( fotos)?|los mismos( carr\w+)?) (otra vez|de nuevo)\b|\b(otra vez|de nuevo) (lo mismo|las mismas|los mismos)\b|\bya (me|nos) (mand|envi|pas)\w+ (eso|esos|esas|todo eso|lo mismo|las mismas|los mismos)\b|\bya (l[oa]s? )?(vi|tengo) (eso|todo eso|esas fotos|esos carr\w+)\b")
    });
    R.is_match(&normalizar(texto)) && !texto.contains('?')
}

/// «¿Cuál me recomienda para uber?»: para qué lo quiere. Ya lo dijo: «depende para qué lo necesitas» sería no haberlo leído (24-dic).
pub fn para_que_lo_quiere(texto: &str) -> Option<&'static str> {
    let t = format!(" {} ", crate::limpiar(texto));
    let hay = |v: &[&str]| v.iter().any(|x| t.contains(x));
    if hay(&[" uber ", " taxi ", " indrive ", " indriver ", " cabify ", " didi ", " trabaj", " camello ", " camellar ", " negocio ", " entregas ", " repartir ", " delivery ", " vender ", " mercaderia "]) {
        Some("trabajar")
    } else if hay(&[" familia", " ninos ", " hijos ", " bebe ", " wawas ", " guaguas ", " esposa "]) {
        Some("la familia")
    } else if hay(&[" campo ", " finca ", " hacienda ", " montana ", " lodo ", " tercer orden ", " lastre ", " caminos ", " sierra ", " oriente "]) {
        Some("el campo")
    } else if hay(&[" universidad ", " estudi", " primer carr", " aprender ", " aprendiendo ", " ciudad ", " diario "]) {
        Some("la ciudad")
    } else {
        None
    }
}

/// «¿Aceptan cheque?», «¿y por transferencia?»: otra forma de pagar.
pub fn otra_forma_de_pago(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| oir(r"\b(cheques?|paypal|zelle|cripto\w*|bitcoin|western union)\b"));
    R.is_match(&normalizar(texto)) && !habla_de_pago(texto)
}

/// «Voy a llegar un poquito tarde», «me demoro», «hay tráfico». «Voy en la tarde» dice cuándo, no que se atrasa.
pub fn llega_tarde(texto: &str) -> bool {
    static UN_POCO: LazyLock<Oido> = LazyLock::new(|| oir(r"\bun (poc\w+|rat\w+|poquit\w+) (mas )?tarde\b|\b(me|nos) (demoro|demoramos|atraso|atrasamos|atrase|retraso|retrase|tardo|estoy (demorando|atrasando|retrasando)|voy a (demorar|atrasar|retrasar|tardar))\b|\b(hay|mucho|tanto) trafico\b"));
    static TARDE: LazyLock<Oido> = LazyLock::new(|| oir(r"\b(lleg\w+|voy|vamos|estoy|estare|salgo) .{0,20}\b(tarde|atrasad\w+|demorad\w+|retrasad\w+)\b"));
    let t = normalizar(texto);
    let sin_hora = ["la tarde", "esta tarde", "mas tarde", "hoy tarde"].iter().fold(t.clone(), |t, x| t.replace(x, ""));
    UN_POCO.is_match(&t) || TARDE.is_match(&sin_hora)
}

/// «¿Seguro lo tiene todavía?», «para no ir en vano».
pub fn sigue_ahi(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b(seguro|todavia|aun|si) (si )?(lo|la) (tiene|tienes|tendra|tendras|tienen)\b|\b(lo|la) (tiene|tienes|tienen) (todavia|aun|ahi|seguro|alli)\b|\bno (ir|viajar|venir|hacer el viaje|perder el viaje) ?(en vano|por gusto|de gana|por las puras|de balde)?\b.{0,3}$|\bsigue ahi\b|\bno (se )?(lo |la )?(ha|han|haya|hayan|vaya a|vayan a) (vendido|vender\w*)\b|\b(todavia|aun) esta (ahi|alli|el carr\w+|disponible)\b")
    });
    R.is_match(&normalizar(texto))
}

/// «¿Los precios del anuncio son de verdad?».
pub fn precio_real(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b(precios?|valor|valores) (\w+ ){0,3}(es|son|sean|sera|seran|esta|estan) (\w+ )?(real|reales|verdad|verdaderos?|correctos?)\b|\b(es|son) (real|reales|de verdad) (el|los|ese|esos) (precios?|valor)\b|\bde verdad (esta|cuesta|vale) (en )?(eso|ese precio)\b")
    });
    R.is_match(&normalizar(texto))
}

/// Lo dice de otro: por internet, una vez, en otro patio.
fn le_paso_en_otro_lado(t: &str) -> bool {
    ["por internet", "en linea", "por facebook", "en facebook", "la ultima vez", "la otra vez", "una vez", "en otro", "antes"].iter().any(|x| t.contains(x)) && !["ustedes me", "usted me", "su patio"].iter().any(|x| t.contains(x))
}

/// «¿No es estafa?», «¿son de confianza?». Quien dice que lo estafaron se queja: eso lo atiende una persona.
pub fn desconfia(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b(estafa|estafas|estafador\w*|fraude|de confianza|confiables?|es de confiar|son de confiar|(es|son) serios?|(es|son|seria) seguros?a?s? (comprar|pagar|el pago|las entregas|la entrega|la compra)|(pago|entregas?|compra) (es|son) segur[oa]s?|que no (entregan|cumplen)|(pierden|perder|pierda|pierde) (el|su|mi|la) (dinero|plata|platita)|me da (miedo|desconfianza))\b|^ ?(y |pero |oiga |amigo )*(esto |eso |todo |todo esto )?(si )?(es|son|sera) (real|reales|verdad|de verdad|en serio|cierto)[ ?!.]*$|\b(no me|me) (vayan?|van?) a (estafar|enganar|robar)\b|\bno me (estafen?|enganen?|enganes)\b")
    });
    let t = normalizar(texto);
    // «Me interesa la Fiorino, pero la última vez me estafaron por internet»: le interesa y tiene miedo. No se queja de nosotros (tanda difícil, 25-dic).
    static LE_PASO: LazyLock<Oido> = LazyLock::new(|| oir(r"\b(interesa|interesad[oa]|quiero|quisiera|gusta|miedo|desconfi\w+|recel\w+)\b.{0,60}\bme (estafaron|enganaron|robaron)\b|\bme (estafaron|enganaron|robaron)\b.{0,60}\b(miedo|desconfi\w+|recel\w+)\b"));
    R.is_match(&t) && !t.contains("estafaron") && !t.contains("enganaron") || le_paso_en_otro_lado(&t) && LE_PASO.is_match(&t)
}

/// «¿Cuál me recomienda?», «¿cuál es mejor?».
pub fn pide_consejo(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b(cual|que|cuales) (\w+ )?(me |nos |le |les )?(recomiend\w*|recomendari\w*|aconsej\w*|convien\w*|convendria\w*|sugier\w*)\b|\bcual (de .{1,16} )?(es|seria|esta|sale|saldria) (el |la )?(mejor|mas buen[oa])\b|\b(recomiend[ae]me|aconsej[ae]me)\b|\bcual (me llevo|me compro|compraria usted|escogeria usted)\b|^ ?(y |pero |amigo )*que tal (sale|salen|salio|resulta|anda)\b|\bcomo asesor\b|\b(digame|dime|diga) la verdad\b|\b(sale|sera|saldra|es) (muy |bien )?buen[oa] ?(carr\w+|auto|compra|opcion|modelo)?[ ?!.]*$|\b(me conviene|vale la pena)\b|\b(que me dice|que opina|que piensa|que tal le parece|que dice usted|su opinion) (de |del |sobre |de la )?(ese|esa|este|esta|el|la|los|las|usted)?\b|\bes (un )?(buen|buena|bueno) (auto|carro|carrito|vehiculo|maquina|opcion|compra)\b|\b(es|sera|seria) mejor (el|la|ese|esa|este|esta|un)\b|\bvale la pena\b|\bme conviene\b|\bentre (esos|estos|los) dos\b.{0,20}\b(cual|mejor)\b")
    });
    // «Es mejor el lunes» habla del día.
    let t = normalizar(texto);
    R.is_match(&t) && !["lunes", "martes", "miercoles", "jueves", "viernes", "sabado", "domingo", "manana"].iter().any(|d| t.contains(&format!("mejor el {d}")))
}

/// «Ese tiene un golpe de aquel lado», «está chocado ahí»: ve un detalle en la foto y lo dice, sin preguntar qué es (un cliente real, 24-dic).
pub fn ve_un_dano(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b(tiene|veo|se ve|se le ve|noto|esta|viene) (un |una |ese |esa |este |esta |unos |algo |medio |bien |como )*(dano|danad[oa]|golpe|golpead[oa]|golpecito|choque|chocad[oa]|ray[oa]n\w*|rayad[oa]|abollad\w*|deterioro|deteriorad[oa]|oxido|oxidad[oa]|hundid[oa]|topad[oa]|despintad[oa]|parchad[oa]|roto|rota|trizad[oa])\b")
    });
    R.is_match(&normalizar(texto)) && !texto.contains('?') && !pregunta_por_un_dano(texto)
}

/// «Está chocado el Golf», «tiene golpes»: lo pregunta, aunque no ponga el signo. Contestarle «sí, por eso el precio» era inventarle un choque (cimientos, 25-dic).
pub fn pregunta_por_un_dano(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"^ ?(y |pero |oiga |amigo |disculpe |hola |una pregunta |ese |ese carro |el carro )*((el|la|ese|esa|este|esta) (\w+ ){1,3})?(no )?(esta|tiene|viene|ha sido|fue|es) (un |una |algun |alguna |algo |unos |medio )*(dano|danad[oa]|golpe|golpead[oa]|choque|chocad[oa]|ray[oa]n\w*|rayad[oa]|abollad\w*|oxid\w*|topad[oa]|roto|rota)\w*")
    });
    static LO_VE: LazyLock<Oido> = LazyLock::new(|| oir(r"\b(ahi|aqui|aquel|lado|adelante|atras|puerta|guardafango|parachoque\w*|capot|foto|fotos|se ve|veo)\b"));
    let t = normalizar(texto);
    R.is_match(&t) && (texto.contains('?') || !LO_VE.is_match(&t))
}

/// «Una foto de lo interno», «cómo está por dentro», «el motor»: lo que las fotos del catálogo casi nunca enseñan.
pub fn pide_verlo_por_dentro(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b(foto|fotos|fotito|fotitos|imagen|imagenes|ver|verle|vista|vistas|muestr\w+|ensen\w+)\b.{0,30}\b(interno|interna|interior|adentro|por dentro|tablero|asientos?|tapiceria|motor|maletero|cajuela|cabina por)\b|\bpor dentro\b")
    });
    R.is_match(&normalizar(texto))
}

/// «¿Qué otro tiene parecido?», «algo similar».
pub fn pide_parecidos(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| oir(r"\b(parecid[oa]s?|similar|similares|del mismo estilo|de ese estilo|por el estilo)\b"));
    R.is_match(&normalizar(texto))
}

/// «Es para mi hija que está aprendiendo», «algo para trabajar».
pub fn para_quien(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b(es|seria|sera|quiero|necesito|busco|algo|uno|carr\w+|auto|comprar) ((un )?(carr\w+|auto) )?((urgente\w*|bueno|barato|economico|ya|rapido|resistente) )?(para|pa) (mi (hij\w+|espos\w+|mama|papa|herman\w+|novi\w+|mujer|senora|familia|sobrin\w+|niet\w+|trabajo|negocio)|mis (hij\w+|papas|padres)|la (familia|universidad|ciudad|finca|carga)|el (trabajo|campo|diario)|trabajar\w*|taxi|uber|indrive|didi|aprender|andar|uso diario|carga|reparto|entregas|viajar|ir (al|a la|a mi|a) (trabaj\w+|universidad|u|oficina|colegio|clases|finca))\b|\best[ae]?y? aprendiendo a (manejar|conducir)\b|\b(mi|su|nuestro|seria el|es el) primer (carr\w+|auto|vehiculo)\b")
    });
    R.is_match(&normalizar(texto))
}

/// «¿Tiene un videíto?», «grábeme el motor». «Vi su video» cuenta de dónde llegó.
pub fn pide_video(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b(tiene|tienes|tendra|tendras|hay|mand\w+|envi\w+|pas\w+|pued\w+|podria\w*|gustaria|quisiera|quiero|necesito|regal\w+|haga\w*|hace\w*|un|unos|algun) (\w+ ){0,3}(videos?|videit\w+)\b|\b(grab(e|a|ar|eme|ame|arme|arlo|elo|emelo|amelo)|film(e|a|ar|eme|ame|arme|arlo|elo))\b")
    });
    static LO_VIO: LazyLock<Oido> = LazyLock::new(|| oir(r"\b(vi|viendo|visto|mire|miraba|salio|sale|aparece|publico|subio) (\w+ ){0,3}(videos?|videit\w+)\b|\b(en|del) (el |su |un )?(video|videit\w+)\b|\bvideollamada\b"));
    let t = normalizar(texto);
    R.is_match(&t) && !LO_VIO.is_match(&t)
}

/// «¿A qué número le llamo?», «¿le puedo llamar?»: va a llamar él.
pub fn a_que_numero(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\ba (que|cual) (numero|telefono|celular)\b|\b(cual es|me (da|das|regala|pasa|puede dar)) (su|tu|el|un) (numero|telefono|celular)\b|\b(le|te|lo) (llamo|marco|puedo (llamar|marcar))\b|\b(puedo|podria) (llamar|marcar)(le|te|lo)\b")
    });
    R.is_match(&normalizar(texto))
}

/// «¿Me puede llamar?»: quiere que lo llamen.
pub fn pide_llamada(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b(puede|puedes|podria|podrias|pudiera) (llamar|marcar)(me|nos)?\b|\bll[ae]m[ae](me|nos)\b|\b(una|hacemos una) (llamada|videollamada|llamadita)\b|\bme (llama|llamas|marca|marcas|llame|llamen|timbra|timbras)\b|\btimbr[ea](me|nos)\b|\b(puede|puedes|podria|podrias) timbrar(me|nos)?\b|\b(un|deme un|peguese un) timbrazo\b")
    });
    let t = normalizar(texto);
    // «Le doy un timbrazo»: llama él.
    R.is_match(&t) && !t.contains("atencion") && !a_que_numero(texto) && ![" le doy ", " le pego ", " le echo ", " te doy "].iter().any(|x| format!(" {t} ").contains(x))
}

/// «Lo converso con mi esposa», «déjeme ver con mi papá». «Voy a verlo con mi esposa» es una visita.
pub fn lo_consulta(texto: &str) -> bool {
    static R: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b((convers|consult|habl|coment|platic|pregunt|acord|analiz|digo|decir|aviso|avisar)\w*|(dejeme|dejame|deje|tengo que|toca|voy a) ver) (bien |primero |esto |eso |todo )?(con|a) (mi|mis|la|el) (espos\w+|marido|mujer|senora|papa|mama|papas|padres?|madre|herman\w+|hij\w+|novi\w+|pareja|familia|familiares|socio|jefe|suegr\w+|prim[oa]|cunad\w+)\b")
    });
    R.is_match(&normalizar(texto))
}

/// «¿Me puede esperar hasta que me paguen?»: lo quiere y le falta completar.
pub fn pide_que_lo_espere(texto: &str) -> bool {
    static ESPERE: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\bme (lo |la )?(puede|puedes|podria|podrias|pueden|pudiera) (esperar|aguantar|aguardar)\w*\b|\b(esper|aguant)(eme|ame|arme|emelo|amelo)\b|\bme (lo |la |le )?(guardan?|guarde|guardaria|separa|separaria)\b|\bme (lo |la )?(espera|espere|aguanta|aguante)s?\b")
    });
    static HASTA_TENER: LazyLock<Oido> = LazyLock::new(|| {
        oir(r"\b(fin de mes|fin de ano|quincena|me (pagan|paguen|depositan|depositen|sale el prestamo)|cobro|cobre|cobrar|sueldo|decimo|utilidades|liquidacion|reun\w+|complet\w+|junt\w+|consig\w+|plata|dinero|efectivo|prestamo|(una|unas|un par de|dos|2|tres|3|1) (semanas?|dias|mes|meses)|un mes|otro mes|proximo mes)\b")
    });
    let t = normalizar(texto);
    // «Hubo un problema con mi pago»: ya tiene un trato con una persona, no está apartando.
    let ya_trato = ["problema", "pago del", "la cuota", "le debo", "la reserva"].iter().any(|x| t.contains(x));
    // «Mitad ahora y mitad en enero», «el resto después»: tiene una parte.
    static POR_PARTES: LazyLock<Oido> = LazyLock::new(|| oir(r"\bmitad\b.{0,30}\b(mitad|resto|saldo|despues|luego|mes|enero|quincena)\b|\ben (dos|2|tres|3) (partes|pagos)\b|\b(el|lo que) (resto|saldo|falta) (en|a|para|despues|luego|el|la)\b"));
    ((ESPERE.is_match(&t) && HASTA_TENER.is_match(&t)) || POR_PARTES.is_match(&t)) && !ya_trato
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Lo que lo reconoce y las frases que prueban.
    type Casos = [(fn(&str) -> bool, &'static [&'static str]); 35];

    #[test]
    fn reconoce_lo_que_un_vendedor_contesta() {
        let si: Casos = [
            (perdio_los_mensajes, &["no alcance a verlos se me borro todos los chats", "se me borraron las fotos", "se me reinició el whatsapp", "cambié de celular", "borré el chat sin querer", "ya no me salen las fotos", "se me perdió el catálogo"]),
            (ve_un_dano, &["Ese tiene un golpe de aquel lado", "está chocado de ese lado", "veo que está rayado", "el corsa tiene ese deterioro"]),
            (pide_verlo_por_dentro, &["me regala una foto de lo interno del renolt", "mándeme fotos del motor", "quiero ver los asientos", "una fotito del tablero"]),
            (lo_quiere_escrito, &["mejor por escrito porfa", "me puede explicar por escrito", "no puedo oír audios", "escríbame mejor"]),
            (llega_tarde, &["voy a llegar un poquito tarde", "me demoro unos 20 minutos", "hay mucho tráfico amigo", "llego un poco atrasado"]),
            (sigue_ahi, &["seguro lo tiene todavía?", "para no ir en vano", "todavía lo tiene?", "no lo han vendido?"]),
            (precio_real, &["los precios del anuncio son de verdad?", "ese precio es de verdad?"]),
            (desconfia, &["no es estafa?", "es seguro el pago? dicen que a veces no cumplen", "es de comfianza?", "son de confianza?", "no me vaya a estafar"]),
            (pide_consejo, &["usted cómo asesor qué me dice sobre ese renault, es buen auto o es mejor el corsa", "vale la pena ese carro?", "qué opina del twingo", "kual me recomienda", "cuál me recomienda?", "qué carro me conviene", "cuál de los dos es mejor?", "recomiéndeme uno"]),
            (pide_parecidos, &["qué otro tiene parecido", "tiene algo similar?"]),
            (para_quien, &["es para mi hija que está aprendiendo a manejar", "busco algo para trabajar", "sería mi primer carro"]),
            (pide_video, &["tiene bideo del carro", "tiene un videito?", "quisiera ver un videito de ese carro", "me puede mandar un video", "grábeme el motor"]),
            (a_que_numero, &["a qué número le llamo?", "le puedo llamar?", "me da su número"]),
            (pide_llamada, &["me puede yamar", "me puede llamar?", "llámeme por favor", "una llamada mejor"]),
            (lo_consulta, &["lo converso con mi esposa", "déjeme ver con mi papá", "le comento a mi esposo y le aviso", "tengo que hablarlo con la familia"]),
            (pide_que_lo_espere, &["me puede esperar hasta fin de mes?", "me lo espera unas dos semanas", "espéreme que me paguen"]),
            (le_parece_caro, &["sta muy karo", "no m alcansa", "está bonito pero caro", "ando corto de plata", "está muy caro", "uy no me alcanza", "carísimo", "se me sale del presupuesto"]),
            (quien_vende, &["usted es el dueño o es patio?", "por qué lo vende?", "es dueño directo?"]),
            (pide_envio, &["ase envios a guayakil", "hacen envíos?", "me lo entregan en Loja?", "soy de Ambato, me puede enviar?"]),
            (pide_requisitos, &["qué documentos necesito para comprar?", "cuáles son los requisitos"]),
            (no_se_acuerda, &["no recuerdo haber escrito", "yo no le he escrito", "de dónde sacó mi número?"]),
            (equivocado, &["número equivocado", "se equivocó de número"]),
            (encontro_cerrado, &["ayer fui i estava serrado", "ayer pasé y estaba cerrado", "fui el sábado y no había nadie"]),
            (no_le_gusto, &["ya lo vi, está muy oxidado", "no me convenció"]),
            (pregunta_si_es_usado, &["todos son usados?", "es nuevo?"]),
            (le_escribe_otro, &["mi esposo le escribe", "mi papá le va a llamar"]),
            (senala_uno, &["el segundo", "ese", "el de arriba por favor", "ese me gusta"]),
            (se_lo_lleva, &["me lo llevo", "trato hecho", "listo lo compro"]),
            (habla_de_pago, &["a qué cuenta le deposito?", "ya le hice la transferencia", "le envío el comprobante", "me da el número de cuenta"]),
            (quiere_probarlo, &["se puede probar?", "puedo dar una vuelta en el carro?"]),
            (ya_lo_vio, &["ayer fui a ver el forsa", "el sábado estuve en su patio"]),
            (le_hallo_algo, &["mi mecánico dice que tiene una fuga", "le vi que bota aceite", "le vi un golpe", "tiene un ruido"]),
            (nos_recuerda, &["pero usted me dijo que tenía fuga de aceite", "no que estaba dañada la caja?", "me comentaron que toca arreglarle el motor"]),
            (nadie_le_contesta, &["nadie me contesta", "por qué no me responden"]),
            (otra_forma_de_pago, &["aceptan cheque?", "y con paypal?"]),
        ];
        for (n, (es, frases)) in si.iter().enumerate() {
            for t in *frases {
                assert!(es(t), "{n}: «{t}»");
            }
        }
        let no: Casos = [
            (perdio_los_mensajes, &["se me hizo tarde", "me gustaron las fotos", "quiero cambiar de carro", "cambié de opinión", "se me fue la plata", "perdí el bus"]),
            (ve_un_dano, &["tiene algún golpe?", "está dañado el compresor?", "tiene aire", "me gusta ese"]),
            (pide_verlo_por_dentro, &["mándeme fotos", "qué motor tiene", "quiero ver el carro"]),
            (lo_quiere_escrito, &["le escribo mañana", "escríbame", "ya le escuché el audio"]),
            (llega_tarde, &["voy en la tarde", "llego más tarde", "voy el sábado en la tarde", "hoy en la tarde paso"]),
            (sigue_ahi, &["lo tiene en rojo?", "tiene fotos?", "no lo vendo"]),
            (precio_real, &["qué precio tiene?", "me da el precio de verdad me interesa"]),
            (desconfia, &["me estafaron en otro patio", "quiero verlo en serio"]),
            (pide_consejo, &["es mejor el sábado", "es buen precio?", "cuál es el precio?", "cuál tiene?", "me interesa el mejor"]),
            (pide_parecidos, &["qué otro tiene?"]),
            (para_quien, &["es para parte de pago", "Tu Primer Carro", "para mañana", "es para el cambio"]),
            (pide_video, &["vi su video en tiktok", "vengo del video", "sale en el video que subió"]),
            (a_que_numero, &["qué número de chasis tiene", "a qué hora le caigo"]),
            (pide_llamada, &["me llama la atención", "ya le escribo"]),
            (lo_consulta, &["voy a verlo con mi esposa", "voy con mi esposa el sábado", "mi esposa quiere uno rojo"]),
            (pide_que_lo_espere, &["hubo un problema con mi pago, me puede esperar hasta fin de mes?", "me espera el sábado?", "espéreme unos minutos", "me puede esperar hasta las 6"]),
            (le_parece_caro, &["quiero un caro", "uno que no sea muy caro", "no me alcanza el tiempo"]),
            (quien_vende, &["fue taxi o es particular?", "es placa particular?", "vendo mi carro"]),
            (pide_envio, &["me envía fotos?", "lo puedo llevar hasta Loja", "me puede enviar la ubicación"]),
            (pide_requisitos, &["tiene los papeles?", "los documentos están en regla?"]),
            (no_se_acuerda, &["no recuerdo el modelo exacto", "le escribí ayer"]),
            (equivocado, &["creo que me equivoqué de modelo"]),
            (encontro_cerrado, &["a qué hora cierran?", "pasé por el patio y vi el rojo"]),
            (no_le_gusto, &["me gustó el rojo", "está oxidado?"]),
            (pregunta_si_es_usado, &["es nuevo el motor", "son usados"]),
            (le_escribe_otro, &["le escribo por mi esposo"]),
            (senala_uno, &["el corsa", "ese qué precio tiene", "el segundo cuánto cuesta"]),
            (se_lo_lleva, &["me lo llevo en 2500", "si me baja me lo llevo", "me lo llevo a mi mecánico"]),
            (habla_de_pago, &["de cuánto es el pago?", "cuenta de facebook", "me doy cuenta"]),
            (quiere_probarlo, &["puedo probar suerte otro día", "ya lo probé"]),
            (ya_lo_vio, &["ayer vi su anuncio", "el sábado voy a verlo"]),
            (le_hallo_algo, &["voy con mi mecánico", "bota aceite?", "Ese tiene un golpe de aquel lado", "tiene óxido abajo"]),
            (nos_recuerda, &["me dijo que vaya mañana", "mi mecánico me dijo que tiene una fuga", "tiene fallas?", "me dijo que es automático"]),
            (nadie_le_contesta, &["pésima atención, nadie me contesta", "ya me contestaron", "me puede contestar algo"]),
            (otra_forma_de_pago, &["ya le hice la transferencia", "con tarjeta?"]),
        ];
        for (n, (es, frases)) in no.iter().enumerate() {
            for t in *frases {
                assert!(!es(t), "{n}: «{t}»");
            }
        }
    }
}
