//! Palabras que delatan cada intención, ajustadas con la forma en que escribe la gente. Se comparan con el texto en minúsculas y sin tildes.

use crate::Intencion::{self, *};

#[rustfmt::skip]
pub(crate) const REGLAS: &[(Intencion, &str)] = &[
    (Disponible, r"\b(disponib\w*|en venta|sigue (a la venta|vigente)|(todavia|aun) (lo|la|el) (tiene|vende)|(lo|la) (tiene|tienes|tienen) (todavia|aun|ahi)|(ir|venir|viajar) en vano|(si )?tienen? (el|la|los|las) (modelo )?\w+|aun tiene (el|la)|ya (lo|la|se|esta) vend\w+|ya vendio)\b"),
    (Precio, r"(\bpre[cs]ios?\b|\bcuanto (cuestan?|valen?|esta|es|sale|piden?|seria|le pone|pides?|quieres?|quiere|vendria|por (el|la|ese|esa))\b|\bvalor\b|\b(en|a) (cuanto|como)\b|\bcosto\b|\$ ?\d)"),
    (Credito, r"\b(credito|financ\w*|cuotas?|entrada|mensualidad\w*|a plazos|con (el |un )?banco|prestamo|quedar pagando|pagar (en|por) partes)\b"),
    (Contado, r"\b(contado|efectivo|cash|tarjetas?|diferir|formas? de pago|como (es|seria|hago|hacemos|haria|hariamos|se hace|manejan|realizo) (el |para |con el |lo del )pag\w*|como (le |se |te )?(pago|paga|pagaria)|transferencia)\b"),
    // «Cojen otros vehículos por pago?», «aceptan motos en parte de pago».
    // «¿Cuánto me demoro del aeropuerto?», «¿qué tan lejos queda?»: lo dice el mapa.
    (Ubicacion, r"\b(cuanto (me )?(demoro|tardo|se demora)|cuanto tiempo (es|hago|hay|se hace|me toma|toma)|que tan lejos|a que distancia|queda cerca de|esta cerca de)\b"),
    (Vende, r"\bcuanto (me )?(cobran|cobra|cobras)( ustedes| usted)?[ ?!.]*$|\b(cuanto|que) (es|cuesta) la comision\b"),
    // «Aceptan carro como entrada», «mi carro por el Sentra y le pongo la diferencia», «le doy dos mil encima».
    (Cambio, r"\b(acept\w+|recib\w+|cog\w+|coj\w+|toman?|puedo dar|doy) (un |el |mi |otro )?(carro|auto|vehiculo|moto|camioneta) (como|de|por|en) (la )?entrada\b|^ ?(y |entonces |le cambio )?mi (carro|auto|moto|camioneta|vehiculo) (por|x) (el|la|un|una|ese|esa|su)\b|\b(doy|pongo|aumento|completo|anado) (encima|la diferencia)\b|\b(doy|pongo|aumento) (unos )?\$? ?\d[\d.,]*( mil)? (encima|de encima)\b|\b(recib\w+|acept\w+|cog\w+|coj\w+|toman?) (otro|un|una|otra|mi) (carr\w*|auto|vehicul\w*|moto|camioneta)[ ?.!]*$|\b(quisiera|quiero|puedo|podria|me gustaria) (dar|entregar|dejar) (el mio|la mia|mi (carro|auto|moto|camioneta))\b"),
    // «Tengo un Aveo 2008, lo quiero cambiar»: ofrece el suyo.
    (Cambio, r"\b(lo|la) (quiero|quisiera|deseo|pienso|busco) cambiar\b|\b(quiero|quisiera|deseo|busco|me gustaria) cambiar(lo|la| el mio| la mia| mi (carro|auto|moto|camioneta|vehiculo))\b"),
    // «¿Me lo tiene listo para el lunes?»: pone el día.
    (Visita, r"\b(me |nos )?(lo|la|los|las) (tiene|tienen|tienes|tenga|tengan|ten|deja|dejan|tendria|tendrian) (listo|lista|listos|listas|preparad[oa]|lavad[oa])\b.{0,12}\b(para|el|manana|hoy)\b"),
    // «¿Me baja algo del Forsa?», «el Forsa en 2.500 le doy».
    (Negociable, r"\b(me |nos |le )?(baja|bajan|bajas|bajaria|rebaja|rebajan|quita|quitan) (algo|un poc\w+|unos|alguito|cualquier cosa)\b"),
    (Oferta, r"\b(en|a|por) (unos )?(\$ ?)?(\d{3,}|\d[\d.,]*( ?mil\b|\.\d{3})) (se |te )?(le |lo |la )?(doy|ofrezco|pago|llevo|compro)\b"),
    (Papeles, r"\b(papeleo|tramites?|todo (en regla|legal|en orden)|contratos?)\b"),
    (Contado, r"\b(diners|visa|mastercard|american express|datafast|payphone)\b"),
    // «¿Cambia por una moto?», «quisiera dar el mío».
    (Cambio, r"\bcambi(a|an|as|aria|arian|en|amos) (por|con|x) (un|una|mi|otr[oa])\b|\b(dar(les?)?|doy|daria|entregar|entrego|dejar|dejo|poner|pongo) (el mio|la mia|lo mio)\b"),
    (Cambio, r"^ ?(y |pero |entonces |mas o menos |como )*cuanto (pagan|pagarian|dan|darian|ofrecen|ofrecerian)[ ?!.]*$"),
    // «¿Cuánto me dan?», «¿en cuánto me la valoran?»: por lo suyo. «¿Cuánto valoran esa?», ante una foto nuestra, pregunta por la nuestra.
    (Cambio, r"\bcuanto (me |nos |la |lo |me la |me lo )(dan|darian|valoran|valorarian|valoraria|reconocen|reconocerian|reconoceria|ofrecen|pagan|pagarian|cogen|reciben)( (por|de) (mi|la|el|ella|esa|ese)\b.*)?[ ?!.]*$"),
    (Cambio, r"\b((co[gj]en?|cogeria\w*|recib\w+|acept\w+|toman?|agarran?) (tambien )?(otr[oa]s? |un |una |mi )?(vehicul\w*|carr\w*|aut\w*|mot\w*|camionet\w*)( \w+){0,2} (pago|parte)|(por|en|como) (parte de|forma de) pago)\b"),
    // «cambio» solo no basta («cambio de aceite», «cambio de llantas»): se exige una frase de canje.
    (Cambio, r"\b((acept\w+|recib\w+|reciba?me) (est[ae]|mi|mis) (moto\w*|carr\w*|aut[oi]\w*|camionet\w*|vehicul\w*|furgonet\w*|camion\w*|cuadr\w*|yamaha|honda|suzuki|kawasaki|bajaj|tvs|ktm)|(acepta|aceptan|recibe|reciben|hace|hacen|hacer|toma|toman|haria|harian) (el |un |mi )?cambio|cambio (por|con) (mi|un|una|cambio)|(pronto|seria|tal vez|mejor) un cambio|(acept\w+|recib\w+|reciba?me|coge\w*|toma\w*|valor\w+|comer\w+) (una? |el |la |mi |mis |de |esta |las )*(moto|motito|motos)|parte de pago|permuta\w*|avalu\w*|tasa(r|rlo|rla|cion)|cuanto (me )?(dan|darian|reconocen|reconocerian|pagan|pagarian) (por|x) (mi|el|la)|recibe (carro|auto|vehiculo|camioneta|moto)|(mi|un) (carro|auto|camioneta|moto) (como|en) parte|le cambio|cambio por cambio|pelo a pelo|(en )?cuanto (se |me |le |la |lo |nos )*(valor(a|an|aria|arian|arias|ariamos)|pondrian?|tasan?)|(se )?l[ea]s? encim\w+|(doy|daria|dejo) (mi|un|una) (carro|auto|camioneta|moto)|(carro|auto|camioneta|moto) para (dar|cambio)|reciben? (mi |un |una )?(carro|auto|vehiculo|camioneta|moto)|(tengo|doy|dar) (una?|mi|\d) (moto|motito)s?)\b|^ ?cambios?[ ?]*$"),
    (Negociable, r"\b((de|deme|dame|echeme|eche|dele) (la |una )?(mano|manito)|(ayud|colabor)[ea]me (con el precio|con algo|un poco|en el precio|a tener|para tener|a comprar)|(hacer|hagamos|hacemos) (el )?(negocio|trato)|dejemos?l[oa]s? (asi|en|por)|cerremos|negociable|rebaj\w*|descuento|ultimo precio|precio (tope|final)|negociar\w*|se bajen?|(no )?(me |se )?(lo|la) dej(a|as|an|arian?)|(lo|el|al) ultimo|lo menos|nada menos|(lo|el) minimo|conversable|(en|hasta|a) cuanto (me )?(lo |la )?(deja|dejas|dejan|da|daria|baja|bajas|dejaria)|(puede|pueden|puedes|podria|podrian) (bajar|rebajar|mejorar)(le|me|lo)?( algo| un poc\w+| el precio| mas)|(bajar|baj[ea])(le|me) (algo|un poc\w+|mas|el precio))\b"),
    (Fotos, r"\b(fot(o|ito)s?|imagen\w*|videos?|mas fotos)\b"),
    (Tecnico, r"\b(kilometraje|km|cilindraje|transmision|automatic\w*|4 ?(x|por) ?[24]|(doble |que |la )?traccion|cuantas puertas|(es|son|sera|seria|viene) (de |con |en )?\d puertas?|doble transmision|diesel|gasolina|kilometros|kms|recorrido|caracteristicas|ficha tecnica|(de |del )?q(ue)? (anos?|color|modelo|version)|es (un |una |el |la )?(carrito |carro |auto |camioneta )?(gris|plom[oa]|blanc[oa]|negr[oa]|roj[oa]|azul|platead[oa]|verde|amarill[oa]|dorad[oa]|beige)|ano del?|aire acondicionado|(con|tienen?|traen?|y el) aire|servofreno|usad[oa] o nuev[oa])\b|^ ?(y )?(el )?(ano|color|modelo)[ ?]*$"),
    (Estado, r"\b(por ?que (es |esta |lo venden |lo vende |lo dan |lo da )?(tan|asi de) (barat|economic|bajo)\w*|motor|caja|corona|(en que|buen|mal) estado|fallas?|(que|algun) detalles?|detalles (tiene|del)|llantas|choques?|chocad[oa]|reparad[oa]|pintura|mecanic\w*|esta bueno|a toda prueba|(le |me )?suena (algo|raro|feo|mal)|(le |lo |la )?han (cambiado|reparado|arreglado) \w+|(seguro|segurito|de ley) (que )?(algo tiene|tiene algo)|tiene algo (malo|raro|feo|danado))\b"),
    // «De dónde es la plata P» (sic): de qué provincia es la placa.
    (Papeles, r"\b(papeles|a nombre (de(l| la| los)?|suyo|tuyo|propio)|(esta|sale|es|sigue) a (su|tu) nombre|a mi nombre|de quien es (el|la|este|ese|esa) (carr\w*|aut\w*|vehicul\w*|camionet\w*|moto\w*)|propietari\w*|traspas\w+|revision|documentos|placas?|duenos?|notari\w*|que provincia|de donde es (la|el) (plata|placa|carro|auto|moto|vehiculo))\b"),
    (Garantia, r"\b(garantia|garantiza|estafa\w*|confiables?|(es|son|entregas?) segur[oa]s?|pierden? (el |su )?dinero|(precios|anuncios) (son )?reales)\b"),
    (Prueba, r"\b(prueba de manejo|probar(lo|la)?|manejar(lo|la)?|test drive)\b"),
    (Visita, r"\b((me |te )?l[oa] (separa|aparta|guarda|reserva)s?|(separ|apart|guard|reserv)eme(lo|la)|ver(lo|la)|ir a ver|paso (a ver|manana|hoy)|visita(r|nd)\w*|(ahi|alla) (estoy|estare|estaremos|nos vemos)|(estoy|estare|estaremos) (ahi|alla)|(le|lo|les) visit[oa]|(estoy|ya) afuera|en (unos )?\d+ (minut\w+|horas?|horitas?) (llego|estoy)|en (una|1) (hora|horita) (llego|estoy)|acercar(me|nos)|ya bajo|(irnos|ir) .{0,20}a ver|cita|agendar|reservar|separar(lo|la)?|apartar(lo|la)?|voy (para alla|manana|hoy)|nos vemos|puedo (ver|ir|pasar)|se puede ver|quiero ver (el|la)|ya (llegue|voy|estoy llegando)|en camino)\b"),
    (Ubicacion, r"\b(ubicacion|ubicad[oa]s?|donde (estan?|quedan?|es (el |su )?(patio|local|negocio|lugar)|se (ubican?|encuentran?))|direccion|en que (sector|parte|ciudad)|de que ciudad|como (llego|llegar)|donde (se |lo |la |los |las |les |le )*(puede[ns]?|puedo|podemos|podria|podriamos) (ver|ir|visitar|encontrar|revisar|mirar|acercar)\w*|donde (lo|la|los|las) (veo|vemos|reviso|revisamos|miro|miramos|pruebo|probamos|tienes?|tienen|encuentro)|(lo |la |me |nos )*(pueden?|puedes|podrian?|podrias) (traer|llevar)(me|nos)?(lo|la)? (a|aca|aqui|hasta)|(trae|llev)(rlo|rla|rmelo|rmela|n) (a|hasta) (mi |la )?(casa|domicilio|trabajo|oficina)|a domicilio|a donde (voy|vamos|(tengo|hay) que ir|me acerco)|(el|su) (local|patio) (queda|esta)|donde (tiene|tienen) (el|su) (local|patio))\b"),
    // «Donde es», «y dónde queda eso?», y nada más.
    (Ubicacion, r"^ ?(y |amigo |pero |en |de )*donde (es|esta|estan|queda|quedan|seria|son)( eso| esto| el lugar| el local| ubicados?)?[ ?!.]*$"),
    // «Los feriados trabajan», «¿abren el domingo?».
    (Horario, r"\b(feriados?|domingos?|sabados?|fin(es)? de semana) (tambien )?(trabajan?|abren?|atienden?|hay atencion|estan abiertos)\b|\b(trabajan?|hay atencion|estan abiertos) (el |los |en |en los )?(feriados?|domingos?|sabados?|fin(es)? de semana)\b"),
    (Horario, r"\b(horarios?|atiende[ns]?|abren|abierto|cierran|hasta que hora|que hora (le|te|les) (queda|conviene|parece|sirve)|a que hora (puedo|podria|podemos) (ir|pasar|llegar))\b"),
    (Catalogo, r"\b((ha|han|te ha|le ha) llegado (algun|algo|otro|otros|mas|nuevo)\w*|(algun|algo|otro) (carr\w*|aut\w*|vehicul\w*|modelit\w*)? ?nuevo|catalogo|que (carros|autos|vehiculos) tiene\w*|pdf|portafolio|(lista|listado) de (carros|autos|vehiculos)|(los |sus )modelos|modelos de (carros|autos|vehiculos)|que mas (tiene\w*|hay)|(otras|mas) opciones|que (opciones|modelos) (tiene\w*|hay)|otr[oa]s? (carro|auto|vehiculo|camioneta)s?|(mas|otros|otras) (carr|aut|vehicul|camionet|model)\w*|(algo|uno) mas barato)\b"),
    // «Deje ver modelos», «muéstreme los carros», «qué tiene para ofrecer».
    (Catalogo, r"\b((ver|veo|vea|viendo|muestr[ae](me)?|mostrar(me)?|ensen[ae](me)?|mande(me)?|envie(me)?|pase(me)?) (los |las |sus |mas |otros |otras |que |algunos |unos |todos los )?(modelos|carros|autos|vehiculos)|que (mas |otros |otras )?(modelos|carros|autos|vehiculos) (hay|tiene\w*|tienes|maneja\w*|vende\w*|estan)|que (mas |cosas )?tienen? (para (ofrecer|vender|la venta)|de venta|en venta|disponible)|(mas|otros|otras) (modelos|opciones|alternativas))\b"),
    // «Ola ya listo enbiemelas»: acepta que se las manden.
    (Fotos, r"\b(en[vb]i[ea]me?l[ao]s?|mand[ea]me?l[ao]s?|pas[ea]me?l[ao]s?|en[vb]iem?el[ao]s?|mandem?el[ao]s?|pasem?el[ao]s?|quiero verlas|a ver las fotos|si las fotos)\b"),
    (Interes, r"\b((este|esta|ese|esa|estos|estas|esos|esas|dos|tres|2|3) (si )?(lo |la |los |las )?quiero|(lo|la) quiero|me interesa|interesad[oa]|informacion|info|mas detalles|quisiera saber)\b"),
    (Despues, r"\b((solo |estoy |solo estoy )?(mirando|viendo) (nomas|no mas|gracias|por ahora)|solo (mirando|viendo)|estoy ahorrando|(ya |ahorita |ahora )(los |las |lo |la |le |te )?(reviso|veo|miro)|ya no (estoy )?busc(o|ando)|ya deje de buscar|(por|de|en) (el |este |lo )?(ahora|momento|pronto) (ya )?no|(ahorita|ahora) no gracias|luego|despues|mas adelante|otro dia|lo pienso|(voy a|dejeme) pensar\w*|(le|te) (aviso|confirmo)|estoy (viendo|averiguando|mirando|revisando)|(ya )?lo voy a (ver|verificar|revisar|mirar|analizar|pensar)|ahorita no|solo (preguntaba|estoy preguntando))\b"),
    (Descarte, r"\b(ya compre|ya (me |lo |la )?(consegui|adquiri|compramos|conseguimos)|(me |lo |la )?compre (ya|en otr[oa] (lado|parte|patio|lugar|sitio))|ya (lo|la) compre|no gracias|no me interesa|ya no (me interesa|quiero)|no estoy interesad[oa])\b"),
    (Tipo, r"\b(busco|buscando|quiero|quisiera|necesito|me gustaria|tienen?|hay) (un |una |algun |alguna |algo )?(?:carr(?:o|ito)s?|autos?|vehiculos?|camionetas?|motos?|jeeps?|suvs?|sedan(?:es)?|hatchbacks?)\b|\bpara (el |mi |la |mi )?(trabaj(o|ar)|familia|taxi|uber|uso diario)\b|\balgo (economico|familiar|barato)\b|\b(carr|aut|vehicul|camionet|moto)\w* (mas )?(economic|barat)\w*|\b(los |las |unos |algo )?(mas )?(economic|barat)[oa]s?( (carr|aut|vehicul|camionet|moto)\w*)?[ .!?]*$|\bprimer (carr(o|ito)|auto|vehiculo)\b|\bno (tan|muy|muy muy) car[oa]s?\b|\bque sea (automatico|manual)\b|^ ?(una? )?(camioneta|jeep|suv|sedan|hatchback)[ .!]*$"),
    // «Ya le escribo», «cuando salga del trabajo veo las fotos», «estoy trabajando»: no se le apura.
    (Despues, r"\b(estaremos|estamos) en contacto\b"),
    // «Ya los voy a revisar», «en este momento los verifico».
    (Despues, r"\b(ya |ahorita |ahora )?(lo|la|los|las|lod|le) (voy a (verificar|revisar|chequear|mirar|leer)|verifico|reviso)\b"),
    (Despues, r"\b((ya|ahi|luego|mas tarde|al rato|en un rato|en la noche|a la noche|enseguida|despues) (le |te |les )?(escribo|confirmo|aviso|comunico|contesto|respondo|marco)|(que|cuando|apenas|en cuanto) (salga|llegue|termine|pueda|me desocupe|tenga (tiempo|chance|un tiempo)|este en (la )?casa) .{0,40}(veo|reviso|miro|escribo|aviso|confirmo|contesto|hablo|comunico)|(estoy|ando|sigo) (trabajando|en el trabajo|manejando|ocupad[oa]|en una reunion)|voy a (consultar|conversarlo|hablarlo|comentarlo|ver con))\b"),
    // «¿Cuál me recomienda?»: primero hay que saber qué necesita.
    (Tipo, r"\b(cual|que) (me )?(recomiendas?|aconsejas?|conviene|sugieres?|sugiere|recomendaria)\b"),
    (Despues, r"\b(hoy|manana|esta semana|estos dias|por ahora|ahorita) no (puedo|voy a poder|alcanzo)|no (puedo|alcanzo|voy a poder) (hoy|manana|esta semana|estos dias|todavia|ahorita)\b"),
    // «Cuál tiene», «qué hay»: pregunta qué hay.
    // «Cambio mi Aveo por la Wingle, ¿cuánto encima?».
    (Cambio, r"\bcambio (mi|el|la) [a-z0-9 ]{2,24}? (por|x) (el|la|su|ese|esa|este|esta|un|una)\b|\bcuanto (de |seria |me piden |pide |piden )?(de )?encima\b|\bencima cuanto\b|\b(con|doy|entrego|dejo|pongo) (la|mi|el) (moto|carro|auto|camioneta|vehiculo) y (una parte|algo|parte|efectivo|dinero|la diferencia|el resto|plata)\b"),
    // «Tengo un Corsa 2006, ¿lo cambiaría por el Captiva?».
    (Cambio, r"\b(lo|la|se lo|se la|me lo|me la) (cambi(o|a|as|an|aria|arian|amos|ariamos)|dari?a|doy) (por|x) (el|la|su|un|una|ese|esa|otro)\b"),
    // «¿Tienes automáticos?», «¿hay manuales?»: busca uno así.
    (Tipo, r"\b(tiene[ns]?|hay|busco|quiero|necesito|algun|venden?|maneja[ns]?) (carr\w+ |autos? |vehiculos? |alguno |uno )?(automatic[oa]s|manuales|automatic[oa])[ ?!.]*$"),
    // «Uno que no gaste mucho», «el más económico en gasolina».
    (Tipo, r"\b(economic[oa]s?|ahorrador\w*|rendidor\w*|barat[oa]s?) (en|de|con la) (gasolina|combustible)\b|\bque (no )?(gast[ae]n?|consum[ea]n?) (mucho|poco|menos|demasiado|tanto)\b|\bmenos (gastan?|consumen?)\b"),
    // «¿La Cheyenne funciona?», «¿prende?», «¿está operativo?»: cómo está.
    (Estado, r"\b(el|la|ese|esa|este|esta|carr\w+|auto|camioneta|moto|si|ya|todavia|aun) (\w+ )?(funciona|prende|enciende|arranca|camina|rueda|anda)( bien| normal| solo)?[ ?!.]*$|\besta(n)? (operativ[oa]s?|andando|funcionando|rodando)\b|\b(prende|enciende|arranca|anda|camina|funciona|frena|rueda) (bien|normal|rapido|a la primera|sin problemas?)\b"),
    // «¿Tienen local?», «¿por dónde es?».
    (Ubicacion, r"\bpor donde (es|queda|quedan|estan?)\b|\b(tienen?|hay|cuentan con|es|son) (un |una )?(local|patio|oficina|tienda|lugar)( fisic[oa])[ ?!.]*$|\b(tienen|cuentan con) (un |una )?(local|patio|oficina)\b|\bdonde (los|les|le|lo) (encuentro|busco|ubico)\b"),
    // «¿Se puede ir el domingo?».
    (Visita, r"\bse puede (ir|pasar|visitar|acercar|llegar)(l[oa]s?)?\b"),
    // «Algo parecido»: busca otro así.
    (Tipo, r"\b(algo|uno|una|otro|otra|alguno|alguna) (mas o menos )?(parecid|similar|semejant)[a-z]*\b|\b(algo|uno|otro) (de ese|del mismo) (estilo|tipo|porte|tamano)\b"),
    // «Estoy viendo el live»: viene de ahí.
    (Interes, r"\b(estoy|estaba|estamos|le estoy|los estoy|ando|aqui) (viendo|mirando|en) (el |su |tu |un |la )?(live|en vivo|vivo|tik ?tok|transmision)\b"),
    // «Mándame todo otra vez», «vuelve a pasarme los carros».
    (Catalogo, r"\b(mand|pas[ae]|envi|muestr|ensen|compart|reenvi)[a-z]*( me| nos)? (todo|todos|todas|todito)( (lo|los|las|el) .{0,24})? (otra vez|de nuevo|nuevamente)\b|\b(otra vez|de nuevo|nuevamente) (todo|todos los (carr|aut|vehicul)\w*|el catalogo)\b|\bvuelv(e|a|es) a (mandar|pasar|enviar|mostrar)(me|nos)? (todo|todos|los (carr|aut|vehicul)\w*|el catalogo)\b"),
    // «Mándame todo», «páseme todos los que tenga», «qué más tienes».
    (Catalogo, r"\b(mand|pas[ae]|envi|muestr|ensen|compart)[a-z]*( me| nos)? (todo|todos|todas|todito)( (lo|los|las|el) .{0,30})?[ .!?]*$|\bque (mas|otros|otras) (carr[a-z]* |autos |modelos )?(tienes?|tienen|hay|tendra|tendras)\b|\btodo lo que (tenga|tengas|tiene|tienes|hay|haya)\b"),
    (Catalogo, r"^ ?(y |claro |a ver )*(cual|cuales) (mas )?(tienes?|tienen|hay)[ .?!]*$"),
    // «Algo automático»: dice cómo lo quiere, no pregunta por uno.
    (Tipo, r"\b(algo|alguno|alguna|uno|una|carros?|autos?|cuales|otro) (que sea |que sean |son |es )?(automatic[oa]s?|manual(es)?|a? ?diesel)\b"),
    // «Un carro», y nada más: contesta a «¿en qué te ayudo?».
    (Tipo, r"^ ?(un|una|algun|alguna) (carr(o|ito)|auto|vehiculo|moto|motito)( por favor)?[ .!]*$"),
    // Quiere tratar con alguien, o que lo llamen. A quien pregunta si habla con un programa no se le dice que no.
    (Humano, r"\b((eres|es|sos|seras|es usted|usted es|hablo con|estoy hablando con|me (contesta|responde)) (un |una |el |la )?(robot|bot|maquina|contestador\w*|inteligencia artificial|respuesta automatica|asistente virtual)|(hablo|estoy hablando|converso) con (una persona|un humano|alguien)|(quiero|puedo|quisiera|necesito|prefiero|me gustaria|puede|comuni(ca|que)me|p[ae]s[ae]me|pon(me|game)) (hablar |comunicarme |conversar )?(con )(una persona|alguien|un asesor|un vendedor|el dueno|el encargado|un humano)|(me |nos )?(puede|puedes|podria|podrias) (llamar\w*|marcar\w*)|ll[ae]m[ae]me|una llamada|(l[eo]|te) llamo|maquina contestadora|contestador automatico)\b"),
    // Un día suelto es respuesta a «¿cuándo viene?»; «hoy le hice el cambio de aceite» no lo es.
    (Dia, r"^ ?(?:(?:puede ser|podria ser|seria|mejor|entonces|si|puedo|quedamos|bueno|ok|y|le parece) )*(?:(?:hoy|pasado manana|manana|(?:(?:para )?el |este |proximo )*(?:lunes|martes|miercoles|jueves|viernes|sabado|domingo|fin de semana|finde)|esta semana|entre semana|la (?:otra|proxima) semana)|(?:(?:en|por|a) la (?:manana|tarde|noche)|a las \d{1,2}(?::\d{2}| y media)?(?: ?(?:am|pm)| de la (?:manana|tarde|noche))?|a medio ?dia|temprano|mas tarde))(?:[ ,]+(?:(?:hoy|pasado manana|manana|(?:(?:para )?el |este |proximo )*(?:lunes|martes|miercoles|jueves|viernes|sabado|domingo|fin de semana|finde)|esta semana|entre semana|la (?:otra|proxima) semana)|(?:(?:en|por|a) la (?:manana|tarde|noche)|a las \d{1,2}(?::\d{2}| y media)?(?: ?(?:am|pm)| de la (?:manana|tarde|noche))?|a medio ?dia|temprano|mas tarde)|mismo|mejor|o|por favor|amigo))*[ .!?]*$|\b(?:puedo|podemos|paso|voy|iria|vamos|llego|seria|me acerco) (?:(?:hoy|pasado manana|manana|(?:(?:para )?el |este |proximo )*(?:lunes|martes|miercoles|jueves|viernes|sabado|domingo|fin de semana|finde)|esta semana|entre semana|la (?:otra|proxima) semana)|(?:(?:en|por|a) la (?:manana|tarde|noche)|a las \d{1,2}(?::\d{2}| y media)?(?: ?(?:am|pm)| de la (?:manana|tarde|noche))?|a medio ?dia|temprano|mas tarde))|\b(?:hoy|manana|pasado manana|mas tarde|al rato|en la (?:tarde|manana)|(?:el |este )(?:lunes|martes|miercoles|jueves|viernes|sabado|domingo|fin de semana))(?: ya| mismo| si| yo)? (?:me acerco|nos acercamos|paso|pasamos|voy|vamos|llego|llegamos|caigo|le caigo|(?:le|lo|los|les|te) visito|estoy (?:por )?(?:alla|ahi|alli))\b"),
    // «Voy el 26», «le caigo el 27». El «2» y el «3» a secas pueden ser el segundo o el tercer carro.
    (Dia, r"\b(voy|vamos|paso|pasamos|caigo|llego|llegamos|iria|visito|acerco|acercamos|viajo|subo|bajo|puedo ir|puedo pasar|podemos ir|podria ir|estoy|estare)( (a|para|verlo|verla|verle|verlos|visitarle|alla|alli|ahi|por|mejor|yo))* el \d{1,2}\b|\b(mejor|seria|para) el ([4-9]|[12]\d|3[01])[ ?!.]*$|\bel \d{1,2} (voy|vamos|paso|pasamos|caigo|llego|puedo|podemos|le caigo|le visito|me acerco|nos acercamos)\b"),
    // «Un jeep es lo que necesito», «una moto es lo que busco»: primero dice qué.
    (Tipo, r"\b(camionetas?|jeeps?|suvs?|furgonetas?|motos?|sedan|autos?|carr(o|ito)s?|4 ?x ?4)( \w+){0,4} (necesito|busco|ando buscando|estoy buscando|estaba buscando|quisiera|me interesa)\b"),
    // «Vengo del live», «vi su publicación», «escribo por el anuncio»: llegó por un anuncio y falta saber cuál le gustó.
    // «Me gusta el azul», «me encanta», «está bonito»: le gustó uno. El «no me gusta» se quita aparte.
    (Interes, r"\b(me|nos) (gusta|gustan|gusto|gustaron|encanta|encantan|encanto|agrada|agrado|llama la atencion|llamo la atencion)\b|\b(esta|estan|se ve|se ven|que) (muy |bien |super |re |full |bastante )?(bonit|lind|chever|bacan|hermos|precios[oa])\w*"),
    (Interes, r"\b((vengo|vine|llego|escribo) (de|del|por) (el |un |una |la |los |su )?(live|en vivo|tik ?tok|facebook|marketplace|anuncio|publicacion|carr\w+|auto|vehiculo)|vi (su|tu|la|el|un|una) (publicacion|anuncio|video|live|carr\w+)|(quisiera|queria|quiero|deseo) (averiguar|preguntar|consultar) (por|sobre|de) (un|el|los|sus|unos) (carr\w+|autos?|vehiculos?)|sobre los carr\w+)\b"),
    // Alguien molesto: no se le discute ni se le explica, se le pasa a una persona.
    (Queja, r"\b(reclamo\w*|queja\w*|(estoy|que|muy|bien) (molest[oa]|enojad[oa]|indignad[oa]|decepcionad[oa])|pesim[oa]s?|mala atencion|me (mintieron|enganaron|estafaron|vieron la cara)|(es|son) (un |una )?(engano|mentira)|nadie (me )?(contesta|responde)|no me (contestan|responden|atienden|hacen caso)|falta de respeto|irrespetuos\w*|denunci\w*|abogado|devuelvan (mi|el) (dinero|plata))\b"),
    (Deuda, r"\b(cuanto (se )?(esta )?(debe|adeuda|debiendo)|debe (mucho|bastante|harto|full)|no (lo |la )?pagan|matricula(do|da|s)?|multas|al dia|valores pendientes|(hay|toca) que pagar|anos debe|falta pagar|deudas?|debe de matricula|cuanto (esta|es) la matricula)\b"),
    (Viaje, r"\b(otra ciudad|(soy|estoy|vivo) (de|en) (provincia|guayaquil|cuenca|ambato|latacunga|ibarra|riobamba|santo domingo|loja|manta|portoviejo|machala|esmeraldas|quevedo|otavalo|cayambe|tulcan|babahoyo|milagro|duran|puyo|tena|macas|lago agrio|el coca|guaranda|azogues|salinas|santa elena|sangolqui|machachi)|no soy de quito|(vivo|estoy|queda) (muy )?lejos|hacen envios|envian a|viaj(o|ar|are|aria|ando)|desde (guayaquil|cuenca|ambato|latacunga|ibarra|riobamba|santo domingo|loja|manta|portoviejo|machala|esmeraldas|quevedo|otavalo|cayambe|tulcan|babahoyo|milagro|duran|puyo|tena|macas|lago agrio|el coca|guaranda|azogues|salinas|santa elena|sangolqui|machachi))\b"),
    // El cliente ofrece el suyo, no busca uno.
    (Vende, r"\b((compran|compra usted|compras) (carros?|autos?|vehiculos?|motos?)|vender(lo|la)|(quiero|deseo|quisiera|busco|estoy) (vender|vendiendo)|(me |nos )?(ayudan?|ayudas|ayudeme|ayudenme|ayudame) a vender|(tengo|tenemos) (un|una|el|la|mi) .{0,30}(en venta|para vender|para la venta)|(a |en |por )(comision|consignacion)|(cuanto|que) cobran? por vender|vendo (un|una|el|la)|pongo (mi|el|la) .{0,20}en venta|(le |te )?interesa comprar(me)?|vendo mi|me (compran|compra|comprarian?) (el|la|mi|un|una))\b"),
    (Oferta, r"\b((le (doy|ofrezco|daria)|ofrezco|aceptan?|aceptaria|(lo |la )?deja(ria)? en) (unos )?(\$ ?)?(\d{3,}|\d[\d.,]*( ?mil\b|\.\d{3}))|en (\$ ?)?\d[\d.,]*( ?mil)? (se |te )?l[eo] compro)"),
    // «¿Cuánto me daría?», «¿cuánto me cogen el mío?», «¿cambian moto por carro?»: ofrece el suyo (quinta tanda del simulacro, 24-dic).
    (Cambio, r"^ ?(y |pero |entonces |mas o menos |como |amigo )*cuanto (me |nos )(da|daria|coge|cogeria|cogerian|reconoce|reconoceria|ofrece|ofreceria|paga|pagaria|valora|valoraria)[ ?!.]*$|\bcuanto (me |nos )?(la |lo )?(da|dan|daria|darian|co[gj]en?|coger[ií]an?|reconocen?|reconocerian?|ofrecen?|ofrecerian?|reciben?|recibirian?|pagan?|pagarian?|valoran?|valorarian?) (por |de |en |a )?(el mio|la mia|mi (carr\w*|aut\w*|moto\w*|camionet\w*|vehicul\w*))\b"),
    (Cambio, r"\bcuanto\b.{0,28}\b(encima|de diferencia|la diferencia|tendria que (dar|poner|aumentar)|me toca(ria)? (dar|poner|aumentar))\b"),
    (Cambio, r"\bcambi(o|a|as|an|aria|arian|amos|en|e) (una? |mi |la |el |su )?(motos?|motito|carr\w+|autos?|camionetas?|vehiculos?) (por|con) \w+"),
    // «Deme una ayudita más con el precio»: también pide rebaja.
    (Negociable, r"\bayudita\b.{0,14}\b(precio|mas|valor|costo)\b"),
    // «¿Menos no se puede?»: insiste en la rebaja.
    (Negociable, r"\bmenos\b.{0,12}\b(no )?se (puede|podria|podra)\b|\bno se (puede|podria|podra) (un poc\w+ |algo )?menos\b"),
    // «¿Hay promoción de Navidad?»: pide rebaja.
    (Negociable, r"\b(promo|promocion|promociones|rebajas|remate|liquidacion)\b|\b(hay|tienen?|hacen) (alguna? |algun )?(oferta|ofertas|promo\w*|descuentos?)\b"),
    // «2.500 por el Accent».
    (Oferta, r"^ ?(le doy |te doy |doy |ofrezco |y |bueno |mire |amigo )*(\$ ?)?(\d{3,}|\d{1,3}[.,]\d{3}|\d[\d.,]* ?mil)( dolares| dolaritos)? (en efectivo |al contado )?(por|x) (el|la|ese|esa|este|esta) \w+"),
    // «2.000 y nada más», «1.800, última palabra»: pone precio.
    (Oferta, r"^ ?(le doy |te doy |doy |ofrezco |son |serian |que sean |dejemos en |en |bueno |ya |mire )*(\$ ?)?(\d{3,}|\d{1,3}[.,]\d{3}|\d[\d.,]* ?mil)( dolares| dolaritos)? ?,? ?(y )?(nada mas|no mas|nomas|ni uno mas|ni un (dolar|centavo) mas|ultima palabra|ultima oferta|y punto)[ .!]*$"),
    (Credito, r"\b(garantes?|fiador(es)?|buro( de credito)?|historial crediticio)\b"),
    // Como se habla aquí. «¿Hacen cruce?», «le cruzo con mi moto»: dar el suyo. El Cruze es otra cosa.
    (Cambio, r"\b(hac\w+|acept\w+|recib\w+|quier\w+|cabe|seria) (el |un )?cruces?\b|\bcruces? (con|de) (mi|un|una|carr\w*|aut\w*|vehicul\w*|moto\w*)\b|\b(l[eoa]|te|se l[oa]) cruz(o|amos|aria|ariamos)\b|\bcruz(o|amos|aria) (con|mi)\b"),
    // «Hágame una atención», «¿y la yapa?», «bájele algo»: pide rebaja.
    // «¿Me haces un precio?», «hágame un buen precio»: pide rebaja, no cuánto cuesta.
    (Negociable, r"\b(me |nos )?(hac|hag|haz)[a-z]*( me| nos)? (un |el |algun )?(buen |mejor )?(precio|preciecito|precito|descuent\w*)\b"),
    (Negociable, r"\b(hac(e|en|es)|hag[ae](me|le|nos)?|haz(me)?|de(me)?|con) (una |alguna |la )?atencion(cita)?\b|\byap(a|ita)\b|\b(baj|rebaj)[ae](le|me|se) (algo|un poc\w+|mas|nomas|pues)\b"),
    (Credito, r"\b(me |nos )?(fia|fian|fiaria|fiado|fiar|al fio)\b"),
    // «¿Es bueno para carretera?», «¿qué tal sube?»: cómo anda. Se prueba en persona.
    (Estado, r"\b(es |son |sale |esta )?buen[oa]s? para (la |el )?(carretera|viaj\w+|sierra|costa|campo|subi\w+|cuestas?|carga\w*)\b|\b(aguanta|jala|sube) (bien|duro|carga|subidas?|cuestas?|viajes?)\b|\b(como|que tal) (anda|camina|sube|jala|responde)\b"),
    // Oraciones enteras (decimosexta tanda, 25-dic): «los cambios le entran bien o se traban», «que me salga malo», «que no me deje botado», «me sirve para ir a diario».
    (Estado, r"\b(cambios?|marchas?|embrague|clutch|frenos?|direccion|suspension|amortiguadores?|aceite|agua|motor)\b.{0,20}\b(entran?|traban?|fallan?|fallando|durs?|suaves?|bota|gotea|quema|pasa|jalan?|sirven?)\b|\b(salga|sale|salio|saldra|salen|salir) (malo|mala|danad[oa])\b|\b(deje|deja|dejara|quede|quedo|quedar) (botad[oa]|tirad[oa]|varad[oa])\b|\b(me|le|nos) (sirve|serviria|funciona|aguanta|aguantara) para\b"),
    (Estado, r"^ ?(y |pero |por eso |entonces |le |te |pregunto |amigo )*(que|como) (es lo que )?(tiene|es|esta) (este|ese|esta|esa|el|ella)[ ?!.]*$"),
    (Tipo, r"\bun carro liviano\b"),
    (Deuda, r"\blo que (se )?debe\b|\b(queda|quedaria|esta|estaria) (ya )?(limpio|limpia|saneado|sin deudas?)\b"),
    (Precio, r"\b(cuanto|en cuanto|a como) (me |fue que me |era que me )?(dijo|dijiste|habia dicho|era)\b"),
    (Credito, r"\b(la|una) (mitad|parte)\b.{0,30}\b(la otra|el resto|lo demas|el saldo|el otro)\b"),
    (Descarte, r"\b(mejor|ya|sabe que|creo que) no\b.{0,20}\b(me (ofrecieron|salio|consiguieron)|encontre|consegui|vi) (un[oa]? )?(otr[oa]|mejor)\b"),
    (Catalogo, r"\b(estoy|ando|estamos|andamos) (viendo|mirando) (un |algun |una |unos )?(carr\w*|aut[oi]\w*|vehicul\w*|camionet\w*) para\b"),
    (Ubicacion, r"\b(queda|quedan|esta|estan) (muy |mas o menos )?(cerca|lejos) (de|del) \w+"),
    (Visita, r"\b(cuando|que dia) (puedo|podria|podemos|podriamos|le puedo|lo puedo) (caer|ir|pasar|llegar|asomar\w*|visitar\w*|acercar\w*|ver\w*)\b"),
    // «Tímbreme», «le doy un timbrazo»: por teléfono.
    (Humano, r"\btimbr[ea](me|nos|nme)\b|\b(puede|puedes|podria|podrias) timbrar(me|nos)?\b|\bme timbran?\b|\btimbrazo\b|\b(l[eo]|te) timbro\b"),
    // «2.300 no lo deja», «eso le puedo ofrecer»: también es poner precio.
    (Oferta, r"(\b\d[\d.,]*( ?mil)? (y |de una y )(me lo llevo|me la llevo|cerramos|negocio hecho|trato hecho)\b|\b\d[\d.,]*( ?mil)? no (me |nos )?(lo|la) deja\b|\b(eso |es lo que )?(le |te )?puedo ofrecer\b)"),
];

/// Un mensaje es «social» solo si TODO él son estas fórmulas; con cualquier otra palabra deja de serlo.
#[rustfmt::skip]
pub(crate) const FORMULAS: &[(Option<Intencion>, &str)] = &[
    // La respuesta automática de otro negocio: contestarla es hablar con una máquina.
    (Some(Cortesia), r"^gracias por (ponerte|comunicarte|comunicarse|contactar\w*|escribir\w*|tu mensaje|su mensaje)\b.*"),
    (Some(Cortesia), r"^(hasta (luego|manana|pronto)|chao|adios|nos (vemos|hablamos)|(le |les |te )?agradezco|(muchas |muchisimas |mil )?gracias( por (la |el |su |tu |toda la )?(informacion|info|catalogo|fotos?|videos?|ayuda))?|muy gentil|muy amable|bendiciones|igualmente|(que )?(tenga|pase) (un )?(buen|lindo) (dia|tarde|noche)|feliz (dia|tarde|noche)|de nada|a la orden|con gusto)\b"),
    // «Entonces me avisas», «quedo pendiente», «ya te envío»: no pide nada más.
    // «Mil gracias, Dios lo bendiga», «mil disculpas», «jajaja».
    (Some(Cortesia), r"^((que )?dios (lo|la|le|te|los|me lo|me la) (bendiga|pague|cuide|guarde)|dios le pague|(mil |muchas )?disculpas?|perdon(e|a)?|lo siento|quedo (muy )?agradecid[oa])\b"),
    (None, r"^((ja|je|ji|jo){2,}[jaeio]*|jaja\w*|xd+|lol|uy|ay|wow|chuta|chuzo)\b"),
    (Some(Cortesia), r"^(me avisa[ns]?|quedo (pendiente|atent[oa]s?|a la espera)|(ya|ahorita|ahora) (te|le|lo) (envio|mando|paso))\b"),
    (Some(Saludo), r"^(tardes|noches|dias)\b"),
    (Some(Saludo), r"^(hola+|holi|ola|((que tenga )?(muy|un|una) (muy )?)?buen(os|as|a)? (dias?|tardes?|noches?)|buenas|saludos( cordiales)?|que tal|como (esta|estas|estan|le va|ha estado|a estado)|un gusto( saludarle)?|disculp[ea]|espero (que )?(este|se encuentre) bien|alo)\b"),
    (Some(No), r"^(no( todavia| aun| por ahora| se| estoy segur[oa]| tengo| puedo)?|todavia no|aun no|tampoco|nada)\b"),
    (Some(Si), r"^(a+h? ya|aja+|ya veo|si+p?|claro( que si)?|chevere|bn|ok+(ey|ay|i)?|okis|oki|dale|ya|listo|de acuerdo|perfecto|excelente|bueno|buenisimo|esta bien|entendido|correcto|asi es|por supuesto|vale|bien|de una|simon|por ?fa(vor)?)\b"),
    // Como se habla aquí: «de ley», «diga nomás», «ya le caché», «hable, mi llave».
    (Some(Si), r"^(de ley|obvio|clarin|dele nomas|hagale( nomas)?|(diga|digame|hable|cuente|avise) nomas)\b"),
    (Some(No), r"^(nel|nones|negativo)\b"),
    (Some(Cortesia), r"^((ya )?(le |te |lo )?cache|cachado|copiado|anotado|enterado|(ya )?(le |te )?entendi)\b"),
    (Some(Saludo), r"^(habl[ae]|que fue|q fue|quiubo|que hubo|que onda|que mas|que dices?|que cuentas?)( pues)?\b"),
    (None, r"^(?:mi )?(?:llave(cita)?|loco|loquito|varon|nan(?:o|a|ito|ita|on)s?|panas?|panita|brother|broder|brou?|compadre|compa|causa|causita|primo|joven|papi|papito|maestro|patron|mij(?:o|a|ito|ita|in|ines)|viejito|crack|campeon|socio|parce(?:ro)?)\b"),
    (None, r"^(?:mi |mis |el |sr |sra )*(?:amig[oa]s?|amiguit[oa]|estimad[oa]s?|senor(?:a|ita)?|jefe|jefecito|hermano|herman[oa]|don|caballero|veci|vecin[oa]|bro|doctor|doc|ingeniero|inge|rey|sr|sra)\b"),
    (None, r"^(y|pues|entonces|muy bien|todo bien|usted|ud)\b"),
];

/// De qué es una pregunta que el catálogo no contesta: solo lo sabe quien tiene el vehículo al frente. Dos preguntas del mismo asunto
/// se contestan igual («¿es ex taxi?», «¿fue taxi?»).
#[rustfmt::skip]
pub(crate) const ASUNTOS: &[(&str, &str)] = &[
    ("taxi", r"\b(ex ?taxis?|(fue|era|es|ha sido|estuvo (de|como)|trabajo (de|como|en)|lo usaban (de|para|como)|servia (de|para)) (un |de )?(taxi|uber|indrive|alquiler|escolar|patrullero|remis)|taxi (era|fue|es))\b"),
    ("airbags", r"\b(air ?bags?|bolsas? de aire)\b"),
    ("frenos", r"\b(abs|servo ?frenos?|frenos? (de disco|abs|traseros?)|discos? (en las|a las) )"),
    ("alarma", r"\b(alarma|rastreo|satelital|gps|inmovilizador)\b"),
    ("vidrios", r"\b((vidrios|ventanas|lunas|seguros|espejos) (electric\w+|polarizad\w+|ahumad\w+)|polarizad[oa]s?)\b"),
    ("direccion", r"\b(direccion (es |esta |la tiene )?(hidraulica|electrica|asistida|mecanica|dura|suave)|hidraulic[oa])\b"),
    ("medidas", r"\b(que|cual|cuanta) (es la |son las )?(medidas?|compresion|presion|torque|potencia)\b|\bcompresion (tiene|del?|esta)\b"),
    ("aros", r"\b(aros|rines|llantas nuevas|labrado)\b"),
    ("radio", r"\b(radio|pantalla|bluetooth|android auto|parlantes)\b"),
    ("camara", r"\b(camara de (retro|reversa)|sensores?)\b"),
    ("asientos", r"\b(tapiceria|tapizad[oa]s?|asientos?|cuero|cuantas plazas|cuantos pasajeros|es (muy |bien )?(familiar|espacios[oa]|ampli[oa])|cuantos (entran|caben)|cuantas personas)\b"),
    ("luces", r"\b(halogenos|neblineros|luces led)\b"),
    ("gancho", r"\b(gancho|remolque|parrilla|portaequipaje)\b"),
    ("techo", r"\b(sun ?roof|quemacocos|techo (corredizo|panoramico))\b"),
    ("llaves", r"\b((cuantas|dos|segunda|copia de( la)?|duplicado de( la)?|segundo juego de) llaves?)\b"),
    ("duenos", r"\b((cuantos|unico|un solo|primer|segundo) duenos?)\b"),
    ("tablero", r"\b(check engine|luz del motor|testigos?|luces? (del|en el) tablero)\b"),
    ("original", r"\b(es|esta|estara|sera) (todo |bien )?(original|modificad[oa]|repintad[oa]|tunead[oa]|enderezad[oa])\b"),
    ("consumo", r"\b((cuanto|que tanto|mucho|mucha) (gasta|consume|rinde|gasolina)|gasta much[oa]|consumo|rendimiento|(por|x) galon)\b"),
    ("origen", r"\b(ensamblad[oa]|importad[oa]|donde lo ensamblaron)\b"),
    ("arreglos", r"\b(remarcad[oa]|repintad[oa]|repotenciad[oa]|volcad[oa]|inundad[oa]|motor (es |esta )?(original|reparado|cambiado|abierto)|original (el|la|de) (motor|caja)|caja (original|reparada|cambiada))\b"),
    ("repuestos", r"\brepuestos?\b"),
    ("demora", r"\b(cuanto|que tiempo|cuantos dias) (tiempo )?(se )?(demora|demoran|tarda|tardan|dura|duran|toma)n? (el |en el |la |los |en )?(traspaso|tramite|papeles|notaria|entrega\w*)\b"),
    ("cupo", r"\b(para|de) (7|8|9|10|11|12|siete|ocho|nueve|diez) (personas|pasajeros|asientos|puestos|plazas)\b"),
    ("equipo", r"\bfull( ?(equipo|extras?))?\b|\b(que|cual) equipamiento\b|\btodo electrico\b"),
    ("legal", r"\b(embargos?|gravamen\w*|prohibicion\w*|reserva de dominio|numero de (chasis|motor|serie))\b"),
];
